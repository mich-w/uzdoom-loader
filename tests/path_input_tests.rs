//! The path input (`P`): starting folder, suggestions, scrolling. Runs with a fake `$HOME`, so it is a
//! test binary of its own.

use std::path::PathBuf;
use std::sync::OnceLock;

use crossterm::event::{KeyCode, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::{backend::TestBackend, Terminal};
use uzdoom_loader::config::Config;
use uzdoom_loader::ui::App;

/// `$HOME` with more hidden entries than fit on any screen, two folders, an addon and another file.
fn home() -> &'static PathBuf {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = std::env::temp_dir().join(format!("uzdoom-path-input-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        for i in 0..600 {
            std::fs::write(home.join(format!(".hidden{:03}.wad", i)), b"").unwrap();
        }
        for i in 0..40 {
            std::fs::create_dir_all(home.join(format!("games/mod{:02}", i))).unwrap();
        }
        std::fs::create_dir_all(home.join("Music")).unwrap();
        std::fs::write(home.join("maps.wad"), b"PWAD").unwrap();
        std::fs::write(home.join("notes.txt"), b"").unwrap();
        std::env::set_var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &home);
        home
    })
}

fn open_input() -> App {
    let file = home().join(".config-test.json");
    let mut app = App::new(Config::default(), file, "uzdoom", true).with_history(None, vec![]);
    press(&mut app, KeyCode::Char('p'));
    app
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(code, KeyModifiers::NONE);
}

fn render(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(300, 24)).unwrap();
    terminal
        .draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    (0..24)
        .map(|y| (0..300).map(|x| buffer[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[track_caller]
fn assert_input(app: &mut App, expected: &str) {
    let screen = render(app);
    let row = screen.lines().find(|r| r.starts_with("│> ")).expect("the input row");
    let text = row.trim_start_matches("│> ").trim_end_matches('│').trim_end().replace(std::path::MAIN_SEPARATOR, "/");
    assert_eq!(text, expected, "\n{}", screen);
}

#[test]
fn test_starts_in_home_and_lists_it() {
    let mut app = open_input();
    assert_input(&mut app, "~/");
    let screen = render(&mut app);
    for name in ["Music/", "games/", "maps.wad"] {
        assert!(screen.contains(name), "{} is missing: hidden files used up the list?\n{}", name, screen);
    }
    assert!(!screen.contains(".hidden") && !screen.contains("notes.txt"), "{}", screen);

    app.handle_paste("ga");
    let screen = render(&mut app);
    assert!(screen.contains("games/") && !screen.contains("Music/"), "typing narrows the list:\n{}", screen);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_input(&mut app, "~/games/");
    assert!(render(&mut app).contains("mod00/"), "picking a folder lists what is in it");
}

#[test]
fn test_absolute_path_replaces_the_start() {
    let mods = home().join("games");
    let mut app = open_input();
    app.handle_paste(&format!("  {}/\n", mods.display()));
    assert_input(&mut app, &format!("{}/", mods.display()).replace(std::path::MAIN_SEPARATOR, "/"));
    assert!(render(&mut app).contains("mod00/"));

    let mut app = open_input();
    app.handle_paste("~/games/");
    assert_input(&mut app, "~/games/");

    // Deleting a folder name in the middle isn't a new start.
    let mut app = open_input();
    app.handle_paste("a/b");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Backspace);
    assert_input(&mut app, "~//b");
}

#[cfg(unix)]
#[test]
fn test_empty_input_lists_the_root() {
    let mut app = open_input();
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Backspace);
    assert_input(&mut app, "");
    assert!(render(&mut app).contains("etc/"));
}

#[test]
fn test_enter_on_the_start_does_not_scan_home() {
    let mut app = open_input();
    press(&mut app, KeyCode::Enter);
    assert!(app.is_add_mode() && app.config().folders.is_empty(), "a stray Enter must not add the home folder");
    assert!(render(&mut app).contains("type or pick a path"));
}

#[test]
fn test_long_list_scrolls() {
    let mut app = open_input();
    assert!(!render(&mut app).contains('█'), "3 suggestions fit, no scrollbar");
    app.handle_paste("games/");
    let screen = render(&mut app);
    assert!(screen.contains('█') && !screen.contains("mod39/"), "{}", screen);
    let wheel = |kind| MouseEvent { kind, column: 5, row: 15, modifiers: KeyModifiers::NONE };
    for _ in 0..40 {
        app.handle_mouse_event(wheel(MouseEventKind::ScrollDown));
        render(&mut app);
    }
    assert!(render(&mut app).contains("mod39/"));
    press(&mut app, KeyCode::Enter);
    assert_input(&mut app, "~/games/mod39/");
}
