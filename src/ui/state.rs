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
            exec_status: (String::new(), false, String::new()),
            default_iwad: None,
            game: None,
            fake_launch,
            last_mouse_click: None,
            last_mouse_pos: None,
            list_rect: None,
            last_saved_json: String::new(),
            last_autosave_check: Instant::now(),
            scan_selected: 0,
            sug_list_state: ListState::default(),
            current_tab: Tab::Addons,
            folder_list_state: ListState::default(),
            folder_list_rect: None,
            folder_menu_list_state: ListState::default(),
            menu_list_state: ListState::default(),
            help_list_state: ListState::default(),
            missing_report_option: 2,
            missing_report_text: String::new(),
            popup: None,
            click_regions: Vec::new(),
            quit_at: None,
            scrollbar_grab: None,
            wheel: Wheel::default(),
            tree_drag: None,
            filter: String::new(),
            filter_cursor: None,
            launch_error_output: String::new(),
            launch_error_title: String::new(),
            scan_progress: Arc::default(),
            scan_total: 0,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_handle: None,
            scan_interrupted: false,
            console_output: Vec::new(),
            console_view: ScrollText::following(),
            launch_error_view: ScrollText::following(),
            report_view: ScrollText::default(),
            import_view: ScrollText::default(),
            save_view: ScrollText::default(),
            details: None,
            welcome: None,
            conflicts: Default::default(),
            conflicts_of: Vec::new(),
            maps_read: Default::default(),
            history_file: (!fake_launch).then(crate::history::default_path),
            history: Vec::new(),
            history_lists: Default::default(),
            save_dirs: crate::history::save_dirs(),
            undo_steps: Vec::new(),
            running_launch: None,
        }
    }

    /// Use `exec` (from `--exec`) for this run instead of the configured executable.
    /// Use `file` for the launch history (`None`: in memory only) and look for saves in `save_dirs`.
    pub fn with_history(mut self, file: Option<PathBuf>, save_dirs: Vec<PathBuf>) -> Self {
        self.set_history(file, save_dirs);
        self
    }

    /// `with_history` on an existing app.
    pub fn set_history(&mut self, file: Option<PathBuf>, save_dirs: Vec<PathBuf>) {
        self.history_file = file;
        self.save_dirs = save_dirs;
    }

    /// The launch history, oldest first.
    pub fn launches(&self) -> Vec<crate::history::Launch> {
        match &self.history_file {
            Some(file) => crate::history::load(file),
            None => self.history.clone(),
        }
    }

    fn record_launch(&mut self, launch: crate::history::Launch) {
        self.running_launch = Some(launch.started);
        match &self.history_file {
            Some(file) => {
                if let Err(e) = crate::history::record(file, &launch) {
                    tracing::warn!("Can't record the launch in {}: {}", file.display(), e);
                }
            }
            None => self.history.push(launch),
        }
    }

    fn finish_launch(&mut self, exit: &str) {
        self.check_default_iwad();
        let Some(started) = self.running_launch.take() else {
            return;
        };
        let now = crate::history::now();
        match &self.history_file {
            Some(file) => {
                if let Err(e) = crate::history::finish(file, started, now, exit) {
                    tracing::warn!("Can't record the end of the launch in {}: {}", file.display(), e);
                }
            }
            None => {
                if let Some(launch) = self.history.iter_mut().rev().find(|l| l.started == started) {
                    launch.ended = Some(now);
                    launch.exit = Some(exit.to_string());
                }
            }
        }
    }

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

    /// Read which game the engine runs by default: another one may have been picked in it.
    pub(super) fn check_default_iwad(&mut self) {
        let engine = crate::utils::engine_name(&self.game_exec());
        let app_id = match crate::engine::sandbox_of(&self.game_exec()) {
            crate::engine::Sandbox::Flatpak(id) => Some(id),
            _ => None,
        };
        self.default_iwad = crate::iwad::engine_default(&self.save_dirs, &engine, app_id.as_deref());
    }

    /// Whether `game_exec()` exists (native, Flatpak or Snap) and its label ("UZDoom (Flatpak)");
    /// re-checked only when the executable changes.
    pub(super) fn exec_available(&mut self) -> (bool, String) {
        let exec = self.game_exec();
        if self.exec_status.0 != exec {
            let found = crate::engine::locate(&exec).is_some();
            self.exec_status = (exec.clone(), found, crate::engine::engine_label(&exec));
            self.check_default_iwad();
        }
        (self.exec_status.1, self.exec_status.2.clone())
    }

    /// Save the config at most once per `AUTOSAVE_INTERVAL_MS` when it differs from what was last
    /// written, so changes survive the terminal being closed.
    pub(super) fn autosave(&mut self) {
        if self.last_autosave_check.elapsed() < Duration::from_millis(AUTOSAVE_INTERVAL_MS) {
            return;
        }
        self.last_autosave_check = Instant::now();
        self.save_if_changed();
    }

    /// Save the config if it differs from what was last written. Launch Options being edited are not
    /// saved until confirmed: the settings it was opened with are written instead.
    pub fn save_if_changed(&mut self) {
        if self.config.protected_path.as_deref() == Some(self.config_file.as_path()) {
            // The file on disk couldn't be loaded or backed up; never replace it (see `Config::load`).
            return;
        }
        let unconfirmed;
        let config = match &self.popup {
            Some(Popup::LaunchOptions(edit)) => {
                unconfirmed = Config { settings: edit.backup.clone(), ..self.config.clone() };
                &unconfirmed
            }
            _ => &self.config,
        };
        let Ok(json) = config.to_json() else {
            return;
        };
        if json == self.last_saved_json {
            return;
        }
        match config.save(&self.config_file) {
            Ok(()) => self.last_saved_json = json,
            Err(e) => self.message = format!("Could not save config: {}", e),
        }
    }

    /// The config as currently edited.
    pub fn config(&self) -> &Config {
        &self.config
    }

    pub(super) fn cleanup_scan(&mut self) {
        if let Some(handle) = self.scan_handle.take() {
            self.scan_cancel.store(true, Ordering::SeqCst);
            let _ = handle.join();
        }
        self.scan_cancel.store(false, Ordering::SeqCst);
    }

    /// Drain the running game's output into the Console (the event loop calls this every frame).
    pub fn check_console_output(&mut self) {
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
            self.console_view.offset = self.console_view.offset.saturating_sub(CONSOLE_OUTPUT_DRAIN_AMOUNT);
        }
        if let Some((message, failed)) = exit {
            info!("{}", message);
            self.finish_launch(&message);
            self.game = None;
            self.quit_at = None;
            self.history_lists.outdated = true; // read by `check_history`
            self.message = message.clone();
            if failed {
                self.show_launch_error(message);
            } else if self.played_setup_is_unsaved() {
                self.message.push_str(". Press N to save this setup as a profile.");
            }
        }
    }

    /// Check the enabled addons for clashes when they changed. An addon is read once, unless its file changes.
    pub(super) fn update_conflicts(&mut self) {
        let enabled = self.config.get_ordered_enabled();
        if enabled == self.conflicts_of {
            return;
        }
        let with_maps: Vec<(String, PathBuf, Vec<String>)> = enabled
            .iter()
            .map(|(key, path)| (key.clone(), path.clone(), self.maps_of(path)))
            .collect();
        self.conflicts = crate::contents::conflicts(&with_maps);
        self.conflicts_of = enabled;
    }

    fn maps_of(&mut self, path: &Path) -> Vec<String> {
        let Ok(changed) = std::fs::metadata(path).and_then(|m| m.modified()) else {
            return Vec::new();
        };
        if let Some((read, maps)) = self.maps_read.get(path) {
            if *read == changed {
                return maps.clone();
            }
        }
        let maps = crate::contents::addon_maps(path).unwrap_or_default();
        self.maps_read.insert(path.to_path_buf(), (changed, maps.clone()));
        maps
    }

    /// The setup just played is still the current one and no profile has it.
    fn played_setup_is_unsaved(&self) -> bool {
        let enabled = self.config.get_ordered_enabled();
        let launches = self.launches();
        let played = launches.last().map(|l| l.addons.iter().map(PathBuf::from).collect::<Vec<_>>());
        !enabled.is_empty()
            && played.is_some_and(|p| p.iter().eq(enabled.iter().map(|(_, path)| path)))
            && self.config.matching_profile().is_none()
    }

    /// Open the Launch Error popup for a failed game exit (`message`) with the last console lines.
    /// A popup that holds input is not replaced; the message bar and Console still show what happened.
    pub fn show_launch_error(&mut self, message: String) {
        let tail_start = self.console_output.len().saturating_sub(LAUNCH_ERROR_TAIL_LINES);
        self.launch_error_title = message;
        self.launch_error_output = self.console_output[tail_start..].join("\n");
        self.launch_error_view = ScrollText::following();
        if matches!(self.popup, None | Some(Popup::Menu | Popup::FolderMenu | Popup::Help)) {
            self.popup = Some(Popup::LaunchError);
        }
    }

    /// Show `text` in the missing report, from the top or (`at_end`) scrolled to the bottom.
    pub(super) fn set_report_text(&mut self, text: String, at_end: bool) {
        self.missing_report_text = text;
        self.report_view = if at_end { ScrollText::following() } else { ScrollText::default() };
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
            self.report_view.top();
            return;
        }
        if let Some(Ok(result)) = self.scan_handle.take().map(|h| h.join()) {
            let applied = self.config.apply_missing_search(&result);
            if self.scan_interrupted {
                self.message = "Scan interrupted.".to_string();
                self.scan_interrupted = false;
            }
            let skipped = result.found.len() - applied.applied;
            let mut note = if skipped > 0 {
                format!("Not used, because they already belong to another addon: {}.\n", count_of(skipped, "found file"))
            } else {
                String::new()
            };
            if !applied.disabled.is_empty() {
                note.push_str(&format!(
                    "Found at a new path and disabled until you check them (a file name doesn't prove it's \
                     the same addon): {}\n",
                    applied.disabled.join(", ")
                ));
            }
            let text = format!("--- Rescan ---\n{}{}--- End of rescan ---\n", result.report, note);
            self.set_report_text(text, true);
        }
        self.scan_cancel.store(false, Ordering::SeqCst);
    }

    pub(super) fn clear_missing_in_report(&mut self) {
        self.cleanup_scan();
        let addon_count = self.config.missing_addons.len();
        let scan_path_count = self.config.missing_scan_paths.len();
        self.remember("clear the missing addons");
        self.config.clear_missing_addons();
        self.message = format!(
            "Removed {} missing addons and {} missing mod folders from the config.",
            addon_count, scan_path_count
        );
        self.popup = None;
    }

    pub fn enter_add_mode(&mut self) {
        self.popup = Some(Popup::AddPath(AddMode::new(self.config.settings.show_suggestions, false)));
    }

    pub fn enter_folder_add_mode(&mut self) {
        self.popup = Some(Popup::AddPath(AddMode::new(self.config.settings.show_suggestions, true)));
    }

    /// Split path input into (directory to list, file name prefix to match).
    pub(super) fn parse_path_parts(input: &str) -> (PathBuf, String) {
        let expanded = crate::input::expand_path(input);
        if input.ends_with(std::path::is_separator) || input == "~" {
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
        matches!(self.popup, Some(Popup::AddPath(_)))
    }

    /// The event loop goes on.
    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn is_popup_active(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| !matches!(p, Popup::AddPath(_)))
    }

    pub(super) fn active_path_input(&mut self) -> Option<&mut AddMode> {
        match self.popup.as_mut() {
            Some(Popup::AddPath(mode)) => Some(mode),
            _ => None,
        }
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
        if typed == PATH_INPUT_START {
            // Only the starting text: don't scan the whole home folder because of a stray Enter.
            mode.error = Some("type or pick a path (~ adds the whole home folder)".to_string());
            return;
        }
        let path = crate::input::expand_path(&typed);
        let folders_only = mode.folders_only;

        let result = if path.is_dir() {
            let summary = self.config.add_folders(std::slice::from_ref(&path));
            if summary.added > 0 {
                self.config.order_view = false; // which has no disabled addons
            }
            let off = if summary.added > 0 { " (off until you tick them)" } else { "" };
            Ok(format!("Added folder {}: {}{}", display_path(&path.to_string_lossy()), summary.describe(), off))
        } else if !path.exists() {
            Err("path not found".to_string())
        } else if folders_only {
            Err("not a directory".to_string())
        } else {
            match Config::addon_file_problem(&path) {
                Some(problem) => Err(problem),
                None => match self.config.add_files(std::slice::from_ref(&path)) {
                    Ok(_) => Ok(format!("Added addon: {}", path.display())),
                    Err(errors) => Err(errors.join("; ")),
                },
            }
        };
        match result {
            Ok(message) => {
                info!("{}", message);
                self.message = message;
                self.config.check_addon_paths();
                self.popup = None;
            }
            Err(error) => {
                if let Some(mode) = self.active_path_input() {
                    mode.error = Some(error);
                }
            }
        }
    }

    pub(super) fn current_item(&self) -> Option<TreeItem> {
        self.get_tree_items().get(self.selected_item).cloned()
    }

    pub(super) fn select_item(&mut self, index: usize) {
        self.selected_item = index;
        self.list_state.select(Some(index));
    }

    /// Put the cursor on the header of tree run `run`.
    pub(super) fn select_run(&mut self, run: usize) {
        let items = self.get_tree_items();
        let mut headers = items.iter().enumerate().filter(|(_, i)| matches!(i, TreeItem::Folder { .. }));
        if let Some((index, _)) = headers.nth(run) {
            self.select_item(index);
        }
    }

    /// What the cursor is on, remembered across a tree change (see `reselect`).
    pub(super) fn cursor_anchor(&self) -> Option<CursorAnchor> {
        let items = self.get_tree_items();
        let item = items.get(self.selected_item)?.clone();
        let run_key = match &item {
            TreeItem::File { name, .. } => name.clone(),
            TreeItem::Folder { .. } => {
                // A folder has one header per run; remember the run by its first addon.
                let run = items[..self.selected_item].iter().filter(|i| matches!(i, TreeItem::Folder { .. })).count();
                self.run_first_key(run)?
            }
        };
        Some(CursorAnchor { item, run_key })
    }

    /// Put the cursor back on `anchor` after the tree changed: the same addon, or the header of the
    /// same run (not just the first header of a folder that appears several times). An addon hidden by
    /// a collapse lands on the header of its run.
    pub(super) fn reselect(&mut self, anchor: Option<CursorAnchor>) {
        let Some(CursorAnchor { item, run_key }) = anchor else {
            return;
        };
        let items = self.get_tree_items();
        let exact = match &item {
            TreeItem::File { name, .. } => {
                items.iter().position(|i| matches!(i, TreeItem::File { name: n, .. } if n == name))
            }
            TreeItem::Folder { .. } => None,
        };
        let position = exact
            .or_else(|| {
                let run = self.tree_run_of(&run_key)?;
                items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| matches!(i, TreeItem::Folder { .. }))
                    .nth(run)
                    .map(|(index, _)| index)
            })
            .or_else(|| match &item {
                TreeItem::Folder { name, .. } => {
                    items.iter().position(|i| matches!(i, TreeItem::Folder { name: n, .. } if n == name))
                }
                TreeItem::File { .. } => None,
            });
        if let Some(index) = position {
            self.select_item(index);
        }
    }

    /// First addon key of tree run `run` (the `run`-th folder header).
    fn run_first_key(&self, run: usize) -> Option<String> {
        let mut current = None::<usize>;
        let mut previous: Option<String> = None;
        for (key, folder, _) in self.visible_addons() {
            if previous.as_ref() != Some(&folder) {
                current = Some(current.map_or(0, |r| r + 1));
                previous = Some(folder);
                if current == Some(run) {
                    return Some(key.clone());
                }
            }
        }
        None
    }

    /// Index of the tree run (folder header, counted from the top) that lists addon `key`.
    fn tree_run_of(&self, key: &str) -> Option<usize> {
        let mut run = None::<usize>;
        let mut previous: Option<String> = None;
        for (k, folder, _) in self.visible_addons() {
            if previous.as_ref() != Some(&folder) {
                run = Some(run.map_or(0, |r| r + 1));
                previous = Some(folder);
            }
            if k == key {
                return run;
            }
        }
        None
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
    /// and every folder is shown expanded. In the load order view there are only (enabled) addons.
    pub fn get_tree_items(&self) -> Vec<TreeItem> {
        let filtering = self.is_filtering();
        let visible = self.visible_addons();
        if self.config.order_view {
            let file = |(key, _, label): (&String, _, _)| TreeItem::File { name: key.clone(), label, selected: true };
            return visible.into_iter().map(file).collect();
        }

        let mut items = Vec::new();
        let mut previous_folder: Option<&str> = None;
        for (index, (key, folder, label)) in visible.iter().enumerate() {
            let expanded = filtering || self.config.get_folder_expanded(folder);
            if previous_folder != Some(folder.as_str()) {
                // The header counts its own run, not every addon of the folder.
                let run_len = visible[index..].iter().take_while(|(_, f, _)| f == folder).count();
                items.push(TreeItem::Folder {
                    name: folder.clone(),
                    expanded,
                    child_count: run_len,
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

    /// (key, folder, label) of the addons the tree lists, in load order: all of them (in the load order view the
    /// enabled ones), or the ones of these whose label matches the filter.
    fn visible_addons(&self) -> Vec<(&String, String, String)> {
        let needle = self.filter.trim().to_lowercase();
        self.config
            .addon_order
            .iter()
            .filter_map(|key| {
                let addon = self.config.addons.get(key)?;
                (addon.enabled || !self.config.order_view).then_some(())?;
                Some((key, self.config.addon_folder(key), self.config.addon_label(key)))
            })
            .filter(|(_, _, label)| needle.is_empty() || label.to_lowercase().contains(&needle))
            .collect()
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
        if !matches!(self.popup, Some(Popup::LaunchOptions(_))) {
            return;
        }
        let Some(Popup::LaunchOptions(edit)) = self.popup.take() else {
            return;
        };
        if save {
            if edit.backup != self.config.settings {
                let before = Config { settings: edit.backup, ..self.config.clone() };
                self.push_undo("change the launch options".to_string(), before, false);
            }
            self.message = match (self.config.save(&self.config_file), run::split_args(&self.config.settings)) {
                (Ok(()), Ok(_)) => "Launch options saved.".to_string(),
                (Ok(()), Err(e)) => format!("Launch options saved, but {}; launching is refused until fixed.", e),
                (Err(e), _) => format!("Could not save config: {}", e),
            };
        } else {
            self.config.settings = edit.backup;
        }
    }

    /// Ask before removing the checked scan paths, or the one under the cursor when none is checked.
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
        self.ask_to_remove(targets);
    }

    pub(super) fn ask_to_remove(&mut self, folders: Vec<String>) {
        if !folders.is_empty() {
            self.popup = Some(Popup::ConfirmRemove(ConfirmRemove { folders, button: REMOVE_CANCEL }));
        }
    }

    /// Run a button of the question: remove the mod folders with their addons, or don't.
    pub(super) fn confirm_remove_button(&mut self, button: usize) {
        let Some(Popup::ConfirmRemove(ConfirmRemove { folders: targets, .. })) = self.popup.take() else {
            return;
        };
        if button == REMOVE_CANCEL {
            return;
        }
        self.remember(match targets.as_slice() {
            [one] => format!("remove mod folder {}", display_path(one)),
            many => format!("remove {} mod folders", many.len()),
        });
        let before = self.config.addons.len();
        for path in &targets {
            self.config.remove_scan_path(path);
        }
        let removed_addons = before - self.config.addons.len();
        self.message = match targets.as_slice() {
            [one] => format!("Removed mod folder {} ({}; Ctrl+Z undoes)", display_path(one), count_of(removed_addons, "addon")),
            many => format!("Removed {} mod folders ({}; Ctrl+Z undoes)", many.len(), count_of(removed_addons, "addon")),
        };
        self.scan_selected = self.scan_selected.min(self.config.folders.len().saturating_sub(1));
    }

    pub(super) fn rescan_scan_paths(&mut self) {
        if self.config.folders.is_empty() {
            self.message = "No mod folders to rescan. Press P to add one.".to_string();
            return;
        }
        let anchor = self.cursor_anchor();
        let summary = self.config.rescan_configured_folders();
        self.config.check_addon_paths();
        self.message = format!(
            "Rescanned {}: {}.",
            count_of(self.config.folders.len(), "folder"),
            summary.describe()
        );
        self.reselect(anchor);
    }

    /// Launch, or first show how the enabled addons differ from what the newest save needs.
    pub(super) fn launch_or_warn(&mut self) {
        if !self.config.preferences.check_save {
            return self.run_uzdoom();
        }
        // Nothing is read when there is nothing to check.
        match self.save_to_check().filter(|_| self.game.is_none()) {
            Some((save, _)) => {
                let launches = self.launches();
                let launch = crate::history::launch_for_save(&launches, save.modified);
                let made_with = launch.map(|i| launches[i].addons.iter().map(PathBuf::from).collect());
                self.after_reading(AfterReading::Launch, made_with.unwrap_or_default());
            }
            None => self.run_uzdoom(),
        }
    }

    /// `launch_or_warn` with the addons read.
    pub(super) fn launch_or_warn_now(&mut self) {
        match self.launch_warning() {
            Some(warning) if self.game.is_none() => self.popup = Some(Popup::LaunchWarning(warning)),
            _ => self.run_uzdoom(),
        }
    }

    /// The newest save (of the configured IWAD), to be checked against the enabled addons before a launch. Not
    /// once these addons were launched after it was made: then the change is on purpose.
    fn save_to_check(&self) -> Option<(crate::history::Save, crate::savegame::SaveGame)> {
        let launches = self.launches();
        let iwad = Path::new(self.config.settings.iwad.trim()).file_name().map(|n| n.to_string_lossy().into_owned());
        let (save, game) = crate::history::find_saves(&self.all_save_dirs(&launches))
            .into_iter()
            .take(LAUNCH_CHECK_MAX_SAVES)
            .filter_map(|save| Some((crate::savegame::read_save(&save.path).ok()?, save)).map(|(game, save)| (save, game)))
            .find(|(_, game)| iwad.as_ref().is_none_or(|i| i.eq_ignore_ascii_case(game.game_wad.trim())))?;
        let enabled: Vec<PathBuf> = self.config.get_ordered_enabled().into_iter().map(|(_, p)| p).collect();
        let launched_since = launches.iter().any(|l| {
            l.started > save.modified && l.addons.iter().map(Path::new).eq(enabled.iter().map(PathBuf::as_path))
        });
        (!launched_since).then_some((save, game))
    }

    /// Why the newest save (`save_to_check`) wouldn't load with the enabled addons, if it wouldn't.
    fn launch_warning(&self) -> Option<LaunchWarning> {
        let (save, game) = self.save_to_check()?;
        let launches = self.launches();
        let enabled: Vec<PathBuf> = self.config.get_ordered_enabled().into_iter().map(|(_, p)| p).collect();
        let launch = crate::history::launch_for_save(&launches, save.modified).map(|i| &launches[i]);
        let others: Vec<PathBuf> =
            self.config.addons.values().filter(|a| !a.enabled).map(|a| PathBuf::from(&a.path)).collect();
        let problems = crate::savegame::load_problems(&game, &enabled, launch, &others);
        if problems.is_empty() {
            return None;
        }
        let report = crate::savegame::inspect(game, &self.config, &[]);
        let play = self.play_setup(&report, launch);
        Some(LaunchWarning { save, title: report.save.title, map: report.save.current_map, problems, play, button: 0 })
    }

    /// The game's own folder (where people put their IWADs, mostly on Windows), if it is known.
    pub(super) fn engine_dir(&self) -> Option<PathBuf> {
        crate::engine::locate(&self.game_exec())?.parent().map(Path::to_path_buf)
    }

    /// The engines' save folders and any `-savedir` used in `launches`.
    pub(super) fn all_save_dirs(&self, launches: &[crate::history::Launch]) -> Vec<PathBuf> {
        let mut dirs = self.save_dirs.clone();
        dirs.extend(launches.iter().filter_map(|l| crate::history::savedir_arg(&l.settings)));
        let engines = launches.iter().map(|l| l.executable.clone()).chain([self.game_exec()]);
        for dir in engines.filter_map(|exec| crate::history::portable_save_dir(&exec)) {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        dirs
    }

    pub fn run_uzdoom(&mut self) {
        self.start_game(None);
    }

    /// Launch the game with the enabled addons, in the savegame `save` if given.
    pub(super) fn start_game(&mut self, save: Option<&Path>) {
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
        let command = match save {
            Some(save) => run::LaunchCommand::loading(&self.config.settings, &exec, &selected, save),
            None => run::LaunchCommand::new(&self.config.settings, &exec, &selected),
        };
        let command = match command {
            // On Windows engines only write their output when asked to.
            Ok(mut command) => {
                if cfg!(windows) && !command.args.iter().any(|a| a == "-stdout") {
                    command.args.push("-stdout".to_string());
                }
                command
            }
            Err(e) => {
                self.message = format!("Not launched: {} (fix it in Launch Options, E)", e);
                return;
            }
        };

        let game = if self.fake_launch {
            run::spawn_fake_process(&command, &selected, game_name)
        } else {
            info!("Executing: {}", command.display());
            run::spawn_game_process(&command, game_name, &crate::log::game_log_path())
        };

        self.console_output.clear();
        self.console_view = ScrollText::following();
        self.console_output.push(format!("$ {}", game.launch_command));
        let mut files = launch_files(&self.config.settings, &selected);
        // A Flatpak gets the save's folder with the launch (`LaunchCommand::build`); a Snap can't.
        if !matches!(crate::engine::sandbox_of(&exec), crate::engine::Sandbox::Flatpak(_)) {
            files.extend(save.map(Path::to_path_buf));
        }
        let warning = crate::engine::access_warning(&exec, &files);
        if let Some(warning) = &warning {
            self.console_output.push(format!("! {}", warning));
        }
        self.message = format!(
            "{}{} launched {}",
            game_name,
            if game.fake { " (fake)" } else { "" },
            if selected.is_empty() { "without addons".to_string() } else { format!("with {}", count_of(selected.len(), "addon")) }
        );
        if let Some(name) = save.and_then(Path::file_name) {
            self.message.push_str(&format!(", loading {}", name.to_string_lossy()));
        }
        let troubled = !missing.is_empty() || warning.is_some();
        if !missing.is_empty() {
            let names: Vec<String> = missing.iter().map(|(key, _)| self.config.addon_label(key)).collect();
            self.message.push_str(&format!(" (skipped missing: {})", names.join(", ")));
        }
        if let Some(warning) = warning {
            self.message.push_str(&format!(". Warning: {}", warning));
        }
        self.record_launch(crate::history::Launch {
            started: crate::history::now(),
            executable: exec.clone(),
            settings: self.config.settings.clone(),
            addons: selected.iter().map(|(_, p)| p.to_string_lossy().into_owned()).collect(),
            profile: self.config.active_profile.clone(),
            ..Default::default()
        });
        self.game = Some(game);
        use crate::config::AfterLaunch;
        match self.config.preferences.after_launch {
            AfterLaunch::Stay => {}
            AfterLaunch::Console => self.switch_tab(Tab::Console),
            AfterLaunch::Quit => {
                self.switch_tab(Tab::Console);
                // Only when nothing needs to be read.
                self.quit_at = (!troubled).then(|| Instant::now() + Duration::from_millis(QUIT_AFTER_LAUNCH_MS));
            }
        }
    }

    /// Quit some time after a launch if App Settings say so and the game is still running.
    pub fn check_quit(&mut self) {
        if self.quit_at.is_some_and(|at| Instant::now() >= at) {
            self.quit_at = None;
            self.running = self.game.is_none();
        }
    }

    /// After a launch that replaced the setup: don't quit, only this session can undo that.
    pub(super) fn stay_for_undo(&mut self) {
        if self.quit_at.take().is_some() {
            self.message.push_str(". Not quitting, so that Ctrl+Z still works");
        }
    }
}

/// The IWAD (when set) and the addons a launch passes to the engine.
pub fn launch_files(settings: &crate::config::Settings, addons: &[(String, PathBuf)]) -> Vec<PathBuf> {
    let iwad = crate::run::iwad_file(&settings.iwad);
    iwad.into_iter().chain(addons.iter().map(|(_, p)| p.clone())).collect()
}
