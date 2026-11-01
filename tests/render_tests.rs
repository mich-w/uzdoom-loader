//! Render the real `App::draw` into ratatui's `TestBackend` and check what ends up on screen.

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};
use uzdoom_loader::config::{AddonInfo, Config};
use uzdoom_loader::ui::App;

fn config() -> Config {
    let mut config = Config::default();
    for (name, enabled) in [("brutal.pk3", true), ("maps.wad", false), ("hud.pk3", true)] {
        let path = format!("/doom/mods/{}", name);
        config.addons.insert(path.clone(), AddonInfo { path: path.clone(), enabled });
        config.addon_order.push(path);
    }
    config
}

fn app(config: Config) -> App {
    let file = std::env::temp_dir().join(format!("uzdoom-render-{}.json", std::process::id()));
    App::new(config, file, "uzdoom", true)
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(code, KeyModifiers::NONE);
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// Draw one frame at `width` x `height` and return it as text, one line per row.
fn render(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn assert_shows(screen: &str, expected: &[&str]) {
    for text in expected {
        assert!(screen.contains(text), "expected {:?} on screen:\n{}", text, screen);
    }
}

#[test]
fn test_addons_tab() {
    let screen = render(&mut app(config()), 100, 24);
    assert_shows(
        &screen,
        &["UZDOOM LOADER", "3 addon(s)", "Addons (in load order)", "[x] brutal.pk3", "[ ] maps.wad", "Selected: 2/3"],
    );
    assert!(!screen.contains("/doom/mods/brutal.pk3"), "addons are shown by file name");
}

#[test]
fn test_welcome_screen() {
    let screen = render(&mut app(Config::default()), 100, 24);
    assert_shows(&screen, &["No addons yet", "uzdoom-loader --folder"]);
}

#[test]
fn test_filter_title_and_matches() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "pk3");
    let screen = render(&mut app, 100, 24);
    assert_shows(&screen, &["filter: pk3", "(2 matches)", "brutal.pk3", "hud.pk3"]);
    assert!(!screen.contains("maps.wad"));
}

#[test]
fn test_launch_options_popup() {
    let mut config = config();
    config.settings.skill = Some(4);
    config.settings.warp = "1 3".to_string();
    let mut app = app(config);
    press(&mut app, KeyCode::Char('e'));
    let screen = render(&mut app, 100, 30);
    assert_shows(
        &screen,
        &["Launch Options", "IWAD (", "Skill", "4 - Ultra-Violence", "Warp", "1 3", "Pre args", "Post args", "[OK] Save"],
    );
}

#[test]
fn test_profiles_popup() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('o'));
    assert_shows(&render(&mut app, 100, 24), &["Profiles", "No profiles yet"]);

    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "coop");
    press(&mut app, KeyCode::Enter);
    let screen = render(&mut app, 100, 24);
    assert_shows(&screen, &["coop", "2 addons", "● active", "Saved the current setup as 'coop'"]);
    assert_shows(&screen, &["Profile: coop"]);
}

#[test]
fn test_help_popup() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('h'));
    assert_shows(&render(&mut app, 100, 40), &["Help", "Navigate Up", "Profiles"]);
}

#[test]
fn test_scan_paths_tab() {
    let mut config = config();
    config.folders.insert(
        "/doom/mods".to_string(),
        uzdoom_loader::config::FolderInfo { expanded: true, selected: true },
    );
    let mut app = app(config);
    press(&mut app, KeyCode::Tab);
    assert_shows(&render(&mut app, 120, 24), &["Scan Paths (1 folders)", "[x] /doom/mods", "1 checked"]);
}

#[test]
fn test_console_after_fake_launch() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('r'));
    let screen = render(&mut app, 120, 24);
    assert_shows(&screen, &["Console", "$ [FAKE] uzdoom -file /doom/mods/brutal.pk3 /doom/mods/hud.pk3"]);
    press(&mut app, KeyCode::Char('t'));
}

#[test]
fn test_add_mode_error_title() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('p'));
    type_text(&mut app, "/definitely/not/here");
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 100, 24), &["Add Addon/Folder", "path not found"]);
}

fn open_clear_confirm(app: &mut App) {
    let index = app.get_menu_commands().iter().position(|(n, _, _)| *n == "Clear Config…").unwrap();
    press(app, KeyCode::Char('m'));
    for _ in 0..index {
        press(app, KeyCode::Down);
    }
    press(app, KeyCode::Enter);
}

#[test]
fn test_clear_confirm_popup() {
    let mut app = app(config());
    open_clear_confirm(&mut app);
    assert_shows(
        &render(&mut app, 100, 24),
        &["Clear Config", "3 addons and 0 scan paths", "[Clear addons & scan paths]", "[Reset everything]", "[Cancel]"],
    );
}

/// Every screen and popup must draw without panicking at any terminal size, including tiny ones.
#[test]
fn test_no_panic_at_any_size() {
    type Setup = fn(&mut App);
    let setups: Vec<(&str, Setup)> = vec![
        ("addons", |_| {}),
        ("menu", |a| press(a, KeyCode::Char('m'))),
        ("help", |a| press(a, KeyCode::Char('h'))),
        ("launch options", |a| press(a, KeyCode::Char('e'))),
        ("profiles", |a| press(a, KeyCode::Char('o'))),
        ("clear confirm", |a| open_clear_confirm(a)),
        ("profile name", |a| {
            press(a, KeyCode::Char('o'));
            press(a, KeyCode::Char('n'));
            type_text(a, "a-very-long-profile-name-that-does-not-fit");
        }),
        ("add mode", |a| {
            press(a, KeyCode::Char('p'));
            type_text(a, "/tmp/");
        }),
        ("filter", |a| {
            press(a, KeyCode::Char('/'));
            type_text(a, "pk");
        }),
        ("scan paths + menu", |a| {
            press(a, KeyCode::Tab);
            press(a, KeyCode::Char('m'));
        }),
        ("console", |a| {
            press(a, KeyCode::Tab);
            press(a, KeyCode::Tab);
        }),
    ];
    let sizes = [(1, 1), (5, 3), (10, 5), (20, 8), (40, 12), (60, 15), (80, 24), (200, 60)];
    for (name, setup) in setups {
        for (width, height) in sizes {
            let mut app = app(config());
            setup(&mut app);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render(&mut app, width, height)));
            assert!(result.is_ok(), "{} panicked at {}x{}", name, width, height);
        }
    }
}
