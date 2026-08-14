use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, MouseEvent, MouseEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame, Terminal,
};
use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use tracing::info;

use crate::config::Config;

#[derive(Debug)]
pub enum TreeItem {
    Folder {
        name: String,
        expanded: bool,
        child_count: usize,
    },
    File {
        name: String,
        selected: bool,
    },
    Separator,
}

pub struct App {
    config: Config,
    list_state: ListState,
    selected_item: usize,
    message: String,
    running: bool,
    prime: bool,
    welcome: bool,
    last_mouse_click: Option<Instant>,
    last_mouse_pos: Option<(u16, u16)>,
    last_click_item: Option<usize>,
    list_rect: Option<ratatui::layout::Rect>,
    scroll_offset: usize,
}

impl App {
    pub fn new(config: Config, prime: bool) -> Self {
        let welcome = config.addons.is_empty();
        let mut list_state = ListState::default();
        if !welcome {
            list_state.select(Some(0));
        }
        App {
            config,
            list_state,
            selected_item: 0,
            message: String::new(),
            running: true,
            prime,
            welcome,
            last_mouse_click: None,
            last_mouse_pos: None,
            last_click_item: None,
            list_rect: None,
            scroll_offset: 0,
        }
    }

    fn sync_selection(&mut self, items: &[TreeItem]) {
        if items.is_empty() {
            self.selected_item = 0;
            self.list_state.select(None);
        } else if self.selected_item >= items.len() {
            self.selected_item = items.len().saturating_sub(1);
            self.list_state.select(Some(self.selected_item));
        } else {
            self.list_state.select(Some(self.selected_item));
        }

        let max_scroll = items.len().saturating_sub(self.list_rect.map(|r| r.height as usize).unwrap_or(1));
        if self.scroll_offset > max_scroll {
            self.scroll_offset = max_scroll;
        }
    }

    pub fn get_tree_items(&self) -> Vec<TreeItem> {
        let mut items = Vec::new();

        let folder_names = self.config.get_folder_names();

        for folder_name in &folder_names {
            let is_expanded = self.config.get_folder_expanded(folder_name);
            let child_files = self.config.get_folder_addons(folder_name);
            let child_count = child_files.len();

            items.push(TreeItem::Folder {
                name: folder_name.clone(),
                expanded: is_expanded,
                child_count,
            });

            if is_expanded {
                for (name, selected) in &child_files {
                    items.push(TreeItem::File {
                        name: name.clone(),
                        selected: *selected,
                    });
                }
            }
        }

        let flat_files = self.config.get_flat_addons();

        if !flat_files.is_empty() {
            if !items.is_empty() {
                items.push(TreeItem::Separator);
            }
            items.push(TreeItem::Folder {
                name: "Root".to_string(),
                expanded: true,
                child_count: flat_files.len(),
            });
            for (name, selected) in &flat_files {
                items.push(TreeItem::File {
                    name: name.clone(),
                    selected: *selected,
                });
            }
        }

        items
    }



    pub fn handle_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char('q') => {
                self.running = false;
                self.message = "Exiting...".to_string();
                return;
            }
            KeyCode::Esc => {
                if !self.message.is_empty() {
                    self.message.clear();
                } else {
                    self.running = false;
                    self.message = "Exiting...".to_string();
                }
                return;
            }
            KeyCode::Char('r') => {
                if self.welcome {
                    self.message = "No addons loaded. Import some via CLI first:".to_string();
                } else {
                    let selected = self.config.addons.iter().filter(|(_, a)| a.enabled).count();
                    self.message = format!("Launching uzdoom with {} addons...", selected);
                    self.run_uzdoom();
                }
                return;
            }
            _ => {}
        }

        let items = self.get_tree_items();
        if items.is_empty() {
            return;
        }

        match key {
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected_item > 0 {
                    self.selected_item -= 1;
                }
                if self.selected_item < self.scroll_offset {
                    self.scroll_offset = self.selected_item;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let visible_items = self.list_rect.map(|r| r.height as usize).unwrap_or(1);
                let max_selected = (self.scroll_offset + visible_items).min(items.len());
                if self.selected_item < items.len().saturating_sub(1) {
                    self.selected_item += 1;
                }
                if self.selected_item >= max_selected {
                    self.scroll_offset += 1;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Left => {
                if let Some(item) = items.get(self.selected_item) {
                    if let TreeItem::Folder { name, .. } = item {
                        self.config.set_folder_expanded(name, false);
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Right => {
                if let Some(item) = items.get(self.selected_item) {
                    if let TreeItem::Folder { name, expanded, .. } = item {
                        if !*expanded {
                            self.config.set_folder_expanded(name, true);
                        }
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let item = &items[self.selected_item];
                match item {
                    TreeItem::Folder { name, .. } => {
                        let addons = self.config.get_folder_addons(name);
                        let all_enabled = addons.iter().all(|(_, enabled)| *enabled);
                        let target_enabled = !all_enabled;
                        for (addon_name, _) in addons {
                            if let Some(info) = self.config.addons.get_mut(&addon_name) {
                                info.enabled = target_enabled;
                            }
                        }
                        let expanded = self.config.get_folder_expanded(name);
                        self.config.set_folder_expanded(name, !expanded);
                    }
                    TreeItem::File { name, .. } => {
                        self.config.toggle_addon_by_name(name);
                    }
                    _ => {}
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                let folders: Vec<String> = self.config.get_folder_names();
                for folder in &folders {
                    self.config.set_folder_expanded(folder, true);
                }
                let items = self.get_tree_items();
                if !items.is_empty() {
                    self.list_state.select(Some(items.len() - 1));
                }
            }
            KeyCode::Char('-') => {
                let folders: Vec<String> = self.config.get_folder_names();
                for folder in &folders {
                    self.config.set_folder_expanded(folder, false);
                }
                let items = self.get_tree_items();
                if !items.is_empty() {
                    self.list_state.select(Some(0));
                }
            }
            KeyCode::Char('a') => {
                for name in self.config.addons.keys().cloned().collect::<Vec<_>>() {
                    self.config.toggle_addon_by_name(&name);
                }
            }
            KeyCode::Char('d') => {
                for name in self.config.addons.keys().cloned().collect::<Vec<_>>() {
                    if let Some(info) = self.config.addons.get(&name) {
                        if info.enabled {
                            self.config.toggle_addon_by_name(&name);
                        }
                    }
                }
            }
            KeyCode::Char('w') | KeyCode::Char('W') => {
                if items.is_empty() {
                    return;
                }
                let item = &items[self.selected_item];
                let name = match item {
                    TreeItem::Folder { name, .. } => {
                        self.config.move_folder_up(name);
                        name.clone()
                    }
                    TreeItem::File { name, .. } => {
                        self.config.move_up(name);
                        name.clone()
                    }
                    TreeItem::Separator => return,
                };
                let new_items = self.get_tree_items();
                if let Some(new_idx) = new_items.iter().position(|i| {
                    match (i, &name) {
                        (TreeItem::Folder { name: n, .. }, _) if n == &name => true,
                        (TreeItem::File { name: n, .. }, _) if n == &name => true,
                        _ => false,
                    }
                }) {
                    self.selected_item = new_idx;
                }
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                if items.is_empty() {
                    return;
                }
                let item = &items[self.selected_item];
                let name = match item {
                    TreeItem::Folder { name, .. } => {
                        self.config.move_folder_down(name);
                        name.clone()
                    }
                    TreeItem::File { name, .. } => {
                        self.config.move_down(name);
                        name.clone()
                    }
                    TreeItem::Separator => return,
                };
                let new_items = self.get_tree_items();
                if let Some(new_idx) = new_items.iter().position(|i| {
                    match (i, &name) {
                        (TreeItem::Folder { name: n, .. }, _) if n == &name => true,
                        (TreeItem::File { name: n, .. }, _) if n == &name => true,
                        _ => false,
                    }
                }) {
                    self.selected_item = new_idx;
                }
            }
            KeyCode::Delete => {
                if items.is_empty() {
                    return;
                }
                let item = &items[self.selected_item];
                let message = match item {
                    TreeItem::Folder { name, .. } => {
                        self.config.delete_folder(name);
                        format!("Deleted folder {}", name)
                    }
                    TreeItem::File { name, .. } => {
                        self.config.delete_addon_by_name(name);
                        format!("Deleted {}", name)
                    }
                    TreeItem::Separator => String::new(),
                };
                if !message.is_empty() {
                    self.message = message;
                    if self.selected_item >= items.len() {
                        self.selected_item = items.len().saturating_sub(1);
                    }
                    self.list_state.select(Some(self.selected_item));
                }
            }
            _ => {}
        }
    }

    pub fn handle_mouse(&mut self, event: MouseEvent, list_rect: ratatui::layout::Rect, scroll_offset: usize) {
        let row = event.row;
        let col = event.column;

        if row < list_rect.top() || row > list_rect.bottom() {
            return;
        }

        let items = self.get_tree_items();
        if items.is_empty() {
            return;
        }

        let relative_row = row.saturating_sub(list_rect.top()) as usize;
        let actual_item = relative_row + scroll_offset;
        let actual_item = if actual_item >= items.len() { items.len().saturating_sub(1) } else { actual_item };

        let is_double_click = if let Some(last_click) = self.last_mouse_click {
            let now = Instant::now();
            if now.duration_since(last_click) < Duration::from_millis(500)
                && self.last_mouse_pos == Some((row, col))
                && self.last_click_item == Some(actual_item)
            {
                true
            } else {
                false
            }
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

    pub fn run_uzdoom(&mut self) {
        let selected: Vec<(String, PathBuf)> = self.config.get_ordered_enabled();

        if selected.is_empty() {
            self.message = "No addons selected!".to_string();
            return;
        }

        let mut cmd = if self.prime {
            let mut c = std::process::Command::new("prime-run");
            c.arg("uzdoom");
            c
        } else {
            std::process::Command::new("uzdoom")
        };

        let paths: Vec<&PathBuf> = selected.iter().map(|(_, p)| p).collect();
        cmd.arg("-file");
        for path in &paths {
            cmd.arg(path);
        }

        let cmd_string = if self.prime {
            format!("prime-run uzdoom -file {}",
                paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "))
        } else {
            format!("uzdoom -file {}",
                paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join(" "))
        };

        info!("Executing: {}", cmd_string);

        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        match cmd.spawn() {
            Ok(_child) => {
                self.message = format!("Uzdoom launched with {} addons (detached)", selected.len());
            }
            Err(e) => {
                self.message = format!("Failed to start Uzdoom: {}", e);
            }
        }
    }

    pub fn draw(&mut self, f: &mut Frame, items: &[TreeItem]) {
        self.sync_selection(items);

        let footer_and_msg_height = if self.welcome {
            3
        } else {
            3
        };

        let chunks = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(if self.message.is_empty() { 0 } else { 3 }),
            Constraint::Min(0),
            Constraint::Length(footer_and_msg_height),
        ])
        .split(f.area());

        let tree_block = Block::default().borders(Borders::ALL).title(" Addons (in load order)");
        self.list_rect = Some(tree_block.inner(chunks[2]));

        let mut header_spans = vec![Span::styled(
            " Uzdoom Loader ",
            Style::default()
                .fg(Color::White)
                .bg(Color::Blue)
                .add_modifier(Modifier::BOLD),
        )];

        if !self.welcome {
            header_spans.push(Span::styled(" [R]un ", Style::default().fg(Color::Yellow)));
        }

        header_spans.extend(vec![
            Span::styled(" [↑↓] Navigate ", Style::default().fg(Color::Gray)),
            Span::styled(" [Space/Enter] Toggle ", Style::default().fg(Color::Gray)),
            Span::styled(" [←→] Expand/Collapse Folder ", Style::default().fg(Color::Gray)),
            Span::styled(" [W/S] Move Up/Down ", Style::default().fg(Color::Gray)),
            Span::styled(" [+/-] All Expand/Collapse ", Style::default().fg(Color::Gray)),
            Span::styled(" [A/D] Select All/Deselect All ", Style::default().fg(Color::Gray)),
            Span::styled(" [Del] Delete ", Style::default().fg(Color::Red)),
            Span::styled(" [Q]uit ", Style::default().fg(Color::Red))
        ]);

        let header = Paragraph::new(Line::from(header_spans))
            .block(Block::default().borders(Borders::ALL));
        f.render_widget(header, chunks[0]);

        if !self.message.is_empty() {
            let msg = Paragraph::new(self.message.as_str())
                .block(Block::default().borders(Borders::ALL).title(" Message "))
                .style(Style::default().fg(Color::Yellow));
            f.render_widget(msg, chunks[1]);
        }

        let list_items: Vec<ListItem> = if self.welcome && items.is_empty() {
            vec![
                ListItem::new(Span::styled(
                    " No addons loaded yet. Import some with:",
                    Style::default().fg(Color::Yellow),
                )),
                ListItem::new(Span::styled(
                    " uzdoom-loader /path/to/addon1.pk3 /path/to/addon2.pk3",
                    Style::default().fg(Color::Green),
                )),
                ListItem::new(Span::styled("", Style::default())),
                ListItem::new(Span::styled(
                    " Then re-run the app to see the tree.",
                    Style::default().fg(Color::Yellow),
                )),
            ]
        } else {
            items
                .iter()
                .enumerate()
                .map(|(idx, item)| {
                    let is_selected = idx == self.selected_item;
                    let prefix = if is_selected { "▸ " } else { "  " };

                    let (text, style) = match item {
                        TreeItem::Folder { name, expanded, child_count, .. } => {
                            let icon = if *expanded { "▼" } else { "▶" };
                            let text = format!("{} {} ({})", icon, name, child_count);
                            let style = if is_selected {
                                Style::default()
                                    .fg(Color::Yellow)
                                    .add_modifier(Modifier::BOLD)
                            } else {
                                Style::default().fg(Color::Cyan)
                            };
                            (format!("{}{}", prefix, text), style)
                        }
                        TreeItem::File { name, selected, .. } => {
                            let checkbox = if *selected { "[x]" } else { "[ ]" };
                            let text = format!("{} {} {}", prefix, checkbox, name);
                            let style = if is_selected {
                                if *selected {
                                    Style::default()
                                        .fg(Color::Yellow)
                                        .add_modifier(Modifier::BOLD)
                                } else {
                                    Style::default()
                                        .fg(Color::Red)
                                        .add_modifier(Modifier::BOLD)
                                }
                            } else if *selected {
                                Style::default().fg(Color::Green)
                            } else {
                                Style::default().fg(Color::DarkGray)
                            };
                            (text, style)
                        }
                        TreeItem::Separator => {
                            (format!("{}───────────", prefix), Style::default().fg(Color::DarkGray))
                        }
                    };
                    ListItem::new(Span::styled(text, style))
                })
                .collect()
        };

        let list = List::new(list_items).block(tree_block);
        f.render_stateful_widget(list, chunks[2], &mut self.list_state);

        let footer_text = if self.welcome {
            " No addons loaded - use CLI to import addons, then re-run".to_string()
        } else {
            format!(
                " Selected: {}/{} addons  |  Press R to run, Delete to remove, Q to quit, or use mouse ",
                self.config.selected_count(),
                self.config.total_count()
            )
        };
        let footer = Paragraph::new(footer_text).block(Block::default().borders(Borders::ALL));
        f.render_widget(footer, chunks[3]);
    }
}

pub fn run_tui(config: Config, prime: bool, config_file: &Path) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(config, prime);

    loop {
        terminal.draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })?;

        let list_rect = match app.list_rect {
            Some(rect) => rect,
            None => continue,
        };

        if !event::poll(std::time::Duration::from_millis(16))? {
            continue;
        }

        match event::read()? {
            Event::Key(key) => {
                if key.code == KeyCode::Esc && app.message.is_empty() {
                    break;
                }

                if key.code == KeyCode::Enter && !app.message.is_empty() {
                    app.message.clear();
                    continue;
                }

                app.handle_key(key.code);
            }
            Event::Mouse(mouse) => {
                match mouse.kind {
                    MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                        let mouse_row = mouse.row as usize;
                        if mouse_row >= list_rect.top() as usize && mouse_row <= list_rect.bottom() as usize {
                            let visible_items = list_rect.height as usize;
                            if mouse.kind == MouseEventKind::ScrollDown {
                                if app.selected_item < app.get_tree_items().len() - 1 {
                                    app.selected_item += 1;
                                }
                                if app.selected_item >= app.scroll_offset + visible_items {
                                    app.scroll_offset += 1;
                                }
                                app.list_state.select(Some(app.selected_item));
                            } else if mouse.kind == MouseEventKind::ScrollUp {
                                if app.selected_item > 0 {
                                    app.selected_item -= 1;
                                }
                                if app.selected_item < app.scroll_offset {
                                    app.scroll_offset -= 1;
                                }
                                app.list_state.select(Some(app.selected_item));
                            }
                        }
                    }
                    MouseEventKind::Down(_) => {
                        app.handle_mouse(mouse, list_rect, app.scroll_offset);
                    }
                    _ => {}
                }
            }
            _ => {}
        }

        if !app.running {
            break;
        }
    }

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
    )?;
    terminal.show_cursor()?;

    app.config.save(config_file)?;
    Ok(())
}
