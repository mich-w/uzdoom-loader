mod cli;
mod config;
mod log;
mod run;
mod scan;
mod ui;

use clap::Parser;
use tracing::{error, info, warn};

use crate::cli::AppArgs;
use crate::config::Config;
use crate::log::init_log_file;
use crate::run::{config_path, launch_uzdoom};
use crate::scan::import_files;
use crate::ui::run_tui;

fn is_tty() -> bool {
    atty::is(atty::Stream::Stdout)
}

fn init_logging(logging: bool) {
    if logging {
        if let Some((path, log_file)) = init_log_file() {
            let path_str = path.display();
            eprintln!("Logging to {}", path_str);
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| "debug".into()),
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
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_target(false)
        .with_ansi(false)
        .without_time()
        .with_writer(std::io::stderr)
        .init();
}

fn main() -> std::io::Result<()> {
    let args = AppArgs::parse();
    init_logging(args.logging);

    info!(
        "Starting uzdoom-loader (prime={}, files={}, logging={})",
        args.prime,
        args.files.len(),
        args.logging
    );

    let config_file = config_path(&args);

    let config = if !args.files.is_empty() {
        let new_config = import_files(&args);
        new_config.save(&config_file)?;
        new_config
    } else if config_file.exists() {
        Config::load(&config_file)
    } else {
        Config::default()
    };

    if config.addons.is_empty() && args.prime {
        error!("No addons configured, cannot launch uzdoom");
        eprintln!("No addons configured. Import some first:");
        eprintln!("  uzdoom-loader /path/to/addon1.pk3 /path/to/addon2.pk3");
        return Ok(());
    }

    if config.addons.is_empty() {
        warn!("No addons configured, starting in empty mode");
    }

    if args.prime {
        info!("Running in prime mode");
        launch_uzdoom(&config, true);
        return Ok(());
    }

    if !is_tty() {
        warn!("Not running in a TTY, printing config instead of starting TUI");
        info!("Config contents:");
        let selected: Vec<_> = config
            .addons
            .iter()
            .filter(|(_, &s)| s)
            .map(|(k, _)| k)
            .collect();
        eprintln!("\nSelected addons:");
        for addon in &selected {
            eprintln!("  [x] {}", addon);
        }
        let deselected: Vec<_> = config
            .addons
            .iter()
            .filter(|(_, &s)| !s)
            .map(|(k, _)| k)
            .collect();
        if !deselected.is_empty() {
            eprintln!("\nDeselected addons:");
            for addon in &deselected {
                eprintln!("  [ ] {}", addon);
            }
        }
        eprintln!("\nFolders:");
        for (name, info) in &config.folders {
            eprintln!("  {} (expanded={})", name, info.expanded);
        }
        eprintln!("\nUse --prime to launch uzdoom");
        return Ok(());
    }

    // TUI mode
    info!("Starting TUI");
    let result = run_tui(config, args.prime, &config_file);
    if let Err(e) = &result {
        error!("TUI error: {}", e);
    } else {
        info!("TUI exited normally");
    }
    result
}
