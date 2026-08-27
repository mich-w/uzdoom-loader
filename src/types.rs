/// Shared constants and types for the uzdoom-loader application

/// Number of visible items in the missing report window
pub const REPORT_VISIBLE_ITEMS: usize = 15;

/// Report window dimensions (as percentages of terminal size)
pub const REPORT_WIDTH_PERCENT: f64 = 0.8;
pub const REPORT_HEIGHT_PERCENT: f64 = 0.5;

/// Menu dimensions
pub const ACTION_MENU_WIDTH: u16 = 70;
pub const HELP_MENU_WIDTH: u16 = 60;

/// UI timing
pub const TUI_POLL_INTERVAL_MS: u64 = 16;

/// Maximum lines to display from fd stdout
pub const FD_OUTPUT_LINES_MAX: usize = 50;

/// File extensions to recognize as game addons
pub const ADDON_EXTENSIONS: &[&str] = &["wad", "pk3"];

/// Filesystem entries to exclude during scans
pub const SCAN_EXCLUDE_DIRS: &[&str] = &["target", ".git", ".Trash", ".Trash-*", "Trash", "trash", "npm", ".cache"];

/// Base fd arguments for interactive suggestions (AddMode - files & directories)
pub const FD_ADDON_ARGS: &[&str] = &[
    "-i",
    "--no-ignore",
    "--hidden",
    "--exclude", "target",
    "--exclude", ".git",
    "--exclude", ".cache",
    "--exclude", "npm",
    "--max-depth", "1",
];

/// Base fd arguments for folder browsing (FolderAddMode - directories only)
pub const FD_FOLDER_ARGS: &[&str] = &[
    "-i",
    "--type", "d",
    "--no-ignore",
    "--hidden",
    "--exclude", "target",
    "--exclude", ".git",
    "--exclude", ".cache",
    "--exclude", "npm",
    "--max-depth", "1",
];

/// fd command arguments for searching missing addons
pub const FD_SEARCH_ARGS: &[&str] = &[
    "--no-ignore",
    "--hidden",
    "--type", "f",
    "--exclude", "target",
    "--exclude", ".git",
    "--exclude", ".Trash",
    "--exclude", ".Trash-*",
    "--exclude", "Trash",
    "--exclude", "trash",
    "--exclude", "npm",
    "--exclude", ".cache",
    "--fixed-strings",
];

/// Default config filename
pub const DEFAULT_CONFIG_FILE: &str = "uzdoom-loader.json";

pub const FOOTER_LEGEND_COMMON: &str = "[R]Run | [Space]Toggle | [P]Add Path/Addon | [Del]Remove | [Tab]Switch | [H]elp | [Q]uit ";

/// Footer legend for the Addons tab
pub fn footer_addons(selected: usize, total: usize) -> String {
    format!(" Selected: {}/{} addons  |  {} ", selected, total, FOOTER_LEGEND_COMMON)
}

/// Footer legend for the Scan Paths tab
pub fn footer_scan_paths(folders: usize, selected: usize) -> String {
    format!(" {} folder(s), {} selected  |  {}", folders, selected, FOOTER_LEGEND_COMMON)
}

/// Footer legend for welcome/empty state
pub const FOOTER_WELCOME: &str = " No addons loaded - use CLI to import addons, then re-run ";
