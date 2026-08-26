use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "uzdoom-loader", about = "UZdoom/GZDoom addon manager")]
pub struct AppArgs {
    /// Folders to scan for WAD/PK3 files and add to config
    #[arg(long)]
    pub folder: Vec<PathBuf>,

    /// Individual WAD/PK3 file paths to add to config
    #[arg(num_args = 0..)]
    pub files: Vec<PathBuf>,

    /// Run uzdoom/gzdoom with selected addons (prime for GPU)
    #[arg(long)]
    pub prime: bool,

    /// Config file path (default: ./uzdoom-loader.json)
    #[arg(long, short)]
    pub config: Option<PathBuf>,

    /// Enable logging to a file next to the executable
    #[arg(long)]
    pub logging: bool,

    /// Executable to use for launching (uzdoom or gzdoom, auto-detected if not specified)
    #[arg(long)]
    pub exec: Option<String>,
}
