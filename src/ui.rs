use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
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
    path::Path,
};
use tracing::{debug, error, info};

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
    }

    pub fn get_tree_items(&self) -> Vec<TreeItem> {
        let mut items = Vec::new();

        let mut folder_names: Vec<String> = Vec::new();
        for folder_key in self.config.folders.keys() {
            if *folder_key != "__flat__" {
                folder_names.push(folder_key.clone());
            }
        }

        for folder_name in &folder_names {
            let folder_info = &self.config.folders[folder_name];
            let is_expanded = folder_info.expanded;

            let child_files: Vec<String> = self
                .config
                .addons
                .keys()
                .filter(|k| {
                    let start = format!("{}/", folder_name);
                    k.starts_with(&start)
                })
                .cloned()
                .collect();

            let child_count = child_files.len();
            items.push(TreeItem::Folder {
                name: folder_name.clone(),
                expanded: is_expanded,
                child_count,
            });

            if is_expanded {
                for child in &child_files {
                    let selected = self.config.addons[child];
                    items.push(TreeItem::File {
                        name: child.clone(),
                        selected,
                    });
                }
            }
        }

        let flat_files: Vec<String> = self
            .config
            .addons
            .keys()
            .filter(|k| !k.contains('/'))
            .cloned()
            .collect();

        if !flat_files.is_empty() {
            if !items.is_empty() {
                items.push(TreeItem::Separator);
            }
            items.push(TreeItem::Folder {
                name: "__flat__".to_string(),
                expanded: true,
                child_count: flat_files.len(),
            });
            for file in &flat_files {
                let selected = self.config.addons[file];
                items.push(TreeItem::File {
                    name: file.clone(),
                    selected,
                });
            }
        }

        items
    }

    pub fn handle_key(&mut self, key: KeyCode) {
        // Handle quit/exit first (always available)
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
                    self.running = false;
                    self.message = "Running Uzdoom...".to_string();
                    self.run_uzdoom();
                }
                return;
            }
            _ => {}
        }

        // Remaining keys need tree items
        let items = self.get_tree_items();
        if items.is_empty() {
            return;
        }

        match key {
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected_item > 0 {
                    self.selected_item -= 1;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected_item < items.len().saturating_sub(1) {
                    self.selected_item += 1;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Left => {
                if let Some(item) = items.get(self.selected_item) {
                    if let TreeItem::Folder { name, .. } = item {
                        self.config.folders.entry(name.clone())
                            .and_modify(|f| f.expanded = false);
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Right => {
                if let Some(item) = items.get(self.selected_item) {
                    if let TreeItem::Folder { name, expanded, .. } = item {
                        if !*expanded {
                            self.config.folders.entry(name.clone())
                                .and_modify(|f| f.expanded = true);
                        }
                    }
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let item = &items[self.selected_item];
                match item {
                    TreeItem::Folder { expanded, name, .. } => {
                        self.config.folders.entry(name.clone())
                            .and_modify(|f| f.expanded = !*expanded);
                    }
                    TreeItem::File { selected, name, .. } => {
                        self.config.addons.insert(name.clone(), !*selected);
                    }
                    _ => {}
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                for (_, folder) in self.config.folders.iter_mut() {
                    folder.expanded = true;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Char('-') => {
                for (_, folder) in self.config.folders.iter_mut() {
                    folder.expanded = false;
                }
                self.list_state.select(Some(self.selected_item));
            }
            KeyCode::Char('a') => {
                let keys: Vec<String> = self.config.addons.keys().cloned().collect();
                for key in keys {
                    self.config.addons.insert(key, true);
                }
            }
            KeyCode::Char('d') => {
                let keys: Vec<String> = self.config.addons.keys().cloned().collect();
                for key in keys {
                    self.config.addons.insert(key, false);
                }
            }
            _ => {}
        }
    }

    pub fn run_uzdoom(&mut self) {
        let selected: Vec<String> = self
            .config
            .addons
            .iter()
            .filter(|(_, &selected)| selected)
            .map(|(path, _)| path.clone())
            .collect();

        info!("Running uzdoom with {} selected addons", selected.len());

        if selected.is_empty() {
            self.message = "No addons selected!".to_string();
            error!("No addons selected for uzdoom");
            return;
        }

        let mut cmd = if self.prime {
            let mut c = std::process::Command::new("prime-run");
            c.arg("uzdoom");
            c
        } else {
            std::process::Command::new("uzdoom")
        };

        for addon_path in &selected {
            cmd.arg(addon_path);
        }

        let file_names: Vec<String> = selected
            .iter()
            .map(|p| {
                std::path::Path::new(p)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();

        cmd.arg("-file");
        for name in file_names {
            cmd.arg(&name);
        }

        debug!("Executing: {:?}", cmd);

        let output = cmd.output();

        match output {
            Ok(output) => {
                if !output.status.success() {
                    self.message = format!(
                        "Uzdoom exited with code: {}",
                        output.status.code().unwrap_or(-1)
                    );
                    error!("Uzdoom exited with code: {}", output.status.code().unwrap_or(-1));
                    if !output.stdout.is_empty() {
                        debug!("stdout: {}", String::from_utf8_lossy(&output.stdout));
                    }
                    if !output.stderr.is_empty() {
                        debug!("stderr: {}", String::from_utf8_lossy(&output.stderr));
                    }
                } else {
                    self.message = "Uzdoom exited successfully!".to_string();
                    info!("Uzdoom exited successfully");
                }
            }
            Err(e) => {
                self.message = format!("Failed to start Uzdoom: {}", e);
                error!("Failed to start Uzdoom: {}", e);
            }
        }
    }

    pub fn draw(&mut self, f: &mut Frame, items: &[TreeItem]) {
        self.sync_selection(items);

        let chunks = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(3),
            Constraint::Length(2),
        ])
        .split(f.area());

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
            Span::styled(" [+/-] All Expand/Collapse ", Style::default().fg(Color::Gray)),
            Span::styled(" [A/D] Select All/Deselect All ", Style::default().fg(Color::Gray)),
            Span::styled(" [Q]uit ", Style::default().fg(Color::Red)),
        ]);

        let header = Paragraph::new(Line::from(header_spans))
            .block(Block::default().borders(Borders::ALL));
        f.render_widget(header, chunks[0]);

        let tree_block = Block::default().borders(Borders::ALL).title(" Addons ");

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
        f.render_stateful_widget(list, chunks[1], &mut self.list_state);

        let footer_text = if self.welcome {
            " No addons loaded - use CLI to import addons, then re-run".to_string()
        } else {
            format!(
                " Selected: {}/{} addons  |  Press R to run or Q to quit",
                self.config.selected_count(),
                self.config.total_count()
            )
        };
        let footer = Paragraph::new(footer_text).block(Block::default().borders(Borders::ALL));
        f.render_widget(footer, chunks[2]);

        if !self.message.is_empty() {
            let msg = Paragraph::new(self.message.as_str())
                .block(Block::default().borders(Borders::ALL).title(" Message "))
                .style(Style::default().fg(Color::Yellow));
            f.render_widget(msg, chunks[3]);
        }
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

        if !event::poll(std::time::Duration::from_millis(16))? {
            continue;
        }

        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if key.code == KeyCode::Esc && app.message.is_empty() {
                    break;
                }

                if key.code == KeyCode::Enter && !app.message.is_empty() {
                    app.message.clear();
                    continue;
                }

                if !app.message.is_empty() {
                    continue;
                }

                app.handle_key(key.code);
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
