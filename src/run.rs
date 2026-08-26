use std::path::PathBuf;
use std::process::Command;
use tracing::info;

use crate::config::Config;
use crate::types::DEFAULT_CONFIG_FILE;

pub fn launch_uzdoom(config: &Config, prime: bool, game_exec: &str) {
    let game_name = if game_exec == "gzdoom" { "GZDoom" } else { "UZdoom" };

    let mut cmd = if prime {
        let mut c = Command::new("prime-run");
        c.arg(game_exec);
        c
    } else {
        Command::new(game_exec)
    };

    let selected: Vec<(String, PathBuf)> = config.get_ordered_enabled();

    let paths: Vec<&PathBuf> = selected.iter().map(|(_, p)| p).collect();
    for addon_path in &paths {
        cmd.arg(addon_path);
    }

    let file_names: Vec<String> = selected
        .iter()
        .map(|(_, p)| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        })
        .collect();

    cmd.arg("-file");
    for name in &file_names {
        cmd.arg(name);
    }

    let cmd_string = if prime {
        format!("prime-run {} {} -file {}",
            game_exec,
            paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "),
            file_names.join(" "))
    } else {
        format!("{} {} -file {}",
            game_exec,
            paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "),
            file_names.join(" "))
    };
    info!("Executing: {}", cmd_string);

    let mut child = cmd.spawn().unwrap_or_else(|_| {
        panic!("Failed to start {} ({} not found in PATH). Install {} or add it to your PATH.", game_name, game_exec, game_name);
    });
    let status = child.wait().expect(&format!("Failed to wait for {}", game_name));
    info!("{} exited with status: {}", game_name, status);
}

pub fn config_path(args: &crate::cli::AppArgs) -> PathBuf {
    if let Some(path) = &args.config {
        path.clone()
    } else {
        std::env::current_dir().unwrap_or_default().join(DEFAULT_CONFIG_FILE)
    }
}
