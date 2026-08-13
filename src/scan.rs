use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tracing::{debug, info};
use walkdir::WalkDir;

use crate::config::{Config, FolderInfo};
use crate::cli::AppArgs;

pub fn is_wad_pk3(path: &Path) -> bool {
    if let Some(ext) = path.extension() {
        let ext = ext.to_string_lossy().to_lowercase();
        ext == "wad" || ext == "pk3"
    } else {
        false
    }
}

pub fn is_hidden(entry: &walkdir::DirEntry) -> bool {
    entry.file_name().to_str().map(|s| s.starts_with('.')).unwrap_or(false)
}

pub fn scan_folder(path: &Path, base_prefix: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut result: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    debug!("Scanning folder: {} with prefix: {}", path.display(), base_prefix);

    let walker = WalkDir::new(path)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| !is_hidden(e))
        .filter_map(|e| e.ok());

    for entry in walker {
        let file_path = entry.path();
        if file_path.is_file() && is_wad_pk3(file_path) {
            let rel_path = file_path.strip_prefix(path).expect("prefix is parent");
            let full_key = format!("{}/{}", base_prefix, rel_path.display());
            let mut parts = rel_path.components();

            if let Some(_) = parts.next() {
                let folder_key = match parts.next() {
                    Some(comp) => comp.as_os_str().to_string_lossy().to_string(),
                    None => String::new(),
                };

                result.entry(folder_key).or_default().insert(full_key);
            }
        }
    }

    debug!("Scan found {} entries in {}", result.len(), path.display());
    result
}

pub fn import_files(args: &AppArgs) -> Config {
    let mut config = Config::default();
    let mut base_folders: Vec<&Path> = Vec::new();

    for file in &args.files {
        if let Some(parent) = file.parent() {
            let rel_parent = parent.strip_prefix(".").unwrap_or(parent);
            let folder_key = rel_parent.display().to_string();

            info!("Processing file: {}", file.display());
            info!("Parent folder key: {}", folder_key);

            if !base_folders.contains(&parent) {
                base_folders.push(parent);
            }

            let file_name = file
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let rel_path = rel_parent.join(&file_name).display().to_string();

            config.addons.insert(rel_path.clone(), true);
            info!("  Added addon: {} (selected)", rel_path);

            config.folders.entry(folder_key.clone()).or_insert_with(|| FolderInfo {
                path: folder_key,
                expanded: true,
            });
        }
    }

    for folder in &base_folders {
        let rel_folder = folder.strip_prefix(".").unwrap_or(folder);
        let folder_key = rel_folder.display().to_string();

        info!("Scanning base folder: {}", folder.display());

        let contents = scan_folder(folder, &folder_key);
        for (subfolder, files) in contents {
            let full_folder = if subfolder.is_empty() {
                folder_key.clone()
            } else {
                format!("{}/{}", folder_key, subfolder)
            };

            config.folders.entry(full_folder.clone()).or_insert_with(|| FolderInfo {
                path: full_folder,
                expanded: true,
            });

            for file in files {
                config.addons.entry(file).or_insert(false);
            }
        }
    }

    info!(
        "Import complete: {} addons from {} folders",
        config.total_count(),
        config.folders.len()
    );

    config
}
