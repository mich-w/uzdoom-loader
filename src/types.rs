/// Shared constants and types for the uzdoom-loader application

use ratatui::style::{Color, Modifier};

// ── UI Colors ──────────────────────────────────────────────────────────────

/// Title bar background (UZdoom Loader header)
pub const COLOR_TITLE_BAR_BG: Color = Color::LightRed;

/// Title bar / header text
pub const COLOR_TITLE_TEXT: Color = Color::White;

/// Selection highlight / cursor color (selected folder, selected item, focused widget)
pub const COLOR_SELECTION: Color = Color::Yellow;

/// Selected addon checkbox text (enabled addon in tree)
pub const COLOR_SELECTED_ADDON: Color = Color::Red;

/// Deselected / disabled addon text
pub const COLOR_DESELECTED_ADDON: Color = Color::DarkGray;

/// Unselected scan path folder entry
pub const COLOR_FOLDER_ENTRY: Color = Color::Red;

/// Selected scan path folder entry (checkbox enabled)
pub const COLOR_SELECTED_FOLDER: Color = Color::Gray;

/// Addon suggestion items (files in suggestion list)
pub const COLOR_SUGGESTION_FILE: Color = Color::Red;

/// Folder suggestion items (directories in suggestion list)
pub const COLOR_SUGGESTION_FOLDER: Color = Color::Gray;

/// Status messages
pub const COLOR_MESSAGE_TEXT: Color = Color::Yellow;

/// Welcome screen instruction text
pub const COLOR_WELCOME_TEXT: Color = Color::Yellow;

/// Welcome screen error / example path text
pub const COLOR_WELCOME_ERROR: Color = Color::Red;

/// Executable detected indicator
pub const COLOR_EXEC_FOUND: Color = Color::Red;

/// Executable not found warning
pub const COLOR_EXEC_MISSING: Color = Color::Yellow;

/// Add mode / folder add mode indicator text
pub const COLOR_ADD_MODE_TEXT: Color = Color::Gray;

/// Launch error popup text
pub const COLOR_ERROR_TEXT: Color = Color::White;

/// Launch error popup border / title accent
pub const COLOR_ERROR_BORDER: Color = Color::Red;

/// Launch config text input focused border & text
pub const COLOR_TEXT_FIELD_FOCUSED: Color = Color::Yellow;

/// Missing addon name (crossed out)
pub const COLOR_MISSING_ADDON_NAME: Color = Color::DarkGray;

// ── UI Modifiers ───────────────────────────────────────────────────────────

/// Crossed out modifier for missing items
pub const MODIFIER_CROSSED_OUT: Modifier = Modifier::CROSSED_OUT;

/// Reversed (inverted) modifier for selected/highlighted menu items and tabs
pub const MODIFIER_REVERSED: Modifier = Modifier::REVERSED;

/// Bold modifier for headers, titles, and folder names
pub const MODIFIER_BOLD: Modifier = Modifier::BOLD;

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
