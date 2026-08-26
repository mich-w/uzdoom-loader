/// Utility functions for the uzdoom-loader application

/// Check if a command is available in the system PATH
pub fn is_command_available(command: &str) -> bool {
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let full_path = dir.join(command);
            if full_path.is_file() && full_path.exists() {
                return true;
            }
        }
    }
    std::process::Command::new("which")
        .arg(command)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Determine which game executable to use based on explicit flag or auto-detection
pub fn resolve_game_exec(exec_flag: Option<&str>) -> &'static str {
    match exec_flag {
        Some("gzdoom") => {
            tracing::info!("Using explicitly specified gzdoom executable");
            "gzdoom"
        }
        Some("uzdoom") => {
            tracing::info!("Using explicitly specified uzdoom executable");
            "uzdoom"
        }
        Some(other) => {
            tracing::warn!("Unknown executable '{}', falling back to auto-detection", other);
            auto_detect_game_exec()
        }
        None => auto_detect_game_exec(),
    }
}

fn auto_detect_game_exec() -> &'static str {
    if is_command_available("uzdoom") {
        tracing::trace!("Auto-detected uzdoom in PATH");
        "uzdoom"
    } else if is_command_available("gzdoom") {
        tracing::trace!("uzdoom not found, falling back to gzdoom");
        "gzdoom"
    } else {
        tracing::warn!("Neither uzdoom nor gzdoom found in PATH");
        "uzdoom"
    }
}
