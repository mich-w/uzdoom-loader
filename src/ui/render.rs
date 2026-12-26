//! Drawing: layout, tabs, popups and widgets.

use super::*;

impl App {
    pub(super) fn add_click(&mut self, area: Rect, target: ClickTarget) {
        if area.width > 0 && area.height > 0 {
            self.click_regions.push((area, target));
        }
    }

    /// Make each `[X]Label` hint of `line` (drawn at `x`, `y`, clipped at `max_x`) clickable as key X.
    /// `line` must be what `styled_title` produced, where every hint key is its own `[..]` span.
    pub(super) fn add_hint_clicks(&mut self, line: &Line, x: u16, y: u16, max_x: u16) {
        let mut cursor = x;
        let mut current: Option<(u16, KeyCode)> = None;
        let mut regions = Vec::new();
        for span in &line.spans {
            let text = span.content.as_ref();
            let width = span.width() as u16;
            let is_key = text.starts_with('[') && text.ends_with(']') && text.len() > 2;
            let is_separator = text == " " || text == "|";
            if is_key || is_separator {
                if let Some((start, key)) = current.take() {
                    regions.push((start, cursor, key));
                }
            }
            if is_key {
                current = hint_key(&text[1..text.len() - 1]).map(|key| (cursor, key));
            }
            cursor = cursor.saturating_add(width);
        }
        if let Some((start, key)) = current {
            regions.push((start, cursor, key));
        }
        for (start, end, key) in regions {
            let end = end.min(max_x);
            if start < end {
                self.add_click(Rect { x: start, y, width: end - start, height: 1 }, ClickTarget::Key(key));
            }
        }
    }

    pub(super) fn render_suggestions_list(
        suggestions: &[AddSuggestion],
        selected: Option<usize>,
    ) -> Vec<ListItem<'_>> {
        suggestions
            .iter()
            .enumerate()
            .map(|(idx, sug)| {
                let icon = if sug.is_folder { "+" } else { " " };
                let name = Path::new(sug.path.trim_end_matches(std::path::is_separator))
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

    pub(super) fn render_suggestions(
        f: &mut Frame,
        area: Rect,
        suggestions: &[AddSuggestion],
        selected: Option<usize>,
        title: &str,
        list_state: &mut ListState,
    ) -> Option<Rect> {
        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(area);
        if inner.is_empty() {
            return None; // no room for a row between the borders
        }
        list_state.select(selected);
        let list = List::new(Self::render_suggestions_list(suggestions, selected)).block(block);
        f.render_stateful_widget(list, area, list_state);
        let scrollbar_area = Rect { x: inner.right(), width: 1, ..inner };
        draw_scrollbar(f, scrollbar_area, suggestions.len(), inner.height as usize, list_state.offset());
        Some(inner)
    }

    pub fn draw(&mut self, f: &mut Frame, items: &[TreeItem]) {
        self.sync_selection(items);
        self.update_drag();
        self.update_conflicts();
        self.click_regions.clear();

        let is_add_mode = self.is_add_mode();
        let chunks = self.calculate_layout(f, is_add_mode);

        self.render_header(f, &chunks, is_add_mode);

        if !is_add_mode {
            self.render_message(f, &chunks);
        }
        self.render_tab_bar(f, &chunks, is_add_mode);
        // Before the content and popups, so popup click regions sit on top of the footer's.
        if !is_add_mode {
            self.render_footer(f, &chunks);
        }

        if !is_add_mode {
            let content_chunk = chunks[3];

            if self.current_tab == Tab::Addons {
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
                        &self.conflicts,
                    )
                };
                let (list_area, details_area) = self.split_for_details(content_chunk);
                self.render_addons_content(f, items, list_area, list_items);
                if let Some(area) = details_area {
                    self.render_details(f, area, items);
                }
            } else if self.current_tab == Tab::Console {
                self.render_console_tab(f, content_chunk);
            } else {
                self.render_scan_paths_tab(f, content_chunk);
            }
        }

        match &self.popup {
            Some(Popup::Menu) => self.render_command_menu(f),
            Some(Popup::FolderMenu) => self.render_folder_menu(f),
            Some(Popup::Help) => self.render_help_popup(f),
            Some(Popup::MissingReport) => self.render_missing_report_popup(f),
            Some(Popup::LaunchError) => self.render_error_popup(f),
            Some(Popup::ClearConfirm(_)) => self.render_clear_confirm(f),
            Some(Popup::Profiles(_)) => self.render_profiles_popup(f),
            Some(Popup::LaunchOptions(_)) => self.render_launch_config_popup(f),
            Some(Popup::AddPath(_)) => self.render_add_mode(f, &chunks),
            Some(Popup::Import(_)) => self.render_import_popup(f),
            Some(Popup::History(_)) => self.render_history_popup(f),
            Some(Popup::Save(_)) => self.render_save_popup(f),
            Some(Popup::LaunchWarning(_)) => self.render_launch_warning(f),
            None => {}
        }
    }

    pub(super) fn calculate_layout(&self, f: &Frame, is_add_mode: bool) -> Vec<ratatui::layout::Rect> {
        let compact = f.area().height < COMPACT_BELOW_HEIGHT;
        let bar = |height: u16| if compact { 1 } else { height };
        let header_height = bar(HEADER_HEIGHT);
        let msg_height = if self.message.is_empty() { 0 } else { bar(MESSAGE_HEIGHT) };
        let tab_bar_height = bar(TAB_BAR_HEIGHT);
        let footer_height = if is_add_mode { 0 } else { bar(FOOTER_HEIGHT) };

        if is_add_mode {
            Layout::vertical([
                Constraint::Length(header_height),
                Constraint::Length(tab_bar_height),
                Constraint::Min(0),
            ])
            .split(f.area())
            .to_vec()
        } else {
            Layout::vertical([
                Constraint::Length(header_height),
                Constraint::Length(msg_height),
                Constraint::Length(tab_bar_height),
                Constraint::Min(0),
                Constraint::Length(footer_height),
            ])
            .split(f.area())
            .to_vec()
        }
    }

    pub(super) fn render_header(
        &mut self,
        f: &mut Frame,
        chunks: &[ratatui::layout::Rect],
        _is_add_mode: bool,
    ) {
        let folders = self.config.folders.len();
        let addons = self.config.total_count();
        let (exec_available, exec) = self.exec_available();
        let exec = exec.to_ascii_uppercase();

        // Facts left out when the header is too narrow: highest number first.
        let plural = |n: usize, one: &str, many: &str| format!("{} {}", n, if n == 1 { one } else { many });
        let mut facts: Vec<(String, u8)> =
            vec![(plural(folders, "mod folder", "mod folders"), 4), (plural(addons, "addon", "addons"), 3)];
        if let Some(profile) = &self.config.active_profile {
            let modified = if self.config.active_profile_modified() { "*" } else { "" };
            facts.push((format!("Profile: {}{}", profile, modified), 1));
        }
        let iwad = self.config.settings.iwad.trim();
        if !iwad.is_empty() {
            let title = crate::iwad::Iwad::short_name(Path::new(iwad));
            facts.push((format!("IWAD: {}", title), 2));
        }
        let mut spans = Vec::new();
        if exec_available {
            spans.push(Span::styled(
                format!("[{} DETECTED]", exec),
                Style::default()
                    .fg(COLOR_EXEC_FOUND)
                    .add_modifier(MODIFIER_BOLD),
            ));
        } else {
            spans.push(Span::styled(
                format!("[{} NOT FOUND]", exec),
                Style::default()
                    .fg(COLOR_EXEC_MISSING)
                    .add_modifier(MODIFIER_BOLD),
            ));
        }

        let sug_state = if self.config.settings.show_suggestions { "ON" } else { "OFF" };
        let mode = match &self.popup {
            Some(Popup::AddPath(mode)) if mode.folders_only => Some(" [ADD FOLDER] ".to_string()),
            Some(Popup::AddPath(_)) => Some(format!(" [ADD MODE] [Sug:{}] ", sug_state)),
            _ => None,
        };
        if let Some(mode) = mode {
            spans.push(Span::styled(mode, Style::reset().fg(COLOR_ADD_MODE_TEXT).add_modifier(MODIFIER_BOLD)));
        }
        let fixed: usize = spans.iter().map(|s| s.width()).sum();
        // The borders, or the title in the same line.
        let taken = if chunks[0].height < HEADER_HEIGHT { " UZDOOM LOADER ".len() as u16 } else { 2 };
        let width = chunks[0].width.saturating_sub(taken) as usize;
        let mut kept = vec![true; facts.len()];
        let mut separator = "  |  ";
        loop {
            let used: usize = facts.iter().zip(&kept).filter(|(_, k)| **k).map(|((t, _), _)| t.chars().count() + separator.len()).sum();
            if 2 + used + fixed <= width {
                break;
            }
            if separator.len() > 3 {
                separator = " | ";
                continue;
            }
            match (0..facts.len()).filter(|&i| kept[i]).max_by_key(|&i| facts[i].1) {
                Some(i) => kept[i] = false,
                None => break,
            }
        }
        let text: String = facts.iter().zip(&kept).filter(|(_, k)| **k).map(|((t, _), _)| format!("{}{}", t, separator)).collect();
        spans.insert(0, Span::raw(format!("  {}", text)));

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
        if chunks[0].height < HEADER_HEIGHT {
            spans.insert(0, Span::styled(" UZDOOM LOADER ", Style::reset().fg(COLOR_TITLE_TEXT).bg(COLOR_TITLE_BAR_BG)));
            f.render_widget(Paragraph::new(Line::from(spans)), chunks[0]);
            return;
        }
        let header_block = Block::default()
            .borders(Borders::ALL)
            .title(title_line)
            .title_alignment(Alignment::Center)
            .border_type(ratatui::widgets::BorderType::Double);
        let header = Paragraph::new(Line::from(spans)).block(header_block);
        f.render_widget(header, chunks[0]);
    }

    pub(super) fn render_message(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
        if !self.message.is_empty() {
            self.add_click(chunks[1], ClickTarget::DismissMessage);
            let compact = chunks[1].height < MESSAGE_HEIGHT;
            let text = if compact { format!(" {}", self.message) } else { self.message.clone() };
            let msg = Paragraph::new(text)
                .block(if compact { Block::default() } else { Block::default().borders(Borders::ALL).title(" Message ") })
                .style(Style::reset().fg(COLOR_MESSAGE_TEXT));
            f.render_widget(msg, chunks[1]);
        }
    }

    pub(super) fn render_tab_bar(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect], is_add_mode: bool) {
        let tabs = [Tab::Addons, Tab::ScanPaths, Tab::Console];
        let tab_titles: Vec<String> = tabs.iter().map(|t| t.title().to_string()).collect();
        let area = chunks[if is_add_mode { 1 } else { 2 }];
        // No extra padding, so each title starts right after the previous divider.
        let border = u16::from(area.height >= TAB_BAR_HEIGHT);
        let mut x = area.x + border;
        for (tab, title) in tabs.iter().zip(&tab_titles) {
            let width = title.chars().count() as u16;
            self.add_click(Rect { x, y: area.y + border, width, height: 1 }.intersection(area), ClickTarget::Tab(*tab));
            x = x.saturating_add(width + 1);
        }
        let tab_bar = Tabs::new(tab_titles)
            .select(match self.current_tab {
                Tab::Addons => 0,
                Tab::ScanPaths => 1,
                Tab::Console => 2,
            })
            .style(Style::reset())
            .highlight_style(Style::reset().add_modifier(MODIFIER_REVERSED))
            .divider("|")
            .padding("", "")
            .block(if border == 1 { Block::default().borders(Borders::ALL) } else { Block::default() });
        f.render_widget(tab_bar, area);
    }

    pub(super) fn render_addons_content(
        &mut self,
        f: &mut Frame,
        items: &[TreeItem],
        content_chunk: ratatui::layout::Rect,
        mut list_items: Vec<ListItem>,
    ) {
        let filter_shown = self.filter_cursor.is_some() || self.is_filtering();
        let title_width = if filter_shown { 0 } else { content_chunk.width.saturating_sub(2) as usize };
        let text = longest_fitting(&TITLE_ADDONS, title_width).unwrap_or(TITLE_ADDONS[1]);
        let mut title = vec![Span::raw(text)];
        if filter_shown {
            let matches = items.iter().filter(|i| matches!(i, TreeItem::File { .. })).count();
            title.push(Span::styled("filter: ", Style::reset().fg(COLOR_SELECTION)));
            match self.filter_cursor {
                Some(cursor) => title.extend(Self::cursor_spans(&self.filter, cursor, true)),
                None => title.push(Span::raw(self.filter.clone())),
            }
            title.push(Span::raw(format!(" ({} match{}) ", matches, if matches == 1 { "" } else { "es" })));
            let hint = if self.filter_cursor.is_some() { "[Enter]Keep [Esc]Clear " } else { "[/]Edit [Esc]Clear " };
            title.extend(Self::styled_title(hint).spans);
        }
        let title = Line::from(title);
        self.add_hint_clicks(&title, content_chunk.x + 1, content_chunk.y, content_chunk.right().saturating_sub(1));
        let mut tree_block = Block::default().borders(Borders::ALL).title(title);
        if let Some(tip) = self.tree_tip(content_chunk.width.saturating_sub(2) as usize) {
            let tip = Self::styled_title(&tip);
            let y = content_chunk.bottom().saturating_sub(1);
            self.add_hint_clicks(&tip, content_chunk.x + 1, y, content_chunk.right().saturating_sub(1));
            tree_block = tree_block.title_bottom(tip);
        }
        self.list_rect = Some(tree_block.inner(content_chunk));
        self.add_click(tree_block.inner(content_chunk), ClickTarget::TreeList);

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
            width: list_area.width.saturating_sub(2),
            height: list_area.height.saturating_sub(2),
        };

        let visible = list_content_area.height as usize;
        if items.len() > visible {
            self.add_click(list_scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Tree));
        }

        let drag = self.drag_rows();
        if let Some((line, _)) = drag {
            if let Some(line) = line.filter(|l| *l <= list_items.len()) {
                let text = format!("────{:─<1$}", DROP_LINE_LABEL, list_content_area.width as usize);
                list_items.insert(line, ListItem::new(text).style(Style::reset().fg(COLOR_SELECTION)));
            }
            // The list stays where the drag scrolled it, not at the cursor.
            *self.list_state.selected_mut() = None;
        }
        let list = List::new(list_items).style(Style::reset());
        f.render_widget(tree_block, list_area);
        f.render_stateful_widget(list, list_content_area, &mut self.list_state);
        if let Some((line, source)) = drag {
            let row = source + usize::from(line.is_some_and(|l| l <= source));
            if let Some(y) = row.checked_sub(self.list_state.offset()).filter(|y| *y < visible) {
                let dragged = Rect { y: list_content_area.y + y as u16, height: 1, ..list_content_area };
                f.buffer_mut().set_style(dragged, Style::new().fg(COLOR_SELECTION).add_modifier(MODIFIER_REVERSED));
            }
        }
        draw_scrollbar(f, list_scrollbar_area, items.len(), visible, self.list_state.offset());
        if self.is_welcome() && items.is_empty() {
            let area = Rect {
                x: list_content_area.x + 1,
                width: list_content_area.width.saturating_sub(2),
                ..list_content_area
            };
            self.render_welcome(f, area);
        }
    }

    /// What to do next, for the bottom border of the addon list (`width` columns).
    fn tree_tip(&self, width: usize) -> Option<String> {
        if let Some(tip) = self.drag_tip() {
            return Some(tip);
        }
        let tips: &[&str] = if self.is_welcome() {
            &[]
        } else if self.config.selected_count() == 0 {
            &TIP_NONE_ENABLED
        } else if self.config.total_count() > 1 && !self.is_filtering() {
            &TIP_ORDER
        } else {
            &[]
        };
        longest_fitting(tips, width).map(str::to_string)
    }

    pub(super) fn build_list_items_owned(
        items: &[TreeItem],
        welcome: bool,
        selected_item: usize,
        missing_addons: Vec<String>,
        missing_scan_paths: Vec<String>,
        conflicts: &std::collections::BTreeMap<String, Vec<String>>,
    ) -> Vec<ListItem<'static>> {
        if welcome && items.is_empty() {
            return Vec::new(); // render_addons_content draws the welcome text instead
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
                                Span::styled(format!("{}{} ({}): ", prefix, icon, child_count), style),
                                Span::styled(format!("{} ", display_path(name)), Style::reset()
                                    .fg(COLOR_MISSING_ADDON_NAME)
                                    .add_modifier(MODIFIER_CROSSED_OUT)),
                                Span::styled("(missing mod folder)", Style::reset()),
                            ]);
                            ListItem::new(line)
                        } else {
                            let text = format!("{}{} {} ({})", prefix, icon, display_path(name), child_count);
                            ListItem::new(text).style(style)
                        }
                    }
                    TreeItem::File { name, label, selected } => {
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
                                Span::styled(format!("{} ", label), crossed_style),
                                Span::styled("(missing)", missing_style),
                            ]);
                            ListItem::new(line)
                        } else {
                            let mut line = vec![Span::styled(format!("{} {} {}", prefix, checkbox, label), normal_style)];
                            if let Some(notes) = conflicts.get(name) {
                                let more = if notes.len() > 1 { format!(" (+{}, V shows all)", notes.len() - 1) } else { String::new() };
                                line.push(Span::styled(format!("  ! {}{}", notes[0], more), Style::reset().fg(COLOR_MESSAGE_TEXT)));
                            }
                            ListItem::new(Line::from(line))
                        }
                    }
                };
                list_item
            })
            .collect()
    }

    pub(super) fn render_command_menu(&mut self, f: &mut Frame) {
        let rows = self
            .get_menu_commands()
            .iter()
            .map(|(cmd, shortcut, action)| (action.group(), *cmd, *shortcut))
            .collect();
        self.render_list_popup(f, ListPopup::Menu, " Commands - [M] to close ", ACTION_MENU_WIDTH, rows);
    }

    pub(super) fn render_help_popup(&mut self, f: &mut Frame) {
        let rows = Self::help_groups()
            .into_iter()
            .flat_map(|(group, rows)| rows.into_iter().map(move |(cmd, shortcut)| (group, cmd, shortcut)))
            .collect();
        self.render_list_popup(f, ListPopup::Help, " Help - [H] to close ", HELP_MENU_WIDTH, rows);
    }

    pub(super) fn render_folder_menu(&mut self, f: &mut Frame) {
        let rows = Self::get_folder_menu_commands()
            .iter()
            .map(|(cmd, shortcut, _)| ("", *cmd, *shortcut))
            .collect();
        self.render_list_popup(f, ListPopup::FolderMenu, " Folder Commands - [M] to close ", ACTION_MENU_WIDTH, rows);
    }

    /// A centered list popup of (group, label, key) rows in columns (the group only in its first row, and no
    /// column for it when no row has one), at least `width` wide (wider for long
    /// rows) and as tall as its rows (a scrollbar when the screen is too short), with the selection
    /// highlighted and click regions. Clicking outside it closes it.
    fn render_list_popup(&mut self, f: &mut Frame, which: ListPopup, title: &str, width: u16, rows: Vec<(&str, &str, &str)>) {
        let area = f.area();
        let label_width = rows.iter().map(|(_, label, _)| label.chars().count()).max().unwrap_or(0) + 2;
        let key_width = rows.iter().map(|(_, _, key)| key.chars().count()).max().unwrap_or(0);
        let group_width = rows.iter().map(|(group, _, _)| group.chars().count()).max().filter(|w| *w > 0).map_or(0, |w| w + 2);
        let mut last_group = "";
        let rows: Vec<Line> = rows
            .iter()
            .map(|(group, label, key)| {
                let shown = if *group == last_group { "" } else { *group };
                last_group = group;
                Line::from(vec![
                    Span::styled(format!("{:<group_width$}", shown), Style::default().add_modifier(MODIFIER_BOLD)),
                    Span::raw(format!("{:<label_width$}{}", label, key)),
                ])
            })
            .collect();
        let width = width.max((group_width + label_width + key_width + 3) as u16);
        let rect = area.centered(Constraint::Length(width), Constraint::Length((rows.len() as u16).saturating_add(2)));
        f.render_widget(ClearRect::new(rect), rect);

        let (list_target, scroll_target) = match which {
            ListPopup::Menu => (ClickTarget::MenuList, ScrollTarget::Menu),
            ListPopup::Help => (ClickTarget::HelpList, ScrollTarget::Help),
            ListPopup::FolderMenu => (ClickTarget::FolderMenuList, ScrollTarget::FolderMenu),
        };
        let title = Self::styled_title(title);
        let block = Block::default().borders(Borders::ALL).title(title.clone());
        let inner = block.inner(rect);
        let scrollbar_area = Rect { x: inner.right(), width: 1, ..inner };
        self.add_click(area, ClickTarget::Backdrop { closes: true });
        self.add_click(rect, ClickTarget::Backdrop { closes: false });
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        self.add_click(inner, list_target);
        let count = rows.len();
        if count > inner.height as usize {
            self.add_click(scrollbar_area, ClickTarget::Scrollbar(scroll_target));
        }
        let state = match which {
            ListPopup::Menu => &mut self.menu_list_state,
            ListPopup::Help => &mut self.help_list_state,
            ListPopup::FolderMenu => &mut self.folder_menu_list_state,
        };
        let selected = state.selected().unwrap_or(0).min(count.saturating_sub(1));
        state.select(Some(selected));
        let items: Vec<ListItem> = rows
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                let item = ListItem::new(text);
                if i == selected {
                    item.style(Style::reset().add_modifier(MODIFIER_REVERSED))
                } else {
                    item
                }
            })
            .collect();

        f.render_widget(block, rect);
        f.render_stateful_widget(List::new(items), inner, state);
        draw_scrollbar(f, scrollbar_area, count, inner.height as usize, state.offset());
    }

    pub(super) fn render_missing_report_popup(&mut self, f: &mut Frame) {
        let report_rect =
            f.area().centered(Constraint::Percentage(REPORT_WIDTH_PERCENT), Constraint::Percentage(REPORT_HEIGHT_PERCENT));

        let clear = ClearRect::new(report_rect);
        f.render_widget(clear, report_rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });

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
            std::iter::repeat_n('─', options_area.width as usize)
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


        let options = [
            "[R]escan",
            "        ",
            "[C]lear Missing",
            "        ",
            "[I]gnore & Continue",
        ];
        let selected_option = self.missing_report_option;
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
        let mut clicks = vec![(report_scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Report))];
        let mut x = options_area.x;
        for (i, span) in option_line.spans.iter().enumerate() {
            let width = span.width() as u16;
            if i % 2 == 0 {
                let key = ['r', 'c', 'i'][i / 2];
                let area = Rect { x, y: options_area.y, width, height: 1 }.intersection(options_area);
                clicks.push((area, ClickTarget::Key(KeyCode::Char(key))));
            }
            x = x.saturating_add(width);
        }

        f.render_widget(report_block, report_rect);
        let text_only = Rect { width: text_area.width.saturating_sub(1), ..text_area };
        self.report_view
            .render(f, self.missing_report_text.lines(), text_only, report_scrollbar_area, Style::reset());
        f.render_widget(
            Paragraph::new(separator_line),
            Rect {
                x: options_area.x,
                y: separator_line_y,
                width: options_area.width,
                height: 1,
            },
        );
        f.render_widget(Paragraph::new(option_line), options_area);
        for (area, target) in clicks {
            self.add_click(area, target);
        }
    }

    pub(super) fn render_error_popup(&mut self, f: &mut Frame) {
        let area = f.area();
        let popup_rect = area.centered(Constraint::Length(area.width * 4 / 5), Constraint::Length(area.height * 7 / 10));
        f.render_widget(ClearRect::new(popup_rect), popup_rect);

        self.add_click(area, ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(&format!(" {} - [↑↓/PgUp/PgDn]Scroll [Esc]Close ", self.launch_error_title));
        self.add_hint_clicks(&title, popup_rect.x + 1, popup_rect.y, popup_rect.right().saturating_sub(1));
        let popup_block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .style(Style::reset().fg(COLOR_ERROR_BORDER));
        let inner = popup_block.inner(popup_rect);
        f.render_widget(popup_block, popup_rect);

        let text_area = Rect {
            x: inner.x.saturating_add(1),
            width: inner.width.saturating_sub(2),
            ..inner
        };
        let scrollbar_area = Rect { x: inner.right().saturating_sub(1), width: 1, ..inner };
        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::LaunchError));
        let style = Style::reset().fg(COLOR_ERROR_TEXT);
        self.launch_error_view
            .render(f, self.launch_error_output.lines(), text_area, scrollbar_area, style);
    }

    pub(super) fn render_launch_config_popup(&mut self, f: &mut Frame) {
        type L = LaunchOptionsEdit;
        if !matches!(self.popup, Some(Popup::LaunchOptions(_))) {
            return;
        }
        let popup_rect = f.area().centered(Constraint::Length(90), Constraint::Length(24));
        f.render_widget(ClearRect::new(popup_rect), popup_rect);
        let title = Self::styled_title(" Launch Options - [Tab]Next [←→]Change [Enter]Save [Esc]Cancel ");
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        self.add_hint_clicks(&title, popup_rect.x + 1, popup_rect.y, popup_rect.right().saturating_sub(1));
        let popup_block = Block::default().borders(Borders::ALL).title(title);
        let inner = popup_block.inner(popup_rect);
        f.render_widget(popup_block, popup_rect);

        let rows = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .split(inner);
        for field in L::EXEC..=L::POST {
            self.add_click(rows[field], ClickTarget::LaunchField(field));
        }
        let Some(Popup::LaunchOptions(edit)) = self.popup.as_ref() else {
            return;
        };
        let settings = &self.config.settings;

        let custom = edit.exec_choice == edit.exec_custom();
        let exec_value = match edit.exec_choice {
            0 => {
                let auto = crate::engine::Engine {
                    exec: edit.auto_exec.clone(),
                    sandbox: crate::engine::sandbox_of(&edit.auto_exec),
                    path: crate::engine::locate(&edit.auto_exec),
                };
                format!("Auto (first installed of uzdoom, gzdoom…): {}", auto.describe())
            }
            n if !custom => edit.engines[n - 1].describe(),
            _ => String::new(), // drawn as a text field
        };
        let exec_title = match &self.exec_override {
            Some(exec) => format!(" Executable (this run uses --exec {}) ", exec),
            None if custom => {
                let status = match crate::engine::locate(&edit.custom_exec) {
                    Some(_) => crate::engine::engine_label(&edit.custom_exec),
                    None if edit.custom_exec.trim().is_empty() => "empty = Auto".to_string(),
                    None => "not found".to_string(),
                };
                format!(" Executable: command, path or flatpak:<app id> ({}) ", status)
            }
            None => format!(" Executable ({} installed) ", edit.engines.iter().filter(|e| e.path.is_some()).count()),
        };
        // Custom is a text field between the selector arrows.
        let mut exec_value = exec_value;
        if custom {
            let typed = (edit.custom_exec.as_str(), edit.custom_cursor);
            exec_value = Self::render_custom_selector(f, rows[L::EXEC], &exec_title, typed, edit.focus == L::EXEC);
        } else {
            Self::render_selector(f, rows[L::EXEC], &exec_title, &exec_value, edit.focus == L::EXEC);
        }

        let iwad_focused = edit.focus == L::IWAD;
        let iwad_value = if edit.iwad_choice == edit.iwad_custom() {
            let typed = edit.custom_iwad.trim();
            let status = match crate::run::iwad_file(typed) {
                Some(file) if crate::iwad::is_iwad(&file) => crate::iwad::Iwad::from_path(&file).title,
                Some(_) => "not an IWAD".to_string(),
                None if typed.is_empty() => "empty = engine default".to_string(),
                None if crate::platform::is_path(typed) => "not found".to_string(),
                None => "the engine looks for it".to_string(),
            };
            let title = format!(" IWAD: path or file name ({}) ", status);
            Self::render_custom_selector(f, rows[L::IWAD], &title, (&edit.custom_iwad, edit.iwad_cursor), iwad_focused)
        } else {
            let value = if settings.iwad.trim().is_empty() {
                "(engine default: picks the first IWAD it finds)".to_string()
            } else {
                let iwad = crate::iwad::Iwad::from_path(Path::new(settings.iwad.trim()));
                format!("{} - {}", iwad.title, display_path(settings.iwad.trim()))
            };
            let title = format!(" IWAD ({} found) ", edit.iwads.len());
            Self::render_selector(f, rows[L::IWAD], &title, &value, iwad_focused);
            value
        };

        let skill_value = match settings.skill {
            Some(n) => format!("{} - {}", n, (n as usize).checked_sub(1).and_then(|i| SKILL_NAMES.get(i)).unwrap_or(&"")),
            None => "(engine default)".to_string(),
        };
        Self::render_selector(f, rows[L::SKILL], " Skill ", &skill_value.clone(), edit.focus == L::SKILL);

        Self::render_text_field(
            f,
            rows[L::WARP],
            " Warp (-warp: episode map, e.g. \"1 3\", or map number \"7\") ",
            &settings.warp,
            edit.warp_cursor,
            edit.focus == L::WARP,
        );
        Self::render_text_field(
            f,
            rows[L::PRE],
            " Pre args (env vars / wrapper before the game, e.g. prime-run) ",
            &settings.pre_args,
            edit.pre_cursor,
            edit.focus == L::PRE,
        );
        Self::render_text_field(
            f,
            rows[L::POST],
            " Post args (after addons) ",
            &settings.post_args,
            edit.post_cursor,
            edit.focus == L::POST,
        );

        let buttons_focused = edit.focus == L::BUTTONS;
        let mut spans = Vec::new();
        let mut buttons = Vec::new();
        let button_row = rows[7]; // six fields, a blank row, then the buttons
        let mut x = button_row.x;
        for (i, label) in ["  [OK] Save ", "  [Cancel] "].iter().enumerate() {
            let width = label.chars().count() as u16;
            buttons.push((Rect { x, y: button_row.y, width, height: 1 }.intersection(button_row), i));
            x = x.saturating_add(width + 5);
            if buttons_focused && i == edit.button {
                spans.push(Span::styled(*label, Style::reset().add_modifier(MODIFIER_REVERSED)));
            } else {
                spans.push(Span::raw(*label));
            }
            spans.push(Span::raw("     "));
        }
        f.render_widget(Paragraph::new(Line::from(spans)), button_row);

        // ◀ and ▶ of the focused selector (drawn as "◀ value ▶" inside the field's borders).
        let selector_values = [(L::EXEC, exec_value), (L::IWAD, iwad_value), (L::SKILL, skill_value)];
        let focus = edit.focus;
        for (field, value) in selector_values {
            if focus == field {
                let row = rows[field];
                let left = Rect { x: row.x + 1, y: row.y + 1, width: 1, height: 1 }.intersection(row);
                let right_x = row.x + 1 + 2 + value.chars().count() as u16 + 1;
                let right = Rect { x: right_x, y: row.y + 1, width: 1, height: 1 }.intersection(row);
                self.add_click(left, ClickTarget::LaunchArrow(field, KeyCode::Left));
                self.add_click(right, ClickTarget::LaunchArrow(field, KeyCode::Right));
            }
        }
        for (area, i) in buttons {
            self.add_click(area, ClickTarget::LaunchButton(i));
        }
    }

    pub(super) fn render_clear_confirm(&mut self, f: &mut Frame) {
        let Some(Popup::ClearConfirm(selected)) = self.popup else {
            return;
        };
        let rect = f.area().centered(Constraint::Length(80), Constraint::Length(11));
        f.render_widget(ClearRect::new(rect), rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(" Clear Config - [←→]Choose [Enter]Confirm [Esc]Cancel ");
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .style(Style::reset().fg(COLOR_ERROR_BORDER));
        let inner = block.inner(rect);
        f.render_widget(block, rect);

        let text = format!(
            " Configured: {} and {}.\n\n \
             Clear addons & mod folders: launch options and profiles are kept.\n \
             Reset everything: also removes launch options and profiles.\n\n \
             A backup of the current config is saved next to it first.",
            count_of(self.config.addons.len(), "addon"),
            count_of(self.config.folders.len(), "mod folder")
        );
        let rows = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(inner);
        f.render_widget(Paragraph::new(text).style(Style::reset()), rows[0]);

        let mut spans = Vec::new();
        let mut x = rows[1].x;
        for (i, option) in CLEAR_OPTIONS.iter().enumerate() {
            let label = format!(" [{}] ", option);
            let width = label.chars().count() as u16;
            let area = Rect { x, y: rows[1].y, width, height: 1 }.intersection(rows[1]);
            self.add_click(area, ClickTarget::ClearOption(i));
            x = x.saturating_add(width + 3);
            if i == selected {
                spans.push(Span::styled(label, Style::reset().add_modifier(MODIFIER_REVERSED)));
            } else {
                spans.push(Span::raw(label));
            }
            spans.push(Span::raw("   "));
        }
        f.render_widget(Paragraph::new(Line::from(spans)), rows[1]);
    }

    pub(super) fn render_profiles_popup(&mut self, f: &mut Frame) {
        let profiles: Vec<(String, String)> = self
            .config
            .profiles
            .iter()
            .map(|(name, p)| {
                let iwad = if p.settings.iwad.trim().is_empty() {
                    "default IWAD".to_string()
                } else {
                    crate::iwad::Iwad::short_name(Path::new(p.settings.iwad.trim()))
                };
                let skill = p.settings.skill.map(|s| format!(" · skill {}", s)).unwrap_or_default();
                let count = p.enabled.len();
                let plural = if count == 1 { "" } else { "s" };
                (name.clone(), format!("{} addon{} · {}{}", count, plural, iwad, skill))
            })
            .collect();
        let active = self.config.active_profile.clone();
        let modified = self.config.active_profile_modified();
        let Some(Popup::Profiles(popup)) = self.popup.as_mut() else {
            return;
        };
        let last_played = popup.last_played.clone();

        let height = (profiles.len().max(2) as u16).saturating_add(7);
        let rect = f.area().centered(Constraint::Length(84), Constraint::Length(height));
        f.render_widget(ClearRect::new(rect), rect);
        let mut clicks = vec![(f.area(), ClickTarget::Backdrop { closes: false })];
        let block = Block::default().borders(Borders::ALL).title(" Profiles ");
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let rows = Layout::vertical([
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

        if profiles.is_empty() {
            f.render_widget(
                Paragraph::new(" No profiles yet. Press N to save the current setup (enabled addons, order,\n launch options) as a profile.")
                    .style(Style::reset().fg(COLOR_WELCOME_TEXT)),
                rows[0],
            );
        } else {
            let name_width = profiles.iter().map(|(n, _)| n.chars().count()).max().unwrap_or(0);
            let items: Vec<ListItem> = profiles
                .iter()
                .map(|(name, summary)| {
                    let marker = match &active {
                        Some(a) if a == name && modified => "  ● active (modified)",
                        Some(a) if a == name => "  ● active",
                        _ => "",
                    };
                    let played = last_played
                        .get(name)
                        .map(|t| format!(" · played {}", crate::history::format_time(*t)))
                        .unwrap_or_default();
                    ListItem::new(format!(" {:<width$}   {}{}{}", name, summary, played, marker, width = name_width))
                })
                .collect();
            let list = List::new(items).highlight_style(Style::reset().add_modifier(MODIFIER_REVERSED));
            f.render_stateful_widget(list, rows[0], &mut popup.list_state);
            clicks.push((rows[0], ClickTarget::ProfileList));
        }

        if let Some(input) = &popup.name_input {
            let label = if input.renaming.is_some() { " Rename to:" } else { " New profile name:" };
            let mut spans = vec![Span::styled(label, Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED))];
            let room = rows[2].width.saturating_sub(label.chars().count() as u16) as usize;
            spans.extend(Self::windowed_spans(&input.text, input.cursor, room, true));
            f.render_widget(Paragraph::new(Line::from(spans)), rows[2]);
        } else if let Some(status) = &popup.status {
            f.render_widget(
                Paragraph::new(format!(" {}", status)).style(Style::reset().fg(COLOR_MESSAGE_TEXT)),
                rows[2],
            );
        }
        let hint = if popup.name_input.is_some() {
            " [Enter]Save name [Esc]Back "
        } else {
            " [Enter]Load [N]ew from current [U]pdate [R]ename [Del]Delete [Esc]Close "
        };
        let hint = Self::styled_title(hint);
        f.render_widget(Paragraph::new(hint.clone()), rows[3]);
        for (area, target) in clicks {
            self.add_click(area, target);
        }
        self.add_hint_clicks(&hint, rows[3].x, rows[3].y, rows[3].right());
    }

    /// Launch History rows (newest first) and the details of the selected launch (engine, options, the
    /// saves made during it, the addons).
    fn history_launch_rows(popup: &HistoryPopup, game_running: bool) -> (Vec<String>, Option<String>) {
        let iwad_title = |iwad: &str| match iwad.trim() {
            "" => "default IWAD".to_string(),
            i => crate::iwad::Iwad::short_name(Path::new(i)),
        };
        let last = popup.launches.len().saturating_sub(1);
        // Columns: start - end, addons, IWAD, saves, profile; each as wide as its longest value.
        let columns: Vec<[String; 5]> = popup
            .launches
            .iter()
            .enumerate()
            .rev()
            .map(|(i, l)| {
                let end = match l.ended {
                    Some(end) => crate::history::format_end(l.started, end),
                    None if i == last && game_running => "running".to_string(),
                    None => "?".to_string(),
                };
                let saves = match popup.saves_of(i).len() {
                    0 => String::new(),
                    1 => "1 save".to_string(),
                    n => format!("{} saves", n),
                };
                [
                    format!("{} - {}", crate::history::format_time(l.started), end),
                    count_of(l.addons.len(), "addon"),
                    iwad_title(&l.settings.iwad),
                    saves,
                    l.profile.as_ref().map(|p| format!("[{}]", p)).unwrap_or_default(),
                ]
            })
            .collect();
        let rows = Self::aligned_rows(&columns);
        let details = popup.selected_launch().map(|i| {
            let l = &popup.launches[i];
            let s = &l.settings;
            let iwad = match s.iwad.trim() {
                "" => "(engine default)".to_string(),
                i => display_path(i),
            };
            let skill = s.skill.map_or("-".to_string(), |k| k.to_string());
            let mut lines = vec![format!(
                "Engine: {}   IWAD: {}   Skill: {}   Warp: {}",
                crate::engine::engine_label(&l.executable),
                iwad,
                skill,
                if s.warp.is_empty() { "-" } else { &s.warp }
            )];
            let args: Vec<String> = [("Pre args", &s.pre_args), ("Post args", &s.post_args)]
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| format!("{}: {}", k, v))
                .collect();
            if !args.is_empty() {
                lines.push(args.join("   "));
            }
            if let Some(exit) = &l.exit {
                lines.push(format!("Ended: {}", exit));
            }
            let saves: Vec<String> = popup
                .saves_of(i)
                .iter()
                .map(|s| {
                    let name = s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    format!("{} ({})", name, crate::history::format_time(s.modified))
                })
                .collect();
            lines.push(if saves.is_empty() {
                "Saves made during it: none found".to_string()
            } else {
                format!("Saves made during it: {}", saves.join(", "))
            });
            let names: Vec<String> = l
                .addons
                .iter()
                .map(|a| Path::new(a).file_name().map_or(a.clone(), |n| n.to_string_lossy().into_owned()))
                .collect();
            lines.push(format!("Addons ({}): {}", names.len(), if names.is_empty() { "none".to_string() } else { names.join(", ") }));
            lines.join("\n")
        });
        (rows, details)
    }

    /// Rows of cells, each column as wide as its longest cell.
    fn aligned_rows<const N: usize>(columns: &[[String; N]]) -> Vec<String> {
        let widths: Vec<usize> =
            (0..N).map(|c| columns.iter().map(|r| r[c].chars().count()).max().unwrap_or(0)).collect();
        columns
            .iter()
            .map(|r| {
                let cells: Vec<String> =
                    r.iter().zip(&widths).map(|(cell, w)| format!("{:<width$}", cell, width = *w)).collect();
                format!(" {}", cells.join("   ").trim_end())
            })
            .collect()
    }

    /// Saves tab rows (newest first: time, file, game folder, launch) and the selected save's details.
    fn history_save_rows(popup: &HistoryPopup) -> (Vec<String>, Option<String>) {
        let launch_of = |s: &crate::history::Save| crate::history::launch_for_save(&popup.launches, s.modified);
        let columns: Vec<[String; 4]> = popup
            .saves
            .iter()
            .map(|s| {
                let name = s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let game = s.path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
                let launch = match launch_of(s) {
                    Some(i) => format!("launch {}", crate::history::format_time(popup.launches[i].started)),
                    None => String::new(),
                };
                [crate::history::format_time(s.modified), name, game.unwrap_or_default(), launch]
            })
            .collect();
        let rows = Self::aligned_rows(&columns);
        let details = popup.save_state.selected().and_then(|row| popup.saves.get(row)).map(|s| {
            let launch = match launch_of(s) {
                Some(i) => format!(
                    "Made during the launch on {} ({}): Enter shows what it needs, and can restore that launch.",
                    crate::history::format_time(popup.launches[i].started),
                    count_of(popup.launches[i].addons.len(), "addon")
                ),
                None => "No recorded launch (made before the history started, or by a game started elsewhere): \
                         Enter reads which addons it needs from the save itself."
                    .to_string(),
            };
            format!("{}\n{}", display_path(&s.path.to_string_lossy()), launch)
        });
        (rows, details)
    }

    /// Launch History: launches or saves (Tab) and the details of the selected one.
    pub(super) fn render_history_popup(&mut self, f: &mut Frame) {
        let game_running = self.game.is_some();
        let Some(Popup::History(popup)) = self.popup.as_ref() else {
            return;
        };
        let saves_tab = popup.saves_tab;
        let counts = (popup.launches.len(), popup.saves.len());
        let (rows, details) =
            if saves_tab { Self::history_save_rows(popup) } else { Self::history_launch_rows(popup, game_running) };

        let rect = f.area().centered(Constraint::Length(124), Constraint::Length(f.area().height.saturating_sub(4).max(12)));
        f.render_widget(ClearRect::new(rect), rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(if saves_tab {
            " Launch History - [Tab]Launches [Enter]Inspect save [↑↓]Select [Esc]Close "
        } else {
            " Launch History - [Tab]Saves [Enter]Restore setup [↑↓]Select [Esc]Close "
        });
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let [tabs, list, separator, details_area] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(2),
            Constraint::Length(1),
            Constraint::Length(HISTORY_DETAILS_HEIGHT),
        ])
        .areas(inner);
        let parts = [list, separator, details_area];

        // Tab labels, the active one reversed; clicking one switches.
        let mut x = tabs.x + 1;
        let mut spans = vec![Span::raw(" ")];
        for (saves, label) in [(false, format!(" Launches ({}) ", counts.0)), (true, format!(" Saves ({}) ", counts.1))] {
            let width = label.chars().count() as u16;
            self.add_click(Rect { x, y: tabs.y, width, height: 1 }.intersection(tabs), ClickTarget::HistoryTab(saves));
            let style = if saves == saves_tab { Style::reset().add_modifier(MODIFIER_REVERSED) } else { Style::reset() };
            spans.push(Span::styled(label, style));
            spans.push(Span::raw("  "));
            x = x.saturating_add(width + 2);
        }
        f.render_widget(Paragraph::new(Line::from(spans)), tabs);

        if rows.is_empty() {
            let empty = if saves_tab {
                " No savegames found in the engines' save folders."
            } else {
                " No launches recorded yet. From now on every launch is listed here with the saves made\n \
                 during it, so you can get back the addons and order a save needs (Enter). For older saves,\n \
                 the Saves tab (Tab) reads what each one needs from the save itself."
            };
            f.render_widget(Paragraph::new(empty).style(Style::reset().fg(COLOR_WELCOME_TEXT)), parts[0]);
            return;
        }
        let list_area = Rect { width: parts[0].width.saturating_sub(1), ..parts[0] };
        let scrollbar_area = Rect { x: parts[0].right().saturating_sub(1), width: 1, ..parts[0] };
        self.add_click(list_area, ClickTarget::HistoryList);
        let count = rows.len();
        if count > list_area.height as usize {
            self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::History));
        }
        let items: Vec<ListItem> = rows.into_iter().map(ListItem::new).collect();
        let Some(Popup::History(popup)) = self.popup.as_mut() else {
            return;
        };
        let state = if saves_tab { &mut popup.save_state } else { &mut popup.list_state };
        let list = List::new(items).highlight_style(Style::reset().add_modifier(MODIFIER_REVERSED));
        f.render_stateful_widget(list, list_area, state);
        draw_scrollbar(f, scrollbar_area, count, list_area.height as usize, state.offset());
        f.render_widget(
            Paragraph::new(std::iter::repeat_n('─', parts[1].width as usize).collect::<String>()),
            parts[1],
        );
        if let Some(details) = details {
            f.render_widget(
                Paragraph::new(details).wrap(ratatui::widgets::Wrap { trim: false }),
                Rect { x: parts[2].x + 1, width: parts[2].width.saturating_sub(2), ..parts[2] },
            );
        }
    }

    /// The save inspector's report: the save, its ACS modules and where they are, the files to load.
    fn save_report_text(&self, popup: &SavePopup) -> String {
        use crate::savegame::{ModuleMatch, ACS_SIZE_OFFSET};
        let r = &popup.report;
        let s = &r.save;
        // An addon by its file name; another file by its path, marked.
        let label = |path: &Path| -> String {
            let name = path.file_name().map_or(path.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
            if self.config.key_for_path(&path.to_string_lossy()).is_some() {
                name
            } else {
                format!("{} (not an addon yet)", display_path(&path.to_string_lossy()))
            }
        };
        let file = s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let comment = s.comment.replace('\n', " · ");
        let mut lines = vec![
            format!("{}: \"{}\"{}", file, s.title, if comment.is_empty() { String::new() } else { format!(" - {}", comment) }),
            format!(
                "Saved by {} at {}  ·  IWAD {}  ·  map {} from {}",
                s.software, s.creation_time, s.game_wad, s.current_map, s.map_wad
            ),
        ];
        if let Some(i) = popup.launch {
            let l = &popup.history.launches[i];
            lines.push(format!(
                "Made during the launch on {} ({}): Restore its launch brings back that exact setup.",
                crate::history::format_time(l.started),
                count_of(l.addons.len(), "addon")
            ));
        }
        if let Some(map) = &r.map_wad {
            lines.push(format!("Map WAD: {}", label(map)));
        } else if r.map_in_iwad() {
            lines.push(format!("Map WAD: {} (the IWAD)", s.map_wad));
        } else if !s.map_wad.is_empty() {
            lines.push(format!("Map WAD: {} - not among your addons (Search nearby folders looks for it)", s.map_wad));
        }
        if r.absent > 0 && !r.complete() {
            lines.push(format!(
                "! Not checked, because the file is missing: {} (is the drive with them mounted?)",
                count_of(r.absent, "addon")
            ));
        }
        lines.push(String::new());
        if s.modules.is_empty() {
            lines.push("The save has no ACS modules: any addons load it (only the map has to match).".to_string());
        } else {
            lines.push(format!(
                "ACS modules, in load order ({}). The engine loads the save only with exactly these, in this order:",
                s.modules.len()
            ));
            let width = s.modules.iter().map(|m| m.name.len()).max().unwrap_or(8);
            for (module, found) in &r.modules {
                let line = match found {
                    ModuleMatch::Found(files) => {
                        let more = match files.len() {
                            1 => String::new(),
                            n => format!("  (also in {} other file{})", n - 1, if n == 2 { "" } else { "s" }),
                        };
                        format!("  ✓ {:<width$}  {}{}", module.name, label(&files[0]), more, width = width)
                    }
                    ModuleMatch::OtherVersion(files) => {
                        let (path, size) = &files[0];
                        format!(
                            "  ≠ {:<width$}  another version in {} ({} bytes; the save's is {})",
                            module.name,
                            label(path),
                            size,
                            module.size + ACS_SIZE_OFFSET,
                            width = width
                        )
                    }
                    ModuleMatch::Missing => format!("  ✗ {:<width$}  in none of your addons", module.name, width = width),
                };
                lines.push(line);
            }
        }
        lines.push(String::new());
        lines.push("Load these, in this order (Use these addons; everything else gets disabled):".to_string());
        for (i, path) in r.needed.iter().enumerate() {
            lines.push(format!("  {}. {}", i + 1, label(path)));
        }
        if r.needed.is_empty() {
            lines.push("  (nothing found)".to_string());
        }
        if !r.classes.is_empty() {
            lines.push("Without ACS, but the save has objects (weapons, monsters, ...) they define:".to_string());
            for (path, classes) in &r.classes {
                let more = if classes.len() > 3 { ", ..." } else { "" };
                let shown = classes[..classes.len().min(3)].join(", ");
                lines.push(format!("  {} ({}: {}{})", label(path), classes.len(), shown, more));
            }
        }
        lines.push(
            "Other addons (sounds, textures, most HUDs) don't matter to the save: enable them afterwards if you like."
                .to_string(),
        );
        let unresolved = r.unresolved();
        if !unresolved.is_empty() {
            let roots: Vec<String> = crate::savegame::search_roots(&self.config)
                .iter()
                .map(|r| display_path(&r.to_string_lossy()))
                .collect();
            lines.push(String::new());
            lines.push(format!(
                "Not in your addons at the right version: {}. Search nearby folders looks for the files \
                 with them in {}.",
                count_of(unresolved.len(), "module"),
                if roots.is_empty() { "(no mod folders)".to_string() } else { roots.join(", ") }
            ));
        }
        if !r.extra.is_empty() {
            lines.push(String::new());
            lines.push("Enabled now, with modules the save doesn't have (it won't load with them):".to_string());
            for (path, modules) in &r.extra {
                lines.push(format!("  {} ({})", label(path), modules.join(", ")));
            }
        }
        if !r.unreadable.is_empty() {
            lines.push(String::new());
            lines.push(format!("Couldn't read: {}", r.unreadable.join("; ")));
        }
        lines.join("\n")
    }

    /// Before a launch: which save won't load with the enabled addons, and what differs.
    pub(super) fn render_launch_warning(&mut self, f: &mut Frame) {
        let Some(Popup::LaunchWarning(warning)) = self.popup.as_ref() else {
            return;
        };
        let warning = warning.clone();
        let file = warning.save.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut text = vec![
            "Your last save won't load with these addons:".to_string(),
            format!(
                "{} \"{}\", {}, {}",
                file,
                warning.title,
                warning.map,
                crate::history::format_time(warning.save.modified)
            ),
            String::new(),
        ];
        text.extend(warning.problems.iter().take(LAUNCH_WARNING_MAX_PROBLEMS).map(|p| format!("• {}", p)));
        if let Some(more) = warning.problems.len().checked_sub(LAUNCH_WARNING_MAX_PROBLEMS).filter(|n| *n > 0) {
            text.push(format!("  and {} more", more));
        }
        text.push(String::new());
        text.push("The save itself is kept; Inspect save shows what it needs.".to_string());

        let width = f.area().width.min(LAUNCH_WARNING_WIDTH);
        let rows = super::scroll_text::wrap_rows(text.iter().map(String::as_str), width.saturating_sub(4) as usize);
        let height = rows.len() as u16 + 4;
        let rect = f.area().centered(Constraint::Length(width), Constraint::Length(height));
        f.render_widget(ClearRect::new(rect), rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(" Launch - [←→]Choose [Enter]Confirm [Esc]Cancel ");
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        let block = Block::default().borders(Borders::ALL).title(title).style(Style::reset().fg(COLOR_ERROR_BORDER));
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let [text_area, _, buttons_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1), Constraint::Length(1)]).areas(inner);
        let text_area = Rect { x: text_area.x.saturating_add(1), width: text_area.width.saturating_sub(2), ..text_area };
        f.render_widget(Paragraph::new(rows).style(Style::reset()), text_area);

        let mut spans = vec![Span::raw(" ")];
        let mut x = buttons_area.x + 1;
        for (i, label) in LAUNCH_WARNING_BUTTONS.iter().enumerate() {
            let label = format!("[{}]", label);
            let width = label.chars().count() as u16;
            let area = Rect { x, y: buttons_area.y, width, height: 1 }.intersection(buttons_area);
            self.add_click(area, ClickTarget::LaunchWarningButton(i));
            let style = if i == warning.button { Style::reset().add_modifier(MODIFIER_REVERSED) } else { Style::reset() };
            spans.push(Span::styled(label, style));
            spans.push(Span::raw("   "));
            x = x.saturating_add(width + 3);
        }
        f.render_widget(Paragraph::new(Line::from(spans)), buttons_area);
    }

    /// Save inspector: the report, a status line and the buttons.
    pub(super) fn render_save_popup(&mut self, f: &mut Frame) {
        let Some(Popup::Save(popup)) = self.popup.as_ref() else {
            return;
        };
        let text = self.save_report_text(popup);
        let status = match &popup.search {
            Some(search) => Some(format!(
                "Searching {} files checked, now in {} (Esc stops)",
                search.checked,
                display_path(&search.folder.to_string_lossy())
            )),
            None => popup.status.clone(),
        };
        let buttons = popup.buttons();
        let selected = popup.button.min(buttons.len() - 1);
        let searching = popup.search.is_some();

        let rect = f.area().centered(Constraint::Length(124), Constraint::Length(f.area().height.saturating_sub(4).max(12)));
        f.render_widget(ClearRect::new(rect), rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(" Savegame - [Tab]Button [Enter]Run [↑↓]Scroll [Esc]Back ");
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let [body, _, status_area, buttons_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1), Constraint::Length(1), Constraint::Length(1)])
                .areas(inner);
        let text_area = Rect { x: body.x.saturating_add(1), width: body.width.saturating_sub(3), ..body };
        let scrollbar_area = Rect { x: body.right().saturating_sub(1), width: 1, ..body };
        self.save_view.render(f, text.lines(), text_area, scrollbar_area, Style::reset());
        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Save));
        if let Some(status) = status {
            f.render_widget(Paragraph::new(format!(" {}", status)).style(Style::reset().fg(COLOR_MESSAGE_TEXT)), status_area);
        }

        let mut spans = vec![Span::raw(" ")];
        let mut x = buttons_area.x + 1;
        for (i, button) in buttons.iter().enumerate() {
            let text = format!("[{}]", button.label());
            let width = text.chars().count() as u16;
            if !(searching && *button == SaveButton::Search) {
                self.add_click(Rect { x, y: buttons_area.y, width, height: 1 }.intersection(buttons_area), ClickTarget::SaveButton(i));
            }
            let style = if i == selected { Style::reset().add_modifier(MODIFIER_REVERSED) } else { Style::reset() };
            spans.push(Span::styled(text, style));
            spans.push(Span::raw("   "));
            x = x.saturating_add(width + 3);
        }
        f.render_widget(Paragraph::new(Line::from(spans)), buttons_area);
    }

    /// Import popup: the source input, or the preview of what it imports with the profile name and
    /// buttons.
    pub(super) fn render_import_popup(&mut self, f: &mut Frame) {
        let preview = match &self.popup {
            Some(Popup::Import(ImportPopup { imported: Some(imported), .. })) => Some(self.import_preview(imported)),
            _ => None,
        };
        // The input screen is as tall as its help text, wrapped to the popup's width.
        let width = f.area().width.min(IMPORT_POPUP_WIDTH);
        let help = "Examples:\n  flatpak run org.zdoom.UZDoom -iwad ~/doom/DOOM2.WAD -file mod.pk3 maps.wad +map MAP01\n  \
            ~/bin/play-lexicon.sh   (a script: its last line that runs an engine)\n  \
            ~/.local/state/uzdoom-loader/game.log   (the last game's output: IWAD and addons, in load order)\n\n\
            The addons get enabled in that order, everything else disabled. A log doesn't show the \
            executable or launch options, so those stay as they are.";
        let help_rows = super::scroll_text::wrap_rows(help.lines(), width.saturating_sub(4) as usize);
        let height = if preview.is_some() {
            f.area().height.saturating_sub(4).max(14)
        } else {
            help_rows.len() as u16 + 7
        };
        let rect = f.area().centered(Constraint::Length(width), Constraint::Length(height));
        f.render_widget(ClearRect::new(rect), rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(if preview.is_some() {
            " Import Setup - [Tab]Button [Enter]Run [↑↓]Scroll [Esc]Back "
        } else {
            " Import Setup - [Enter]Read [Esc]Cancel "
        });
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let error_style = Style::reset().fg(COLOR_WELCOME_ERROR);

        let Some(preview) = preview else {
            let rows = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .split(inner);
            let Some(Popup::Import(popup)) = self.popup.as_ref() else {
                return;
            };
            f.render_widget(Paragraph::new(" Launch command, or the path of a script or an engine log:"), rows[0]);
            Self::render_text_field(f, rows[1], "", &popup.input, popup.input_cursor, true);
            if let Some(error) = &popup.error {
                f.render_widget(Paragraph::new(format!(" {}", error)).style(error_style), rows[2]);
            }
            let help_area = Rect { x: rows[3].x + 1, width: rows[3].width.saturating_sub(2), ..rows[3] };
            f.render_widget(Paragraph::new(help_rows).style(Style::reset().fg(COLOR_WELCOME_TEXT)), help_area);
            return;
        };

        let rows = Layout::vertical([
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);
        let text_area = Rect { x: rows[0].x.saturating_add(1), width: rows[0].width.saturating_sub(3), ..rows[0] };
        let scrollbar_area = Rect { x: rows[0].right().saturating_sub(1), width: 1, ..rows[0] };
        self.import_view.render(f, preview.lines(), text_area, scrollbar_area, Style::reset());
        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Import));

        let Some(Popup::Import(popup)) = self.popup.as_ref() else {
            return;
        };
        let replaces = if self.config.profiles.contains_key(popup.name.trim()) { " (replaces it)" } else { "" };
        let label = " Profile name: ";
        let mut spans = vec![Span::styled(label, Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED))];
        let room = rows[2].width.saturating_sub((label.chars().count() + replaces.chars().count()) as u16) as usize;
        spans.extend(Self::windowed_spans(&popup.name, popup.name_cursor, room, true));
        spans.push(Span::styled(replaces, Style::reset().fg(COLOR_MESSAGE_TEXT)));
        f.render_widget(Paragraph::new(Line::from(spans)), rows[2]);
        if let Some(error) = &popup.error {
            f.render_widget(Paragraph::new(format!(" {}", error)).style(error_style), rows[3]);
        }

        let mut spans = Vec::new();
        let mut clicks = Vec::new();
        let mut x = rows[4].x + 1;
        spans.push(Span::raw(" "));
        for (i, label) in IMPORT_BUTTONS.iter().enumerate() {
            let text = format!("[{}]", label);
            let width = text.chars().count() as u16;
            clicks.push((Rect { x, y: rows[4].y, width, height: 1 }.intersection(rows[4]), i));
            let style = if i == popup.button { Style::reset().add_modifier(MODIFIER_REVERSED) } else { Style::reset() };
            spans.push(Span::styled(text, style));
            spans.push(Span::raw("   "));
            x = x.saturating_add(width + 3);
        }
        f.render_widget(Paragraph::new(Line::from(spans)), rows[4]);
        for (area, i) in clicks {
            self.add_click(area, ClickTarget::ImportButton(i));
        }
    }

    /// A one-line value changed with ←/→.
    pub(super) fn render_selector(f: &mut Frame, area: Rect, title: &str, value: &str, focused: bool) {
        let style = if focused {
            Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED)
        } else {
            Style::reset()
        };
        let block = Block::default().borders(Borders::ALL).title(title.to_string()).style(style);
        let text = if focused { format!("◀ {} ▶", value) } else { format!("  {}", value) };
        f.render_widget(Paragraph::new(text).block(block), area);
    }

    /// The Custom entry of a selector: a text field (text, cursor) between the arrows. Returns the value as
    /// drawn, which the ▶ comes after.
    fn render_custom_selector(f: &mut Frame, area: Rect, title: &str, typed: (&str, usize), focused: bool) -> String {
        const LABEL: &str = "Custom: ";
        let style = if focused { Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED) } else { Style::reset() };
        let block = Block::default().borders(Borders::ALL).title(title.to_string()).style(style);
        let width = (block.inner(area).width as usize).saturating_sub(LABEL.len() + 4);
        let text = Self::windowed_spans(typed.0, typed.1, width, focused);
        let shown: String = text.iter().map(|s| s.content.as_ref()).collect();
        let mut spans = vec![Span::raw(if focused { "◀ " } else { "  " }), Span::raw(LABEL)];
        spans.extend(text);
        if focused {
            spans.push(Span::raw(" ▶"));
        }
        f.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
        format!("{}{}", LABEL, shown)
    }

    /// Single-line text field; scrolls horizontally to keep the cursor visible.
    pub(super) fn render_text_field(
        f: &mut Frame,
        area: Rect,
        title: &str,
        text: &str,
        cursor: usize,
        is_focused: bool,
    ) {
        let style = if is_focused {
            Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED)
        } else {
            Style::reset()
        };
        let block = Block::default().borders(Borders::ALL).title(title.to_string()).style(style);
        let width = block.inner(area).width as usize;
        f.render_widget(
            Paragraph::new(Line::from(Self::windowed_spans(text, cursor, width, is_focused))).block(block),
            area,
        );
    }

    /// The part of `text` that fits in `width` cells with the cursor visible ("…" marks hidden text).
    pub(super) fn windowed_spans(text: &str, cursor: usize, width: usize, focused: bool) -> Vec<Span<'static>> {
        let room = width.saturating_sub(2).max(1);
        let first = cursor.saturating_sub(room);
        let visible: String = text.chars().skip(first).take(room + 1).collect();
        let mut spans = vec![Span::raw(if first > 0 { "…" } else { " " })];
        spans.extend(Self::cursor_spans(&visible, cursor - first, focused));
        spans
    }

    pub(super) fn cursor_spans(text: &str, cursor: usize, is_focused: bool) -> Vec<Span<'static>> {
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

    pub(super) fn styled_title(text: &str) -> Line<'static> {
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

    pub(super) fn render_add_mode(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
        if !self.is_add_mode() {
            return;
        }
        // The input in its own box, the suggestions in another one below it.
        let rows = Layout::vertical([Constraint::Length(ADD_MODE_INPUT_HEIGHT), Constraint::Min(0)]).split(chunks[2]);
        let add_chunk = rows[0];
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let Some(Popup::AddPath(mode)) = self.popup.as_ref() else {
            return;
        };

        // Scroll horizontally so the cursor stays visible: "> " prefix + borders + cursor cell.
        let mut spans = vec![Span::raw(">")];
        spans.extend(Self::windowed_spans(&mode.input, mode.cursor, add_chunk.width.saturating_sub(3) as usize, true));
        let name = if mode.folders_only { " Add Folder" } else { " Add Addon/Folder" };
        let mut title = Self::styled_title(&format!("{} - [Enter]Confirm [Esc]Cancel ", name));
        if let Some(error) = &mode.error {
            title.spans.push(Span::styled(
                format!(" {} ", error),
                Style::reset().fg(COLOR_ERROR_BORDER).add_modifier(MODIFIER_BOLD),
            ));
        }
        let title_clicks = title.clone();
        let input_para = Paragraph::new(Line::from(spans))
            .block(Block::default().borders(Borders::ALL).title(title));
        f.render_widget(input_para, add_chunk);

        let mut suggestions_area = None;
        let count = mode.suggestions.len();
        if mode.show_suggestions && !mode.suggestions.is_empty() {
            suggestions_area = Self::render_suggestions(
                f,
                rows[1],
                &mode.suggestions,
                mode.selected_suggestion,
                " Suggestions (↑↓ Pick, Enter Use, Tab Hide, Esc Cancel) ",
                &mut self.sug_list_state,
            );
        }
        self.add_hint_clicks(&title_clicks, add_chunk.x + 1, add_chunk.y, add_chunk.right().saturating_sub(1));
        if let Some(area) = suggestions_area {
            self.add_click(area, ClickTarget::SuggestionList);
            if count > area.height as usize {
                let scrollbar_area = Rect { x: area.right(), width: 1, ..area };
                self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Suggestions));
            }
        }
    }

    pub(super) fn render_footer(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
        let footer = if self.is_welcome() && self.current_tab == Tab::Addons {
            crate::types::footer_welcome()
        } else if self.current_tab == Tab::ScanPaths {
            crate::types::footer_scan_paths(self.config.folders.len(), self.config.selected_folder_count())
        } else if self.current_tab == Tab::Console {
            crate::types::footer_console(self.game.is_some(), self.console_view.follow)
        } else {
            let item = match self.current_item() {
                Some(TreeItem::Folder { expanded, .. }) => FooterItem::Folder { expanded },
                Some(TreeItem::File { selected, .. }) => FooterItem::Addon { enabled: selected },
                None => FooterItem::None,
            };
            let (enabled, total) = (self.config.selected_count(), self.config.total_count());
            crate::types::footer_addons(enabled, total, item, self.is_filtering(), self.game.is_some())
        };
        let area = chunks[4];
        let footer_line = Self::styled_title(&footer.fit(area.width.saturating_sub(2) as usize));
        let border = u16::from(area.height >= FOOTER_HEIGHT);
        self.add_hint_clicks(&footer_line, area.x + border, area.y + border, area.right().saturating_sub(border));
        let block = if border == 1 { Block::default().borders(Borders::ALL) } else { Block::default() };
        let footer = Paragraph::new(footer_line).block(block);
        f.render_widget(footer, area);
    }

    pub(super) fn render_console_tab(&mut self, f: &mut Frame, area: ratatui::layout::Rect) {
        let console_block = Block::default().borders(Borders::ALL).title(" Console ");
        let console_inner = console_block.inner(area);
        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y.saturating_add(1),
            width: 1,
            height: area.height.saturating_sub(2),
        };
        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Console));
        f.render_widget(console_block, area);
        let lines = self.console_output.iter().map(String::as_str);
        self.console_view.render(f, lines, console_inner, scrollbar_area, Style::reset());
        if self.console_output.is_empty() {
            let hint = Paragraph::new("The game's output shows up here. Press [R] to launch it with the enabled addons.")
                .style(Style::reset().fg(COLOR_WELCOME_TEXT))
                .wrap(ratatui::widgets::Wrap { trim: false });
            let area = Rect { x: console_inner.x + 1, width: console_inner.width.saturating_sub(2), ..console_inner };
            f.render_widget(hint, area.intersection(console_inner));
        }
    }

    pub(super) fn render_scan_paths_tab(&mut self, f: &mut Frame, area: ratatui::layout::Rect) {
        let folder_keys: Vec<String> = self.config.folders.keys().cloned().collect();
        let folder_block = Block::default()
            .borders(Borders::ALL)
            .title(format!(" Mod Folders ({}) ", count_of(folder_keys.len(), "folder")));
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
            self.scan_selected = self.scan_selected.min(folder_keys.len() - 1);
            self.folder_list_state.select(Some(self.scan_selected));

            folder_keys
                .iter()
                .enumerate()
                .map(|(idx, path)| {
                    let is_cursor_selected = idx == self.scan_selected;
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
                            Span::styled(format!("{}{} ", prefix, checkbox), base_style),
                            Span::styled(
                                format!("{} ", display_path(path)),
                                Style::reset()
                                    .fg(COLOR_MISSING_ADDON_NAME)
                                    .add_modifier(MODIFIER_CROSSED_OUT),
                            ),
                            Span::styled("(missing)", Style::reset()),
                        ]);
                        ListItem::new(line)
                    } else {
                        let text = format!("{}{} {}", prefix, checkbox, display_path(path));
                        ListItem::new(Span::styled(text, base_style))
                    }
                })
                .collect()
        };

        let visible = folder_inner.height as usize;
        self.add_click(folder_inner, ClickTarget::ScanList);
        if folder_keys.len() > visible {
            self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::ScanPaths));
        }

        f.render_widget(folder_block, area);
        f.render_stateful_widget(
            List::new(folder_list_items),
            folder_inner,
            &mut self.folder_list_state,
        );
        draw_scrollbar(f, scrollbar_area, folder_keys.len(), visible, self.folder_list_state.offset());
    }
}
