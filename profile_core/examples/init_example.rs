use profile_core::{profiles, roms, config, steam, retroarch};

fn main() -> anyhow::Result<()> {
    // 1) Choose instance (e.g., prefer Flatpak if present)
    let instances = crate::retroarch::detect_instances();
    let instance = instances.iter()
    .find(|i| matches!(i.kind, crate::retroarch::RaKind::Flatpak))
    .or_else(|| instances.first())
    .ok_or_else(|| anyhow::anyhow!("No RetroArch instances found"))?;

    // 2) Load config
    let cfg = crate::config::load_app_config(&instance.saves).unwrap_or_default();
    let roots = crate::config::expanded_rom_roots(&cfg);

    // 3) Scan
    let exts = crate::roms::common_rom_exts();
    let roms = crate::roms::scan_roms(&roots, &exts);

    // 4) Ensure defaults + active
    for rom in &roms {
        crate::profiles::ensure_default_and_activate_if_missing(&instance, rom)?;
    }

    // 5) Patch Steam (Steam closed; backups created)
    for vdf in crate::steam::find_shortcuts_files() {
        let report = crate::steam::patch_shortcuts_for_roms(&vdf, &roms, instance)?;
        eprintln!("Patched {} entries in {} ({} ROMs missing)", report.changed, vdf.display(), report.missing_roms.len());
    }
    Ok(())
}
