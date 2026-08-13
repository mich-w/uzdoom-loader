use clap::Parser;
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
    widgets::{Block, Borders, Paragraph},
    Frame, Terminal,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, create_dir_all},
    io,
    path::{Path, PathBuf},
    process::Command,
};
use tracing::{debug, error, info, warn};

// ── CLI ──────────────────────────────────────────────────────────────────────

#[derive(Parser)]
#[command(name = "uzdoom-loader", about = "Uzdoom addon manager")]
struct AppArgs {
    /// WAD/PK3 files to import on first run
    #[arg(num_args = 0..)]
    files: Vec<PathBuf>,

    /// Run uzdoom with selected addons (prime for GPU)
    #[arg(long)]
    prime: bool,

    /// Config file path (default: ./uzdoom-loader.json)
    #[arg(long, short)]
    config: Option<PathBuf>,
}

// ── Config ───────────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
struct Config {
    folders: BTreeMap<String, FolderInfo>,
    addons: BTreeMap<String, bool>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            folders: BTreeMap::new(),
            addons: BTreeMap::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct FolderInfo {
    path: String,
    expanded: bool,
}

impl Config {
    fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(s) => {
                match serde_json::from_str::<Self>(&s) {
                    Ok(config) => {
                        info!("Config loaded from {}", path.display());
                        config
                    }
                    Err(e) => {
                        warn!("Failed to parse config: {}, using default", e);
                        Config::default()
                    }
                }
            }
            Err(e) => {
                warn!("Config file not found at {}, using default: {}", path.display(), e);
                Config::default()
            }
        }
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().unwrap();
        create_dir_all(dir)?;
        let data = serde_json::to_string_pretty(self)?;
        fs::write(path, &data)?;
        info!("Config saved to {}", path.display());
        Ok(())
    }

    fn selected_count(&self) -> usize {
        self.addons.values().filter(|&&x| x).count()
    }

    fn total_count(&self) -> usize {
        self.addons.len()
    }
}

// ── Scanning ─────────────────────────────────────────────────────────────────

fn is_wad_pk3(path: &Path) -> bool {
    if let Some(ext) = path.extension() {
        let ext = ext.to_string_lossy().to_lowercase();
        ext == "wad" || ext == "pk3"
    } else {
        false
    }
}

fn scan_folder(path: &Path, base_prefix: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut result: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    debug!("Scanning folder: {} with prefix: {}", path.display(), base_prefix);

    let walker = walkdir::WalkDir::new(path)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| !is_hidden(e))
        .filter_map(|e| e.ok());

    for entry in walker {
        let file_path = entry.path();
        if file_path.is_file() && is_wad_pk3(file_path) {
            let rel_path = file_path.strip_prefix(path).expect("prefix is parent");
            let full_key = format!("{}/{}", base_prefix, rel_path.display());
            let mut parts = rel_path.components();

            if let Some(_) = parts.next() {
                let folder_key = match parts.next() {
                    Some(comp) => comp.as_os_str().to_string_lossy().to_string(),
                    None => String::new(),
                };

                result.entry(folder_key).or_default().insert(full_key);
            }
        }
    }

    debug!("Scan found {} entries in {}", result.len(), path.display());
    result
}

fn is_hidden(entry: &walkdir::DirEntry) -> bool {
    entry.file_name().to_str().map(|s| s.starts_with('.')).unwrap_or(false)
}

fn import_files(args: &AppArgs) -> Config {
    let mut config = Config::default();

    let mut base_folders: Vec<&Path> = Vec::new();

    for file in &args.files {
        if let Some(parent) = file.parent() {
            let rel_parent = parent.strip_prefix(".").unwrap_or(parent);
            let folder_key = rel_parent.display().to_string();

            info!("Processing file: {}", file.display());
            info!("Parent folder key: {}", folder_key);

            if !base_folders.contains(&parent) {
                base_folders.push(parent);
            }

            let file_name = file
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let rel_path = rel_parent.join(&file_name).display().to_string();

            config.addons.insert(rel_path.clone(), true);
            info!("  Added addon: {} (selected)", rel_path);

            config.folders.entry(folder_key.clone()).or_insert_with(|| FolderInfo {
                path: folder_key,
                expanded: true,
            });
        }
    }

    for folder in &base_folders {
        let rel_folder = folder.strip_prefix(".").unwrap_or(folder);
        let folder_key = rel_folder.display().to_string();

        info!("Scanning base folder: {}", folder.display());

        let contents = scan_folder(folder, &folder_key);
        for (subfolder, files) in contents {
            let full_folder = if subfolder.is_empty() {
                folder_key.clone()
            } else {
                format!("{}/{}", folder_key, subfolder)
            };

            config.folders.entry(full_folder.clone()).or_insert_with(|| FolderInfo {
                path: full_folder,
                expanded: true,
            });

            for file in files {
                config.addons.entry(file).or_insert(false);
            }
        }
    }

    info!(
        "Import complete: {} addons from {} folders",
        config.total_count(),
        config.folders.len()
    );

    config
}

// ── TUI ──────────────────────────────────────────────────────────────────────

struct App {
    config: Config,
    selected_item: usize,
    message: String,
    running: bool,
    prime: bool,
}

impl App {
    fn new(config: Config, prime: bool) -> Self {
        App {
            config,
            selected_item: 0,
            message: String::new(),
            running: true,
            prime,
        }
    }

    fn get_tree_items(&self) -> Vec<TreeItem> {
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

    fn handle_key(&mut self, key: KeyCode) {
        let items = self.get_tree_items();
        if items.is_empty() {
            return;
        }

        match key {
            KeyCode::Char('q') => {
                self.running = false;
                self.message = "Exiting...".to_string();
            }
            KeyCode::Esc => {
                if !self.message.is_empty() {
                    self.message.clear();
                } else {
                    self.running = false;
                    self.message = "Exiting...".to_string();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected_item > 0 {
                    self.selected_item -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected_item < items.len().saturating_sub(1) {
                    self.selected_item += 1;
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let item = &items[self.selected_item];
                match item {
                    TreeItem::Folder { expanded, .. } => {
                        let folder_name = match item {
                            TreeItem::Folder { name, .. } => name.clone(),
                            _ => unreachable!(),
                        };
                        self.config.folders.entry(folder_name)
                            .and_modify(|f| f.expanded = !*expanded);
                    }
                    TreeItem::File { selected, .. } => {
                        let name = match item {
                            TreeItem::File { name, .. } => name.clone(),
                            _ => unreachable!(),
                        };
                        self.config.addons.insert(name.clone(), !*selected);
                    }
                    _ => {}
                }
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                for (_, folder) in self.config.folders.iter_mut() {
                    folder.expanded = true;
                }
            }
            KeyCode::Char('-') => {
                for (_, folder) in self.config.folders.iter_mut() {
                    folder.expanded = false;
                }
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
            KeyCode::Char('r') => {
                self.running = false;
                self.message = "Running Uzdoom...".to_string();
                self.run_uzdoom();
            }
            _ => {}
        }
    }

    fn run_uzdoom(&mut self) {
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
            let mut c = Command::new("prime-run");
            c.arg("uzdoom");
            c
        } else {
            Command::new("uzdoom")
        };

        for addon_path in &selected {
            cmd.arg(addon_path);
        }

        let file_names: Vec<String> = selected
            .iter()
            .map(|p| {
                Path::new(p)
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

    fn draw(&self, f: &mut Frame, items: &[TreeItem]) {
        let chunks = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(3),
            Constraint::Length(2),
        ])
        .split(f.area());

        let header = Paragraph::new(Line::from(vec![
            Span::styled(
                " Uzdoom Loader ",
                Style::default()
                    .fg(Color::White)
                    .bg(Color::Blue)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" [R]un ", Style::default().fg(Color::Yellow)),
            Span::styled(" [↑↓] Navigate ", Style::default().fg(Color::Gray)),
            Span::styled(" [Space/Enter] Toggle ", Style::default().fg(Color::Gray)),
            Span::styled(" [+-] Expand/Collapse ", Style::default().fg(Color::Gray)),
            Span::styled(" [A/D] Select All/Deselect All ", Style::default().fg(Color::Gray)),
            Span::styled(" [Q]uit ", Style::default().fg(Color::Red)),
        ]))
        .block(Block::default().borders(Borders::ALL));
        f.render_widget(header, chunks[0]);

        let tree_block = Block::default().borders(Borders::ALL).title(" Addons ");
        let mut tree_lines: Vec<Line> = Vec::new();

        for (idx, item) in items.iter().enumerate() {
            let is_selected = idx == self.selected_item;
            let prefix = if is_selected { "▸ " } else { "  " };

            match item {
                TreeItem::Folder {
                    name,
                    expanded,
                    child_count,
                } => {
                    let icon = if *expanded { "▼" } else { "▶" };
                    let text = format!("{} {} ({})", icon, name, child_count);
                    let style = if is_selected {
                        Style::default()
                            .fg(Color::Yellow)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::Cyan)
                    };
                    tree_lines.push(Line::from(Span::styled(
                        format!("{}{}", prefix, text),
                        style,
                    )));
                }
                TreeItem::File { name, selected } => {
                    let checkbox = if *selected { "[x]" } else { "[ ]" };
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
                    tree_lines.push(Line::from(Span::styled(
                        format!("{} {} {}", prefix, checkbox, name),
                        style,
                    )));
                }
                TreeItem::Separator => {
                    tree_lines.push(Line::from(Span::styled(
                        "───────────",
                        Style::default().fg(Color::DarkGray),
                    )));
                }
            }
        }

        let tree = Paragraph::new(tree_lines).block(tree_block);
        f.render_widget(tree, chunks[1]);

        let footer_text = format!(
            " Selected: {}/{} addons  |  Press R to run or Q to quit",
            self.config.selected_count(),
            self.config.total_count()
        );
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

#[derive(Debug)]
enum TreeItem {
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

// ── Main ─────────────────────────────────────────────────────────────────────

fn config_path(args: &AppArgs) -> PathBuf {
    if let Some(path) = &args.config {
        path.clone()
    } else {
        std::env::current_dir().unwrap_or_default().join("uzdoom-loader.json")
    }
}

fn is_tty() -> bool {
    atty::is(atty::Stream::Stdout)
}

fn main() -> io::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = AppArgs::parse();
    let config_file = config_path(&args);

    info!(
        "Starting uzdoom-loader (prime={}, files={})",
        args.prime,
        args.files.len()
    );

    let config = if !args.files.is_empty() {
        let new_config = import_files(&args);
        new_config.save(&config_file)?;
        new_config
    } else if config_file.exists() {
        Config::load(&config_file)
    } else {
        Config::default()
    };

    if config.addons.is_empty() {
        error!("No addons configured");
        eprintln!("No addons configured. Import some first:");
        eprintln!("  uzdoom-loader /path/to/addon1.pk3 /path/to/addon2.pk3");
        return Ok(());
    }

    if args.prime {
        info!("Running in prime mode");
        launch_uzdoom(&config, true);
        return Ok(());
    }

    if !is_tty() {
        warn!("Not running in a TTY, printing config instead of starting TUI");
        info!("Config contents:");
        let selected: Vec<_> = config
            .addons
            .iter()
            .filter(|(_, &s)| s)
            .map(|(k, _)| k)
            .collect();
        eprintln!("\nSelected addons:");
        for addon in &selected {
            eprintln!("  [x] {}", addon);
        }
        let deselected: Vec<_> = config
            .addons
            .iter()
            .filter(|(_, &s)| !s)
            .map(|(k, _)| k)
            .collect();
        if !deselected.is_empty() {
            eprintln!("\nDeselected addons:");
            for addon in &deselected {
                eprintln!("  [ ] {}", addon);
            }
        }
        eprintln!("\nFolders:");
        for (name, info) in &config.folders {
            eprintln!("  {} (expanded={})", name, info.expanded);
        }
        eprintln!("\nUse --prime to launch uzdoom");
        return Ok(());
    }

    // TUI mode
    info!("Starting TUI");
    let result = run_tui(config, args.prime, &config_file);
    if let Err(e) = &result {
        error!("TUI error: {}", e);
    } else {
        info!("TUI exited normally");
    }
    result
}

fn run_tui(config: Config, prime: bool, config_file: &Path) -> io::Result<()> {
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

fn launch_uzdoom(config: &Config, prime: bool) {
    let mut cmd = if prime {
        let mut c = Command::new("prime-run");
        c.arg("uzdoom");
        c
    } else {
        Command::new("uzdoom")
    };

    let selected: Vec<String> = config
        .addons
        .iter()
        .filter(|(_, &selected)| selected)
        .map(|(path, _)| path.clone())
        .collect();

    for addon_path in &selected {
        cmd.arg(addon_path);
    }

    let file_names: Vec<String> = selected
        .iter()
        .map(|p| {
            Path::new(p)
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

    info!("Launching: {:?}", cmd);

    let mut child = cmd.spawn().expect("Failed to start Uzdoom");
    let status = child.wait().expect("Failed to wait for Uzdoom");
    info!("Uzdoom exited with status: {}", status);
}
