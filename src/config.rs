use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub addons: BTreeMap<String, AddonInfo>,
    pub folders: BTreeMap<String, FolderInfo>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AddonInfo {
    pub path: String,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct FolderInfo {
    pub expanded: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            addons: BTreeMap::new(),
            folders: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(s) => {
                info!("Config loaded from {}", path.display());
                let config: Self = match serde_json::from_str(&s) {
                    Ok(c) => c,
                    Err(e) => {
                        warn!("Failed to parse config: {}, using default", e);
                        return Config::default();
                    }
                };

                let resolved = config.resolve_paths();
                if let Err(e) = resolved.save(path) {
                    warn!("Failed to save resolved config: {}", e);
                }

                resolved
            }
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
        fs::create_dir_all(dir)?;
        let data = serde_json::to_string_pretty(self)?;
        fs::write(path, &data)?;
        info!("Config saved to {}", path.display());
        Ok(())
    }

    pub fn selected_count(&self) -> usize {
        self.addons.values().filter(|a| a.enabled).count()
    }

    pub fn total_count(&self) -> usize {
        self.addons.len()
    }

    pub fn toggle_addon_by_name(&mut self, name: &str) {
        if let Some(info) = self.addons.get_mut(name) {
            info.enabled = !info.enabled;
        }
    }

    pub fn get_path_by_name(&self, name: &str) -> Option<PathBuf> {
        self.addons.get(name).map(|a| PathBuf::from(&a.path))
    }

    pub fn get_folder_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for addon in self.addons.values() {
            if let Some(parent) = PathBuf::from(&addon.path).parent() {
                let folder_path = parent.to_string_lossy().to_string();
                if !names.contains(&folder_path) {
                    names.push(folder_path);
                }
            }
        }
        names.sort();
        names
    }

    pub fn get_folder_addons(&self, folder_path: &str) -> Vec<(String, bool)> {
        self.addons
            .iter()
            .filter(|(_, info)| {
                if let Some(parent) = PathBuf::from(&info.path).parent() {
                    parent.to_string_lossy().to_string() == folder_path
                } else {
                    false
                }
            })
            .map(|(name, info)| (name.clone(), info.enabled))
            .collect()
    }

    pub fn get_flat_addons(&self) -> Vec<(String, bool)> {
        self.addons
            .iter()
            .filter(|(_, info)| {
                PathBuf::from(&info.path).parent()
                    .map(|p| p.to_string_lossy().to_string().is_empty())
                    .unwrap_or(false)
            })
            .map(|(name, info)| (name.clone(), info.enabled))
            .collect()
    }

    pub fn set_folder_expanded(&mut self, folder_path: &str, expanded: bool) {
        self.folders
            .entry(folder_path.to_string())
            .or_insert_with(|| FolderInfo { expanded });
    }

    pub fn get_folder_expanded(&self, folder_path: &str) -> bool {
        self.folders
            .get(folder_path)
            .map(|f| f.expanded)
            .unwrap_or(false)
    }

    pub fn resolve_addon_path(path: &str) -> String {
        let pb = PathBuf::from(path);
        if pb.is_file() {
            return pb.to_string_lossy().to_string();
        }

        if let Some(filename) = pb.file_name() {
            let filename_str = filename.to_string_lossy().to_string();
            if let Some(resolved) = Self::search_with_fd(&filename_str) {
                return resolved.to_string_lossy().to_string();
            }
        }

        path.to_string()
    }

    fn resolve_paths(&self) -> Config {
        let mut new_addons = BTreeMap::new();

        for (name, addon) in &self.addons {
            let path = PathBuf::from(&addon.path);
            if path.is_file() {
                new_addons.insert(name.clone(), addon.clone());
            } else {
                warn!("Addon not found: {} (was: {})", name, path.display());
                if let Some(filename) = path.file_name() {
                    let filename_str = filename.to_string_lossy().to_string();
                    if let Some(resolved) = Self::search_with_fd(&filename_str) {
                        info!("  Resolved via fd: {}", resolved.display());
                        new_addons.insert(name.clone(), AddonInfo {
                            path: resolved.to_string_lossy().to_string(),
                            enabled: addon.enabled,
                        });
                        continue;
                    }
                }
                warn!("  Could not resolve via fd, keeping original path");
                new_addons.insert(name.clone(), addon.clone());
            }
        }

        Config {
            addons: new_addons,
            folders: self.folders.clone(),
        }
    }

    fn search_with_fd(filename: &str) -> Option<PathBuf> {
        let home_dir = std::env::var("HOME").ok()?;

        let output = Command::new("fd")
            .args([
                "--no-ignore",
                "--hidden",
                "--type", "f",
                "--exclude", "target",
                "--exclude", ".git",
                "--exclude", ".Trash",
                "--exclude", ".Trash-*",
                "--exclude", "Trash",
                "--exclude", "trash",
                "--exclude", "npm",
                "--exclude", ".cache",
                "--fixed-strings",
                filename,
                &home_dir,
            ])
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let path = PathBuf::from(line);
            if !line.is_empty() && path.is_file() {
                return Some(path);
            }
        }

        None
    }

    pub fn add_folders(&mut self, folder_paths: &[PathBuf]) {
        for folder in folder_paths {
            let canonical = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
            let folder_str = canonical.to_string_lossy().to_string();

            self.folders.entry(folder_str.clone())
                .or_insert_with(|| FolderInfo { expanded: true });

            let entries = walkdir::WalkDir::new(&canonical)
                .min_depth(1)
                .into_iter()
                .filter_entry(|e| {
                    let name = e.file_name().to_str().unwrap_or("");
                    !name.starts_with('.') && name != "target"
                })
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.file_type().is_file()
                    && matches!(
                        e.path().extension().map(|ext| ext.to_string_lossy().to_lowercase()).as_deref(),
                        Some("wad" | "pk3")
                    )
                });

            for entry in entries {
                let path = entry.path();
                let filename = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());

                if !self.addons.contains_key(&filename) {
                    self.addons.insert(
                        filename,
                        AddonInfo {
                            path: path.to_string_lossy().to_string(),
                            enabled: false,
                        },
                    );
                }
            }
        }
    }
}
