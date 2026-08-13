use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "uzdoom-loader", about = "Uzdoom addon manager")]
pub struct AppArgs {
    /// WAD/PK3 files to import on first run
    #[arg(num_args = 0..)]
    pub files: Vec<PathBuf>,

    /// Run uzdoom with selected addons (prime for GPU)
    #[arg(long)]
    pub prime: bool,

    /// Config file path (default: ./uzdoom-loader.json)
    #[arg(long, short)]
    pub config: Option<PathBuf>,

    /// Enable logging to a file next to the executable
    #[arg(long)]
    pub logging: bool,
}
