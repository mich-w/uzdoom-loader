//! Keyboard and mouse dispatch for every tab and popup.

use super::*;

impl App {
    pub(super) fn handle_path_input_key(&mut self, key: KeyEvent) {
        let Some(mode) = self.active_path_input() else {
            return;
        };
        match key.code {
            KeyCode::Esc => self.popup = None,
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
                    if matches!(key.code, KeyCode::Char(c) if std::path::is_separator(c)) {
                        mode.restart_path();
                    }
                    mode.refresh_suggestions();
                }
            }
        }
    }

    pub fn handle_key(&mut self, key: KeyCode, modifiers: KeyModifiers) {
        let event = KeyEvent::new(key, modifiers);
        if key == KeyCode::Char('c') && modifiers.contains(KeyModifiers::CONTROL) {
            self.action_quit();
            return;
        }
        // Any key ends a drag without moving anything (it may change the list); Esc does only that.
        if self.tree_drag.take().is_some_and(|d| d.is_active()) && key == KeyCode::Esc {
            return;
        }
        match &self.popup {
            Some(Popup::AddPath(_)) => return self.handle_path_input_key(event),
            Some(Popup::FolderMenu) => return self.handle_folder_menu_key(key),
            Some(Popup::Menu) => return self.handle_menu_key(key),
            Some(Popup::LaunchError) => return self.handle_launch_error_key(key),
            Some(Popup::LaunchOptions(_)) => return self.handle_launch_config_key(event),
            Some(Popup::ClearConfirm(selected)) => return self.handle_clear_confirm_key(key, *selected),
            Some(Popup::Profiles(_)) => return self.handle_profiles_key(event),
            Some(Popup::Help) => return self.handle_help_key(key),
            Some(Popup::MissingReport) => return self.handle_missing_report_key(key),
            Some(Popup::Import(_)) => return self.handle_import_key(event),
            Some(Popup::History(_)) => return self.handle_history_key(event),
            Some(Popup::Save(_)) => return self.handle_save_key(event),
            Some(Popup::LaunchWarning(_)) => return self.handle_launch_warning_key(key),
            None => {}
        }
        if self.filter_cursor.is_some() && self.current_tab == Tab::Addons {
            self.handle_filter_key(event);
            return;
        }
        if key == KeyCode::Char('z') && modifiers.contains(KeyModifiers::CONTROL) {
            self.action_undo();
            return;
        }
        if key == KeyCode::Tab || key == KeyCode::BackTab {
            self.current_tab = if key == KeyCode::Tab {
                self.current_tab.next()
            } else {
                self.current_tab.prev()
            };
            return;
        }
        match self.current_tab {
            Tab::Console => self.handle_console_key(key),
            Tab::ScanPaths => self.handle_scanpaths_key(key),
            Tab::Addons => {
                if self.handle_details_key(key) {
                    return;
                }
                self.handle_common_keys(key);
                let items = self.get_tree_items();
                let last = items.len().saturating_sub(1);
                match key {
                    KeyCode::PageUp => self.select_item(self.selected_item.saturating_sub(PAGE_JUMP_ITEMS)),
                    KeyCode::PageDown => self.select_item((self.selected_item + PAGE_JUMP_ITEMS).min(last)),
                    _ => self.handle_addons_tab_key(key, &items),
                }
            }
        }
    }

    pub(super) fn handle_folder_menu_key(&mut self, key: KeyCode) {
        let count = Self::get_folder_menu_commands().len();
        match key {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('m') => self.popup = None,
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

    pub(super) fn handle_menu_key(&mut self, key: KeyCode) {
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

    pub(super) fn handle_launch_error_key(&mut self, key: KeyCode) {
        let page = 10;
        match key {
            KeyCode::Esc | KeyCode::Enter => {
                self.popup = None;
                self.launch_error_output.clear();
            }
            KeyCode::Up | KeyCode::Char('k') => self.launch_error_view.scroll_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.launch_error_view.scroll_by(1),
            KeyCode::PageUp => self.launch_error_view.scroll_by(-page),
            KeyCode::PageDown => self.launch_error_view.scroll_by(page),
            KeyCode::Home | KeyCode::Char('g') => self.launch_error_view.top(),
            KeyCode::End | KeyCode::Char('G') => self.launch_error_view.follow = true,
            _ => {}
        }
    }

    pub(super) fn handle_launch_config_key(&mut self, key: KeyEvent) {
        type L = LaunchOptionsEdit;
        let Some(Popup::LaunchOptions(edit)) = self.popup.as_mut() else {
            return;
        };
        let settings = &mut self.config.settings;
        let step: isize = if key.code == KeyCode::Left { -1 } else { 1 };
        match key.code {
            KeyCode::Esc => self.close_launch_config(false),
            KeyCode::Tab | KeyCode::Down => edit.focus = (edit.focus + 1) % L::FIELDS,
            KeyCode::BackTab | KeyCode::Up => edit.focus = (edit.focus + L::FIELDS - 1) % L::FIELDS,
            KeyCode::Enter => {
                let save = edit.focus != L::BUTTONS || edit.button == 0;
                self.close_launch_config(save);
            }
            KeyCode::Left | KeyCode::Right if edit.focus == L::EXEC => {
                // Auto, each listed engine, then Custom.
                let count = edit.exec_custom() as isize + 1;
                edit.exec_choice = (edit.exec_choice as isize + step).rem_euclid(count) as usize;
                edit.custom_cursor = edit.custom_exec.chars().count();
                settings.executable = edit.chosen_exec();
            }
            _ if edit.focus == L::EXEC && edit.exec_choice == edit.exec_custom() => {
                crate::input::edit_text(&mut edit.custom_exec, &mut edit.custom_cursor, key);
                settings.executable = edit.chosen_exec();
            }
            KeyCode::Left | KeyCode::Right if edit.focus == L::IWAD => {
                // The engine's default, each detected IWAD, then Custom.
                let count = edit.iwad_custom() as isize + 1;
                edit.iwad_choice = (edit.iwad_choice as isize + step).rem_euclid(count) as usize;
                edit.iwad_cursor = edit.custom_iwad.chars().count();
                settings.iwad = edit.chosen_iwad();
            }
            _ if edit.focus == L::IWAD && edit.iwad_choice == edit.iwad_custom() => {
                crate::input::edit_text(&mut edit.custom_iwad, &mut edit.iwad_cursor, key);
                settings.iwad = edit.chosen_iwad();
            }
            KeyCode::Left | KeyCode::Right if edit.focus == L::SKILL => {
                let current = settings.skill.map_or(0, |s| s as isize);
                settings.skill = match (current + step).rem_euclid(6) {
                    0 => None,
                    n => Some(n as u8),
                };
            }
            KeyCode::Left | KeyCode::Right if edit.focus == L::BUTTONS => {
                edit.button = usize::from(key.code == KeyCode::Right);
            }
            _ => {
                let _ = match edit.focus {
                    L::WARP => crate::input::edit_text(&mut settings.warp, &mut edit.warp_cursor, key),
                    L::PRE => crate::input::edit_text(&mut settings.pre_args, &mut edit.pre_cursor, key),
                    L::POST => crate::input::edit_text(&mut settings.post_args, &mut edit.post_cursor, key),
                    _ => Edit::Ignored,
                };
            }
        }
    }

    pub(super) fn handle_help_key(&mut self, key: KeyCode) {
        let count = Self::get_help_items().len();
        match key {
            KeyCode::Esc | KeyCode::Char('h') => self.popup = None,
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

    pub(super) fn handle_missing_report_key(&mut self, key: KeyCode) {
        const OPTIONS: usize = 3; // [R]escan, [C]lear Missing, [I]gnore & Continue
        match key {
            KeyCode::Esc | KeyCode::Char('i') => self.ignore_missing_report(),
            KeyCode::Char('c') => {
                self.clear_missing_in_report();
            }
            KeyCode::Char('r') => {
                self.rescan_missing_in_report();
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => {
                self.missing_report_option = (self.missing_report_option + OPTIONS - 1) % OPTIONS;
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                self.missing_report_option = (self.missing_report_option + 1) % OPTIONS;
            }
            KeyCode::Enter => match self.missing_report_option {
                0 => self.rescan_missing_in_report(),
                1 => self.clear_missing_in_report(),
                _ => self.ignore_missing_report(),
            },
            KeyCode::Up | KeyCode::Char('k') => self.report_view.scroll_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.report_view.scroll_by(1),
            _ => {}
        }
    }

    /// "Ignore & Continue": interrupt a running search first, otherwise close the report.
    fn ignore_missing_report(&mut self) {
        if self.scan_handle.is_some() {
            self.scan_cancel.store(true, Ordering::SeqCst);
            self.scan_interrupted = true;
        } else {
            self.popup = None;
        }
    }

    pub(super) fn handle_scanpaths_key(&mut self, key: KeyCode) {
        let folder_count = self.config.folders.len();
        let last = folder_count.saturating_sub(1);
        match key {
            KeyCode::Char('m') => {
                self.popup = Some(Popup::FolderMenu);
                self.folder_menu_list_state.select(Some(0));
            }
            KeyCode::Char('a') => self.config.select_all_folders(),
            KeyCode::Char('d') => self.config.deselect_all_folders(),
            KeyCode::Char('p') | KeyCode::Char('P') => self.enter_folder_add_mode(),
            KeyCode::Char('r') => self.rescan_scan_paths(),
            KeyCode::Delete => self.remove_scan_paths(),
            KeyCode::Up | KeyCode::Char('k') => self.scan_selected = self.scan_selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.scan_selected = (self.scan_selected + 1).min(last),
            KeyCode::PageUp => self.scan_selected = self.scan_selected.saturating_sub(PAGE_JUMP_ITEMS),
            KeyCode::PageDown => self.scan_selected = (self.scan_selected + PAGE_JUMP_ITEMS).min(last),
            KeyCode::Home | KeyCode::Char('g') => self.scan_selected = 0,
            KeyCode::End | KeyCode::Char('G') => self.scan_selected = last,
            KeyCode::Char(' ') => {
                if let Some(path) = self.config.folders.keys().nth(self.scan_selected).cloned() {
                    self.config.toggle_folder_selection(&path);
                }
            }
            _ => self.handle_common_keys(key),
        }
    }

    pub(super) fn handle_console_key(&mut self, key: KeyCode) {
        let page = self.console_view.page() as isize;
        match key {
            KeyCode::Up | KeyCode::Char('k') => self.console_view.scroll_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.console_view.scroll_by(1),
            KeyCode::PageUp => self.console_view.scroll_by(-page),
            KeyCode::PageDown => self.console_view.scroll_by(page),
            KeyCode::Home | KeyCode::Char('g') => self.console_view.top(),
            KeyCode::End | KeyCode::Char('G') => self.console_view.follow = true,
            KeyCode::Char('a') => self.console_view.follow = !self.console_view.follow,
            _ => self.handle_common_keys(key),
        }
    }

    pub(super) fn handle_common_keys(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char('q') => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
            KeyCode::Char('r') => self.action_launch_doom(),
            KeyCode::Char('R') => self.action_relaunch(),
            KeyCode::Char('n') | KeyCode::Char('N') => self.action_new_profile(),
            KeyCode::Char('p') | KeyCode::Char('P') => self.action_add_addon(),
            KeyCode::Char('m') => {
                self.toggle_menu();
            }
            KeyCode::Char('h') => self.popup = Some(Popup::Help),
            KeyCode::Char('t') | KeyCode::Char('T') => self.action_stop_game(),
            KeyCode::Char('e') => self.action_launch_config(),
            KeyCode::Char('o') | KeyCode::Char('O') => self.action_profiles(),
            KeyCode::Char('i') | KeyCode::Char('I') => self.action_import(),
            KeyCode::Char('l') | KeyCode::Char('L') => self.action_history(),
            _ => {}
        }
    }

    /// Launch History: `Tab` switches Launches / Saves, `↑↓`/`PgUp`/`PgDn`/`Home`/`End` select,
    /// `Enter` restores a launch or inspects a save, `Esc`/`q`/`l` close.
    pub(super) fn handle_history_key(&mut self, key: KeyEvent) {
        let Some(Popup::History(popup)) = self.popup.as_mut() else {
            return;
        };
        let (count, state) = if popup.saves_tab {
            (popup.saves.len(), &mut popup.save_state)
        } else {
            (popup.launches.len(), &mut popup.list_state)
        };
        let last = count.saturating_sub(1);
        let row = state.selected().unwrap_or(0);
        let page = HISTORY_PAGE_ROWS;
        let select = match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('l') | KeyCode::Char('L') => {
                self.popup = None;
                return;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                popup.saves_tab = !popup.saves_tab;
                return;
            }
            KeyCode::Enter => return self.history_enter(),
            KeyCode::Up | KeyCode::Char('k') => row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => row + 1,
            KeyCode::PageUp => row.saturating_sub(page),
            KeyCode::PageDown => row + page,
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => last,
            _ => return,
        };
        if count > 0 {
            state.select(Some(select.min(last)));
        }
    }

    /// Save inspector: `Tab`/`←→` pick a button, `Enter` runs it, `↑↓`/`PgUp`/`PgDn` scroll, `Esc` stops a
    /// search or goes back to the history.
    pub(super) fn handle_save_key(&mut self, key: KeyEvent) {
        let page = self.save_view.page() as isize;
        let Some(Popup::Save(popup)) = self.popup.as_mut() else {
            return;
        };
        let buttons = popup.buttons();
        let n = buttons.len();
        match key.code {
            KeyCode::Esc => match &popup.search {
                Some(search) => search.cancel.store(true, Ordering::SeqCst),
                None => self.save_button(SaveButton::Back),
            },
            KeyCode::Enter => {
                let button = buttons[popup.button.min(n - 1)];
                self.save_button(button);
            }
            KeyCode::Tab | KeyCode::Right => popup.button = (popup.button + 1) % n,
            KeyCode::BackTab | KeyCode::Left => popup.button = (popup.button + n - 1) % n,
            KeyCode::Up | KeyCode::Char('k') => self.save_view.scroll_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.save_view.scroll_by(1),
            KeyCode::PageUp => self.save_view.scroll_by(-page),
            KeyCode::PageDown => self.save_view.scroll_by(page),
            KeyCode::Home | KeyCode::Char('g') => self.save_view.top(),
            _ => {}
        }
    }

    fn handle_launch_warning_key(&mut self, key: KeyCode) {
        let Some(Popup::LaunchWarning(warning)) = self.popup.as_mut() else {
            return;
        };
        let count = LAUNCH_WARNING_BUTTONS.len();
        match key {
            KeyCode::Esc => self.popup = None,
            KeyCode::Enter => {
                let button = warning.button;
                self.launch_warning_button(button);
            }
            KeyCode::Left | KeyCode::Up | KeyCode::BackTab => warning.button = (warning.button + count - 1) % count,
            KeyCode::Right | KeyCode::Down | KeyCode::Tab => warning.button = (warning.button + 1) % count,
            _ => {}
        }
    }

    /// Pasted text goes into the text field being edited, as typed characters on one line (`\`
    /// continuations joined, line breaks as spaces; in the Import source, lines become `;`-separated
    /// statements so a pasted script keeps its structure); it is ignored where keys are commands.
    pub fn handle_paste(&mut self, text: &str) {
        let accepts_text = self.is_add_mode()
            || self.filter_cursor.is_some()
            || matches!(&self.popup, Some(Popup::LaunchOptions(_) | Popup::Import(_)))
            || matches!(&self.popup, Some(Popup::Profiles(p)) if p.name_input.is_some());
        if !accepts_text {
            return;
        }
        let mut text = crate::platform::join_continued_lines(text);
        if matches!(&self.popup, Some(Popup::Import(p)) if p.imported.is_none()) {
            text = crate::import::script_to_line(&text);
        }
        // A path pasted after the starting `~/` replaces it, also with spaces before it.
        let text = if self.is_add_mode() { text.trim() } else { text.trim_end() };
        for c in text.chars() {
            let c = if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c };
            self.handle_key(KeyCode::Char(c), KeyModifiers::NONE);
        }
    }

    /// Import popup: type the source and press Enter; in the preview, type the profile name, `Tab`
    /// picks a button, `Enter` runs it, `↑↓`/`PgUp`/`PgDn` scroll, `Esc` goes back to the source.
    pub(super) fn handle_import_key(&mut self, key: KeyEvent) {
        let page = self.import_view.page() as isize;
        let Some(Popup::Import(popup)) = self.popup.as_mut() else {
            return;
        };
        if popup.imported.is_none() {
            match key.code {
                KeyCode::Esc => self.popup = None,
                KeyCode::Enter => self.read_import(),
                _ => {
                    if crate::input::edit_text(&mut popup.input, &mut popup.input_cursor, key) == Edit::Changed {
                        popup.error = None;
                    }
                }
            }
            return;
        }
        let buttons = IMPORT_BUTTONS.len();
        match key.code {
            KeyCode::Esc => match popup.back.take() {
                Some(back) => self.popup = Some(*back),
                None => {
                    popup.imported = None;
                    popup.error = None;
                }
            },
            KeyCode::Enter => {
                let button = popup.button;
                self.confirm_import(button);
            }
            KeyCode::Tab => popup.button = (popup.button + 1) % buttons,
            KeyCode::BackTab => popup.button = (popup.button + buttons - 1) % buttons,
            KeyCode::Up => self.import_view.scroll_by(-1),
            KeyCode::Down => self.import_view.scroll_by(1),
            KeyCode::PageUp => self.import_view.scroll_by(-page),
            KeyCode::PageDown => self.import_view.scroll_by(page),
            _ => {
                if crate::input::edit_text(&mut popup.name, &mut popup.name_cursor, key) == Edit::Changed {
                    popup.error = None;
                }
            }
        }
    }

    fn handle_clear_confirm_key(&mut self, key: KeyCode, selected: usize) {
        let count = CLEAR_OPTIONS.len();
        match key {
            KeyCode::Esc => self.popup = None,
            KeyCode::Enter => self.clear_config(selected),
            KeyCode::Left | KeyCode::Up | KeyCode::BackTab => {
                self.popup = Some(Popup::ClearConfirm((selected + count - 1) % count));
            }
            KeyCode::Right | KeyCode::Down | KeyCode::Tab => {
                self.popup = Some(Popup::ClearConfirm((selected + 1) % count));
            }
            _ => {}
        }
    }

    pub(super) fn handle_profiles_key(&mut self, key: KeyEvent) {
        let names: Vec<String> = self.config.profiles.keys().cloned().collect();
        let Some(Popup::Profiles(popup)) = self.popup.as_mut() else {
            return;
        };

        if let Some(input) = popup.name_input.as_mut() {
            match key.code {
                KeyCode::Esc => popup.name_input = None,
                KeyCode::Enter => {
                    let name = input.text.trim().to_string();
                    if name.is_empty() {
                        popup.status = Some("The name can't be empty.".to_string());
                        return;
                    }
                    popup.status = Some(match input.renaming.clone() {
                        Some(old) => {
                            if !self.config.rename_profile(&old, &name) {
                                popup.status = Some(format!("A profile named '{}' already exists.", name));
                                return;
                            }
                            format!("Renamed '{}' to '{}'.", old, name)
                        }
                        None => {
                            if names.contains(&name) {
                                popup.status =
                                    Some(format!("'{}' exists; select it and press U to update it.", name));
                                return;
                            }
                            self.config.save_profile(&name);
                            format!("Saved the current setup as '{}'.", name)
                        }
                    });
                    popup.name_input = None;
                    let index = self.config.profiles.keys().position(|n| *n == name);
                    popup.list_state.select(index);
                }
                _ => {
                    if crate::input::edit_text(&mut input.text, &mut input.cursor, key) == Edit::Changed {
                        popup.status = None;
                    }
                }
            }
            return;
        }

        let selected = popup.list_state.selected().unwrap_or(0).min(names.len().saturating_sub(1));
        let current = names.get(selected).cloned();
        if !matches!(key.code, KeyCode::Delete | KeyCode::Char('d')) {
            popup.confirm_delete = false;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('o') => self.popup = None,
            KeyCode::Up | KeyCode::Char('k') => popup.list_state.select(Some(selected.saturating_sub(1))),
            KeyCode::Down | KeyCode::Char('j') => {
                popup.list_state.select(Some((selected + 1).min(names.len().saturating_sub(1))));
            }
            KeyCode::Char('n') | KeyCode::Char('N') => {
                popup.name_input = Some(NameInput { text: String::new(), cursor: 0, renaming: None });
                popup.status = None;
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                if let Some(name) = current {
                    popup.name_input = Some(NameInput {
                        cursor: name.chars().count(),
                        text: name.clone(),
                        renaming: Some(name),
                    });
                    popup.status = None;
                }
            }
            KeyCode::Char('u') | KeyCode::Char('U') => {
                if let Some(name) = current {
                    self.config.save_profile(&name);
                    popup.status = Some(format!("Updated '{}' from the current setup.", name));
                }
            }
            KeyCode::Delete | KeyCode::Char('d') => {
                if let Some(name) = current {
                    if popup.confirm_delete {
                        self.config.delete_profile(&name);
                        popup.confirm_delete = false;
                        popup.status = Some(format!("Deleted '{}'.", name));
                        popup.list_state.select(Some(selected.min(names.len().saturating_sub(2))));
                    } else {
                        popup.confirm_delete = true;
                        popup.status = Some(format!("Press Delete again to delete '{}'.", name));
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(name) = current {
                    self.popup = None;
                    self.load_profile(&name);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_addons_tab_key(&mut self, key: KeyCode, items: &[TreeItem]) {
        // Before the empty check: a filter that matches nothing leaves an empty tree.
        match key {
            KeyCode::Char('/') => {
                self.focus_details(false);
                return self.filter_cursor = Some(self.filter.chars().count());
            }
            KeyCode::Esc if self.is_filtering() => return self.set_filter(String::new()),
            _ => {}
        }
        if items.is_empty() {
            return;
        }
        let last = items.len() - 1;
        match key {
            KeyCode::Up | KeyCode::Char('k') => self.select_item(self.selected_item.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => self.select_item((self.selected_item + 1).min(last)),
            KeyCode::Home | KeyCode::Char('g') => self.select_item(0),
            KeyCode::End | KeyCode::Char('G') => self.select_item(last),
            KeyCode::Left => self.action_collapse_folder(),
            KeyCode::Right => self.action_expand_folder(),
            KeyCode::Enter => match &items[self.selected_item] {
                TreeItem::Folder { name, expanded, .. } => self.action_toggle_folder(name, *expanded),
                TreeItem::File { name, .. } => self.toggle_addon(name),
            },
            KeyCode::Char(' ') => self.action_toggle_selection(),
            KeyCode::Char('+') | KeyCode::Char('=') => self.action_expand_all(),
            KeyCode::Char('-') => self.action_collapse_all(),
            KeyCode::Char('a') => self.action_select_all(),
            KeyCode::Char('d') => self.action_deselect_all(),
            KeyCode::Char('w') | KeyCode::Char('W') => self.action_move_up(),
            KeyCode::Char('s') | KeyCode::Char('S') => self.action_move_down(),
            KeyCode::Delete => self.action_delete(),
            _ => {}
        }
    }

    /// Typing the Addons filter: text edits apply live, ↑↓ move in the list, Enter/Tab keep the filter,
    /// Esc clears it.
    pub(super) fn handle_filter_key(&mut self, key: KeyEvent) {
        let last = self.get_tree_items().len().saturating_sub(1);
        match key.code {
            KeyCode::Esc => {
                self.filter_cursor = None;
                self.set_filter(String::new());
            }
            KeyCode::Enter | KeyCode::Tab | KeyCode::BackTab => self.filter_cursor = None,
            KeyCode::Up => self.select_item(self.selected_item.saturating_sub(1)),
            KeyCode::Down => self.select_item((self.selected_item + 1).min(last)),
            _ => {
                let mut text = self.filter.clone();
                let mut cursor = self.filter_cursor.unwrap_or(0);
                if crate::input::edit_text(&mut text, &mut cursor, key) == Edit::Changed {
                    self.set_filter(text);
                }
                self.filter_cursor = Some(cursor);
            }
        }
    }

    /// Change the filter and move the cursor to the first match (or back to the item it was on).
    pub(super) fn set_filter(&mut self, filter: String) {
        let anchor = self.cursor_anchor();
        self.filter = filter;
        if self.is_filtering() {
            let first = self
                .get_tree_items()
                .iter()
                .position(|i| matches!(i, TreeItem::File { .. }))
                .unwrap_or(0);
            self.select_item(first);
        } else {
            self.reselect(anchor);
        }
    }

    /// Wheel scrolls whatever is on top; a click selects in the Addons and Scan Paths lists.
    pub fn handle_mouse_event(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.tree_drag = None;
                let point = ratatui::layout::Position { x: mouse.column, y: mouse.row };
                let hit = self.click_regions.iter().rev().find(|(area, _)| area.contains(point)).copied();
                if let Some((area, target)) = hit {
                    self.click(target, area, mouse);
                }
                return;
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some((target, area)) = self.scrollbar_drag {
                    self.scroll_to(target, Self::scrollbar_fraction(area, mouse.row));
                } else {
                    self.drag_tree_to(mouse.row);
                }
                return;
            }
            MouseEventKind::Up(_) => {
                self.scrollbar_drag = None;
                self.finish_tree_drag();
                return;
            }
            // No button is held: it was released where the terminal didn't see it.
            MouseEventKind::Moved => self.tree_drag = None,
            MouseEventKind::ScrollDown if self.is_dragging() => return self.scroll_drag(MOUSE_SCROLL_LINES as isize),
            MouseEventKind::ScrollUp if self.is_dragging() => return self.scroll_drag(-(MOUSE_SCROLL_LINES as isize)),
            _ => {}
        }
        if matches!(self.popup, Some(Popup::ClearConfirm(_))) {
            return;
        }
        if matches!(self.popup, Some(Popup::LaunchError)) {
            match mouse.kind {
                MouseEventKind::ScrollDown => self.launch_error_view.scroll_by(MOUSE_SCROLL_LINES as isize),
                MouseEventKind::ScrollUp => self.launch_error_view.scroll_by(-(MOUSE_SCROLL_LINES as isize)),
                _ => {}
            }
            return;
        }
        if matches!(self.popup, Some(Popup::LaunchOptions(_))) {
            return;
        }
        let direction: isize = match mouse.kind {
            MouseEventKind::ScrollDown => 1,
            MouseEventKind::ScrollUp => -1,
            _ => return,
        };
        let down = direction > 0;

        let profile_count = self.config.profiles.len();
        match self.popup.as_mut() {
            Some(Popup::Profiles(popup)) => {
                if profile_count > 0 {
                    Self::scroll_list_state(&mut popup.list_state, profile_count, down);
                }
            }
            Some(Popup::Help) => self.scroll_by(ScrollTarget::Help, direction),
            Some(Popup::Menu) => self.scroll_by(ScrollTarget::Menu, direction),
            Some(Popup::FolderMenu) => self.scroll_by(ScrollTarget::FolderMenu, direction),
            Some(Popup::MissingReport) => self.report_view.scroll_by(direction * MOUSE_SCROLL_LINES as isize),
            Some(Popup::Import(_)) => self.import_view.scroll_by(direction * MOUSE_SCROLL_LINES as isize),
            Some(Popup::History(_)) => self.scroll_by(ScrollTarget::History, direction),
            Some(Popup::Save(_)) => self.save_view.scroll_by(direction * MOUSE_SCROLL_LINES as isize),
            Some(Popup::AddPath(_)) => self.scroll_by(ScrollTarget::Suggestions, direction),
            Some(_) => {}
            None => match self.current_tab {
                Tab::Console => self.console_view.scroll_by(direction * MOUSE_SCROLL_LINES as isize),
                Tab::ScanPaths => {
                    let last = self.config.folders.len().saturating_sub(1);
                    self.scan_selected = (self.scan_selected as isize + direction).clamp(0, last as isize) as usize;
                }
                Tab::Addons if self.details_focused() => {
                    self.scroll_by(ScrollTarget::Details, direction * MOUSE_SCROLL_LINES as isize);
                }
                Tab::Addons => {
                    let last = self.get_tree_items().len().saturating_sub(1);
                    let index = (self.selected_item as isize + direction).clamp(0, last as isize);
                    self.select_item(index as usize);
                }
            },
        }
    }

    /// Act on a left click on `target` (drawn in `area`).
    pub(super) fn click(&mut self, target: ClickTarget, area: Rect, mouse: MouseEvent) {
        let row_in = |offset: usize| (mouse.row - area.y) as usize + offset;
        match target {
            ClickTarget::Key(code) => {
                // A clicked hint is a command, not text: while the filter is being typed, only its own
                // [Enter]Keep / [Esc]Clear go to it; any other hint (footer) ends the editing first.
                if self.popup.is_none() && !matches!(code, KeyCode::Enter | KeyCode::Esc) {
                    self.filter_cursor = None;
                }
                self.handle_key(code, KeyModifiers::NONE)
            }
            ClickTarget::Tab(tab) => {
                self.filter_cursor = None;
                self.current_tab = tab;
            }
            ClickTarget::DismissMessage => self.message.clear(),
            ClickTarget::Backdrop { closes } => {
                if closes {
                    self.popup = None;
                }
            }
            ClickTarget::TreeList => {
                self.focus_details(false);
                self.click_tree(mouse, area);
            }
            ClickTarget::DetailsPane => {
                self.filter_cursor = None;
                self.focus_details(true);
            }
            ClickTarget::ScanList => {
                let index = row_in(self.folder_list_state.offset());
                let on_checkbox = SCAN_CHECKBOX.contains(&(mouse.column - area.x));
                let toggle = self.is_control_or_double_click(on_checkbox, mouse);
                if let Some(path) = self.config.folders.keys().nth(index).cloned() {
                    self.scan_selected = index;
                    if toggle {
                        self.config.toggle_folder_selection(&path);
                    }
                }
            }
            ClickTarget::MenuList => {
                let index = row_in(self.menu_list_state.offset());
                if let Some((_, _, action)) = self.get_menu_commands().get(index).copied() {
                    self.menu_list_state.select(Some(index));
                    self.execute_menu_action(action);
                }
            }
            ClickTarget::FolderMenuList => {
                let index = row_in(self.folder_menu_list_state.offset());
                if let Some((_, _, action)) = Self::get_folder_menu_commands().get(index).copied() {
                    self.folder_menu_list_state.select(Some(index));
                    self.execute_folder_menu_action(action);
                }
            }
            ClickTarget::HelpList => {
                let index = row_in(self.help_list_state.offset());
                if index < Self::get_help_items().len() {
                    self.help_list_state.select(Some(index));
                }
            }
            ClickTarget::HistoryList => {
                let double = self.is_double_click(mouse);
                if let Some(Popup::History(popup)) = self.popup.as_mut() {
                    let (count, state) = if popup.saves_tab {
                        (popup.saves.len(), &mut popup.save_state)
                    } else {
                        (popup.launches.len(), &mut popup.list_state)
                    };
                    let index = row_in(state.offset());
                    if index < count {
                        state.select(Some(index));
                        if double {
                            self.history_enter();
                        }
                    }
                }
            }
            ClickTarget::HistoryTab(saves) => {
                if let Some(Popup::History(popup)) = self.popup.as_mut() {
                    popup.saves_tab = saves;
                }
            }
            ClickTarget::SaveButton(button) => {
                if let Some(Popup::Save(popup)) = self.popup.as_mut() {
                    if let Some(&b) = popup.buttons().get(button) {
                        popup.button = button;
                        self.save_button(b);
                    }
                }
            }
            ClickTarget::LaunchWarningButton(button) => self.launch_warning_button(button),
            ClickTarget::ProfileList => {
                let double = self.is_double_click(mouse);
                let count = self.config.profiles.len();
                if let Some(Popup::Profiles(popup)) = self.popup.as_mut() {
                    let index = row_in(popup.list_state.offset());
                    if index < count {
                        popup.list_state.select(Some(index));
                        if double {
                            self.handle_key(KeyCode::Enter, KeyModifiers::NONE);
                        }
                    }
                }
            }
            ClickTarget::SuggestionList => {
                let index = row_in(self.sug_list_state.offset());
                if let Some(mode) = self.active_path_input() {
                    if index < mode.suggestions.len() {
                        mode.selected_suggestion = Some(index);
                        mode.fill_selected();
                    }
                }
            }
            ClickTarget::LaunchField(field) => {
                if let Some(Popup::LaunchOptions(edit)) = self.popup.as_mut() {
                    edit.focus = field;
                }
            }
            ClickTarget::LaunchArrow(field, code) => {
                if let Some(Popup::LaunchOptions(edit)) = self.popup.as_mut() {
                    edit.focus = field;
                }
                self.handle_launch_config_key(KeyEvent::new(code, KeyModifiers::NONE));
            }
            ClickTarget::LaunchButton(button) => {
                if let Some(Popup::LaunchOptions(edit)) = self.popup.as_mut() {
                    edit.focus = LaunchOptionsEdit::BUTTONS;
                    edit.button = button;
                }
                self.close_launch_config(button == 0);
            }
            ClickTarget::ClearOption(option) => self.clear_config(option),
            ClickTarget::ImportButton(button) => {
                if let Some(Popup::Import(popup)) = self.popup.as_mut() {
                    popup.button = button;
                }
                self.confirm_import(button);
            }
            ClickTarget::Scrollbar(target) => {
                self.scrollbar_drag = Some((target, area));
                if matches!(target, ScrollTarget::Tree | ScrollTarget::Details) {
                    self.focus_details(target == ScrollTarget::Details);
                }
                // The end cells are the ↑ / ↓ arrows: step by one; the track jumps.
                if area.height >= 3 && mouse.row == area.y {
                    self.scroll_by(target, -1);
                } else if area.height >= 3 && mouse.row == area.bottom() - 1 {
                    self.scroll_by(target, 1);
                } else {
                    self.scroll_to(target, Self::scrollbar_fraction(area, mouse.row));
                }
            }
        }
    }

    /// Whether a click acts on its row: on the row's arrow or checkbox (`on_control`) every click does (never
    /// as half of a double-click, and the rows may move under it), elsewhere a double-click.
    fn is_control_or_double_click(&mut self, on_control: bool, mouse: MouseEvent) -> bool {
        if on_control {
            self.last_mouse_click = None;
        }
        on_control || self.is_double_click(mouse)
    }

    /// Two clicks on the same cell within `MOUSE_DOUBLE_CLICK_MS`.
    fn is_double_click(&mut self, mouse: MouseEvent) -> bool {
        let position = (mouse.row, mouse.column);
        let double = self.last_mouse_click.is_some_and(|t| t.elapsed() < Duration::from_millis(MOUSE_DOUBLE_CLICK_MS))
            && self.last_mouse_pos == Some(position);
        self.last_mouse_click = if double { None } else { Some(Instant::now()) };
        self.last_mouse_pos = Some(position);
        double
    }

    /// Position of `row` along a scrollbar's track (between the arrow cells), 0.0 = top, 1.0 = bottom.
    pub(super) fn scrollbar_fraction(area: Rect, row: u16) -> f64 {
        let (start, len) = if area.height >= 3 { (area.y + 1, area.height - 2) } else { (area.y, area.height) };
        if len <= 1 {
            return 0.0;
        }
        (row.saturating_sub(start) as f64 / (len - 1) as f64).clamp(0.0, 1.0)
    }

    fn scroll_by(&mut self, target: ScrollTarget, delta: isize) {
        let down = delta > 0;
        match target {
            ScrollTarget::Tree => {
                let last = self.get_tree_items().len().saturating_sub(1);
                self.select_item((self.selected_item as isize + delta).clamp(0, last as isize) as usize);
            }
            ScrollTarget::ScanPaths => {
                let last = self.config.folders.len().saturating_sub(1);
                self.scan_selected = (self.scan_selected as isize + delta).clamp(0, last as isize) as usize;
            }
            ScrollTarget::Console => self.console_view.scroll_by(delta),
            ScrollTarget::Menu => {
                let count = self.get_menu_commands().len();
                Self::scroll_list_state(&mut self.menu_list_state, count, down);
            }
            ScrollTarget::FolderMenu => {
                let count = Self::get_folder_menu_commands().len();
                Self::scroll_list_state(&mut self.folder_menu_list_state, count, down);
            }
            ScrollTarget::Help => {
                let count = Self::get_help_items().len();
                Self::scroll_list_state(&mut self.help_list_state, count, down);
            }
            ScrollTarget::Report => self.report_view.scroll_by(delta),
            ScrollTarget::Import => self.import_view.scroll_by(delta),
            ScrollTarget::LaunchError => self.launch_error_view.scroll_by(delta),
            ScrollTarget::History => {
                if let Some(Popup::History(popup)) = self.popup.as_mut() {
                    let (count, state) = if popup.saves_tab {
                        (popup.saves.len(), &mut popup.save_state)
                    } else {
                        (popup.launches.len(), &mut popup.list_state)
                    };
                    let last = count.saturating_sub(1) as isize;
                    let row = state.selected().unwrap_or(0) as isize;
                    state.select(Some((row + delta).clamp(0, last) as usize));
                }
            }
            ScrollTarget::Save => self.save_view.scroll_by(delta),
            ScrollTarget::Details => {
                if let Some(view) = self.details_view() {
                    view.scroll_by(delta);
                }
            }
            ScrollTarget::Suggestions => {
                if let Some(mode) = self.active_path_input() {
                    mode.select_suggestion(if down { 1 } else { -1 });
                }
            }
        }
    }

    /// Jump to `fraction` (0.0..=1.0) of the scrollable range.
    pub(super) fn scroll_to(&mut self, target: ScrollTarget, fraction: f64) {
        let at = |max: usize| (fraction * max as f64).round() as usize;
        match target {
            ScrollTarget::Tree => {
                let last = self.get_tree_items().len().saturating_sub(1);
                self.select_item(at(last));
            }
            ScrollTarget::ScanPaths => self.scan_selected = at(self.config.folders.len().saturating_sub(1)),
            ScrollTarget::Console => self.console_view.scroll_to(fraction),
            ScrollTarget::Menu => {
                let last = self.get_menu_commands().len().saturating_sub(1);
                self.menu_list_state.select(Some(at(last)));
            }
            ScrollTarget::FolderMenu => {
                let last = Self::get_folder_menu_commands().len().saturating_sub(1);
                self.folder_menu_list_state.select(Some(at(last)));
            }
            ScrollTarget::Help => {
                let last = Self::get_help_items().len().saturating_sub(1);
                self.help_list_state.select(Some(at(last)));
            }
            ScrollTarget::Report => self.report_view.scroll_to(fraction),
            ScrollTarget::Import => self.import_view.scroll_to(fraction),
            ScrollTarget::LaunchError => self.launch_error_view.scroll_to(fraction),
            ScrollTarget::History => {
                if let Some(Popup::History(popup)) = self.popup.as_mut() {
                    if popup.saves_tab {
                        popup.save_state.select(Some(at(popup.saves.len().saturating_sub(1))));
                    } else {
                        popup.list_state.select(Some(at(popup.launches.len().saturating_sub(1))));
                    }
                }
            }
            ScrollTarget::Save => self.save_view.scroll_to(fraction),
            ScrollTarget::Details => {
                if let Some(view) = self.details_view() {
                    view.scroll_to(fraction);
                }
            }
            ScrollTarget::Suggestions => {
                if let Some(mode) = self.active_path_input().filter(|m| !m.suggestions.is_empty()) {
                    mode.selected_suggestion = Some(at(mode.suggestions.len() - 1));
                }
            }
        }
    }

    /// Click on an Addons tree row: select it. A click on a folder's arrow, or a double-click on its name,
    /// expands/collapses it; a click on an addon's checkbox, or a double-click on its name, toggles it.
    fn click_tree(&mut self, mouse: MouseEvent, area: Rect) {
        let index = (mouse.row - area.y) as usize + self.list_state.offset();
        let Some(item) = self.get_tree_items().get(index).cloned() else {
            return;
        };
        self.select_item(index);
        let column = mouse.column - area.x;
        let on_control = match item {
            TreeItem::Folder { .. } => column < TREE_ARROW_WIDTH,
            TreeItem::File { .. } => TREE_CHECKBOX.contains(&column),
        };
        if self.is_control_or_double_click(on_control, mouse) {
            match &item {
                TreeItem::Folder { name, expanded, .. } => self.action_toggle_folder(name, *expanded),
                TreeItem::File { name, .. } => self.toggle_addon(name),
            }
        } else {
            self.start_tree_drag(item, index, mouse.row);
        }
    }
}
