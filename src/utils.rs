//! Utility functions for the uzdoom-loader application

/// Engines that take the GZDoom command line (`-iwad`, `-file`, `-skill`, `-warp`), in auto-detect order.
pub const KNOWN_ENGINES: &[&str] = &["uzdoom", "gzdoom", "vkdoom", "lzdoom"];

/// Where `command` would run from: a path containing `/` is used as is, a bare name is looked up in
/// `PATH`. Only executable files count.
pub fn find_in_path(command: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let is_executable = |p: &std::path::Path| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if command.is_empty() {
        return None;
    }
    if command.contains('/') {
        let path = crate::input::expand_path(command);
        return is_executable(&path).then_some(path);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(command))
        .find(|p| is_executable(p))
}

/// Entries of a configured `walker`, skipping hidden (`.`-prefixed) and trash directories below its
/// root, and unreadable entries.
pub fn walk_visible(walker: walkdir::WalkDir) -> impl Iterator<Item = walkdir::DirEntry> {
    walker
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0 || {
                let name = e.file_name().to_str().unwrap_or("");
                !name.starts_with('.') && !crate::types::SCAN_EXCLUDE_DIRS.contains(&name)
            }
        })
        .filter_map(Result::ok)
}

/// Check if a command is available (see `find_in_path`).
pub fn is_command_available(command: &str) -> bool {
    find_in_path(command).is_some()
}

/// List entries of `search_base` (not recursive) whose names start with `pattern`, ignoring case.
/// Directories (including symlinks to directories) get a trailing `/`.
pub fn list_files(search_base: &std::path::Path, pattern: &str, max_results: usize) -> Vec<String> {
    let mut result = Vec::new();
    let pattern_lower = pattern.to_lowercase();

    let dir = walkdir::WalkDir::new(search_base)
        .max_depth(1)
        .min_depth(1)
        .sort_by_file_name();

    for entry in dir.into_iter().filter_map(|e| e.ok()) {
        let file_name = entry.file_name().to_string_lossy();
        if !file_name.to_lowercase().starts_with(&pattern_lower) {
            continue;
        }

        if entry.path().is_dir() {
            result.push(format!("{}/", file_name));
        } else {
            result.push(file_name.to_string());
        }

        if result.len() >= max_results {
            break;
        }
    }
    result
}

/// The executable to launch: `--exec` for this run, else the one chosen in Launch Options, else the
/// first installed engine from `KNOWN_ENGINES`.
pub fn resolve_game_exec(cli: Option<&str>, configured: &str) -> String {
    if let Some(exec) = cli.map(str::trim).filter(|e| !e.is_empty()) {
        if !is_command_available(exec) {
            tracing::warn!("--exec {} was not found; trying it anyway", exec);
        }
        return exec.to_string();
    }
    let configured = configured.trim();
    if !configured.is_empty() {
        return configured.to_string();
    }
    auto_detect_game_exec()
}

/// First installed engine from `KNOWN_ENGINES` (`uzdoom` if none is installed).
pub fn auto_detect_game_exec() -> String {
    KNOWN_ENGINES
        .iter()
        .find(|e| is_command_available(e))
        .unwrap_or(&KNOWN_ENGINES[0])
        .to_string()
}

/// Display name for an executable: "UZDoom", "GZDoom", ... or its file name.
pub fn engine_name(exec: &str) -> String {
    let file = std::path::Path::new(exec)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| exec.to_string());
    match file.to_lowercase().as_str() {
        "uzdoom" => "UZDoom".to_string(),
        "gzdoom" => "GZDoom".to_string(),
        "vkdoom" => "VKDoom".to_string(),
        "lzdoom" => "LZDoom".to_string(),
        _ => file,
    }
}
