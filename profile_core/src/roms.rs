#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct GameId(pub String); // SHA1 hex of canonical ROM path

#[derive(Debug, Clone)]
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

pub fn game_id_for_content(path: &std::path::Path) -> GameId {
    use sha1::{Digest, Sha1};
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut hasher = Sha1::new();
    hasher.update(canon.as_os_str().to_string_lossy().as_bytes());
    GameId(format!("{:x}", hasher.finalize()))
}

pub fn scan_roms(
    roots: &[std::path::PathBuf],
    exts: &std::collections::HashSet<&str>,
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
                        let canon_s = canon.as_os_str().to_string_lossy().to_string();
                        if seen.insert(canon_s.clone()) {
                            let id = game_id_for_content(&canon);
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
