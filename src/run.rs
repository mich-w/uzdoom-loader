use std::path::PathBuf;
use std::process::Command;
use tracing::info;

use crate::config::Config;
use crate::types::DEFAULT_CONFIG_FILE;

pub fn launch_uzdoom(config: &Config, prime: bool) {
    let mut cmd = if prime {
        let mut c = Command::new("prime-run");
        c.arg("uzdoom");
        c
    } else {
        Command::new("uzdoom")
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
        format!("prime-run uzdoom {} -file {}",
            paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "),
            file_names.join(" "))
    } else {
        format!("uzdoom {} -file {}",
            paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "),
            file_names.join(" "))
    };
    info!("Executing: {}", cmd_string);

    let mut child = cmd.spawn().expect("Failed to start Uzdoom");
    let status = child.wait().expect("Failed to wait for Uzdoom");
    info!("Uzdoom exited with status: {}", status);
}

pub fn config_path(args: &crate::cli::AppArgs) -> PathBuf {
    if let Some(path) = &args.config {
        path.clone()
    } else {
        std::env::current_dir().unwrap_or_default().join(DEFAULT_CONFIG_FILE)
    }
}
