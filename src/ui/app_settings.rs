//! App Settings (`,`): how the loader itself behaves (`Config::preferences`). What the game is started with is in
//! Launch Options. A change takes effect at once.

use super::*;
use crate::config::{AfterLaunch, FolderNames};

/// One row: name, value and what it means.
struct Row {
    name: &'static str,
    value: &'static str,
    help: &'static str,
}

const ROWS: usize = 7;

/// Folder names as the addon list shows them.
pub(super) struct FolderLabels {
    names: FolderNames,
    /// `Config::shared_folder`, left out of the names.
    shared: Option<PathBuf>,
}

impl FolderLabels {
    pub(super) fn of(config: &Config) -> Self {
        let names = config.preferences.folder_names;
        let shared = if names == FolderNames::Short { config.shared_folder() } else { None };
        FolderLabels { names, shared }
    }

    pub(super) fn label(&self, folder: &str) -> String {
        let path = Path::new(folder);
        let name = match self.names {
            FolderNames::Short => self.shared.as_ref().and_then(|s| path.strip_prefix(s).ok()).map(|p| p.to_string_lossy()),
            FolderNames::Last => path.file_name().map(|n| n.to_string_lossy()),
            FolderNames::Full => None,
        };
        name.map_or_else(|| display_path(folder), |n| n.into_owned())
    }
}

impl App {
    pub(super) fn action_app_settings(&mut self) {
        self.popup = Some(Popup::AppSettings(0));
    }

    fn app_setting_rows(&self) -> [Row; ROWS] {
        let prefs = &self.config.preferences;
        let on_off = |on: bool| if on { "On" } else { "Off" };
        [
            Row {
                name: "Folder names",
                value: match prefs.folder_names {
                    FolderNames::Short => "Without the shared path",
                    FolderNames::Full => "Full path",
                    FolderNames::Last => "Last folder only",
                },
                help: "How the addon list names folders. The one under the cursor always shows its full path.",
            },
            Row {
                name: "After starting the game",
                value: match prefs.after_launch {
                    AfterLaunch::Console => "Show the Console",
                    AfterLaunch::Stay => "Stay on the tab",
                    AfterLaunch::Quit => "Quit the loader",
                },
                help: "Quitting leaves the game running, but the history then can't record when or how it ended. The \
                       loader stays open when there is something to tell you about the launch.",
            },
            Row {
                name: "Check my last save before playing",
                value: on_off(prefs.check_save),
                help: "Warn when the newest save won't load with the enabled addons.",
            },
            Row {
                name: "Look for new addons at startup",
                value: on_off(prefs.scan_at_start),
                help: "Off starts faster with big or slow drives. Rescan Mod Folders in the menu (M) looks for them any time.",
            },
            Row {
                name: "Suggest paths while typing",
                value: on_off(self.config.settings.show_suggestions),
                help: "When adding files and folders. Tab switches it there too.",
            },
            Row {
                name: "Mouse",
                value: on_off(prefs.mouse),
                help: "Off lets the terminal select and copy text (with it on, most terminals do that with Shift held).",
            },
            Row {
                name: "Faster scrolling",
                value: on_off(prefs.fast_wheel),
                help: "The quicker you turn the mouse wheel, the further each step scrolls.",
            },
        ]
    }

    /// The next or previous value of a row.
    pub(super) fn change_app_setting(&mut self, row: usize, step: isize) {
        fn turn<T: Copy + PartialEq>(values: &[T], value: &mut T, step: isize) {
            let at = values.iter().position(|v| v == value).unwrap_or(0) as isize;
            *value = values[(at + step).rem_euclid(values.len() as isize) as usize];
        }
        let prefs = &mut self.config.preferences;
        match row {
            0 => turn(&[FolderNames::Short, FolderNames::Full, FolderNames::Last], &mut prefs.folder_names, step),
            1 => turn(&[AfterLaunch::Console, AfterLaunch::Stay, AfterLaunch::Quit], &mut prefs.after_launch, step),
            2 => prefs.check_save = !prefs.check_save,
            3 => prefs.scan_at_start = !prefs.scan_at_start,
            4 => self.config.settings.show_suggestions = !self.config.settings.show_suggestions,
            5 => prefs.mouse = !prefs.mouse,
            _ => prefs.fast_wheel = !prefs.fast_wheel,
        }
    }

    pub(super) fn handle_app_settings_key(&mut self, key: KeyCode, row: usize) {
        match key {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char(',') => self.popup = None,
            KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => self.popup = Some(Popup::AppSettings((row + ROWS - 1) % ROWS)),
            KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => self.popup = Some(Popup::AppSettings((row + 1) % ROWS)),
            KeyCode::Left => self.change_app_setting(row, -1),
            KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ') => self.change_app_setting(row, 1),
            _ => {}
        }
    }

    /// A click on a row selects it and changes its value.
    pub(super) fn click_app_setting(&mut self, row: usize) {
        self.popup = Some(Popup::AppSettings(row));
        self.change_app_setting(row, 1);
    }

    pub(super) fn render_app_settings(&mut self, f: &mut Frame, selected: usize) {
        let rows = self.app_setting_rows();
        let width = f.area().width.min(APP_SETTINGS_WIDTH);
        let text_width = width.saturating_sub(4) as usize;
        // As tall as the longest explanation, so that it doesn't jump.
        let help_height = rows.iter().map(|r| super::scroll_text::wrap_rows([r.help].into_iter(), text_width).len()).max();
        let height = ROWS as u16 + help_height.unwrap_or(0) as u16 + 3;
        let rect = f.area().centered(Constraint::Length(width), Constraint::Length(height));
        f.render_widget(ClearRect::new(rect), rect);
        self.add_click(f.area(), ClickTarget::Backdrop { closes: true });
        self.add_click(rect, ClickTarget::Backdrop { closes: false });
        let title = Self::styled_title(" App Settings - [↑↓]Choose [←→]Change [Esc]Close ");
        self.add_hint_clicks(&title, rect.x + 1, rect.y, rect.right().saturating_sub(1));
        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(rect);
        f.render_widget(block, rect);

        let [list, _, help_area] =
            Layout::vertical([Constraint::Length(ROWS as u16), Constraint::Length(1), Constraint::Min(0)]).areas(inner);
        let name_width = rows.iter().map(|r| r.name.chars().count()).max().unwrap_or(0);
        for (i, row) in rows.iter().enumerate() {
            let area = Rect { y: list.y + i as u16, height: 1, ..list }.intersection(list);
            let (value, style) = if i == selected {
                (format!("◀ {} ▶", row.value), Style::reset().fg(COLOR_SELECTION).add_modifier(MODIFIER_BOLD))
            } else {
                (format!("  {}", row.value), Style::reset())
            };
            let marker = if i == selected { "▸" } else { " " };
            f.render_widget(Paragraph::new(format!("{} {:<name_width$}   {}", marker, row.name, value)).style(style), area);
            self.add_click(area, ClickTarget::AppSetting(i));
        }
        let help = super::scroll_text::wrap_rows([rows[selected].help].into_iter(), text_width);
        let help_area = Rect { x: help_area.x + 1, width: help_area.width.saturating_sub(2), ..help_area }.intersection(help_area);
        f.render_widget(Paragraph::new(help).style(Style::reset().fg(COLOR_WELCOME_TEXT)), help_area);
    }
}
