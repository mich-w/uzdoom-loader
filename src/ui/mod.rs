//! Terminal UI: `App` state and types live here; behaviour is split across the child modules.

use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{
        Block, Borders, List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation,
        ScrollbarState, Tabs, Widget,
    },
    Frame, Terminal,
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
    ACTION_MENU_WIDTH, ADDON_EXTENSIONS, ADD_MODE_INPUT_HEIGHT, COLOR_ADD_MODE_TEXT, COLOR_DESELECTED_ADDON,
    COLOR_ERROR_BORDER, COLOR_ERROR_TEXT, COLOR_EXEC_FOUND, COLOR_EXEC_MISSING, COLOR_FOLDER_ENTRY,
    COLOR_MESSAGE_TEXT, COLOR_MISSING_ADDON_NAME, COLOR_SELECTED_ADDON, COLOR_SELECTED_FOLDER,
    COLOR_SELECTION, COLOR_SUGGESTION_FILE, COLOR_SUGGESTION_FOLDER, COLOR_TEXT_FIELD_FOCUSED,
    COLOR_TITLE_BAR_BG, COLOR_TITLE_TEXT, COLOR_WELCOME_ERROR, COLOR_WELCOME_TEXT,
    CONSOLE_OUTPUT_DRAIN_AMOUNT, CONSOLE_OUTPUT_MAX_LINES, MAX_PATH_SUGGESTIONS, FOOTER_HEIGHT,
    HEADER_HEIGHT, HELP_MENU_WIDTH, MESSAGE_HEIGHT, MODIFIER_BOLD, MODIFIER_CROSSED_OUT,
    MODIFIER_REVERSED, MOUSE_DOUBLE_CLICK_MS, PAGE_JUMP_ITEMS, POPUP_HEIGHT_PERCENT,
    AUTOSAVE_INTERVAL_MS, MOUSE_SCROLL_LINES, REPORT_HEIGHT_PERCENT, REPORT_SCROLL_INCREMENT, REPORT_VISIBLE_ITEMS, REPORT_WIDTH_PERCENT,
    TAB_BAR_HEIGHT, TITLE_PADDING, TUI_POLL_INTERVAL_MS, WIDGET_PADDING, LAUNCH_ERROR_TAIL_LINES,
};

use tracing::info;

use crate::config::{search_missing_addons_with_progress, Config, MissingSearch};
use crate::input::Edit;
use crate::run;

mod actions;
mod keys;
mod render;
mod state;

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

pub struct App {
    add_mode: Option<AddMode>,
    config_file: PathBuf,
    config: Config,
    console_autoscroll: bool,
    console_output: Vec<String>,
    console_rect: Option<ratatui::layout::Rect>,
    console_scroll_offset: usize,
    console_total_rows: usize,
    console_scrollbar_state: ScrollbarState,
    current_tab: Tab,
    /// Executable used when neither `--exec` nor Launch Options choose one (auto-detected).
    default_exec: String,
    /// `--exec` for this run: wins over the configured executable and is never saved.
    exec_override: Option<String>,
    /// Last executable checked for the header, and whether it exists.
    exec_status: (String, bool),
    fake_launch: bool,
    folder_add_mode: Option<FolderAddMode>,
    folder_list_rect: Option<ratatui::layout::Rect>,
    folder_list_state: ListState,
    folder_menu_list_state: ListState,
    folder_menu_mode: bool,
    folder_menu_scrollbar_state: ScrollbarState,
    game: Option<run::GameProcess>,
    game_process_running: bool,
    help_list_state: ListState,
    help_mode: bool,
    help_scrollbar_state: ScrollbarState,
    last_click_item: Option<usize>,
    last_mouse_click: Option<Instant>,
    last_mouse_pos: Option<(u16, u16)>,
    launch_options: Option<LaunchOptionsEdit>,
    profiles_popup: Option<ProfilesPopup>,
    /// Clear-config confirmation: selected option (see `CLEAR_OPTIONS`) while it is open.
    clear_confirm: Option<usize>,
    /// Clickable areas recorded while drawing the last frame; the last one under the pointer wins.
    click_regions: Vec<(Rect, ClickTarget)>,
    /// Scrollbar being dragged (and its area) between mouse down and up.
    scrollbar_drag: Option<(ScrollTarget, Rect)>,
    /// Addons tree filter (case-insensitive substring of the file name); empty = no filter.
    filter: String,
    /// Cursor in `filter` while it is being edited (`/`); `None` when not editing.
    filter_cursor: Option<usize>,
    launch_error_mode: bool,
    /// Last console lines shown in the Launch Error popup.
    launch_error_output: String,
    /// Exit message, shown in the popup title.
    launch_error_title: String,
    /// Scroll offset in display rows; clamped (and initially at the bottom) when drawing.
    launch_error_scroll: usize,
    launch_error_rows: usize,
    scan_progress: Arc<std::sync::Mutex<crate::config::SearchProgress>>,
    scan_total: usize,
    list_rect: Option<ratatui::layout::Rect>,
    list_scrollbar_state: ScrollbarState,
    list_state: ListState,
    menu_list_state: ListState,
    menu_mode: bool,
    menu_scrollbar_state: ScrollbarState,
    message: String,
    missing_report_list_state: ListState,
    missing_report_mode: bool,
    missing_report_scroll_offset: usize,
    missing_report_scrollbar_state: ScrollbarState,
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
    /// Executables to pick from, with where they were found (`None` = not installed).
    pub executables: Vec<(String, Option<PathBuf>)>,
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
}

/// Profiles popup state.
#[derive(Debug, Default)]
pub struct ProfilesPopup {
    pub list_state: ListState,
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
    ScanList,
    MenuList,
    FolderMenuList,
    HelpList,
    ProfileList,
    SuggestionList,
    LaunchField(usize),
    /// ◀ / ▶ of a Launch Options selector: focus field, then press Left/Right.
    LaunchArrow(usize, KeyCode),
    LaunchButton(usize),
    ClearOption(usize),
    Scrollbar(ScrollTarget),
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
pub const CLEAR_OPTIONS: [&str; 3] = ["Clear addons & scan paths", "Reset everything", "Cancel"];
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

pub type FolderAddMode = AddMode;

impl AddMode {
    pub fn new(show_suggestions: bool, folders_only: bool) -> Self {
        AddMode {
            input: String::new(),
            cursor: 0,
            suggestions: Vec::new(),
            selected_suggestion: None,
            show_suggestions,
            folders_only,
            error: None,
        }
    }

    /// Recompute suggestions for the current input and clear the highlight.
    pub fn refresh_suggestions(&mut self) {
        self.suggestions.clear();
        self.selected_suggestion = None;
        let input = self.input.trim();
        if !self.show_suggestions || input.is_empty() {
            return;
        }

        let (search_base, pattern) = App::parse_path_parts(input);
        let show_hidden = pattern.starts_with('.');
        for line in crate::utils::list_files(&search_base, &pattern, MAX_PATH_SUGGESTIONS) {
            let is_folder = line.ends_with('/');
            let name = line.trim_end_matches('/');
            if (!show_hidden && name.starts_with('.'))
                || (!is_folder && (self.folders_only || !is_addon_file(Path::new(name))))
            {
                continue;
            }
            let mut path = search_base.join(name).to_string_lossy().to_string();
            if is_folder {
                path.push('/');
            }
            self.suggestions.push(AddSuggestion { path, is_folder });
        }
        self.suggestions
            .sort_by(|a, b| b.is_folder.cmp(&a.is_folder).then_with(|| a.path.cmp(&b.path)));
    }

    /// Move the highlight; entering the list from the input picks the first (↓) or last (↑) entry.
    pub fn select_suggestion(&mut self, direction: i32) {
        let count = self.suggestions.len();
        if count == 0 {
            return;
        }
        self.selected_suggestion = Some(match (self.selected_suggestion, direction > 0) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(i), true) => (i + 1).min(count - 1),
            (Some(i), false) => i.saturating_sub(1),
        });
    }

    /// Put the highlighted suggestion into the input. Returns false when nothing is highlighted.
    pub fn fill_selected(&mut self) -> bool {
        let Some(path) = self
            .selected_suggestion
            .and_then(|i| self.suggestions.get(i))
            .map(|s| s.path.clone())
        else {
            return false;
        };
        self.input = path;
        self.cursor = self.input.chars().count();
        self.error = None;
        self.refresh_suggestions();
        true
    }
}

/// Shorten a path under `$HOME` to `~/...` for display.
fn display_path(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && Path::new(path).starts_with(&home) => {
            format!("~{}", &path[home.trim_end_matches('/').len()..])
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
    Console,
}

impl Tab {
    fn next(self) -> Self {
        match self {
            Tab::Addons => Tab::ScanPaths,
            Tab::ScanPaths => Tab::Console,
            Tab::Console => Tab::Addons,
        }
    }

    fn prev(self) -> Self {
        match self {
            Tab::Addons => Tab::Console,
            Tab::ScanPaths => Tab::Addons,
            Tab::Console => Tab::ScanPaths,
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Tab::Addons => " Addons ",
            Tab::ScanPaths => " Scan Paths ",
            Tab::Console => " Console ",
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
    AddAddon,
    ToggleSuggestions,
    RescanMissing,
    LaunchConfig,
    StopGame,
    Profiles,
    ClearConfig,
    ToggleConsoleAutoscroll,
    Quit,
}

pub fn run_tui(
    config: Config,
    config_file: &Path,
    exec_override: Option<&str>,
    fake_launch: bool,
) -> io::Result<()> {
    let default_exec = crate::utils::auto_detect_game_exec();
    let mut app = App::new(config, config_file.to_path_buf(), &default_exec, fake_launch)
        .with_exec_override(exec_override);

    if !app.config.missing_addons.is_empty() || !app.config.missing_scan_paths.is_empty() {
        app.open_missing_report();
    }

    let result = {
        let _guard = TerminalGuard::enter()?;
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        let result = event_loop(&mut terminal, &mut app);
        let _ = terminal.show_cursor();
        result
    };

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

    let saved = app.config.save(config_file);
    result.and(saved)
}

/// Raw mode + alternate screen + mouse capture for the lifetime of the value. Also restores the
/// terminal before a panic message is printed.
struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let guard = TerminalGuard;
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        crate::log::TUI_ACTIVE.store(true, Ordering::SeqCst);

        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            Self::restore();
            previous_hook(info);
        }));
        Ok(guard)
    }

    fn restore() {
        crate::log::TUI_ACTIVE.store(false, Ordering::SeqCst);
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        Self::restore();
    }
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> io::Result<()> {
    loop {
        app.check_scan_complete();
        app.check_console_output();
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
                let typing = app.add_mode.is_some() || app.folder_add_mode.is_some() || app.filter_cursor.is_some();
                if !app.message.is_empty() && !app.is_popup_active() && !typing {
                    match key.code {
                        KeyCode::Esc => {
                            app.message.clear();
                            continue;
                        }
                        KeyCode::Enter => app.message.clear(),
                        _ => {}
                    }
                }

                if key.code == KeyCode::Esc && app.missing_report_mode {
                    if app.scan_handle.is_some() {
                        app.scan_cancel.store(true, Ordering::SeqCst);
                        app.scan_interrupted = true;
                    } else {
                        app.missing_report_mode = false;
                    }
                    continue;
                }

                app.handle_key(key.code, key.modifiers);
            }
            Event::Mouse(mouse) => app.handle_mouse_event(mouse),
            _ => {}
        }

        if !app.running {
            break;
        }
    }

    Ok(())
}
