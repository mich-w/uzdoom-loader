use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use uzdoom_loader::input::{edit_text, expand_path, Edit};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}

fn type_str(text: &mut String, cursor: &mut usize, s: &str) {
    for c in s.chars() {
        edit_text(text, cursor, key(KeyCode::Char(c)));
    }
}

#[test]
fn test_typing_letters_used_as_shortcuts_elsewhere() {
    let (mut text, mut cursor) = (String::new(), 0);
    type_str(&mut text, &mut cursor, "-skill 4 +map jq");
    assert_eq!(text, "-skill 4 +map jq");
    assert_eq!(cursor, text.chars().count());
}

#[test]
fn test_insert_and_backspace_in_middle() {
    let (mut text, mut cursor) = ("abcd".to_string(), 2);
    assert_eq!(edit_text(&mut text, &mut cursor, key(KeyCode::Backspace)), Edit::Changed);
    assert_eq!((text.as_str(), cursor), ("acd", 1));
    edit_text(&mut text, &mut cursor, key(KeyCode::Char('X')));
    assert_eq!((text.as_str(), cursor), ("aXcd", 2));
    edit_text(&mut text, &mut cursor, key(KeyCode::Delete));
    assert_eq!((text.as_str(), cursor), ("aXd", 2));
}

#[test]
fn test_multibyte_chars() {
    let (mut text, mut cursor) = ("zażółć".to_string(), 6);
    edit_text(&mut text, &mut cursor, key(KeyCode::Left));
    edit_text(&mut text, &mut cursor, key(KeyCode::Backspace));
    assert_eq!((text.as_str(), cursor), ("zażóć", 4));
    edit_text(&mut text, &mut cursor, key(KeyCode::Char('ę')));
    assert_eq!((text.as_str(), cursor), ("zażóęć", 5));
}

#[test]
fn test_cursor_movement_bounds() {
    let (mut text, mut cursor) = ("ab".to_string(), 0);
    assert_eq!(edit_text(&mut text, &mut cursor, key(KeyCode::Left)), Edit::Moved);
    assert_eq!(cursor, 0);
    edit_text(&mut text, &mut cursor, key(KeyCode::End));
    edit_text(&mut text, &mut cursor, key(KeyCode::Right));
    assert_eq!(cursor, 2);
    edit_text(&mut text, &mut cursor, key(KeyCode::Home));
    assert_eq!(cursor, 0);
    assert_eq!(edit_text(&mut text, &mut cursor, key(KeyCode::Backspace)), Edit::Moved);
    assert_eq!(text, "ab");
}

#[test]
fn test_word_jumps_and_deletes() {
    let (mut text, mut cursor) = ("/home/user/doom".to_string(), 15);
    edit_text(&mut text, &mut cursor, ctrl(KeyCode::Left));
    assert_eq!(cursor, 11);
    edit_text(&mut text, &mut cursor, ctrl(KeyCode::Left));
    assert_eq!(cursor, 6);
    edit_text(&mut text, &mut cursor, ctrl(KeyCode::Right));
    assert_eq!(cursor, 10);
    edit_text(&mut text, &mut cursor, ctrl(KeyCode::End));
    let mut cursor = 15;
    edit_text(&mut text, &mut cursor, ctrl(KeyCode::Char('w')));
    assert_eq!((text.as_str(), cursor), ("/home/user/", 11));
    edit_text(&mut text, &mut cursor, ctrl(KeyCode::Char('u')));
    assert_eq!((text.as_str(), cursor), ("", 0));
}

#[test]
fn test_ctrl_chars_are_not_inserted() {
    let (mut text, mut cursor) = (String::new(), 0);
    assert_eq!(edit_text(&mut text, &mut cursor, ctrl(KeyCode::Char('x'))), Edit::Ignored);
    assert!(text.is_empty());
}

#[test]
fn test_expand_path() {
    let home = uzdoom_loader::platform::home_dir().unwrap().to_string_lossy().to_string();
    assert_eq!(expand_path("~"), std::path::PathBuf::from(&home));
    assert_eq!(expand_path("~/doom"), std::path::PathBuf::from(&home).join("doom"));
    let absolute = if cfg!(windows) { r"C:\abs\x~y" } else { "/abs/x~y" };
    assert_eq!(expand_path(absolute), std::path::PathBuf::from(absolute));
    assert_eq!(expand_path("rel"), std::env::current_dir().unwrap().join("rel"));
}
