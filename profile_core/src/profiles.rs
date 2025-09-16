// Core profile management utilities

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProfileMeta {
    pub game_label: String,
    pub content_path: String,
    pub created_at: String, // ISO 8601
    pub notes: Option<String>,
}

pub fn profiles_root(saves_root: &std::path::Path) -> std::path::PathBuf {
    saves_root.join("Profiles")
}

pub fn profile_dir(
    saves_root: &std::path::Path,
    gid: &crate::roms::GameId,
    name: &str,
) -> std::path::PathBuf {
    profiles_root(saves_root).join(&gid.0).join(name)
}

pub fn game_cfg_path(
    saves_root: &std::path::Path,
    gid: &crate::roms::GameId,
) -> std::path::PathBuf {
    active_cfg_path(saves_root, gid)
}

pub fn ensure_game_cfg(
    instance: &crate::retroarch::RaInstance,
    gid: &crate::roms::GameId,
) -> anyhow::Result<std::path::PathBuf> {
    let dst = game_cfg_path(&instance.saves, gid);
    if !dst.exists() {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?
        }
        let src = instance.base.join("retroarch.cfg");
        std::fs::copy(&src, &dst)?;
        // Ensure that the default profile is loaded
        //println!("Activating Default for {}", &gid.0);
        let default_dir = profile_dir(&instance.saves, &gid, "Default");
        update_game_cfg_for_profile(&instance, &gid, &default_dir)?;
    }
    Ok(dst)
}

fn set_cfg_key(text: &str, key: &str, value: &str) -> String {
    let mut out = String::with_capacity(text.len() + key.len() + value.len() + 8);
    let pref = format!("{key} = ");
    let mut found = false;
    for line in text.lines() {
        if line.trim_start().starts_with(&pref) {
            // replace existing value (idempotent)
            out.push_str(&format!(r#"{key} = "{}""#, value));
            out.push('\n');
            found = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !found {
        out.push_str(&format!(r#"{key} = "{}""#, value));
        out.push('\n');
    }
    out
}

pub fn active_cfg_path(
    saves_root: &std::path::Path,
    gid: &crate::roms::GameId,
) -> std::path::PathBuf {
//    println!("Checking active cfg path for {}", profiles_root(saves_root).join(&gid.0).join("active.cfg").to_str().unwrap());
    profiles_root(saves_root).join(&gid.0).join("active.cfg")
}

pub fn update_game_cfg_for_profile(
    instance: &crate::retroarch::RaInstance,
    gid: &crate::roms::GameId,
    profile_dir: &std::path::Path,
) -> anyhow::Result<()> {
    let cfg_path = game_cfg_path(&instance.saves, gid);
    let mut text = std::fs::read_to_string(&cfg_path).unwrap_or_default();

    let saves = profile_dir.join("saves").to_string_lossy().to_string();
    let states = profile_dir.join("states").to_string_lossy().to_string();
    let remaps = profile_dir.join("remaps").to_string_lossy().to_string();
    let shots = profile_dir.join("screenshots").to_string_lossy().to_string();

    text = set_cfg_key(&text, "savefile_directory", &saves);
    text = set_cfg_key(&text, "savestate_directory", &states);
    text = set_cfg_key(&text, "input_remapping_directory", &remaps);
    text = set_cfg_key(&text, "screenshot_directory", &shots);

    let tmp = cfg_path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &cfg_path)?;
    Ok(())
}

pub fn write_active_cfg_atomic(
    active_cfg: &std::path::Path,
    selected_profile_dir: &std::path::Path,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(active_cfg.parent().unwrap())?;
    let tmp = active_cfg.with_extension("tmp");
    let text = format!(
        r#"savefile_directory = "{s}"
savestate_directory = "{t}"
input_remapping_directory = "{r}"
screenshot_directory = "{p}"
"#,
        s = selected_profile_dir.join("saves").display(),
        t = selected_profile_dir.join("states").display(),
        r = selected_profile_dir.join("remaps").display(),
        p = selected_profile_dir.join("screenshots").display(),
    );
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, active_cfg)?;
    Ok(())
}

pub fn has_active_cfg(saves_root: &std::path::Path, gid: &crate::roms::GameId) -> bool {
//    println!("Checking if there is an active cfg for {} {}", &saves_root.to_str().unwrap(), &gid.0);
    active_cfg_path(saves_root, gid).exists()
}

pub fn activate_profile(
    instance: &crate::retroarch::RaInstance,
    gid: &crate::roms::GameId,
    profile_name: &str,
) -> anyhow::Result<()> {
    let selected_profile_dir = profile_dir(&instance.saves, &gid, &profile_name);
    update_game_cfg_for_profile(&instance, &gid, &selected_profile_dir)
}

pub fn copy_existing_saves(
    rom_path: &std::path::Path,
    from_saves: &std::path::Path,
    from_states: &std::path::Path,
    profile_root: &std::path::Path,
) -> anyhow::Result<()> {
    let stem = rom_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let dst_saves = profile_root.join("saves");
    let dst_states = profile_root.join("states");
    std::fs::create_dir_all(&dst_saves)?;

    for entry in walkdir::WalkDir::new(from_saves).min_depth(1).max_depth(1) {
        let e = entry?;
        if let Some(s) = e.path().file_stem().and_then(|x| x.to_str()) {
            if s.to_lowercase() == stem {
                let _ = std::fs::copy(e.path(), dst_saves.join(e.file_name()));
            }
        }
    }

    for entry in walkdir::WalkDir::new(from_states).min_depth(1).max_depth(1) {
        let e = entry?;
        if let Some(s) = e.path().file_stem().and_then(|x| x.to_str()) {
            if s.to_lowercase() == stem {
                let _ = std::fs::copy(e.path(), dst_states.join(e.file_name()));
            }
        }
    }
    Ok(())
}

pub fn ensure_default_and_activate_if_missing(
    instance: &crate::retroarch::RaInstance,
    rom: &crate::roms::RomEntry,
) -> anyhow::Result<()> {
    // Create default if absent (imports saves/states by steam)
    ensure_default_profile(&instance.saves, &instance.states, rom)?;
    let _cfg = ensure_game_cfg(&instance, &rom.id)?;
    // If no active.cfg yet, set Default active
    // BUG: Should be checking the contents of the file, not just presence
    if !has_active_cfg(&instance.saves, &rom.id) {
        //activate_profile(&instance.saves, &rom.id, "Default")?;
//        println!("Activating Default for {}", &rom.label);
        let default_dir = profile_dir(&instance.saves, &rom.id, "Default");
        update_game_cfg_for_profile(&instance, &rom.id, &default_dir)?;
    }
    Ok(())
}

pub fn ensure_default_profile(
    instance_saves: &std::path::Path,
    instance_states: &std::path::Path,
    rom: &crate::roms::RomEntry,
) -> anyhow::Result<()> {
    let default_name = "Default";
    let pdir = profile_dir(instance_saves, &rom.id, default_name);

    if pdir.exists() {
        return Ok(()); // Already initialized
    }

    // Create the profile folder structure
    std::fs::create_dir_all(pdir.join("saves"))?;
    std::fs::create_dir_all(pdir.join("states"))?;
    std::fs::create_dir_all(pdir.join("remaps"))?;
    std::fs::create_dir_all(pdir.join("screenshots"))?;

    copy_existing_saves(&rom.content_path, instance_saves, instance_states, &pdir)?;
    Ok(())
}

fn meta_path(profile_root: &std::path::Path) -> std::path::PathBuf {
    profile_root.join("config/info.json")
}

pub fn write_profile_meta(
    profile_root: &std::path::Path,
    meta: &ProfileMeta,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(profile_root.join("config"))?;
    let data = serde_json::to_vec_pretty(meta)?;
    std::fs::write(meta_path(profile_root), data)?;
    Ok(())
}

pub fn read_profile_meta(profile_root: &std::path::Path) -> anyhow::Result<ProfileMeta> {
    let data = std::fs::read(meta_path(profile_root))?;
    Ok(serde_json::from_slice(&data)?)
}

pub fn safe_profile_name(input: &str) -> anyhow::Result<String> {
    // Simple rule: letters, numbers, space, dash, underscore. Trim. Length limit.
    let trimmed = input.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Empty name");
    }
    if trimmed.len() > 64 {
        anyhow::bail!("Name too long");
    }
    if trimmed.chars().any(|c| "/\\:*?\"<>|".contains(c)) {
        anyhow::bail!("Illegal character in name");
    }
    Ok(trimmed.to_string())
}

pub fn create_profile(
    instance_saves: &std::path::Path,
    rom: &crate::roms::RomEntry,
    name: &str,
) -> anyhow::Result<std::path::PathBuf> {
    let name = safe_profile_name(name)?;
    let pdir = crate::profiles::profile_dir(instance_saves, &rom.id, &name);
    if pdir.exists() {
        anyhow::bail!("Profile already exists");
    }
    std::fs::create_dir_all(pdir.join("saves"))?;
    std::fs::create_dir_all(pdir.join("states"))?;
    std::fs::create_dir_all(pdir.join("remaps"))?;
    std::fs::create_dir_all(pdir.join("screenshots"))?;
    // Keep per profile fragment even if empty for future options
    std::fs::create_dir_all(pdir.join("config"))?;

    let meta = ProfileMeta {
        game_label: rom.label.clone(),
        content_path: rom.content_path.to_string_lossy().to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
        notes: None,
    };
    write_profile_meta(&pdir, &meta)?;
    Ok(pdir)
}

pub fn rename_profile(
    instance_saves: &std::path::Path,
    gid: &crate::roms::GameId,
    old: &str,
    new: &str,
) -> anyhow::Result<()> {
    let new = safe_profile_name(new)?;
    let from = crate::profiles::profile_dir(instance_saves, gid, old);
    let to = crate::profiles::profile_dir(instance_saves, gid, &new);
    if !from.exists() {
        anyhow::bail!("Profile not found");
    }
    if to.exists() {
        anyhow::bail!("Target name exists");
    }
    std::fs::rename(from, to)?;
    Ok(())
}

pub fn delete_profile_safe(
    instance_saves: &std::path::Path,
    gid: &crate::roms::GameId,
    name: &str,
) -> anyhow::Result<()> {
    let pdir = crate::profiles::profile_dir(instance_saves, gid, name);
    if !pdir.exists() {
        return Ok(());
    }
    // Move to a manager trash for safety: Profiles/_trash/<ts>-<gid>-<name>
    let trash = crate::profiles::profiles_root(instance_saves)
        .join("_trash")
        .join(format!(
            "{}-{}-{}",
            chrono::Utc::now().format("%Y%m%d%H%M%S"),
            gid.0,
            name
        ));
    std::fs::create_dir_all(trash.parent().unwrap())?;
    std::fs::rename(&pdir, &trash)?;
    Ok(())
}

pub fn list_profiles(
    instance_saves: &std::path::Path,
    gid: &crate::roms::GameId,
) -> anyhow::Result<Vec<String>> {
    let base = crate::profiles::profiles_root(instance_saves).join(&gid.0);
    let mut out = Vec::new();
    if base.exists() {
        for e in std::fs::read_dir(base)? {
            let e = e?;
            if e.file_type()?.is_dir()
                && e.file_name() != "._manager"
                && e.file_name() != "Profiles"
            {
                if e.file_name() != "active.cfg" {
                    out.push(e.file_name().to_string_lossy().to_string());
                }
            }
        }
    }
    Ok(out)
}

pub fn is_active_profile(
    instance_saves: &std::path::Path,
    gid: &crate::roms::GameId,
    profile_name: &str,
) -> bool {
    // Parse the savefile_directory key from active.cfg and compare exact path
//    println!("Checking if {} has active profile {}", gid.0, profile_name);
    let active = crate::profiles::active_cfg_path(instance_saves, gid);
    let target = crate::profiles::profile_dir(instance_saves, gid, profile_name)
        .join("saves")
        .to_string_lossy()
        .to_string();
    if let Ok(text) = std::fs::read_to_string(active) {
        let key = "savefile_directory";
        let pref = format!("{key} = ");
        for line in text.lines() {
            if let Some(rest) = line.trim_start().strip_prefix(&pref) {
                let val = rest.trim().trim_matches('"');
                let val = shellexpand::full(val).to_owned().unwrap_or_default();
//                println!("Checking if {} is equal to {}", val, target);
                if val == target {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_cfg_key_inserts_when_missing() {
        let original = "video_driver = \"gl\"\n";
        let out = set_cfg_key(original, "savefile_directory", "/tmp/saves");
        assert!(out.contains("video_driver = \"gl\""));
        assert!(out.contains("savefile_directory = \"/tmp/saves\""));
        assert!(!out.contains("\"\"\"")); // no triple quotes
    }

    #[test]
    fn set_cfg_key_replaces_existing() {
        let original = "savefile_directory = \"/old\"\nother = \"x\"\n";
        let out = set_cfg_key(original, "savefile_directory", "/new");
        assert!(out.contains("savefile_directory = \"/new\""));
        assert!(!out.contains("/old"));
        assert!(!out.contains("\"\"\""));
    }

    #[test]
    fn is_active_profile_matches_exact_save_dir() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let saves_root = tmp.path();
        let gid = crate::roms::GameId("abc123".into());
        let prof_name = "MyProfile";

        let active = active_cfg_path(saves_root, &gid);
        std::fs::create_dir_all(active.parent().unwrap())?;
        let target_saves = profile_dir(saves_root, &gid, prof_name).join("saves");
        let text = format!("savefile_directory = \"{}\"\n", target_saves.display());
        std::fs::write(&active, text)?;

        assert!(is_active_profile(saves_root, &gid, prof_name));
        assert!(!is_active_profile(saves_root, &gid, "Other"));
        Ok(())
    }
}

pub fn export_profile(
    profile_root: &std::path::Path,
    out_tar_gz: &std::path::Path,
) -> anyhow::Result<()> {
    let file = std::fs::File::create(out_tar_gz)?;
    let enc = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    let mut tar = tar::Builder::new(enc);
    tar.append_dir_all(".", profile_root)?;
    tar.into_inner()?.finish()?;
    Ok(())
}

pub fn backup_profile(
    instance_saves: &std::path::Path,
    gid: &crate::roms::GameId,
    name: &str,
) -> anyhow::Result<std::path::PathBuf> {
    let pdir = crate::profiles::profile_dir(instance_saves, gid, name);
    let backups = crate::profiles::profiles_root(instance_saves).join("_backups");
    std::fs::create_dir_all(&backups)?;
    let out = backups.join(format!(
        "{}_{}_{}.tar.gz",
        &gid.0[..8],
        name,
        chrono::Utc::now().format("%Y%m%d%H%M%S")
    ));
    export_profile(&pdir, &out)?;
    Ok(out)
}

pub fn import_profile(
    archive: &std::path::Path,
    dest_profiles_root: &std::path::Path, // = profiles_root(instance_saves)
    gid: &crate::roms::GameId,
    target_name: &str,
    on_conflict_rename: bool,
) -> anyhow::Result<std::path::PathBuf> {
    let tmpdir = tempfile::tempdir()?;
    // Unpack
    {
        let file = std::fs::File::open(archive)?;
        let dec = flate2::read::GzDecoder::new(file);
        let mut ar = tar::Archive::new(dec);
        ar.unpack(tmpdir.path())?;
    }

    // Decide destination
    let mut name = safe_profile_name(target_name)?;
    let mut dest = dest_profiles_root.join(&gid.0).join(&name);
    if dest.exists() && on_conflict_rename {
        name.push_str("_import");
        dest = dest_profiles_root.join(&gid.0).join(&name);
    } else if dest.exists() {
        anyhow::bail!("Profile exists");
    }
    std::fs::create_dir_all(dest.parent().unwrap())?;
    // Move/unpack folder content into dest (assumes archive is a profile folder)
    for entry in walkdir::WalkDir::new(tmpdir.path()).min_depth(1) {
        let e = entry?;
        let rel = e.path().strip_prefix(tmpdir.path())?;
        let target = dest.join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            std::fs::copy(e.path(), &target)?;
        }
    }
    Ok(dest)
}
