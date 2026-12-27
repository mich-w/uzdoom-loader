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

/// Full path after the name of the folder under the cursor
pub const COLOR_FOLDER_PATH: Color = Color::DarkGray;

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
pub const REPORT_WIDTH_PERCENT: u16 = 80;
pub const REPORT_HEIGHT_PERCENT: u16 = 50;


/// Menu dimensions
pub const ACTION_MENU_WIDTH: u16 = 44;
pub const HELP_MENU_WIDTH: u16 = 60;

/// UI timing
pub const TUI_POLL_INTERVAL_MS: u64 = 16;

/// How often the game output follower checks the log file and the process status
pub const GAME_OUTPUT_POLL_MS: u64 = 50;

/// After `T` (stop), how long the game's process group gets to exit after SIGTERM before SIGKILL
pub const GAME_STOP_GRACE_MS: u64 = 3000;

/// Maximum number of path suggestions listed in the add inputs
pub const MAX_PATH_SUGGESTIONS: usize = 500;

/// What the path inputs start with, so the home folder is listed right away
pub const PATH_INPUT_START: &str = "~/";

/// File extensions to recognize as game addons
pub const ADDON_EXTENSIONS: &[&str] = &["wad", "pk3", "pk7", "zip", "deh", "bex"];

/// The addon extensions that are DeHackEd patches: passed with `-deh`, not `-file`.
pub const PATCH_EXTENSIONS: &[&str] = &["deh", "bex"];

/// Directory names skipped during scans, besides hidden (`.`-prefixed) ones such as `.git`, `.Trash`
/// and `.Trash-1000`, which `utils::walk_visible` always skips. Compared literally.
pub const SCAN_EXCLUDE_DIRS: &[&str] = &["Trash", "$RECYCLE.BIN", "System Volume Information"];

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

/// On terminals with fewer rows, the header, message, tab bar and footer are single lines without borders.
pub const COMPACT_BELOW_HEIGHT: u16 = 30;

/// Height of the message display area
pub const MESSAGE_HEIGHT: u16 = 3;

/// Height of the tab bar
pub const TAB_BAR_HEIGHT: u16 = 3;

/// Height of the footer bar
pub const FOOTER_HEIGHT: u16 = 3;

/// Height of the add mode input field
pub const ADD_MODE_INPUT_HEIGHT: u16 = 3;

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

/// How long the game must have run before the loader quits after a launch (App Settings): one that can't start
/// ends sooner, and its error must be seen.
pub const QUIT_AFTER_LAUNCH_MS: u64 = 1500;

/// Wheel steps in the same direction less than this many milliseconds apart make it faster.
pub const WHEEL_QUICK_MS: f64 = 120.0;

/// What the quickest step adds to the wheel's speed (rows per step), and the most it gets to.
pub const WHEEL_GAIN: f64 = 0.5;
pub const WHEEL_MAX_SPEED: f64 = 5.0;

/// Columns at the start of a folder row in the addon tree (cursor marker, arrow, space) where one click
/// expands or collapses the folder.
pub const TREE_ARROW_WIDTH: u16 = 4;
/// Columns of the checkbox in an addon row, and in a row of the scan paths: one click toggles it.
pub const TREE_CHECKBOX: std::ops::Range<u16> = 3..6;
pub const SCAN_CHECKBOX: std::ops::Range<u16> = 2..5;
/// While something is dragged to the edge of the addon list: time between two rows of scrolling.
pub const DRAG_SCROLL_MS: u64 = 60;
/// How often the welcome screen looks for the engine and IWADs again.
pub const WELCOME_CHECK_MS: u64 = 2000;
/// Duration in milliseconds for double-click detection
pub const MOUSE_DOUBLE_CLICK_MS: u64 = 500;

/// A footer: a status, then key hints, each with an importance: 0 always stays, higher numbers are left
/// out first when the footer is too narrow.
#[derive(Debug, Clone, PartialEq)]
pub struct Footer {
    pub status: String,
    pub hints: Vec<(&'static str, u8)>,
}

impl Footer {
    /// The footer text for `width` columns: the least important hints (rightmost first among equals)
    /// are left out until it fits.
    pub fn fit(&self, width: usize) -> String {
        let mut kept: Vec<bool> = vec![true; self.hints.len()];
        loop {
            let hints: Vec<&str> = self.hints.iter().zip(&kept).filter(|(_, k)| **k).map(|((h, _), _)| *h).collect();
            let text = format!(" {}  |  {} ", self.status, hints.join(" | "));
            if text.chars().count() <= width {
                return text;
            }
            let drop = (0..self.hints.len())
                .filter(|&i| kept[i] && self.hints[i].1 > 0)
                .max_by_key(|&i| (self.hints[i].1, i));
            match drop {
                Some(i) => kept[i] = false,
                None => return text,
            }
        }
    }
}

/// The first of `texts` (longest first) that fits `width` columns.
pub fn longest_fitting(texts: &[&'static str], width: usize) -> Option<&'static str> {
    texts.iter().copied().find(|t| t.chars().count() <= width)
}

/// Titles of the addon list.
pub const TITLE_ADDONS: [&str; 2] =
    [" Addons (load order: later ones override earlier ones) ", " Addons (in load order) "];

/// Titles of the addon list in the load order view.
pub const TITLE_ORDER_VIEW: [&str; 2] =
    [" Load order (enabled addons only; later ones override earlier ones) ", " Load order (enabled only) "];

/// Text of the load order view without an enabled addon.
pub const ORDER_VIEW_EMPTY: &str = "No addon is enabled. Press [F] for the folders with all your addons.";

/// In the bottom border of the addon list while no addon is enabled.
pub const TIP_NONE_ENABLED: [&str; 3] = [
    " Nothing is ticked, so plain Doom starts. [Space] or a click on a box ticks an addon, [R] plays. ",
    " Nothing is ticked yet: [Space] ticks an addon, [R] plays. ",
    " [Space] ticks an addon ",
];

/// In the same place otherwise: how to change the load order.
pub const TIP_ORDER: [&str; 2] = [" Drag a row, or press [W]/[S], to change the load order ", " Drag rows to reorder "];
/// The line where something dragged would land.
pub const DROP_LINE_LABEL: &str = " drop here ";

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", n, if n == 1 { one } else { many })
}

/// What the cursor of the addon list is on, for the footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterItem {
    Folder { expanded: bool },
    Addon { enabled: bool },
    None,
}

/// Footer for the Addons tab: what the keys do to the item under the cursor. Folding and moving are left out
/// while a filter hides part of the list (they are refused then). `order_view`: the load order view is shown.
pub fn footer_addons(
    enabled: usize,
    total: usize,
    item: FooterItem,
    filtering: bool,
    order_view: bool,
    running: bool,
) -> Footer {
    let mut hints = vec![if running { ("[T]Stop", 1) } else { ("[R]Play", 1) }];
    match item {
        FooterItem::Folder { expanded } => {
            hints.push(("[Space]All/none", 2));
            if !filtering {
                hints.push((if expanded { "[Enter]Collapse" } else { "[Enter]Expand" }, 3));
            }
        }
        FooterItem::Addon { enabled } => hints.push((if enabled { "[Space]Disable" } else { "[Space]Enable" }, 1)),
        FooterItem::None => {}
    }
    if item != FooterItem::None && !filtering {
        hints.push(("[W]/[S]Move", 3));
    }
    hints.push(if order_view { ("[F]Folders", 1) } else { ("[F]Load order", 4) });
    hints.extend([
        ("[P]Add mods", 2),
        ("[/]Filter", 4),
        ("[V]Details", 5),
        ("[Tab]Switch", 5),
        ("[m]Menu", 0),
        ("[H]elp", 0),
        ("[Q]uit", 0),
    ]);
    Footer { status: format!("Enabled: {}/{}", enabled, total), hints }
}

/// Footer for the Scan Paths tab
pub fn footer_scan_paths(folders: usize, selected: usize) -> Footer {
    Footer {
        status: format!("{}, {} checked", plural(folders, "folder", "folders"), selected),
        hints: vec![
            ("[Space]Check", 2),
            ("[P]Add Folder", 2),
            ("[R]escan", 1),
            ("[Del]Remove", 3),
            ("[m]Menu", 0),
            ("[Tab]Switch", 3),
            ("[H]elp", 0),
            ("[Q]uit", 0),
        ],
    }
}

/// Footer for the Console tab, with the game and autoscroll state
pub fn footer_console(running: bool, autoscroll: bool) -> Footer {
    let status = if running { "●" } else { "○" };
    let scroll = if autoscroll { "ON" } else { "OFF" };
    Footer {
        status: format!("Console {} | Autoscroll: {}", status, scroll),
        hints: vec![
            ("[R]Play", 1),
            ("[T]Stop", 1),
            ("[↑↓/PgUp/PgDn]Scroll", 3),
            ("[G]End", 2),
            ("[A]utoscroll", 2),
            ("[m]Menu", 0),
            ("[H]elp", 0),
            ("[Q]uit", 0),
        ],
    }
}

/// Footer for the History (`saves` false) and Saves tabs with `count` entries, `listed` of them with the filter.
pub fn footer_history(saves: bool, count: usize, listed: usize, running: bool) -> Footer {
    let (status, enter) = if saves {
        (plural(count, "save", "saves"), "[Enter]What it needs")
    } else {
        (plural(count, "launch", "launches"), "[Enter]Restore setup")
    };
    let play = match (saves, count) {
        _ if running => ("[T]Stop", 2),
        (true, 1..) if listed == 0 => ("[Esc]Clear filter", 1),
        (true, 1..) => ("[R]Play this save", 1),
        (false, 1..) => ("[R]Play current setup", 3),
        _ => ("[R]Play", 2),
    };
    let mut hints = Vec::new();
    if listed > 0 {
        hints.push((enter, 1));
    }
    hints.extend([
        play,
        ("[/]Filter", 4),
        ("[m]Menu", 0),
        ("[Tab]Switch", 3),
        ("[H]elp", 0),
        ("[Q]uit", 0),
    ]);
    Footer { status, hints }
}

/// Footer for the welcome screen (no addons yet)
pub fn footer_welcome() -> Footer {
    Footer {
        status: "No addons yet".to_string(),
        hints: vec![
            ("[P]Add mods", 0),
            ("[R]Play", 2),
            ("[m]Menu", 0),
            ("[Tab]Switch", 3),
            ("[H]elp", 0),
            ("[Q]uit", 0),
        ],
    }
}

/// Width of the Import popup (narrower terminals: their width).
pub const IMPORT_POPUP_WIDTH: u16 = 110;
/// The details pane is beside the addon list from this width on, below it on narrower terminals.
pub const DETAILS_BESIDE_MIN_WIDTH: u16 = 100;
/// Column of the values in the details pane, after their labels.
pub const DETAILS_LABEL_WIDTH: usize = 11;
/// Shown in the details pane while the addon is read.
pub const DETAILS_READING: &str = "Reading the files…";
/// Changes that can be undone.
pub const UNDO_MAX_STEPS: usize = 50;
/// Width of the warning that the newest save won't load.
pub const LAUNCH_WARNING_WIDTH: u16 = 84;

/// Width of the App Settings popup.
pub const APP_SETTINGS_WIDTH: u16 = 76;
/// Addons named in that warning; the rest are counted.
pub const LAUNCH_WARNING_MAX_PROBLEMS: usize = 8;
/// Newest saves read before a launch to find one of the configured IWAD.
pub const LAUNCH_CHECK_MAX_SAVES: usize = 5;

/// How often the History and Saves tabs are read again while the game runs.
pub const HISTORY_REFRESH_MS: u64 = 3000;

/// Lines for the details of the selected launch or save (at most half the tab).
pub const HISTORY_DETAILS_HEIGHT: u16 = 12;

/// Addons read at the same time to check a save.
pub const SCRIPT_READERS: usize = 8;
/// How long reading them may take before a popup says what is going on.
pub const CHECKING_GRACE_MS: u64 = 100;
/// Width of that popup.
pub const CHECKING_WIDTH: u16 = 60;

/// Width of the question before mod folders are removed.
pub const REMOVE_WIDTH: u16 = 84;
/// Folders named in it; the rest are counted.
pub const REMOVE_MAX_FOLDERS: usize = 5;

/// How often the save inspector's folder search reports progress.
pub const SAVE_SEARCH_PROGRESS_MS: u128 = 100;
