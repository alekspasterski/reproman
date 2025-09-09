#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AppConfig {
    pub version: u32,
    pub instance_kind: crate::retroarch::RaKind,
    pub rom_roots: Vec<String>,
    pub ui: UiPrefs,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct UiPrefs {
    pub fullscreen: bool,
    pub scale: Option<f32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        AppConfig {
            version: 1,
            instance_kind: crate::retroarch::RaKind::Native,
            rom_roots: Vec::new(),
            ui: UiPrefs::default(),
        }
    }
}

pub fn app_config_path(saves_root: &std::path::Path) -> std::path::PathBuf {
    saves_root.join("Profiles/_manager/app.json")
}

pub fn load_app_config(saves_root: &std::path::Path) -> anyhow::Result<AppConfig> {
    let cfg_path = app_config_path(saves_root);
    if !cfg_path.exists() {
        // First run for this instance
        let cfg = AppConfig::default();
        // Set the instance kind as a sanity check
        // (write it right before saving when you know the chosen instance)
        Ok(cfg)
    } else {
        let data = std::fs::read(&cfg_path)?;
        let cfg: AppConfig = serde_json::from_slice(&data)?;
        Ok(cfg)
    }
}

pub fn save_app_config(
    saves_root: &std::path::Path,
    mut cfg: AppConfig,
    instance_kind: crate::retroarch::RaKind,
) -> anyhow::Result<()> {
    // Stamp the instance kind we're saving for
    cfg.instance_kind = instance_kind;

    let cfg_path = app_config_path(saves_root);
    if let Some(parent) = cfg_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // Pretty JSON for readability
    let bytes = serde_json::to_vec_pretty(&cfg)?;

    // Atomic-ish write
    let tmp = cfg_path.with_extension("tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &cfg_path)?;
    Ok(())
}

fn select_instance_and_config() -> anyhow::Result<(crate::retroarch::RaInstance, AppConfig)> {
    let instances = crate::retroarch::detect_instances();
    // Pick Flatpak if both exist (for Steam Deck), else the only one
    let chosen = instances
        .iter()
        .find(|i| matches!(i.kind, crate::retroarch::RaKind::Flatpak))
        .or_else(|| instances.first())
        .ok_or_else(|| anyhow::anyhow!("No Retroarch instances found"))?;

    // If the other instance has an app.json and this one doesn't, consider asking user later.
    let cfg = load_app_config(&chosen.saves).unwrap_or_default();

    Ok((chosen.clone(), cfg))
}

pub fn expanded_rom_roots(cfg: &AppConfig) -> Vec<std::path::PathBuf> {
    cfg.rom_roots
        .iter()
        .map(|s| {
            shellexpand::full(s)
                .unwrap_or_else(|_| shellexpand::tilde(s))
                .into_owned()
        })
        .map(std::path::PathBuf::from)
        .collect()
}
