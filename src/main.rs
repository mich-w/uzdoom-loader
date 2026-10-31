mod cli;
mod config;
mod input;
mod log;
mod run;
mod scan;
mod types;
mod ui;
mod utils;

use clap::Parser;
use tracing::{error, info, warn};

use crate::cli::AppArgs;
use crate::config::Config;
use crate::log::init_log_file;
use crate::run::config_path;
use crate::utils::resolve_game_exec;
use crate::scan::import_from_files;
use crate::ui::run_tui;

fn is_tty() -> bool {
    atty::is(atty::Stream::Stdout)
}

fn init_logging(logging: bool, debug: bool) {
    let filter = if debug {
        "debug"
    } else if logging {
        "debug"
    } else {
        "info"
    };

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
        .with_writer(|| crate::log::StderrUnlessTui)
        .init();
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
    let game_exec = resolve_game_exec(args.exec.as_deref());

    let config = if !args.files.is_empty() || !args.folder.is_empty() {
        let mut config = if config_file.exists() {
            Config::load(&config_file)
        } else {
            Config::default()
        };
        if !args.folder.is_empty() {
            config.add_folders(&args.folder);
        }
        if !args.files.is_empty() {
            config.merge(import_from_files(&args.files));
        }
        config.save(&config_file)?;
        config
    } else if config_file.exists() {
        Config::load(&config_file)
    } else {
        Config::default()
    };

    let mut config = config;
    if config.load_warning.is_none() {
        config.load_warning = config_notice;
    }

    if config.addons.is_empty() {
        warn!("No addons configured, starting in empty mode");
    }

    if !is_tty() {
        warn!("Not running in a TTY, printing config instead of starting TUI");
        info!("Config contents:");
        let ordered_enabled: Vec<_> = config.get_ordered_enabled();
        let selected_names: Vec<&String> = ordered_enabled.iter().map(|(n, _)| n).collect();
        let deselected_names: Vec<&String> = config
            .addon_order
            .iter()
            .filter(|n| {
                !selected_names.contains(n)
                && config.addons.contains_key(*n)
            })
            .collect();

        eprintln!("\nSelected addons:");
        for (name, path) in &ordered_enabled {
            eprintln!("  [x] {} ({})", path.display(), name);
        }
        eprintln!("\nDeselected addons:");
        for addon_name in &deselected_names {
            if let Some(path) = config.get_path_by_name(addon_name) {
                eprintln!("  [ ] {} ({})", path.display(), addon_name);
            }
        }
        return Ok(());
    }

    info!("Starting TUI with {} (fake_launch={})", game_exec, args.fake_launch);
    let result = run_tui(config, &config_file, game_exec, args.fake_launch);
    if let Err(e) = &result {
        error!("TUI error: {}", e);
    } else {
        info!("TUI exited normally");
    }
    result
}
