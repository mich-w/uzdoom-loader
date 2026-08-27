use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc;

use crate::config::Config;
use crate::types::DEFAULT_CONFIG_FILE;

pub fn config_path(args: &crate::cli::AppArgs) -> PathBuf {
    if let Some(path) = &args.config {
        path.clone()
    } else {
        std::env::current_dir().unwrap_or_default().join(DEFAULT_CONFIG_FILE)
    }
}

pub fn build_launch_command(config: &Config, binary: &str, selected: &[(String, PathBuf)]) -> String {
    let pre_args: Vec<String> = shlex::split(&config.settings.pre_args).unwrap_or_default();
    let post_args: Vec<String> = shlex::split(&config.settings.post_args).unwrap_or_default();
    let paths: Vec<&PathBuf> = selected.iter().map(|(_, p)| p).collect();

    let (cmd_binary, cmd_pre_args): (&str, Vec<&str>) = if let Some(first) = pre_args.first() {
        if first == "prime-run" {
            (first, pre_args[1..].iter().map(|s| s.as_str()).collect())
        } else {
            (binary, pre_args.iter().map(|s| s.as_str()).collect())
        }
    } else {
        (binary, Vec::new())
    };

    let mut cmd = std::process::Command::new(cmd_binary);
    for arg in &cmd_pre_args {
        cmd.arg(*arg);
    }
    cmd.arg(binary);
    let has_paths = !paths.is_empty();
    if has_paths {
        for path in &paths {
            cmd.arg(path);
        }
        cmd.arg("-file");
        for path in &paths {
            cmd.arg(path);
        }
    }
    for arg in &post_args {
        cmd.arg(arg.as_str());
    }

    let mut parts = vec![cmd_binary.to_string()];
    parts.extend(cmd_pre_args.iter().map(|s| s.to_string()));
    parts.push(binary.to_string());
    if has_paths {
        for path in &paths {
            parts.push(format!("\"{}\"", path.display()));
        }
        parts.push("-file".to_string());
        for path in &paths {
            parts.push(format!("\"{}\"", path.display()));
        }
    }
    if !post_args.is_empty() {
        parts.push(config.settings.post_args.clone());
    }
    parts.join(" ")
}

pub fn spawn_game_process(
    config: &Config,
    binary: &str,
    selected: &[(String, PathBuf)],
    game_name: &str,
) -> mpsc::Receiver<(bool, String)> {
    let pre_args: Vec<String> = shlex::split(&config.settings.pre_args).unwrap_or_default();
    let post_args: Vec<String> = shlex::split(&config.settings.post_args).unwrap_or_default();
    let paths: Vec<&PathBuf> = selected.iter().map(|(_, p)| p).collect();

    let (cmd_binary, cmd_pre_args): (&str, Vec<&str>) = if let Some(first) = pre_args.first() {
        if first == "prime-run" {
            (first, pre_args[1..].iter().map(|s| s.as_str()).collect())
        } else {
            (binary, pre_args.iter().map(|s| s.as_str()).collect())
        }
    } else {
        (binary, Vec::new())
    };

    let mut cmd = std::process::Command::new(cmd_binary);
    for arg in &cmd_pre_args {
        cmd.arg(*arg);
    }
    cmd.arg(binary);
    let has_paths = !paths.is_empty();
    if has_paths {
        for path in &paths {
            cmd.arg(path);
        }
        cmd.arg("-file");
        for path in &paths {
            cmd.arg(path);
        }
    }
    for arg in &post_args {
        cmd.arg(arg.as_str());
    }

    let (tx, rx) = mpsc::channel();
    let tx_for_thread = tx.clone();

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let game_name_owned = game_name.to_string();
    std::thread::spawn(move || {
        match cmd.output() {
            Ok(output) => {
                let error_text = String::from_utf8_lossy(&output.stderr).to_string();
                let is_error = !error_text.is_empty() || !output.status.success();
                tx_for_thread.send((is_error, error_text)).ok();
            }
            Err(e) => {
                let err_output = format!("Failed to start {}:\n{}", game_name_owned, e);
                tx_for_thread.send((true, err_output)).ok();
            }
        }
    });

    rx
}
