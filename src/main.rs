use std::io::IsTerminal;
use std::path::Path;

use clap::Parser;
use tracing::{error, info, warn};

use uzdoom_loader::cli::AppArgs;
use uzdoom_loader::config::Config;
use uzdoom_loader::log::{init_log_file, StderrUnlessTui};
use uzdoom_loader::run::{config_path, LaunchCommand};
use uzdoom_loader::ui::run_tui;
use uzdoom_loader::utils::resolve_game_exec;

fn is_tty() -> bool {
    std::io::stdout().is_terminal()
}

/// `--logging` / `--debug`: debug level to the log file next to the binary. Otherwise info level to
/// stderr, which is dropped while the TUI runs, so `--debug` implies the log file to be visible at all.
fn init_logging(logging: bool, debug: bool) {
    let logging = logging || debug;
    let filter = if logging { "debug" } else { "info" };

    if logging {
        if let Some((path, log_file)) = init_log_file() {
            let path_str = path.display();
            eprintln!("Logging to {}", path_str);
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| filter.into()),
                )
                .with_target(false)
                .with_ansi(false)
                .with_timer(tracing_subscriber::fmt::time::Uptime::default())
                .with_writer(log_file)
                .init();
            return;
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| filter.into()),
        )
        .with_target(false)
        .with_ansi(false)
        .without_time()
        .with_writer(|| StderrUnlessTui)
        .init();
}

fn profile_names(config: &Config) -> String {
    if config.profiles.is_empty() {
        "(none)".to_string()
    } else {
        config.profiles.keys().cloned().collect::<Vec<_>>().join(", ")
    }
}

/// `--launch`: save the config (keeps an applied profile active), then replace this process with the
/// game. Enabled addons whose files are missing are skipped. With `fake`, print the command instead.
fn launch_without_tui(config: &Config, config_file: &Path, game_exec: &str, fake: bool) -> std::io::Result<()> {
    // Only keeps an applied --profile active: not worth not starting the game for.
    if let Err(e) = config.save(config_file) {
        eprintln!("Warning: couldn't save {}: {}", config_file.display(), e);
    }
    let (addons, missing): (Vec<_>, Vec<_>) = config
        .get_ordered_enabled()
        .into_iter()
        .partition(|(_, path)| path.exists());
    for (key, path) in &missing {
        eprintln!("Skipping missing addon {} ({})", config.addon_label(key), path.display());
    }
    let command = match LaunchCommand::new(&config.settings, game_exec, &addons) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("Not launching: {}", e);
            std::process::exit(2);
        }
    };
    if let Some(warning) = uzdoom_loader::engine::access_warning(
        game_exec,
        &uzdoom_loader::ui::launch_files(&config.settings, &addons),
    ) {
        eprintln!("Warning: {}", warning);
    }
    if fake {
        println!("{}", command.display());
        return Ok(());
    }
    info!("Executing: {}", command.display());
    // The game replaces this process, so the end of the launch isn't known.
    let launch = uzdoom_loader::history::Launch {
        started: uzdoom_loader::history::now(),
        executable: game_exec.to_string(),
        settings: config.settings.clone(),
        addons: addons.iter().map(|(_, p)| p.to_string_lossy().into_owned()).collect(),
        profile: config.active_profile.clone(),
        ..Default::default()
    };
    let history = uzdoom_loader::history::default_path();
    if let Err(e) = uzdoom_loader::history::record(&history, &launch) {
        eprintln!("Warning: couldn't record the launch in {}: {}", history.display(), e);
    }
    let error = command.exec();
    eprintln!("Failed to start {}: {}", command.program, error);
    std::process::exit(1);
}

fn main() -> std::io::Result<()> {
    let args = AppArgs::parse();
    init_logging(args.logging, args.debug);

    info!(
        "Starting uzdoom-loader (folders={}, files={}, logging={})",
        args.folder.len(),
        args.files.len(),
        args.logging
    );

    let (config_file, config_notice) = config_path(&args);
    if let Some(notice) = &config_notice {
        info!("{}", notice);
    }

    let mut config = Config::load(&config_file);
    if !args.folder.is_empty() || !args.files.is_empty() {
        config.add_folders(&args.folder);
        if let Err(errors) = config.add_files(&args.files) {
            for error in &errors {
                eprintln!("Cannot add {}", error);
            }
            eprintln!("Nothing was changed.");
            std::process::exit(2);
        }
        config.save(&config_file)?;
    }
    if config.load_warning.is_none() {
        config.load_warning = config_notice;
    }
    if let Some(name) = &args.profile {
        let notice = match config.apply_profile(name) {
            Some(0) => format!("Profile '{}' loaded.", name),
            Some(gone) => format!("Profile '{}' loaded ({} of its addons no longer exist).", name, gone),
            None if args.launch => {
                eprintln!("No profile named '{}'. Profiles: {}", name, profile_names(&config));
                std::process::exit(2);
            }
            None => format!("No profile named '{}'.", name),
        };
        info!("{}", notice);
        config.load_warning.get_or_insert(notice);
    }

    if args.launch {
        let game_exec = resolve_game_exec(args.exec.as_deref(), &config.settings.executable);
        return launch_without_tui(&config, &config_file, &game_exec, args.fake_launch);
    }

    if config.addons.is_empty() {
        warn!("No addons configured, starting in empty mode");
    }

    if !is_tty() && args.import.is_some() {
        eprintln!("--import needs a terminal: it shows a preview to choose what to do with the setup");
        std::process::exit(2);
    }
    if !is_tty() {
        warn!("Not running in a TTY, printing config instead of starting TUI");
        // stdout is what was redirected here, so the list is usable from scripts.
        println!("Load order ([x] = enabled):");
        for key in &config.addon_order {
            if let Some(addon) = config.addons.get(key) {
                println!("  [{}] {}", if addon.enabled { 'x' } else { ' ' }, addon.path);
            }
        }
        return Ok(());
    }

    info!(
        "Starting TUI with {} (fake_launch={})",
        resolve_game_exec(args.exec.as_deref(), &config.settings.executable),
        args.fake_launch
    );
    let result = run_tui(config, &config_file, args.exec.as_deref(), args.fake_launch, args.import.as_deref());
    if let Err(e) = &result {
        error!("TUI error: {}", e);
    } else {
        info!("TUI exited normally");
    }
    result
}
