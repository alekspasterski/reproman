// Use 'steam_shortcuts_util' to parse
use std::path::{Path, PathBuf};
use steam_shortcuts_util as ssu;
use regex::Regex;

use crate::profiles::{ensure_game_cfg, game_cfg_path};

#[derive(Debug, Clone)]
pub struct PatchReport {
    pub changed: usize,
    pub missing_roms: Vec<crate::roms::GameId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaShotcutKind {
    Native,
    Flatpak,
}

#[derive(Debug, Clone)]
pub struct ShortcutHit {
    pub vdf_path: std::path::PathBuf,
    pub app_name: String,
}

#[derive(Debug, Clone)]
pub struct IntegrationStatus {
    pub hits: Vec<ShortcutHit>,
    pub needs_patch: bool,
}

pub fn has_correct_appendconfig(
    sc: &steam_shortcuts_util::shortcut::ShortcutOwned,
    active_cfg: &std::path::Path,
) -> bool {
    let flag = format!(r#"--appendconfig "{}""#, active_cfg.display());
    sc.launch_options.contains(&flag)
}

pub fn map_roms_to_shortcuts(
    roms: &[crate::roms::RomEntry],
    instance: &crate::retroarch::RaInstance,
) -> anyhow::Result<std::collections::HashMap<crate::roms::GameId, IntegrationStatus>> {
    use std::collections::HashMap;
    let mut map: HashMap<crate::roms::GameId, IntegrationStatus> = HashMap::new();

    for vdf in crate::steam::find_shortcuts_files() {
        let mut entries = load_shortcuts(&vdf)?;

        for sc in entries.iter_mut() {
            if !shortcut_targets_instance(sc, instance.kind) {
                continue; // only our RA (Flatpak/Native) shortcuts
            }
            let combined = format!("{} {}", sc.exe, sc.launch_options);

            for rom in roms {
                // full path match
                let rom_s = rom.content_path.to_string_lossy();
                if !combined.contains(rom_s.as_ref()) {
                    continue;
                }

                //let active = crate::profiles::active_cfg_path(&instance.saves, &rom.id);
                let already = has_correct_config(sc, &instance, &rom.id);

                let hit = ShortcutHit {
                    vdf_path: vdf.clone(),
                    app_name: sc.app_name.clone(),
                };

                let entry = map.entry(rom.id.clone()).or_insert_with(|| IntegrationStatus {
                    hits: Vec::new(),
                    needs_patch: false,
                });
                entry.hits.push(hit);
                // If any hit lacks our flag, we mark needs_patch
                if !already {
                    entry.needs_patch = true;
                }
            }
        }
    }
    Ok(map)
}

pub fn find_shortcuts_files() -> Vec<std::path::PathBuf> {
    use std::collections::HashSet;
    let mut uniq = HashSet::new();
    let mut out = Vec::new();

    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    if let Some(home) = home {
        for base in [home.join(".local/share/Steam"), home.join(".steam/steam")] {
            let userdata = base.join("userdata");
            if let Ok(users) = std::fs::read_dir(&userdata) {
                for u in users.flatten() {
                    if u.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        let vdf = u.path().join("config/shortcuts.vdf");
                        if vdf.exists() {
                            let canon = std::fs::canonicalize(&vdf).unwrap_or(vdf.clone());
                            if uniq.insert(canon) {
                                out.push(vdf);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn load_shortcuts(path: &Path) -> anyhow::Result<Vec<ssu::shortcut::ShortcutOwned>> {
    let data = std::fs::read(path)?;
    let parsed = ssu::parse_shortcuts(data.as_slice()).map_err(anyhow::Error::msg)?;
    let owned: Vec<ssu::shortcut::ShortcutOwned> =
        parsed.into_iter().map(|s| s.to_owned()).collect();
    Ok(owned)
}

pub fn detect_ra_shortcut_kind(sc: &ssu::shortcut::ShortcutOwned) -> Option<RaShotcutKind> {
    let combined = format!("{} {}", sc.exe, sc.launch_options).to_lowercase();

    // Flatpak RA is the only Flatpak app id we accept
    if combined.contains("org.libretro.retroarch") {
        return Some(RaShotcutKind::Flatpak);
    }
    // Native RA: look for the retroarch binary name anywhere in the command
    if combined.contains("retroarch") {
        return Some(RaShotcutKind::Native);
    }
    None
}

// Gate by the user-chosen instance (only patch those)
pub fn shortcut_targets_instance(
    sc: &ssu::shortcut::ShortcutOwned,
    instance_kind: crate::retroarch::RaKind,
) -> bool {
    match (detect_ra_shortcut_kind(sc), instance_kind) {
        (Some(RaShotcutKind::Flatpak), crate::retroarch::RaKind::Flatpak) => true,
        (Some(RaShotcutKind::Native), crate::retroarch::RaKind::Native) => true,
        _ => false,
    }
}

fn save_shortcuts_with_backup(
    path: &Path,
    owned: &[ssu::shortcut::ShortcutOwned],
) -> anyhow::Result<()> {
    // 1) Backup
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bak = path.with_extension("vdf.bak");
    if path.exists() {
        std::fs::copy(path, &bak)?;
    }
    // 2) Serialize
    let bytes = ssu::shortcuts_to_bytes(&owned.iter().map(|s| s.borrow()).collect());

    // 3) Atomic-ish write
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn patch_shortcuts_in_memory(
    shortcuts: &mut [ssu::shortcut::ShortcutOwned],
    roms: &[crate::roms::RomEntry],
    instance: &crate::retroarch::RaInstance,
) -> crate::steam::PatchReport {
    let mut changed = 0usize;
    let mut missing = Vec::new();

    for rom in roms {
        let active = crate::profiles::active_cfg_path(&instance.saves, &rom.id);
        let mut found = false;
        for sc in shortcuts.iter_mut() {
            if !shortcut_targets_instance(sc, instance.kind) {
                continue; // skip non-RA or mismatched RA kind
            }
            if shortcut_refers_to_rom(sc, &rom.content_path) {
                found = true;
                if ensure_config_flag_for_rom(sc, &instance, &rom.id) {
                    changed += 1;
                }
            }
        }
        if !found {
            missing.push(rom.id.clone());
        }
    }
    crate::steam::PatchReport {
        changed,
        missing_roms: missing,
    }
}

pub fn patch_shortcuts_for_roms(
    shortcuts_path: &std::path::Path,
    roms: &[crate::roms::RomEntry],
    instance: &crate::retroarch::RaInstance,
) -> anyhow::Result<crate::steam::PatchReport> {
    // 0) Precondition: For each ROM, ensure active.cfg exists (Default if missing)
    //    (call ensure_default_and_activate_if_missing from the app layer before patching)

    // 1) Load
    let mut entries = load_shortcuts(shortcuts_path)?;
    // 2) In memory patch (filters by instance kind)
    let mut changed = 0usize;
    let mut missing = Vec::new();
    for rom in roms {
        let active = crate::profiles::active_cfg_path(&instance.saves, &rom.id);
        let mut found = false;
        for sc in entries.iter_mut() {
            if !shortcut_targets_instance(sc, instance.kind) {
                continue;
            }
            if shortcut_refers_to_rom(sc, &rom.content_path) {
                found = true;
                if ensure_config_flag_for_rom(sc, &instance, &rom.id) {
                    changed += 1;
                }
            }
        }
        if !found {
            missing.push(rom.id.clone());
        }
    }
    // 3) Save if changed (Steam should be closed)
    if changed > 0 {
        save_shortcuts_with_backup(shortcuts_path, &entries)?;
    }
    Ok(PatchReport {
        changed,
        missing_roms: missing,
    })
}

fn is_retroarch_shortcut(sc: &ssu::shortcut::ShortcutOwned) -> bool {
    let exe = sc.exe.to_lowercase();
    let opt = sc.launch_options.to_lowercase();
    exe.contains("retroarch") || opt.contains("retroarch") || exe.contains("flatpak")
}

pub fn shortcut_refers_to_rom(sc: &ssu::shortcut::ShortcutOwned, rom_path: &Path) -> bool {
    // if !is_retroarch_shortcut(sc) { return false; }
    // Use the full canonical path string; path matching should be case-sensitive on Linux.
    let rom_s = rom_path.to_string_lossy();
    let combined = format!("{} {}", sc.exe, sc.launch_options);
    combined.contains(rom_s.as_ref())
}

fn strip_any_appendconfig(opts: &str) -> String {
    let mut s = opts.to_string();
    loop {
        let needle = "--appendconfig";
        let Some(start) = s.find(needle) else { break; };
        let mut end = start + needle.len();

        // optional whitespace or '=' between flag and argument
        while s.as_bytes().get(end).map(|b| b.is_ascii_whitespace()).unwrap_or(false) { end += 1; }
        if s.as_bytes().get(end) == Some(&b'=') { end += 1; }
        while s.as_bytes().get(end).map(|b| b.is_ascii_whitespace()).unwrap_or(false) { end += 1; }

        // argument: quoted or bare
        if s.as_bytes().get(end) == Some(&b'"') {
            end += 1;
            while let Some(&c) = s.as_bytes().get(end) {
                end += 1;
                if c == b'"' { break; }
            }
        } else {
            while let Some(&c) = s.as_bytes().get(end) {
                if c.is_ascii_whitespace() { break; }
                end += 1;
            }
        }

        // Remove [start..end] and compact spaces
        s.replace_range(start..end, "");
        s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    s
}

pub fn ensure_appendconfig(
    sc: &mut ssu::shortcut::ShortcutOwned,
    active_cfg: &std::path::Path,
) -> bool {
    let flag = format!(r#"--appendconfig="{}""#, active_cfg.display());
    let mut opts = sc.launch_options.to_string();
    opts = strip_flag(&opts, "config");
    // Idempotent: remove any prior variant first
    opts = strip_any_appendconfig(&opts);

    // Decide where to insert
    match detect_ra_shortcut_kind(sc) {
        Some(RaShotcutKind::Flatpak) => {
            // Insert right after app id token "org.libretro.RetroArch"
            let needle = "org.libretro.RetroArch";
            if let Some(pos) = opts.find(needle) {
                let insert_at = pos + needle.len();
                // Ensure a space before/after our flag
                let (pre, post) = opts.split_at(insert_at);
                let sep_left = if pre.ends_with(' ') { "" } else { " " };
                let sep_right = if post.starts_with(' ') { "" } else { " " };
                opts = format!(r#"{pre}{sep_left}{flag}{sep_right}{post}"#);
            } else {
                // Fallback: if app id missing (odd), just prepend like native
                opts = if opts.trim().is_empty() { flag.clone() } else { format!(r#"{flag} {opts}"#) };
            }
        }
        Some(RaShotcutKind::Native) => {
            opts = if opts.trim().is_empty() { flag.clone() } else { format!(r#"{flag} {opts}"#) };
        }
        None => return false, // not a RetroArch shortcut
    }

    if opts != sc.launch_options {
        sc.launch_options = opts.into();
        true
    } else {
        false
    }
}

fn has_correct_config(sc: &ssu::shortcut::ShortcutOwned, instance: &crate::retroarch::RaInstance, gid: &crate::roms::GameId) -> bool {
    let cfg = crate::profiles::game_cfg_path(&instance.saves, gid);
    sc.launch_options.contains(&format!(r#"--config="{}""#, cfg.display()))
}

fn strip_flag(opts: &str, flag: &str) -> String {
    // Build a pattern like `--flag(?:\s+|=)(?:"[^"]*"|\S+)`
    //   – `--flag` followed by either whitespace or `=`
    //   – then either a quoted string or a non‑space token.
    let pat = format!(r#"--{}(?:\s+|=)(?:"[^"]*"|\S+)"#, regex::escape(flag));
    let re = Regex::new(&pat).unwrap();

    // Replace every match with the empty string.
    let without_flag = re.replace_all(opts, "");

    // Collapse any leftover whitespace.
    without_flag
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

pub fn ensure_config_flag_for_rom(
    sc: &mut ssu::shortcut::ShortcutOwned,
    instance: &crate::retroarch::RaInstance,
    gid: &crate::roms::GameId,
) -> bool {
    let cfg = game_cfg_path(&instance.saves, &gid);
    let flag = format!(r#"--config="{}""#, cfg.display());
    let mut opts = sc.launch_options.to_string();

    // Idempotent: remove any prior variant first
    opts = strip_any_appendconfig(&opts);

    // Decide where to insert
    match detect_ra_shortcut_kind(sc) {
        Some(RaShotcutKind::Flatpak) => {
            // Insert right after app id token "org.libretro.RetroArch"
            let needle = "org.libretro.RetroArch";
            if let Some(pos) = opts.find(needle) {
                let insert_at = pos + needle.len();
                // Ensure a space before/after our flag
                let (pre, post) = opts.split_at(insert_at);
                let sep_left = if pre.ends_with(' ') { "" } else { " " };
                let sep_right = if post.starts_with(' ') { "" } else { " " };
                opts = format!(r#"{pre}{sep_left}{flag}{sep_right}{post}"#);
            } else {
                // Fallback: if app id missing (odd), just prepend like native
                opts = if opts.trim().is_empty() { flag.clone() } else { format!(r#"{flag} {opts}"#) };
            }
        }
        Some(RaShotcutKind::Native) => {
            opts = if opts.trim().is_empty() { flag.clone() } else { format!(r#"{flag} {opts}"#) };
        }
        None => return false, // not a RetroArch shortcut
    }

    if opts != sc.launch_options {
        sc.launch_options = opts.into();
        true
    } else {
        false
    }
}
