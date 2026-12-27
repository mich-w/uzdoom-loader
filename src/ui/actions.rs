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
            ("Clear Config…", "      ", FolderMenuAction::ClearConfig),
            ("Switch to Addons", "Shift+Tab", FolderMenuAction::SwitchToAddons),
            ("Quit", "Q     ", FolderMenuAction::Quit),
        ]
    }

    pub fn execute_folder_menu_action(&mut self, action: FolderMenuAction) {
        self.popup = None;
        match action {
            FolderMenuAction::AddFolder => self.enter_folder_add_mode(),
            FolderMenuAction::ClearConfig => self.popup = Some(Popup::ClearConfirm(CLEAR_CANCEL)),
            FolderMenuAction::RemoveFolder => self.remove_scan_paths(),
            FolderMenuAction::SelectAllFolders => {
                self.config.select_all_folders();
            }
            FolderMenuAction::DeselectAllFolders => {
                self.config.deselect_all_folders();
            }
            FolderMenuAction::RescanFolders => self.rescan_scan_paths(),
            FolderMenuAction::SwitchToAddons => self.switch_tab(Tab::Addons),
            FolderMenuAction::Quit => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
        }
    }

    pub fn toggle_menu(&mut self) {
        if matches!(self.popup, Some(Popup::Menu)) {
            self.popup = None;
        } else {
            self.popup = Some(Popup::Menu);
            self.menu_list_state.select(Some(0));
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
            MenuAction::PlaySave => self.action_play_selected_save(),
            MenuAction::Relaunch => self.action_relaunch(),
            MenuAction::Details => self.action_details(),
            MenuAction::Undo => self.action_undo(),
            MenuAction::OrderView => self.action_toggle_order_view(),
            MenuAction::AddAddon => self.action_add_addon(),
            MenuAction::AppSettings => self.action_app_settings(),
            MenuAction::RescanMissing => self.action_rescan_missing(),
            MenuAction::RescanFolders => self.rescan_scan_paths(),
            MenuAction::LaunchConfig => self.action_launch_config(),
            MenuAction::StopGame => self.action_stop_game(),
            MenuAction::Profiles => self.action_profiles(),
            MenuAction::ClearConfig => self.popup = Some(Popup::ClearConfirm(CLEAR_CANCEL)),
            MenuAction::Import => self.action_import(),
            MenuAction::History => self.action_history(),
            MenuAction::Saves => self.switch_tab(Tab::Saves),
            MenuAction::OpenEntry => self.action_open_entry(),
            MenuAction::ToggleConsoleAutoscroll => self.console_view.follow = !self.console_view.follow,
            MenuAction::Quit => self.action_quit(),
        }
    }

    pub(super) fn action_toggle_selection(&mut self) {
        match self.current_item() {
            Some(TreeItem::Folder { .. }) if self.is_filtering() => {
                let keys = self.listed_under_cursor_header();
                self.remember("toggle the listed addons");
                self.config.toggle_group(&keys);
            }
            Some(TreeItem::Folder { name, .. }) => {
                self.remember(format!("toggle folder {}", display_path(&name)));
                self.config.toggle_addons_in_folder(&name);
            }
            Some(TreeItem::File { name, .. }) => self.toggle_addon(&name),
            None => {}
        }
    }

    pub(super) fn toggle_addon(&mut self, key: &str) {
        self.remember(format!("toggle {}", self.config.addon_label(key)));
        self.config.toggle_addon(key);
        if self.config.order_view {
            self.message = format!("Disabled {} (Ctrl+Z undoes; F shows all addons)", self.config.addon_label(key));
        }
    }

    /// Switch between the folders with all addons and the load order view: the enabled ones, numbered.
    pub(super) fn action_toggle_order_view(&mut self) {
        let anchor = self.cursor_anchor();
        self.config.order_view = !self.config.order_view;
        self.select_item(0);
        self.reselect(anchor);
    }

    /// Addons listed right under the folder header at the cursor (with a filter: only the matching ones).
    fn listed_under_cursor_header(&self) -> Vec<String> {
        self.get_tree_items()
            .iter()
            .skip(self.selected_item + 1)
            .map_while(|i| match i {
                TreeItem::File { name, .. } => Some(name.clone()),
                TreeItem::Folder { .. } => None,
            })
            .collect()
    }

    pub(super) fn action_expand_folder(&mut self) {
        if self.refuse_fold_while_filtering() {
            return;
        }
        if let Some(TreeItem::Folder { name, .. }) = self.current_item() {
            self.config.set_folder_expanded(&name, true);
        }
    }

    /// Collapse the folder under the cursor, or the folder containing the addon under the cursor.
    pub(super) fn action_collapse_folder(&mut self) {
        if self.refuse_fold_while_filtering() {
            return;
        }
        let anchor = self.cursor_anchor();
        let folder = match anchor.as_ref().map(|a| &a.item) {
            Some(TreeItem::Folder { name, .. }) => Some(name.clone()),
            Some(TreeItem::File { name, .. }) => Some(self.config.addon_folder(name)),
            None => None,
        };
        if let Some(folder) = folder {
            self.config.set_folder_expanded(&folder, false);
            self.reselect(anchor);
        }
    }

    pub(super) fn action_expand_all(&mut self) {
        self.set_all_folders_expanded(true);
    }

    pub(super) fn action_collapse_all(&mut self) {
        self.set_all_folders_expanded(false);
    }

    /// Expand or collapse the folder header `name` under the cursor (Enter, click on the arrow, double-click).
    /// A folder can have several headers, which all follow, so the cursor's row may change.
    pub(super) fn action_toggle_folder(&mut self, name: &str, expanded: bool) {
        if !self.refuse_fold_while_filtering() {
            let anchor = self.cursor_anchor();
            self.config.set_folder_expanded(name, !expanded);
            self.reselect(anchor);
        }
    }

    /// While filtering every folder is shown expanded, and the load order view has none, so expanding or
    /// collapsing would change state the user can't see; it is refused.
    fn refuse_fold_while_filtering(&mut self) -> bool {
        if self.config.order_view {
            self.message = "The load order has no folders to expand or collapse. Press F to see them.".to_string();
            return true;
        }
        if self.is_filtering() {
            self.message = "Folders are shown expanded while filtering. Clear the filter (Esc) to expand or collapse them.".to_string();
        }
        self.is_filtering()
    }

    pub(super) fn set_all_folders_expanded(&mut self, expanded: bool) {
        if self.refuse_fold_while_filtering() {
            return;
        }
        let anchor = self.cursor_anchor();
        let folders: std::collections::BTreeSet<String> =
            self.config.addons.keys().map(|key| self.config.addon_folder(key)).collect();
        for folder in &folders {
            self.config.set_folder_expanded(folder, expanded);
        }
        self.reselect(anchor);
    }

    pub(super) fn action_move_up(&mut self) {
        self.action_move(-1);
    }

    pub(super) fn action_move_down(&mut self) {
        self.action_move(1);
    }

    /// Move the addon under the cursor one place in the load order, or the folder group under the cursor
    /// past the neighbouring group (works for collapsed folders too).
    fn action_move(&mut self, direction: isize) {
        if self.refuse_reorder_while_filtering() {
            return;
        }
        self.remember("change the load order");
        let items = self.get_tree_items();
        match items.get(self.selected_item) {
            Some(TreeItem::Folder { .. }) => {
                // Without a filter, the n-th folder header is the n-th run of `addon_order`.
                let run = items[..self.selected_item]
                    .iter()
                    .filter(|i| matches!(i, TreeItem::Folder { .. }))
                    .count();
                if let Some(new_run) = self.config.move_run(run, direction) {
                    self.select_run(new_run);
                }
            }
            Some(TreeItem::File { name, .. }) if self.config.order_view => {
                // Past the next listed addon, over the disabled ones in between.
                let neighbour = self.selected_item.checked_add_signed(direction).and_then(|i| items.get(i));
                if let Some(TreeItem::File { name: other, .. }) = neighbour {
                    let anchor = self.cursor_anchor();
                    if let Some(place) = self.config.addon_order.iter().position(|k| k == other) {
                        self.config.move_addon_to(name, place + usize::from(direction > 0));
                    }
                    self.reselect(anchor);
                }
            }
            Some(TreeItem::File { name, .. }) => {
                let anchor = self.cursor_anchor();
                if direction < 0 {
                    self.config.move_up(name);
                } else {
                    self.config.move_down(name);
                }
                self.reselect(anchor);
            }
            None => {}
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
        if enabled && self.config.order_view {
            self.message = "Everything in this list is enabled. Press F to see the other addons.".to_string();
            return;
        }
        self.remember(if enabled { "enable all" } else { "disable all" });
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
    pub(super) fn refuse_reorder_while_filtering(&mut self) -> bool {
        if self.is_filtering() {
            self.message = "Clear the filter (Esc) to change the load order.".to_string();
        }
        self.is_filtering()
    }

    pub(super) fn action_delete(&mut self) {
        match self.current_item() {
            // A whole mod folder: ask first.
            Some(TreeItem::Folder { name, .. }) if !self.is_filtering() && self.config.folders.contains_key(&name) => {
                return self.ask_to_remove(vec![name]);
            }
            Some(TreeItem::Folder { name, .. }) => self.remember(format!("delete {}", display_path(&name))),
            Some(TreeItem::File { label, .. }) => self.remember(format!("delete {}", label)),
            None => {}
        }
        self.message = match self.current_item() {
            Some(TreeItem::Folder { name, .. }) if self.is_filtering() => {
                // Only the matching addons listed under this header, never the ones the filter hides.
                let keys = self.listed_under_cursor_header();
                for key in &keys {
                    self.config.delete_addon(key);
                }
                self.sync_selection(&self.get_tree_items());
                format!("Deleted {} matching addon{} from {} (Ctrl+Z undoes)", keys.len(), plural_s(keys.len()), name)
            }
            Some(TreeItem::Folder { name, .. }) => {
                self.config.delete_folder(&name);
                format!("Deleted folder {} (Ctrl+Z undoes)", name)
            }
            Some(TreeItem::File { name, .. }) => {
                self.config.delete_addon(&name);
                format!("Deleted {} (Ctrl+Z undoes)", name)
            }
            None => return,
        };
    }

    pub(super) fn action_launch_doom(&mut self) {
        self.launch_or_warn();
    }

    pub(super) fn action_add_addon(&mut self) {
        self.enter_add_mode();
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
            report.push_str("The following mod folders are missing:\n\n");
            for path in &self.config.missing_scan_paths {
                report.push_str(&format!("  - {}\n", display_path(path)));
            }
            report.push('\n');
        }
        report.push_str("Use R to search for them, C to remove them from the config, or I to ignore.\n");
        self.set_report_text(report, false);
        self.popup = Some(Popup::MissingReport);
    }

    pub(super) fn action_rescan_missing(&mut self) {
        self.config.check_addon_paths();
        let has_missing =
            !self.config.missing_addons.is_empty() || !self.config.missing_scan_paths.is_empty();
        if has_missing {
            self.open_missing_report();
        } else {
            self.message = "All addons and mod folders are present.".to_string();
        }
    }

    /// Run the chosen clear-config option after saving a backup of the current config.
    pub(super) fn clear_config(&mut self, option: usize) {
        self.popup = None;
        if option == CLEAR_CANCEL {
            return;
        }
        let backup = Config::backup_path(&self.config_file, "before-clear");
        if let Err(e) = self.config.save(&backup) {
            self.message = format!("Not cleared: could not write the backup {}: {}", backup.display(), e);
            return;
        }
        let (addons, folders) = (self.config.addons.len(), self.config.folders.len());
        if option == 0 {
            self.config.clear_addons();
        } else {
            self.config.reset();
        }
        self.filter.clear();
        self.filter_cursor = None;
        self.select_item(0);
        self.scan_selected = 0;
        self.undo_steps.clear(); // the backup has it all, profiles included
        let saved = self.config.save(&self.config_file);
        let what = if option == 0 { "Cleared:" } else { "Reset the config:" };
        self.message = format!(
            "{} {} and {} removed. Backup: {}{}",
            what,
            count_of(addons, "addon"),
            count_of(folders, "mod folder"),
            display_path(&backup.to_string_lossy()),
            saved.err().map(|e| format!(" (saving failed: {})", e)).unwrap_or_default()
        );
        info!("{}", self.message);
    }

    pub(super) fn action_profiles(&mut self) {
        let mut popup = ProfilesPopup::default();
        let active = self
            .config
            .active_profile
            .as_ref()
            .and_then(|name| self.config.profiles.keys().position(|n| n == name));
        popup.list_state.select(Some(active.unwrap_or(0)));
        for launch in self.launches() {
            if let Some(profile) = launch.profile {
                popup.last_played.insert(profile, launch.started); // oldest first: the last one stays
            }
        }
        self.popup = Some(Popup::Profiles(popup));
    }

    /// Profiles, typing the name for a new one from the current setup.
    pub(super) fn action_new_profile(&mut self) {
        self.message.clear();
        self.action_profiles();
        if let Some(Popup::Profiles(popup)) = self.popup.as_mut() {
            popup.name_input = Some(NameInput { text: String::new(), cursor: 0, renaming: None });
        }
    }

    /// Launch exactly what the last launch did: its engine, launch options and addons.
    pub(super) fn action_relaunch(&mut self) {
        if self.game.is_some() {
            return self.run_uzdoom(); // says that it is running
        }
        let Some(last) = self.launches().pop() else {
            self.message = "Nothing was launched yet.".to_string();
            return;
        };
        let gone = last.addons.iter().filter(|a| !self.fake_launch && !Path::new(a).is_file()).count();
        if gone > 0 {
            self.message =
                format!("Not launched: {} addon{} of the last launch can't be found.", gone, plural_s(gone));
            return;
        }
        let setup = self.launch_setup(&last);
        match self.load_setup(&setup, "load the last launch") {
            Ok(different) => {
                if let Some(profile) = last.profile.filter(|p| self.config.profiles.contains_key(p)) {
                    self.config.active_profile = Some(profile);
                }
                self.run_uzdoom();
                if different {
                    self.stay_for_undo();
                }
            }
            Err(e) => self.message = format!("Not launched, can't use {}", e),
        }
    }

    /// A launch as an import; its engine is left out when that's the one in use anyway (e.g. detected).
    pub(super) fn launch_setup(&self, launch: &crate::history::Launch) -> crate::import::Imported {
        let mut setup = crate::history::to_imported(launch);
        if setup.executable.as_ref() == Some(&self.game_exec()) {
            setup.executable = None;
        }
        setup
    }

    /// Make `setup` the current one (undoable as `label`); the active profile stays if nothing changes.
    /// Fails, changing nothing, when one of its files can't be an addon. Returns whether anything is different now.
    fn load_setup(&mut self, setup: &crate::import::Imported, label: &str) -> Result<bool, String> {
        let anchor = self.cursor_anchor();
        let old = self.config.clone();
        let result = self.config.import_setup(setup);
        if !result.problems.is_empty() {
            return Err(result.problems.join(", "));
        }
        self.config.apply_profile_data(&result.profile);
        let changed = |c: &Config| (c.get_ordered_enabled(), c.settings.clone());
        if changed(&old) != changed(&self.config) {
            self.config.active_profile = None;
        }
        let different = changed(&old) != changed(&self.config) || old.addon_order != self.config.addon_order;
        self.push_undo(label.to_string(), old, true);
        self.config.check_addon_paths();
        self.reselect(anchor);
        Ok(different)
    }

    pub fn action_history(&mut self) {
        self.switch_tab(Tab::History);
    }

    /// Open the Import preview with `imported`; Esc there goes to `back`.
    pub(super) fn open_import_preview(&mut self, mut imported: crate::import::Imported, back: PreviewBack) {
        self.config.locate_imported_files(&mut imported);
        self.import_view = ScrollText::default();
        self.popup = Some(Popup::Import(ImportPopup {
            same_as: self.config.profile_like(&imported),
            imported: Some(imported),
            button: IMPORT_LOAD,
            back,
            ..ImportPopup::default()
        }));
    }

    /// The save inspector for the save selected on the Saves tab, once the addons are read.
    pub(super) fn open_save_inspector(&mut self) {
        self.read_for_selected_save(AfterReading::InspectSave);
    }

    /// Play the save selected on the Saves tab with the addons it needs; the inspector opens when some are missing.
    pub(super) fn action_play_selected_save(&mut self) {
        if self.game.is_some() || self.history_count() == 0 {
            return self.action_launch_doom(); // says that it is running
        }
        if self.history_lists.selected_save().is_none() {
            self.message = "No save matches the filter (Esc clears it).".to_string();
            return;
        }
        self.read_for_selected_save(AfterReading::PlaySave);
    }

    fn read_for_selected_save(&mut self, then: AfterReading) {
        let Some((_, launch)) = self.history_lists.selected_save() else {
            return;
        };
        let made_with = launch.map(|i| self.history_lists.launches[i].addons.iter().map(PathBuf::from).collect());
        self.after_reading(then, made_with.unwrap_or_default());
    }

    /// Open the inspector for the selected save, or start the game in the save (`play`) if its addons are all there.
    pub(super) fn inspect_save_now(&mut self, play: bool) {
        let Some((save, launch)) = self.history_lists.selected_save() else {
            return;
        };
        let launch = launch.map(|i| self.history_lists.launches[i].clone());
        match crate::savegame::read_save(&save.path) {
            Ok(game) => {
                let report = crate::savegame::inspect(game, &self.config, &[]);
                self.save_view = ScrollText::default();
                let mut popup = Box::new(SavePopup {
                    play: self.play_setup(&report, launch.as_ref()),
                    report,
                    launch,
                    found: Vec::new(),
                    search: None,
                    button: 0,
                    status: None,
                });
                if play && popup.play.is_some() {
                    return self.play_save(popup);
                }
                if play {
                    popup.status = Some("Can't be played yet: some of what it needs isn't among your addons.".to_string());
                }
                self.popup = Some(Popup::Save(popup));
            }
            Err(e) => self.message = format!("Can't read the save: {}", e),
        }
    }

    /// The configured IWAD, then the detected ones.
    fn known_iwads(&self) -> Vec<PathBuf> {
        let mut iwads: Vec<PathBuf> = Vec::new();
        if !self.config.settings.iwad.trim().is_empty() {
            iwads.push(PathBuf::from(self.config.settings.iwad.trim()));
        }
        let roots: Vec<PathBuf> = self.config.folders.keys().map(PathBuf::from).collect();
        iwads.extend(crate::iwad::find_iwads(&roots, self.engine_dir()).into_iter().map(|i| i.path));
        iwads
    }

    /// The setup to play a save with: the one of the launch it was made during if its addons are still
    /// there and unchanged, else the current one if the save loads with it, else the files the save needs if
    /// all were found.
    pub(super) fn play_setup(
        &self,
        report: &crate::savegame::SaveReport,
        launch: Option<&crate::history::Launch>,
    ) -> Option<crate::import::Imported> {
        if let Some(launch) = launch {
            let files: Vec<PathBuf> = launch.addons.iter().map(PathBuf::from).collect();
            if files.iter().all(|f| f.is_file())
                && crate::savegame::load_problems(&report.save, &files, Some(launch), &[]).is_empty()
            {
                return Some(self.launch_setup(launch));
            }
        }
        let needed = report.complete().then(|| crate::savegame::to_imported(report, &self.known_iwads()))?;
        let enabled: Vec<PathBuf> = self.config.get_ordered_enabled().into_iter().map(|(_, p)| p).collect();
        if crate::savegame::loads_with(report, &enabled) {
            // Keep the addons that don't matter to the save (sounds, textures) and the launch options.
            let mut setup = self.launch_setup(&crate::history::Launch {
                executable: self.game_exec(),
                settings: self.config.settings.clone(),
                addons: enabled.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
                ..Default::default()
            });
            setup.iwad = needed.iwad.or(setup.iwad);
            return Some(setup);
        }
        Some(needed)
    }

    /// "Play this save": make its setup the current one and start the game in it. When it can't start,
    /// the inspector stays open and says why.
    fn play_save(&mut self, mut popup: Box<SavePopup>) {
        let Some(setup) = popup.play.clone() else {
            self.popup = Some(Popup::Save(popup));
            return;
        };
        let save = popup.report.save.path.clone();
        if let Err(problem) = self.start_in_save(&save, &setup) {
            popup.status = Some(problem);
            self.popup = Some(Popup::Save(popup));
        }
    }

    /// Make `setup` the current one and start the game in `save`. An error: nothing was launched.
    fn start_in_save(&mut self, save: &Path, setup: &crate::import::Imported) -> Result<(), String> {
        if self.game.is_some() {
            return Err("The game is already running. Stop it first (T).".to_string());
        }
        if !save.is_file() {
            return Err("The save is gone.".to_string());
        }
        let before = self.config.get_ordered_enabled();
        let different = self.load_setup(setup, "load the save's setup").map_err(|e| format!("Not launched, can't use {}", e))?;
        self.start_game(Some(save));
        if self.game.is_some() && self.config.get_ordered_enabled() != before {
            self.message.push_str(". Your addons were switched to the save's (Ctrl+Z: back)");
        }
        if different {
            self.stay_for_undo();
        }
        Ok(())
    }

    /// Run a launch warning button.
    pub(super) fn launch_warning_button(&mut self, button: usize) {
        let Some(Popup::LaunchWarning(warning)) = self.popup.take() else {
            return;
        };
        match warning.buttons().get(button) {
            Some(LaunchWarningButton::Launch) => self.run_uzdoom(),
            Some(LaunchWarningButton::PlaySave) => {
                let started = warning.play.as_ref().map(|setup| self.start_in_save(&warning.save.path, setup));
                if let Some(Err(problem)) = started {
                    self.message = problem;
                }
            }
            Some(LaunchWarningButton::Inspect) => {
                self.switch_tab(Tab::Saves);
                if self.history_lists.select_save(&warning.save.path) {
                    self.open_save_inspector();
                } else {
                    self.message = "The save is gone.".to_string();
                }
            }
            _ => {}
        }
    }

    /// Run a save inspector button.
    pub(super) fn save_button(&mut self, button: SaveButton) {
        let Some(Popup::Save(mut popup)) = self.popup.take() else {
            return;
        };
        match button {
            SaveButton::Back => {} // to the Saves tab
            SaveButton::Play => self.play_save(popup),
            SaveButton::UseAddons => {
                let imported = crate::savegame::to_imported(&popup.report, &self.known_iwads());
                self.open_import_preview(imported, PreviewBack::Save(popup));
            }
            SaveButton::RestoreLaunch => match &popup.launch {
                Some(launch) => {
                    let imported = self.launch_setup(launch);
                    self.open_import_preview(imported, PreviewBack::Save(popup));
                }
                None => self.popup = Some(Popup::Save(popup)),
            },
            SaveButton::Search => {
                if popup.search.is_none() {
                    let roots = crate::savegame::search_roots(&self.config);
                    let wanted = popup.report.unresolved();
                    let names: Vec<String> = if popup.report.map_wad_missing() {
                        vec![popup.report.save.map_wad.trim().to_string()]
                    } else {
                        Vec::new()
                    };
                    let skip: std::collections::BTreeSet<PathBuf> =
                        self.config.addons.values().map(|a| PathBuf::from(&a.path)).collect();
                    let cancel = Arc::new(AtomicBool::new(false));
                    let (tx, rx) = mpsc::channel();
                    let (thread_roots, thread_cancel) = (roots.clone(), cancel.clone());
                    std::thread::spawn(move || {
                        let mut last = std::time::Instant::now();
                        let mut progress = |checked: usize, dir: &Path| {
                            if last.elapsed().as_millis() >= SAVE_SEARCH_PROGRESS_MS {
                                last = std::time::Instant::now();
                                let _ = tx.send(crate::savegame::SearchEvent::Progress(checked, dir.to_path_buf()));
                            }
                        };
                        let found =
                            crate::savegame::search_libraries(
                                &thread_roots,
                                &wanted,
                                &names,
                                &skip,
                                &thread_cancel,
                                &mut progress,
                            );
                        crate::savegame::read_scripts(&found, &Default::default()); // for the check that follows
                        let _ = tx.send(crate::savegame::SearchEvent::Done(found));
                    });
                    popup.status = None;
                    popup.search =
                        Some(SaveSearch { events: rx, cancel, roots, checked: 0, folder: PathBuf::new() });
                }
                self.popup = Some(Popup::Save(popup));
            }
        }
    }

    /// Follow a running save inspector search; when it's done, check the save again with what it found.
    pub fn check_save_search(&mut self) {
        let Some(Popup::Save(mut popup)) = self.popup.take_if(|p| matches!(p, Popup::Save(s) if s.search.is_some())) else {
            return;
        };
        let search = popup.search.as_mut().expect("checked above");
        let mut done = None;
        loop {
            match search.events.try_recv() {
                Ok(crate::savegame::SearchEvent::Progress(checked, folder)) => {
                    search.checked = checked;
                    search.folder = folder;
                }
                Ok(crate::savegame::SearchEvent::Done(found)) => done = Some(found),
                Err(_) => break,
            }
        }
        let Some(found) = done else {
            self.popup = Some(Popup::Save(popup));
            return;
        };
        let cancelled = search.cancel.load(Ordering::SeqCst);
        popup.search = None;
        let before = popup.report.unresolved().len();
        let map_was_missing = popup.report.map_wad_missing();
        for file in &found {
            if !popup.found.contains(file) {
                popup.found.push(file.clone());
            }
        }
        popup.report = crate::savegame::inspect(popup.report.save.clone(), &self.config, &popup.found);
        popup.play = self.play_setup(&popup.report, popup.launch.as_ref());
        let after = popup.report.unresolved().len();
        let map_found = if map_was_missing && !popup.report.map_wad_missing() { ", and the Map WAD" } else { "" };
        popup.status = Some(match (cancelled, found.len()) {
            (true, _) => "Search stopped.".to_string(),
            (false, 0) => "Nothing found with the missing modules.".to_string(),
            (false, n) => format!(
                "Found {}: {} of {} unresolved modules now matched{}. Use these addons adds them.",
                count_of(n, "file"),
                before - after,
                before,
                map_found
            ),
        });
        popup.button = 0;
        self.popup = Some(Popup::Save(popup));
    }

    pub(super) fn action_import(&mut self) {
        self.open_import(None);
    }

    /// Open the Import popup. With `source` (from `--import`) it is read right away; otherwise the input
    /// starts with the last game's log, so Enter imports the setup of the last session.
    pub fn open_import(&mut self, source: Option<&str>) {
        let input = source
            .map(str::to_string)
            .unwrap_or_else(|| display_path(&crate::log::game_log_path().to_string_lossy()));
        self.import_view = ScrollText::default();
        self.popup = Some(Popup::Import(ImportPopup {
            input_cursor: input.chars().count(),
            input,
            button: IMPORT_LOAD,
            ..ImportPopup::default()
        }));
        if source.is_some() {
            self.read_import();
        }
    }

    /// Read the typed source; on success the popup shows the preview.
    pub(super) fn read_import(&mut self) {
        let Some(Popup::Import(popup)) = self.popup.as_ref() else {
            return;
        };
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut parsed = crate::import::parse_source(&popup.input, &cwd);
        if let Ok(imported) = parsed.as_mut() {
            self.config.locate_imported_files(imported);
        }
        let same_as = parsed.as_ref().ok().and_then(|imported| self.config.profile_like(imported));
        let Some(Popup::Import(popup)) = self.popup.as_mut() else {
            return;
        };
        match parsed {
            Ok(imported) => {
                popup.same_as = same_as;
                popup.error = None;
                popup.imported = Some(imported);
                self.import_view = ScrollText::default();
            }
            Err(e) => popup.error = Some(e),
        }
    }

    /// What an import would do, line by line, for the preview.
    pub(super) fn import_preview(&self, imported: &crate::import::Imported) -> String {
        let mut lines = vec![format!("Read from a {}.", imported.source), String::new()];
        let unchanged = "(unchanged)".to_string();
        let show = |v: &Option<String>| match v {
            Some(v) if v.is_empty() => "(none)".to_string(),
            Some(v) => v.clone(),
            None => unchanged.clone(),
        };
        let exec = match &imported.executable {
            Some(e) => format!("{} ({})", e, crate::engine::engine_label(e)),
            None => unchanged.clone(),
        };
        lines.push(format!("Executable: {}", exec));
        let iwad = match imported.iwad.as_deref() {
            Some("") => "(engine default)".to_string(),
            Some(i) => format!("{} - {}", crate::iwad::Iwad::from_path(Path::new(i)).title, display_path(i)),
            None => unchanged.clone(),
        };
        lines.push(format!("IWAD: {}", iwad));
        let skill = match imported.skill {
            Some(Some(s)) => s.to_string(),
            Some(None) => "(engine default)".to_string(),
            None => unchanged.clone(),
        };
        lines.push(format!("Skill: {}   Warp: {}", skill, show(&imported.warp)));
        lines.push(format!("Pre args: {}", show(&imported.pre_args)));
        lines.push(format!("Post args: {}", show(&imported.post_args)));
        lines.push(String::new());
        lines.push(format!("Addons in load order ({}), all others disabled:", imported.files.len()));
        for file in &imported.files {
            let path = crate::config::Config::resolve_addon_path(file);
            let label = display_path(&path.to_string_lossy());
            let label = match imported.located.iter().find(|l| &l.path == file) {
                Some(l) if l.matches > 1 => format!("{} (for '{}', 1 of {} matches)", label, l.given, l.matches),
                Some(l) => format!("{} (for '{}')", label, l.given),
                None => label,
            };
            let line = if self.config.key_for_path(&path.to_string_lossy()).is_some() {
                format!("  ✓ {}", label)
            } else if let Some(problem) = crate::config::Config::addon_file_problem(file) {
                format!("  ✗ {} ({}, skipped)", label, problem)
            } else {
                format!("  + {} (new, will be added)", label)
            };
            lines.push(line);
        }
        if imported.files.is_empty() {
            lines.push("  (none)".to_string());
        }
        if let Some(base) = &imported.base_dir {
            lines.push(String::new());
            lines.push(format!(
                "Relative paths are read from {}, then looked up among the addons and in the mod folders.",
                display_path(&base.to_string_lossy())
            ));
        }
        lines.join("\n")
    }

    /// Run an Import preview button (`IMPORT_BUTTONS`).
    pub(super) fn confirm_import(&mut self, button: usize) {
        let Some(Popup::Import(popup)) = self.popup.as_mut() else {
            return;
        };
        let Some(imported) = popup.imported.clone() else {
            return;
        };
        if button == IMPORT_CANCEL {
            self.popup = None;
            return;
        }
        let name = popup.name.trim().to_string();
        let same_as = popup.same_as.clone();
        if button == IMPORT_SAVE && name.is_empty() {
            popup.error = Some("Type a name for the profile.".to_string());
            return;
        }
        self.popup = None;
        if button != IMPORT_SAVE {
            if self.on_history_tab() {
                self.switch_tab(Tab::Addons); // shows what was loaded
            }
            self.remember_setup("import a setup");
        }
        let anchor = self.cursor_anchor();
        let result = self.config.import_setup(&imported);
        let count = result.profile.enabled.len();
        let mut message = match button {
            IMPORT_SAVE => {
                self.config.profiles.insert(name.clone(), result.profile);
                format!("Saved profile '{}' with {} (load it with O)", name, count_of(count, "addon"))
            }
            _ if !name.is_empty() => {
                self.config.profiles.insert(name.clone(), result.profile);
                self.config.apply_profile(&name);
                format!("Loaded {} and saved them as profile '{}'", count_of(count, "addon"), name)
            }
            _ => {
                self.config.apply_profile_data(&result.profile);
                self.config.active_profile = same_as;
                match &self.config.active_profile {
                    Some(name) => format!("Loaded profile '{}' with {}", name, count_of(count, "addon")),
                    None => format!("Loaded {} (N saves the setup as a profile)", count_of(count, "addon")),
                }
            }
        };
        if !result.added.is_empty() {
            message.push_str(&format!("; {} added", count_of(result.added.len(), "new file")));
        }
        if !result.problems.is_empty() {
            message.push_str(&format!("; skipped {}", result.problems.join(", ")));
        }
        if !result.disabled.is_empty() {
            message.push_str(&format!(
                "; found at a new path and disabled until you check them: {}",
                result.disabled.join(", ")
            ));
        }
        self.message = message;
        self.config.check_addon_paths();
        self.reselect(anchor);
    }

    pub(super) fn load_profile(&mut self, name: &str) {
        self.remember_setup(format!("load profile '{}'", name));
        let anchor = self.cursor_anchor();
        self.message = match self.config.apply_profile(name) {
            Some(0) => format!("Loaded profile '{}'.", name),
            Some(gone) => format!("Loaded profile '{}' ({} of its addons no longer exist).", name, gone),
            None => format!("No profile named '{}'.", name),
        };
        self.config.check_addon_paths();
        self.reselect(anchor);
    }

    pub(super) fn action_launch_config(&mut self) {
        let settings = &self.config.settings;
        let roots: Vec<PathBuf> = self.config.folders.keys().map(PathBuf::from).collect();
        let iwads = crate::iwad::find_iwads(&roots, self.engine_dir());
        let current = settings.iwad.trim().to_string();
        let (iwad_choice, custom_iwad) = match iwads.iter().position(|i| i.path == Path::new(&current)) {
            _ if current.is_empty() => (0, String::new()),
            Some(i) => (i + 1, String::new()),
            None => (iwads.len() + 1, current),
        };
        // uzdoom and gzdoom in PATH are always offered (marked if missing), then every other installed
        // engine (native, Flatpak, Snap); anything else configured is Custom.
        let detected = crate::engine::detect_engines();
        let mut engines: Vec<crate::engine::Engine> = ["uzdoom", "gzdoom"]
            .iter()
            .map(|name| {
                detected.iter().find(|e| e.exec == *name).cloned().unwrap_or(crate::engine::Engine {
                    exec: name.to_string(),
                    sandbox: crate::engine::Sandbox::None,
                    path: None,
                })
            })
            .collect();
        engines.extend(detected.into_iter().filter(|e| e.exec != "uzdoom" && e.exec != "gzdoom"));
        let configured = settings.executable.trim().to_string();
        let listed = crate::engine::listed(&engines, &configured);
        let (exec_choice, custom_exec) = match listed {
            _ if configured.is_empty() => (0, String::new()),
            Some(i) => (i + 1, String::new()),
            None => (engines.len() + 1, configured),
        };
        self.popup = Some(Popup::LaunchOptions(LaunchOptionsEdit {
            backup: settings.clone(),
            focus: LaunchOptionsEdit::EXEC,
            engines,
            exec_choice,
            custom_cursor: custom_exec.chars().count(),
            custom_exec,
            auto_exec: self.default_exec.clone(),
            button: 0,
            warp_cursor: settings.warp.chars().count(),
            pre_cursor: settings.pre_args.chars().count(),
            post_cursor: settings.post_args.chars().count(),
            iwads,
            iwad_choice,
            iwad_cursor: custom_iwad.chars().count(),
            custom_iwad,
        }));
    }

    pub(super) fn action_quit(&mut self) {
        // Quitting (Ctrl+C) from Launch Options discards the unconfirmed edits, like Esc.
        self.close_launch_config(false);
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
        // On the Saves tab R plays the selected save.
        let play_save = self.current_tab == Tab::Saves && self.history_lists.selected_save().is_some();
        let mut commands = if play_save { vec![("Play This Save", "R   ", MenuAction::PlaySave)] } else { Vec::new() };
        commands.extend([
            if play_save {
                ("Play Current Setup", "    ", MenuAction::LaunchDoom)
            } else {
                ("Play", "R   ", MenuAction::LaunchDoom)
            },
            ("Repeat Last Launch", "Shift+R", MenuAction::Relaunch),
            ("Launch Options", "E   ", MenuAction::LaunchConfig),
        ]);
        if self.game.is_some() {
            commands.push(("Stop Game", "T   ", MenuAction::StopGame));
        }
        match self.current_tab {
            Tab::Console => commands.push(("Toggle Autoscroll", "A   ", MenuAction::ToggleConsoleAutoscroll)),
            Tab::History => commands.push(("Restore Setup…", "Enter", MenuAction::OpenEntry)),
            Tab::Saves => commands.push(("What the Save Needs…", "Enter", MenuAction::OpenEntry)),
            Tab::Addons | Tab::ScanPaths => commands.extend([
                ("Enable / Disable", "Space", MenuAction::ToggleSelection),
                ("Move Up", "W   ", MenuAction::MoveUp),
                ("Move Down", "S   ", MenuAction::MoveDown),
                ("Expand Folder", "→   ", MenuAction::ExpandFolder),
                ("Collapse Folder", "←   ", MenuAction::CollapseFolder),
                ("Details", "V   ", MenuAction::Details),
                ("Delete", "Del ", MenuAction::Delete),
                ("Enable All", "A   ", MenuAction::SelectAll),
                ("Disable All", "D   ", MenuAction::DeselectAll),
                ("Expand All", "+/= ", MenuAction::ExpandAll),
                ("Collapse All", "-   ", MenuAction::CollapseAll),
                (if self.config.order_view { "Show Folders" } else { "Show Load Order" }, "F   ", MenuAction::OrderView),
                ("Undo", "Ctrl+Z", MenuAction::Undo),
            ]),
        }
        commands.extend([
            ("Profiles", "O   ", MenuAction::Profiles),
            ("Launch History", "3 / L", MenuAction::History),
            ("Saves", "4   ", MenuAction::Saves),
        ]);
        if matches!(self.current_tab, Tab::Addons | Tab::ScanPaths) {
            commands.extend([
                ("Import Command or Log…", "I   ", MenuAction::Import),
                ("Add Addon/Folder", "P   ", MenuAction::AddAddon),
                ("Rescan Mod Folders", "    ", MenuAction::RescanFolders),
                ("Check Missing Files", "    ", MenuAction::RescanMissing),
                ("Clear Config…", "    ", MenuAction::ClearConfig),
            ]);
        }
        commands.push(("App Settings…", ",   ", MenuAction::AppSettings));
        commands.push(("Quit", "Q   ", MenuAction::Quit));
        commands
    }

    /// All keys as (group, [(what it does, key)]), the ones to start with first.
    pub fn help_groups() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
        vec![
            (
                "Basics",
                vec![
                    ("Move the Cursor", "↑ / ↓ (K / J)"),
                    ("Enable / Disable an Addon or Folder", "Space"),
                    ("Play (Launch the Game)", "R"),
                    ("Add a Mod Folder or File", "P"),
                    ("Undo", "Ctrl+Z"),
                    ("Switch Tabs", "1 - 5, Tab / Shift+Tab"),
                    ("Menu / Help", "M / H"),
                    ("App Settings", ","),
                    ("Quit", "Q / Ctrl+C"),
                ],
            ),
            (
                "Mouse",
                vec![
                    ("Enable / Disable", "click the box"),
                    ("Expand / Collapse a Folder", "click the arrow"),
                    ("Change the Load Order", "drag a folder or addon"),
                    ("Any Key Shown Like [R]", "click it"),
                ],
            ),
            (
                "Load order",
                vec![
                    ("Move an Addon or Folder Up / Down", "W / S"),
                    ("Enabled Addons in Load Order / Folders", "F"),
                    ("Later Addons Override Earlier Ones", ""),
                ],
            ),
            (
                "Addon list",
                vec![
                    ("Enable / Disable All", "A / D"),
                    ("Expand / Collapse a Folder", "→ / ← or Enter"),
                    ("Expand / Collapse All", "+ / -"),
                    ("Filter by Name", "/ (Esc clears)"),
                    ("Details (Maps, Scripts, Size)", "V (Shift+V: scroll it)"),
                    ("Delete from the List", "Delete"),
                    ("Jump 10 Up / Down", "PageUp / PageDown"),
                    ("First / Last", "Home / End"),
                ],
            ),
            (
                "Launching",
                vec![
                    ("Launch Options (Engine, IWAD, Skill)", "E"),
                    ("Repeat the Last Launch", "Shift+R"),
                    ("Stop the Game", "T"),
                    ("Profiles (Save / Load Setups)", "O"),
                    ("Save the Setup as a Profile", "N"),
                ],
            ),
            (
                "Saves",
                vec![
                    ("Launch History, Restore a Launch", "3 / L, Enter"),
                    ("Play the Selected Save", "4, R"),
                    ("What a Save Needs", "4, Enter"),
                    ("Filter by Name, Level, Date, Addon", "/ (Esc clears)"),
                    ("Import a Command, Script or Game Log", "I"),
                ],
            ),
            (
                "Mod Folders",
                vec![
                    ("Add a Folder", "P"),
                    ("Look for New Files", "R"),
                    ("Remove the Checked or Current One", "Delete"),
                    ("Folder Menu", "M"),
                ],
            ),
            (
                "Console",
                vec![
                    ("Scroll", "↑ ↓ PageUp PageDown"),
                    ("Top / Bottom", "G / Shift+G"),
                    ("Follow New Output", "A"),
                ],
            ),
            (
                "Typing",
                vec![("Path Suggestions", "↑ ↓ pick, Tab hides"), ("Word / Line", "Ctrl+← →, Ctrl+W / U")],
            ),
        ]
    }

    pub fn get_help_items() -> Vec<(&'static str, &'static str)> {
        Self::help_groups().into_iter().flat_map(|(_, rows)| rows).collect()
    }
}
