use std::path::PathBuf;
use tracing::info;

use crate::config::AddonInfo;

pub fn import_from_files(file_paths: &[PathBuf]) -> crate::config::Config {
    let mut config = crate::config::Config::default();

    for file in file_paths {
        let filename = file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| file.to_string_lossy().to_string());

        info!("Processing file: {}", file.display());

        let resolved_path = crate::config::Config::resolve_addon_path(file.to_string_lossy().as_ref());
        if resolved_path != file.to_string_lossy().to_string() {
            info!("  Resolved: {}", resolved_path);
        }

        config.addons.insert(
            filename.clone(),
            AddonInfo {
                path: resolved_path,
                enabled: true,
            },
        );
        config.addon_order.push(filename);
    }

    info!("Import complete: {} addons from files", config.total_count());
    config
}
