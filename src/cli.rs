use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "uzdoom-loader", version, about = "UZDoom/GZDoom addon manager and launcher")]
pub struct AppArgs {
    /// Folders to scan for addon files and add to config
    #[arg(long)]
    pub folder: Vec<PathBuf>,

    /// Individual addon file paths (.wad, .pk3, .pk7, .zip, .deh, .bex) to add to config
    #[arg(num_args = 0..)]
    pub files: Vec<PathBuf>,

    /// Config file path (default: ~/.config/uzdoom-loader/config.json)
    #[arg(long, short)]
    pub config: Option<PathBuf>,

    /// Log at debug level to uzdoom-loader.log next to the executable
    #[arg(long)]
    pub logging: bool,

    /// Game executable for this run only (name in PATH or a path); overrides the one chosen in Launch
    /// Options, which otherwise defaults to auto-detect (uzdoom, gzdoom, vkdoom, lzdoom)
    #[arg(long)]
    pub exec: Option<String>,

    /// Launch a fake game process that prints simulated output to the Console instead of the real game
    #[arg(long)]
    pub fake_launch: bool,

    /// Apply a saved profile (load order, enabled addons, launch options) at startup
    #[arg(long)]
    pub profile: Option<String>,

    /// Start the game with the current (or --profile) setup without opening the TUI; with
    /// --fake-launch, only print the command
    #[arg(long)]
    pub launch: bool,

    /// Import a setup from a launch command, a script containing one, or an engine log (e.g. the last
    /// game's ~/.local/state/uzdoom-loader/game.log): opens the TUI with a preview to save it as a
    /// profile or apply it
    #[arg(long, value_name = "COMMAND|FILE")]
    pub import: Option<String>,

    /// Debug logging (e.g. every key event); same as --logging: written to the log file, since
    /// nothing can be printed while the TUI runs
    #[arg(long)]
    pub debug: bool,
}
