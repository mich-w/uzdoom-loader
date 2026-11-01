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

    pub(super) fn render_suggestions(
        f: &mut Frame,
        add_chunk: ratatui::layout::Rect,
        suggestions: &[AddSuggestion],
        selected: Option<usize>,
        title: &str,
        list_state: &mut ListState,
    ) -> Option<Rect> {
        let sug_height = add_chunk.height.saturating_sub(WIDGET_PADDING);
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
            let inner = sug_block.inner(sug_rect);
            let sug_list = List::new(sug_items).block(sug_block);
            f.render_stateful_widget(sug_list, sug_rect, list_state);
            return Some(inner);
        }
        None
    }

    pub fn draw(&mut self, f: &mut Frame, items: &[TreeItem]) {
        self.sync_selection(items);
        self.click_regions.clear();

        let is_add_mode = self.is_add_mode() || self.folder_add_mode.is_some();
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
        if self.clear_confirm.is_some() && !is_add_mode {
            self.render_clear_confirm(f);
        }
        if self.profiles_popup.is_some() && !is_add_mode {
            self.render_profiles_popup(f);
        }
        if self.launch_options.is_some() && !is_add_mode {
            self.render_launch_config_popup(f);
        }
        if is_add_mode {
            self.render_add_mode(f, &chunks);
        }
    }

    pub(super) fn calculate_layout(&self, f: &Frame, is_add_mode: bool) -> Vec<ratatui::layout::Rect> {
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

    pub(super) fn render_header(
        &mut self,
        f: &mut Frame,
        chunks: &[ratatui::layout::Rect],
        _is_add_mode: bool,
    ) {
        let folders = self.config.folders.len();
        let addons = self.config.total_count();
        let exec_available = self.exec_available();
        let exec = crate::utils::engine_name(&self.game_exec()).to_ascii_uppercase();

        let mut spans = Vec::new();
        spans.push(Span::raw(format!(
            "  {} folder(s)  |  {} addon(s)  |  ",
            folders, addons
        )));
        if let Some(profile) = &self.config.active_profile {
            let modified = if self.config.active_profile_modified() { "*" } else { "" };
            spans.push(Span::raw(format!("Profile: {}{}  |  ", profile, modified)));
        }
        let iwad = self.config.settings.iwad.trim();
        if !iwad.is_empty() {
            let title = crate::iwad::Iwad::from_path(Path::new(iwad)).title;
            spans.push(Span::raw(format!("IWAD: {}  |  ", title)));
        }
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

    pub(super) fn render_message(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
        if !self.message.is_empty() {
            self.add_click(chunks[1], ClickTarget::DismissMessage);
            let msg = Paragraph::new(self.message.as_str())
                .block(Block::default().borders(Borders::ALL).title(" Message "))
                .style(Style::reset().fg(COLOR_MESSAGE_TEXT));
            f.render_widget(msg, chunks[1]);
        }
    }

    pub(super) fn render_tab_bar(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect], is_add_mode: bool) {
        let tabs = [Tab::Addons, Tab::ScanPaths, Tab::Console];
        let tab_titles: Vec<String> = tabs.iter().map(|t| t.title().to_string()).collect();
        let area = chunks[if is_add_mode { 1 } else { 2 }];
        // No extra padding, so each title starts right after the previous divider.
        let mut x = area.x + 1;
        for (tab, title) in tabs.iter().zip(&tab_titles) {
            let width = title.chars().count() as u16;
            self.add_click(Rect { x, y: area.y + 1, width, height: 1 }.intersection(area), ClickTarget::Tab(*tab));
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
            .block(Block::default().borders(Borders::ALL).title(""));
        f.render_widget(tab_bar, area);
    }

    pub(super) fn render_addons_content(
        &mut self,
        f: &mut Frame,
        items: &[TreeItem],
        content_chunk: ratatui::layout::Rect,
        list_items: Vec<ListItem>,
    ) {
        let mut title = vec![Span::raw(" Addons (in load order) ")];
        if self.filter_cursor.is_some() || self.is_filtering() {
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
        let tree_block = Block::default()
            .borders(Borders::ALL)
            .title(title);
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
            width: list_area.width.saturating_sub(1),
            height: list_area.height.saturating_sub(2),
        };

        self.list_scrollbar_state = ScrollbarState::new(items.len()).position(self.selected_item);
        self.add_click(list_scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Tree));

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

    pub(super) fn build_list_items_owned(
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
                                Span::styled(format!("{} ", display_path(name)), Style::reset()
                                    .fg(COLOR_MISSING_ADDON_NAME)
                                    .add_modifier(MODIFIER_CROSSED_OUT)),
                                Span::styled("(missing scan path)", Style::reset()),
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
                            let text = format!("{} {} {}", prefix, checkbox, label);
                            ListItem::new(text).style(normal_style)
                        }
                    }
                };
                list_item
            })
            .collect()
    }

    pub(super) fn render_command_menu(&mut self, f: &mut Frame) {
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

        let menu_title = Self::styled_title(" Commands - [M] to close ");
        self.add_click(f.area(), ClickTarget::Backdrop { closes: true });
        self.add_click(menu_rect, ClickTarget::Backdrop { closes: false });
        self.add_hint_clicks(&menu_title, menu_rect.x + 1, menu_rect.y, menu_rect.right().saturating_sub(1));
        let menu_block = Block::default().borders(Borders::ALL).title(menu_title);
        let menu_inner = menu_block.inner(menu_rect);
        self.add_click(menu_inner, ClickTarget::MenuList);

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
        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Menu));
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            scrollbar_area,
            &mut self.menu_scrollbar_state,
        );
    }

    pub(super) fn render_help_popup(&mut self, f: &mut Frame) {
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

        let help_title = Self::styled_title(" Help - [H] to close ");
        self.add_click(f.area(), ClickTarget::Backdrop { closes: true });
        self.add_click(help_rect, ClickTarget::Backdrop { closes: false });
        self.add_hint_clicks(&help_title, help_rect.x + 1, help_rect.y, help_rect.right().saturating_sub(1));
        let help_block = Block::default().borders(Borders::ALL).title(help_title);
        let help_inner = help_block.inner(help_rect);
        self.add_click(help_inner, ClickTarget::HelpList);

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
        self.add_click(help_scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Help));
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            help_scrollbar_area,
            &mut self.help_scrollbar_state,
        );
    }

    pub(super) fn render_missing_report_popup(&mut self, f: &mut Frame) {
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

        let total_lines = self.missing_report_text.lines().count();
        self.missing_report_scrollbar_state =
            ScrollbarState::new(total_lines).position(self.missing_report_scroll_offset);

        let paragraph = Paragraph::new(self.missing_report_text.as_str())
            .style(Style::reset())
            .scroll((self.missing_report_scroll_offset as u16, 0))
            .wrap(ratatui::widgets::Wrap { trim: true });

        let options = [
            "[R]escan",
            "        ",
            "[C]lear Missing",
            "        ",
            "[I]gnore & Continue",
        ];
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
        for (area, target) in clicks {
            self.add_click(area, target);
        }
    }

    pub(super) fn render_error_popup(&mut self, f: &mut Frame) {
        let area = f.area();
        let popup_rect = Self::centered_rect(area, area.width * 4 / 5, area.height * 7 / 10);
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
        let rows = wrap_rows(self.launch_error_output.lines(), text_area.width as usize);
        let visible = text_area.height as usize;
        let max_offset = rows.len().saturating_sub(visible);
        self.launch_error_rows = max_offset;
        self.launch_error_scroll = self.launch_error_scroll.min(max_offset);
        let lines: Vec<Line> = rows
            .into_iter()
            .skip(self.launch_error_scroll)
            .take(visible)
            .map(Line::raw)
            .collect();
        f.render_widget(Paragraph::new(lines).style(Style::reset().fg(COLOR_ERROR_TEXT)), text_area);

        let mut scrollbar_state = ScrollbarState::new(max_offset + 1)
            .viewport_content_length(visible)
            .position(self.launch_error_scroll);
        let scrollbar_area = Rect { x: inner.right().saturating_sub(1), width: 1, ..inner };
        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::LaunchError));
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight).begin_symbol(Some("↑")).end_symbol(Some("↓")),
            scrollbar_area,
            &mut scrollbar_state,
        );
    }

    pub(super) fn render_launch_config_popup(&mut self, f: &mut Frame) {
        type L = LaunchOptionsEdit;
        if self.launch_options.is_none() {
            return;
        }
        let popup_rect = Self::centered_rect(f.area(), 90, 24);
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
        let Some(edit) = self.launch_options.as_ref() else {
            return;
        };
        let settings = &self.config.settings;

        let found = |path: &Option<PathBuf>| match path {
            Some(path) => display_path(&path.to_string_lossy()),
            None => "not found".to_string(),
        };
        let configured = settings.executable.trim();
        let exec_value = if configured.is_empty() {
            let path = crate::utils::find_in_path(&edit.auto_exec);
            format!("Auto (first installed of uzdoom, gzdoom…): {} - {}", edit.auto_exec, found(&path))
        } else {
            let path = edit
                .executables
                .iter()
                .find(|(e, _)| e == configured)
                .and_then(|(_, p)| p.clone())
                .or_else(|| crate::utils::find_in_path(configured));
            format!("{} - {}", configured, found(&path))
        };
        let exec_title = match &self.exec_override {
            Some(exec) => format!(" Executable (this run uses --exec {}) ", exec),
            None => format!(
                " Executable ({} installed) ",
                edit.executables.iter().filter(|(_, p)| p.is_some()).count()
            ),
        };
        Self::render_selector(f, rows[L::EXEC], &exec_title, &exec_value.clone(), edit.focus == L::EXEC);

        let iwad_value = if settings.iwad.trim().is_empty() {
            "(engine default: picks the first IWAD it finds)".to_string()
        } else {
            let iwad = crate::iwad::Iwad::from_path(Path::new(settings.iwad.trim()));
            format!("{} - {}", iwad.title, display_path(settings.iwad.trim()))
        };
        Self::render_selector(
            f,
            rows[L::IWAD],
            &format!(" IWAD ({} found) ", edit.iwads.len()),
            &iwad_value.clone(),
            edit.focus == L::IWAD,
        );

        let skill_value = match settings.skill {
            Some(n) => format!("{} - {}", n, SKILL_NAMES.get(n as usize - 1).unwrap_or(&"")),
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
        let Some(selected) = self.clear_confirm else {
            return;
        };
        let rect = Self::centered_rect(f.area(), 80, 11);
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
            " {} addons and {} scan paths are configured.\n\n \
             Clear addons & scan paths: launch options and profiles are kept.\n \
             Reset everything: also removes launch options and profiles.\n\n \
             A backup of the current config is saved next to it first.",
            self.config.addons.len(),
            self.config.folders.len()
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
                    crate::iwad::Iwad::from_path(Path::new(p.settings.iwad.trim())).title
                };
                let skill = p.settings.skill.map(|s| format!(" · skill {}", s)).unwrap_or_default();
                let count = p.enabled.len();
                let plural = if count == 1 { "" } else { "s" };
                (name.clone(), format!("{} addon{} · {}{}", count, plural, iwad, skill))
            })
            .collect();
        let active = self.config.active_profile.clone();
        let modified = self.config.active_profile_modified();
        let Some(popup) = self.profiles_popup.as_mut() else {
            return;
        };

        let height = (profiles.len().max(2) as u16).saturating_add(7);
        let rect = Self::centered_rect(f.area(), 84, height);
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
                    ListItem::new(format!(" {:<width$}   {}{}", name, summary, marker, width = name_width))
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

    /// A centered popup of at most `width` x `height`, clipped to `area`.
    pub(super) fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
        let width = width.min(area.width);
        let height = height.min(area.height);
        Rect {
            x: area.x + (area.width - width) / 2,
            y: area.y + (area.height - height) / 2,
            width,
            height,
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
        let add_chunk = chunks[2];
        if self.folder_add_mode.is_none() && self.add_mode.is_none() {
            return;
        }
        self.add_click(f.area(), ClickTarget::Backdrop { closes: false });
        let Some(mode) = self.folder_add_mode.as_ref().or(self.add_mode.as_ref()) else {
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
        if mode.show_suggestions && !mode.suggestions.is_empty() {
            suggestions_area = Self::render_suggestions(
                f,
                add_chunk,
                &mode.suggestions,
                mode.selected_suggestion,
                " Suggestions (↑↓ Pick, Enter Use, Tab Hide, Esc Cancel) ",
                &mut self.sug_list_state,
            );
        }
        self.add_hint_clicks(&title_clicks, add_chunk.x + 1, add_chunk.y, add_chunk.right().saturating_sub(1));
        if let Some(area) = suggestions_area {
            self.add_click(area, ClickTarget::SuggestionList);
        }
    }

    pub(super) fn render_footer(&mut self, f: &mut Frame, chunks: &[ratatui::layout::Rect]) {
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
        let area = chunks[4];
        self.add_hint_clicks(&footer_line, area.x + 1, area.y + 1, area.right().saturating_sub(1));
        let footer = Paragraph::new(footer_line).block(Block::default().borders(Borders::ALL));
        f.render_widget(footer, area);
    }

    pub(super) fn render_console_tab(&mut self, f: &mut Frame, area: ratatui::layout::Rect) {
        let console_block = Block::default().borders(Borders::ALL).title(" Console ");
        let console_inner = console_block.inner(area);
        self.console_rect = Some(console_inner);

        let scrollbar_area = Rect {
            x: area.right().saturating_sub(1),
            y: area.y.saturating_add(1),
            width: 1,
            height: area.height.saturating_sub(2),
        };

        // Wrap by hand so scrolling works in display rows, not source lines.
        let rows = wrap_rows(self.console_output.iter().map(String::as_str), console_inner.width as usize);
        self.console_total_rows = rows.len();

        let visible_rows = console_inner.height as usize;
        let max_offset = rows.len().saturating_sub(visible_rows);
        if self.console_autoscroll {
            self.console_scroll_offset = max_offset;
        }
        self.console_scroll_offset = self.console_scroll_offset.min(max_offset);
        let offset = self.console_scroll_offset;

        let lines: Vec<Line> = rows
            .into_iter()
            .skip(offset)
            .take(visible_rows)
            .map(Line::raw)
            .collect();

        self.console_scrollbar_state = ScrollbarState::new(max_offset + 1)
            .viewport_content_length(visible_rows)
            .position(offset);

        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Console));
        f.render_widget(console_block, area);
        f.render_widget(Paragraph::new(lines).style(Style::reset()), console_inner);
        f.render_stateful_widget(
            Scrollbar::new(ratatui::widgets::ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓")),
            scrollbar_area,
            &mut self.console_scrollbar_state,
        );
    }

    pub(super) fn render_scan_paths_tab(&mut self, f: &mut Frame, area: ratatui::layout::Rect) {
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
                            Span::styled(format!("{} {} ", prefix, checkbox), base_style),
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

        self.list_scrollbar_state =
            ScrollbarState::new(folder_keys.len().max(1)).position(self.scan_selected);
        self.add_click(folder_inner, ClickTarget::ScanList);
        self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::ScanPaths));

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

            let menu_title = Self::styled_title(" Folder Commands - [M] to close ");
            self.add_click(f.area(), ClickTarget::Backdrop { closes: true });
            self.add_click(menu_rect, ClickTarget::Backdrop { closes: false });
            self.add_hint_clicks(&menu_title, menu_rect.x + 1, menu_rect.y, menu_rect.right().saturating_sub(1));
            let menu_block = Block::default().borders(Borders::ALL).title(menu_title);
            let menu_inner = menu_block.inner(menu_rect);
            self.add_click(menu_inner, ClickTarget::FolderMenuList);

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
            self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::FolderMenu));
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

/// Split lines into display rows of at most `width` chars (tabs become 4 spaces; empty lines are kept).
pub(super) fn wrap_rows<'a>(lines: impl Iterator<Item = &'a str>, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut rows = Vec::new();
    for line in lines {
        let chars: Vec<char> = line.replace('\t', "    ").chars().collect();
        if chars.is_empty() {
            rows.push(String::new());
        }
        rows.extend(chars.chunks(width).map(|c| c.iter().collect::<String>()));
    }
    rows
}
