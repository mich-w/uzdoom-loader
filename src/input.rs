//! Single-line text editing shared by the path inputs and the Launch Options fields.
//!
//! `cursor` is a char index (0..=char count), never a byte offset.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    /// The text changed.
    Changed,
    /// Only the cursor moved.
    Moved,
    /// Not an editing key.
    Ignored,
}

pub fn edit_text(text: &mut String, cursor: &mut usize, key: KeyEvent) -> Edit {
    let mut chars: Vec<char> = text.chars().collect();
    *cursor = (*cursor).min(chars.len());
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    let result = match key.code {
        KeyCode::Char('u') if ctrl => {
            chars.drain(..*cursor);
            *cursor = 0;
            Edit::Changed
        }
        KeyCode::Char('w') if ctrl => {
            let start = word_start(&chars, *cursor);
            chars.drain(start..*cursor);
            *cursor = start;
            Edit::Changed
        }
        KeyCode::Char('a') if ctrl => {
            *cursor = 0;
            Edit::Moved
        }
        KeyCode::Char('e') if ctrl => {
            *cursor = chars.len();
            Edit::Moved
        }
        KeyCode::Char(c) if !ctrl && !key.modifiers.contains(KeyModifiers::ALT) => {
            chars.insert(*cursor, c);
            *cursor += 1;
            Edit::Changed
        }
        KeyCode::Backspace if *cursor > 0 => {
            *cursor -= 1;
            chars.remove(*cursor);
            Edit::Changed
        }
        KeyCode::Delete if *cursor < chars.len() => {
            chars.remove(*cursor);
            Edit::Changed
        }
        KeyCode::Left if ctrl => {
            *cursor = word_start(&chars, *cursor);
            Edit::Moved
        }
        KeyCode::Right if ctrl => {
            *cursor = word_end(&chars, *cursor);
            Edit::Moved
        }
        KeyCode::Left => {
            *cursor = cursor.saturating_sub(1);
            Edit::Moved
        }
        KeyCode::Right => {
            *cursor = (*cursor + 1).min(chars.len());
            Edit::Moved
        }
        KeyCode::Home => {
            *cursor = 0;
            Edit::Moved
        }
        KeyCode::End => {
            *cursor = chars.len();
            Edit::Moved
        }
        KeyCode::Backspace | KeyCode::Delete => Edit::Moved,
        _ => Edit::Ignored,
    };

    if result == Edit::Changed {
        *text = chars.into_iter().collect();
    }
    result
}

fn is_word_break(c: char) -> bool {
    c.is_whitespace() || std::path::is_separator(c) || c == '-' || c == '_' || c == '.'
}

fn word_start(chars: &[char], cursor: usize) -> usize {
    let mut i = cursor;
    while i > 0 && is_word_break(chars[i - 1]) {
        i -= 1;
    }
    while i > 0 && !is_word_break(chars[i - 1]) {
        i -= 1;
    }
    i
}

fn word_end(chars: &[char], cursor: usize) -> usize {
    let mut i = cursor;
    while i < chars.len() && is_word_break(chars[i]) {
        i += 1;
    }
    while i < chars.len() && !is_word_break(chars[i]) {
        i += 1;
    }
    i
}

/// Expand a leading `~` / `~/` to the home folder and make relative paths absolute (against the current dir).
pub fn expand_path(input: &str) -> PathBuf {
    let home = || crate::platform::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let expanded = if input == "~" {
        home()
    } else if let Some(rest) = input.strip_prefix('~').and_then(|r| r.strip_prefix(std::path::is_separator)) {
        home().join(rest)
    } else {
        PathBuf::from(input)
    };
    let absolute = if expanded.is_relative() {
        std::env::current_dir().unwrap_or_default().join(expanded)
    } else {
        expanded
    };
    // `C:/Doom/a.pk3` and `C:\Doom\a.pk3` are one file: collecting the components leaves only `\`.
    if cfg!(windows) { absolute.components().collect() } else { absolute }
}
