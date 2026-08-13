use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, create_dir_all},
    io,
    path::Path,
};
use tracing::{info, warn};

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub folders: BTreeMap<String, FolderInfo>,
    pub addons: BTreeMap<String, bool>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            folders: BTreeMap::new(),
            addons: BTreeMap::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct FolderInfo {
    pub path: String,
    pub expanded: bool,
}

impl Config {
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(s) => match serde_json::from_str::<Self>(&s) {
                Ok(config) => {
                    info!("Config loaded from {}", path.display());
                    config
                }
                Err(e) => {
                    warn!("Failed to parse config: {}, using default", e);
                    Config::default()
                }
            },
            Err(e) => {
                warn!(
                    "Config file not found at {}, using default: {}",
                    path.display(), e
                );
                Config::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().unwrap();
        create_dir_all(dir)?;
        let data = serde_json::to_string_pretty(self)?;
        fs::write(path, &data)?;
        info!("Config saved to {}", path.display());
        Ok(())
    }

    pub fn selected_count(&self) -> usize {
        self.addons.values().filter(|&&x| x).count()
    }

    pub fn total_count(&self) -> usize {
        self.addons.len()
    }
}
