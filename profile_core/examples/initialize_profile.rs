use profile_core::{profiles::ensure_default_profile, roms::{game_id_for_content, RomEntry}};

fn main() -> anyhow::Result<()> {
    // 1) Detect instances
    let inst = profile_core::retroarch::detect_instances();
    let first_instance = inst.last();
    let instance = match first_instance {
        Some(v) => {
            println!("Found instance {}", v.base.display());
            v},
        None => {
            println!("No instances found!");
            std::process::exit(1);
        }
    };
    // 2) Scan for a ROM and build a ROMEntry
    let rom_path = std::path::Path::new("/home/ap/ROM/Super Mario 64 (USA).n64");
    let rom_id = game_id_for_content(rom_path);
    let rom_label = rom_path.file_stem().unwrap().to_str().unwrap().to_string();
    let rom = RomEntry { id: rom_id, label: rom_label, content_path: rom_path.to_path_buf() };
    // 3) Initialize a default profile for the ROM
    let result = ensure_default_profile(&instance.saves, &instance.states, &rom);
    let active = profile_core::profiles::active_cfg_path(&instance.saves, &rom.id);
    let default_dir = profile_core::profiles::profile_dir(&instance.saves, &rom.id, "Default");
    profile_core::profiles::write_active_cfg_atomic(&active, &default_dir)?;
    println!("Wrote per-game active.cfg at {}", active.display());
    result
}
