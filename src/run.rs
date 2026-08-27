use std::io::BufRead;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;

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
) -> (mpsc::Receiver<(bool, String)>, mpsc::Receiver<String>) {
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

    let (error_tx, error_rx) = mpsc::channel();
    let (output_tx, output_rx) = mpsc::channel();
    let output_tx_for_error = output_tx.clone();

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let game_name_owned = game_name.to_string();
    thread::spawn(move || {
        match cmd.spawn() {
            Ok(mut child) => {
                let stdout = child.stdout.take().expect("failed to take stdout");
                let stderr = child.stderr.take().expect("failed to take stderr");

                let output_tx1 = output_tx.clone();
                let output_tx2 = output_tx.clone();

                thread::spawn(move || {
                    let reader = std::io::BufReader::new(stdout);
                    for line in reader.lines() {
                        match line {
                            Ok(l) => {
                                let _ = output_tx1.send(l);
                            }
                            Err(_) => break,
                        }
                    }
                });

                let reader = std::io::BufReader::new(stderr);
                for line in reader.lines() {
                    match line {
                        Ok(l) => {
                            let _ = output_tx2.send(l.clone());
                            let _ = error_tx.send((false, l));
                        }
                        Err(_) => break,
                    }
                }

                let status = child.wait();
                match status {
                    Ok(s) => {
                        if !s.success() {
                            let _ = error_tx.send((true, format!("{} exited with status {:?}", game_name_owned, s)));
                        } else {
                            let _ = error_tx.send((false, format!("{} exited cleanly", game_name_owned)));
                        }
                    }
                    Err(e) => {
                        let err_output = format!("Failed to wait for {}:\n{}", game_name_owned, e);
                        let _ = error_tx.send((true, err_output));
                    }
                }
            }
            Err(e) => {
                let err_output = format!("Failed to start {}:\n{}", game_name_owned, e);
                let _ = error_tx.send((true, err_output.clone()));
                let _ = output_tx_for_error.send(err_output);
            }
        }
    });

    (error_rx, output_rx)
}
