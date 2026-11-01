//! App state helpers: construction, tree building and cursor tracking, game/scan/console state, path input confirmation.

use super::*;

impl App {
    /// `game_exec` is the fallback executable (auto-detected) for when Launch Options don't choose one.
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
            default_exec: game_exec.to_string(),
            exec_override: None,
            exec_status: (String::new(), false),
            game: None,
            fake_launch,
            last_mouse_click: None,
            last_mouse_pos: None,
            last_click_item: None,
            list_rect: None,
            last_saved_json: String::new(),
            last_autosave_check: Instant::now(),
            scan_selected: 0,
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
            launch_options: None,
            profiles_popup: None,
            clear_confirm: None,
            click_regions: Vec::new(),
            scrollbar_drag: None,
            filter: String::new(),
            filter_cursor: None,
            launch_error_output: String::new(),
            launch_error_mode: false,
            launch_error_title: String::new(),
            launch_error_scroll: 0,
            launch_error_rows: 0,
            scan_progress: Arc::default(),
            scan_total: 0,
            list_scrollbar_state: ScrollbarState::default(),
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_handle: None,
            scan_interrupted: false,
            console_output: Vec::new(),
            console_scroll_offset: 0,
            console_total_rows: 0,
            console_scrollbar_state: ScrollbarState::default(),
            console_rect: None,
            console_autoscroll: true,
            game_process_running: false,
        }
    }

    /// Use `exec` (from `--exec`) for this run instead of the configured executable.
    pub fn with_exec_override(mut self, exec: Option<&str>) -> Self {
        self.exec_override = exec.map(str::trim).filter(|e| !e.is_empty()).map(str::to_string);
        self
    }

    /// The executable a launch would use: `--exec`, else Launch Options, else the auto-detected one.
    pub fn game_exec(&self) -> String {
        let configured = self.config.settings.executable.trim();
        match &self.exec_override {
            Some(exec) => exec.clone(),
            None if !configured.is_empty() => configured.to_string(),
            None => self.default_exec.clone(),
        }
    }

    /// Whether `game_exec()` exists; re-checked only when the executable changes.
    pub(super) fn exec_available(&mut self) -> bool {
        let exec = self.game_exec();
        if self.exec_status.0 != exec {
            self.exec_status = (exec.clone(), crate::utils::is_command_available(&exec));
        }
        self.exec_status.1
    }

    /// Save the config at most once per `AUTOSAVE_INTERVAL_MS` when it differs from what was last
    /// written, so changes survive the terminal being closed.
    pub(super) fn autosave(&mut self) {
        if self.last_autosave_check.elapsed() < Duration::from_millis(AUTOSAVE_INTERVAL_MS) {
            return;
        }
        self.last_autosave_check = Instant::now();
        let Ok(json) = self.config.to_json() else {
            return;
        };
        if json == self.last_saved_json {
            return;
        }
        match self.config.save(&self.config_file) {
            Ok(()) => self.last_saved_json = json,
            Err(e) => self.message = format!("Could not save config: {}", e),
        }
    }

    pub(super) fn cleanup_scan(&mut self) {
        if let Some(handle) = self.scan_handle.take() {
            self.scan_cancel.store(true, Ordering::SeqCst);
            let _ = handle.join();
        }
        self.scan_cancel.store(false, Ordering::SeqCst);
    }

    pub(super) fn check_console_output(&mut self) {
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
                self.launch_error_title = message;
                self.launch_error_output = self.console_output[tail_start..].join("\n");
                self.launch_error_scroll = usize::MAX;
                self.launch_error_mode = true;
            }
        }
    }

    pub(super) fn set_report_text(&mut self, text: String, autoscroll: bool) {
        self.missing_report_text = text;
        if autoscroll {
            let total_lines = self.missing_report_text.lines().count();
            self.missing_report_scroll_offset = total_lines.saturating_sub(REPORT_VISIBLE_ITEMS);
        } else {
            self.missing_report_scroll_offset = 0;
        }
    }

    pub(super) fn rescan_missing_in_report(&mut self) {
        if self.scan_handle.is_some() {
            return;
        }
        self.scan_cancel.store(false, Ordering::SeqCst);
        self.scan_interrupted = false;

        let cancel = Arc::clone(&self.scan_cancel);
        let names = self.config.missing_file_names();
        let roots = self.config.missing_search_roots();
        self.scan_total = names.len();
        self.scan_progress = Arc::default();
        let progress = Arc::clone(&self.scan_progress);

        let handle = thread::spawn(move || {
            search_missing_addons_with_progress(&names, &roots, &cancel, &progress)
        });

        self.scan_handle = Some(handle);
        self.set_report_text("--- Starting rescan (Esc to interrupt) ---\n".to_string(), false);
    }

    pub(super) fn check_scan_complete(&mut self) {
        let Some(handle) = self.scan_handle.as_ref() else {
            return;
        };
        if !handle.is_finished() {
            let progress = self.scan_progress.lock().map(|p| p.clone()).unwrap_or_default();
            self.missing_report_text = format!(
                "--- Searching (Esc to interrupt) ---\n\n{} folders scanned, {}/{} found\n\nNow in: {}\n",
                progress.dirs_scanned,
                progress.found,
                self.scan_total,
                display_path(&progress.current_dir)
            );
            self.missing_report_scroll_offset = 0;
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

    pub(super) fn clear_missing_in_report(&mut self) {
        self.cleanup_scan();
        let addon_count = self.config.missing_addons.len();
        let scan_path_count = self.config.missing_scan_paths.len();
        self.config.clear_missing_addons();
        self.message = format!(
            "Removed {} missing addons and {} missing scan paths from the config.",
            addon_count, scan_path_count
        );
        self.missing_report_mode = false;
    }

    pub(super) fn scroll_report_down(&mut self) {
        let max_offset = self
            .missing_report_text
            .lines()
            .count()
            .saturating_sub(REPORT_VISIBLE_ITEMS);
        self.missing_report_scroll_offset =
            (self.missing_report_scroll_offset + REPORT_SCROLL_INCREMENT).min(max_offset);
    }

    pub(super) fn scroll_report_up(&mut self) {
        self.missing_report_scroll_offset =
            self.missing_report_scroll_offset.saturating_sub(REPORT_SCROLL_INCREMENT);
    }

    pub(super) fn handle_report_mouse_scroll(&mut self, scroll_down: bool) {
        if scroll_down {
            self.scroll_report_down();
        } else {
            self.scroll_report_up();
        }
    }

    pub(super) fn scroll_list_state(list: &mut ListState, count: usize, scroll_down: bool) {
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
    pub(super) fn parse_path_parts(input: &str) -> (PathBuf, String) {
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

    pub fn is_add_mode(&self) -> bool {
        self.add_mode.is_some()
    }

    pub fn is_popup_active(&self) -> bool {
        self.launch_options.is_some()
            || self.profiles_popup.is_some()
            || self.clear_confirm.is_some()
            || self.menu_mode
            || self.help_mode
            || self.folder_menu_mode
            || self.missing_report_mode
            || self.launch_error_mode
    }

    pub(super) fn active_path_input(&mut self) -> Option<&mut AddMode> {
        self.folder_add_mode.as_mut().or(self.add_mode.as_mut())
    }

    /// Add the typed path: a folder (scanned recursively) or a single WAD/PK3 file. Keeps the input
    /// open with an error when the path can't be used.
    pub(super) fn confirm_path_input(&mut self) {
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
            let summary = self.config.add_folders(std::slice::from_ref(&path));
            self.message = format!("Added folder {}: {}", path.display(), summary.describe());
        } else if path.is_file() && !folders_only && is_addon_file(&path) {
            let imported = crate::scan::import_from_files(std::slice::from_ref(&path));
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

    pub(super) fn current_item(&self) -> Option<TreeItem> {
        self.get_tree_items().get(self.selected_item).cloned()
    }

    pub(super) fn select_item(&mut self, index: usize) {
        self.selected_item = index;
        self.list_state.select(Some(index));
    }

    /// Put the cursor back on `item` after the tree changed; a file hidden by a collapse lands on its folder.
    pub(super) fn reselect(&mut self, item: Option<TreeItem>) {
        let Some(item) = item else {
            return;
        };
        let items = self.get_tree_items();
        let folder_of = |name: &str| {
            self.config
                .get_path_by_name(name)
                .and_then(|p| p.parent().map(|p| p.to_string_lossy().to_string()))
        };
        let position = items.iter().position(|i| match (i, &item) {
            (TreeItem::Folder { name: a, .. }, TreeItem::Folder { name: b, .. }) => a == b,
            (TreeItem::File { name: a, .. }, TreeItem::File { name: b, .. }) => a == b,
            _ => false,
        });
        let position = position.or_else(|| match &item {
            TreeItem::File { name, .. } => {
                let folder = folder_of(name)?;
                items
                    .iter()
                    .position(|i| matches!(i, TreeItem::Folder { name, .. } if *name == folder))
            }
            TreeItem::Folder { .. } => None,
        });
        if let Some(index) = position {
            self.select_item(index);
        }
    }

    /// No addons configured yet: the Addons tab shows getting-started text instead of the tree.
    pub(super) fn is_welcome(&self) -> bool {
        self.config.addons.is_empty()
    }

    pub(super) fn sync_selection(&mut self, items: &[TreeItem]) {
        if items.is_empty() {
            self.selected_item = 0;
            self.list_state.select(None);
        } else {
            self.selected_item = self.selected_item.min(items.len() - 1);
            self.list_state.select(Some(self.selected_item));
        }
    }

    /// Folder headers and addons in load order. A folder header starts each run of addons from the same
    /// directory; collapsed folders hide their addons. With a filter, only matching addons are listed
    /// and every folder is shown expanded.
    pub fn get_tree_items(&self) -> Vec<TreeItem> {
        let needle = self.filter.trim().to_lowercase();
        let filtering = !needle.is_empty();
        let visible: Vec<(&String, String, String)> = self
            .config
            .addon_order
            .iter()
            .filter_map(|key| {
                self.config.addons.get(key)?;
                Some((key, self.config.addon_folder(key), self.config.addon_label(key)))
            })
            .filter(|(_, _, label)| !filtering || label.to_lowercase().contains(&needle))
            .collect();

        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for (_, folder, _) in &visible {
            *counts.entry(folder.as_str()).or_default() += 1;
        }

        let mut items = Vec::new();
        let mut previous_folder: Option<&str> = None;
        for (key, folder, label) in &visible {
            let expanded = filtering || self.config.get_folder_expanded(folder);
            if previous_folder != Some(folder.as_str()) {
                items.push(TreeItem::Folder {
                    name: folder.clone(),
                    expanded,
                    child_count: counts[folder.as_str()],
                });
                previous_folder = Some(folder.as_str());
            }
            if expanded {
                items.push(TreeItem::File {
                    name: (*key).clone(),
                    label: label.clone(),
                    selected: self.config.addons.get(*key).is_some_and(|a| a.enabled),
                });
            }
        }
        items
    }

    pub(super) fn is_filtering(&self) -> bool {
        !self.filter.trim().is_empty()
    }

    /// Keys of the addons currently listed in the tree (all of them when not filtering).
    pub(super) fn visible_addon_keys(&self) -> Vec<String> {
        self.get_tree_items()
            .into_iter()
            .filter_map(|i| match i {
                TreeItem::File { name, .. } => Some(name),
                TreeItem::Folder { .. } => None,
            })
            .collect()
    }

    /// Close Launch Options, either saving the edited settings or restoring the ones it was opened with.
    pub(super) fn close_launch_config(&mut self, save: bool) {
        let Some(edit) = self.launch_options.take() else {
            return;
        };
        if save {
            self.message = match self.config.save(&self.config_file) {
                Ok(()) => "Launch options saved.".to_string(),
                Err(e) => format!("Could not save config: {}", e),
            };
        } else {
            self.config.settings = edit.backup;
        }
    }

    /// Remove the checked scan paths, or the one under the cursor when none is checked.
    pub(super) fn remove_scan_paths(&mut self) {
        let checked: Vec<String> = self
            .config
            .folders
            .iter()
            .filter(|(_, f)| f.selected)
            .map(|(p, _)| p.clone())
            .collect();
        let targets = if checked.is_empty() {
            self.config.folders.keys().nth(self.scan_selected).cloned().into_iter().collect()
        } else {
            checked
        };
        if targets.is_empty() {
            return;
        }
        let before = self.config.addons.len();
        for path in &targets {
            self.config.remove_scan_path(path);
        }
        let removed_addons = before - self.config.addons.len();
        self.message = match targets.as_slice() {
            [one] => format!("Removed scan path {} ({} addons)", one, removed_addons),
            many => format!("Removed {} scan paths ({} addons)", many.len(), removed_addons),
        };
        self.scan_selected = self.scan_selected.min(self.config.folders.len().saturating_sub(1));
    }

    pub(super) fn rescan_scan_paths(&mut self) {
        let summary = self.config.rescan_configured_folders();
        self.config.check_addon_paths();
        self.message = format!(
            "Rescanned {} folder(s): {}.",
            self.config.folders.len(),
            summary.describe()
        );
    }

    pub(super) fn console_page(&self) -> usize {
        self.console_rect.map(|r| r.height as usize).unwrap_or(1).max(1)
    }

    /// Scroll the console by display rows; reaching the bottom turns autoscroll back on.
    pub(super) fn console_scroll(&mut self, delta: isize) {
        let max = self.console_total_rows.saturating_sub(self.console_page());
        let current = if self.console_autoscroll {
            max
        } else {
            self.console_scroll_offset.min(max)
        };
        let new = (current as isize + delta).clamp(0, max as isize) as usize;
        self.console_scroll_offset = new;
        self.console_autoscroll = new >= max;
    }

    pub fn run_uzdoom(&mut self) {
        if self.game.is_some() {
            self.message = "The game is already running. Stop it first (T or menu: Stop Game).".to_string();
            return;
        }

        let (selected, missing): (Vec<(String, PathBuf)>, Vec<_>) = self
            .config
            .get_ordered_enabled()
            .into_iter()
            .partition(|(_, path)| self.fake_launch || path.exists());
        let exec = self.game_exec();
        let game_name = crate::utils::engine_name(&exec);
        let game_name = game_name.as_str();
        let command = run::LaunchCommand::new(&self.config.settings, &exec, &selected);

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
        if !missing.is_empty() {
            let names: Vec<String> = missing.iter().map(|(key, _)| self.config.addon_label(key)).collect();
            self.message.push_str(&format!(" (skipped missing: {})", names.join(", ")));
        }
        self.game = Some(game);
        self.game_process_running = true;
        self.current_tab = Tab::Console;
    }
}
