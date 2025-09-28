use std::io::Read;
use std::path::PathBuf;
use std::{hash::Hasher, io::BufReader};

#[derive(Debug, Clone, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct GameId(pub String); // SHA1 hex of canonical ROM path

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RomEntry {
    pub id: GameId,
    pub label: String, // file_stem
    pub content_path: std::path::PathBuf,
}

pub fn common_rom_exts() -> std::collections::HashSet<&'static str> {
    use std::collections::HashSet;
    let mut exts: HashSet<&'static str> = HashSet::new();
    for e in [
        // Nintendo
        "nes", "sfc", "smc", "n64", "z64", "nds", "gba", "gbc", "gb", // Sega
        "md", "gen", "32x", "sms", "gg", // Disc/others
        "bin", "cue", "iso", "chd", "pbp", "pce", "sgx", "a26", "a78", "ws", "wsc", "ngp", "ngc",
    ] {
        exts.insert(e);
    }
    exts
}

pub fn save_rom_database(
    saves_root: &std::path::Path,
    mut roms: Vec<RomEntry>,
) -> anyhow::Result<()> {
    let file = rom_database_path(saves_root);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let bytes = serde_json::to_vec_pretty(&roms)?;

    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &file)?;
    Ok(())
}

pub fn load_rom_database(saves_root: &std::path::Path) -> anyhow::Result<Vec<RomEntry>> {
    let file = rom_database_path(saves_root);
    if !file.exists() {
        let rom_db: Vec<RomEntry> = Vec::new();
        Ok(rom_db)
    } else {
        let data = std::fs::read(&file)?;
        let rom_db: Vec<RomEntry> = serde_json::from_slice(&data)?;
        Ok(rom_db)
    }
}

fn rom_database_path(saves_root: &std::path::Path) -> std::path::PathBuf {
    saves_root.join("Profiles/_manager/rom_db.json")
}

fn compute_gxhash(path: std::path::PathBuf) -> std::io::Result<u64> {
    let file = std::fs::File::open(path)?;
    let file_size = file.metadata()?;
    let file_size = file_size.len();
    let mut reader = BufReader::new(file);
    let mut hasher = gxhash::GxHasher::default();
    let mut buf = [0u8; 128 * 1024];

    if file_size < 16 * 1024 * 1024 {
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.write(&buf[..n]);
        }
    } else {
        // If file is larger than 16 MiB, we only hash parts of it
        loop {
            let mut buf = [0u8; 16 * 1024];
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.write(&buf[..n]);
            let _ = reader.seek_relative(16*1024*1024 - n as i64);
        }
        hasher.write(&file_size.to_le_bytes());
    }

    Ok(hasher.finish())
}

pub fn game_id_for_content(path: &std::path::Path) -> std::io::Result<GameId> {
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    println!("Hashing {}", canon.display());
    let hash = compute_gxhash(canon)?;
    Ok(GameId(format!("{:x}", hash)))
}

pub fn scan_roms(
    roots: &[std::path::PathBuf],
    exts: &std::collections::HashSet<&str>,
    known: &Vec<RomEntry>,
) -> Vec<RomEntry> {
    use std::collections::HashSet;
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<RomEntry> = Vec::new();

    for root in roots {
        for e in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(Result::ok)
        {
            if e.file_type().is_file() {
                if let Some(ext) = e
                    .path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                {
                    if exts.contains(ext.as_str()) {
                        let canon = std::fs::canonicalize(e.path())
                            .unwrap_or_else(|_| e.path().to_path_buf());
                        let r = known.iter().find(|x| x.content_path == canon);
                        if r.is_some() {
                            out.push(r.unwrap().clone());
                            continue;
                        }
                        let canon_s = canon.as_os_str().to_string_lossy().to_string();
                        if seen.insert(canon_s.clone()) {
                            let id = game_id_for_content(&canon);
                            let id = id.expect("SOMETHING WENT SERIOUSLY WRONG WHILE HASHING");
                            let label = canon
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_string();
                            out.push(RomEntry {
                                id,
                                label,
                                content_path: canon,
                            });
                        }
                    }
                }
            }
        }
    }

    out.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    out
}

pub fn scan_roms_and_init_profiles(
    cfg: &crate::config::AppConfig,
    instances: &Vec<crate::retroarch::RaInstance>,
    selected_idx: &usize,
    known: &Vec<crate::roms::RomEntry>,
) -> anyhow::Result<(
    Vec<RomEntry>,
    std::collections::HashMap<crate::roms::GameId, crate::steam::IntegrationStatus>,
)> {
    let exts = crate::roms::common_rom_exts();
    let roots = crate::config::expanded_rom_roots(&cfg);
    let roms = crate::roms::scan_roms(&roots, &exts, &known);
    // store roms in self
    // Initialize profiles ONLY for ROMs that have a Steam shortcut
    let inst = &instances[*selected_idx];
    let mut integ: std::collections::HashMap<crate::roms::GameId, crate::steam::IntegrationStatus> =
        std::collections::HashMap::new();
    let map = crate::steam::map_roms_to_shortcuts(&roms, inst)?;
    integ = map.clone();
    for rom in &roms {
        let has_shortcut = map.get(&rom.id).map_or(false, |s| !s.hits.is_empty());
        if has_shortcut {
            crate::profiles::ensure_default_and_activate_if_missing(&inst, &rom)?;
        }
    }
    Ok((roms, integ))
}
