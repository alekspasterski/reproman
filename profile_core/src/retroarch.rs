#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum RaKind {
    Native,
    Flatpak,
}

#[derive(Debug, Clone)]
pub struct RaInstance {
    pub kind: RaKind,
    pub base: std::path::PathBuf,
    pub saves: std::path::PathBuf,
    pub states: std::path::PathBuf,
}

fn candidate_bases() -> Vec<(RaKind, std::path::PathBuf)> {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .expect("HOME not set");
    println!("HOME = {}", home.display());
    vec![
        (RaKind::Native, home.join(".config/retroarch")),
        (
            RaKind::Flatpak,
            home.join(".var/app/org.libretro.RetroArch/config/retroarch"),
        ),
    ]
}

fn parse_cfg_value(text: &str, key: &str) -> Option<String> {
    // Looks for lines like: key = "value"
    let prefix = format!("{key} = ");
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            let trimmed = rest.trim();
            // Trim quotes if present
            let val = trimmed.trim_matches('"').to_string();
            return Some(val);
        }
    }
    None
}

fn resolve_dir(
    base: &std::path::Path,
    cfg_value: Option<String>,
    default_sub: &str,
) -> std::path::PathBuf {
    match cfg_value {
        Some(v) if !v.is_empty() && v != "default" => {
            // Expand ~ and env vars if present; fall back to tilde-only.
            let expanded = shellexpand::full(&v)
                .unwrap_or_else(|_| shellexpand::tilde(&v))
                .into_owned();
            let p = std::path::PathBuf::from(expanded);
            if p.is_absolute() {
                p
            } else {
                base.join(p) // treat as relative to base
            }
        }
        _ => base.join(default_sub),
    }
}

pub fn detect_instances() -> Vec<RaInstance> {
    let mut out = Vec::new();

    for (kind, base) in candidate_bases() {
        let cfg = base.join("retroarch.cfg");
        println!("Checking if {} exists...", cfg.display());
        if !cfg.exists() {
            println!("{} does not exist.", cfg.display());
            continue;
        }
        println!("{} does exist.", cfg.display());

        let text = match std::fs::read_to_string(&cfg) {
            Ok(t) => t,
            Err(_) => continue,
        };

        let save_cfg = parse_cfg_value(&text, "savefile_directory");
        let state_cfg = parse_cfg_value(&text, "savestate_directory");

        let saves = resolve_dir(&base, save_cfg, "saves");
        let states = resolve_dir(&base, state_cfg, "states");

        out.push(RaInstance {
            kind,
            base: base.clone(),
            saves,
            states,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cfg_value_basic_and_trim_quotes() {
        let t = "savefile_directory = \"/tmp/saves\"\nfoo=bar\n";
        assert_eq!(parse_cfg_value(t, "savefile_directory"), Some("/tmp/saves".into()));
        assert_eq!(parse_cfg_value(t, "missing"), None);
    }

    #[test]
    fn resolve_dir_defaults_and_paths() {
        let base = std::path::Path::new("/home/user/.config/retroarch");
        let d = resolve_dir(base, None, "saves");
        assert!(d.ends_with("saves"));

        let r = resolve_dir(base, Some("relative/custom".into()), "saves");
        assert!(r.ends_with("relative/custom"));

        let abs = resolve_dir(base, Some("/var/tmp/ra_saves".into()), "saves");
        assert_eq!(abs.as_path(), std::path::Path::new("/var/tmp/ra_saves"));
    }
}
