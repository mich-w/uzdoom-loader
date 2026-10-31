//! Commands shared by key bindings and the menus (`action_*`), menu and help definitions.

use super::*;

impl App {
    pub fn get_folder_menu_commands() -> Vec<(&'static str, &'static str, FolderMenuAction)> {
        vec![
            ("Add Folder", "P     ", FolderMenuAction::AddFolder),
            ("Remove Folder", "Del   ", FolderMenuAction::RemoveFolder),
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
            FolderMenuAction::RemoveFolder => self.remove_scan_paths(),
            FolderMenuAction::SelectAllFolders => {
                self.config.select_all_folders();
            }
            FolderMenuAction::DeselectAllFolders => {
                self.config.deselect_all_folders();
            }
            FolderMenuAction::RescanFolders => self.rescan_scan_paths(),
            FolderMenuAction::SwitchToAddons => self.current_tab = Tab::Addons,
            FolderMenuAction::Quit => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
        }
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
            MenuAction::Profiles => self.action_profiles(),
            MenuAction::ToggleConsoleAutoscroll => self.console_autoscroll = !self.console_autoscroll,
            MenuAction::Quit => self.action_quit(),
        }
    }

    pub(super) fn action_toggle_selection(&mut self) {
        match self.current_item() {
            Some(TreeItem::Folder { .. }) if self.is_filtering() => {
                // Only the matching addons listed under this folder header.
                let keys: Vec<String> = self.get_tree_items()[self.selected_item + 1..]
                    .iter()
                    .map_while(|i| match i {
                        TreeItem::File { name, .. } => Some(name.clone()),
                        TreeItem::Folder { .. } => None,
                    })
                    .collect();
                self.config.toggle_group(&keys);
            }
            Some(TreeItem::Folder { name, .. }) => self.config.toggle_addons_in_folder(&name),
            Some(TreeItem::File { name, .. }) => self.config.toggle_addon_by_name(&name),
            None => {}
        }
    }

    pub(super) fn action_expand_folder(&mut self) {
        if let Some(TreeItem::Folder { name, .. }) = self.current_item() {
            self.config.set_folder_expanded(&name, true);
        }
    }

    /// Collapse the folder under the cursor, or the folder containing the addon under the cursor.
    pub(super) fn action_collapse_folder(&mut self) {
        let item = self.current_item();
        let folder = match &item {
            Some(TreeItem::Folder { name, .. }) => Some(name.clone()),
            Some(TreeItem::File { name, .. }) => self
                .config
                .get_path_by_name(name)
                .and_then(|p| p.parent().map(|p| p.to_string_lossy().to_string())),
            None => None,
        };
        if let Some(folder) = folder {
            self.config.set_folder_expanded(&folder, false);
            self.reselect(item);
        }
    }

    pub(super) fn action_expand_all(&mut self) {
        self.set_all_folders_expanded(true);
    }

    pub(super) fn action_collapse_all(&mut self) {
        self.set_all_folders_expanded(false);
    }

    pub(super) fn set_all_folders_expanded(&mut self, expanded: bool) {
        let item = self.current_item();
        let folders: std::collections::BTreeSet<String> = self
            .config
            .addons
            .values()
            .filter_map(|addon| {
                Path::new(&addon.path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
            })
            .collect();
        for folder in &folders {
            self.config.set_folder_expanded(folder, expanded);
        }
        self.reselect(item);
    }

    pub(super) fn action_move_up(&mut self) {
        if self.refuse_reorder_while_filtering() {
            return;
        }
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
            let new_items = self.get_tree_items();
            self.track_moved_item(item, &new_items);
            self.list_state.select(Some(self.selected_item));
        }
    }

    pub(super) fn action_move_down(&mut self) {
        if self.refuse_reorder_while_filtering() {
            return;
        }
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
            let new_items = self.get_tree_items();
            self.track_moved_item(item, &new_items);
            self.list_state.select(Some(self.selected_item));
        }
    }

    /// Enable every addon (only the matching ones while filtering).
    pub(super) fn action_select_all(&mut self) {
        self.set_visible_enabled(true);
    }

    pub(super) fn action_deselect_all(&mut self) {
        self.set_visible_enabled(false);
    }

    fn set_visible_enabled(&mut self, enabled: bool) {
        if !self.is_filtering() {
            self.config.set_all_enabled(enabled);
            return;
        }
        for key in self.visible_addon_keys() {
            if let Some(addon) = self.config.addons.get_mut(&key) {
                addon.enabled = enabled;
            }
        }
    }

    /// Reordering a filtered view would swap with hidden addons, so it is refused.
    fn refuse_reorder_while_filtering(&mut self) -> bool {
        if self.is_filtering() {
            self.message = "Clear the filter (Esc) to change the load order.".to_string();
        }
        self.is_filtering()
    }

    pub(super) fn action_delete(&mut self) {
        self.message = match self.current_item() {
            Some(TreeItem::Folder { name, .. }) => {
                let was_scan_path = self.config.folders.contains_key(&name);
                self.config.delete_folder(&name);
                if was_scan_path {
                    format!("Removed scan path {} and its addons", name)
                } else {
                    format!("Deleted folder {}", name)
                }
            }
            Some(TreeItem::File { name, .. }) => {
                self.config.delete_addon_by_name(&name);
                format!("Deleted {}", name)
            }
            None => return,
        };
    }

    pub(super) fn action_launch_doom(&mut self) {
        self.run_uzdoom();
    }

    pub(super) fn action_add_addon(&mut self) {
        self.enter_add_mode();
    }

    pub(super) fn action_toggle_suggestions(&mut self) {
        let _ = self.config.toggle_show_suggestions(&self.config_file);
        self.message = format!(
            "Path suggestions {}.",
            if self.config.settings.show_suggestions { "on" } else { "off" }
        );
    }

    /// Show the missing files popup listing missing addons (with their last known path) and scan paths.
    pub(super) fn open_missing_report(&mut self) {
        let mut report = String::new();
        if !self.config.missing_addons.is_empty() {
            report.push_str("The following addons are missing:\n\n");
            for key in &self.config.missing_addons {
                match self.config.addons.get(key) {
                    Some(addon) => report.push_str(&format!(
                        "  - {} ({})\n",
                        self.config.addon_label(key),
                        display_path(&addon.path)
                    )),
                    None => report.push_str(&format!("  - {}\n", key)),
                }
            }
            report.push('\n');
        }
        if !self.config.missing_scan_paths.is_empty() {
            report.push_str("The following scan paths are missing:\n\n");
            for path in &self.config.missing_scan_paths {
                report.push_str(&format!("  - {}\n", display_path(path)));
            }
            report.push('\n');
        }
        report.push_str("Use R to search for them, C to remove them from the config, or I to ignore.\n");
        self.set_report_text(report, false);
        self.missing_report_mode = true;
    }

    pub(super) fn action_rescan_missing(&mut self) {
        self.config.check_addon_paths();
        let has_missing =
            !self.config.missing_addons.is_empty() || !self.config.missing_scan_paths.is_empty();
        if has_missing {
            self.open_missing_report();
        } else {
            self.message = "All addons and scan paths are present.".to_string();
        }
    }

    pub(super) fn action_profiles(&mut self) {
        let mut popup = ProfilesPopup::default();
        let active = self
            .config
            .active_profile
            .as_ref()
            .and_then(|name| self.config.profiles.keys().position(|n| n == name));
        popup.list_state.select(Some(active.unwrap_or(0)));
        self.profiles_popup = Some(popup);
    }

    pub(super) fn load_profile(&mut self, name: &str) {
        let item = self.current_item();
        self.message = match self.config.apply_profile(name) {
            Some(0) => format!("Loaded profile '{}'.", name),
            Some(gone) => format!("Loaded profile '{}' ({} of its addons no longer exist).", name, gone),
            None => format!("No profile named '{}'.", name),
        };
        self.config.check_addon_paths();
        self.reselect(item);
    }

    pub(super) fn action_launch_config(&mut self) {
        let settings = &self.config.settings;
        let roots: Vec<PathBuf> = self.config.folders.keys().map(PathBuf::from).collect();
        let mut iwads = crate::iwad::find_iwads(&roots);
        let current = settings.iwad.trim();
        if !current.is_empty() && !iwads.iter().any(|i| i.path == Path::new(current)) {
            iwads.insert(0, crate::iwad::Iwad::from_path(Path::new(current)));
        }
        self.launch_options = Some(LaunchOptionsEdit {
            backup: settings.clone(),
            focus: LaunchOptionsEdit::IWAD,
            button: 0,
            warp_cursor: settings.warp.chars().count(),
            pre_cursor: settings.pre_args.chars().count(),
            post_cursor: settings.post_args.chars().count(),
            iwads,
        });
    }

    pub(super) fn action_quit(&mut self) {
        self.running = false;
        self.message = "Exiting...".to_string();
    }

    pub(super) fn action_stop_game(&mut self) {
        if let Some(game) = &self.game {
            game.stop();
            self.message = "Stopping game...".to_string();
        } else {
            self.message = "No game is running.".to_string();
        }
    }

    /// Command menu for the current tab (the Scan Paths tab has its own folder menu).
    pub fn get_menu_commands(&self) -> Vec<(&'static str, &'static str, MenuAction)> {
        let mut commands = if self.current_tab == Tab::Console {
            vec![
                ("Launch", "R   ", MenuAction::LaunchDoom),
                ("Launch Options", "E   ", MenuAction::LaunchConfig),
                ("Toggle Autoscroll", "A   ", MenuAction::ToggleConsoleAutoscroll),
                ("Profiles", "O   ", MenuAction::Profiles),
            ]
        } else {
            vec![
                ("Toggle Selection", "Space", MenuAction::ToggleSelection),
                ("Expand Folder", "→   ", MenuAction::ExpandFolder),
                ("Collapse Folder", "←   ", MenuAction::CollapseFolder),
                ("Expand All", "+/= ", MenuAction::ExpandAll),
                ("Collapse All", "-   ", MenuAction::CollapseAll),
                ("Move Up", "W   ", MenuAction::MoveUp),
                ("Move Down", "S   ", MenuAction::MoveDown),
                ("Select All", "A   ", MenuAction::SelectAll),
                ("Deselect All", "D   ", MenuAction::DeselectAll),
                ("Delete", "Del ", MenuAction::Delete),
                ("Launch", "R   ", MenuAction::LaunchDoom),
                ("Add Addon/Folder", "P   ", MenuAction::AddAddon),
                ("Toggle Path Suggestions", "    ", MenuAction::ToggleSuggestions),
                ("Check Missing Files", "    ", MenuAction::RescanMissing),
                ("Launch Options", "E   ", MenuAction::LaunchConfig),
                ("Profiles", "O   ", MenuAction::Profiles),
            ]
        };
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
            ("Jump 10 Up / Down", "PageUp / PageDown"),
            ("First / Last", "Home / End (G / Shift+G)"),
            ("Toggle Selection", "Space"),
            ("Toggle Addon / Folder", "Enter"),
            ("Expand / Collapse Folder", "→ / ←"),
            ("Expand / Collapse All", "+ / -"),
            ("Move Up / Down", "W / S"),
            ("Filter Addons", "/ (Esc clears)"),
            ("Select All", "A"),
            ("Deselect All", "D"),
            ("Delete", "Delete"),
            ("Launch Game", "R"),
            ("Stop Game", "T"),
            ("Add Addon/Folder", "P"),
            ("Launch Options (IWAD, skill, args)", "E"),
            ("Profiles (save/load setups)", "O"),
            ("Toggle Menu", "M"),
            ("Toggle Help", "H"),
            ("Switch Tabs", "Tab / Shift+Tab"),
            ("Scan Paths: Add Folder", "P"),
            ("Scan Paths: Rescan", "R"),
            ("Scan Paths: Remove", "Delete (checked or current)"),
            ("Scan Paths: Folder Menu", "M"),
            ("Console: Scroll", "↑ ↓ / PageUp PageDown"),
            ("Console: Top / Bottom", "G / Shift+G"),
            ("Console: Autoscroll", "A"),
            ("Path Input: Suggestions", "Tab toggle, ↑↓ pick"),
            ("Text: Word / Line", "Ctrl+←→, Ctrl+W, Ctrl+U"),
            ("Quit", "Q / Ctrl+C"),
        ]
    }
}
