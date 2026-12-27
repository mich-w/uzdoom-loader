//! Details pane of the Addons tab (`V`): what is in the item under the cursor, in half of the content area
//! next to the list (or below it on narrow terminals). It follows the cursor. Files are read in a thread,
//! one at a time, so moving through the list never waits for a big addon.

use super::*;

/// What the pane shows: an addon or a folder header, with the files to read for it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Addon { key: String, label: String, path: PathBuf },
    Folder { name: String, paths: Vec<PathBuf> },
}

/// Size and last change of an addon file: read again when they differ.
type Stamp = (u64, Option<std::time::SystemTime>);

#[derive(Debug, Default)]
pub(super) struct DetailsPane {
    /// Scroll keys and the wheel go to the pane instead of the list.
    pub(super) focused: bool,
    pub(super) view: ScrollText,
    item: Option<Item>,
    /// Lines read from disk for `item`; `None` while they are being read.
    read: Option<Vec<String>>,
    job: Option<(Item, thread::JoinHandle<Vec<String>>)>,
    /// Lines of the addons read so far.
    cache: std::collections::HashMap<PathBuf, (Stamp, Vec<String>)>,
}

impl DetailsPane {
    /// Show `item`, reading its files in the background unless they were read before.
    fn show(&mut self, item: Option<Item>) {
        if self.job.as_ref().is_some_and(|(_, handle)| handle.is_finished()) {
            if let Some((of, handle)) = self.job.take() {
                let lines = handle.join().unwrap_or_else(|_| vec!["Can't be read.".to_string()]);
                if let Item::Addon { path, .. } = &of {
                    if let Some(stamp) = stamp(path) {
                        self.cache.insert(path.clone(), (stamp, lines.clone()));
                    }
                }
                if self.item.as_ref() == Some(&of) {
                    self.read = Some(lines);
                }
            }
        }
        if item != self.item {
            self.view = ScrollText::default();
            self.read = match &item {
                Some(Item::Addon { path, .. }) => {
                    self.cache.get(path).filter(|(read, _)| stamp(path) == Some(*read)).map(|(_, lines)| lines.clone())
                }
                _ => None,
            };
            self.item = item;
        }
        if let (Some(item), None, None) = (&self.item, &self.read, &self.job) {
            let of = item.clone();
            self.job = Some((item.clone(), thread::spawn(move || read_item(&of))));
        }
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()))
}

fn list(items: Vec<String>) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(", ")
    }
}

/// The lines that need the disk.
fn read_item(item: &Item) -> Vec<String> {
    match item {
        Item::Addon { path, .. } => read_addon(path),
        Item::Folder { paths, .. } => {
            let size = paths.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
            vec![format!("Size:      {}", crate::utils::format_size(size))]
        }
    }
}

fn read_addon(path: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    match std::fs::metadata(path) {
        Ok(meta) => {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| format!(", last changed {}", crate::history::format_time(d.as_secs())))
                .unwrap_or_default();
            lines.push(format!("Size:      {}{}", crate::utils::format_size(meta.len()), modified));
        }
        Err(e) => return vec![format!("Can't be read: {}", e)],
    }
    match crate::contents::addon_maps(path) {
        Err(_) if crate::utils::has_extension(path, crate::types::PATCH_EXTENSIONS) => {
            lines.push("Contents:  a DeHackEd patch (passed to the engine with -deh)".to_string());
        }
        Err(_) if crate::utils::has_extension(path, &["pk7"]) => {
            lines.push("Contents:  not shown for .pk7 files (7z archives)".to_string());
        }
        Ok(maps) => {
            let count = maps.len();
            lines.push(format!("Maps:      {}{}", if count > 1 { format!("{}: ", count) } else { String::new() }, list(maps)));
        }
        Err(e) => lines.push(format!("Contents:  can't be read ({})", e)),
    }
    if let Ok(libraries) = crate::savegame::acs_libraries(path) {
        let names = libraries.into_iter().map(|(name, size)| format!("{} ({})", name, crate::utils::format_size(size)));
        lines.push(format!("ACS:       {}", list(names.collect())));
    }
    if let Ok(classes) = crate::savegame::addon_classes(path) {
        lines.push(match classes.len() {
            0 => "Classes:   none".to_string(),
            n => format!("Classes:   {} (weapons, monsters, items, ...): saves made with it need it", n),
        });
    }
    lines
}

/// `Label:     value` lines wrapped to `width`, long values continuing under the value.
fn wrap_labeled(lines: &[String], width: usize) -> Vec<String> {
    let mut wrapped = Vec::new();
    for line in lines {
        let label: String = line.chars().take(DETAILS_LABEL_WIDTH).collect();
        if !label.trim_end().ends_with(':') || label.chars().count() < DETAILS_LABEL_WIDTH {
            wrapped.push(line.clone());
            continue;
        }
        let value: String = line.chars().skip(DETAILS_LABEL_WIDTH).collect();
        let indented = format!("{}{}", " ".repeat(DETAILS_LABEL_WIDTH), value);
        for (i, row) in super::scroll_text::wrap_rows(std::iter::once(indented.as_str()), width).iter().enumerate() {
            let row: String = row.spans.iter().map(|s| s.content.as_ref()).collect();
            wrapped.push(if i == 0 { format!("{}{}", label, row.trim_start()) } else { row });
        }
    }
    wrapped
}

impl App {
    /// Open or close the details pane.
    pub(super) fn action_details(&mut self) {
        self.details = if self.details.is_some() { None } else { Some(DetailsPane::default()) };
    }

    /// The pane is on screen when the Addons tab is (the welcome screen has nothing to show details of).
    fn details_open(&self) -> bool {
        self.details.is_some() && !self.is_welcome()
    }

    /// The pane has the scroll keys and the wheel.
    pub(super) fn details_focused(&self) -> bool {
        self.details_open() && self.details.as_ref().is_some_and(|d| d.focused)
    }

    pub(super) fn focus_details(&mut self, focused: bool) {
        if let Some(details) = self.details.as_mut() {
            details.focused = focused;
        }
    }

    pub(super) fn details_view(&mut self) -> Option<&mut ScrollText> {
        self.details.as_mut().map(|d| &mut d.view)
    }

    /// Addons tab keys of the details pane; `false` if the key isn't for it.
    pub(super) fn handle_details_key(&mut self, key: KeyCode) -> bool {
        if self.is_welcome() {
            return false;
        }
        match key {
            KeyCode::Char('v') => {
                self.action_details();
                return true;
            }
            // Shift+V: over to the pane (opening it) and back.
            KeyCode::Char('V') => {
                let focused = self.details_focused();
                self.details.get_or_insert_with(DetailsPane::default).focused = !focused;
                return true;
            }
            KeyCode::Esc if self.details_open() && !self.details_focused() && !self.is_filtering() => {
                self.details = None;
                return true;
            }
            _ => {}
        }
        if !self.details_focused() {
            return false;
        }
        let Some(view) = self.details_view() else {
            return false;
        };
        let page = view.page() as isize;
        match key {
            KeyCode::Up | KeyCode::Char('k') => view.scroll_by(-1),
            KeyCode::Down | KeyCode::Char('j') => view.scroll_by(1),
            KeyCode::PageUp => view.scroll_by(-page),
            KeyCode::PageDown => view.scroll_by(page),
            KeyCode::Home | KeyCode::Char('g') => view.top(),
            KeyCode::End | KeyCode::Char('G') => view.follow = true,
            KeyCode::Esc => self.focus_details(false),
            _ => return false,
        }
        true
    }

    /// The content area split into the list and, when it is open, the details pane.
    pub(super) fn split_for_details(&self, area: Rect) -> (Rect, Option<Rect>) {
        if !self.details_open() {
            return (area, None);
        }
        let halves = [Constraint::Percentage(50), Constraint::Percentage(50)];
        let [list, details] = if area.width >= DETAILS_BESIDE_MIN_WIDTH {
            Layout::horizontal(halves).areas(area)
        } else {
            Layout::vertical(halves).areas(area)
        };
        (list, Some(details))
    }

    fn details_item(&self, item: &TreeItem) -> Option<Item> {
        Some(match item {
            TreeItem::File { name, label, .. } => {
                Item::Addon { key: name.clone(), label: label.clone(), path: self.config.addon_path(name)? }
            }
            TreeItem::Folder { name, .. } => {
                let keys = self.config.addons_in_folder(name);
                Item::Folder { name: name.clone(), paths: keys.iter().filter_map(|k| self.config.addon_path(k)).collect() }
            }
        })
    }

    /// Title and lines of the pane: the facts from the config as they are now, plus what was read.
    fn details_text(&self, pane: &DetailsPane) -> (String, Vec<String>) {
        let read = || pane.read.clone().unwrap_or_else(|| vec![DETAILS_READING.to_string()]);
        match &pane.item {
            None => (String::new(), vec!["Nothing selected.".to_string()]),
            Some(Item::Folder { name, paths }) => {
                let keys = self.config.addons_in_folder(name);
                let enabled = keys.iter().filter_map(|k| self.config.addons.get(k)).filter(|a| a.enabled).count();
                let mut lines = vec![
                    format!("Folder:    {}", display_path(name)),
                    format!("Addons:    {}, {} enabled", paths.len(), enabled),
                ];
                lines.extend(read());
                if self.config.folders.contains_key(name) {
                    lines.push("This is one of your mod folders: rescans look for addons in it.".to_string());
                }
                (folder_label(name, self.config.shared_folder().as_deref()), lines)
            }
            Some(Item::Addon { key, label, path }) => {
                let mut lines = vec![format!("File:      {}", display_path(&path.to_string_lossy()))];
                lines.extend(read());
                let profiles = self.config.profiles.iter().filter(|(_, p)| p.enabled.iter().any(|k| k == key));
                lines.push(format!("Profiles:  {}", list(profiles.map(|(name, _)| name.clone()).collect())));
                if let Some(notes) = self.conflicts.get(key) {
                    lines.push(String::new());
                    lines.push("Clashes with other enabled addons:".to_string());
                    lines.extend(notes.iter().map(|n| format!("  ! {}", n)));
                }
                (label.clone(), lines)
            }
        }
    }

    pub(super) fn render_details(&mut self, f: &mut Frame, area: Rect, items: &[TreeItem]) {
        let item = items.get(self.selected_item).and_then(|i| self.details_item(i));
        let Some(mut pane) = self.details.take() else {
            return;
        };
        pane.show(item);
        let (name, lines) = self.details_text(&pane);

        let hints = Self::styled_title(if pane.focused {
            " [↑↓]Scroll [Esc]Back to list [V]Close "
        } else {
            " Click to scroll here [V]Close "
        });
        let style = if pane.focused { Style::reset().fg(COLOR_TEXT_FIELD_FOCUSED) } else { Style::reset() };
        let title = if name.is_empty() { " Details ".to_string() } else { format!(" {} ", name) };
        let block = Block::default().borders(Borders::ALL).border_style(style).title(title).title_bottom(hints.clone());
        let inner = block.inner(area);
        f.render_widget(block, area);
        self.add_click(area, ClickTarget::DetailsPane);
        let right = area.right().saturating_sub(1);
        self.add_hint_clicks(&hints, area.x + 1, area.bottom().saturating_sub(1), right);

        let text_area = Rect { x: inner.x.saturating_add(1), width: inner.width.saturating_sub(2), ..inner };
        let scrollbar_area = Rect { x: right, width: 1, ..inner }.intersection(area);
        let lines = wrap_labeled(&lines, text_area.width as usize);
        pane.view.render(f, lines.iter().map(String::as_str), text_area, scrollbar_area, Style::reset());
        if pane.view.scrolls() {
            self.add_click(scrollbar_area, ClickTarget::Scrollbar(ScrollTarget::Details));
        }
        self.details = Some(pane);
    }
}
