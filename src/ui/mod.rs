//! Terminal UI: `App` state and types live here; behaviour is split across the child modules.

use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
        KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::enable_raw_mode,
};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{
        Block, Borders, List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation,
        ScrollbarState, Tabs, Widget,
    },
    DefaultTerminal, Frame,
};
use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    sync::mpsc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use crate::types::{
    ACTION_MENU_WIDTH, COMPACT_BELOW_HEIGHT, ADDON_EXTENSIONS, ADD_MODE_INPUT_HEIGHT, COLOR_ADD_MODE_TEXT, COLOR_DESELECTED_ADDON,
    COLOR_ERROR_BORDER, COLOR_ERROR_TEXT, COLOR_EXEC_FOUND, COLOR_EXEC_MISSING, COLOR_FOLDER_ENTRY, COLOR_FOLDER_PATH,
    COLOR_MESSAGE_TEXT, COLOR_MISSING_ADDON_NAME, COLOR_SELECTED_ADDON, COLOR_SELECTED_FOLDER,
    COLOR_SELECTION, COLOR_SUGGESTION_FILE, COLOR_SUGGESTION_FOLDER, COLOR_TEXT_FIELD_FOCUSED,
    COLOR_TITLE_BAR_BG, COLOR_TITLE_TEXT, COLOR_WELCOME_ERROR, COLOR_WELCOME_TEXT,
    CONSOLE_OUTPUT_DRAIN_AMOUNT, CONSOLE_OUTPUT_MAX_LINES, MAX_PATH_SUGGESTIONS, PATH_INPUT_START, FOOTER_HEIGHT,
    HEADER_HEIGHT, HELP_MENU_WIDTH, MESSAGE_HEIGHT, MODIFIER_BOLD, MODIFIER_CROSSED_OUT,
    DETAILS_BESIDE_MIN_WIDTH, DETAILS_LABEL_WIDTH, DETAILS_READING, IMPORT_POPUP_WIDTH, APP_SETTINGS_WIDTH, WHEEL_GAIN, WHEEL_MAX_SPEED, WHEEL_QUICK_MS, QUIT_AFTER_LAUNCH_MS, LAUNCH_CHECK_MAX_SAVES, LAUNCH_WARNING_MAX_PROBLEMS, LAUNCH_WARNING_WIDTH, MODIFIER_REVERSED, UNDO_MAX_STEPS, MOUSE_DOUBLE_CLICK_MS, TREE_ARROW_WIDTH, DRAG_SCROLL_MS, DROP_LINE_LABEL, TIP_ORDER, TITLE_ADDONS, TITLE_ORDER_VIEW, ORDER_VIEW_EMPTY, FooterItem, TIP_NONE_ENABLED, longest_fitting, WELCOME_CHECK_MS, TREE_CHECKBOX, SCAN_CHECKBOX, PAGE_JUMP_ITEMS,
    AUTOSAVE_INTERVAL_MS, MOUSE_SCROLL_LINES, REPORT_HEIGHT_PERCENT, REPORT_WIDTH_PERCENT,
    TAB_BAR_HEIGHT, TITLE_PADDING, TUI_POLL_INTERVAL_MS, LAUNCH_ERROR_TAIL_LINES, HISTORY_REFRESH_MS,
    HISTORY_DETAILS_HEIGHT, SAVE_SEARCH_PROGRESS_MS, CHECKING_GRACE_MS, CHECKING_WIDTH, REMOVE_WIDTH, REMOVE_MAX_FOLDERS,
};

use tracing::info;

use crate::config::{search_missing_addons_with_progress, Config, MissingSearch};
use crate::input::Edit;
use crate::run;
use crate::utils::{count_of, plural_s};

mod actions;
mod app_settings;
mod details;
mod drag;
mod history_tabs;
mod keys;
mod render;
mod scroll_text;
mod scrolling;
mod checking;
mod undo;
mod welcome;
mod state;

pub use state::launch_files;
pub use welcome::{welcome_lines, IwadStep};

use checking::AfterReading;
pub use checking::Checking;
pub use scrolling::Wheel;
use scroll_text::{draw_scrollbar, ScrollText};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeItem {
    Folder {
        name: String,
        expanded: bool,
        child_count: usize,
    },
    File {
        /// Addon key in `Config::addons`.
        name: String,
        /// Display name (file name).
        label: String,
        selected: bool,
    },
}

/// The tree item under the cursor plus an addon of its run: for a folder header, the run's first addon
/// (a folder has one header per run of its addons in the load order), for an addon, itself.
#[derive(Debug, Clone)]
pub(crate) struct CursorAnchor {
    item: TreeItem,
    run_key: String,
}

pub struct App {
    config_file: PathBuf,
    config: Config,
    console_output: Vec<String>,
    current_tab: Tab,
    /// Executable used when neither `--exec` nor Launch Options choose one (auto-detected).
    default_exec: String,
    /// `--exec` for this run: wins over the configured executable and is never saved.
    exec_override: Option<String>,
    /// Last executable checked for the header: (exec, whether it exists, `engine::engine_label`).
    exec_status: (String, bool, String),
    /// The game this executable runs without an IWAD in Launch Options (`iwad::engine_default`).
    default_iwad: Option<String>,
    fake_launch: bool,
    folder_list_rect: Option<ratatui::layout::Rect>,
    folder_list_state: ListState,
    folder_menu_list_state: ListState,
    game: Option<run::GameProcess>,
    help_list_state: ListState,
    last_mouse_click: Option<Instant>,
    last_mouse_pos: Option<(u16, u16)>,
    /// The popup (or path input) on top of the tabs; at most one at a time.
    popup: Option<Popup>,
    console_view: ScrollText,
    launch_error_view: ScrollText,
    report_view: ScrollText,
    /// Import preview.
    import_view: ScrollText,
    /// Save inspector report.
    save_view: ScrollText,
    /// The details pane of the Addons tab, when open.
    details: Option<details::DetailsPane>,
    /// What the welcome screen last found (IWADs), while it is shown.
    welcome: Option<welcome::WelcomeCheck>,
    /// Clashes between enabled addons (`contents::conflicts`), by addon key, for the addons in `conflicts_of`.
    conflicts: std::collections::BTreeMap<String, Vec<String>>,
    conflicts_of: Vec<(String, PathBuf)>,
    /// Maps of the addons read so far, with the file's last change when it was read.
    maps_read: std::collections::HashMap<PathBuf, (std::time::SystemTime, Vec<String>)>,
    /// Launch history file; `None` with `--fake-launch` (kept in `history` only, never written).
    history_file: Option<PathBuf>,
    /// Launches of this session when there's no history file.
    history: Vec<crate::history::Launch>,
    /// What the History and Saves tabs show.
    history_lists: history_tabs::HistoryLists,
    /// Folders searched for savegames.
    save_dirs: Vec<PathBuf>,
    /// Changes `Ctrl+Z` takes back, oldest first.
    undo_steps: Vec<undo::UndoStep>,
    /// Start time of the running game's launch (its history entry).
    running_launch: Option<u64>,
    /// Clickable areas recorded while drawing the last frame; the last one under the pointer wins.
    click_regions: Vec<(Rect, ClickTarget)>,
    /// When to quit after a launch (App Settings), unless the game ended by then.
    quit_at: Option<Instant>,
    /// Scrollbar being dragged, between mouse down and up.
    scrollbar_grab: Option<scrolling::ScrollbarGrab>,
    wheel: Wheel,
    /// Addon or folder being dragged in the Addons tree, from the button going down on it.
    tree_drag: Option<drag::TreeDrag>,
    /// Addons tree filter (case-insensitive substring of the file name); empty = no filter.
    filter: String,
    /// Cursor in `filter` while it is being edited (`/`); `None` when not editing.
    filter_cursor: Option<usize>,
    /// Last console lines shown in the Launch Error popup.
    launch_error_output: String,
    /// Exit message, shown in the popup title.
    launch_error_title: String,
    scan_progress: Arc<std::sync::Mutex<crate::config::SearchProgress>>,
    scan_total: usize,
    list_rect: Option<ratatui::layout::Rect>,
    list_state: ListState,
    menu_list_state: ListState,
    message: String,
    /// Selected button of the missing report: 0 Rescan, 1 Clear, 2 Ignore (default).
    missing_report_option: usize,
    missing_report_text: String,
    running: bool,
    scan_cancel: Arc<AtomicBool>,
    scan_handle: Option<thread::JoinHandle<MissingSearch>>,
    scan_interrupted: bool,
    last_saved_json: String,
    last_autosave_check: Instant,
    scan_selected: usize,
    selected_item: usize,
    sug_list_state: ListState,
}

/// What is shown on top of the tabs. Keys go to it, it is drawn last, and clicks never reach behind it.
#[derive(Debug)]
pub enum Popup {
    Menu,
    FolderMenu,
    Help,
    MissingReport,
    LaunchError,
    /// Clear Config confirmation with the selected option (see `CLEAR_OPTIONS`).
    ClearConfirm(usize),
    /// Before removing whole mod folders from the list.
    ConfirmRemove(ConfirmRemove),
    Profiles(ProfilesPopup),
    LaunchOptions(LaunchOptionsEdit),
    /// Add Addon/Folder (Addons tab) or Add Folder (Scan Paths, `folders_only`).
    AddPath(AddMode),
    /// Import a setup from a launch command, script or engine log.
    Import(ImportPopup),
    /// A savegame checked against the addons (opened from the Saves tab).
    Save(Box<SavePopup>),
    /// Before a launch: the newest save won't load with the enabled addons.
    LaunchWarning(LaunchWarning),
    /// Reading the addons for a check against a save.
    Checking(Checking),
    /// App Settings with the selected row.
    AppSettings(usize),
}

/// Mod folders about to be removed with their addons.
#[derive(Debug, Clone)]
pub struct ConfirmRemove {
    pub folders: Vec<String>,
    /// The selected button (`REMOVE_BUTTONS`).
    pub button: usize,
}

pub const REMOVE_BUTTONS: [&str; 2] = ["Remove", "Cancel"];
pub const REMOVE_CANCEL: usize = 1;

/// The newest save and why it wouldn't load with what is about to be launched.
#[derive(Debug, Clone)]
pub struct LaunchWarning {
    pub save: crate::history::Save,
    pub title: String,
    pub map: String,
    /// One line per addon that differs (`savegame::load_problems`).
    pub problems: Vec<String>,
    /// The setup that loads the save (`App::play_setup`), if it is known.
    pub play: Option<crate::import::Imported>,
    /// The selected button (index into `buttons()`).
    pub button: usize,
}

/// Launch warning buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchWarningButton {
    Launch,
    /// Switch to the save's setup and start the game in the save.
    PlaySave,
    Inspect,
    Cancel,
}

impl LaunchWarningButton {
    pub fn label(self) -> &'static str {
        match self {
            LaunchWarningButton::Launch => "Launch anyway",
            LaunchWarningButton::PlaySave => "Play the save",
            LaunchWarningButton::Inspect => "Inspect save",
            LaunchWarningButton::Cancel => "Cancel",
        }
    }
}

impl LaunchWarning {
    pub fn buttons(&self) -> Vec<LaunchWarningButton> {
        use LaunchWarningButton::*;
        if self.play.is_some() { vec![Launch, PlaySave, Inspect, Cancel] } else { vec![Launch, Inspect, Cancel] }
    }
}

/// Save inspector: what a savegame needs (its ACS modules and the files that have them).
#[derive(Debug)]
pub struct SavePopup {
    pub report: crate::savegame::SaveReport,
    /// The launch the save was made during.
    pub launch: Option<crate::history::Launch>,
    /// The setup "Play this save" loads: its launch's, else the needed files; `None` if neither would do.
    pub play: Option<crate::import::Imported>,
    /// Files found by a search that aren't addons.
    pub found: Vec<PathBuf>,
    /// A search for the unresolved modules, running.
    pub search: Option<SaveSearch>,
    /// The selected button (`SavePopup::buttons`).
    pub button: usize,
    /// Result of the last search or action.
    pub status: Option<String>,
}

/// Save inspector buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveButton {
    /// Load the save's setup and start the game in the save.
    Play,
    /// Import preview with the files the save needs.
    UseAddons,
    /// Import preview with the launch the save was made during.
    RestoreLaunch,
    /// Look for files with the unresolved modules near the scan paths.
    Search,
    Back,
}

impl SaveButton {
    pub fn label(self) -> &'static str {
        match self {
            SaveButton::Play => "Play this save",
            SaveButton::UseAddons => "Use these addons",
            SaveButton::RestoreLaunch => "Restore its launch",
            SaveButton::Search => "Search nearby folders",
            SaveButton::Back => "Back",
        }
    }
}

impl SavePopup {
    /// The buttons that apply: playing needs a setup that loads the save, restoring a recorded launch,
    /// searching unresolved modules.
    pub fn buttons(&self) -> Vec<SaveButton> {
        let mut buttons = Vec::new();
        if self.play.is_some() {
            buttons.push(SaveButton::Play);
        }
        buttons.push(SaveButton::UseAddons);
        if self.launch.is_some() {
            buttons.push(SaveButton::RestoreLaunch);
        }
        if !self.report.unresolved().is_empty() || self.report.map_wad_missing() {
            buttons.push(SaveButton::Search);
        }
        buttons.push(SaveButton::Back);
        buttons
    }
}

/// A running `savegame::search_libraries` (in a thread).
#[derive(Debug)]
pub struct SaveSearch {
    pub events: mpsc::Receiver<crate::savegame::SearchEvent>,
    pub cancel: Arc<AtomicBool>,
    pub roots: Vec<PathBuf>,
    pub checked: usize,
    pub folder: PathBuf,
}

/// Where Esc in the Import preview leads.
#[derive(Debug, Default)]
pub enum PreviewBack {
    /// To the source typed in the popup.
    #[default]
    Source,
    /// It was opened from a tab, which is shown again.
    Tab,
    Save(Box<SavePopup>),
}

/// Import popup: the source is typed first; once read, `imported` holds the setup for the preview and
/// the buttons decide what to do with it.
#[derive(Debug, Default)]
pub struct ImportPopup {
    pub input: String,
    pub input_cursor: usize,
    /// Why the source couldn't be read (or a button can't be used), shown in the popup.
    pub error: Option<String>,
    /// The setup read from the source: the preview step.
    pub imported: Option<crate::import::Imported>,
    /// The profile that is the same setup, if there is one.
    pub same_as: Option<String>,
    /// Name to save the setup under, if it should become a profile.
    pub name: String,
    pub name_cursor: usize,
    /// The selected button (`IMPORT_BUTTONS`).
    pub button: usize,
    /// Where Esc in the preview goes.
    pub back: PreviewBack,
}

/// Import preview buttons: load the setup (saved as a profile too when a name was typed), save it without
/// loading, cancel.
pub const IMPORT_BUTTONS: [&str; 3] = ["Load", "Only save profile", "Cancel"];
pub const IMPORT_LOAD: usize = 0;
pub const IMPORT_SAVE: usize = 1;
pub const IMPORT_CANCEL: usize = 2;

/// Launch Options popup state. Edits apply to `config.settings` directly; `backup` restores them on
/// cancel.
#[derive(Debug)]
pub struct LaunchOptionsEdit {
    pub backup: crate::config::Settings,
    pub focus: usize,
    /// 0 = OK, 1 = Cancel (when the buttons have focus).
    pub button: usize,
    pub warp_cursor: usize,
    pub pre_cursor: usize,
    pub post_cursor: usize,
    /// Detected IWADs (plus the configured one if it wasn't detected).
    pub iwads: Vec<crate::iwad::Iwad>,
    /// IWAD choice: 0 = engine default, 1..=iwads.len() = that IWAD, then Custom (`iwad_custom()`).
    pub iwad_choice: usize,
    /// Path or file name typed for the Custom IWAD.
    pub custom_iwad: String,
    pub iwad_cursor: usize,
    /// Engines to pick from (native, Flatpak, Snap; `path: None` = not installed).
    pub engines: Vec<crate::engine::Engine>,
    /// Executable choice: 0 = Auto, 1..=engines.len() = that engine, then Custom (`exec_custom()`).
    pub exec_choice: usize,
    /// Command, path or `flatpak:<app id>` typed for Custom.
    pub custom_exec: String,
    pub custom_cursor: usize,
    /// What "Auto" currently resolves to.
    pub auto_exec: String,
}

impl LaunchOptionsEdit {
    pub const EXEC: usize = 0;
    pub const IWAD: usize = 1;
    pub const SKILL: usize = 2;
    pub const WARP: usize = 3;
    pub const PRE: usize = 4;
    pub const POST: usize = 5;
    pub const BUTTONS: usize = 6;
    pub const FIELDS: usize = 7;

    /// The `exec_choice` of Custom.
    pub fn exec_custom(&self) -> usize {
        self.engines.len() + 1
    }

    /// `iwad_choice` of the Custom entry.
    pub fn iwad_custom(&self) -> usize {
        self.iwads.len() + 1
    }

    /// The `Settings::iwad` value for `iwad_choice` ("" = engine default).
    pub fn chosen_iwad(&self) -> String {
        match self.iwad_choice {
            0 => String::new(),
            n if n <= self.iwads.len() => self.iwads[n - 1].path.to_string_lossy().into_owned(),
            _ => self.custom_iwad.trim().to_string(),
        }
    }

    /// The `Settings::executable` value for `exec_choice` ("" = Auto).
    pub fn chosen_exec(&self) -> String {
        match self.exec_choice {
            0 => String::new(),
            n if n <= self.engines.len() => self.engines[n - 1].exec.clone(),
            _ => self.custom_exec.trim().to_string(),
        }
    }
}

/// Profiles popup state.
#[derive(Debug, Default)]
pub struct ProfilesPopup {
    pub list_state: ListState,
    /// When each profile was last launched (Unix time), read when the popup opens.
    pub last_played: std::collections::BTreeMap<String, u64>,
    /// Name being typed for a new profile or a rename.
    pub name_input: Option<NameInput>,
    /// Delete was pressed once; the next Delete removes the selected profile.
    pub confirm_delete: bool,
    /// Result or error of the last action, shown inside the popup.
    pub status: Option<String>,
}

#[derive(Debug)]
pub struct NameInput {
    pub text: String,
    pub cursor: usize,
    /// Profile being renamed; `None` when creating a new one.
    pub renaming: Option<String>,
}

/// What a left click on a region does (see `App::click_regions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickTarget {
    /// Same as pressing the key (used for `[X]Label` hints in footers and popup titles).
    Key(KeyCode),
    Tab(Tab),
    DismissMessage,
    /// Whole screen under a popup, so clicks never reach what is behind it. Menus and help close on a
    /// click outside them; other popups ignore it so nothing is discarded by accident.
    Backdrop { closes: bool },
    TreeList,
    /// Details pane: a click makes the wheel and scroll keys scroll it.
    DetailsPane,
    ScanList,
    MenuList,
    FolderMenuList,
    HelpList,
    ProfileList,
    HistoryList,
    /// Save inspector button (index into `SavePopup::buttons`).
    SaveButton(usize),
    /// Launch warning button (index into `LaunchWarning::buttons()`).
    LaunchWarningButton(usize),
    SuggestionList,
    LaunchField(usize),
    /// ◀ / ▶ of a Launch Options selector: focus field, then press Left/Right.
    LaunchArrow(usize, KeyCode),
    LaunchButton(usize),
    ClearOption(usize),
    /// Button of the mod folder removal (index into `REMOVE_BUTTONS`).
    RemoveButton(usize),
    ImportButton(usize),
    /// Row of App Settings.
    AppSetting(usize),
    Scrollbar(ScrollTarget),
}

/// The three list popups drawn by `render_list_popup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListPopup {
    Menu,
    Help,
    FolderMenu,
}

/// Scrollable things that have a scrollbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollTarget {
    Tree,
    ScanPaths,
    Console,
    Menu,
    FolderMenu,
    Help,
    Report,
    LaunchError,
    Import,
    History,
    Save,
    Details,
    Suggestions,
}

/// Key for a `[label]` hint, or `None` for hints that aren't a single key (e.g. `[←→]`, `[PgUp/PgDn]`).
pub fn hint_key(label: &str) -> Option<KeyCode> {
    match label {
        "Space" => Some(KeyCode::Char(' ')),
        "Tab" => Some(KeyCode::Tab),
        "Del" => Some(KeyCode::Delete),
        "Enter" => Some(KeyCode::Enter),
        "Esc" => Some(KeyCode::Esc),
        // `G` (end of console) differs from `g` (top); every other letter hint means the lowercase key.
        "G" => Some(KeyCode::Char('G')),
        _ => {
            let mut chars = label.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(KeyCode::Char(c.to_ascii_lowercase())),
                _ => None,
            }
        }
    }
}

/// Choices in the clear-config confirmation, in display order. Cancel is the default.
pub const CLEAR_OPTIONS: [&str; 3] = ["Clear addons & mod folders", "Reset everything", "Cancel"];
pub const CLEAR_CANCEL: usize = 2;

/// Skill names as shown by Doom, indexed by skill - 1.
pub const SKILL_NAMES: [&str; 5] = [
    "I'm too young to die",
    "Hey, not too rough",
    "Hurt me plenty",
    "Ultra-Violence",
    "Nightmare!",
];

/// State of a path input (Add Addon/Folder on the Addons tab, Add Folder on Scan Paths).
#[derive(Debug)]
pub struct AddMode {
    pub input: String,
    /// Char index into `input`.
    pub cursor: usize,
    pub suggestions: Vec<AddSuggestion>,
    /// Highlighted suggestion; `None` until the user moves into the list with ↑/↓.
    pub selected_suggestion: Option<usize>,
    pub show_suggestions: bool,
    /// Only offer and accept directories.
    pub folders_only: bool,
    /// Last validation error, shown in the input title.
    pub error: Option<String>,
}

impl AddMode {
    /// An input starting in the home folder (`PATH_INPUT_START`), its contents suggested.
    pub fn new(show_suggestions: bool, folders_only: bool) -> Self {
        let mut mode = AddMode {
            input: PATH_INPUT_START.to_string(),
            cursor: PATH_INPUT_START.chars().count(),
            suggestions: Vec::new(),
            selected_suggestion: None,
            show_suggestions,
            folders_only,
            error: None,
        };
        mode.refresh_suggestions();
        mode
    }

    /// After a typed `/`: an absolute or `~/` path typed (or pasted) right after the starting `~/`
    /// replaces it (`~//run` → `/run`, `~/~/doom` → `~/doom`).
    pub fn restart_path(&mut self) {
        // `~/C:\` on Windows.
        let drive = cfg!(windows) && self.cursor == 5 && self.input.get(3..4) == Some(":");
        if drive || (self.cursor == 3 && self.input.starts_with("~//")) || (self.cursor == 4 && self.input.starts_with("~/~/")) {
            self.input.drain(..2);
            self.cursor -= 2;
        }
    }

    /// Recompute suggestions for the current input (empty: the root folder) and clear the highlight.
    pub fn refresh_suggestions(&mut self) {
        self.suggestions.clear();
        self.selected_suggestion = None;
        if !self.show_suggestions {
            return;
        }
        let input = match self.input.trim() {
            "" => "/",
            input => input,
        };

        let (search_base, pattern) = App::parse_path_parts(input);
        let show_hidden = pattern.starts_with('.');
        for line in crate::utils::list_files(&search_base, &pattern) {
            let is_folder = line.ends_with('/');
            let name = line.trim_end_matches('/');
            if (!show_hidden && name.starts_with('.'))
                || (!is_folder && (self.folders_only || !is_addon_file(Path::new(name))))
            {
                continue;
            }
            let mut path = search_base.join(name).to_string_lossy().to_string();
            if is_folder {
                path.push(std::path::MAIN_SEPARATOR);
            }
            self.suggestions.push(AddSuggestion { path, is_folder });
        }
        self.suggestions
            .sort_by(|a, b| b.is_folder.cmp(&a.is_folder).then_with(|| a.path.cmp(&b.path)));
        // Only now: hidden and other files must not use up the limit.
        self.suggestions.truncate(MAX_PATH_SUGGESTIONS);
    }

    /// Move the highlight; entering the list from the input picks the first (↓) or last (↑) entry.
    /// Move the highlight by `delta` rows, from the start or the end if there is none yet.
    pub fn select_suggestion(&mut self, delta: isize) {
        let count = self.suggestions.len();
        if count == 0 {
            return;
        }
        self.selected_suggestion = Some(match self.selected_suggestion {
            None if delta > 0 => 0,
            None => count - 1,
            Some(i) => i.saturating_add_signed(delta).min(count - 1),
        });
    }

    /// Put the highlighted suggestion into the input (a `~/...` input stays one). Returns false when
    /// nothing is highlighted.
    pub fn fill_selected(&mut self) -> bool {
        let Some(path) = self
            .selected_suggestion
            .and_then(|i| self.suggestions.get(i))
            .map(|s| s.path.clone())
        else {
            return false;
        };
        self.input = if self.input.trim_start().starts_with('~') { display_path(&path) } else { path };
        self.cursor = self.input.chars().count();
        self.error = None;
        self.refresh_suggestions();
        true
    }
}

/// Shorten a path under `$HOME` to `~/...` for display.
pub fn display_path(path: &str) -> String {
    match crate::platform::home_dir() {
        Some(home) if Path::new(path).starts_with(&home) => {
            format!("~{}", &path[home.to_string_lossy().trim_end_matches(std::path::is_separator).len()..])
        }
        _ => path.to_string(),
    }
}

fn is_addon_file(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .is_some_and(|ext| ADDON_EXTENSIONS.contains(&ext.as_str()))
}

#[derive(Debug)]
pub struct AddSuggestion {
    pub path: String,
    pub is_folder: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Addons,
    ScanPaths,
    History,
    Saves,
    Console,
}

impl Tab {
    /// In the order of the tab bar; the keys `1`, `2`, ... show them.
    pub const ALL: [Tab; 5] = [Tab::Addons, Tab::ScanPaths, Tab::History, Tab::Saves, Tab::Console];

    fn index(self) -> usize {
        self as usize
    }

    /// The tab of the number key `digit`.
    fn from_digit(digit: char) -> Option<Self> {
        Self::ALL.get((digit.to_digit(10)? as usize).checked_sub(1)?).copied()
    }

    fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    fn title(self) -> &'static str {
        match self {
            Tab::Addons => "Addons",
            Tab::ScanPaths => "Mod Folders",
            Tab::Console => "Console",
            Tab::History => "History",
            Tab::Saves => "Saves",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum FolderMenuAction {
    AddFolder,
    RemoveFolder,
    SelectAllFolders,
    DeselectAllFolders,
    RescanFolders,
    ClearConfig,
    SwitchToAddons,
    Quit,
}

struct ClearRect {
    area: Rect,
}

impl ClearRect {
    fn new(area: Rect) -> Self {
        ClearRect { area }
    }
}

impl Widget for ClearRect {
    fn render(self, area: Rect, buf: &mut ratatui::buffer::Buffer) {
        let area = area.intersection(self.area);
        if area.is_empty() {
            return;
        }
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                buf[(x, y)].set_char(' ');
                buf[(x, y)].set_style(Style::reset());
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MenuAction {
    ToggleSelection,
    ExpandFolder,
    CollapseFolder,
    ExpandAll,
    CollapseAll,
    MoveUp,
    MoveDown,
    SelectAll,
    DeselectAll,
    Delete,
    LaunchDoom,
    /// Play the save selected on the Saves tab.
    PlaySave,
    Relaunch,
    Details,
    /// Between the folders and the enabled addons in load order.
    OrderView,
    Undo,
    AddAddon,
    AppSettings,
    RescanMissing,
    RescanFolders,
    LaunchConfig,
    StopGame,
    Profiles,
    ClearConfig,
    Import,
    History,
    Saves,
    /// Enter on the History and Saves tabs.
    OpenEntry,
    ToggleConsoleAutoscroll,
    Quit,
}

impl MenuAction {
    /// The group it is listed under in the command menu.
    pub fn group(self) -> &'static str {
        match self {
            MenuAction::LaunchDoom
            | MenuAction::PlaySave
            | MenuAction::Relaunch
            | MenuAction::LaunchConfig
            | MenuAction::StopGame => "Play",
            MenuAction::ToggleSelection
            | MenuAction::MoveUp
            | MenuAction::MoveDown
            | MenuAction::ExpandFolder
            | MenuAction::CollapseFolder
            | MenuAction::Details
            | MenuAction::OpenEntry
            | MenuAction::Delete => "Selected",
            MenuAction::SelectAll
            | MenuAction::DeselectAll
            | MenuAction::ExpandAll
            | MenuAction::CollapseAll
            | MenuAction::OrderView
            | MenuAction::Undo => "List",
            MenuAction::Profiles | MenuAction::History | MenuAction::Saves | MenuAction::Import => "Setups",
            MenuAction::AddAddon
            | MenuAction::RescanFolders
            | MenuAction::RescanMissing
            | MenuAction::ClearConfig => "Files",
            MenuAction::ToggleConsoleAutoscroll => "Console",
            MenuAction::AppSettings | MenuAction::Quit => "App",
        }
    }
}

pub fn run_tui(
    config: Config,
    config_file: &Path,
    exec_override: Option<&str>,
    fake_launch: bool,
    import: Option<&str>,
) -> io::Result<()> {
    let default_exec = crate::utils::auto_detect_game_exec();
    let mut app = App::new(config, config_file.to_path_buf(), &default_exec, fake_launch)
        .with_exec_override(exec_override);

    if let Some(source) = import {
        app.open_import(Some(source));
    } else if !app.config.missing_addons.is_empty() || !app.config.missing_scan_paths.is_empty() {
        app.open_missing_report();
    }

    // `ratatui::run` panics if the terminal can't be set up: find that out first, as an error.
    enable_raw_mode()?;
    let result = ratatui::run(|terminal| {
        let _capture = InputCapture::start()?;
        let result = event_loop(terminal, &mut app);
        let _ = terminal.show_cursor();
        result
    });

    if let Some(game) = &app.game {
        if game.fake {
            game.stop();
        } else {
            info!(
                "Exiting while the game is still running; its output continues in {}",
                crate::log::game_log_path().display()
            );
        }
    }

    if app.config.protected_path.as_deref() == Some(config_file) {
        tracing::warn!("Not saving over {}: it could not be loaded or backed up", config_file.display());
        return result;
    }
    let saved = app.config.save(config_file);
    result.and(saved)
}

/// What the TUI needs on top of `ratatui::run` (raw mode, alternate screen, restoring both after a panic):
/// mouse capture, bracketed paste, and no log output to stderr, for the lifetime of the value. A panic
/// ends them before its message is printed.
struct InputCapture;

impl InputCapture {
    fn start() -> io::Result<Self> {
        let capture = InputCapture;
        execute!(io::stdout(), EnableMouseCapture)?;
        // Old Windows consoles can't: pasted text then arrives as typed keys.
        let _ = execute!(io::stdout(), EnableBracketedPaste);
        crate::log::TUI_ACTIVE.store(true, Ordering::SeqCst);

        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            Self::stop();
            previous_hook(info);
        }));
        Ok(capture)
    }

    fn stop() {
        crate::log::TUI_ACTIVE.store(false, Ordering::SeqCst);
        let _ = execute!(io::stdout(), DisableMouseCapture);
        let _ = execute!(io::stdout(), DisableBracketedPaste);
    }
}

impl Drop for InputCapture {
    fn drop(&mut self) {
        Self::stop();
    }
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
) -> io::Result<()> {
    let mut mouse = true; // captured by `InputCapture`
    loop {
        if app.config.preferences.mouse != mouse {
            mouse = !mouse;
            if mouse {
                execute!(io::stdout(), EnableMouseCapture)?;
            } else {
                execute!(io::stdout(), DisableMouseCapture)?;
            }
        }
        app.check_scan_complete();
        app.check_save_search();
        app.check_reading();
        app.check_console_output();
        app.check_history();
        app.check_quit();
        if !app.running {
            break;
        }
        app.autosave();

        terminal.draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })?;

        if !event::poll(Duration::from_millis(TUI_POLL_INTERVAL_MS))? {
            continue;
        }

        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                tracing::debug!("Key event: {:?} modifiers: {:?}", key.code, key.modifiers);
                // Esc first dismisses the message bar; Enter clears it and still does its normal job.
                let typing = app.is_add_mode() || app.filter_cursor.is_some();
                if !app.message.is_empty() && !app.is_popup_active() && !typing && !app.is_dragging() {
                    match key.code {
                        KeyCode::Esc => {
                            app.message.clear();
                            continue;
                        }
                        KeyCode::Enter => app.message.clear(),
                        _ => {}
                    }
                }

                app.handle_key(key.code, key.modifiers);
            }
            Event::Mouse(mouse) => app.handle_mouse_event(mouse),
            Event::Paste(text) => app.handle_paste(&text),
            _ => {}
        }

        if !app.running {
            break;
        }
    }

    Ok(())
}
