use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: cargo run -p profile_core --example scan_roms -- <ROM_ROOT> [MORE_ROOTS]");
        return;
    }
    let roots: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
    let exts = profile_core::roms::common_rom_exts();
    let roms = profile_core::roms::scan_roms(&roots, &exts);
    println!("Found {} ROMs", roms.len());
    for r in roms.iter().take(20) {
        println!("- {} [{}]", r.label, r.content_path.display());
    }
    if roms.len() > 20 {
        println!("... (showing 20 of {})", roms.len());
    }
}
