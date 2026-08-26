mod cli;
mod config;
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
use crate::run::{config_path, launch_uzdoom};
use crate::utils::resolve_game_exec;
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
            let file_config = import_from_files(&args.files);
            for (name, addon) in file_config.addons {
                config.addons.entry(name).or_insert(addon);
            }
            for name in file_config.addon_order {
                if !config.addon_order.contains(&name) {
                    config.addon_order.push(name);
                }
            }
            for (folder, info) in file_config.folders {
                config.folders.entry(folder).or_insert(info);
            }
        }
        config.save(&config_file)?;
        config
    } else if config_file.exists() {
        Config::load(&config_file)
    } else {
        Config::default()
    };

    if config.addons.is_empty() && args.prime {
        error!("No addons configured, cannot launch {}", game_exec);
        eprintln!("No addons configured. Import some first:");
        eprintln!("  uzdoom-loader --folder /path/to/doom/pack");
        eprintln!("  uzdoom-loader file1.pk3 file2.wad");
        return Ok(());
    }

    if config.addons.is_empty() {
        warn!("No addons configured, starting in empty mode");
    }

    if args.prime {
        info!("Running in prime mode with {}", game_exec);
        launch_uzdoom(&config, args.prime, game_exec);
        return Ok(());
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
        eprintln!("\nUse --prime to launch {}", game_exec);
        return Ok(());
    }

    info!("Starting TUI with {}", game_exec);
    let result = run_tui(config, args.prime, &config_file, game_exec);
    if let Err(e) = &result {
        error!("TUI error: {}", e);
    } else {
        info!("TUI exited normally");
    }
    result
}
