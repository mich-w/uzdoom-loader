//! The History and Saves tabs: past launches and the savegames found, each a list with the details of the
//! selected row below it.

use super::*;
use crate::savegame::SaveSummary;

/// What the two tabs list, read when one of them is opened (`App::refresh_history`).
#[derive(Debug, Default)]
pub(super) struct HistoryLists {
    /// Oldest first; listed newest first.
    pub(super) launches: Vec<crate::history::Launch>,
    /// The rows of the History tab: launches in a row with the same setup (`history::setup_groups`).
    groups: Vec<Vec<usize>>,
    /// Newest first.
    pub(super) saves: Vec<crate::history::Save>,
    /// What is listed of `groups` and of `saves`: all, or what matches the filter.
    group_rows: Vec<usize>,
    save_rows: Vec<usize>,
    /// Filters of the History and the Saves tab; empty = all are listed.
    launch_filter: String,
    save_filter: String,
    /// The launch each save was written during (index into `launches`).
    save_launch: Vec<Option<usize>>,
    /// Name, level and time of the saves that could be read, with the file's last change when it was read.
    summaries: std::collections::HashMap<PathBuf, (u64, SaveSummary)>,
    launch_state: ListState,
    pub(super) save_state: ListState,
    read_at: Option<Instant>,
    /// The game ended since: read them again.
    pub(super) outdated: bool,
}

impl HistoryLists {
    /// The launches of the selected row (indexes into `launches`), newest first.
    fn selected_group(&self) -> Option<&Vec<usize>> {
        self.groups.get(*self.group_rows.get(self.launch_state.selected()?)?)
    }

    /// The newest launch of the selected row.
    fn selected_launch(&self) -> Option<usize> {
        self.selected_group().map(|group| group[0])
    }

    /// The selected save and the launch it was written during.
    pub(super) fn selected_save(&self) -> Option<(&crate::history::Save, Option<usize>)> {
        let row = *self.save_rows.get(self.save_state.selected()?)?;
        Some((self.saves.get(row)?, self.save_launch.get(row).copied().flatten()))
    }

    /// Select the save at `path`, showing all saves if the filter hides it; `false` if it isn't there any more.
    pub(super) fn select_save(&mut self, path: &Path) -> bool {
        let Some(index) = self.saves.iter().position(|s| s.path == path) else {
            return false;
        };
        if !self.save_rows.contains(&index) {
            self.save_filter.clear();
            self.fill_rows();
        }
        self.save_state.select(self.save_rows.iter().position(|&i| i == index));
        true
    }

    /// Everything the filter looks at: what the row shows, and the names of the addons.
    fn launch_text(&self, index: usize) -> String {
        let launch = &self.launches[index];
        let iwad = launch.settings.iwad.trim();
        let mut text = vec![
            crate::history::format_time(launch.started),
            launch.profile.clone().unwrap_or_default(),
            if iwad.is_empty() { String::new() } else { crate::iwad::Iwad::short_name(Path::new(iwad)) },
            if launch.failed() { "failed".to_string() } else { String::new() },
        ];
        text.extend(launch.addons.iter().map(|a| file_label(Path::new(a))));
        text.join(" ").to_lowercase()
    }

    fn save_text(&self, index: usize) -> String {
        let save = &self.saves[index];
        let SaveSummary { title, level, .. } = self.summary(save).cloned().unwrap_or_default();
        let game = save.path.parent().map(file_label).unwrap_or_default();
        let time = crate::history::format_time(save.modified);
        let addons = self.save_launch[index].map(|i| self.launch_text(i)).unwrap_or_default();
        [time, title, level, file_label(&save.path), game, addons].join(" ").to_lowercase()
    }

    /// Work out the rows: all, or the ones with every word of the filter.
    fn fill_rows(&mut self) {
        let words = |filter: &str| filter.to_lowercase().split_whitespace().map(str::to_string).collect::<Vec<_>>();
        let (launch_words, save_words) = (words(&self.launch_filter), words(&self.save_filter));
        let matches = |text: String, words: &[String]| words.iter().all(|w| text.contains(w.as_str()));
        let group_matches =
            |g: &usize| launch_words.is_empty() || self.groups[*g].iter().any(|&i| matches(self.launch_text(i), &launch_words));
        let group_rows = (0..self.groups.len()).filter(group_matches).collect();
        let save_matches = |s: &usize| save_words.is_empty() || matches(self.save_text(*s), &save_words);
        let save_rows = (0..self.saves.len()).filter(save_matches).collect();
        (self.group_rows, self.save_rows) = (group_rows, save_rows);
    }

    fn summary(&self, save: &crate::history::Save) -> Option<&SaveSummary> {
        self.summaries.get(&save.path).map(|(_, summary)| summary)
    }

    /// Read the summaries of new and changed saves. One that can't be read (the game may be writing it) is
    /// tried again next time.
    fn read_summaries(&mut self, saves: &[crate::history::Save]) {
        let mut known = std::mem::take(&mut self.summaries);
        for save in saves {
            let summary = match known.remove(&save.path) {
                Some((modified, summary)) if modified == save.modified => Some(summary),
                _ => crate::savegame::read_summary(&save.path).ok(),
            };
            if let Some(summary) = summary {
                self.summaries.insert(save.path.clone(), (save.modified, summary));
            }
        }
    }

    /// The saves written during the launch at `index`.
    fn saves_of(&self, index: usize) -> Vec<&crate::history::Save> {
        let of_launch = self.saves.iter().zip(&self.save_launch).filter(|(_, launch)| **launch == Some(index));
        of_launch.map(|(save, _)| save).collect()
    }

    /// Replace the lists. The selection stays on the same launch and save, or on the newest one if it was there.
    fn update(&mut self, launches: Vec<crate::history::Launch>, saves: Vec<crate::history::Save>) {
        let older = |state: &ListState| state.selected().is_some_and(|row| row > 0);
        let launch = self.selected_launch().filter(|_| older(&self.launch_state)).map(|i| self.launches[i].started);
        let save = self.selected_save().filter(|_| older(&self.save_state)).map(|(s, _)| s.path.clone());
        self.save_launch = saves.iter().map(|s| crate::history::launch_for_save(&launches, s.modified)).collect();
        self.read_summaries(&saves);
        self.groups = crate::history::setup_groups(&launches);
        self.launches = launches;
        self.saves = saves;
        self.fill_rows();
        self.select_rows(launch, save);
        self.read_at = Some(Instant::now());
        self.outdated = false;
    }

    /// Select the rows of the launch started at `launch` and of the save at `save`, where listed, else the newest.
    fn select_rows(&mut self, launch: Option<u64>, save: Option<PathBuf>) {
        let has = |g: &usize, started: u64| self.groups[*g].iter().any(|&i| self.launches[i].started == started);
        let launch_row = launch.and_then(|started| self.group_rows.iter().position(|g| has(g, started)));
        let save_row = save.and_then(|path| self.save_rows.iter().position(|&s| self.saves[s].path == path));
        self.launch_state.select((!self.group_rows.is_empty()).then(|| launch_row.unwrap_or(0)));
        self.save_state.select((!self.save_rows.is_empty()).then(|| save_row.unwrap_or(0)));
    }
}

fn file_label(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
}

impl App {
    /// The filter of the current tab.
    pub(super) fn history_filter(&self) -> &String {
        if self.current_tab == Tab::Saves { &self.history_lists.save_filter } else { &self.history_lists.launch_filter }
    }

    /// Filter the current tab's list and select the first match; without a filter, stay on the selected entry.
    pub(super) fn set_history_filter(&mut self, filter: String) {
        let saves_tab = self.current_tab == Tab::Saves;
        let lists = &mut self.history_lists;
        let launch = lists.selected_launch().map(|i| lists.launches[i].started);
        let save = lists.selected_save().map(|(s, _)| s.path.clone());
        let filtering = !filter.trim().is_empty();
        if saves_tab {
            lists.save_filter = filter;
        } else {
            lists.launch_filter = filter;
        }
        lists.fill_rows();
        // The other tab's list didn't change.
        lists.select_rows(launch.filter(|_| saves_tab || !filtering), save.filter(|_| !saves_tab || !filtering));
    }

    pub(super) fn on_history_tab(&self) -> bool {
        matches!(self.current_tab, Tab::History | Tab::Saves)
    }

    /// Show `tab`; the History and Saves tabs are read anew.
    pub(super) fn switch_tab(&mut self, tab: Tab) {
        self.current_tab = tab;
        self.filter_cursor = None;
        if self.on_history_tab() {
            self.refresh_history();
        }
    }

    pub(super) fn refresh_history(&mut self) {
        let launches = self.launches();
        let saves = crate::history::find_saves(&self.all_save_dirs(&launches));
        self.history_lists.update(launches, saves);
    }

    /// While the game runs, list the saves it writes, and once more when it ended.
    pub fn check_history(&mut self) {
        let due = |at: Instant| at.elapsed() >= Duration::from_millis(HISTORY_REFRESH_MS);
        // The save being checked must stay selected.
        let outdated = self.history_lists.outdated || self.game.is_some() && self.history_lists.read_at.is_none_or(due);
        if outdated && !self.is_checking() && self.on_history_tab() {
            self.refresh_history();
        }
    }

    /// Launches or saves listed on the current tab.
    pub(super) fn history_count(&self) -> usize {
        if self.current_tab == Tab::Saves { self.history_lists.saves.len() } else { self.history_lists.launches.len() }
    }

    /// Number of rows and selection of the list on the current tab (History or Saves).
    pub(super) fn history_list(&mut self) -> (usize, &mut ListState) {
        let lists = &mut self.history_lists;
        if self.current_tab == Tab::Saves {
            (lists.save_rows.len(), &mut lists.save_state)
        } else {
            (lists.group_rows.len(), &mut lists.launch_state)
        }
    }

    /// History and Saves tabs: `Enter` restores a launch or inspects a save, which `r` plays.
    pub(super) fn handle_history_key(&mut self, key: KeyCode) {
        if key == KeyCode::Char('r') && self.current_tab == Tab::Saves {
            return self.action_play_selected_save();
        }
        let row = self.history_list().1.selected().unwrap_or(0);
        let row = match key {
            KeyCode::Enter => return self.action_open_entry(),
            KeyCode::Char('/') => return self.filter_cursor = Some(self.history_filter().chars().count()),
            KeyCode::Esc if !self.history_filter().is_empty() => return self.set_history_filter(String::new()),
            KeyCode::Up | KeyCode::Char('k') => row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => row + 1,
            KeyCode::PageUp => row.saturating_sub(PAGE_JUMP_ITEMS),
            KeyCode::PageDown => row + PAGE_JUMP_ITEMS,
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => usize::MAX,
            _ => return self.handle_common_keys(key),
        };
        let (count, state) = self.history_list();
        if count > 0 {
            state.select(Some(row.min(count - 1)));
        }
    }

    /// Restore the selected launch (Import preview), or inspect the selected save.
    pub(super) fn action_open_entry(&mut self) {
        if self.current_tab == Tab::Saves {
            self.open_save_inspector();
        } else if let Some(index) = self.history_lists.selected_launch() {
            let imported = self.launch_setup(&self.history_lists.launches[index]);
            self.open_import_preview(imported, PreviewBack::Tab);
        }
    }

    /// What restoring `launch` would change now.
    fn changes_to_now(&self, launch: &crate::history::Launch) -> crate::history::SetupChanges {
        let enabled: Vec<String> =
            self.config.get_ordered_enabled().iter().map(|(_, p)| p.to_string_lossy().into_owned()).collect();
        launch.changes_to(&self.game_exec(), &self.config.settings, &enabled)
    }

    /// History rows (launches in a row with the same setup, newest first) and the details of the selected one.
    fn history_launch_rows(&self) -> (Vec<String>, Option<String>) {
        let lists = &self.history_lists;
        let launches = &lists.launches;
        let iwad_title = |iwad: &str| match iwad.trim() {
            "" => "default IWAD".to_string(),
            i => crate::iwad::Iwad::short_name(Path::new(i)),
        };
        let times = |i: usize| {
            let end = match launches[i].ended {
                Some(end) => crate::history::format_end(launches[i].started, end),
                None if i + 1 == launches.len() && self.game.is_some() => "running".to_string(),
                None => "?".to_string(),
            };
            format!("{} - {}", crate::history::format_time(launches[i].started), end)
        };
        // Columns: the newest launch, how many, time played, failed ones, addons, compared to now, IWAD, saves,
        // profile.
        let same_iwad = lists.groups.len() > 1 && launches.iter().all(|l| l.settings.iwad == launches[0].settings.iwad);
        let columns: Vec<[String; 9]> = lists
            .group_rows
            .iter()
            .map(|&g| {
                let group = &lists.groups[g];
                let newest = &launches[group[0]];
                let played: u64 = group.iter().filter_map(|&i| launches[i].seconds()).sum();
                let failed = group.iter().filter(|&&i| launches[i].failed()).count();
                let saves: usize = group.iter().map(|&i| lists.saves_of(i).len()).sum();
                [
                    times(group[0]),
                    if group.len() > 1 { format!("×{}", group.len()) } else { String::new() },
                    if played > 0 { crate::history::format_duration(played) } else { String::new() },
                    match failed {
                        0 => String::new(),
                        1 if group.len() == 1 => "! failed".to_string(),
                        n => format!("! {} failed", n),
                    },
                    count_of(newest.addons.len(), "addon"),
                    self.changes_to_now(newest).short(),
                    if same_iwad { String::new() } else { iwad_title(&newest.settings.iwad) },
                    if saves == 0 { String::new() } else { count_of(saves, "save") },
                    newest.profile.as_ref().map(|p| format!("[{}]", p)).unwrap_or_default(),
                ]
            })
            .collect();
        let rows = Self::aligned_rows(&columns);
        let details = lists.selected_group().map(|group| {
            let l = &launches[group[0]];
            let s = &l.settings;
            let mut lines = vec![self.changes_to_now(l).describe()];
            // Every launch, and what is special about it.
            let runs: Vec<String> = group
                .iter()
                .map(|&i| {
                    let run = &launches[i];
                    let played = run.seconds().map(|s| format!(", {}", crate::history::format_duration(s)));
                    let exit = run.exit.as_ref().filter(|_| run.failed()).map(|e| format!(", ! {}", e));
                    format!("{}{}{}", times(i), played.unwrap_or_default(), exit.unwrap_or_default())
                })
                .collect();
            lines.push(match runs.as_slice() {
                [one] => format!("Played {}", one),
                many => format!("Played {} times, last {}", many.len(), many[0]),
            });
            let saves: Vec<String> = group
                .iter()
                .flat_map(|&i| lists.saves_of(i))
                .map(|s| {
                    let name = s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let title = lists.summary(s).map_or(String::new(), |s| format!(" \"{}\"", s.title));
                    format!("{}{} ({})", name, title, crate::history::format_time(s.modified))
                })
                .collect();
            let iwad = match s.iwad.trim() {
                "" => "(engine default)".to_string(),
                i => display_path(i),
            };
            lines.push(format!(
                "Engine: {}   IWAD: {}   Skill: {}   Warp: {}",
                crate::engine::engine_label(&l.executable),
                iwad,
                s.skill.map_or("-".to_string(), |k| k.to_string()),
                if s.warp.is_empty() { "-" } else { &s.warp }
            ));
            let args: Vec<String> = [("Pre args", &s.pre_args), ("Post args", &s.post_args)]
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| format!("{}: {}", k, v))
                .collect();
            if !args.is_empty() {
                lines.push(args.join("   "));
            }
            let names: Vec<String> = l
                .addons
                .iter()
                .map(|a| Path::new(a).file_name().map_or(a.clone(), |n| n.to_string_lossy().into_owned()))
                .collect();
            lines.push(format!("Addons ({}): {}", names.len(), if names.is_empty() { "none".to_string() } else { names.join(", ") }));
            // The box may be too small for these: they can be many.
            lines.push(if saves.is_empty() {
                "Saves made then: none found".to_string()
            } else {
                format!("Saves made then: {}", saves.join(", "))
            });
            if runs.len() > 1 {
                lines.push(format!("All launches: {}", runs.join(" · ")));
            }
            lines.join("\n")
        });
        (rows, details)
    }

    /// Rows of cells, each column as wide as its longest cell; columns without any text are left out.
    fn aligned_rows<const N: usize>(columns: &[[String; N]]) -> Vec<String> {
        let widths: Vec<usize> =
            (0..N).map(|c| columns.iter().map(|r| r[c].chars().count()).max().unwrap_or(0)).collect();
        columns
            .iter()
            .map(|r| {
                let cells: Vec<String> =
                    r.iter().zip(&widths).filter(|(_, w)| **w > 0).map(|(cell, w)| format!("{:<width$}", cell, width = *w)).collect();
                format!(" {}", cells.join("   ").trim_end())
            })
            .collect()
    }

    /// Saves rows (newest first: time, name in the game, level, file, game folder, launch) and the selected save's details.
    fn history_save_rows(lists: &HistoryLists) -> (Vec<String>, Option<String>) {
        let columns: Vec<[String; 6]> = lists
            .save_rows
            .iter()
            .map(|&i| (&lists.saves[i], &lists.save_launch[i]))
            .map(|(s, launch)| {
                let name = s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let game = s.path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
                let launch = match *launch {
                    Some(i) => format!("launch {}", crate::history::format_time(lists.launches[i].started)),
                    None => String::new(),
                };
                let SaveSummary { title, level, .. } = lists.summary(s).cloned().unwrap_or_default();
                [crate::history::format_time(s.modified), title, level, name, game.unwrap_or_default(), launch]
            })
            .collect();
        let rows = Self::aligned_rows(&columns);
        let details = lists.selected_save().map(|(s, launch)| {
            let launch = match launch {
                Some(i) => format!(
                    "Made during the launch on {} ({}): R plays it with those addons, Enter shows what it needs.",
                    crate::history::format_time(lists.launches[i].started),
                    count_of(lists.launches[i].addons.len(), "addon")
                ),
                None => "No recorded launch (made before the history started, or by a game started elsewhere): \
                         R plays it with the addons it needs, which Enter shows. They are read from the save itself."
                    .to_string(),
            };
            let summary = match lists.summary(s) {
                Some(SaveSummary { title, level, time }) => {
                    let parts = [format!("\"{}\"", title), level.clone(), time.clone()];
                    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
                }
                None => "Its name can't be read (saves from GZDoom before 3.0 have another format).".to_string(),
            };
            format!("{}\n{}\n{}", summary, display_path(&s.path.to_string_lossy()), launch)
        });
        (rows, details)
    }

    /// The History or Saves tab: the list and the details of the selected row.
    pub(super) fn render_history_tab(&mut self, f: &mut Frame, area: Rect) {
        let saves_tab = self.current_tab == Tab::Saves;
        let lists = &self.history_lists;
        let (title, (rows, details)) = if saves_tab {
            (format!(" Saves ({}, newest first) ", count_of(lists.saves.len(), "save")), Self::history_save_rows(lists))
        } else {
            let count = lists.launches.len();
            let title = format!(" Launch History ({} launch{}, newest first) ", count, if count == 1 { "" } else { "es" });
            (title, self.history_launch_rows())
        };
        let filter_shown = self.filter_cursor.is_some() || !self.history_filter().is_empty();
        let title = if filter_shown {
            let mut spans = vec![Span::raw(if saves_tab { " Saves - " } else { " Launch History - " })];
            spans.extend(self.filter_spans(self.history_filter(), rows.len()));
            Line::from(spans)
        } else {
            Line::from(title)
        };
        self.add_hint_clicks(&title, area.x + 1, area.y, area.right().saturating_sub(1));
        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(area);
        f.render_widget(block, area);

        if rows.is_empty() {
            let empty = if self.history_count() > 0 {
                "Nothing matches. The filter looks at names, levels, dates, profiles and the addons of the launch."
            } else if saves_tab {
                "No savegames found in the engines' save folders."
            } else {
                "No launches recorded yet. From now on every launch is listed here with the saves made during it, so you \
                 can get back the addons and order a save needs. For older saves, the Saves tab reads what each one needs \
                 from the save itself."
            };
            let text = Paragraph::new(empty).style(Style::reset().fg(COLOR_WELCOME_TEXT));
            let text_area = Rect { x: inner.x.saturating_add(1), width: inner.width.saturating_sub(2), ..inner };
            f.render_widget(text.wrap(ratatui::widgets::Wrap { trim: false }), text_area.intersection(inner));
            return;
        }
        let [list_area, separator, details_area] = Layout::vertical([
            Constraint::Min(2),
            Constraint::Length(1),
            Constraint::Length(HISTORY_DETAILS_HEIGHT.min(inner.height / 2)),
        ])
        .areas(inner);
        self.add_click(list_area, ClickTarget::HistoryList);
        let scrollbar_area = Rect { x: inner.right(), width: 1, ..list_area }.intersection(area);
        let count = rows.len();
        if count > list_area.height as usize {
            self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::History));
        }
        let list = List::new(rows).highlight_style(Style::reset().add_modifier(MODIFIER_REVERSED));
        let (_, state) = self.history_list();
        f.render_stateful_widget(list, list_area, state);
        draw_scrollbar(f, scrollbar_area, count, list_area.height as usize, state.offset());
        f.render_widget(Paragraph::new("─".repeat(separator.width as usize)), separator);
        if let Some(details) = details {
            let text_area = Rect { x: details_area.x.saturating_add(1), width: details_area.width.saturating_sub(2), ..details_area };
            let text = Paragraph::new(details).wrap(ratatui::widgets::Wrap { trim: false });
            f.render_widget(text, text_area.intersection(details_area));
        }
    }
}
