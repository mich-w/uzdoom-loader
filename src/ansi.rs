//! Turn a line of game output with ANSI escape codes into styled text for the Console.
//!
//! Engines print colored text with SGR codes (`ESC[...m`): GZDoom-family engines, for example, draw the
//! ENDOOM screen with 24-bit colors on exit. Those are turned into `ratatui` styles. Every other escape
//! sequence (cursor movement, OSC titles, ...) and control character is dropped, so nothing reaches the
//! terminal raw and breaks the TUI. Text before a carriage return is overwritten, like a terminal does.

use ratatui::style::{Color, Modifier, Style};

const ESC: char = '\u{1b}';

/// The visible text of `line` as (text, style) runs; styles are patches over the Console's own style.
/// Tabs become 4 spaces.
pub fn styled_runs(line: &str) -> Vec<(String, Style)> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let line = line.rsplit('\r').next().unwrap_or(line);
    let mut runs: Vec<(String, Style)> = Vec::new();
    let mut style = Style::default();
    let mut push = |c: char, style: Style| match runs.last_mut() {
        Some((text, last)) if *last == style => text.push(c),
        _ => runs.push((c.to_string(), style)),
    };
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ESC => match chars.next() {
                // CSI: parameters and intermediates, then a final byte in @..~.
                Some('[') => {
                    let mut params = String::new();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            if c == 'm' {
                                style = apply_sgr(style, &params);
                            }
                            break;
                        }
                        params.push(c);
                    }
                }
                // OSC (window title, hyperlinks, ...): up to BEL or ESC '\'.
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == ESC && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                // Character set selection takes one more character; other escapes are just ESC + one.
                Some('(' | ')' | '*' | '+') => {
                    chars.next();
                }
                _ => {}
            },
            '\t' => (0..4).for_each(|_| push(' ', style)),
            c if c.is_control() => {}
            c => push(c, style),
        }
    }
    runs
}

/// `line` without escape codes and control characters.
pub fn strip(line: &str) -> String {
    styled_runs(line).into_iter().map(|(text, _)| text).collect()
}

/// Apply one SGR parameter list (`1;38;2;255;0;0`) to `style`. Unknown codes are ignored.
fn apply_sgr(mut style: Style, params: &str) -> Style {
    let codes: Vec<u16> = params.split([';', ':']).map(|p| p.parse().unwrap_or(0)).collect();
    let mut i = 0;
    while i < codes.len() {
        let code = codes[i];
        match code {
            0 => style = Style::default(),
            1 => style = style.add_modifier(Modifier::BOLD),
            2 => style = style.add_modifier(Modifier::DIM),
            3 => style = style.add_modifier(Modifier::ITALIC),
            4 => style = style.add_modifier(Modifier::UNDERLINED),
            7 => style = style.add_modifier(Modifier::REVERSED),
            8 => style = style.add_modifier(Modifier::HIDDEN),
            9 => style = style.add_modifier(Modifier::CROSSED_OUT),
            21 | 22 => style = style.remove_modifier(Modifier::BOLD | Modifier::DIM),
            23 => style = style.remove_modifier(Modifier::ITALIC),
            24 => style = style.remove_modifier(Modifier::UNDERLINED),
            27 => style = style.remove_modifier(Modifier::REVERSED),
            28 => style = style.remove_modifier(Modifier::HIDDEN),
            29 => style = style.remove_modifier(Modifier::CROSSED_OUT),
            30..=37 => style.fg = Some(named(code - 30, false)),
            90..=97 => style.fg = Some(named(code - 90, true)),
            40..=47 => style.bg = Some(named(code - 40, false)),
            100..=107 => style.bg = Some(named(code - 100, true)),
            39 => style.fg = None,
            49 => style.bg = None,
            38 | 48 => {
                let (color, used) = extended_color(&codes[i + 1..]);
                if let Some(color) = color {
                    if code == 38 {
                        style.fg = Some(color);
                    } else {
                        style.bg = Some(color);
                    }
                }
                i += used;
            }
            _ => {}
        }
        i += 1;
    }
    style
}

/// `5;n` (256-color palette) or `2;r;g;b` after a 38/48, and how many codes it took.
fn extended_color(rest: &[u16]) -> (Option<Color>, usize) {
    let byte = |i: usize| rest.get(i).map(|&v| v.min(255) as u8);
    match rest.first() {
        Some(5) => (byte(1).map(Color::Indexed), 2),
        Some(2) => match (byte(1), byte(2), byte(3)) {
            (Some(r), Some(g), Some(b)) => (Some(Color::Rgb(r, g, b)), 4),
            _ => (None, rest.len()),
        },
        _ => (None, rest.len().min(1)),
    }
}

/// ANSI color 0..=7 (black, red, green, yellow, blue, magenta, cyan, white), normal or bright.
fn named(index: u16, bright: bool) -> Color {
    match (index, bright) {
        (0, false) => Color::Black,
        (1, false) => Color::Red,
        (2, false) => Color::Green,
        (3, false) => Color::Yellow,
        (4, false) => Color::Blue,
        (5, false) => Color::Magenta,
        (6, false) => Color::Cyan,
        (7, false) => Color::Gray,
        (0, true) => Color::DarkGray,
        (1, true) => Color::LightRed,
        (2, true) => Color::LightGreen,
        (3, true) => Color::LightYellow,
        (4, true) => Color::LightBlue,
        (5, true) => Color::LightMagenta,
        (6, true) => Color::LightCyan,
        _ => Color::White,
    }
}
