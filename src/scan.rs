use std::path::PathBuf;
use tracing::info;

use crate::config::AddonInfo;

pub fn import_from_files(file_paths: &[PathBuf]) -> crate::config::Config {
    let mut config = crate::config::Config::default();

    for file in file_paths {
        info!("Processing file: {}", file.display());

        let resolved_path = crate::config::Config::resolve_addon_path(file.to_string_lossy().as_ref());
        if resolved_path != file.to_string_lossy() {
            info!("  Resolved: {}", resolved_path);
        }
        if config.key_for_path(&resolved_path).is_some() {
            continue;
        }

        config.addons.insert(
            resolved_path.clone(),
            AddonInfo {
                path: resolved_path.clone(),
                enabled: true,
            },
        );
        config.addon_order.push(resolved_path.clone());

        if let Some(parent) = std::path::Path::new(&resolved_path).parent() {
            let parent_str = parent.to_string_lossy().to_string();
            if !parent_str.is_empty() && !config.folders.contains_key(&parent_str) {
                config.folders.insert(parent_str.clone(), crate::config::FolderInfo { expanded: true, selected: false });
                info!("  Registered folder for rescanning: {}", parent_str);
            }
        }
    }

    info!("Import complete: {} addons from files", config.addons.len());

    let mut rescanned = config;
    rescanned.rescan_configured_folders();

    rescanned
}
