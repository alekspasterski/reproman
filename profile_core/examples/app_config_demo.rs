fn main() -> anyhow::Result<()> {
    // Pick an instance (prefer Flatpak)
    let insts = profile_core::retroarch::detect_instances();
    let instance = insts.iter()
    .find(|i| matches!(i.kind, profile_core::retroarch::RaKind::Flatpak))
    .or_else(|| insts.first())
    .expect("No RetroArch instances found");

    // Load or default
    let mut cfg = profile_core::config::load_app_config(&instance.saves).unwrap_or_default();
    println!("Loaded config: {:?}", cfg);

    // Add a ROM root if empty (demo)
    if cfg.rom_roots.is_empty() {
        cfg.rom_roots.push("~/ROM".to_string());
        profile_core::config::save_app_config(&instance.saves, cfg.clone(), instance.kind)?;
        println!("Saved config to {}", profile_core::config::app_config_path(&instance.saves).display());
    }

    // Expand roots and print
    let roots = profile_core::config::expanded_rom_roots(&cfg);
    for r in roots {
        println!("Scanning root: {}", r.display());
    }
    Ok(())
}
