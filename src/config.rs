use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::types::{ADDON_EXTENSIONS, SCAN_EXCLUDE_DIRS};

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub addons: BTreeMap<String, AddonInfo>,
    pub addon_order: Vec<String>,
    pub folders: BTreeMap<String, FolderInfo>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub missing_addons: Vec<String>,
    #[serde(default)]
    pub missing_scan_paths: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub show_suggestions: bool,
    #[serde(default)]
    pub pre_args: String,
    #[serde(default)]
    pub post_args: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_suggestions: true,
            pre_args: String::new(),
            post_args: String::new(),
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
    #[serde(default)]
    pub selected: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            addons: BTreeMap::new(),
            addon_order: Vec::new(),
            folders: BTreeMap::new(),
            settings: Settings::default(),
            missing_addons: Vec::new(),
            missing_scan_paths: Vec::new(),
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

                let mut loaded = config;
                loaded.rescan_configured_folders();
                loaded.check_addon_paths();

                loaded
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

    pub fn check_addon_paths(&mut self) {
        let mut missing = Vec::new();
        for (name, addon) in &self.addons {
            if !Path::new(&addon.path).exists() {
                missing.push(name.clone());
            }
        }
        self.missing_addons = missing;

        let mut missing_paths = Vec::new();
        for folder_path in self.folders.keys() {
            if !Path::new(folder_path).exists() {
                missing_paths.push(folder_path.clone());
            }
        }
        self.missing_scan_paths = missing_paths;
    }

    pub fn clear_missing_addons(&mut self) {
        let mut addons_to_remove = Vec::new();
        for name in &self.missing_addons {
            if self.addons.contains_key(name) {
                addons_to_remove.push(name.clone());
                self.addon_order.retain(|n| n != name);
                self.addons.remove(name);
            }
        }
        self.missing_addons.clear();

        let scan_path_count = self.missing_scan_paths.len();
        for path in &self.missing_scan_paths {
            self.folders.remove(path);
        }
        self.missing_scan_paths.clear();

        info!("Removed {} missing addons and {} missing scan paths from config", addons_to_remove.len(), scan_path_count);
    }

    pub fn rescan_missing_with_fd(&mut self, cancel: &Arc<AtomicBool>) -> String {
        let total = self.missing_addons.len();
        let mut results = String::new();
        let mut found = 0usize;
        let mut not_found = 0usize;
        let mut still_missing = Vec::new();

        for name in self.missing_addons.iter() {
            if cancel.load(Ordering::SeqCst) {
                results.push_str("\nScan interrupted by user.\n");
                break;
            }

            if let Some(_addon) = self.addons.get(name) {
                results.push_str(&format!("Rescanning: {}...\n", name));
                if let Some(new_path) = Self::search_with_fd(name) {
                    results.push_str(&format!("  Found: {}\n", new_path.display()));
                    if let Some(info) = self.addons.get_mut(name) {
                        info.path = new_path.to_string_lossy().to_string();
                    }
                    found += 1;
                } else {
                    results.push_str("  Not found\n");
                    not_found += 1;
                    still_missing.push(name.clone());
                }
            }
        }

        self.missing_addons = still_missing;

        if results.contains("interrupted") {
            // Do nothing, already added message
        } else if total == 0 {
            results.push_str("No missing addons to rescan.\n");
        } else if not_found == 0 {
            results.push_str(&format!("\nRescan complete: {found}/{total} addons found.\n"));
        } else {
            results.push_str(&format!("\nRescan complete: {found}/{total} found, {not_found} still missing.\n"));
        }

        results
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

            let addons = Self::scan_folder_for_addons(&canonical);
            for (filename, path) in addons {
                if self.addons.contains_key(&filename) {
                    already_known.push(filename);
                } else {
                    added.push((filename, path));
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

    fn scan_folder_for_addons(folder: &std::path::Path) -> Vec<(String, String)> {
        walkdir::WalkDir::new(folder)
            .min_depth(1)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_str().unwrap_or("");
                !name.starts_with('.') && !SCAN_EXCLUDE_DIRS.contains(&name)
            })
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_type().is_file()
                && ADDON_EXTENSIONS.contains(
                    &e.path().extension().map(|ext| ext.to_string_lossy().to_lowercase()).as_deref().unwrap_or("")
                )
            })
            .map(|entry| {
                let path = entry.path();
                let filename = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                (filename, path.to_string_lossy().to_string())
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
        self.folders.entry(folder_path.to_string()).and_modify(|f| f.expanded = expanded).or_insert_with(|| FolderInfo { expanded, selected: false });
    }

    pub fn get_folder_expanded(&self, folder_path: &str) -> bool {
        self.folders
            .get(folder_path)
            .map(|f| f.expanded)
            .unwrap_or(false)
    }

    pub fn toggle_folder_selection(&mut self, folder_path: &str) {
        if let Some(folder) = self.folders.get_mut(folder_path) {
            folder.selected = !folder.selected;
        }
    }

    pub fn toggle_addons_in_folder(&mut self, folder_path: &str) {
        let addon_names: Vec<String> = self
            .addon_order
            .iter()
            .filter(|name| {
                self.addons
                    .get(*name)
                    .map(|a| {
                        PathBuf::from(&a.path)
                            .parent()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default()
                            == folder_path
                    })
                    .unwrap_or(false)
            })
            .cloned()
            .collect();

        if addon_names.is_empty() {
            return;
        }

        let all_enabled = addon_names
            .iter()
            .all(|name| self.addons.get(name).map(|a| a.enabled).unwrap_or(false));

        for name in addon_names {
            let current_state = self.addons.get(&name).map(|a| a.enabled).unwrap_or(false);
            if current_state != !all_enabled {
                self.addons.get_mut(&name).unwrap().enabled = !all_enabled;
            }
        }
    }

    pub fn select_all_folders(&mut self) {
        for folder in self.folders.values_mut() {
            folder.selected = true;
        }
    }

    pub fn deselect_all_folders(&mut self) {
        for folder in self.folders.values_mut() {
            folder.selected = false;
        }
    }

    pub fn selected_folder_count(&self) -> usize {
        self.folders.values().filter(|f| f.selected).count()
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

    #[allow(dead_code)]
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
            missing_addons: self.missing_addons.clone(),
            missing_scan_paths: self.missing_scan_paths.clone(),
        }
    }

    fn search_with_fd(filename: &str) -> Option<PathBuf> {
        let home_dir = std::env::var("HOME").ok()?;

        let results = crate::utils::list_files(
            std::path::Path::new(&home_dir),
            filename,
            &[],
            10,
        );

        for line in results {
            let path = PathBuf::from(&line);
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
                .or_insert_with(|| FolderInfo { expanded: true, selected: false });

            let addons = Self::scan_folder_for_addons(&canonical);
            for (filename, path) in addons {
                if !self.addons.contains_key(&filename) {
                    self.addon_order.push(filename.clone());
                    self.addons.insert(
                        filename.clone(),
                        AddonInfo {
                            path,
                            enabled: false,
                        },
                    );
                }
            }
        }
    }
}
