use std::io::BufRead;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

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

const FAKE_OUTPUT_LINES: &[&str] = &[
    "Initializing game engine...",
    "Loading configuration files...",
    "Scanning for WAD/PK3 files...",
    "Allocating game memory pools...",
    "Initializing video subsystem...",
    "Detecting display modes...",
    "Setting up renderer...",
    "Loading texture cache...",
    "Building sector adjacency graph...",
    "Initializing sound system...",
    "Loading sound fonts...",
    "Initializing music subsystem...",
    "Loading network configuration...",
    "Setting up multiplayer options...",
    "Parsing game logic files...",
    "Loading custom classes...",
    "Initializing AI subsystem...",
    "Loading monster definitions...",
    "Building navigation data...",
    "Loading level geometry...",
    "Processing linedefs and segs...",
    "Building block map...",
    "Generating sector lighting data...",
    "Loading sky textures...",
    "Initializing particle system...",
    "Setting up decal system...",
    "Loading animation data...",
    "Preparing game state...",
    "Loading savegame data...",
    "Initializing scripting engine...",
    "Loading custom scripts...",
    "Setting up HUD elements...",
    "Initializing crosshair system...",
    "Loading font definitions...",
    "Initializing weapon system...",
    "Loading weapon animations...",
    "Setting up ammo definitions...",
    "Loading player models...",
    "Initializing camera system...",
    "Setting up fog of war...",
    "Loading dynamic lighting data...",
    "Initializing weather effects...",
    "Setting up portal system...",
    "Loading interdimensional data...",
    "Finalizing level load...",
    "Resolving pointer references...",
    "Building light maps...",
    "Generating collision data...",
    "Game ready - starting simulation...",
    "Frame 1: Processing game loop...",
    "Frame 100: Physics simulation active...",
    "Frame 500: Network sync check passed...",
    "Frame 1000: Rendering at target FPS...",
    "Frame 2500: Memory usage stable...",
    "Frame 5000: All subsystems nominal...",
    "Frame 10000: Game running smoothly...",
    "Frame 25000: Player active in level...",
    "Frame 50000: AI agents processing...",
    "Frame 100000: Simulation continuing...",
];

struct TimestampedMessage {
    timestamp: String,
    content: String,
}

impl TimestampedMessage {
    fn new(content: &str, start: Instant) -> Self {
        let elapsed = start.elapsed();
        let secs = elapsed.as_secs();
        let ms = elapsed.subsec_millis();
        let timestamp = format!("{:02}:{:02}.{:03}", secs / 60, secs % 60, ms);
        TimestampedMessage {
            timestamp: timestamp.clone(),
            content: content.to_string(),
        }
    }

    fn formatted(&self) -> String {
        format!("[{}] {}", self.timestamp, self.content)
    }
}

pub struct FakeProcessHandles {
    pub error_rx: mpsc::Receiver<(bool, String)>,
    pub output_rx: mpsc::Receiver<String>,
    pub stop_flag: Arc<AtomicBool>,
    pub thread_handle: Option<thread::JoinHandle<()>>,
    pub launch_command: String,
}

pub fn spawn_fake_process(
    _config: &Config,
    binary: &str,
    selected: &[(String, PathBuf)],
    game_name: &str,
) -> FakeProcessHandles {
    let paths: Vec<PathBuf> = selected.iter().map(|(_, p)| p.clone()).collect();
    let addon_info: Vec<(String, PathBuf)> = selected.iter().cloned().collect();
    let has_paths = !paths.is_empty();

    let mut launch_parts = vec![format!("[FAKE] {}", binary)];
    if has_paths {
        for path in &paths {
            launch_parts.push(format!("\"{}\"", path.display()));
        }
        launch_parts.push("-file".to_string());
        for path in &paths {
            launch_parts.push(format!("\"{}\"", path.display()));
        }
    }
    let launch_cmd = launch_parts.join(" ");

    let (error_tx, error_rx) = mpsc::channel();
    let (output_tx, output_rx) = mpsc::channel();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let game_name_owned = game_name.to_string();
    let stop_flag_clone = stop_flag.clone();

    let thread_handle = thread::spawn(move || {
        let start = Instant::now();

        let init_lines = vec![
            format!("{} (fake mode)", game_name_owned),
            format!("Launching with {} addon(s):", addon_info.len()),
        ];
        for (name, path) in &addon_info {
            let msg = TimestampedMessage::new(&format!("  [x] {} ({})", path.display(), name), start);
            let _ = output_tx.send(msg.formatted());
        }
        for line in &init_lines {
            let msg = TimestampedMessage::new(line, start);
            let _ = output_tx.send(msg.formatted());
        }

        let mut line_index = 0;
        let fake_duration = Duration::from_millis(400);

        loop {
            if stop_flag_clone.load(Ordering::SeqCst) {
                break;
            }

            thread::sleep(fake_duration);

            if stop_flag_clone.load(Ordering::SeqCst) {
                break;
            }

            if line_index < FAKE_OUTPUT_LINES.len() {
                let line = FAKE_OUTPUT_LINES[line_index].to_string();
                let ts_msg = TimestampedMessage::new(&line, start);
                let _ = error_tx.send((false, format!("FAKE: {}", &line)));
                let _ = output_tx.send(ts_msg.formatted());
                line_index += 1;
            } else {
                let status_messages = vec![
                    "Game loop running...",
                    "Processing input events...",
                    "Updating game state...",
                    "Rendering frame...",
                    "Syncing network state...",
                    "Processing AI decisions...",
                    "Updating audio positions...",
                    "Checking for collisions...",
                    "Maintaining simulation...",
                ];
                let msg = status_messages[line_index % status_messages.len()];
                let ts_msg = TimestampedMessage::new(msg, start);
                let _ = output_tx.send(ts_msg.formatted());
                let _ = error_tx.send((false, format!("FAKE: {}", msg)));
                line_index += 1;
            }
        }

        let shutdown_msg = TimestampedMessage::new("Fake game process terminated.", start);
        let _ = output_tx.send(shutdown_msg.formatted());
        let _ = error_tx.send((false, "FAKE: Fake game process terminated.".to_string()));
    });

    FakeProcessHandles {
        error_rx,
        output_rx,
        stop_flag,
        thread_handle: Some(thread_handle),
        launch_command: launch_cmd,
    }
}
