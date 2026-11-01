//! Keyboard and mouse dispatch for every tab and popup.

use super::*;

impl App {
    pub(super) fn handle_path_input_key(&mut self, key: KeyEvent) {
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
        if self.launch_options.is_some() {
            self.handle_launch_config_key(event);
            return;
        }
        if let Some(selected) = self.clear_confirm {
            let count = CLEAR_OPTIONS.len();
            match key {
                KeyCode::Esc => self.clear_confirm = None,
                KeyCode::Enter => self.clear_config(selected),
                KeyCode::Left | KeyCode::Up | KeyCode::BackTab => {
                    self.clear_confirm = Some((selected + count - 1) % count);
                }
                KeyCode::Right | KeyCode::Down | KeyCode::Tab => {
                    self.clear_confirm = Some((selected + 1) % count);
                }
                _ => {}
            }
            return;
        }
        if self.profiles_popup.is_some() {
            self.handle_profiles_key(event);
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
        if self.filter_cursor.is_some() && self.current_tab == Tab::Addons {
            self.handle_filter_key(event);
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
                self.launch_error_mode = false;
                self.launch_error_output.clear();
            }
            KeyCode::Up | KeyCode::Char('k') => self.scroll_launch_error(-1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll_launch_error(1),
            KeyCode::PageUp => self.scroll_launch_error(-page),
            KeyCode::PageDown => self.scroll_launch_error(page),
            KeyCode::Home | KeyCode::Char('g') => self.launch_error_scroll = 0,
            KeyCode::End | KeyCode::Char('G') => self.launch_error_scroll = usize::MAX,
            _ => {}
        }
    }

    fn scroll_launch_error(&mut self, delta: isize) {
        let current = self.launch_error_scroll.min(self.launch_error_rows) as isize;
        self.launch_error_scroll = (current + delta).max(0) as usize;
    }

    pub(super) fn handle_launch_config_key(&mut self, key: KeyEvent) {
        type L = LaunchOptionsEdit;
        let Some(edit) = self.launch_options.as_mut() else {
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
                // Option 0 is "Auto", then each listed executable.
                let count = edit.executables.len() as isize + 1;
                let current = edit
                    .executables
                    .iter()
                    .position(|(e, _)| e == settings.executable.trim())
                    .map_or(0, |i| i as isize + 1);
                settings.executable = match (current + step).rem_euclid(count) as usize {
                    0 => String::new(),
                    n => edit.executables[n - 1].0.clone(),
                };
            }
            KeyCode::Left | KeyCode::Right if edit.focus == L::IWAD => {
                // Option 0 is "engine default", then each detected IWAD.
                let count = edit.iwads.len() as isize + 1;
                let current = edit
                    .iwads
                    .iter()
                    .position(|i| i.path == Path::new(settings.iwad.trim()))
                    .map_or(0, |i| i as isize + 1);
                let next = (current + step).rem_euclid(count) as usize;
                settings.iwad = match next {
                    0 => String::new(),
                    n => edit.iwads[n - 1].path.to_string_lossy().to_string(),
                };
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

    pub(super) fn handle_missing_report_key(&mut self, key: KeyCode) {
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

    pub(super) fn handle_scanpaths_key(&mut self, key: KeyCode) {
        let folder_count = self.config.folders.len();
        let last = folder_count.saturating_sub(1);
        match key {
            KeyCode::Char('m') => {
                self.folder_menu_mode = true;
                self.folder_menu_list_state.select(Some(0));
            }
            KeyCode::Char('a') => self.config.select_all_folders(),
            KeyCode::Char('d') => self.config.deselect_all_folders(),
            KeyCode::Char('p') | KeyCode::Char('P') => self.enter_folder_add_mode(),
            KeyCode::Char('r') | KeyCode::Char('R') => self.rescan_scan_paths(),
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
        let page = self.console_page() as isize;
        match key {
            KeyCode::Up | KeyCode::Char('k') => self.console_scroll(-1),
            KeyCode::Down | KeyCode::Char('j') => self.console_scroll(1),
            KeyCode::PageUp => self.console_scroll(-page),
            KeyCode::PageDown => self.console_scroll(page),
            KeyCode::Home | KeyCode::Char('g') => {
                self.console_autoscroll = false;
                self.console_scroll_offset = 0;
            }
            KeyCode::End | KeyCode::Char('G') => self.console_autoscroll = true,
            KeyCode::Char('a') => self.console_autoscroll = !self.console_autoscroll,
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
            KeyCode::Char('p') | KeyCode::Char('P') => self.action_add_addon(),
            KeyCode::Char('m') => {
                self.toggle_menu();
            }
            KeyCode::Char('h') => {
                self.help_mode = !self.help_mode;
            }
            KeyCode::Char('t') | KeyCode::Char('T') => self.action_stop_game(),
            KeyCode::Char('e') => self.action_launch_config(),
            KeyCode::Char('o') | KeyCode::Char('O') => self.action_profiles(),
            _ => {}
        }
    }

    pub(super) fn handle_profiles_key(&mut self, key: KeyEvent) {
        let names: Vec<String> = self.config.profiles.keys().cloned().collect();
        let Some(popup) = self.profiles_popup.as_mut() else {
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
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('o') => self.profiles_popup = None,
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
                    self.profiles_popup = None;
                    self.load_profile(&name);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_addons_tab_key(&mut self, key: KeyCode, items: &[TreeItem]) {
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
                TreeItem::Folder { name, expanded, .. } => self.config.set_folder_expanded(name, !expanded),
                TreeItem::File { name, .. } => self.config.toggle_addon_by_name(name),
            },
            KeyCode::Char(' ') => self.action_toggle_selection(),
            KeyCode::Char('+') | KeyCode::Char('=') => self.action_expand_all(),
            KeyCode::Char('-') => self.action_collapse_all(),
            KeyCode::Char('a') => self.action_select_all(),
            KeyCode::Char('d') => self.action_deselect_all(),
            KeyCode::Char('w') | KeyCode::Char('W') => self.action_move_up(),
            KeyCode::Char('s') | KeyCode::Char('S') => self.action_move_down(),
            KeyCode::Delete => self.action_delete(),
            KeyCode::Char('/') => self.filter_cursor = Some(self.filter.chars().count()),
            KeyCode::Esc if self.is_filtering() => self.set_filter(String::new()),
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
        let item = self.current_item();
        self.filter = filter;
        if self.is_filtering() {
            let first = self
                .get_tree_items()
                .iter()
                .position(|i| matches!(i, TreeItem::File { .. }))
                .unwrap_or(0);
            self.select_item(first);
        } else {
            self.reselect(item);
        }
    }

    /// Wheel scrolls whatever is on top; a click selects in the Addons and Scan Paths lists.
    pub fn handle_mouse_event(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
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
                }
                return;
            }
            MouseEventKind::Up(_) => {
                self.scrollbar_drag = None;
                return;
            }
            _ => {}
        }
        if self.clear_confirm.is_some() {
            return;
        }
        if self.launch_error_mode {
            match mouse.kind {
                MouseEventKind::ScrollDown => self.scroll_launch_error(MOUSE_SCROLL_LINES as isize),
                MouseEventKind::ScrollUp => self.scroll_launch_error(-(MOUSE_SCROLL_LINES as isize)),
                _ => {}
            }
            return;
        }
        if self.launch_options.is_some()
            || self.add_mode.is_some()
            || self.folder_add_mode.is_some()
        {
            return;
        }
        let direction: isize = match mouse.kind {
            MouseEventKind::ScrollDown => 1,
            MouseEventKind::ScrollUp => -1,
            _ => return,
        };
        let down = direction > 0;

        if let Some(popup) = self.profiles_popup.as_mut() {
            let count = self.config.profiles.len();
            if count > 0 {
                Self::scroll_list_state(&mut popup.list_state, count, down);
            }
        } else if self.help_mode {
            let count = Self::get_help_items().len();
            Self::scroll_list_state(&mut self.help_list_state, count, down);
        } else if self.missing_report_mode {
            self.handle_report_mouse_scroll(down);
        } else if self.menu_mode {
            let count = self.get_menu_commands().len();
            Self::scroll_list_state(&mut self.menu_list_state, count, down);
        } else if self.folder_menu_mode {
            let count = Self::get_folder_menu_commands().len();
            Self::scroll_list_state(&mut self.folder_menu_list_state, count, down);
        } else {
            match self.current_tab {
                Tab::Console => self.console_scroll(direction * MOUSE_SCROLL_LINES as isize),
                Tab::ScanPaths => {
                    let last = self.config.folders.len().saturating_sub(1);
                    self.scan_selected = (self.scan_selected as isize + direction).clamp(0, last as isize) as usize;
                }
                Tab::Addons => {
                    let last = self.get_tree_items().len().saturating_sub(1);
                    let index = (self.selected_item as isize + direction).clamp(0, last as isize);
                    self.select_item(index as usize);
                }
            }
        }
    }

    /// Act on a left click on `target` (drawn in `area`).
    pub(super) fn click(&mut self, target: ClickTarget, area: Rect, mouse: MouseEvent) {
        let row_in = |offset: usize| (mouse.row - area.y) as usize + offset;
        match target {
            ClickTarget::Key(code) => self.handle_key(code, KeyModifiers::NONE),
            ClickTarget::Tab(tab) => {
                self.filter_cursor = None;
                self.current_tab = tab;
            }
            ClickTarget::DismissMessage => self.message.clear(),
            ClickTarget::Backdrop { closes } => {
                if closes {
                    self.menu_mode = false;
                    self.help_mode = false;
                    self.folder_menu_mode = false;
                }
            }
            ClickTarget::TreeList => {
                let offset = self.list_state.offset();
                self.handle_mouse(mouse, area, offset);
            }
            ClickTarget::ScanList => {
                let index = row_in(self.folder_list_state.offset());
                let double = self.is_double_click(mouse);
                if let Some(path) = self.config.folders.keys().nth(index).cloned() {
                    self.scan_selected = index;
                    if double {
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
            ClickTarget::ProfileList => {
                let double = self.is_double_click(mouse);
                let count = self.config.profiles.len();
                if let Some(popup) = self.profiles_popup.as_mut() {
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
                if let Some(edit) = self.launch_options.as_mut() {
                    edit.focus = field;
                }
            }
            ClickTarget::LaunchArrow(field, code) => {
                if let Some(edit) = self.launch_options.as_mut() {
                    edit.focus = field;
                }
                self.handle_launch_config_key(KeyEvent::new(code, KeyModifiers::NONE));
            }
            ClickTarget::LaunchButton(button) => {
                if let Some(edit) = self.launch_options.as_mut() {
                    edit.focus = LaunchOptionsEdit::BUTTONS;
                    edit.button = button;
                }
                self.close_launch_config(button == 0);
            }
            ClickTarget::ClearOption(option) => self.clear_config(option),
            ClickTarget::Scrollbar(target) => {
                self.scrollbar_drag = Some((target, area));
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
            ScrollTarget::Console => self.console_scroll(delta),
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
            ScrollTarget::Report => {
                if down {
                    self.scroll_report_down();
                } else {
                    self.scroll_report_up();
                }
            }
            ScrollTarget::LaunchError => self.scroll_launch_error(delta),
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
            ScrollTarget::Console => {
                let max = self.console_total_rows.saturating_sub(self.console_page());
                self.console_scroll_offset = at(max);
                self.console_autoscroll = self.console_scroll_offset >= max;
            }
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
            ScrollTarget::Report => {
                let max = self.missing_report_text.lines().count().saturating_sub(REPORT_VISIBLE_ITEMS);
                self.missing_report_scroll_offset = at(max);
            }
            ScrollTarget::LaunchError => self.launch_error_scroll = at(self.launch_error_rows),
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

        if row < list_rect.top() || row >= list_rect.bottom() {
            return;
        }

        let items = self.get_tree_items();
        if items.is_empty() {
            return;
        }

        let actual_item = row.saturating_sub(list_rect.top()) as usize + scroll_offset;
        if actual_item >= items.len() {
            return;
        }

        let is_double_click = if let Some(last_click) = self.last_mouse_click {
            let now = Instant::now();
            now.duration_since(last_click) < Duration::from_millis(MOUSE_DOUBLE_CLICK_MS)
                && self.last_mouse_pos == Some((row, col)) && self.last_click_item == Some(actual_item)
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
}
