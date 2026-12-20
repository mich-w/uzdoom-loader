//! Shared constants and types for the uzdoom-loader application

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

/// Report window dimensions (as percentages of terminal size)
pub const REPORT_WIDTH_PERCENT: f64 = 0.8;
pub const REPORT_HEIGHT_PERCENT: f64 = 0.5;

/// Menu and help popup height (as fraction of terminal height)
pub const POPUP_HEIGHT_PERCENT: f64 = 0.6;

/// Folder commands popup height (as fraction of terminal height)
pub const FOLDER_MENU_HEIGHT_PERCENT: f64 = 0.4;

/// Menu dimensions
pub const ACTION_MENU_WIDTH: u16 = 70;
pub const HELP_MENU_WIDTH: u16 = 60;

/// UI timing
pub const TUI_POLL_INTERVAL_MS: u64 = 16;

/// How often the game output follower checks the log file and the process status
pub const GAME_OUTPUT_POLL_MS: u64 = 50;

/// After `T` (stop), how long the game's process group gets to exit after SIGTERM before SIGKILL
pub const GAME_STOP_GRACE_MS: u64 = 3000;

/// Maximum number of path suggestions listed in the add inputs
pub const MAX_PATH_SUGGESTIONS: usize = 50;

/// File extensions to recognize as game addons
pub const ADDON_EXTENSIONS: &[&str] = &["wad", "pk3"];

/// Directory names skipped during scans, besides hidden (`.`-prefixed) ones such as `.git`, `.Trash`
/// and `.Trash-1000`, which `utils::walk_visible` always skips. Compared literally.
pub const SCAN_EXCLUDE_DIRS: &[&str] = &["Trash"];

/// Config location: `$XDG_CONFIG_HOME/<CONFIG_DIR_NAME>/<CONFIG_FILE_NAME>`
pub const CONFIG_DIR_NAME: &str = "uzdoom-loader";
pub const CONFIG_FILE_NAME: &str = "config.json";

/// Old default config file in the current directory; copied to the new location on first run
pub const LEGACY_CONFIG_FILE: &str = "uzdoom-loader.json";

/// Minimum time between autosave checks in the TUI
pub const AUTOSAVE_INTERVAL_MS: u64 = 1000;

// ── UI Layout Constants ────────────────────────────────────────────────────

/// Height of the header/title bar area
pub const HEADER_HEIGHT: u16 = 3;

/// Height of the message display area
pub const MESSAGE_HEIGHT: u16 = 3;

/// Height of the tab bar
pub const TAB_BAR_HEIGHT: u16 = 3;

/// Height of the footer bar
pub const FOOTER_HEIGHT: u16 = 3;

/// Height of the add mode input field
pub const ADD_MODE_INPUT_HEIGHT: u16 = 3;

/// Padding used when calculating suggestion and scrollbar areas
pub const WIDGET_PADDING: u16 = 2;

/// Whitespace padding around the title text in the header bar
pub const TITLE_PADDING: &str = "   ";

// ── Scrolling & Navigation Constants ───────────────────────────────────────

/// Number of items to jump when using PageUp/PageDown in addons list
pub const PAGE_JUMP_ITEMS: usize = 10;

/// Maximum number of lines to keep in console output buffer
pub const CONSOLE_OUTPUT_MAX_LINES: usize = 1000;

/// Console lines shown in the (scrollable) error popup when the game exits with an error
pub const LAUNCH_ERROR_TAIL_LINES: usize = 200;

/// Number of lines to drain when console output exceeds maximum
pub const CONSOLE_OUTPUT_DRAIN_AMOUNT: usize = 500;

// ── Mouse Constants ────────────────────────────────────────────────────────

/// Console rows scrolled per mouse wheel step
pub const MOUSE_SCROLL_LINES: usize = 3;

/// Duration in milliseconds for double-click detection
pub const MOUSE_DOUBLE_CLICK_MS: u64 = 500;

pub const FOOTER_LEGEND_COMMON: &str = "[R]un | [Space]Toggle | [P]Add Path/Addon | [m]Menu | [Tab]Switch | [H]elp | [Q]uit ";

/// Footer legend for the Addons tab
pub fn footer_addons(selected: usize, total: usize) -> String {
    format!(" Selected: {}/{} addons  |  [/]Filter | {} ", selected, total, FOOTER_LEGEND_COMMON)
}

/// Footer legend for the Scan Paths tab
pub fn footer_scan_paths(folders: usize, selected: usize) -> String {
    format!(
        " {} folder(s), {} checked  |  [Space]Check | [P]Add Folder | [R]escan | [Del]Remove | [m]Menu | [Tab]Switch | [H]elp | [Q]uit ",
        folders, selected
    )
}

/// Footer text for the Console tab with status indicators
pub fn footer_console(running: bool, autoscroll: bool) -> String {
    let status = if running { "●" } else { "○" };
    let scroll = if autoscroll { "ON" } else { "OFF" };
    format!(
        " Console {} | Autoscroll: {}  |  [R]un | [T]Stop | [↑↓/PgUp/PgDn]Scroll | [G]End | [A]utoscroll | [m]Menu | [H]elp | [Q]uit ",
        status, scroll
    )
}

/// Footer legend for welcome/empty state
pub const FOOTER_WELCOME: &str = " No addons yet  |  [P]Add Path/Addon | [R]un | [m]Menu | [Tab]Switch | [H]elp | [Q]uit ";

/// Rows PageUp/PageDown move in the Launch History.
pub const HISTORY_PAGE_ROWS: usize = 10;

/// Lines for the selected launch's details in the Launch History.
pub const HISTORY_DETAILS_HEIGHT: u16 = 8;

/// How often the save inspector's folder search reports progress.
pub const SAVE_SEARCH_PROGRESS_MS: u128 = 100;
