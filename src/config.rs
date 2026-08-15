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
    pub addon_order: Vec<String>,
    pub folders: BTreeMap<String, FolderInfo>,
    #[serde(default)]
    pub settings: Settings,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub show_suggestions: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_suggestions: true,
        }
    }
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
            addon_order: Vec::new(),
            folders: BTreeMap::new(),
            settings: Settings::default(),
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
                let mut rescanned = resolved;
                rescanned.rescan_configured_folders();
                if let Err(e) = rescanned.save(path) {
                    warn!("Failed to save resolved config: {}", e);
                }

                rescanned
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
        self.addon_order
            .iter()
            .filter(|n| self.addons.get(*n).map(|a| a.enabled).unwrap_or(false))
            .count()
    }

    pub fn total_count(&self) -> usize {
        self.addons.len()
    }

    pub fn toggle_addon_by_name(&mut self, name: &str) {
        if let Some(info) = self.addons.get_mut(name) {
            info.enabled = !info.enabled;
        }
    }

    pub fn delete_addon_by_name(&mut self, name: &str) {
        self.addons.remove(name);
        self.addon_order.retain(|n| n != name);
    }

    pub fn delete_folder(&mut self, folder_path: &str) {
        let addons_in_folder: Vec<String> = self
            .addon_order
            .iter()
            .filter(|name| {
                if let Some(addon) = self.addons.get(*name) {
                    if addon.path.is_empty() {
                        return false;
                    }
                    PathBuf::from(&addon.path)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string() == folder_path)
                        .unwrap_or(false)
                } else {
                    false
                }
            })
            .cloned()
            .collect();

        for name in &addons_in_folder {
            self.addons.remove(name);
            self.addon_order.retain(|n| n != name);
        }

        self.folders.remove(folder_path);
    }

    pub fn get_path_by_name(&self, name: &str) -> Option<PathBuf> {
        self.addons.get(name).map(|a| PathBuf::from(&a.path))
    }

    pub fn rescan_configured_folders(&mut self) {
        let configured_paths: Vec<String> = self.folders.keys().cloned().collect();

        if configured_paths.is_empty() {
            return;
        }

        let mut added = Vec::new();
        let mut already_known = Vec::new();

        for folder_path in &configured_paths {
            let canonical = match std::fs::canonicalize(folder_path) {
                Ok(p) => p,
                Err(e) => {
                    warn!("Cannot canonicalize folder {}: {}", folder_path, e);
                    continue;
                }
            };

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

                if self.addons.contains_key(&filename) {
                    already_known.push(filename);
                } else {
                    added.push((filename, path.to_string_lossy().to_string()));
                }
            }
        }

        for (name, path) in &added {
            info!("Adding new addon from folder: {} -> {}", name, path);
            self.addon_order.push(name.clone());
            self.addons.insert(
                name.clone(),
                AddonInfo {
                    path: path.clone(),
                    enabled: false,
                },
            );
        }

        if !already_known.is_empty() {
            info!("Folders rescan: {} already known, {} new", already_known.len(), added.len());
        } else if !added.is_empty() {
            info!("Folders rescan: {} new addons added", added.len());
        }
    }

    pub fn get_folder_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let mut seen_folders: std::collections::HashSet<String> = std::collections::HashSet::new();

        for addon_name in &self.addon_order {
            if let Some(addon) = self.addons.get(addon_name) {
                let folder_path = if addon.path.is_empty() {
                    "Root".to_string()
                } else {
                    PathBuf::from(&addon.path)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Root".to_string())
                };

                if !seen_folders.contains(&folder_path) {
                    names.push(folder_path.clone());
                    seen_folders.insert(folder_path);
                }
            }
        }

        for folder_path in self.folders.keys() {
            if !seen_folders.contains(folder_path) {
                names.push(folder_path.clone());
            }
        }

        names
    }

    pub fn get_folder_addons(&self, folder_path: &str) -> Vec<(String, bool)> {
        self.addon_order
            .iter()
            .filter_map(|name| {
                if let Some(info) = self.addons.get(name) {
                    let parent = PathBuf::from(&info.path)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string());
                    match folder_path {
                        "Root" => parent.map(|p| p.is_empty()).unwrap_or(false),
                        _ => parent == Some(folder_path.to_string()),
                    }
                    .then(|| (name.clone(), info.enabled))
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn get_flat_addons(&self) -> Vec<(String, bool)> {
        self.addon_order
            .iter()
            .filter_map(|name| {
                if let Some(info) = self.addons.get(name) {
                    let path = PathBuf::from(&info.path);
                    if let Some(parent) = path.parent() {
                        let s = parent.to_string_lossy().to_string();
                        let is_flat = s.is_empty() || s == "Root";
                        is_flat.then(|| (name.clone(), info.enabled))
                    } else {
                        Some((name.clone(), info.enabled))
                    }
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn get_ordered_enabled(&self) -> Vec<(String, PathBuf)> {
        self.addon_order
            .iter()
            .filter_map(|name| {
                self.addons
                    .get(name)
                    .filter(|a| a.enabled)
                    .map(|a| (name.clone(), PathBuf::from(&a.path)))
            })
            .collect()
    }

    pub fn set_folder_expanded(&mut self, folder_path: &str, expanded: bool) {
        self.folders.entry(folder_path.to_string()).and_modify(|f| f.expanded = expanded).or_insert_with(|| FolderInfo { expanded });
    }

    pub fn get_folder_expanded(&self, folder_path: &str) -> bool {
        self.folders
            .get(folder_path)
            .map(|f| f.expanded)
            .unwrap_or(false)
    }

    pub fn move_up(&mut self, name: &str) {
        if let Some(pos) = self.addon_order.iter().position(|n| n == name) {
            if pos > 0 {
                self.addon_order.swap(pos, pos - 1);
            }
        }
    }

    pub fn move_down(&mut self, name: &str) {
        if let Some(pos) = self.addon_order.iter().position(|n| n == name) {
            if pos < self.addon_order.len() - 1 {
                self.addon_order.swap(pos, pos + 1);
            }
        }
    }

    pub fn swap_groups(&mut self, group_a: &[String], group_b: &[String]) {
        if group_a.is_empty() || group_b.is_empty() {
            return;
        }

        let a_set: std::collections::HashSet<&str> = group_a.iter().map(|s| s.as_str()).collect();
        let b_set: std::collections::HashSet<&str> = group_b.iter().map(|s| s.as_str()).collect();

        let range_start = self.addon_order.iter().enumerate()
            .filter(|(_, n)| a_set.contains(n.as_str()) || b_set.contains(n.as_str()))
            .map(|(i, _)| i)
            .min()
            .unwrap();
        let range_end = self.addon_order.iter().enumerate()
            .filter(|(_, n)| a_set.contains(n.as_str()) || b_set.contains(n.as_str()))
            .map(|(i, _)| i)
            .max()
            .unwrap();

        let mut a_items: Vec<String> = Vec::new();
        let mut b_items: Vec<String> = Vec::new();
        let mut other_items: Vec<String> = Vec::new();

        for i in range_start..=range_end {
            let name = &self.addon_order[i];
            if a_set.contains(name.as_str()) {
                a_items.push(name.clone());
            } else if b_set.contains(name.as_str()) {
                b_items.push(name.clone());
            } else {
                other_items.push(name.clone());
            }
        }

        let a_first_pos = self.addon_order.iter()
            .position(|n| a_set.contains(n.as_str()))
            .unwrap();
        let b_first_pos = self.addon_order.iter()
            .position(|n| b_set.contains(n.as_str()))
            .unwrap();

        let mut new_order = Vec::new();
        if a_first_pos < b_first_pos {
            new_order.extend(b_items);
            new_order.extend(other_items);
            new_order.extend(a_items);
        } else {
            new_order.extend(a_items);
            new_order.extend(other_items);
            new_order.extend(b_items);
        }

        self.addon_order.splice(range_start..=range_end, new_order);
    }

    pub fn move_folder_up(&mut self, folder_name: &str) {
        let folder_addons: Vec<String> = self.get_folder_addons(folder_name)
            .into_iter()
            .map(|(n, _)| n)
            .collect();

        if folder_addons.is_empty() {
            return;
        }

        let first_pos = self.addon_order.iter().position(|n| folder_addons.contains(n)).unwrap();

        if first_pos == 0 {
            return;
        }

        let prev_folder = self.get_folder_at_position(first_pos - 1);
        if prev_folder == Some(folder_name.to_string()) {
            return;
        }

        let prev_folder_name = prev_folder.unwrap_or_else(|| "Root".to_string());
        let prev_addons: Vec<String> = self.get_folder_addons(&prev_folder_name)
            .into_iter()
            .map(|(n, _)| n)
            .collect();

        if prev_addons.is_empty() {
            return;
        }

        let folder_positions: Vec<usize> = self.addon_order.iter().enumerate()
            .filter(|(_, n)| folder_addons.contains(n))
            .map(|(i, _)| i)
            .collect();
        let prev_positions: Vec<usize> = self.addon_order.iter().enumerate()
            .filter(|(_, n)| prev_addons.contains(n))
            .map(|(i, _)| i)
            .collect();

        let range_start = *folder_positions.iter().min().unwrap().min(prev_positions.iter().min().unwrap());
        let range_end = *folder_positions.iter().max().unwrap().max(prev_positions.iter().max().unwrap());

        let mut folder_items: Vec<String> = Vec::new();
        let mut prev_items: Vec<String> = Vec::new();
        let mut other_items: Vec<String> = Vec::new();

        for &i in &folder_positions {
            folder_items.push(self.addon_order[i].clone());
        }
        for &i in &prev_positions {
            prev_items.push(self.addon_order[i].clone());
        }
        for i in range_start..=range_end {
            if !folder_positions.contains(&i) && !prev_positions.contains(&i) {
                other_items.push(self.addon_order[i].clone());
            }
        }

        let mut new_order = Vec::new();
        new_order.extend(folder_items);
        new_order.extend(other_items);
        new_order.extend(prev_items);

        self.addon_order[range_start..=range_end].swap_with_slice(&mut new_order);
    }

    pub fn move_folder_down(&mut self, folder_name: &str) {
        let folder_addons: Vec<String> = self.get_folder_addons(folder_name)
            .into_iter()
            .map(|(n, _)| n)
            .collect();

        if folder_addons.is_empty() {
            return;
        }

        let last_pos = self.addon_order.iter().rposition(|n| folder_addons.contains(n)).unwrap();

        if last_pos == self.addon_order.len() - 1 {
            return;
        }

        let next_folder = self.get_folder_at_position(last_pos + 1);
        if next_folder == Some(folder_name.to_string()) {
            return;
        }

        let next_folder_name = next_folder.unwrap_or_else(|| "Root".to_string());
        let next_addons: Vec<String> = self.get_folder_addons(&next_folder_name)
            .into_iter()
            .map(|(n, _)| n)
            .collect();

        if next_addons.is_empty() {
            return;
        }

        let folder_positions: Vec<usize> = self.addon_order.iter().enumerate()
            .filter(|(_, n)| folder_addons.contains(n))
            .map(|(i, _)| i)
            .collect();
        let next_positions: Vec<usize> = self.addon_order.iter().enumerate()
            .filter(|(_, n)| next_addons.contains(n))
            .map(|(i, _)| i)
            .collect();

        let range_start = *folder_positions.iter().min().unwrap().min(next_positions.iter().min().unwrap());
        let range_end = *folder_positions.iter().max().unwrap().max(next_positions.iter().max().unwrap());

        let mut folder_items: Vec<String> = Vec::new();
        let mut next_items: Vec<String> = Vec::new();
        let mut other_items: Vec<String> = Vec::new();

        for &i in &folder_positions {
            folder_items.push(self.addon_order[i].clone());
        }
        for &i in &next_positions {
            next_items.push(self.addon_order[i].clone());
        }
        for i in range_start..=range_end {
            if !folder_positions.contains(&i) && !next_positions.contains(&i) {
                other_items.push(self.addon_order[i].clone());
            }
        }

        let mut new_order = Vec::new();
        new_order.extend(next_items);
        new_order.extend(other_items);
        new_order.extend(folder_items);

        self.addon_order[range_start..=range_end].swap_with_slice(&mut new_order);
    }

    fn get_folder_at_position(&self, pos: usize) -> Option<String> {
        let name = self.addon_order.get(pos)?;
        if let Some(addon) = self.addons.get(name) {
            if let Some(parent) = PathBuf::from(&addon.path).parent() {
                let folder = parent.to_string_lossy().to_string();
                if folder.is_empty() {
                    Some("Root".to_string())
                } else {
                    Some(folder)
                }
            } else {
                None
            }
        } else {
            None
        }
    }

    pub fn toggle_show_suggestions(&mut self, path: &Path) -> io::Result<()> {
        self.settings.show_suggestions = !self.settings.show_suggestions;
        self.save(path)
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
        let mut new_order = Vec::new();

        for name in &self.addon_order {
            if let Some(addon) = self.addons.get(name) {
                let path = PathBuf::from(&addon.path);
                if path.is_file() {
                    new_addons.insert(name.clone(), addon.clone());
                    new_order.push(name.clone());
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
                            new_order.push(name.clone());
                            continue;
                        }
                    }
                    warn!("  Could not resolve via fd, keeping original path");
                    new_addons.insert(name.clone(), addon.clone());
                    new_order.push(name.clone());
                }
            }
        }

        Config {
            addons: new_addons,
            addon_order: new_order,
            folders: self.folders.clone(),
            settings: self.settings.clone(),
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
        let mut new_addons = Vec::new();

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
                    self.addon_order.push(filename.clone());
                    new_addons.push((filename, path.to_string_lossy().to_string()));
                }
            }
        }

        for (name, path) in new_addons {
            self.addons.insert(
                name,
                AddonInfo {
                    path,
                    enabled: false,
                },
            );
        }
    }
}
