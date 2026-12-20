//! ANSI escape codes in game output: colors become styles, everything else is dropped.

use ratatui::style::{Color, Modifier, Style};
use uzdoom_loader::ansi::{strip, styled_runs};

fn runs(line: &str) -> Vec<(String, Style)> {
    styled_runs(line)
}

#[test]
fn test_plain_text_is_one_unstyled_run() {
    assert_eq!(runs("W_Init: Init WADfiles."), [("W_Init: Init WADfiles.".to_string(), Style::default())]);
    assert!(runs("").is_empty());
}

#[test]
fn test_truecolor_sgr_like_endoom() {
    // What UZDoom prints for its ENDOOM screen.
    let line = "\x1b[48;2;0;0;0m\u{a0}\x1b[38;2;255;255;255;48;2;170;0;0mDOOM\x1b[38;2;255;255;85m(tm)\x1b[0m end";
    let red_bg = Style::default().bg(Color::Rgb(170, 0, 0));
    assert_eq!(
        runs(line),
        [
            ("\u{a0}".to_string(), Style::default().bg(Color::Rgb(0, 0, 0))),
            ("DOOM".to_string(), red_bg.fg(Color::Rgb(255, 255, 255))),
            ("(tm)".to_string(), red_bg.fg(Color::Rgb(255, 255, 85))),
            (" end".to_string(), Style::default()),
        ]
    );
}

#[test]
fn test_named_256_and_default_colors() {
    let line = "\x1b[31mred\x1b[94mblue\x1b[38;5;208;42morange\x1b[39mdefault-fg\x1b[49mplain";
    assert_eq!(
        runs(line),
        [
            ("red".to_string(), Style::default().fg(Color::Red)),
            ("blue".to_string(), Style::default().fg(Color::LightBlue)),
            ("orange".to_string(), Style::default().fg(Color::Indexed(208)).bg(Color::Green)),
            ("default-fg".to_string(), Style::default().bg(Color::Green)),
            ("plain".to_string(), Style::default()),
        ]
    );
}

#[test]
fn test_modifiers_and_reset() {
    let line = "\x1b[1mbold\x1b[22;4munder\x1b[mreset";
    assert_eq!(
        runs(line),
        [
            ("bold".to_string(), Style::default().add_modifier(Modifier::BOLD)),
            (
                "under".to_string(),
                Style::default().remove_modifier(Modifier::BOLD | Modifier::DIM).add_modifier(Modifier::UNDERLINED)
            ),
            ("reset".to_string(), Style::default()),
        ]
    );
}

#[test]
fn test_other_escapes_and_controls_are_dropped() {
    assert_eq!(strip("\x1b[2J\x1b[1;1Hclear\x1b[K"), "clear", "cursor movement and erase");
    assert_eq!(strip("\x1b]0;window title\x07text"), "text", "OSC ended by BEL");
    assert_eq!(strip("\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\"), "link", "OSC ended by ESC \\");
    assert_eq!(strip("\x1b(Bascii\x1b=x"), "asciix", "charset and two-byte escapes");
    assert_eq!(strip("bell\x07 back\x08"), "bell back");
    assert_eq!(strip("a\tb"), "a    b", "tabs become 4 spaces");
    assert_eq!(strip("unterminated \x1b[38;2;1"), "unterminated ", "a cut-off escape at the end");
    assert_eq!(strip("\x1b[38;2;1;2mshort truecolor"), "short truecolor");
}

#[test]
fn test_carriage_return_overwrites_like_a_terminal() {
    assert_eq!(strip("Loading 10%\rLoading 50%\rLoading 100%"), "Loading 100%");
    assert_eq!(strip("CRLF line\r"), "CRLF line");
}
