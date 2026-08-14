use std::path::PathBuf;
use std::process::Command;
use tracing::info;

use crate::config::Config;

pub fn launch_uzdoom(config: &Config, prime: bool) {
    let mut cmd = if prime {
        let mut c = Command::new("prime-run");
        c.arg("uzdoom");
        c
    } else {
        Command::new("uzdoom")
    };

    let selected: Vec<PathBuf> = config
        .addons
        .iter()
        .filter(|(_, addon)| addon.enabled)
        .filter_map(|(name, _)| config.get_path_by_name(name))
        .collect();

    for addon_path in &selected {
        cmd.arg(addon_path);
    }

    let file_names: Vec<String> = selected
        .iter()
        .map(|p| {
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
            selected.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "),
            file_names.join(" "))
    } else {
        format!("uzdoom {} -file {}",
            selected.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "),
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
        std::env::current_dir().unwrap_or_default().join("uzdoom-loader.json")
    }
}
