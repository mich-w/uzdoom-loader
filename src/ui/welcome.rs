//! Welcome screen of the Addons tab while there are no addons: the steps from nothing to a running game,
//! with what is already in place.

use super::*;
use crate::iwad::{find_iwads, short_title, Iwad};

/// What the welcome screen found out, checked again every `WELCOME_CHECK_MS` (the user may be copying an
/// IWAD or installing the engine meanwhile).
pub(super) struct WelcomeCheck {
    at: Instant,
    iwads: Vec<Iwad>,
    /// IWADs somewhere under the scan paths (`folders`): searched only when those change.
    in_folders: Vec<Iwad>,
    folders: Vec<PathBuf>,
}

/// Step 2 of the welcome screen: the IWAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IwadStep {
    /// Set in Launch Options.
    Chosen(String),
    /// Set in Launch Options, but the file isn't there.
    ChosenMissing(String),
    /// None set; these were found (titles).
    Found(Vec<String>),
    None,
}

/// The welcome text, one line each. `[X]` are keys. `folders`: scan paths, which have no addons.
pub fn welcome_lines(engine: &str, engine_found: bool, iwad: &IwadStep, folders: &[String]) -> Vec<String> {
    let mut lines = vec![
        "This app starts Doom with the mods (addons) you tick, in the order you set.".to_string(),
        String::new(),
        "Getting started".to_string(),
        if engine_found {
            format!("  ✓ 1. Game: {}", engine)
        } else {
            format!("  ✗ 1. Game: {} not found. Install it, or pick another with [E]", engine)
        },
    ];
    match iwad {
        IwadStep::Chosen(title) => lines.push(format!("  ✓ 2. Base game (IWAD): {}", title)),
        IwadStep::ChosenMissing(file) => {
            lines.push(format!("  ✗ 2. Base game (IWAD): {} is missing. Pick another with [E]", file))
        }
        IwadStep::Found(titles) => {
            let more = if titles.len() > 1 { format!(" and {} more", titles.len() - 1) } else { String::new() };
            lines.push(format!("  ✓ 2. Base game (IWAD): found {}{}; [E] picks the one to play", titles[0], more));
        }
        IwadStep::None => {
            lines.push("  ✗ 2. Base game (IWAD): none found. Put DOOM2.WAD, or the free".to_string());
            let place = if cfg!(windows) { "next to the game" } else { "in ~/.local/share/games/doom" };
            lines.push(format!("       freedoom2.wad, {} and pick it with [E]", place));
        }
    }
    lines.push(match folders {
        [] => "  ▸ 3. Add the folder with your mods: [P]".to_string(),
        [one] => format!("  ▸ 3. No mods in {}. Add another folder: [P]", one),
        many => format!("  ▸ 3. No mods in your {} folders. Add another one: [P]", many.len()),
    });
    lines.extend(
        [
            "    4. Tick the addons you want: [Space], or click the box",
            "    5. Play: [R]",
            "",
            "Keys in [brackets] can be clicked too. [H] lists all keys, [M] is the menu.",
            "",
            "Played before? [I] imports the addons from a launch command, a script or",
            "the last game's log. [L] lists past launches and saves, and what each needs.",
            "From a shell: uzdoom-loader --folder ~/doom/mods  /path/to/addon.pk3",
        ]
        .map(String::from),
    );
    lines
}

impl App {
    fn check_welcome(&mut self) {
        let folders: Vec<PathBuf> = self.config.folders.keys().map(PathBuf::from).collect();
        let due = match &self.welcome {
            Some(check) => check.folders != folders || check.at.elapsed() >= Duration::from_millis(WELCOME_CHECK_MS),
            None => true,
        };
        if !due {
            return;
        }
        let in_folders = match self.welcome.take() {
            Some(check) if check.folders == folders => check.in_folders,
            _ if folders.is_empty() => Vec::new(),
            _ => find_iwads(&folders, None),
        };
        let mut iwads = find_iwads(&[], self.engine_dir());
        for iwad in &in_folders {
            if iwad.path.is_file() && !iwads.contains(iwad) {
                iwads.push(iwad.clone());
            }
        }
        self.welcome = Some(WelcomeCheck { at: Instant::now(), iwads, in_folders, folders });

        if !self.exec_available().0 {
            if self.exec_override.is_none() && self.config.settings.executable.trim().is_empty() {
                self.default_exec = crate::utils::auto_detect_game_exec();
            }
            self.exec_status.0.clear(); // look again
        }
    }

    fn iwad_step(&self) -> IwadStep {
        let chosen = self.config.settings.iwad.trim();
        if !chosen.is_empty() {
            // A bare name is looked up by the engine itself.
            return if !crate::platform::is_path(chosen) || run::iwad_file(chosen).is_some() {
                IwadStep::Chosen(Iwad::short_name(Path::new(chosen)))
            } else {
                IwadStep::ChosenMissing(display_path(chosen))
            };
        }
        match &self.welcome {
            Some(check) if !check.iwads.is_empty() => {
                IwadStep::Found(check.iwads.iter().map(|i| short_title(&i.title).to_string()).collect())
            }
            _ => IwadStep::None,
        }
    }

    /// Draw the welcome text in `area`, its keys clickable.
    pub(super) fn render_welcome(&mut self, f: &mut Frame, area: Rect) {
        self.check_welcome();
        let (engine_found, engine) = self.exec_available();
        let folders: Vec<String> = self.config.folders.keys().map(|path| display_path(path)).collect();
        let lines: Vec<Line> = welcome_lines(&engine, engine_found, &self.iwad_step(), &folders)
            .iter()
            .map(|text| {
                let style = Style::reset();
                let style = match text.trim_start().chars().next() {
                    Some('✗') => style.fg(COLOR_WELCOME_ERROR),
                    Some('▸') => style.fg(COLOR_WELCOME_TEXT).add_modifier(MODIFIER_BOLD),
                    _ => style,
                };
                Self::styled_title(text).style(style)
            })
            .collect();
        // Wrapped lines have their keys elsewhere: then only the keyboard works.
        if lines.iter().all(|line| line.width() <= area.width as usize) {
            for (line, y) in lines.iter().zip(area.y..area.bottom()) {
                self.add_hint_clicks(line, area.x, y, area.right());
            }
        }
        f.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), area);
    }
}
