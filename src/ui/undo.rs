//! Undo (`Ctrl+Z`) for changes to the setup: addons, load order, scan paths and launch options.

use super::*;

/// The config as it was before a change.
pub(super) struct UndoStep {
    /// What the change did, e.g. `delete foo.pk3`.
    label: String,
    before: Config,
    /// The change replaced the whole setup (a profile, an import, ...): addons it added get disabled.
    whole_setup: bool,
}

impl App {
    /// Keep the current config so the change about to be made can be undone.
    pub(super) fn remember(&mut self, label: impl Into<String>) {
        self.push_undo(label.into(), self.config.clone(), false);
    }

    /// `remember` before loading another setup.
    pub(super) fn remember_setup(&mut self, label: impl Into<String>) {
        self.push_undo(label.into(), self.config.clone(), true);
    }

    pub(super) fn push_undo(&mut self, label: String, before: Config, whole_setup: bool) {
        if self.undo_steps.len() == UNDO_MAX_STEPS {
            self.undo_steps.remove(0);
        }
        self.undo_steps.push(UndoStep { label, before, whole_setup });
    }

    /// Undo the last change that had an effect. Profiles are left alone, and so are addons and scan
    /// paths added since: they stay, after the restored ones.
    pub(super) fn action_undo(&mut self) {
        while let Some(step) = self.undo_steps.pop() {
            let anchor = self.cursor_anchor();
            if self.restore(&step) {
                self.config.check_addon_paths();
                self.reselect(anchor);
                self.sync_selection(&self.get_tree_items());
                self.scan_selected = self.scan_selected.min(self.config.folders.len().saturating_sub(1));
                self.message = format!("Undone: {}", step.label);
                return;
            }
        }
        self.message = "Nothing to undo.".to_string();
    }

    /// Put back what `step` changed; `false` if that is how it already is.
    fn restore(&mut self, step: &UndoStep) -> bool {
        let before = &step.before;
        let current = &mut self.config;
        let state = |c: &Config| {
            let enabled: Vec<(String, bool)> = c.addons.iter().map(|(k, a)| (k.clone(), a.enabled)).collect();
            let folders: Vec<String> = c.folders.keys().cloned().collect();
            (enabled, c.addon_order.clone(), folders, c.excluded_paths.clone(), c.settings.clone())
        };
        let old = state(current);

        for (key, addon) in &before.addons {
            // A rescan may have found the file at a new path since.
            current.addons.entry(key.clone()).or_insert_with(|| addon.clone()).enabled = addon.enabled;
        }
        let added: Vec<String> =
            current.addon_order.iter().filter(|k| !before.addons.contains_key(*k)).cloned().collect();
        if step.whole_setup {
            for key in &added {
                if let Some(addon) = current.addons.get_mut(key) {
                    addon.enabled = false;
                }
            }
        }
        current.addon_order = before.addon_order.iter().cloned().chain(added).collect();
        for (path, folder) in &before.folders {
            current.folders.entry(path.clone()).or_insert_with(|| folder.clone());
        }
        current.excluded_paths = before.excluded_paths.clone();
        let show_suggestions = current.settings.show_suggestions;
        current.settings = crate::config::Settings { show_suggestions, ..before.settings.clone() };
        if state(current) == old {
            return false;
        }
        current.active_profile = before.active_profile.clone().filter(|name| current.profiles.contains_key(name));
        true
    }
}
