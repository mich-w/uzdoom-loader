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
use crate::scan::import_from_files;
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
        "Starting uzdoom-loader (prime={}, folders={}, files={}, logging={})",
        args.prime,
        args.folder.len(),
        args.files.len(),
        args.logging
    );

    let config_file = config_path(&args);

    let config = if !args.files.is_empty() || !args.folder.is_empty() {
        let mut new_config = Config::default();
        if !args.folder.is_empty() {
            new_config.add_folders(&args.folder);
        }
        if !args.files.is_empty() {
            let file_config = import_from_files(&args.files);
            for (name, addon) in file_config.addons {
                new_config.addons.entry(name).or_insert(addon);
            }
        }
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
        eprintln!("  uzdoom-loader --folder /path/to/doom/pack");
        eprintln!("  uzdoom-loader file1.pk3 file2.wad");
        return Ok(());
    }

    if config.addons.is_empty() {
        warn!("No addons configured, starting in empty mode");
    }

    if args.prime {
        info!("Running in prime mode");
        launch_uzdoom(&config, args.prime);
        return Ok(());
    }

    if !is_tty() {
        warn!("Not running in a TTY, printing config instead of starting TUI");
        info!("Config contents:");
        let selected: Vec<_> = config
            .addons
            .iter()
            .filter(|(_, a)| a.enabled)
            .map(|(k, _)| k)
            .collect();
        eprintln!("\nSelected addons:");
        for addon_name in &selected {
            if let Some(path) = config.get_path_by_name(addon_name) {
                eprintln!("  [x] {}", path.display());
            }
        }
        let deselected: Vec<_> = config
            .addons
            .iter()
            .filter(|(_, a)| !a.enabled)
            .map(|(k, _)| k)
            .collect();
        if !deselected.is_empty() {
            eprintln!("\nDeselected addons:");
            for addon_name in &deselected {
                if let Some(path) = config.get_path_by_name(addon_name) {
                    eprintln!("  [ ] {}", path.display());
                }
            }
        }
        eprintln!("\nUse --prime to launch uzdoom");
        return Ok(());
    }

    info!("Starting TUI");
    let result = run_tui(config, args.prime, &config_file);
    if let Err(e) = &result {
        error!("TUI error: {}", e);
    } else {
        info!("TUI exited normally");
    }
    result
}
