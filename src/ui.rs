use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseEvent, MouseEventKind,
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
    CONSOLE_OUTPUT_DRAIN_AMOUNT, CONSOLE_OUTPUT_MAX_LINES, FD_OUTPUT_LINES_MAX, FOOTER_HEIGHT,
    HEADER_HEIGHT, HELP_MENU_WIDTH, MESSAGE_HEIGHT, MODIFIER_BOLD, MODIFIER_CROSSED_OUT,
    MODIFIER_REVERSED, MOUSE_DOUBLE_CLICK_MS, PAGE_JUMP_ITEMS, POPUP_HEIGHT_PERCENT,
    REPORT_HEIGHT_PERCENT, REPORT_SCROLL_INCREMENT, REPORT_VISIBLE_ITEMS, REPORT_WIDTH_PERCENT,
    TAB_BAR_HEIGHT, TITLE_PADDING, TUI_POLL_INTERVAL_MS, WIDGET_PADDING, LAUNCH_ERROR_TAIL_LINES,
};

use tracing::info;

use crate::config::{search_missing_addons, Config, MissingSearch};
use crate::input::Edit;
use crate::run;

#[derive(Debug)]
pub enum TreeItem {
    Folder {
        name: String,
        expanded: bool,
        child_count: usize,
    },
    File {
        name: String,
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
    console_scrollbar_state: ScrollbarState,
    current_tab: Tab,
    exec_available: bool,
    fake_launch: bool,
    folder_add_mode: Option<FolderAddMode>,
    folder_list_rect: Option<ratatui::layout::Rect>,
    folder_list_state: ListState,
    folder_menu_list_state: ListState,
    folder_menu_mode: bool,
    folder_menu_scrollbar_state: ScrollbarState,
    game: Option<run::GameProcess>,
    game_exec: String,
    game_process_running: bool,
    help_list_state: ListState,
    help_mode: bool,
    help_scrollbar_state: ScrollbarState,
    last_click_item: Option<usize>,
    last_mouse_click: Option<Instant>,
    last_mouse_pos: Option<(u16, u16)>,
    launch_config_backup: Option<(String, String)>,
    launch_config_btn_select: usize,
    launch_config_focus: usize,
    launch_config_mode: bool,
    launch_config_post_cursor: usize,
    launch_config_pre_cursor: usize,
    launch_error_mode: bool,
    launch_error_output: String,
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
    scroll_offset: usize,
    selected_item: usize,
    sug_list_state: ListState,
}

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
        for line in crate::utils::list_files(&search_base, &pattern, &[], FD_OUTPUT_LINES_MAX) {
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
    SwitchToAddons,
    Quit,
}

impl App {
    pub fn get_folder_menu_commands() -> Vec<(&'static str, &'static str, FolderMenuAction)> {
        vec![
            ("Add Folder", "P     ", FolderMenuAction::AddFolder),
            ("Remove Folder", "Del  ", FolderMenuAction::RemoveFolder),
            ("Select All", "A     ", FolderMenuAction::SelectAllFolders),
            (
                "Deselect All",
                "D     ",
                FolderMenuAction::DeselectAllFolders,
            ),
            ("Rescan Folders", "R     ", FolderMenuAction::RescanFolders),
            (
                "Switch to Addons",
                "Tab   ",
                FolderMenuAction::SwitchToAddons,
            ),
            ("Quit", "Q     ", FolderMenuAction::Quit),
        ]
    }

    pub fn execute_folder_menu_action(&mut self, action: FolderMenuAction) {
        self.folder_menu_mode = false;
        match action {
            FolderMenuAction::AddFolder => self.enter_folder_add_mode(),
            FolderMenuAction::RemoveFolder => {
                let folder_keys: Vec<String> = self.config.folders.keys().cloned().collect();
                if !folder_keys.is_empty() && self.selected_item < folder_keys.len() {
                    let path = folder_keys[self.selected_item].clone();
                    self.config.delete_folder(&path);
                    self.message = format!("Removed folder: {}", path);
                    if self.selected_item >= self.config.folders.len() {
                        self.selected_item = self.config.folders.len().saturating_sub(1);
                    }
                    self.folder_list_state.select(Some(self.selected_item));
                }
            }
            FolderMenuAction::SelectAllFolders => {
                self.config.select_all_folders();
            }
            FolderMenuAction::DeselectAllFolders => {
                self.config.deselect_all_folders();
            }
            FolderMenuAction::RescanFolders => {
                self.config.rescan_configured_folders();
                self.message = "Folders rescanned.".to_string();
            }
            FolderMenuAction::SwitchToAddons => {
                self.current_tab = Tab::Addons;
                self.selected_item = 0;
                self.list_state.select(Some(self.selected_item));
            }
            FolderMenuAction::Quit => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
        }
    }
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
    ToggleConsoleAutoscroll,
    Quit,
}

impl App {
    pub fn new(config: Config, config_file: PathBuf, game_exec: &str, fake_launch: bool) -> Self {
        let mut list_state = ListState::default();
        if !config.addons.is_empty() {
            list_state.select(Some(0));
        }
        let message = config.load_warning.clone().unwrap_or_default();
        App {
            config,
            config_file,
            list_state,
            selected_item: 0,
            message,
            running: true,
            exec_available: crate::utils::is_command_available(game_exec),
            game: None,
            game_exec: game_exec.to_string(),
            fake_launch,
            launch_config_mode: false,
            last_mouse_click: None,
            last_mouse_pos: None,
            last_click_item: None,
            list_rect: None,
            scroll_offset: 0,
            add_mode: None,
            sug_list_state: ListState::default(),
            current_tab: Tab::Addons,
            folder_list_state: ListState::default(),
            folder_list_rect: None,
            folder_add_mode: None,
            folder_menu_mode: false,
            folder_menu_list_state: ListState::default(),
            folder_menu_scrollbar_state: ScrollbarState::default(),
            menu_mode: false,
            menu_list_state: ListState::default(),
            menu_scrollbar_state: ScrollbarState::default(),
            help_mode: false,
            help_list_state: ListState::default(),
            help_scrollbar_state: ScrollbarState::default(),
            missing_report_mode: false,
            missing_report_list_state: ListState::default(),
            missing_report_scrollbar_state: ScrollbarState::default(),
            missing_report_scroll_offset: 0,
            missing_report_text: String::new(),
            launch_config_focus: 0,
            launch_config_pre_cursor: 0,
            launch_config_post_cursor: 0,
            launch_config_backup: None,
            launch_config_btn_select: 0,
            launch_error_output: String::new(),
            launch_error_mode: false,
            list_scrollbar_state: ScrollbarState::default(),
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_handle: None,
            scan_interrupted: false,
            console_output: Vec::new(),
            console_scroll_offset: 0,
            console_scrollbar_state: ScrollbarState::default(),
            console_rect: None,
            console_autoscroll: true,
            game_process_running: false,
        }
    }

    fn cleanup_scan(&mut self) {
        if let Some(handle) = self.scan_handle.take() {
            self.scan_cancel.store(true, Ordering::SeqCst);
            let _ = handle.join();
        }
        self.scan_cancel.store(false, Ordering::SeqCst);
    }

    fn check_console_output(&mut self) {
        let Some(game) = &self.game else {
            return;
        };
        let mut exit = None;
        loop {
            match game.events.try_recv() {
                Ok(run::GameEvent::Output(line)) => self.console_output.push(line),
                Ok(run::GameEvent::Exited { message, failed }) => {
                    self.console_output.push(format!("--- {} ---", message));
                    exit = Some((message, failed));
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    exit.get_or_insert(("Game process ended".to_string(), false));
                    break;
                }
            }
        }
        if self.console_output.len() > CONSOLE_OUTPUT_MAX_LINES {
            self.console_output.drain(..CONSOLE_OUTPUT_DRAIN_AMOUNT);
            self.console_scroll_offset = self
                .console_scroll_offset
                .saturating_sub(CONSOLE_OUTPUT_DRAIN_AMOUNT);
        }
        if let Some((message, failed)) = exit {
            info!("{}", message);
            self.game = None;
            self.game_process_running = false;
            self.message = message.clone();
            if failed {
                let tail_start = self.console_output.len().saturating_sub(LAUNCH_ERROR_TAIL_LINES);
                let mut text = message;
                text.push_str("\n\n");
                text.push_str(&self.console_output[tail_start..].join("\n"));
                self.launch_error_output = text;
                self.launch_error_mode = true;
            }
        }
    }

    fn set_report_text(&mut self, text: String, autoscroll: bool) {
        self.missing_report_text = text;
        if autoscroll {
            let total_lines = self.missing_report_text.lines().count();
            self.missing_report_scroll_offset = total_lines.saturating_sub(REPORT_VISIBLE_ITEMS);
        } else {
            self.missing_report_scroll_offset = 0;
        }
    }

    fn rescan_missing_in_report(&mut self) {
        if self.scan_handle.is_some() {
            return;
        }
        self.scan_cancel.store(false, Ordering::SeqCst);
        self.scan_interrupted = false;

        let cancel = Arc::clone(&self.scan_cancel);
        let names = self.config.missing_addons.clone();
        let roots = self.config.missing_search_roots();

        let handle = thread::spawn(move || search_missing_addons(&names, &roots, &cancel));

        self.scan_handle = Some(handle);
        self.set_report_text(
            "--- Starting rescan (Esc to interrupt) ---\n".to_string(),
            false,
        );
    }

    fn check_scan_complete(&mut self) {
        let finished = self.scan_handle.as_ref().is_some_and(|h| h.is_finished());
        if !finished {
            return;
        }
        if let Some(Ok(result)) = self.scan_handle.take().map(|h| h.join()) {
            self.config.apply_missing_search(&result);
            if self.scan_interrupted {
                self.message = "Scan interrupted.".to_string();
                self.scan_interrupted = false;
            }
            let text = format!("--- Rescan ---\n{}--- End of rescan ---\n", result.report);
            self.set_report_text(text, true);
        }
        self.scan_cancel.store(false, Ordering::SeqCst);
    }

    fn clear_missing_in_report(&mut self) {
        self.cleanup_scan();
        let addon_count = self.config.missing_addons.len();
        let scan_path_count = self.config.missing_scan_paths.len();
        self.config.clear_missing_addons();
        let mut text = String::new();
        text.push_str(&format!(
            "Removed {} missing addons and {} missing scan paths from config.\n",
            addon_count, scan_path_count
        ));
        text.push_str("Reload the view to see changes.\n");
        self.set_report_text(text, false);
        self.missing_report_mode = false;
    }

    fn scroll_report_down(&mut self) {
        let total_lines = self.missing_report_text.lines().count();
        let max_offset = total_lines;
        if self.missing_report_scroll_offset < max_offset {
            self.missing_report_scroll_offset += REPORT_SCROLL_INCREMENT;
        }
    }

    fn scroll_report_up(&mut self) {
        if self.missing_report_scroll_offset > 0 {
            self.missing_report_scroll_offset -= REPORT_SCROLL_INCREMENT;
        }
    }

    fn handle_report_mouse_scroll(&mut self, scroll_down: bool) {
        if scroll_down {
            self.scroll_report_down();
        } else {
            self.scroll_report_up();
        }
    }

    fn scroll_list_state(list: &mut ListState, count: usize, scroll_down: bool) {
        if let Some(current) = list.selected() {
            if scroll_down {
                if current < count - 1 {
                    list.select(Some(current + 1));
                }
            } else if current > 0 {
                list.select(Some(current - 1));
            }
        }
    }

    pub fn enter_add_mode(&mut self) {
        self.add_mode = Some(AddMode::new(self.config.settings.show_suggestions, false));
    }

    pub fn enter_folder_add_mode(&mut self) {
        self.folder_add_mode = Some(AddMode::new(self.config.settings.show_suggestions, true));
    }

    /// Split path input into (directory to list, file name prefix to match).
    fn parse_path_parts(input: &str) -> (PathBuf, String) {
        let expanded = crate::input::expand_path(input);
        if input.ends_with(std::path::MAIN_SEPARATOR) || input == "~" {
            return (expanded, String::new());
        }
        let pattern = expanded
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let search_base = expanded
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("/"));
        (search_base, pattern)
    }

    fn render_suggestions_list(
        suggestions: &[AddSuggestion],
        selected: Option<usize>,
    ) -> Vec<ListItem<'_>> {
        suggestions
            .iter()
            .enumerate()
            .map(|(idx, sug)| {
                let icon = if sug.is_folder { "📁" } else { "📄" };
                let name = Path::new(sug.path.trim_end_matches('/'))
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| sug.path.clone());
                let text = format!("{} {}{}", icon, name, if sug.is_folder { "/" } else { "" });
                let style = if sug.is_folder {
                    Style::reset().fg(COLOR_SUGGESTION_FOLDER)
                } else {
                    Style::reset().fg(COLOR_SUGGESTION_FILE)
                };
                if let Some(selected) = selected {
                    if idx == selected {
                        ListItem::new(Span::styled(text, style.add_modifier(MODIFIER_REVERSED)))
                    } else {
                        ListItem::new(Span::styled(text, style))
                    }
                } else {
                    ListItem::new(Span::styled(text, style))
                }
            })
            .collect()
    }

    fn render_suggestions(
        f: &mut Frame,
        add_chunk: ratatui::layout::Rect,
        suggestions: &[AddSuggestion],
        selected: Option<usize>,
        title: &str,
        list_state: &mut ListState,
    ) {
        let sug_height = (add_chunk.height as u16).saturating_sub(WIDGET_PADDING);
        if sug_height > 0 {
            let sug_rect = ratatui::layout::Rect {
                x: add_chunk.x,
                y: add_chunk.y + WIDGET_PADDING,
                width: add_chunk.width,
                height: sug_height,
            };

            let sug_items = Self::render_suggestions_list(suggestions, selected);

            list_state.select(selected);
            let sug_block = Block::default().borders(Borders::ALL).title(title);
            let sug_list = List::new(sug_items).block(sug_block);
            f.render_stateful_widget(sug_list, sug_rect, list_state);
        }
    }

    pub fn is_add_mode(&self) -> bool {
        self.add_mode.is_some()
    }

    pub fn is_popup_active(&self) -> bool {
        self.launch_config_mode
            || self.menu_mode
            || self.help_mode
            || self.folder_menu_mode
            || self.missing_report_mode
            || self.launch_error_mode
    }

    fn active_path_input(&mut self) -> Option<&mut AddMode> {
        self.folder_add_mode.as_mut().or(self.add_mode.as_mut())
    }

    fn handle_path_input_key(&mut self, key: KeyEvent) {
        let Some(mode) = self.active_path_input() else {
            return;
        };
        match key.code {
            KeyCode::Esc => {
                self.add_mode = None;
                self.folder_add_mode = None;
            }
            KeyCode::Tab => {
                mode.show_suggestions = !mode.show_suggestions;
                mode.refresh_suggestions();
                let show = mode.show_suggestions;
                self.config.settings.show_suggestions = show;
                let _ = self.config.save(&self.config_file);
            }
            KeyCode::Up => mode.select_suggestion(-1),
            KeyCode::Down => mode.select_suggestion(1),
            KeyCode::Enter => {
                if !mode.fill_selected() {
                    self.confirm_path_input();
                }
            }
            _ => {
                if crate::input::edit_text(&mut mode.input, &mut mode.cursor, key) == Edit::Changed {
                    mode.error = None;
                    mode.refresh_suggestions();
                }
            }
        }
    }

    /// Add the typed path: a folder (scanned recursively) or a single WAD/PK3 file. Keeps the input
    /// open with an error when the path can't be used.
    fn confirm_path_input(&mut self) {
        let Some(mode) = self.active_path_input() else {
            return;
        };
        let typed = mode.input.trim().to_string();
        if typed.is_empty() {
            return;
        }
        let path = crate::input::expand_path(&typed);
        let folders_only = mode.folders_only;

        if path.is_dir() {
            self.config.add_folders(&[path.clone()]);
            self.message = format!("Added folder: {}", path.display());
        } else if path.is_file() && !folders_only && is_addon_file(&path) {
            let imported = crate::scan::import_from_files(&[path.clone()]);
            self.config.merge(imported);
            self.message = format!("Added addon: {}", path.display());
        } else {
            mode.error = Some(if !path.exists() {
                "path not found".to_string()
            } else if folders_only {
                "not a directory".to_string()
            } else {
                "only .wad and .pk3 files can be added".to_string()
            });
            return;
        }

        info!("{}", self.message);
        self.config.check_addon_paths();
        self.add_mode = None;
        self.folder_add_mode = None;
    }

    pub fn toggle_menu(&mut self) {
        self.menu_mode = !self.menu_mode;
        if self.menu_mode {
            let _commands = self.get_menu_commands();
            self.menu_list_state.select(Some(0));
        } else {
            self.menu_list_state.select(None);
        }
    }

    pub fn execute_menu_action(&mut self, action: MenuAction) {
        self.toggle_menu();
        match action {
            MenuAction::ToggleSelection => self.action_toggle_selection(),
            MenuAction::ExpandFolder => self.action_expand_folder(),
            MenuAction::CollapseFolder => self.action_collapse_folder(),
            MenuAction::ExpandAll => self.action_expand_all(),
            MenuAction::CollapseAll => self.action_collapse_all(),
            MenuAction::MoveUp => self.action_move_up(),
            MenuAction::MoveDown => self.action_move_down(),
            MenuAction::SelectAll => self.action_select_all(),
            MenuAction::DeselectAll => self.action_deselect_all(),
            MenuAction::Delete => self.action_delete(),
            MenuAction::LaunchDoom => self.action_launch_doom(),
            MenuAction::AddAddon => self.action_add_addon(),
            MenuAction::ToggleSuggestions => self.action_toggle_suggestions(),
            MenuAction::RescanMissing => self.action_rescan_missing(),
            MenuAction::LaunchConfig => self.action_launch_config(),
            MenuAction::StopGame => self.action_stop_game(),
            MenuAction::ToggleConsoleAutoscroll => self.console_autoscroll = !self.console_autoscroll,
            MenuAction::Quit => self.action_quit(),
        }
    }

    fn action_toggle_selection(&mut self) {
        let items = self.get_tree_items();
        if !items.is_empty() && self.selected_item < items.len() {
            let item = &items[self.selected_item];
            match item {
                TreeItem::Folder { name, .. } => {
                    self.config.toggle_addons_in_folder(name);
                }
                TreeItem::File { name, .. } => {
                    self.config.toggle_addon_by_name(name);
                }
            }
        }
    }

    fn action_expand_folder(&mut self) {
        let items = self.get_tree_items();
        if !items.is_empty() && self.selected_item < items.len() {
            if let Some(TreeItem::Folder { name, .. }) = items.get(self.selected_item) {
                self.config.set_folder_expanded(name, true);
            }
        }
    }

    fn action_collapse_folder(&mut self) {
        let items = self.get_tree_items();
        if !items.is_empty() && self.selected_item < items.len() {
            if let Some(TreeItem::Folder { name, .. }) = items.get(self.selected_item) {
                self.config.set_folder_expanded(name, false);
            }
        }
    }

    fn action_expand_all(&mut self) {
        self.set_all_folders_expanded(true);
    }

    fn action_collapse_all(&mut self) {
        self.set_all_folders_expanded(false);
    }

    fn set_all_folders_expanded(&mut self, expanded: bool) {
        let folders: Vec<String> = self
            .config
            .addons
            .iter()
            .filter_map(|(_name, addon)| {
                PathBuf::from(&addon.path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        for folder in &folders {
            self.config.set_folder_expanded(folder, expanded);
        }
    }

    fn action_move_up(&mut self) {
        let items = self.get_tree_items();
        if !items.is_empty() && self.selected_item < items.len() {
            let item = &items[self.selected_item];
            match item {
                TreeItem::Folder { name, .. } => {
                    let folder_path = name.clone();
                    let fragment: Vec<String> = items
                        .iter()
                        .skip(self.selected_item + 1)
                        .take_while(|i| matches!(i, TreeItem::File { .. }))
                        .filter_map(|i| {
                            if let TreeItem::File { name, .. } = i {
                                self.config
                                    .addons
                                    .get(name)
                                    .map(|a| {
                                        PathBuf::from(&a.path)
                                            .parent()
                                            .map(|p| p.to_string_lossy().to_string())
                                            .unwrap_or_else(|| "Root".to_string())
                                            == folder_path
                                    })
                                    .unwrap_or(false)
                                    .then(|| name.clone())
                            } else {
                                None
                            }
                        })
                        .collect();
                    if !fragment.is_empty() {
                        let items_before = &items[..self.selected_item];
                        let other: Vec<String> = items_before
                            .iter()
                            .rev()
                            .take_while(|i| matches!(i, TreeItem::File { .. }))
                            .filter_map(|i| {
                                if let TreeItem::File { name, .. } = i {
                                    self.config
                                        .addons
                                        .get(name.as_str())
                                        .map(|a| {
                                            PathBuf::from(&a.path)
                                                .parent()
                                                .map(|p| p.to_string_lossy().to_string())
                                                .unwrap_or_else(|| "Root".to_string())
                                                != folder_path
                                        })
                                        .unwrap_or(false)
                                        .then(|| name.clone())
                                } else {
                                    None
                                }
                            })
                            .collect();
                        if !other.is_empty() {
                            let mut fragment_reversed = fragment.clone();
                            fragment_reversed.reverse();
                            self.config.swap_groups(&fragment_reversed, &other);
                        }
                    }
                }
                TreeItem::File { name, .. } => {
                    let name_clone = name.clone();
                    self.config.move_up(&name_clone);
                }
            }
        }
    }

    fn action_move_down(&mut self) {
        let items = self.get_tree_items();
        if !items.is_empty() && self.selected_item < items.len() {
            let item = &items[self.selected_item];
            match item {
                TreeItem::Folder { name, .. } => {
                    let folder_path = name.clone();
                    let fragment: Vec<String> = items
                        .iter()
                        .skip(self.selected_item + 1)
                        .take_while(|i| matches!(i, TreeItem::File { .. }))
                        .filter_map(|i| {
                            if let TreeItem::File { name, .. } = i {
                                self.config
                                    .addons
                                    .get(name)
                                    .map(|a| {
                                        PathBuf::from(&a.path)
                                            .parent()
                                            .map(|p| p.to_string_lossy().to_string())
                                            .unwrap_or_else(|| "Root".to_string())
                                            == folder_path
                                    })
                                    .unwrap_or(false)
                                    .then(|| name.clone())
                            } else {
                                None
                            }
                        })
                        .collect();
                    if !fragment.is_empty() {
                        let items_after = &items[self.selected_item + 1..];
                        let has_folder_after = items_after
                            .iter()
                            .any(|i| matches!(i, TreeItem::Folder { .. }));
                        if has_folder_after {
                            let skip_current: Vec<&TreeItem> = items_after
                                .iter()
                                .skip_while(|i| matches!(i, TreeItem::File { .. }))
                                .skip_while(|i| matches!(i, TreeItem::Folder { .. }))
                                .collect();
                            let other: Vec<String> = skip_current
                                .iter()
                                .take_while(|i| matches!(i, TreeItem::File { .. }))
                                .filter_map(|i| {
                                    if let TreeItem::File { name, .. } = i {
                                        self.config
                                            .addons
                                            .get(name)
                                            .map(|a| {
                                                PathBuf::from(&a.path)
                                                    .parent()
                                                    .map(|p| p.to_string_lossy().to_string())
                                                    .unwrap_or_else(|| "Root".to_string())
                                                    != folder_path
                                            })
                                            .unwrap_or(false)
                                            .then(|| name.clone())
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            if !other.is_empty() {
                                self.config.swap_groups(&fragment, &other);
                            }
                        }
                    }
                }
                TreeItem::File { name, .. } => {
                    let name_clone = name.clone();
                    self.config.move_down(&name_clone);
                }
            }
        }
    }

    fn action_select_all(&mut self) {
        self.config.set_all_enabled(true);
    }

    fn action_deselect_all(&mut self) {
        self.config.set_all_enabled(false);
    }

    fn action_delete(&mut self) {
        let items = self.get_tree_items();
        if !items.is_empty() && self.selected_item < items.len() {
            let item = &items[self.selected_item];
            let message = match item {
                TreeItem::Folder { name, .. } => {
                    self.config.delete_folder(name);
                    format!("Deleted folder {}", name)
                }
                TreeItem::File { name, .. } => {
                    self.config.delete_addon_by_name(name);
                    format!("Deleted {}", name)
                }
            };
            if !message.is_empty() {
                self.message = message;
            }
        }
    }

    fn action_launch_doom(&mut self) {
        self.run_uzdoom();
    }

    fn action_add_addon(&mut self) {
        self.enter_add_mode();
    }

    /// No addons configured yet: the Addons tab shows getting-started text instead of the tree.
    fn is_welcome(&self) -> bool {
        self.config.addons.is_empty()
    }

    fn action_toggle_suggestions(&mut self) {
        let _ = self.config.toggle_show_suggestions(&self.config_file);
        self.message = format!(
            "Path suggestions {}.",
            if self.config.settings.show_suggestions { "on" } else { "off" }
        );
    }

    fn action_rescan_missing(&mut self) {
        self.config.check_addon_paths();
        let has_missing =
            !self.config.missing_addons.is_empty() || !self.config.missing_scan_paths.is_empty();
        if has_missing {
            self.missing_report_mode = true;
            let mut report = String::new();
            if !self.config.missing_addons.is_empty() {
                report.push_str("The following addons are missing:\n\n");
                for name in &self.config.missing_addons {
                    report.push_str(&format!("  - {}\n", name));
                }
                report.push_str("\n");
            }
            if !self.config.missing_scan_paths.is_empty() {
                report.push_str("The following scan paths are missing:\n\n");
                for path in &self.config.missing_scan_paths {
                    report.push_str(&format!("  - {}\n", path));
                }
                report.push_str("\n");
            }
            report.push_str("Use R to rescan, C to clear missing, or I to ignore.\n");
            self.missing_report_text = report;
            self.missing_report_scroll_offset = 0;
        } else {
            self.message = "All addons and scan paths are present.".to_string();
        }
    }

    fn action_launch_config(&mut self) {
        let settings = &self.config.settings;
        self.launch_config_backup = Some((settings.pre_args.clone(), settings.post_args.clone()));
        self.launch_config_pre_cursor = settings.pre_args.chars().count();
        self.launch_config_post_cursor = settings.post_args.chars().count();
        self.launch_config_mode = true;
        self.launch_config_focus = 0;
        self.launch_config_btn_select = 0;
    }

    fn action_quit(&mut self) {
        self.running = false;
        self.message = "Exiting...".to_string();
    }

    fn action_stop_game(&mut self) {
        if let Some(game) = &self.game {
            game.stop();
            self.message = "Stopping game...".to_string();
        } else {
            self.message = "No game is running.".to_string();
        }
    }

    pub fn get_menu_commands(&self) -> Vec<(&'static str, &'static str, MenuAction)> {
        let mut commands = vec![
            ("Toggle Selection", "Space", MenuAction::ToggleSelection),
            ("Expand Folder", "Enter", MenuAction::ExpandFolder),
            ("Collapse Folder", "Left", MenuAction::CollapseFolder),
            ("Expand All", "+/= ", MenuAction::ExpandAll),
            ("Collapse All", "-   ", MenuAction::CollapseAll),
            ("Move Up", "W   ", MenuAction::MoveUp),
            ("Move Down", "S   ", MenuAction::MoveDown),
            ("Select All", "A   ", MenuAction::SelectAll),
            ("Deselect All", "D   ", MenuAction::DeselectAll),
            ("Delete", "Del ", MenuAction::Delete),
            ("Launch", "R   ", MenuAction::LaunchDoom),
            ("Add Addon", "P   ", MenuAction::AddAddon),
            ("Toggle Suggestions", "Tab ", MenuAction::ToggleSuggestions),
            ("Rescan Missing", "    ", MenuAction::RescanMissing),
            ("Edit Args", "E   ", MenuAction::LaunchConfig),
            ("Toggle Console AutScroll", "    ", MenuAction::ToggleConsoleAutoscroll),
        ];
        if self.game.is_some() {
            commands.push(("Stop Game", "T   ", MenuAction::StopGame));
        }
        commands.push(("Quit", "Q   ", MenuAction::Quit));
        commands
    }

    pub fn get_help_items() -> Vec<(&'static str, &'static str)> {
        vec![
            ("Navigate Up", "↑ / K"),
            ("Navigate Down", "↓ / J"),
            ("Jump 10 Up", "PageUp"),
            ("Jump 10 Down", "PageDown"),
            ("Toggle Selection", "Space / Enter"),
            ("Expand Folder", "→ / Enter"),
            ("Collapse Folder", "←"),
            ("Move Up", "W"),
            ("Move Down", "S"),
            ("Select All", "A"),
            ("Deselect All", "D"),
            ("Expand All", "+ / ="),
            ("Collapse All", "-"),
            ("Delete", "Delete"),
            ("Launch Game", "R"),
            ("Stop Game", "T"),
            ("Add Addon", "P"),
            ("Edit Launch Args", "E"),
            ("Toggle Suggestions", "Tab (in add mode)"),
            ("Switch Tabs", "Tab / Shift+Tab"),
            ("Toggle Menu", "M"),
            ("Folder Commands", "M (on Scan Paths tab)"),
            ("Toggle Help", "H"),
            ("Console: Scroll Bottom", "G"),
            ("Console: Scroll Top", "Shift+G"),
            ("Console: Page Up", "PageUp"),
            ("Console: Page Down", "PageDown"),
            ("Quit", "Q / Esc"),
        ]
    }

    fn sync_selection(&mut self, items: &[TreeItem]) {
        if items.is_empty() {
            self.selected_item = 0;
            self.list_state.select(None);
        } else if self.selected_item >= items.len() {
            self.selected_item = items.len().saturating_sub(1);
            self.list_state.select(Some(self.selected_item));
        } else {
            self.list_state.select(Some(self.selected_item));
        }

        let max_scroll = items
            .len()
            .saturating_sub(self.list_rect.map(|r| r.height as usize).unwrap_or(1));
        if self.scroll_offset > max_scroll {
            self.scroll_offset = max_scroll;
        }
    }

    fn track_moved_item(&mut self, original_item: &TreeItem, new_items: &[TreeItem]) {
        match original_item {
            TreeItem::Folder { name, .. } => {
                if let Some(folder_idx) = new_items
                    .iter()
                    .position(|i| matches!(i, TreeItem::Folder { name: n, .. } if n == name))
                {
                    self.selected_item = folder_idx;
                }
            }
            TreeItem::File { name, .. } => {
                for (idx, i) in new_items.iter().enumerate() {
                    if let TreeItem::File { name: n, .. } = i {
                        if n == name {
                            self.selected_item = idx;
                            return;
                        }
                    }
                }
            }
        }
    }

    pub fn get_tree_items(&self) -> Vec<TreeItem> {
        let mut items = Vec::new();

        for addon_name in &self.config.addon_order {
            let addon = self.config.addons.get(addon_name);
            let selected = addon.map(|a| a.enabled).unwrap_or(false);

            let folder_path = addon
                .map(|a| {
                    PathBuf::from(&a.path)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Root".to_string())
                })
                .unwrap_or_else(|| "Root".to_string());

            let folder_changed = match items.last() {
                None => true,
                Some(TreeItem::Folder { name, .. }) => name != &folder_path,
                Some(TreeItem::File { name, .. }) => {
                    if let Some(prev_addon) = self.config.addons.get(name) {
                        let prev_folder = PathBuf::from(&prev_addon.path)
                            .parent()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_else(|| "Root".to_string());
                        prev_folder != folder_path
                    } else {
                        true
                    }
                }
            };

            let is_expanded = self.config.get_folder_expanded(&folder_path);

            if folder_changed {
                let items_in_folder = self
                    .config
                    .addon_order
                    .iter()
                    .filter(|n| {
                        self.config
                            .addons
                            .get(*n)
                            .map(|a| {
                                PathBuf::from(&a.path)
                                    .parent()
                                    .map(|p| p.to_string_lossy().to_string())
                                    .unwrap_or_else(|| "Root".to_string())
                                    == folder_path
                            })
                            .unwrap_or(false)
                    })
                    .count();
                items.push(TreeItem::Folder {
                    name: folder_path.clone(),
                    expanded: is_expanded,
                    child_count: items_in_folder,
                });
            }

            if let Some(_addon) = addon {
                if is_expanded {
                    items.push(TreeItem::File {
                        name: addon_name.clone(),
                        selected,
                    });
                }
            }
        }

        items
    }

    pub fn handle_key(&mut self, key: KeyCode, modifiers: KeyModifiers) {
        let event = KeyEvent::new(key, modifiers);
        if key == KeyCode::Char('c') && modifiers.contains(KeyModifiers::CONTROL) {
            self.action_quit();
            return;
        }
        if self.add_mode.is_some() || self.folder_add_mode.is_some() {
            self.handle_path_input_key(event);
            return;
        }
        if self.folder_menu_mode {
            self.handle_folder_menu_key(key);
            return;
        }
        if self.menu_mode {
            self.handle_menu_key(key);
            return;
        }
        if self.launch_error_mode {
            self.handle_launch_error_key(key);
            return;
        }
        if self.launch_config_mode {
            self.handle_launch_config_key(event);
            return;
        }
        if self.help_mode {
            self.handle_help_key(key);
            return;
        }
        if self.missing_report_mode {
            self.handle_missing_report_key(key);
            return;
        }
        if key == KeyCode::Tab || key == KeyCode::BackTab {
            if self.menu_mode || self.help_mode || self.folder_menu_mode {
                return;
            }
            if key == KeyCode::Tab {
                self.current_tab = self.current_tab.next();
            } else {
                self.current_tab = self.current_tab.prev();
            }
            self.selected_item = 0;
            self.list_state.select(Some(self.selected_item));
            return;
        }
        if self.current_tab == Tab::Console {
            self.handle_console_key(key);
            return;
        }
        if self.current_tab == Tab::ScanPaths {
            self.handle_scanpaths_key(key);
            return;
        }
        self.handle_common_keys(key);
        if self.current_tab == Tab::Addons {
            let items = self.get_tree_items();
            if !items.is_empty() {
                if key == KeyCode::PageUp {
                    self.selected_item = self.selected_item.saturating_sub(PAGE_JUMP_ITEMS);
                    if self.selected_item >= items.len() {
                        self.selected_item = items.len().saturating_sub(1);
                    }
                    self.list_state.select(Some(self.selected_item));
                } else if key == KeyCode::PageDown {
                    self.selected_item =
                        (self.selected_item + PAGE_JUMP_ITEMS).min(items.len().saturating_sub(1));
                    self.list_state.select(Some(self.selected_item));
                } else {
                    self.handle_addons_tab_key(key, &items);
                }
            }
        }
    }

    fn handle_folder_menu_key(&mut self, key: KeyCode) {
        let count = Self::get_folder_menu_commands().len();
        match key {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('m') => {
                self.folder_menu_mode = false;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(current) = self.folder_menu_list_state.selected() {
                    if current > 0 {
                        self.folder_menu_list_state.select(Some(current - 1));
                    }
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(current) = self.folder_menu_list_state.selected() {
                    if current < count - 1 {
                        self.folder_menu_list_state.select(Some(current + 1));
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(selected) = self.folder_menu_list_state.selected() {
                    let actions = Self::get_folder_menu_commands();
                    if selected < actions.len() {
                        self.execute_folder_menu_action(actions[selected].2);
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_menu_key(&mut self, key: KeyCode) {
        let commands = self.get_menu_commands();
        let count = commands.len();
        match key {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('m') => {
                self.toggle_menu();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(current) = self.menu_list_state.selected() {
                    if current > 0 {
                        self.menu_list_state.select(Some(current - 1));
                    }
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(current) = self.menu_list_state.selected() {
                    if current < count - 1 {
                        self.menu_list_state.select(Some(current + 1));
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(selected) = self.menu_list_state.selected() {
                    let actions = self.get_menu_commands();
                    if selected < actions.len() {
                        self.execute_menu_action(actions[selected].2);
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_launch_error_key(&mut self, key: KeyCode) {
        if key == KeyCode::Esc || key == KeyCode::Enter {
            self.launch_error_mode = false;
            self.launch_error_output.clear();
        }
    }

    fn handle_launch_config_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.close_launch_config(false),
            KeyCode::Tab | KeyCode::Down => {
                self.launch_config_focus = (self.launch_config_focus + 1) % 3;
            }
            KeyCode::BackTab | KeyCode::Up => {
                self.launch_config_focus = (self.launch_config_focus + 2) % 3;
            }
            KeyCode::Enter => {
                let save = self.launch_config_focus != 2 || self.launch_config_btn_select == 0;
                self.close_launch_config(save);
            }
            KeyCode::Left | KeyCode::Right if self.launch_config_focus == 2 => {
                self.launch_config_btn_select = usize::from(key.code == KeyCode::Right);
            }
            _ => {
                let settings = &mut self.config.settings;
                let _ = match self.launch_config_focus {
                    0 => crate::input::edit_text(&mut settings.pre_args, &mut self.launch_config_pre_cursor, key),
                    1 => crate::input::edit_text(&mut settings.post_args, &mut self.launch_config_post_cursor, key),
                    _ => Edit::Ignored,
                };
            }
        }
    }

    /// Close Edit Args, either saving the edited args or restoring the ones it was opened with.
    fn close_launch_config(&mut self, save: bool) {
        if save {
            self.message = match self.config.save(&self.config_file) {
                Ok(()) => "Launch configuration saved.".to_string(),
                Err(e) => format!("Could not save config: {}", e),
            };
        } else if let Some((pre, post)) = self.launch_config_backup.take() {
            self.config.settings.pre_args = pre;
            self.config.settings.post_args = post;
        }
        self.launch_config_backup = None;
        self.launch_config_mode = false;
    }

    fn handle_help_key(&mut self, key: KeyCode) {
        let count = Self::get_help_items().len();
        match key {
            KeyCode::Esc | KeyCode::Char('h') => {
                self.help_mode = false;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(current) = self.help_list_state.selected() {
                    if current > 0 {
                        self.help_list_state.select(Some(current - 1));
                    }
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(current) = self.help_list_state.selected() {
                    if current < count - 1 {
                        self.help_list_state.select(Some(current + 1));
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_missing_report_key(&mut self, key: KeyCode) {
        let selected_option = self.missing_report_list_state.selected().unwrap_or(2);
        match key {
            KeyCode::Esc | KeyCode::Char('i') => {
                if self.scan_handle.is_some() {
                    self.scan_cancel.store(true, Ordering::SeqCst);
                    self.scan_interrupted = true;
                } else {
                    self.missing_report_mode = false;
                }
            }
            KeyCode::Char('c') => {
                self.clear_missing_in_report();
            }
            KeyCode::Char('r') => {
                self.rescan_missing_in_report();
            }
            KeyCode::Left | KeyCode::Char('h') => {
                let current = self.missing_report_list_state.selected().unwrap_or(2);
                if current > 0 {
                    self.missing_report_list_state.select(Some(current - 1));
                } else {
                    self.missing_report_list_state.select(Some(2));
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                let current = self.missing_report_list_state.selected().unwrap_or(2);
                if current < 2 {
                    self.missing_report_list_state.select(Some(current + 1));
                } else {
                    self.missing_report_list_state.select(Some(0));
                }
            }
            KeyCode::Tab => {
                let current = self.missing_report_list_state.selected().unwrap_or(2);
                if current < 2 {
                    self.missing_report_list_state.select(Some(current + 1));
                } else {
                    self.missing_report_list_state.select(Some(0));
                }
            }
            KeyCode::BackTab => {
                let current = self.missing_report_list_state.selected().unwrap_or(2);
                if current > 0 {
                    self.missing_report_list_state.select(Some(current - 1));
                } else {
                    self.missing_report_list_state.select(Some(2));
                }
            }
            KeyCode::Enter => {
                if selected_option == 0 {
                    self.rescan_missing_in_report();
                } else if selected_option == 1 {
                    self.clear_missing_in_report();
                } else {
                    self.missing_report_mode = false;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.missing_report_scroll_offset > 0 {
                    self.missing_report_scroll_offset -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll_report_down();
            }
            _ => {}
        }
    }

    fn handle_scanpaths_key(&mut self, key: KeyCode) {
        let folder_keys: Vec<String> = self.config.folders.keys().cloned().collect();
        match key {
            KeyCode::Char('m') => {
                if self.folder_add_mode.is_none() {
                    self.folder_menu_mode = !self.folder_menu_mode;
                    if self.folder_menu_mode {
                        self.folder_menu_list_state.select(Some(0));
                    } else {
                        self.folder_menu_list_state.select(None);
                    }
                }
            }
            KeyCode::Char('a') => {
                self.config.select_all_folders();
            }
            KeyCode::Char('d') => {
                self.config.deselect_all_folders();
            }
            KeyCode::Char('p') | KeyCode::Char('P') => self.enter_folder_add_mode(),
            KeyCode::Delete => {
                if !folder_keys.is_empty() && self.selected_item < folder_keys.len() {
                    let path = folder_keys[self.selected_item].clone();
                    self.config.delete_folder(&path);
                    self.message = format!("Removed folder: {}", path);
                    if self.selected_item >= self.config.folders.len() {
                        self.selected_item = self.config.folders.len().saturating_sub(1);
                    }
                    self.list_state.select(Some(self.selected_item));
                }
            }
            KeyCode::Char('q') => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected_item > 0 {
                    self.selected_item -= 1;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected_item < folder_keys.len().saturating_sub(1) {
                    self.selected_item += 1;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Char(' ') => {
                if !folder_keys.is_empty() && self.selected_item < folder_keys.len() {
                    let path = folder_keys[self.selected_item].clone();
                    self.config.toggle_folder_selection(&path);
                }
            }
            _ => {}
        }
    }

    fn handle_console_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::PageUp => {
                self.console_autoscroll = false;
                let visible_lines = self.console_rect.map(|r| r.height as usize).unwrap_or(1);
                self.console_scroll_offset = self.console_scroll_offset.saturating_sub(visible_lines);
            }
            KeyCode::PageDown => {
                let visible_lines = self.console_rect.map(|r| r.height as usize).unwrap_or(1);
                let max_offset = self.console_output.len().saturating_sub(visible_lines);
                self.console_scroll_offset = (self.console_scroll_offset + visible_lines).min(max_offset);
                if self.console_scroll_offset >= max_offset {
                    self.console_autoscroll = true;
                }
            }
            KeyCode::Char('m') => {
                self.toggle_menu();
            }
            KeyCode::Char('t') | KeyCode::Char('T') => self.action_stop_game(),
            KeyCode::Char('q') => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
            _ => {}
        }
    }

    fn handle_common_keys(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char('q') => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
            KeyCode::Char('r') => self.action_launch_doom(),
            KeyCode::Char('p') | KeyCode::Char('P') => self.action_add_addon(),
            KeyCode::Char('m') => {
                self.toggle_menu();
            }
            KeyCode::Char('h') => {
                self.help_mode = !self.help_mode;
            }
            KeyCode::Char('t') | KeyCode::Char('T') => self.action_stop_game(),
            KeyCode::Char('e') => self.action_launch_config(),
            _ => {}
        }
    }

    fn handle_addons_tab_key(&mut self, key: KeyCode, items: &[TreeItem]) {
        if items.is_empty() {
            return;
        }

        match key {
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected_item > 0 {
                    loop {
                        self.selected_item -= 1;
                        if let Some(item) = items.get(self.selected_item) {
                            if let TreeItem::File { name, .. } = item {
                                if !self.config.missing_addons.contains(name) {
                                    break;
                                }
                            } else {
                                break;
                            }
                        } else {
                            self.selected_item += 1;
                            break;
                        }
                    }
                }
                if self.selected_item < self.scroll_offset {
                    self.scroll_offset = self.selected_item;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let visible_items = self.list_rect.map(|r| r.height as usize).unwrap_or(1);
                let max_selected = (self.scroll_offset + visible_items).min(items.len());
                loop {
                    if self.selected_item < items.len().saturating_sub(1) {
                        self.selected_item += 1;
                    }
                    if let Some(item) = items.get(self.selected_item) {
                        if let TreeItem::File { name, .. } = item {
                            if !self.config.missing_addons.contains(name) {
                                break;
                            }
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                    if self.selected_item >= items.len().saturating_sub(1) {
                        break;
                    }
                }
                if self.selected_item >= max_selected {
                    self.scroll_offset += 1;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Left => {
                if let Some(item) = items.get(self.selected_item) {
                    if let TreeItem::Folder { name, .. } = item {
                        self.config.set_folder_expanded(name, false);
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Right => {
                if let Some(item) = items.get(self.selected_item) {
                    if let TreeItem::Folder { name, expanded, .. } = item {
                        if !*expanded {
                            self.config.set_folder_expanded(name, true);
                        }
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Enter => {
                let item = &items[self.selected_item];
                match item {
                    TreeItem::Folder { name, .. } => {
                        let is_expanded = self.config.get_folder_expanded(name);
                        self.config.set_folder_expanded(name, !is_expanded);
                    }
                    TreeItem::File { name, .. } => {
                        self.config.toggle_addon_by_name(name);
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Char(' ') => {
                let item = &items[self.selected_item];
                match item {
                    TreeItem::Folder { name, .. } => {
                        self.config.toggle_addons_in_folder(name);
                    }
                    TreeItem::File { name, .. } => {
                        self.config.toggle_addon_by_name(name);
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                let folders: Vec<String> = self
                    .config
                    .addons
                    .iter()
                    .filter_map(|(_name, addon)| {
                        PathBuf::from(&addon.path)
                            .parent()
                            .map(|p| p.to_string_lossy().to_string())
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                for folder in &folders {
                    self.config.set_folder_expanded(folder, true);
                }
                let items = self.get_tree_items();
                if !items.is_empty() {
                    self.list_state.select(Some(items.len() - 1));
                }
            }
            KeyCode::Char('-') => {
                let folders: Vec<String> = self
                    .config
                    .addons
                    .iter()
                    .filter_map(|(_name, addon)| {
                        PathBuf::from(&addon.path)
                            .parent()
                            .map(|p| p.to_string_lossy().to_string())
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                for folder in &folders {
                    self.config.set_folder_expanded(folder, false);
                }
                let items = self.get_tree_items();
                if !items.is_empty() {
                    self.list_state.select(Some(0));
                }
            }
            KeyCode::Char('a') => self.action_select_all(),
            KeyCode::Char('d') => self.action_deselect_all(),
            KeyCode::Char('w') | KeyCode::Char('W') => {
                let item = &items[self.selected_item];
                let items_before = &items[..self.selected_item];
                let items_after = &items[self.selected_item + 1..];

                match item {
                    TreeItem::Folder { name, .. } => {
                        let folder_path = name.clone();

                        let fragment: Vec<String> = items_after
                            .iter()
                            .take_while(|i| matches!(i, TreeItem::File { .. }))
                            .filter_map(|i| {
                                if let TreeItem::File { name, .. } = i {
                                    self.config
                                        .addons
                                        .get(name)
                                        .map(|a| {
                                            PathBuf::from(&a.path)
                                                .parent()
                                                .map(|p| p.to_string_lossy().to_string())
                                                .unwrap_or_else(|| "Root".to_string())
                                                == folder_path
                                        })
                                        .unwrap_or(false)
                                        .then(|| name.clone())
                                } else {
                                    None
                                }
                            })
                            .collect();

                        if !fragment.is_empty() {
                            let other: Vec<String> = items_before
                                .iter()
                                .rev()
                                .take_while(|i| matches!(i, TreeItem::File { .. }))
                                .filter_map(|i| {
                                    if let TreeItem::File { name, .. } = i {
                                        self.config
                                            .addons
                                            .get(name.as_str())
                                            .map(|a| {
                                                PathBuf::from(&a.path)
                                                    .parent()
                                                    .map(|p| p.to_string_lossy().to_string())
                                                    .unwrap_or_else(|| "Root".to_string())
                                                    != folder_path
                                            })
                                            .unwrap_or(false)
                                            .then(|| name.clone())
                                    } else {
                                        None
                                    }
                                })
                                .collect();

                            if !other.is_empty() {
                                let mut fragment_reversed = fragment.clone();
                                fragment_reversed.reverse();
                                self.config.swap_groups(&fragment_reversed, &other);
                            }
                        }
                    }
                    TreeItem::File { name, .. } => {
                        let name_clone = name.clone();
                        self.config.move_up(&name_clone);
                    }
                }
                let new_items = self.get_tree_items();
                self.track_moved_item(item, &new_items);
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                let item = &items[self.selected_item];
                let items_after = &items[self.selected_item + 1..];
                match item {
                    TreeItem::Folder { name, .. } => {
                        let folder_path = name.clone();
                        let fragment: Vec<String> = items_after
                            .iter()
                            .take_while(|i| matches!(i, TreeItem::File { .. }))
                            .filter_map(|i| {
                                if let TreeItem::File { name, .. } = i {
                                    self.config
                                        .addons
                                        .get(name)
                                        .map(|a| {
                                            PathBuf::from(&a.path)
                                                .parent()
                                                .map(|p| p.to_string_lossy().to_string())
                                                .unwrap_or_else(|| "Root".to_string())
                                                == folder_path
                                        })
                                        .unwrap_or(false)
                                        .then(|| name.clone())
                                } else {
                                    None
                                }
                            })
                            .collect();

                        if !fragment.is_empty() {
                            let has_folder_after = items_after
                                .iter()
                                .any(|i| matches!(i, TreeItem::Folder { .. }));

                            if has_folder_after {
                                let skip_current: Vec<&TreeItem> = items_after
                                    .iter()
                                    .skip_while(|i| matches!(i, TreeItem::File { .. }))
                                    .skip_while(|i| matches!(i, TreeItem::Folder { .. }))
                                    .collect();

                                let other: Vec<String> = skip_current
                                    .iter()
                                    .take_while(|i| matches!(i, TreeItem::File { .. }))
                                    .filter_map(|i| {
                                        if let TreeItem::File { name, .. } = i {
                                            self.config
                                                .addons
                                                .get(name)
                                                .map(|a| {
                                                    PathBuf::from(&a.path)
                                                        .parent()
                                                        .map(|p| p.to_string_lossy().to_string())
                                                        .unwrap_or_else(|| "Root".to_string())
                                                        != folder_path
                                                })
                                                .unwrap_or(false)
                                                .then(|| name.clone())
                                        } else {
                                            None
                                        }
                                    })
                                    .collect();

                                if !other.is_empty() {
                                    self.config.swap_groups(&fragment, &other);
                                }
                            }
                        }
                    }
                    TreeItem::File { name, .. } => {
                        let name_clone = name.clone();
                        self.config.move_down(&name_clone);
                    }
                }
                let new_items = self.get_tree_items();
                self.track_moved_item(item, &new_items);
            }
            KeyCode::Delete => {
                let item = &items[self.selected_item];
                let message = match item {
                    TreeItem::Folder { name, .. } => {
                        self.config.delete_folder(name);
                        format!("Deleted folder {}", name)
                    }
                    TreeItem::File { name, .. } => {
                        self.config.delete_addon_by_name(name);
                        format!("Deleted {}", name)
                    }
                };
                if !message.is_empty() {
                    self.message = message;
                    let new_items = self.get_tree_items();
                    if self.selected_item >= new_items.len() {
                        self.selected_item = new_items.len().saturating_sub(1);
                    }
                    if new_items.is_empty() {
                        self.selected_item = 0;
                    }
                    self.list_state.select(Some(self.selected_item));
                }
            }
            _ => {}
        }
    }

    pub fn handle_mouse(
        &mut self,
        event: MouseEvent,
        list_rect: ratatui::layout::Rect,
        scroll_offset: usize,
    ) {
        let row = event.row;
        let col = event.column;

        if row < list_rect.top() || row > list_rect.bottom() {
            return;
        }

        let items = self.get_tree_items();
        if items.is_empty() {
            return;
        }

        let relative_row = row.saturating_sub(list_rect.top()) as usize;
        let actual_item = relative_row + scroll_offset;
        let actual_item = if actual_item >= items.len() {
            items.len().saturating_sub(1)
        } else {
            actual_item
        };

        let is_double_click = if let Some(last_click) = self.last_mouse_click {
            let now = Instant::now();
            if now.duration_since(last_click) < Duration::from_millis(MOUSE_DOUBLE_CLICK_MS)
                && self.last_mouse_pos == Some((row, col))
                && self.last_click_item == Some(actual_item)
            {
                true
            } else {
                false
            }
        } else {
            false
        };

        self.last_mouse_click = Some(Instant::now());
        self.last_mouse_pos = Some((row, col));
        self.last_click_item = Some(actual_item);

        if is_double_click {
            match items.get(actual_item) {
                Some(TreeItem::Folder { name, .. }) => {
                    let expanded = self.config.get_folder_expanded(name);
                    self.config.set_folder_expanded(name, !expanded);
                }
                Some(TreeItem::File { name, .. }) => {
                    self.config.toggle_addon_by_name(name);
                }
                _ => {}
            }
        }

        self.selected_item = actual_item;
        self.list_state.select(Some(actual_item));
    }

    pub fn run_uzdoom(&mut self) {
        if self.game.is_some() {
            self.message = "The game is already running. Stop it first (T or menu: Stop Game).".to_string();
            return;
        }

        let selected: Vec<(String, PathBuf)> = self.config.get_ordered_enabled();
        let game_name = if self.game_exec == "gzdoom" {
            "GZDoom"
        } else {
            "UZdoom"
        };
        let command = run::LaunchCommand::new(&self.config.settings, &self.game_exec, &selected);

        let game = if self.fake_launch {
            run::spawn_fake_process(&command, &selected, game_name)
        } else {
            info!("Executing: {}", command.display());
            run::spawn_game_process(&command, game_name, &crate::log::game_log_path())
        };

        self.console_output.clear();
        self.console_scroll_offset = 0;
        self.console_autoscroll = true;
        self.console_output.push(format!("$ {}", game.launch_command));
        self.message = format!(
            "{}{} launched with {} addons",
            game_name,
            if game.fake { " (fake)" } else { "" },
            selected.len()
        );
        self.game = Some(game);
        self.game_process_running = true;
        self.current_tab = Tab::Console;
    }

    pub fn draw(&mut self, f: &mut Frame, items: &[TreeItem]) {
        self.sync_selection(items);

        let is_add_mode = self.is_add_mode() || self.folder_add_mode.is_some();
        let chunks = self.calculate_layout(f, is_add_mode);

        self.render_header(f, &chunks, is_add_mode);

        if !is_add_mode {
            self.render_message(f, &chunks);
        }
        self.render_tab_bar(f, &chunks, is_add_mode);

        let should_render_addons =
            !is_add_mode && self.folder_add_mode.is_none() && self.current_tab == Tab::Addons;

        if !is_add_mode && self.folder_add_mode.is_none() {
            let content_chunk_index = if is_add_mode { 2 } else { 3 };
            let content_chunk = chunks[content_chunk_index];

            if self.current_tab == Tab::Addons && should_render_addons {
                let list_items = {
                    let welcome = self.is_welcome();
                    let selected_item = self.selected_item;
                    let missing_addons = self.config.missing_addons.clone();
                    let missing_scan_paths = self.config.missing_scan_paths.clone();
                    Self::build_list_items_owned(
                        items,
                        welcome,
                        selected_item,
                        missing_addons,
                        missing_scan_paths,
                    )
                };
                self.render_addons_content(f, items, content_chunk, list_items);
            } else if self.current_tab == Tab::Console {
                self.render_console_tab(f, content_chunk);
            } else {
                self.render_scan_paths_tab(f, content_chunk);
            }
        }

        if self.menu_mode && !is_add_mode {
            self.render_command_menu(f);
        }
        if self.help_mode && !is_add_mode {
            self.render_help_popup(f);
        }
        if self.missing_report_mode && !is_add_mode {
            self.render_missing_report_popup(f);
        }
        if self.launch_error_mode && !is_add_mode {
            self.render_error_popup(f);
        }
        if self.launch_config_mode && !is_add_mode {
            self.render_launch_config_popup(f);
        }
        if is_add_mode {
            self.render_add_mode(f, &chunks);
        }
        if !is_add_mode {
            self.render_footer(f, &chunks);
        }
    }

    fn calculate_layout(&self, f: &Frame, is_add_mode: bool) -> Vec<ratatui::layout::Rect> {
        let msg_height = if self.message.is_empty() { 0 } else { MESSAGE_HEIGHT };
        let tab_bar_height = TAB_BAR_HEIGHT;
        let footer_height = if is_add_mode { 0 } else { FOOTER_HEIGHT };

        if is_add_mode {
            Layout::vertical([
                Constraint::Length(ADD_MODE_INPUT_HEIGHT),
                Constraint::Length(tab_bar_height),
                Constraint::Min(0),
            ])
            .split(f.area())
            .to_vec()
        } else {
            Layout::vertical([
                Constraint::Length(HEADER_HEIGHT),
                Constraint::Length(msg_height),
                Constraint::Length(tab_bar_height),
                Constraint::Min(0),
                Constraint::Length(footer_height),
            ])
            .split(f.area())
            .to_vec()
        }
    }

    fn render_header(
        &mut self,
        f: &mut Frame,
        chunks: &[ratatui::layout::Rect],
        _is_add_mode: bool,
    ) {
        let folders = self.config.folders.len();
        let addons = self.config.total_count();
        let exec_available = self.exec_available;

        let mut spans = Vec::new();
        spans.push(Span::raw(format!(
            "  {} folder(s)  |  {} addon(s)  |  ",
            folders, addons
        )));
        if exec_available {
            spans.push(Span::styled(
                format!("[{} detected]", self.game_exec).to_ascii_uppercase(),
                Style::default()
                    .fg(COLOR_EXEC_FOUND)
                    .add_modifier(MODIFIER_BOLD),
            ));
        } else {
            spans.push(Span::styled(
                "[no executable detected]",
                Style::default()
                    .fg(COLOR_EXEC_MISSING)
                    .add_modifier(MODIFIER_BOLD),
            ));
        }

        if self.folder_add_mode.is_some() {
            spans.push(Span::styled(
                " [ADD FOLDER] ",
                Style::reset()
                    .fg(COLOR_ADD_MODE_TEXT)
                    .add_modifier(MODIFIER_BOLD),
            ));
        } else if self.is_add_mode() {
            let sug_state = if self.config.settings.show_suggestions {
                "ON"
            } else {
                "OFF"
            };
            spans.push(Span::styled(
                format!(" [ADD MODE] [Sug:{}] ", sug_state),
                Style::reset()
                    .fg(COLOR_ADD_MODE_TEXT)
                    .add_modifier(MODIFIER_BOLD),
            ));
        } else if self.menu_mode {
            spans.push(Span::styled(
                " [MENU] ",
                Style::reset()
                    .fg(COLOR_ADD_MODE_TEXT)
                    .add_modifier(MODIFIER_BOLD),
            ));
        }

        let title_line = Line::from(vec![
            Span::styled(
                TITLE_PADDING,
                Style::reset().bg(Color::Reset),
            ),
            Span::styled(
                " UZDOOM LOADER ",
                Style::reset()
                    .fg(COLOR_TITLE_TEXT)
                    .bg(COLOR_TITLE_BAR_BG)
                    .add_modifier(MODIFIER_BOLD),
            ),
            Span::styled(
                TITLE_PADDING,
                Style::reset().bg(Color::Reset),
            ),
        ]);
        let header_block = Block::default()
            .borders(Borders::ALL)
            .title(title_line)
            .title_alignment(Alignment::Center)
            .border_type(ratatui::widgets::BorderType::Double);
        let header = Paragraph::new(Line::from(spans)).block(header_block);
        f.render_widget(header, chunks[0]);
    }

    fn render_message(&self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
        if !self.message.is_empty() {
            let msg = Paragraph::new(self.message.as_str())
                .block(Block::default().borders(Borders::ALL).title(" Message "))
                .style(Style::reset().fg(COLOR_MESSAGE_TEXT));
            f.render_widget(msg, chunks[1]);
        }
    }

    fn render_tab_bar(&self, f: &mut Frame, chunks: &[ratatui::layout::Rect], is_add_mode: bool) {
        let tab_titles = vec![
            Tab::Addons.title().to_string(),
            Tab::ScanPaths.title().to_string(),
            Tab::Console.title().to_string(),
        ];
        let tab_bar = Tabs::new(tab_titles)
            .select(match self.current_tab {
                Tab::Addons => 0,
                Tab::ScanPaths => 1,
                Tab::Console => 2,
            })
            .style(Style::reset())
            .highlight_style(Style::reset().add_modifier(MODIFIER_REVERSED))
            .divider("|")
            .block(Block::default().borders(Borders::ALL).title(""));
        f.render_widget(tab_bar, chunks[if is_add_mode { 1 } else { 2 }]);
    }

    fn render_addons_content(
        &mut self,
        f: &mut Frame,
        items: &[TreeItem],
        content_chunk: ratatui::layout::Rect,
        list_items: Vec<ListItem>,
    ) {
        let tree_block = Block::default()
            .borders(Borders::ALL)
            .title(" Addons (in load order)");
        self.list_rect = Some(tree_block.inner(content_chunk));

        let list_area = content_chunk;
        let list_scrollbar_area = Rect {
            x: list_area.right().saturating_sub(1),
            y: list_area.y.saturating_add(1),
            width: 1,
            height: list_area.height.saturating_sub(2),
        };
        let list_content_area = Rect {
            x: list_area.x.saturating_add(1),
            y: list_area.y.saturating_add(1),
            width: list_area.width.saturating_sub(1),
            height: list_area.height.saturating_sub(2),
        };

        self.list_scrollbar_state = ScrollbarState::new(items.len()).position(self.selected_item);

        let list = List::new(list_items).style(Style::reset());
        f.render_widget(tree_block, list_area);
        f.render_stateful_widget(list, list_content_area, &mut self.list_state);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓"))
                .style(Style::reset()),
            list_scrollbar_area,
            &mut self.list_scrollbar_state,
        );
    }

    fn build_list_items_owned(
        items: &[TreeItem],
        welcome: bool,
        selected_item: usize,
        missing_addons: Vec<String>,
        missing_scan_paths: Vec<String>,
    ) -> Vec<ListItem<'static>> {
        if welcome && items.is_empty() {
            return vec![
                ListItem::new(Span::styled(
                    " No addons yet. Press [P] and type a folder (scanned recursively) or a .wad/.pk3 file.",
                    Style::reset().fg(COLOR_WELCOME_TEXT),
                )),
                ListItem::new(Span::styled("", Style::reset())),
                ListItem::new(Span::styled(
                    " Or import from the command line:",
                    Style::reset().fg(COLOR_WELCOME_TEXT),
                )),
                ListItem::new(Span::styled(
                    " uzdoom-loader --folder ~/doom/mods  /path/to/addon.pk3",
                    Style::reset().fg(COLOR_WELCOME_ERROR),
                )),
            ];
        }

        items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let is_selected = idx == selected_item;
                let prefix = if is_selected { "▸ " } else { "  " };

                let list_item = match item {
                    TreeItem::Folder {
                        name,
                        expanded,
                        child_count,
                        ..
                    } => {
                        let icon = if *expanded { "▼" } else { "▶" };
                        let is_missing_folder = missing_scan_paths.contains(name);
                        let style = if is_selected {
                            Style::reset()
                                .fg(COLOR_SELECTION)
                                .add_modifier(MODIFIER_BOLD)
                        } else {
                            Style::reset()
                                .fg(COLOR_SELECTED_ADDON)
                                .add_modifier(MODIFIER_BOLD)
                        };

                        if is_missing_folder {
                            let line = Line::from(vec![
                                Span::styled(format!("{} {} ({}): ", prefix, icon, child_count), style),
                                Span::styled(format!("{} ", name), Style::reset()
                                    .fg(COLOR_MISSING_ADDON_NAME)
                                    .add_modifier(MODIFIER_CROSSED_OUT)),
                                Span::styled("(missing scan path)", Style::reset()),
                            ]);
                            ListItem::new(line)
                        } else {
                            let text = format!("{}{} {} ({})", prefix, icon, name, child_count);
                            ListItem::new(text).style(style)
                        }
                    }
                    TreeItem::File { name, selected, .. } => {
                        let checkbox = if *selected { "[x]" } else { "[ ]" };
                        let is_missing = missing_addons.contains(name);
                        let normal_style = if is_selected {
                            if *selected {
                                Style::reset()
                                    .fg(COLOR_SELECTION)
                                    .add_modifier(MODIFIER_BOLD)
                            } else {
                                Style::reset()
                                    .fg(COLOR_SELECTED_ADDON)
                                    .add_modifier(MODIFIER_BOLD)
                            }
                        } else if *selected {
                            Style::reset().fg(COLOR_SELECTED_ADDON)
                        } else {
                            Style::reset().fg(COLOR_DESELECTED_ADDON)
                        };
                        if is_missing {
                            let crossed_style = Style::reset()
                                .fg(COLOR_MISSING_ADDON_NAME)
                                .add_modifier(MODIFIER_CROSSED_OUT);
                            let missing_style = Style::reset();
                            let line = Line::from(vec![
                                Span::styled(format!("{} {} ", prefix, checkbox), normal_style),
                                Span::styled(format!("{} ", name), crossed_style),
                                Span::styled("(missing)", missing_style),
                            ]);
                            ListItem::new(line)
                        } else {
                            let text = format!("{} {} {}", prefix, checkbox, name);
                            ListItem::new(text).style(normal_style)
                        }
                    }
                };
                list_item
            })
            .collect()
    }

    fn render_command_menu(&mut self, f: &mut Frame) {
        let commands = self.get_menu_commands();
        let menu_height = ((f.area().height as f64) * POPUP_HEIGHT_PERCENT) as u16;
        let menu_width: u16 = ACTION_MENU_WIDTH;

        let menu_x = f.area().width.saturating_sub(menu_width) / 2;
        let menu_y = f.area().height.saturating_sub(menu_height) / 2;

        let menu_rect = ratatui::layout::Rect {
            x: menu_x,
            y: menu_y,
            width: menu_width.min(f.area().width.saturating_sub(menu_x)),
            height: menu_height.min(f.area().height.saturating_sub(menu_y)),
        };

        let clear = ClearRect::new(menu_rect);
        f.render_widget(clear, menu_rect);

        let menu_block = Block::default()
            .borders(Borders::ALL)
            .title(" Commands - [M] to close ");
        let menu_inner = menu_block.inner(menu_rect);

        let scrollbar_area = Rect {
            x: menu_inner.right(),
            y: menu_inner.y,
            width: 1,
            height: menu_inner.height,
        };

        self.menu_list_state.select(Some(
            self.menu_list_state
                .selected()
                .unwrap_or(0)
                .min(commands.len().saturating_sub(1)),
        ));

        self.menu_scrollbar_state = ScrollbarState::new(commands.len())
            .position(self.menu_list_state.selected().unwrap_or(0));

        let visible_items = menu_inner.height as usize;
        let mut menu_list_items: Vec<ListItem> = commands
            .iter()
            .enumerate()
            .map(|(idx, (cmd, shortcut, _))| {
                let text = format!("{:<25} {}", cmd, shortcut);
                if idx == self.menu_list_state.selected().unwrap_or(0) {
                    ListItem::new(Line::from(text))
                        .style(Style::reset().add_modifier(MODIFIER_REVERSED))
                } else {
                    ListItem::new(Line::from(text))
                }
            })
            .collect();

        while menu_list_items.len() < visible_items {
            menu_list_items.push(ListItem::new(Line::from("")));
        }

        f.render_widget(menu_block, menu_rect);
        f.render_stateful_widget(
            List::new(menu_list_items),
            menu_inner,
            &mut self.menu_list_state,
        );
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            scrollbar_area,
            &mut self.menu_scrollbar_state,
        );
    }

    fn render_help_popup(&mut self, f: &mut Frame) {
        let help_items = Self::get_help_items();
        let help_height = ((f.area().height as f64) * POPUP_HEIGHT_PERCENT) as u16;
        let help_width: u16 = HELP_MENU_WIDTH;

        let help_x = f.area().width.saturating_sub(help_width) / 2;
        let help_y = f.area().height.saturating_sub(help_height) / 2;

        let help_rect = ratatui::layout::Rect {
            x: help_x,
            y: help_y,
            width: help_width.min(f.area().width.saturating_sub(help_x)),
            height: help_height.min(f.area().height.saturating_sub(help_y)),
        };

        let clear = ClearRect::new(help_rect);
        f.render_widget(clear, help_rect);

        let help_block = Block::default()
            .borders(Borders::ALL)
            .title(" Help - [H] to close ");
        let help_inner = help_block.inner(help_rect);

        let help_scrollbar_area = Rect {
            x: help_inner.right(),
            y: help_inner.y,
            width: 1,
            height: help_inner.height,
        };

        self.help_list_state.select(Some(
            self.help_list_state
                .selected()
                .unwrap_or(0)
                .min(help_items.len().saturating_sub(1)),
        ));

        self.help_scrollbar_state = ScrollbarState::new(help_items.len())
            .position(self.help_list_state.selected().unwrap_or(0));

        let visible_items = help_inner.height as usize;
        let mut help_list_items: Vec<ListItem> = help_items
            .iter()
            .enumerate()
            .map(|(idx, (cmd, shortcut))| {
                let text = format!("{:<25} {}", cmd, shortcut);
                if idx == self.help_list_state.selected().unwrap_or(0) {
                    ListItem::new(Line::from(text))
                        .style(Style::reset().add_modifier(MODIFIER_REVERSED))
                } else {
                    ListItem::new(Line::from(text))
                }
            })
            .collect();

        while help_list_items.len() < visible_items {
            help_list_items.push(ListItem::new(Line::from("")));
        }

        f.render_widget(help_block, help_rect);
        f.render_stateful_widget(
            List::new(help_list_items),
            help_inner,
            &mut self.help_list_state,
        );
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            help_scrollbar_area,
            &mut self.help_scrollbar_state,
        );
    }

    fn render_missing_report_popup(&mut self, f: &mut Frame) {
        let report_height = ((f.area().height as f64) * REPORT_HEIGHT_PERCENT) as u16;
        let report_width = (f.area().width as f64 * REPORT_WIDTH_PERCENT) as u16;

        let report_x = (f.area().width.saturating_sub(report_width)) / 2;
        let report_y = (f.area().height.saturating_sub(report_height)) / 2;

        let report_rect = ratatui::layout::Rect {
            x: report_x,
            y: report_y,
            width: report_width.min(f.area().width.saturating_sub(report_x)),
            height: report_height.min(f.area().height.saturating_sub(report_y)),
        };

        let clear = ClearRect::new(report_rect);
        f.render_widget(clear, report_rect);

        let report_block = Block::default()
            .borders(Borders::ALL)
            .title(" Missing Addons Report ")
            .style(Style::reset());
        let report_inner = report_block.inner(report_rect);

        let text_area_height = report_inner.height.saturating_sub(3);
        let text_area = Rect {
            x: report_inner.x.saturating_add(1),
            y: report_inner.y.saturating_add(1),
            width: report_inner.width.saturating_sub(2),
            height: text_area_height,
        };

        let separator_y = text_area.bottom();
        let separator_line_y = separator_y;
        let options_area = Rect {
            x: report_inner.x.saturating_add(1),
            y: separator_y.saturating_add(1),
            width: report_inner.width.saturating_sub(2),
            height: 1,
        };

        let separator_line = Line::from(Span::styled(
            std::iter::repeat('─')
                .take(options_area.width as usize)
                .collect::<String>(),
            Style::reset(),
        ));

        let report_scrollbar_area = Rect {
            x: text_area
                .x
                .saturating_add(text_area.width)
                .saturating_sub(1),
            y: text_area.y,
            width: 1,
            height: text_area.height,
        };

        let total_lines = self.missing_report_text.lines().count();
        self.missing_report_scrollbar_state =
            ScrollbarState::new(total_lines).position(self.missing_report_scroll_offset);

        let paragraph = Paragraph::new(self.missing_report_text.as_str())
            .style(Style::reset())
            .scroll((self.missing_report_scroll_offset as u16, 0))
            .wrap(ratatui::widgets::Wrap { trim: true });

        let mut options = Vec::new();
        options.push("[R]escan");
        options.push("        ");
        options.push("[C]lear Missing");
        options.push("        ");
        options.push("[I]gnore & Continue");
        let selected_option = self.missing_report_list_state.selected().unwrap_or(2);
        let option_spans: Vec<Span> = options
            .iter()
            .enumerate()
            .map(|(i, opt)| {
                if i == selected_option * 2 {
                    Span::styled(
                        opt.to_string(),
                        Style::reset().add_modifier(MODIFIER_REVERSED),
                    )
                } else {
                    Span::raw(opt.to_string())
                }
            })
            .collect();
        let option_line = Line::from(option_spans);

        f.render_widget(report_block, report_rect);
        f.render_widget(paragraph, text_area);
        f.render_widget(
            Paragraph::new(separator_line),
            Rect {
                x: options_area.x,
                y: separator_line_y,
                width: options_area.width,
                height: 1,
            },
        );
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            report_scrollbar_area,
            &mut self.missing_report_scrollbar_state,
        );
        f.render_widget(Paragraph::new(option_line), options_area);
    }

    fn render_error_popup(&mut self, f: &mut Frame) {
        let popup_height = 12;
        let popup_width: u16 = 80;

        let popup_x = f.area().width.saturating_sub(popup_width) / 2;
        let popup_y = f.area().height.saturating_sub(popup_height) / 2;

        let popup_rect = ratatui::layout::Rect {
            x: popup_x,
            y: popup_y,
            width: popup_width.min(f.area().width.saturating_sub(popup_x)),
            height: popup_height.min(f.area().height.saturating_sub(popup_y)),
        };

        let clear = ClearRect::new(popup_rect);
        f.render_widget(clear, popup_rect);

        let popup_block = Block::default()
            .borders(Borders::ALL)
            .title(" Launch Error - [Enter/Esc]Close ")
            .style(Style::reset().fg(COLOR_ERROR_BORDER));
        let popup_inner = popup_block.inner(popup_rect);

        f.render_widget(popup_block, popup_rect);

        let text_area = Rect {
            x: popup_inner.x.saturating_add(1),
            y: popup_inner.y.saturating_add(1),
            width: popup_inner.width.saturating_sub(2),
            height: popup_inner.height.saturating_sub(2),
        };

        let error_lines: Vec<Line> = self.launch_error_output.lines().map(Line::from).collect();

        let paragraph = Paragraph::new(error_lines)
            .style(Style::reset().fg(COLOR_ERROR_TEXT))
            .wrap(ratatui::widgets::Wrap { trim: true });
        f.render_widget(paragraph, text_area);
    }

    fn render_launch_config_popup(&mut self, f: &mut Frame) {
        let popup_height = 15;
        let popup_width: u16 = 90;

        let popup_x = f.area().width.saturating_sub(popup_width) / 2;
        let popup_y = f.area().height.saturating_sub(popup_height) / 2;

        let popup_rect = ratatui::layout::Rect {
            x: popup_x,
            y: popup_y,
            width: popup_width.min(f.area().width.saturating_sub(popup_x)),
            height: popup_height.min(f.area().height.saturating_sub(popup_y)),
        };

        let clear = ClearRect::new(popup_rect);
        f.render_widget(clear, popup_rect);

        let popup_block = Block::default().borders(Borders::ALL).title(" Edit Args ");
        let popup_inner = popup_block.inner(popup_rect);

        f.render_widget(popup_block, popup_rect);

        let field_height: u16 = 5;
        let options_height: u16 = 1;

        let total_height = 2 * field_height + options_height;
        let start_y = popup_inner.y + popup_inner.height.saturating_sub(total_height) / 2;

        let pre_args_box = Rect {
            x: popup_inner.x,
            y: start_y,
            width: popup_inner.width,
            height: field_height,
        };

        self.render_text_field(
            f,
            pre_args_box,
            " Pre args (before game executable) ",
            &self.config.settings.pre_args,
            self.launch_config_pre_cursor,
            self.launch_config_focus == 0,
        );

        let post_args_box = Rect {
            x: popup_inner.x,
            y: pre_args_box.y.saturating_add(field_height),
            width: popup_inner.width,
            height: field_height,
        };

        self.render_text_field(
            f,
            post_args_box,
            " Post args (after addons) ",
            &self.config.settings.post_args,
            self.launch_config_post_cursor,
            self.launch_config_focus == 1,
        );

        let options_y = post_args_box.y.saturating_add(field_height);
        let options_area = Rect {
            x: popup_inner.x,
            y: options_y,
            width: popup_inner.width,
            height: options_height,
        };

        let btn_focused = self.launch_config_focus == 2;
        let selected_option = if btn_focused {
            self.launch_config_btn_select
        } else {
            1
        };
        let mut option_spans = Vec::new();
        let options = vec!["  [OK] Save ", "  [Cancel] "];

        for (i, opt) in options.iter().enumerate() {
            if btn_focused && i == selected_option {
                option_spans.push(Span::styled(
                    *opt,
                    Style::reset().add_modifier(MODIFIER_REVERSED),
                ));
            } else {
                option_spans.push(Span::raw(*opt));
            }
            if i < options.len() - 1 {
                option_spans.push(Span::raw("     "));
            }
        }

        let option_line = Line::from(option_spans);
        f.render_widget(Paragraph::new(option_line), options_area);
    }

    fn render_text_field(
        &self,
        f: &mut Frame,
        area: Rect,
        title: &str,
        text: &str,
        cursor: usize,
        is_focused: bool,
    ) {
        let text_block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .style(if is_focused {
                Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED)
            } else {
                Style::reset()
            });
        let text_inner = text_block.inner(area);

        f.render_widget(text_block, area);

        let cursor_char = Self::cursor_spans(text, cursor, is_focused);
        let para = Paragraph::new(Line::from(cursor_char))
            .style(if is_focused {
                Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED)
            } else {
                Style::reset()
            })
            .wrap(ratatui::widgets::Wrap { trim: true });
        f.render_widget(para, text_inner);
    }

    fn cursor_spans(text: &str, cursor: usize, is_focused: bool) -> Vec<Span<'static>> {
        let cursor_pos = cursor.min(text.chars().count());
        let mut spans = Vec::new();
        let chars: Vec<char> = text.chars().collect();

        for (i, c) in chars.iter().enumerate() {
            if i == cursor_pos && is_focused {
                spans.push(Span::styled(
                    format!("{}", c),
                    Style::reset().add_modifier(MODIFIER_REVERSED),
                ));
            } else {
                spans.push(Span::raw(format!("{}", c)));
            }
        }

        if cursor_pos == chars.len() && is_focused {
            spans.push(Span::styled(
                " ",
                Style::reset().add_modifier(MODIFIER_REVERSED),
            ));
        }

        spans
    }

    fn styled_title(text: &str) -> Line<'static> {
        let mut spans = Vec::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '[' {
                let mut key = String::from("[");
                i += 1;
                while i < chars.len() && chars[i] != ']' {
                    key.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    key.push(']');
                    i += 1;
                    let mut action = String::new();
                    if i < chars.len() && chars[i] == ' ' {
                        i += 1;
                        while i < chars.len() && chars[i] != '[' {
                            action.push(chars[i]);
                            i += 1;
                        }
                        let action = action.trim_end().to_string();
                        if !action.is_empty() {
                            spans.push(Span::styled(key, Style::reset().fg(COLOR_SELECTION)));
                            spans.push(Span::raw(format!(" {} ", action)));
                            continue;
                        }
                    }
                    spans.push(Span::styled(key, Style::reset().fg(COLOR_SELECTION)));
                }
            } else {
                spans.push(Span::raw(chars[i].to_string()));
                i += 1;
            }
        }
        Line::from(spans)
    }

    fn render_add_mode(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
        let add_chunk = chunks[2];
        let Some(mode) = self.folder_add_mode.as_ref().or(self.add_mode.as_ref()) else {
            return;
        };

        // Scroll horizontally so the cursor stays visible: "> " prefix + borders + cursor cell.
        let width = add_chunk.width.saturating_sub(5) as usize;
        let first = mode.cursor.saturating_sub(width);
        let visible: String = mode.input.chars().skip(first).take(width + 1).collect();
        let mut spans = vec![Span::raw(if first > 0 { "…" } else { "> " })];
        spans.extend(Self::cursor_spans(&visible, mode.cursor - first, true));
        let name = if mode.folders_only { " Add Folder" } else { " Add Addon/Folder" };
        let mut title = Self::styled_title(&format!("{} - [Enter]Confirm [Esc]Cancel ", name));
        if let Some(error) = &mode.error {
            title.spans.push(Span::styled(
                format!(" {} ", error),
                Style::reset().fg(COLOR_ERROR_BORDER).add_modifier(MODIFIER_BOLD),
            ));
        }
        let input_para = Paragraph::new(Line::from(spans))
            .block(Block::default().borders(Borders::ALL).title(title));
        f.render_widget(input_para, add_chunk);

        if mode.show_suggestions && !mode.suggestions.is_empty() {
            Self::render_suggestions(
                f,
                add_chunk,
                &mode.suggestions,
                mode.selected_suggestion,
                " Suggestions (↑↓ Pick, Enter Use, Tab Hide, Esc Cancel) ",
                &mut self.sug_list_state,
            );
        }
    }

    fn render_footer(&self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
        let footer_line = if self.is_welcome() && self.current_tab == Tab::Addons {
            Self::styled_title(crate::types::FOOTER_WELCOME)
        } else if self.current_tab == Tab::ScanPaths {
            Self::styled_title(&crate::types::footer_scan_paths(
                self.config.folders.len(),
                self.config.selected_folder_count(),
            ))
        } else if self.current_tab == Tab::Console {
            Self::styled_title(&crate::types::footer_console(
                self.game_process_running,
                self.console_autoscroll,
            ))
        } else {
            Self::styled_title(&crate::types::footer_addons(
                self.config.selected_count(),
                self.config.total_count(),
            ))
        };
        let footer = Paragraph::new(footer_line).block(Block::default().borders(Borders::ALL));
        f.render_widget(footer, chunks[4]);
    }

    fn render_console_tab(&mut self, f: &mut Frame, area: ratatui::layout::Rect) {
        let console_block = Block::default()
            .borders(Borders::ALL)
            .title(" Console ");
        self.console_rect = Some(console_block.inner(area));
        let console_inner = console_block.inner(area);

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y.saturating_add(1),
            width: 1,
            height: area.height.saturating_sub(2),
        };

        let visible_lines = console_inner.height as usize;

        if self.console_autoscroll && self.game_process_running {
            let max_offset = self.console_output.len().saturating_sub(visible_lines);
            self.console_scroll_offset = max_offset;
        }

        let max_offset = self.console_output.len().saturating_sub(visible_lines);
        let display_offset = self.console_scroll_offset.min(max_offset);
        let console_text: String = self
            .console_output
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");

        let paragraph = Paragraph::new(console_text)
            .style(Style::reset())
            .scroll((display_offset as u16, 0))
            .wrap(ratatui::widgets::Wrap { trim: true });

        let total_scrollable = self.console_output.len().saturating_add(visible_lines);
        self.console_scrollbar_state =
            ScrollbarState::new(total_scrollable).position(display_offset + visible_lines);

        f.render_widget(console_block, area);
        f.render_widget(paragraph, console_inner);
        f.render_stateful_widget(
            Scrollbar::new(ratatui::widgets::ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            scrollbar_area,
            &mut self.console_scrollbar_state,
        );
    }

    fn render_scan_paths_tab(&mut self, f: &mut Frame, area: ratatui::layout::Rect) {
        let folder_keys: Vec<String> = self.config.folders.keys().cloned().collect();
        let folder_block = Block::default()
            .borders(Borders::ALL)
            .title(format!(" Scan Paths ({} folders) ", folder_keys.len()));
        self.folder_list_rect = Some(folder_block.inner(area));
        let folder_inner = folder_block.inner(area);

        let scrollbar_area = Rect {
            x: folder_inner.right(),
            y: folder_inner.y,
            width: 1,
            height: folder_inner.height,
        };

        let folder_list_items: Vec<ListItem> = if folder_keys.is_empty() {
            vec![
                ListItem::new(Span::styled(
                    " No folders configured.",
                    Style::reset().fg(COLOR_WELCOME_TEXT),
                )),
                ListItem::new(Span::styled(
                    " Press [P] to add a folder to scan.",
                    Style::reset().fg(COLOR_WELCOME_TEXT),
                )),
            ]
        } else {
            self.folder_list_state
                .select(Some(self.selected_item.min(folder_keys.len() - 1)));

            folder_keys
                .iter()
                .enumerate()
                .map(|(idx, path)| {
                    let is_cursor_selected = idx == self.selected_item;
                    let folder_selected = self
                        .config
                        .folders
                        .get(path.as_str())
                        .map(|f| f.selected)
                        .unwrap_or(false);
                    let checkbox = if folder_selected { "[x]" } else { "[ ]" };
                    let prefix = if is_cursor_selected { "▸ " } else { "  " };
                    let is_missing = self.config.missing_scan_paths.contains(&path.to_string());

                    let base_style = if is_cursor_selected {
                        Style::reset()
                            .fg(COLOR_SELECTION)
                            .add_modifier(MODIFIER_BOLD)
                    } else if folder_selected {
                        Style::reset().fg(COLOR_SELECTED_FOLDER)
                    } else {
                        Style::reset().fg(COLOR_FOLDER_ENTRY)
                    };

                    if is_missing {
                        let line = Line::from(vec![
                            Span::styled(format!("{} {} ", prefix, checkbox), base_style),
                            Span::styled(
                                format!("{} ", path),
                                Style::reset()
                                    .fg(COLOR_MISSING_ADDON_NAME)
                                    .add_modifier(MODIFIER_CROSSED_OUT),
                            ),
                            Span::styled("(missing)", Style::reset()),
                        ]);
                        ListItem::new(line)
                    } else {
                        let text = format!("{}{} {}", prefix, checkbox, path);
                        ListItem::new(Span::styled(text, base_style))
                    }
                })
                .collect()
        };

        self.list_scrollbar_state = ScrollbarState::new(if folder_keys.is_empty() {
            1
        } else {
            folder_keys.len()
        });

        f.render_widget(folder_block, area);
        f.render_stateful_widget(
            List::new(folder_list_items),
            folder_inner,
            &mut self.folder_list_state,
        );
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            scrollbar_area,
            &mut self.list_scrollbar_state,
        );

        if self.folder_menu_mode {
            let commands = Self::get_folder_menu_commands();
            let menu_height = ((f.area().height as f64) * 0.4) as u16;
            let menu_width: u16 = ACTION_MENU_WIDTH;

            let menu_x = f.area().width.saturating_sub(menu_width) / 2;
            let menu_y = f.area().height.saturating_sub(menu_height) / 2;

            let menu_rect = ratatui::layout::Rect {
                x: menu_x,
                y: menu_y,
                width: menu_width.min(f.area().width.saturating_sub(menu_x)),
                height: menu_height.min(f.area().height.saturating_sub(menu_y)),
            };

            let clear = ClearRect::new(menu_rect);
            f.render_widget(clear, menu_rect);

            let menu_block = Block::default()
                .borders(Borders::ALL)
                .title(" Folder Commands - [M] to close ");
            let menu_inner = menu_block.inner(menu_rect);

            let scrollbar_area = Rect {
                x: menu_inner.right(),
                y: menu_inner.y,
                width: 1,
                height: menu_inner.height,
            };

            self.folder_menu_list_state.select(Some(
                self.folder_menu_list_state
                    .selected()
                    .unwrap_or(0)
                    .min(commands.len().saturating_sub(1)),
            ));

            self.folder_menu_scrollbar_state = ScrollbarState::new(commands.len())
                .position(self.folder_menu_list_state.selected().unwrap_or(0));

            let visible_items = menu_inner.height as usize;
            let mut menu_list_items: Vec<ListItem> = commands
                .iter()
                .enumerate()
                .map(|(idx, (cmd, shortcut, _))| {
                    let text = format!("{:<25} {}", cmd, shortcut);
                    if idx == self.folder_menu_list_state.selected().unwrap_or(0) {
                        ListItem::new(Line::from(text))
                            .style(Style::reset().add_modifier(MODIFIER_REVERSED))
                    } else {
                        ListItem::new(Line::from(text))
                    }
                })
                .collect();

            while menu_list_items.len() < visible_items {
                menu_list_items.push(ListItem::new(Line::from("")));
            }

            f.render_widget(menu_block, menu_rect);
            f.render_stateful_widget(
                List::new(menu_list_items),
                menu_inner,
                &mut self.folder_menu_list_state,
            );
            f.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight)
                    .begin_symbol(Some("↑"))
                    .end_symbol(Some("↓")),
                scrollbar_area,
                &mut self.folder_menu_scrollbar_state,
            );
        }
    }
}

pub fn run_tui(
    config: Config,
    config_file: &Path,
    game_exec: &str,
    fake_launch: bool,
) -> io::Result<()> {
    let mut app = App::new(config, config_file.to_path_buf(), game_exec, fake_launch);

    let has_missing =
        !app.config.missing_addons.is_empty() || !app.config.missing_scan_paths.is_empty();
    if has_missing {
        app.missing_report_mode = true;
        let mut report = String::new();
        if !app.config.missing_addons.is_empty() {
            report.push_str("The following addons are missing:\n\n");
            for name in &app.config.missing_addons {
                if let Some(addon) = app.config.addons.get(name) {
                    report.push_str(&format!("  - {} ({} )\n", name, addon.path));
                } else {
                    report.push_str(&format!("  - {}\n", name));
                }
            }
            report.push_str("\n");
        }
        if !app.config.missing_scan_paths.is_empty() {
            report.push_str("The following scan paths are missing:\n\n");
            for path in &app.config.missing_scan_paths {
                report.push_str(&format!("  - {}\n", path));
            }
            report.push_str("\n");
        }
        report.push_str("Use R to rescan, C to clear missing, or I to ignore.\n");
        app.missing_report_text = report;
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

        terminal.draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })?;

        let list_rect = match app.list_rect {
            Some(rect) => rect,
            None => continue,
        };

        if !event::poll(Duration::from_millis(TUI_POLL_INTERVAL_MS))? {
            continue;
        }

        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                tracing::debug!("Key event: {:?} modifiers: {:?}", key.code, key.modifiers);
                if key.code == KeyCode::Enter && !app.message.is_empty() && !app.is_popup_active() {
                    app.message.clear();
                    continue;
                }

                if key.code == KeyCode::Esc && !app.message.is_empty() && !app.is_popup_active() {
                    app.message.clear();
                    continue;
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
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                    let scroll_down = mouse.kind == MouseEventKind::ScrollDown;
                    if app.launch_config_mode || app.launch_error_mode {
                        continue;
                    }
                    if app.help_mode {
                        let count = App::get_help_items().len();
                        App::scroll_list_state(&mut app.help_list_state, count, scroll_down);
                    } else if app.missing_report_mode {
                        app.handle_report_mouse_scroll(scroll_down);
                    } else if app.menu_mode {
                        let count = app.get_menu_commands().len();
                        App::scroll_list_state(&mut app.menu_list_state, count, scroll_down);
                    } else if app.folder_menu_mode {
                        let count = App::get_folder_menu_commands().len();
                        App::scroll_list_state(&mut app.folder_menu_list_state, count, scroll_down);
                    } else if app.current_tab == Tab::Console {
                        if let Some(console_rect) = app.console_rect {
                            let mouse_row = mouse.row as usize;
                            if mouse_row >= console_rect.top() as usize
                                && mouse_row <= console_rect.bottom() as usize
                            {
                                let visible_lines = console_rect.height as usize;
                                let max_offset = app.console_output.len().saturating_sub(visible_lines);
                                if scroll_down {
                                    if app.console_scroll_offset < max_offset {
                                        app.console_scroll_offset += 5;
                                    }
                                    if app.console_scroll_offset >= max_offset {
                                        app.console_autoscroll = true;
                                    }
                                } else {
                                    if app.console_scroll_offset > 0 {
                                        app.console_scroll_offset = app.console_scroll_offset.saturating_sub(5);
                                        app.console_autoscroll = false;
                                    }
                                }
                            }
                        }
                    } else if app.current_tab == Tab::ScanPaths {
                        if let Some(folder_rect) = app.folder_list_rect {
                            let mouse_row = mouse.row as usize;
                            if mouse_row >= folder_rect.top() as usize
                                && mouse_row <= folder_rect.bottom() as usize
                            {
                                let folder_keys: Vec<String> =
                                    app.config.folders.keys().cloned().collect();
                                let visible_items = folder_rect.height as usize;
                                if mouse.kind == MouseEventKind::ScrollDown {
                                    if app.selected_item < folder_keys.len().saturating_sub(1) {
                                        app.selected_item += 1;
                                    }
                                    if app.selected_item >= app.scroll_offset + visible_items {
                                        app.scroll_offset += 1;
                                    }
                                    app.folder_list_state.select(Some(app.selected_item));
                                } else if mouse.kind == MouseEventKind::ScrollUp {
                                    if app.selected_item > 0 {
                                        app.selected_item -= 1;
                                    }
                                    if app.selected_item < app.scroll_offset {
                                        app.scroll_offset -= 1;
                                    }
                                    app.folder_list_state.select(Some(app.selected_item));
                                }
                            }
                        }
                    } else {
                        let mouse_row = mouse.row as usize;
                        if mouse_row >= list_rect.top() as usize
                            && mouse_row <= list_rect.bottom() as usize
                        {
                            let visible_items = list_rect.height as usize;
                            if mouse.kind == MouseEventKind::ScrollDown {
                                if app.selected_item < app.get_tree_items().len().saturating_sub(1)
                                {
                                    app.selected_item += 1;
                                }
                                if app.selected_item >= app.scroll_offset + visible_items {
                                    app.scroll_offset += 1;
                                }
                                app.list_state.select(Some(app.selected_item));
                            } else if mouse.kind == MouseEventKind::ScrollUp {
                                if app.selected_item > 0 {
                                    app.selected_item -= 1;
                                }
                                if app.selected_item < app.scroll_offset {
                                    app.scroll_offset -= 1;
                                }
                                app.list_state.select(Some(app.selected_item));
                            }
                        }
                    }
                }
                MouseEventKind::Down(_) => {
                    if app.current_tab == Tab::ScanPaths {
                        if let Some(folder_rect) = app.folder_list_rect {
                            let mouse_row = mouse.row as usize;
                            if mouse_row >= folder_rect.top() as usize
                                && mouse_row <= folder_rect.bottom() as usize
                            {
                                let relative_row =
                                    mouse_row.saturating_sub(folder_rect.top() as usize);
                                let actual_item = relative_row + app.scroll_offset;
                                let folder_keys: Vec<String> =
                                    app.config.folders.keys().cloned().collect();
                                let actual_item = if actual_item >= folder_keys.len() {
                                    folder_keys.len().saturating_sub(1)
                                } else {
                                    actual_item
                                };
                                app.selected_item = actual_item;
                                app.folder_list_state.select(Some(actual_item));
                            }
                        }
                    } else if app.current_tab == Tab::Console {
                        if let Some(console_rect) = app.console_rect {
                            let mouse_row = mouse.row as usize;
                            if mouse_row >= console_rect.top() as usize
                                && mouse_row <= console_rect.bottom() as usize
                            {
                                let relative_row = mouse_row.saturating_sub(console_rect.top() as usize);
                                let visible_lines = console_rect.height as usize;
                                app.console_scroll_offset = app
                                    .console_output
                                    .len()
                                    .saturating_sub(relative_row + app.console_scroll_offset + 1)
                                    .min(app.console_output.len().saturating_sub(visible_lines));
                                let max_offset = app.console_output.len().saturating_sub(visible_lines);
                                if app.console_scroll_offset >= max_offset {
                                    app.console_autoscroll = true;
                                } else {
                                    app.console_autoscroll = false;
                                }
                            }
                        }
                    } else {
                        app.handle_mouse(mouse, list_rect, app.scroll_offset);
                    }
                }
                _ => {}
            },
            _ => {}
        }

        if !app.running {
            break;
        }
    }

    Ok(())
}
