// profile_core/examples/patch_dry.rs
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    // 1) Find shortcuts.vdf
    let paths = profile_core::steam::find_shortcuts_files();
    let vdf = paths.first().expect("No shortcuts.vdf found");

    // 2) Load shortcuts into owned entries
    let mut entries = profile_core::steam::load_shortcuts(vdf)?;

    // 3) Scan ROM roots
    let roots = vec![PathBuf::from("/home/ap/ROM")];
    let exts = profile_core::roms::common_rom_exts();
    let roms = profile_core::roms::scan_roms(&roots, &exts);

    // 4) Pick Flatpak RetroArch instance
    let insts = profile_core::retroarch::detect_instances();
    let flatpak = insts
    .iter()
    .find(|i| matches!(i.kind, profile_core::retroarch::RaKind::Flatpak))
    .expect("Flatpak RetroArch not detected");

    // 5) Patch in memory (no save) and print a report
    let mut changed = 0usize;
    let mut missing = Vec::new();

    for rom in &roms {
        let active = profile_core::profiles::active_cfg_path(&flatpak.saves, &rom.id);
        let mut found_for_this_rom = false;

        for sc in entries.iter_mut() {
            // Only consider shortcuts that target the selected RA instance (Flatpak)
            if !profile_core::steam::shortcut_targets_instance(sc, flatpak.kind) {
                // Uncomment for occasional diagnostics (avoid spamming):
                eprintln!("Skipping non-RA or other instance: exe='{}' opts='{}'", sc.exe, sc.launch_options);
                continue;
            }

            // Match by full path (exe + launch_options); avoids filename-only collisions
            if profile_core::steam::shortcut_refers_to_rom(sc, &rom.content_path) {
                found_for_this_rom = true;

                // Dry-run: mutate in-memory; ensure_config_flag_for_rom must be idempotent
                if profile_core::steam::ensure_config_flag_for_rom(sc, &flatpak, &rom.id) {
                    changed += 1;
                    println!("Would inject --config for '{}'", rom.label);
                    // Optionally show the new options:
                    // println!("  -> {}", sc.launch_options);
                }
            }
        }

        if !found_for_this_rom {
            missing.push(rom.id.clone());
        }
    }

    println!("Would change {} shortcuts", changed);
    println!("ROMs with no matching shortcut: {}", missing.len());
    Ok(())
}
