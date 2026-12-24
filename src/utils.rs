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

/// Whether the file has one of `extensions` (lowercase, without the dot), in any case.
pub fn has_extension(path: &std::path::Path, extensions: &[&str]) -> bool {
    path.extension().is_some_and(|e| extensions.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// A file size like `1.4 MB` (steps of 1024).
pub fn format_size(bytes: u64) -> String {
    let mut size = bytes as f64;
    for unit in ["bytes", "KB", "MB"] {
        if size < 1024.0 {
            return if unit == "bytes" { format!("{} bytes", bytes) } else { format!("{:.1} {}", size, unit) };
        }
        size /= 1024.0;
    }
    format!("{:.1} GB", size)
}

/// `1 addon`, `2 addons`: a number with its noun.
pub fn count_of(n: usize, noun: &str) -> String {
    format!("{} {}{}", n, noun, plural_s(n))
}

/// `""` for one, `"s"` for any other number.
pub fn plural_s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// Check if a command is available (see `find_in_path`).
pub fn is_command_available(command: &str) -> bool {
    find_in_path(command).is_some()
}

/// List entries of `search_base` (not recursive) whose names start with `pattern`, ignoring case.
/// Directories (including symlinks to directories) get a trailing `/`.
pub fn list_files(search_base: &std::path::Path, pattern: &str) -> Vec<String> {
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
    }
    result
}

/// The executable to launch: `--exec` for this run, else the one chosen in Launch Options, else the
/// first installed engine (`engine::detect_engines`). Any of them may be a `flatpak:<app id>`.
pub fn resolve_game_exec(cli: Option<&str>, configured: &str) -> String {
    if let Some(exec) = cli.map(str::trim).filter(|e| !e.is_empty()) {
        if crate::engine::locate(exec).is_none() {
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

/// First installed engine: by `KNOWN_ENGINES` order, native before Flatpak before Snap (`uzdoom` if
/// none is installed).
pub fn auto_detect_game_exec() -> String {
    crate::engine::detect_engines()
        .into_iter()
        .next()
        .map_or_else(|| KNOWN_ENGINES[0].to_string(), |e| e.exec)
}

/// Display name for an executable: "UZDoom", "GZDoom", ... (also for a Flatpak app id such as
/// `flatpak:org.zdoom.UZDoom`), or its file name.
pub fn engine_name(exec: &str) -> String {
    let exec = exec.trim();
    let exec = exec.strip_prefix(crate::engine::FLATPAK_PREFIX).unwrap_or(exec);
    let file = std::path::Path::new(exec)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| exec.to_string());
    let lower = file.to_lowercase();
    match crate::engine::flatpak_engine(&file).unwrap_or(&lower) {
        "uzdoom" => "UZDoom".to_string(),
        "gzdoom" => "GZDoom".to_string(),
        "vkdoom" => "VKDoom".to_string(),
        "lzdoom" => "LZDoom".to_string(),
        _ => file,
    }
}
