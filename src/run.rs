use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::config::Settings;
use crate::engine::Launcher;
use crate::types::{CONFIG_DIR_NAME, CONFIG_FILE_NAME, GAME_OUTPUT_POLL_MS, GAME_STOP_GRACE_MS, LEGACY_CONFIG_FILE};

/// `$XDG_CONFIG_HOME/uzdoom-loader/config.json`, falling back to `~/.config/...`.
pub fn default_config_path() -> PathBuf {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    config_home.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME)
}

/// Config file to use, plus a notice when an old `./uzdoom-loader.json` was copied to the new location.
pub fn config_path(args: &crate::cli::AppArgs) -> (PathBuf, Option<String>) {
    if let Some(path) = &args.config {
        return (path.clone(), None);
    }
    let path = default_config_path();
    let legacy = std::env::current_dir().unwrap_or_default().join(LEGACY_CONFIG_FILE);
    let notice = migrate_legacy_config(&legacy, &path);
    (path, notice)
}

/// Copy (not move) a config from the old default location if the new one doesn't exist yet.
pub fn migrate_legacy_config(legacy: &Path, path: &Path) -> Option<String> {
    if path.exists() || !legacy.is_file() {
        return None;
    }
    let result = path
        .parent()
        .map(std::fs::create_dir_all)
        .transpose()
        .and_then(|_| std::fs::copy(legacy, path));
    Some(match result {
        Ok(_) => format!(
            "Config copied from {} to {} (the old file is no longer used).",
            legacy.display(),
            path.display()
        ),
        Err(e) => format!("Could not copy {} to {}: {}", legacy.display(), path.display(), e),
    })
}

/// A fully resolved game command line.
///
/// `pre_args` is a command prefix: leading `NAME=value` tokens become environment variables and the
/// rest is a wrapper program (e.g. `prime-run`, `gamemoderun mangohud`) that receives the game binary
/// as its first argument. Then come `-iwad`, `-skill` and `-warp` when set, the addons once after
/// `-file`, and finally `post_args`. A Flatpak engine runs as `flatpak run [--file-forwarding] <app id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub env: Vec<(String, String)>,
    pub program: String,
    pub args: Vec<String>,
}

/// Split `pre_args` and `post_args` like a shell would; an error names the field that can't be split
/// (e.g. an unmatched quote).
pub fn split_args(settings: &Settings) -> Result<(Vec<String>, Vec<String>), String> {
    let split = |value: &str, field: &str| {
        shlex::split(value).ok_or_else(|| format!("{} can't be parsed (unmatched quote?): {}", field, value))
    };
    Ok((split(&settings.pre_args, "Pre args")?, split(&settings.post_args, "Post args")?))
}

/// The IWAD setting as an existing file (`~` and relative paths expanded), or `None` when it names
/// no file here (a bare name the engine looks up itself, or a missing file).
pub fn iwad_file(iwad: &str) -> Option<PathBuf> {
    let iwad = iwad.trim();
    if iwad.is_empty() {
        return None;
    }
    Some(crate::input::expand_path(iwad)).filter(|p| p.is_file())
}

impl LaunchCommand {
    /// Build the command line for `binary` (see `engine::Launcher::for_exec`); fails when `pre_args` or
    /// `post_args` can't be split (see `split_args`) rather than silently launching without them.
    pub fn new(settings: &Settings, binary: &str, addons: &[(String, PathBuf)]) -> Result<Self, String> {
        Self::with_launcher(settings, &Launcher::for_exec(binary), addons)
    }

    /// Like `new`, but the game starts in the savegame `save` (see `build`).
    pub fn loading(settings: &Settings, binary: &str, addons: &[(String, PathBuf)], save: &Path) -> Result<Self, String> {
        Self::build(settings, &Launcher::for_exec(binary), addons, Some(save))
    }

    /// Build the command line for a given launcher. A Flatpak with `forward_files` gets the IWAD and the
    /// addons (symlinks resolved) between `@@` markers, so Flatpak passes them through the document portal.
    pub fn with_launcher(settings: &Settings, launcher: &Launcher, addons: &[(String, PathBuf)]) -> Result<Self, String> {
        Self::build(settings, launcher, addons, None)
    }

    /// Build the command line, starting in `save` if given: `-savedir <its folder> -loadgame <its name>`.
    /// The engine looks `-loadgame` up in its save folder (a full path isn't accepted: UZDoom 5, GZDoom
    /// 4.11), so the folder has to be given too; new saves then land next to this one. A Flatpak gets that
    /// folder for this run (`--filesystem`) unless it is the app's own. Skill, warp and post args that
    /// would start another map are left out.
    pub fn build(
        settings: &Settings,
        launcher: &Launcher,
        addons: &[(String, PathBuf)],
        save: Option<&Path>,
    ) -> Result<Self, String> {
        let (pre_args, mut post_args) = split_args(settings)?;
        let save = save.map(|s| {
            let dir = s.parent().unwrap_or(Path::new("/")).to_path_buf();
            (dir, s.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
        });
        if save.is_some() {
            post_args = without_start_args(post_args);
        }

        let env_count = pre_args.iter().take_while(|a| is_env_assignment(a)).count();
        let env = pre_args[..env_count]
            .iter()
            .filter_map(|a| a.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let wrapper = &pre_args[env_count..];

        let (game, forward) = match launcher {
            Launcher::Direct(binary) => (vec![command_path(binary)], false),
            Launcher::Flatpak { app_id, forward_files } => {
                let mut game = vec!["flatpak".to_string(), "run".to_string()];
                if *forward_files {
                    game.push("--file-forwarding".to_string());
                }
                if let Some((dir, _)) = &save {
                    if !dir.starts_with(crate::engine::flatpak_data_dir(app_id)) {
                        let dir = dir.to_string_lossy().replace('\\', "\\\\").replace(':', "\\:");
                        game.push(format!("--filesystem={}", dir));
                    }
                }
                game.push(app_id.clone());
                (game, *forward_files)
            }
        };
        let files = |paths: Vec<PathBuf>| -> Vec<String> {
            let names = paths.iter().map(|p| {
                let p = if forward { crate::engine::real_path(p) } else { p.clone() };
                p.to_string_lossy().to_string()
            });
            if forward {
                std::iter::once("@@".to_string()).chain(names).chain(std::iter::once("@@".to_string())).collect()
            } else {
                names.collect()
            }
        };

        let (program, mut args) = match wrapper.split_first() {
            Some((first, rest)) => {
                let mut args = rest.to_vec();
                args.extend(game);
                (command_path(first), args)
            }
            None => (game[0].clone(), game[1..].to_vec()),
        };

        let iwad = settings.iwad.trim();
        if !iwad.is_empty() {
            args.push("-iwad".to_string());
            // Only an existing file can be forwarded (flatpak refuses to start otherwise); a bare name
            // like doom2.wad, or a missing path, goes as it is and the engine searches for it.
            match iwad_file(iwad) {
                Some(path) => args.extend(files(vec![path])),
                None => args.push(iwad.to_string()),
            }
        }
        if let Some(skill) = settings.skill.filter(|_| save.is_none()) {
            args.push("-skill".to_string());
            args.push(skill.to_string());
        }
        let warp: Vec<String> = settings.warp.split_whitespace().map(str::to_string).collect();
        if !warp.is_empty() && save.is_none() {
            args.push("-warp".to_string());
            args.extend(warp);
        }
        let (patches, addons): (Vec<PathBuf>, Vec<PathBuf>) = addons
            .iter()
            .map(|(_, p)| p.clone())
            .partition(|p| crate::utils::has_extension(p, crate::types::PATCH_EXTENSIONS));
        for (option, paths) in [("-file", addons), ("-deh", patches)] {
            if !paths.is_empty() {
                args.push(option.to_string());
                args.extend(files(paths));
            }
        }
        if let Some((dir, name)) = save {
            args.extend(["-savedir".to_string(), dir.to_string_lossy().into_owned(), "-loadgame".to_string(), name]);
        }
        args.extend(post_args);

        Ok(LaunchCommand { env, program, args })
    }

    /// Shell-quoted form for logs and the Console tab.
    pub fn display(&self) -> String {
        let quote = |s: &str| shlex::try_quote(s).map(|q| q.into_owned()).unwrap_or_else(|_| s.to_string());
        self.env
            .iter()
            .map(|(k, v)| format!("{}={}", k, quote(v)))
            .chain(std::iter::once(quote(&self.program)))
            .chain(self.args.iter().map(|a| quote(a)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Replace the current process with the game (used by `--launch`). Only returns on failure.
    pub fn exec(&self) -> std::io::Error {
        self.to_command().exec()
    }

    fn to_command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        cmd
    }
}

/// `args` without the ones that pick what the game starts with (and their values): they would replace
/// the savegame being loaded, or the folder it is in.
fn without_start_args(args: Vec<String>) -> Vec<String> {
    const START_ARGS: [&str; 9] =
        ["+map", "+load", "-loadgame", "-savedir", "-warp", "+warp", "-skill", "-playdemo", "-record"];
    let mut dropping = false;
    args.into_iter()
        .filter(|arg| {
            if arg.starts_with(['-', '+']) {
                dropping = START_ARGS.iter().any(|a| a.eq_ignore_ascii_case(arg));
            }
            !dropping
        })
        .collect()
}

/// A program as `utils::find_in_path` resolves it: a name without `/` is looked up in `PATH` (left
/// as is); a path gets `~` and relative paths expanded, so what the header reports as found is what runs.
fn command_path(program: &str) -> String {
    if program.contains('/') {
        crate::input::expand_path(program).to_string_lossy().to_string()
    } else {
        program.to_string()
    }
}

fn is_env_assignment(arg: &str) -> bool {
    match arg.split_once('=') {
        Some((name, _)) => {
            let mut chars = name.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        None => false,
    }
}

/// Something that happened to a running game process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameEvent {
    Output(String),
    Exited { message: String, failed: bool },
}

/// Handle to a launched (real or fake) game. Dropping it does not stop the game.
pub struct GameProcess {
    pub events: mpsc::Receiver<GameEvent>,
    pub launch_command: String,
    pub fake: bool,
    stop_flag: Arc<AtomicBool>,
}

impl GameProcess {
    /// Ask the game to stop: the real game's whole process group (wrappers and anything they started)
    /// gets SIGTERM, then SIGKILL after `GAME_STOP_GRACE_MS`; the fake one just ends. Doesn't block:
    /// `GameEvent::Exited` arrives once every process of the group is gone.
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

/// Launch the game in its own process group with stdout/stderr redirected to `log_path`.
///
/// Output goes to a file rather than a pipe so the game keeps running (and doesn't hit a broken
/// pipe) after the loader exits. A background thread follows the file and reports new lines and the
/// exit status through `GameProcess::events`.
pub fn spawn_game_process(command: &LaunchCommand, game_name: &str, log_path: &Path) -> GameProcess {
    let (tx, rx) = mpsc::channel();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let launch_command = command.display();

    let mut cmd = command.to_command();
    cmd.stdin(Stdio::null()).process_group(0);

    let log_file = log_path
        .parent()
        .map(std::fs::create_dir_all)
        .transpose()
        .and_then(|_| File::create(log_path));
    match log_file.and_then(|f| Ok((f.try_clone()?, f))) {
        Ok((out, err)) => {
            cmd.stdout(out).stderr(err);
        }
        Err(e) => {
            let _ = tx.send(GameEvent::Output(format!(
                "Console output unavailable ({}: {})",
                log_path.display(),
                e
            )));
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }

    let game_name = game_name.to_string();
    let log_path = log_path.to_path_buf();
    let stop = stop_flag.clone();
    thread::spawn(move || {
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                let _ = tx.send(GameEvent::Exited {
                    message: format!("Failed to start {}: {}", game_name, e),
                    failed: true,
                });
                return;
            }
        };

        // The game leads its own process group (`process_group(0)`), so the group id is its pid.
        let pgid = child.id() as libc::pid_t;
        let mut reader = File::open(&log_path).ok().map(BufReader::new);
        let mut partial = Vec::new();
        let mut status = None;
        let mut term_sent: Option<Instant> = None;
        let mut kill_sent = false;
        loop {
            if let Some(reader) = reader.as_mut() {
                forward_lines(reader, &mut partial, &tx);
            }
            if stop.load(Ordering::SeqCst) && term_sent.is_none() {
                signal_group(pgid, libc::SIGTERM);
                term_sent = Some(Instant::now());
            }
            if term_sent.is_some_and(|t| t.elapsed() >= Duration::from_millis(GAME_STOP_GRACE_MS)) && !kill_sent {
                signal_group(pgid, libc::SIGKILL);
                kill_sent = true;
            }
            if status.is_none() {
                match child.try_wait() {
                    Ok(exited) => status = exited,
                    Err(e) => {
                        let _ = tx.send(GameEvent::Exited {
                            message: format!("Failed to wait for {}: {}", game_name, e),
                            failed: true,
                        });
                        return;
                    }
                }
            }
            // When stopping, a wrapper may exit before the game it forked: wait for the whole group.
            let status = match status {
                Some(status) if term_sent.is_none() || !group_alive(pgid) => status,
                _ => {
                    thread::sleep(Duration::from_millis(GAME_OUTPUT_POLL_MS));
                    continue;
                }
            };
            if let Some(reader) = reader.as_mut() {
                forward_lines(reader, &mut partial, &tx);
            }
            if !partial.is_empty() {
                let _ = tx.send(GameEvent::Output(lossy_line(&partial)));
            }
            let (message, failed) = if term_sent.is_some() {
                (format!("{} stopped", game_name), false)
            } else if status.success() {
                (format!("{} exited cleanly", game_name), false)
            } else {
                (format!("{} exited with {}", game_name, status), true)
            };
            let _ = tx.send(GameEvent::Exited { message, failed });
            return;
        }
    });

    GameProcess {
        events: rx,
        launch_command,
        fake: false,
        stop_flag,
    }
}

/// Send `signal` to every process in group `pgid`.
fn signal_group(pgid: libc::pid_t, signal: libc::c_int) {
    // SAFETY: killpg only sends a signal; a group that no longer exists gives ESRCH, which is fine.
    unsafe {
        libc::killpg(pgid, signal);
    }
}

/// Whether any process of group `pgid` still exists.
fn group_alive(pgid: libc::pid_t) -> bool {
    // SAFETY: signal 0 only checks that the group exists and may be signalled.
    unsafe { libc::killpg(pgid, 0) == 0 }
}

/// Send every complete line currently available; keep an unterminated tail in `partial`.
fn forward_lines(reader: &mut BufReader<File>, partial: &mut Vec<u8>, tx: &mpsc::Sender<GameEvent>) {
    loop {
        match reader.read_until(b'\n', partial) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                if partial.ends_with(b"\n") {
                    let _ = tx.send(GameEvent::Output(lossy_line(partial)));
                    partial.clear();
                }
            }
        }
    }
}

fn lossy_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches(['\n', '\r'])
        .to_string()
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

const FAKE_STATUS_LINES: &[&str] = &[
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

fn timestamped(content: &str, start: Instant) -> String {
    let elapsed = start.elapsed();
    let secs = elapsed.as_secs();
    format!("[{:02}:{:02}.{:03}] {}", secs / 60, secs % 60, elapsed.subsec_millis(), content)
}

/// Simulated game for `--fake-launch`: prints a line every 400 ms until stopped.
pub fn spawn_fake_process(command: &LaunchCommand, addons: &[(String, PathBuf)], game_name: &str) -> GameProcess {
    let (tx, rx) = mpsc::channel();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let addons = addons.to_vec();
    let game_name = game_name.to_string();
    let stop = stop_flag.clone();

    thread::spawn(move || {
        let start = Instant::now();
        let send = |line: &str| tx.send(GameEvent::Output(timestamped(line, start)));

        // In color, like engines that print ANSI escape codes (the Console renders them).
        let _ = send(&format!("\x1b[1;38;2;255;85;85m{}\x1b[0m (fake mode)", game_name));
        let _ = send(&format!("Launching with {}:", crate::utils::count_of(addons.len(), "addon")));
        for (_, path) in &addons {
            let _ = send(&format!("  [x] {}", path.display()));
        }

        let mut line_index = 0;
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(400));
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let line = FAKE_OUTPUT_LINES
                .get(line_index)
                .copied()
                .unwrap_or(FAKE_STATUS_LINES[line_index % FAKE_STATUS_LINES.len()]);
            if send(line).is_err() {
                return;
            }
            line_index += 1;
        }

        let _ = tx.send(GameEvent::Exited {
            message: format!("{} (fake) stopped", game_name),
            failed: false,
        });
    });

    GameProcess {
        events: rx,
        launch_command: format!("[FAKE] {}", command.display()),
        fake: true,
        stop_flag,
    }
}
