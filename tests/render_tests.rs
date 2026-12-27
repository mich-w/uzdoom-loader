//! Render the real `App::draw` into ratatui's `TestBackend` and check what ends up on screen.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{backend::TestBackend, Terminal};
mod common;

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

/// Each app gets its own config file, so tests that save (Launch Options OK, Clear Config) can't race.
fn app(config: Config) -> App {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let file = std::env::temp_dir().join(format!("uzdoom-render-{}-{}.json", std::process::id(), n));
    // No real save folders: the Launch History only sees what a test puts there.
    App::new(config, file, "uzdoom", true).with_history(None, vec![])
}

/// For screens that show temp paths: these differ in length between machines (process id, `$TMPDIR`), so on a
/// normal width the text after them may be wrapped or cut off.
const WIDE: u16 = 1000;

/// The text of `screen` without box lines and wrapping, for popups (which have a maximum width) with temp paths.
fn unwrapped(screen: &str) -> String {
    screen.replace(['│', '─'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(code, KeyModifiers::NONE);
    finish_checking(app);
}

/// Wait for the addons a check of a save needs, in case reading them takes longer than usual.
fn finish_checking(app: &mut App) {
    while app.is_checking() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.check_reading();
    }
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
        // One char per cell, so a char index in a row is the cell's x coordinate.
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol().chars().next().unwrap_or(' ')).collect::<String>())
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
        &["UZDOOM LOADER", "3 addons", "Addons (load order: later ones override earlier ones)", "[x] brutal.pk3", "[ ] maps.wad", "Enabled: 2/3"],
    );
    assert!(!screen.contains("/doom/mods/brutal.pk3"), "addons are shown by file name");
}

#[test]
fn test_welcome_screen() {
    for (width, height) in [(100, 24), (80, 24)] {
        let screen = render(&mut app(Config::default()), width, height);
        assert_shows(&screen, &["No addons yet", "Getting started", "1. Game: ", "2. Base game (IWAD): ", "▸ 3. Add the folder with your mods: [P]", "5. Play: [R]", "uzdoom-loader --folder"]);
    }
    let mut app = app(Config::default());
    click_text(&mut app, 100, 30, "[P]");
    assert_shows(&render(&mut app, 100, 30), &["[ADD MODE]"]);
}

#[test]
fn test_tip_while_nothing_is_enabled() {
    let mut app = app(config());
    assert!(!render(&mut app, 120, 24).contains("Nothing is ticked"), "addons are enabled");
    press(&mut app, KeyCode::Char('d'));
    assert_shows(&render(&mut app, 120, 24), &["Nothing is ticked, so plain Doom starts. [Space] or a click"]);
    assert_shows(&render(&mut app, 70, 24), &["Nothing is ticked yet: [Space] ticks an addon, [R] plays."]);
    press(&mut app, KeyCode::Down); // on an addon
    click_text(&mut app, 120, 24, "[Space] or a click");
    let screen = render(&mut app, 120, 24);
    assert!(!screen.contains("Nothing is ticked") && screen.contains("[x] "), "the key in the tip works:\n{}", screen);
    press(&mut app, KeyCode::Char('d'));
    click_text(&mut app, 120, 24, "[R] plays");
    assert_shows(&render(&mut app, 120, 24), &["launched without addons"]);
}

#[test]
fn test_welcome_follows_the_launch_options_and_folders() {
    let mut config = Config::default();
    config.settings.executable = "/no/such/engine".to_string();
    config.settings.iwad = "/no/such/DOOM2.WAD".to_string();
    config.folders.insert("/empty".to_string(), uzdoom_loader::config::FolderInfo { expanded: true, selected: false });
    let mut app = app(config);
    assert_shows(
        &render(&mut app, 100, 30),
        &["✗ 1. Game: ", "✗ 2. Base game (IWAD): /no/such/DOOM2.WAD is missing", "▸ 3. No mods in /empty. Add another folder"],
    );
    click_text(&mut app, 100, 30, "[E]");
    assert_shows(&render(&mut app, 100, 30), &["Launch Options"]);
}

#[test]
fn test_welcome_lines() {
    use uzdoom_loader::ui::{welcome_lines, IwadStep};
    let text = |iwad: IwadStep| welcome_lines("UZDoom (Flatpak)", true, &iwad, &[]).join("\n");
    let titles = |t: &[&str]| t.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    assert!(text(IwadStep::Chosen("Doom II".into())).contains("✓ 1. Game: UZDoom (Flatpak)\n  ✓ 2. Base game (IWAD): Doom II\n"));
    assert!(text(IwadStep::Found(titles(&["TNT"]))).contains("✓ 2. Base game (IWAD): found TNT; [E] picks"));
    assert!(text(IwadStep::Found(titles(&["TNT", "Doom II", "Hexen"]))).contains("found TNT and 2 more; [E]"));
    assert!(text(IwadStep::None).contains("✗ 2. Base game (IWAD): none found."));
    assert!(welcome_lines("UZDoom", false, &IwadStep::None, &[]).join("\n").contains("✗ 1. Game: UZDoom not found."));
    // Everything fits an 80 column terminal, except long names.
    for line in text(IwadStep::None).lines() {
        assert!(line.chars().count() <= 76, "{}", line);
    }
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
        &["Launch Options", "Executable (", "Auto (", "IWAD (", "Skill", "4 - Ultra-Violence", "Warp", "1 3", "Pre args", "Post args", "[OK] Save"],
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
    assert_shows(&render(&mut app, 100, 40), &["Help", "Move the Cursor", "Profiles"]);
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
    assert_shows(&render(&mut app, 120, 24), &["Mod Folders (1 folder)", "[x] /doom/mods", "1 checked"]);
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

/// Run the command menu entry `name`.
fn open_menu_entry(app: &mut App, name: &str) {
    let index = app.get_menu_commands().iter().position(|(n, _, _)| *n == name).unwrap();
    press(app, KeyCode::Char('m'));
    for _ in 0..index {
        press(app, KeyCode::Down);
    }
    press(app, KeyCode::Enter);
}

#[test]
fn test_menu_rescans_the_mod_folders() {
    let dir = std::env::temp_dir().join(format!("uzdoom-render-rescan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pk3"), "").unwrap();
    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&dir));
    let mut app = app(config);
    std::fs::write(dir.join("new.pk3"), "").unwrap();
    open_menu_entry(&mut app, "Rescan Mod Folders");
    assert_shows(&render(&mut app, 100, 30), &["Rescanned 1 folder", "[ ] a.pk3", "[ ] new.pk3"]);
    let _ = std::fs::remove_dir_all(&dir);

    let mut app = self::app(self::config());
    open_menu_entry(&mut app, "Rescan Mod Folders");
    assert_shows(&render(&mut app, 100, 30), &["No mod folders to rescan"]);
}


fn open_clear_confirm(app: &mut App) {
    open_menu_entry(app, "Clear Config…");
}

#[test]
fn test_clear_confirm_popup() {
    let mut app = app(config());
    open_clear_confirm(&mut app);
    assert_shows(
        &render(&mut app, 100, 24),
        &["Clear Config", "3 addons and 0 mod folders", "[Clear addons & mod folders]", "[Reset everything]", "[Cancel]"],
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
        ("app settings", |a| press(a, KeyCode::Char(','))),
        ("remove folders", |a| {
            let (app, _) = app_with_history("no-panic-remove");
            *a = app;
            press(a, KeyCode::Char('2'));
            press(a, KeyCode::Delete);
            assert_shows(&render(a, 100, 30), &["Remove this mod folder"]);
        }),
        ("profile name", |a| {
            press(a, KeyCode::Char('o'));
            press(a, KeyCode::Char('n'));
            type_text(a, "a-very-long-profile-name-that-does-not-fit");
        }),
        ("load order view", |a| press(a, KeyCode::Char('f'))),
        ("load order view, empty", |a| {
            press(a, KeyCode::Char('d'));
            press(a, KeyCode::Char('f'));
        }),
        ("add mode", |a| {
            press(a, KeyCode::Char('p'));
            type_text(a, "/tmp/");
        }),
        ("filter", |a| {
            press(a, KeyCode::Char('/'));
            type_text(a, "pk");
        }),
        ("dragging", |a| {
            let (x, y) = find(&render(a, 100, 24), "maps.wad");
            mouse(a, MouseEventKind::Down(MouseButton::Left), x, y);
            mouse(a, MouseEventKind::Drag(MouseButton::Left), x, y + 1);
            assert_shows(&render(a, 100, 24), &["drop here"]);
        }),
        ("mod folders + menu", |a| {
            press(a, KeyCode::Tab);
            press(a, KeyCode::Char('m'));
        }),
        ("console", |a| press(a, KeyCode::Char('5'))),
        ("missing report", |a| open_menu_entry(a, "Check Missing Files")),
        ("launch error", |a| a.show_launch_error("UZDoom exited with exit status: 1".to_string())),
        ("import input", |a| press(a, KeyCode::Char('i'))),
        ("history empty", |a| press(a, KeyCode::Char('l'))),
        ("saves empty", |a| press(a, KeyCode::Char('4'))),
        ("saves", |a| {
            let (app, _) = app_with_history("no-panic-saves");
            *a = app;
            press(a, KeyCode::Char('4'));
        }),
        ("history", |a| {
            press(a, KeyCode::Char('r'));
            press(a, KeyCode::Char('l'));
        }),
        ("save inspector", |a| {
            let (app, _) = app_with_history("no-panic");
            *a = app;
            press(a, KeyCode::Char('4'));
            press(a, KeyCode::Enter);
        }),
        ("launch warning", |a| {
            let (app, _) = app_with_playable_save("no-panic-warning");
            *a = app;
            press(a, KeyCode::Char('r'));
            assert_shows(&render(a, 100, 30), &["Your last save won't load"]);
        }),
        ("checking", |a| *a = app_checking("no-panic-checking").0),
        ("details", |a| {
            let (app, _) = app_with_playable_save("no-panic-details");
            *a = app;
            press(a, KeyCode::End);
            press(a, KeyCode::Char('V'));
            assert_shows(&render_details(a, 100, 30), &["Classes:"]);
        }),
        ("history restore", |a| {
            press(a, KeyCode::Char('r'));
            press(a, KeyCode::Char('l'));
            press(a, KeyCode::Enter);
        }),
        ("import preview", |a| a.open_import(Some("gzdoom -iwad /x/doom2.wad -file /doom/mods/maps.wad /nope/x.pk3"))),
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

#[cfg(unix)]
#[test]
fn test_folders_are_named_without_the_path_they_share() {
    let mut config = Config::default();
    for path in ["/media/games/doom/Lexicon 1.1/core.pk3", "/media/games/doom/KETX/PB/pb.pk3", "/media/games/doom/KETX/hud.pk3"] {
        config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: true });
        config.addon_order.push(path.to_string());
    }
    let mut app = app(config);
    let screen = render(&mut app, 120, 30);
    assert_shows(&screen, &["▸ ▼ Lexicon 1.1 (1)  /media/games/doom/Lexicon 1.1", "▼ KETX/PB (1) ", "▼ KETX (1) "]);
    assert_eq!(screen.matches("/media/games").count(), 1, "only the one under the cursor has its path:\n{}", screen);
    press(&mut app, KeyCode::Char('v'));
    assert_shows(&render(&mut app, 120, 30), &["┌ Lexicon 1.1 ─", "Folder:    /media/games/doom/Lexicon 1.1"]);
}

// ---- Mouse --------------------------------------------------------------------------------------

fn mouse(app: &mut App, kind: MouseEventKind, x: u16, y: u16) {
    app.handle_mouse_event(MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE });
}

fn click_at(app: &mut App, x: u16, y: u16) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(app, MouseEventKind::Up(MouseButton::Left), x, y);
    finish_checking(app);
}

/// Cell position of the first occurrence of `needle` on `screen`.
fn find(screen: &str, needle: &str) -> (u16, u16) {
    for (y, line) in screen.lines().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let pattern: Vec<char> = needle.chars().collect();
        if let Some(x) = chars.windows(pattern.len()).position(|w| w == pattern.as_slice()) {
            return (x as u16, y as u16);
        }
    }
    panic!("{:?} not on screen:\n{}", needle, screen);
}

/// Draw a frame (which records the click regions), then click on `needle`.
fn click_text(app: &mut App, width: u16, height: u16, needle: &str) {
    let screen = render(app, width, height);
    let (x, y) = find(&screen, needle);
    click_at(app, x, y);
}

fn big_app() -> App {
    let mut config = Config::default();
    for i in 0..40 {
        let path = format!("/doom/mods/addon{:02}.pk3", i);
        config.addons.insert(path.clone(), AddonInfo { path: path.clone(), enabled: false });
        config.addon_order.push(path);
    }
    app(config)
}

/// The tree row that has the cursor ("▸").
fn cursor_row(screen: &str) -> String {
    screen.lines().find(|l| l.contains('▸')).unwrap_or_default().to_string()
}

#[test]
fn test_click_tab() {
    let mut app = app(config());
    click_text(&mut app, 100, 24, "Mod Folders ");
    assert_shows(&render(&mut app, 100, 24), &["Mod Folders (0 folders)"]);
    click_text(&mut app, 100, 24, "Console");
    assert_shows(&render(&mut app, 100, 24), &["Console ○"]);
}

#[test]
fn test_click_footer_hint_and_backdrop_closes_help() {
    let mut app = app(config());
    click_text(&mut app, 120, 30, "[H]elp");
    assert_shows(&render(&mut app, 120, 30), &["Help - [H] to close"]);
    click_at(&mut app, 0, 0); // outside the popup
    assert!(!render(&mut app, 120, 30).contains("Help - [H] to close"));
}

#[test]
fn test_click_menu_item_and_launch_options_buttons() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('m'));
    click_text(&mut app, 100, 40, "Launch Options");
    assert_shows(&render(&mut app, 100, 30), &["Launch Options - "]);

    click_at(&mut app, 0, 0); // backdrop of Launch Options does not close it
    assert_shows(&render(&mut app, 100, 30), &["Launch Options - "]);

    click_text(&mut app, 100, 30, "(engine default)"); // the Skill field; focuses it and shows ◀ ▶
    click_text(&mut app, 100, 30, "▶");
    assert_shows(&render(&mut app, 100, 30), &["1 - I'm too young to die"]);
    click_text(&mut app, 100, 30, "[OK] Save");
    let screen = render(&mut app, 100, 30);
    assert!(!screen.contains("Launch Options - "));
    assert_shows(&screen, &["Launch options saved."]);

    press(&mut app, KeyCode::Char('e'));
    assert_shows(&render(&mut app, 100, 30), &["1 - I'm too young to die"]);
    click_text(&mut app, 100, 30, "[Cancel]");
    assert!(!render(&mut app, 100, 30).contains("Launch Options - "));
}

#[test]
fn test_click_clear_confirm_cancel() {
    let mut app = app(config());
    open_clear_confirm(&mut app);
    click_text(&mut app, 100, 24, "[Cancel]");
    let screen = render(&mut app, 100, 24);
    assert!(!screen.contains("Clear Config - "));
    assert_shows(&screen, &["brutal.pk3"]);
}

#[test]
fn test_scrollbar_click_and_drag() {
    let mut app = big_app();
    let screen = render(&mut app, 100, 20);
    // The tree's scrollbar is the last column of the tree box; its ↓ arrow is the bottom cell.
    let (_, down_y) = screen
        .lines()
        .enumerate()
        .map(|(y, l)| (y, l.chars().nth(99)))
        .filter(|(_, c)| *c == Some('↓'))
        .map(|(y, _)| (99u16, y as u16))
        .next()
        .expect("tree scrollbar");
    let thumb = |app: &mut App| -> Vec<u16> {
        let screen = render(app, 100, 20);
        let rows = screen.lines().enumerate().filter(|(_, l)| l.chars().nth(99) == Some('█'));
        rows.map(|(y, _)| y as u16).collect()
    };
    let top = *thumb(&mut app).first().unwrap();

    // Held anywhere on the thumb, it moves exactly with the pointer, and back.
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 99, top + 1);
    assert_eq!(thumb(&mut app)[0], top, "grabbing it moves nothing");
    let end = down_y - thumb(&mut app).len() as u16;
    for y in (top..=end).chain((top..end).rev()) {
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 50, y + 1); // the column doesn't matter
        assert_eq!(thumb(&mut app)[0], y);
    }
    // Past the end and back into the list: the last row is shown and the cursor came along.
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 99, 19);
    let screen = render(&mut app, 100, 20);
    assert_shows(&screen, &["addon39.pk3", "▸"]);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 99, 19);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 99, 0);
    assert!(render(&mut app, 100, 20).contains("addon39.pk3"), "released");

    // Beside the thumb it jumps to the pointer; the arrows scroll by a row.
    click_at(&mut app, 99, top);
    assert_eq!(thumb(&mut app)[0], top);
    assert_shows(&render(&mut app, 100, 20), &["(40)"]);
    click_at(&mut app, 99, down_y);
    let screen = render(&mut app, 100, 20);
    assert!(!screen.contains("(40)") && screen.contains("addon00.pk3"), "{}", screen);
    click_at(&mut app, 99, top - 1);
    assert_shows(&render(&mut app, 100, 20), &["(40)"]);
}

#[test]
fn test_wheel_gets_faster_when_turned_fast() {
    use std::time::{Duration, Instant};
    let mut wheel = uzdoom_loader::ui::Wheel::default();
    let mut now = Instant::now();
    let mut turn = |ms: u64, direction: isize| {
        now += Duration::from_millis(ms);
        wheel.turn(direction, now)
    };
    assert_eq!([turn(0, 1), turn(300, 1), turn(200, 1), turn(150, -1)], [1, 1, 1, -1], "step by step");
    let fast: Vec<isize> = (0..20).map(|_| turn(20, 1)).collect();
    assert!(fast.is_sorted() && fast[0] == 1 && fast[19] == 5, "{:?}", fast);
    assert_eq!(turn(20, -1), -1, "the other way starts slowly");
    assert_eq!(turn(500, -1), -1);

    // In the list, and switched off in App Settings.
    for (fast_wheel, steps) in [(true, None), (false, Some("addon09.pk3"))] {
        let mut app = big_app();
        if !fast_wheel {
            open_menu_entry(&mut app, "App Settings…");
            click_text(&mut app, 100, 30, "Faster scrolling");
            press(&mut app, KeyCode::Esc);
        }
        for _ in 0..10 {
            mouse(&mut app, MouseEventKind::ScrollDown, 5, 10);
        }
        let row = cursor_row(&render(&mut app, 100, 30));
        match steps {
            Some(addon) => assert!(row.contains(addon), "{}", row),
            None => assert!(!row.contains("addon09.pk3"), "further than 10 rows: {}", row),
        }
    }
}

#[test]
fn test_click_message_dismisses_it() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "pk3");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('w')); // refused while filtering -> message
    click_text(&mut app, 100, 24, "Clear the filter");
    assert!(!render(&mut app, 100, 24).contains("Clear the filter"));
}

#[test]
fn test_double_click_profile_loads_it() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "coop");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('d')); // deselect all -> profile modified
    press(&mut app, KeyCode::Char('o'));
    let screen = render(&mut app, 100, 24);
    let (x, y) = find(&screen, "coop ");
    click_at(&mut app, x, y);
    click_at(&mut app, x, y);
    let screen = render(&mut app, 100, 24);
    assert_shows(&screen, &["Loaded profile 'coop'", "[x] brutal.pk3"]);
}

#[test]
fn test_click_suggestion_fills_input() {
    let dir = std::env::temp_dir().join(format!("uzdoom-render-sug-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("picked.pk3"), b"").unwrap();
    let mut app = app(config());
    press(&mut app, KeyCode::Char('p'));
    type_text(&mut app, &format!("{}/", dir.display()));
    let screen = render(&mut app, 200, 24);
    let rows: Vec<&str> = screen.lines().collect();
    let input = rows.iter().position(|r| r.starts_with("│> ")).expect("the input row");
    assert!(rows[input + 1].starts_with("└──") && rows[input + 1].ends_with("──┘"), "the input box is closed:\n{}", screen);
    assert!(rows[input + 2].starts_with("┌ Suggestions"), "the suggestions have their own box:\n{}", screen);
    click_text(&mut app, 200, 24, "picked.pk3");
    assert_shows(&render(&mut app, 200, 24), &[&dir.join("picked.pk3").to_string_lossy()]);
}

#[test]
fn test_click_scan_path_double_click_toggles_checkbox() {
    let mut config = config();
    config.folders.insert(
        "/doom/mods".to_string(),
        uzdoom_loader::config::FolderInfo { expanded: true, selected: false },
    );
    let mut app = app(config);
    press(&mut app, KeyCode::Tab);
    let screen = render(&mut app, 120, 24);
    let (x, y) = find(&screen, "/doom/mods");
    click_at(&mut app, x, y);
    click_at(&mut app, x, y);
    assert_shows(&render(&mut app, 120, 24), &["[x] /doom/mods"]);
}

#[test]
fn test_pick_executable_in_launch_options() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('e')); // focus starts on Executable
    press(&mut app, KeyCode::Right); // Auto -> uzdoom (always listed)
    press(&mut app, KeyCode::Right); // -> gzdoom (always listed)
    assert_shows(&render(&mut app, 100, 30), &["◀ gzdoom - "]);
    press(&mut app, KeyCode::Enter);
    let screen = render(&mut app, 120, 24);
    assert!(screen.contains("[GZDOOM DETECTED]") || screen.contains("[GZDOOM NOT FOUND]"), "{}", screen);

    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, 120, 24), &["$ [FAKE] gzdoom -file"]);
}

#[test]
fn test_exec_override_wins_and_is_shown() {
    let mut config = config();
    config.settings.executable = "gzdoom".to_string();
    let file = std::env::temp_dir().join(format!("uzdoom-render-override-{}.json", std::process::id()));
    let mut app = App::new(config, file, "uzdoom", true).with_exec_override(Some("/opt/custom/doom"));
    assert_eq!(app.game_exec(), "/opt/custom/doom");
    press(&mut app, KeyCode::Char('e'));
    assert_shows(&render(&mut app, 100, 30), &["this run uses --exec /opt/custom/doom", "gzdoom - "]);
}

#[test]
fn test_double_click_tree_toggles_addon_and_folder() {
    let mut app = app(config());
    let screen = render(&mut app, 100, 24);
    let (x, y) = find(&screen, "maps.wad");
    click_at(&mut app, x, y);
    assert!(cursor_row(&render(&mut app, 100, 24)).contains("maps.wad"), "single click selects");
    assert_shows(&render(&mut app, 100, 24), &["[ ] maps.wad"]);
    click_at(&mut app, x, y);
    assert_shows(&render(&mut app, 100, 24), &["[x] maps.wad"]);

    let (fx, fy) = find(&render(&mut app, 100, 24), "/doom/mods");
    click_at(&mut app, fx, fy);
    assert_shows(&render(&mut app, 100, 24), &["▼ /doom/mods"]); // one click on the name only selects
    click_at(&mut app, fx, fy);
    let screen = render(&mut app, 100, 24);
    assert!(screen.contains("▶ /doom/mods") && !screen.contains("maps.wad"), "double-click collapses:\n{}", screen);
}

#[test]
fn test_click_on_a_checkbox_toggles_it() {
    let mut config = config();
    config.folders.insert("/doom/mods".to_string(), uzdoom_loader::config::FolderInfo { expanded: true, selected: false });
    config.folders.insert("/gone".to_string(), uzdoom_loader::config::FolderInfo { expanded: true, selected: false });
    config.missing_scan_paths = vec!["/gone".to_string()];
    let mut app = app(config);
    let (x, y) = find(&render(&mut app, 100, 24), "[ ] maps.wad");
    // Any of its three cells; every click counts, however fast they come.
    for (cell, shown) in [(0, "[x] maps.wad"), (0, "[ ] maps.wad"), (1, "[x] maps.wad"), (2, "[ ] maps.wad")] {
        click_at(&mut app, x + cell, y);
        assert_shows(&render(&mut app, 100, 24), &[shown]);
    }
    for beside in [x - 1, x + 3] {
        click_at(&mut app, beside, y);
        assert_shows(&render(&mut app, 100, 24), &["[ ] maps.wad"]);
    }

    press(&mut app, KeyCode::Tab);
    for path in ["/doom/mods", "/gone"] {
        let (x, y) = find(&render(&mut app, 100, 24), &format!("[ ] {}", path));
        click_at(&mut app, x, y);
        assert_shows(&render(&mut app, 100, 24), &[&format!("[x] {}", path)]);
        click_at(&mut app, x + 2, y);
        assert_shows(&render(&mut app, 100, 24), &[&format!("[ ] {}", path)]);
    }
}

#[test]
fn test_click_on_the_arrow_folds_the_folder() {
    let mut app = app(config());
    let (x, y) = find(&render(&mut app, 100, 24), "▼ /doom/mods");
    // Every click counts, however fast they come.
    for shown in ["▶ /doom/mods", "▼ /doom/mods", "▶ /doom/mods"] {
        click_at(&mut app, x, y);
        assert_shows(&render(&mut app, 100, 24), &[shown]);
    }
    // The cells beside the arrow work too: it is a small target.
    click_at(&mut app, x - 2, y);
    assert_shows(&render(&mut app, 100, 24), &["▼ /doom/mods"]);
    click_at(&mut app, x + 1, y);
    assert_shows(&render(&mut app, 100, 24), &["▶ /doom/mods"]);
    click_at(&mut app, x, y);

    // The same cells on an addon only select it.
    click_at(&mut app, x, y + 1);
    let screen = render(&mut app, 100, 24);
    assert!(cursor_row(&screen).contains('['), "an addon is selected:\n{}", screen);
    assert_shows(&screen, &["▼ /doom/mods"]);

    // While filtering, folding is refused as with the keys.
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Char('w'));
    click_at(&mut app, x, y);
    assert_shows(&render(&mut app, 100, 24), &["Folders are shown expanded while filtering"]);
}

#[test]
fn test_folding_a_folder_listed_twice_keeps_the_cursor_on_the_clicked_header() {
    for enter in [false, true] {
        let mut config = Config::default();
        for path in ["/doom/a/one.wad", "/doom/a/two.wad", "/doom/b/mid.wad", "/doom/a/three.wad", "/doom/c/x.wad", "/doom/c/y.wad"] {
            config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: false });
            config.addon_order.push(path.to_string());
        }
        let mut app = app(config);
        let screen = render(&mut app, 100, 30);
        let y = screen.lines().enumerate().filter(|(_, l)| l.contains("▼ a (")).nth(1).unwrap().0 as u16;
        let (x, _) = find(&screen, "▼ a (");
        if enter {
            click_at(&mut app, x + 5, y);
            press(&mut app, KeyCode::Enter);
        } else {
            click_at(&mut app, x, y);
        }
        // Both headers of the folder fold, so the rows above the clicked one shrink.
        let screen = render(&mut app, 100, 30);
        assert_eq!(screen.matches("▶ a (").count(), 2, "\n{}", screen);
        assert!(cursor_row(&screen).contains("▶ a (1)"), "enter: {}\n{}", enter, screen);
    }
}

#[test]
fn test_esc_closes_missing_report() {
    let mut config = config();
    config.check_addon_paths(); // the /doom/mods files don't exist, so all three are missing
    let mut app = app(config);
    press(&mut app, KeyCode::Char('m'));
    let index = app.get_menu_commands().iter().position(|(n, _, _)| *n == "Check Missing Files").unwrap();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('m'));
    for _ in 0..index {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 100, 30), &["Missing Addons Report", "brutal.pk3"]);
    press(&mut app, KeyCode::Esc);
    assert!(!render(&mut app, 100, 30).contains("Missing Addons Report"));
}

#[test]
fn test_filter_without_matches_can_be_edited_and_cleared() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "zzz");
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 100, 24), &["filter: zzz"]);

    // `/` edits the filter again even though the tree is empty.
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 100, 24), &["filter: zz"]);

    // Esc clears it.
    press(&mut app, KeyCode::Esc);
    let screen = render(&mut app, 100, 24);
    assert!(!screen.contains("filter:"), "{}", screen);
    assert_shows(&screen, &["brutal.pk3", "maps.wad"]);
}

#[test]
fn test_click_clear_hint_with_filter_without_matches() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "zzz");
    press(&mut app, KeyCode::Enter);
    click_text(&mut app, 100, 24, "[Esc]Clear");
    assert!(!render(&mut app, 100, 24).contains("filter:"));
}

#[test]
fn test_delete_folder_while_filtering_keeps_hidden_addons() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "pk3");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Home); // the /doom/mods header
    press(&mut app, KeyCode::Delete);
    let screen = render(&mut app, 100, 24);
    assert_shows(&screen, &["Deleted 2 matching addons from /doom/mods"]);
    press(&mut app, KeyCode::Esc); // clear the filter
    let screen = render(&mut app, 100, 24);
    assert_shows(&screen, &["maps.wad", "1 addon "]);
    assert!(!screen.contains("brutal.pk3") && !screen.contains("hud.pk3"), "{}", screen);
}

/// /a/1.pk3, /b/2.pk3, /a/3.pk3: folder /a has two headers (one per run).
fn split_folder_app() -> App {
    let mut config = Config::default();
    for path in ["/a/1.pk3", "/b/2.pk3", "/a/3.pk3"] {
        config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: false });
        config.addon_order.push(path.to_string());
    }
    app(config)
}

/// Folder header rows (the lines showing a folder path), top to bottom.
fn header_rows(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter(|l| l.contains(" /a") || l.contains(" /b"))
        .map(|l| l.trim().to_string())
        .collect()
}

#[test]
fn test_collapse_from_second_run_keeps_cursor_on_that_run() {
    let mut app = split_folder_app();
    press(&mut app, KeyCode::End); // /a/3.pk3, in the second /a run
    press(&mut app, KeyCode::Left); // collapse /a
    let screen = render(&mut app, 100, 24);
    let headers = header_rows(&screen);
    assert_eq!(headers.len(), 3, "{}", screen);
    assert!(headers[2].contains('▸'), "cursor must be on the second /a header:\n{}", screen);
    // `w` now moves that run, which merges it with the first /a run.
    press(&mut app, KeyCode::Char('w'));
    let headers = header_rows(&render(&mut app, 100, 24));
    assert_eq!(headers.len(), 2, "{:?}", headers);
    assert!(headers[0].contains("/a") && headers[0].contains('▸'), "{:?}", headers);
}

#[test]
fn test_collapse_all_keeps_cursor_on_second_run_header() {
    let mut app = split_folder_app();
    for _ in 0..4 {
        press(&mut app, KeyCode::Down); // header of the second /a run
    }
    press(&mut app, KeyCode::Char('-'));
    let screen = render(&mut app, 100, 24);
    let headers = header_rows(&screen);
    assert_eq!(headers.len(), 3, "{}", screen);
    assert!(headers[2].contains('▸'), "cursor must stay on the second /a header:\n{}", screen);
}

#[test]
fn test_enter_on_ignore_interrupts_a_running_search() {
    let mut app = app(config()); // its addons don't exist, so they are missing
    open_menu_entry(&mut app, "Check Missing Files");
    assert_shows(&render(&mut app, 100, 30), &["Missing Addons Report", "brutal.pk3"]);
    press(&mut app, KeyCode::Char('r')); // start searching
    press(&mut app, KeyCode::Enter); // "Ignore & Continue" is preselected
    // Like `i`/Esc: the running search is interrupted first, the report stays open to show that.
    assert!(app.is_popup_active());
    assert_shows(&render(&mut app, 100, 30), &["Missing Addons Report"]);
}

#[test]
fn test_footer_hint_click_while_typing_filter_is_a_command() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "pk");
    click_text(&mut app, 140, 24, "[H]elp");
    assert_shows(&render(&mut app, 140, 24), &["Help - [H] to close"]);
    press(&mut app, KeyCode::Esc);
    let screen = render(&mut app, 140, 24);
    assert!(!screen.contains("filter: pkh"), "the click was typed into the filter:\n{}", screen);
    assert_shows(&screen, &["filter: pk"]);
}

#[test]
fn test_launch_options_with_out_of_range_skill_does_not_panic() {
    let mut config = config();
    config.settings.skill = Some(0); // not normalized: built in memory, not loaded
    let mut app = app(config);
    press(&mut app, KeyCode::Char('e'));
    assert_shows(&render(&mut app, 100, 30), &["Skill"]);
}

#[test]
fn test_launch_with_unparseable_post_args_is_refused() {
    let mut config = config();
    config.settings.post_args = "+name \"Doom guy".to_string();
    let mut app = app(config);
    press(&mut app, KeyCode::Char('r'));
    let screen = render(&mut app, 120, 24);
    assert_shows(&screen, &["Not launched: Post args"]);
    assert!(!screen.contains("launched with"), "{}", screen);
}

#[test]
fn test_failed_exit_replaces_folder_menu_but_not_input_popups() {
    let mut app = app(config());
    press(&mut app, KeyCode::Tab); // Mod Folders
    press(&mut app, KeyCode::Char('m')); // folder menu: holds no input
    app.show_launch_error("UZDoom exited with exit status: 1".to_string());
    assert_shows(&render(&mut app, 100, 30), &["UZDoom exited with exit status: 1"]);

    let mut app = app_with_launch_options();
    app.show_launch_error("UZDoom exited with exit status: 1".to_string());
    let screen = render(&mut app, 100, 30);
    assert!(!screen.contains("exited with"), "Launch Options must stay open:\n{}", screen);
}

fn app_with_launch_options() -> App {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('e'));
    app
}

#[test]
fn test_split_folder_headers_show_their_run_counts() {
    let mut app = split_folder_app();
    let headers = header_rows(&render(&mut app, 100, 24));
    assert_eq!(headers.len(), 3);
    assert!(headers.iter().all(|h| h.contains("(1)")), "each run has one addon: {:?}", headers);
}

#[test]
fn test_folder_menu_names_the_key_that_switches_to_addons() {
    let mut app = app(config());
    press(&mut app, KeyCode::Tab); // Mod Folders
    press(&mut app, KeyCode::Char('m'));
    let row = render(&mut app, 100, 30).lines().find(|l| l.contains("Switch to Addons")).unwrap().to_string();
    assert!(row.contains("Shift+Tab"), "{}", row);
    // And that key really goes there.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::BackTab);
    assert_shows(&render(&mut app, 100, 30), &["Addons (load order: "]);
}

#[test]
fn test_expand_collapse_refused_while_filtering() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "pk3");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Home); // folder header
    for key in [KeyCode::Left, KeyCode::Char('-'), KeyCode::Enter] {
        press(&mut app, key);
        assert_shows(&render(&mut app, 120, 24), &["Clear the filter (Esc) to expand or collapse"]);
    }
    // Nothing was collapsed behind the filter.
    press(&mut app, KeyCode::Esc);
    assert_shows(&render(&mut app, 120, 24), &["brutal.pk3", "maps.wad", "hud.pk3"]);
}

#[test]
fn test_custom_executable_in_launch_options() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('e')); // focus starts on Executable, on Auto
    press(&mut app, KeyCode::Left); // Auto wraps around to Custom
    assert_shows(&render(&mut app, 120, 30), &["◀ Custom:", "(empty = Auto)"]);
    type_text(&mut app, "/opt/doom/gzdoom");
    let screen = render(&mut app, 120, 30);
    assert_shows(&screen, &["◀ Custom:  /opt/doom/gzdoom", "command, path or flatpak:<app id> (not found)"]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.game_exec(), "/opt/doom/gzdoom");
    assert_shows(&render(&mut app, 120, 24), &["[GZDOOM NOT FOUND]"]);

    press(&mut app, KeyCode::Char('e')); // reopens on Custom with the typed command
    assert_shows(&render(&mut app, 120, 30), &["Custom:  /opt/doom/gzdoom"]);
    press(&mut app, KeyCode::Right); // Custom -> Auto
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config().settings.executable, "");
}

#[test]
fn test_console_renders_ansi_colors_without_escape_codes() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('r')); // the fake game prints its first line in color
    // The fake game's thread prints it right away, but not necessarily before we look.
    let start = std::time::Instant::now();
    while !render(&mut app, 100, 24).contains("(fake mode)") && start.elapsed().as_secs() < 2 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.check_console_output();
    }
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal
        .draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let screen: Vec<String> =
        (0..24).map(|y| (0..100).map(|x| buffer[(x, y)].symbol().to_string()).collect()).collect();
    let row = screen.iter().position(|l| l.contains("UZDoom (fake mode)")).expect("banner line shown");
    assert!(!screen.join("\n").contains("[1;38;2"), "escape codes are not printed");
    let x = screen[row].find("UZDoom").unwrap() as u16;
    let cell = &buffer[(x, row as u16)];
    assert_eq!(cell.fg, ratatui::style::Color::Rgb(255, 85, 85));
    assert!(cell.modifier.contains(ratatui::style::Modifier::BOLD));
    press(&mut app, KeyCode::Char('t'));
}

#[cfg(unix)]
/// Open Import and replace the prefilled source with `command`.
fn import_command(app: &mut App, command: &str) {
    press(app, KeyCode::Char('i'));
    app.handle_key(KeyCode::Char('u'), KeyModifiers::CONTROL); // clear the prefilled game.log path
    type_text(app, command);
    press(app, KeyCode::Enter);
}

#[test]
fn test_import_input_starts_with_the_game_log() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('i'));
    assert_shows(&render(&mut app, 120, 30), &["Import Setup", "uzdoom-loader/game.log", "engine log"]);
    app.handle_key(KeyCode::Char('u'), KeyModifiers::CONTROL);
    type_text(&mut app, "-file nothing.pk3");
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 120, 30), &["No game executable found"]);
}

#[cfg(unix)]
#[test]
fn test_import_command_load() {
    let mut app = app(config());
    import_command(&mut app, "gzdoom -skill 2 -file /doom/mods/maps.wad /doom/mods/brutal.pk3 /nope/x.pk3 +map MAP07");
    let screen = render(&mut app, 120, 34);
    assert_shows(
        &screen,
        &[
            "Read from a launch command.",
            "Executable: gzdoom (GZDoom)",
            "Skill: 2",
            "Post args: +map MAP07",
            "Addons in load order (3)",
            "✓ /doom/mods/maps.wad",
            "✗ /nope/x.pk3",
            "Relative paths are read from",
            "Save as profile: ",
            "(optional: type a name)",
            "[Load]   [Only save profile]   [Cancel]",
        ],
    );
    press(&mut app, KeyCode::Enter);
    let config = app.config();
    let enabled: Vec<String> = config.get_ordered_enabled().into_iter().map(|(k, _)| k).collect();
    assert_eq!(enabled, ["/doom/mods/maps.wad", "/doom/mods/brutal.pk3"]);
    assert_eq!(config.settings.skill, Some(2));
    assert_eq!(config.settings.post_args, "+map MAP07");
    assert_eq!(config.active_profile, None);
    assert_shows(&render(&mut app, 120, 24), &["Loaded 2 addons (N saves the setup as a profile)", "skipped /nope/x.pk3"]);
}

#[cfg(unix)]
#[test]
fn test_import_saves_profile_with_mouse_and_esc_goes_back() {
    let mut app = app(config());
    import_command(&mut app, "uzdoom -file /doom/mods/hud.pk3");
    press(&mut app, KeyCode::Esc); // back to the source
    assert_shows(&render(&mut app, 120, 30), &["[Enter]Read"]);
    press(&mut app, KeyCode::Enter);
    click_text(&mut app, 120, 30, "[Only save profile]");
    assert_shows(&render(&mut app, 120, 30), &["Type a name for the profile."]);
    type_text(&mut app, "hud only");
    click_text(&mut app, 120, 30, "[Only save profile]");
    let config = app.config();
    assert_eq!(config.profiles["hud only"].enabled, ["/doom/mods/hud.pk3"]);
    assert_eq!(config.active_profile, None, "saved, not loaded");
    assert!(config.addons["/doom/mods/brutal.pk3"].enabled, "the current setup is unchanged");

    // The same setup again: it says that it is that profile, and loading it makes that the active one.
    import_command(&mut app, "uzdoom -file /doom/mods/hud.pk3");
    assert_shows(&render(&mut app, 120, 30), &["(this is your profile 'hud only')"]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config().active_profile.as_deref(), Some("hud only"));
    assert_eq!(app.config().profiles.len(), 1);
    assert_shows(&render(&mut app, 120, 30), &["Loaded profile 'hud only' with 1 addon"]);

    // Another one, with a name: loaded and saved.
    import_command(&mut app, "uzdoom -file /doom/mods/maps.wad");
    type_text(&mut app, "maps");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config().active_profile.as_deref(), Some("maps"));
    assert_eq!(app.config().profiles["maps"].enabled, ["/doom/mods/maps.wad"]);
}

#[cfg(unix)]
#[test]
fn test_paste_goes_into_text_fields_only() {
    let mut app = app(config());
    app.handle_paste("q"); // no text field: not a quit command
    assert_shows(&render(&mut app, 100, 24), &["Addons (load order: "]);
    press(&mut app, KeyCode::Char('i'));
    app.handle_key(KeyCode::Char('u'), KeyModifiers::CONTROL);
    app.handle_paste("gzdoom \\\n  -file /doom/mods/hud.pk3\n");
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 120, 30), &["✓ /doom/mods/hud.pk3"]);
}

/// A history file with two launches (an hour apart) and a save written during the first one.
fn app_with_history(name: &str) -> (App, std::path::PathBuf) {
    use uzdoom_loader::history::{save, Launch};
    let dir = std::env::temp_dir().join(format!("uzdoom-render-history-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let saves = dir.join("savegames/doom.id.doom2");
    std::fs::create_dir_all(&saves).unwrap();
    let t0 = 1_800_000_000;
    let mut first = Launch {
        started: t0,
        ended: Some(t0 + 1800),
        executable: "gzdoom".into(),
        addons: vec!["/doom/mods/maps.wad".into(), "/doom/mods/hud.pk3".into()],
        profile: Some("coop".into()),
        exit: Some("GZDoom exited normally".into()),
        ..Default::default()
    };
    first.settings.skill = Some(3);
    first.settings.post_args = "+map MAP07".into();
    let second = Launch { started: t0 + 3600, ended: Some(t0 + 4000), executable: "uzdoom".into(), ..Default::default() };
    let file = dir.join("launches.json");
    save(&file, &[first, second]).unwrap();
    // The save needs LIB1 (in core.pk3, an addon) and LIB9 (only in an older file next to the scan path).
    let save01 = saves.join("save01.zds");
    common::write_save(&save01, "MAP07", "core.pk3", &[("LIB1", 100), ("LIB9", 5)]);
    let current = dir.join("mods/current");
    let old = dir.join("mods/old");
    std::fs::create_dir_all(&current).unwrap();
    std::fs::create_dir_all(&old).unwrap();
    common::write_zip(&current.join("core.pk3"), &[("acs/Lib1.o", &[0; 116], true)]);
    common::write_zip(&old.join("lib9-v1.pk3"), &[("acs/LIB9.o", &[0; 21], false)]);
    let mtime = std::time::UNIX_EPOCH + std::time::Duration::from_secs(t0 + 600);
    std::fs::File::options().write(true).open(&save01).unwrap().set_modified(mtime).unwrap();
    let mut config = config();
    config.add_folders(std::slice::from_ref(&current));
    let app = app(config).with_history(Some(file), vec![saves.parent().unwrap().to_path_buf()]);
    (app, dir)
}

#[test]
fn test_history_lists_launches_with_their_saves() {
    let (mut app, dir) = app_with_history("list");
    press(&mut app, KeyCode::Char('l'));
    let screen = render(&mut app, 130, 30);
    assert_shows(&screen, &["Launch History", "0 addons", "2 addons", "1 save ", "[coop]", "Saves made then: none found"]);
    assert_shows(&screen, &["Launch History (2 launches, newest first)", "[Enter]Restore setup"]);
    let newest = screen.find("0 addons").unwrap();
    assert!(newest < screen.find("2 addons").unwrap(), "newest first");
    press(&mut app, KeyCode::Down);
    assert_shows(
        &render(&mut app, 130, 30),
        &["Engine: GZDoom", "Skill: 3", "Post args: +map MAP07", "Saves made then: save01.zds \"test\" (", "Addons (2): maps.wad, hud.pk3"],
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_history_groups_launches_with_the_same_setup() {
    use uzdoom_loader::history::{save, Launch};
    let dir = std::env::temp_dir().join(format!("uzdoom-render-groups-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let t0 = 1_800_000_000;
    let run = |start: u64, secs: u64, addons: &[&str], exit: &str| Launch {
        started: t0 + start,
        ended: Some(t0 + start + secs),
        executable: "uzdoom".into(),
        addons: addons.iter().map(|a| format!("/doom/mods/{}", a)).collect(),
        exit: Some(exit.into()),
        ..Default::default()
    };
    let (ok, crash) = ("UZDoom exited cleanly", "UZDoom exited with exit status: 139");
    let launches = [
        run(0, 60, &["brutal.pk3", "hud.pk3"], ok),
        run(3600, 30, &["maps.wad", "hud.pk3"], crash),
        run(7200, 600, &["maps.wad", "hud.pk3"], ok),
        run(10_800, 5400, &["maps.wad", "hud.pk3"], ok),
        run(18_000, 20, &["hud.pk3", "brutal.pk3"], crash),
    ];
    let file = dir.join("launches.json");
    save(&file, &launches).unwrap();
    let mut app = app(config()).with_history(Some(file), vec![]);
    press(&mut app, KeyCode::Char('3'));
    let screen = render(&mut app, 130, 34);
    assert_shows(
        &screen,
        &[
            "Launch History (5 launches, newest first)",
            "20 s         ! failed     2 addons   other order",
            "×3   1 h 40 min   ! 1 failed   2 addons   +1 -1 addons",
            "1 min                     2 addons   current setup",
            "Restoring it changes the load order.",
            "20 s, ! UZDoom exited with exit status: 139",
        ],
    );
    press(&mut app, KeyCode::Down);
    assert_shows(&render(&mut app, 130, 34), &["Restoring it enables maps.wad; disables brutal.pk3.", "Played 3 times, last ", "All launches: "]);
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 130, 34), &["✓ /doom/mods/maps.wad", "✓ /doom/mods/hud.pk3"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_history_restores_a_launch_through_the_import_preview() {
    let (mut app, dir) = app_with_history("restore");
    press(&mut app, KeyCode::Char('l'));
    click_text(&mut app, 130, 30, "[coop]");
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 130, 34), &["Read from a launch on", "✓ /doom/mods/maps.wad", "✓ /doom/mods/hud.pk3"]);
    press(&mut app, KeyCode::Esc); // back to the history, same launch selected
    assert_shows(&render(&mut app, 130, 30), &["Launch History", "Saves made then: save01.zds"]);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let config = app.config();
    let enabled: Vec<String> = config.get_ordered_enabled().into_iter().map(|(k, _)| k).collect();
    assert_eq!(enabled, ["/doom/mods/maps.wad", "/doom/mods/hud.pk3"]);
    assert_eq!(config.settings.executable, "gzdoom");
    assert_eq!(config.settings.skill, Some(3));
    assert_shows(&render(&mut app, 130, 30), &["Loaded 2 addons", "Addons (load order"]); // and shows them
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_number_keys_switch_tabs() {
    let mut app = app(config());
    let screen = render(&mut app, 100, 30);
    assert_shows(&screen, &[" [1]Addons | [2]Mod Folders | [3]History | [4]Saves | [5]Console "]);
    for (key, title) in [
        ('2', "Mod Folders (0 folders)"),
        ('3', "No launches recorded yet"),
        ('4', "No savegames found"),
        ('5', "The game's output shows up here"),
        ('1', "Addons (load order"),
    ] {
        press(&mut app, KeyCode::Char(key));
        assert_shows(&render(&mut app, 100, 30), &[title]);
    }
    for key in ['0', '6', '9'] {
        press(&mut app, KeyCode::Char(key));
        assert_shows(&render(&mut app, 100, 30), &["Addons (load order"]);
    }
    // Tab goes through all of them, both ways.
    for title in ["The game's output", "No savegames found", "No launches recorded yet", "Mod Folders (0", "Addons (load"] {
        press(&mut app, KeyCode::BackTab);
        assert_shows(&render(&mut app, 100, 30), &[title]);
    }
    press(&mut app, KeyCode::Tab);
    assert_shows(&render(&mut app, 100, 30), &["Mod Folders (0"]);
    press(&mut app, KeyCode::Char('1'));

    // Where text is typed, a digit is text.
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Char('3'));
    assert_shows(&render(&mut app, 100, 30), &["filter: 3"]);
}

#[test]
fn test_narrow_tab_bar_names_only_the_current_tab() {
    let mut app = app(config());
    let screen = render(&mut app, 50, 30);
    assert_shows(&screen, &[" [1]Addons | [2] | [3] | [4] | [5] "]);
    let (x, y) = find(&screen, "| [3] |");
    click_at(&mut app, x + 2, y);
    assert_shows(&render(&mut app, 50, 30), &[" [1] | [2] | [3]History | [4] | [5] ", "No launches recorded yet"]);
}

#[test]
fn test_history_tabs_keep_the_selection_and_show_new_saves() {
    let (mut app, dir) = app_with_history("refresh");
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('4'));
    assert_shows(&render(&mut app, 130, 30), &["Saves (1 save, newest first)"]);
    press(&mut app, KeyCode::Char('3'));
    assert_shows(&render(&mut app, 130, 30), &["Saves made then: save01.zds"]); // still the older launch

    // The newest save stays selected when it was; an older one stays itself.
    let saves = dir.join("savegames/doom.id.doom2");
    let add_save = |name: &str, time: u64| {
        common::write_save(&saves.join(name), "MAP01", "core.pk3", &[]);
        common::set_mtime(&saves.join(name), time);
    };
    add_save("save02.zds", 1_800_000_700);
    press(&mut app, KeyCode::Char('4'));
    let details = |app: &mut App| {
        let screen = render(app, 130, 30);
        let folder = format!("{0}doom.id.doom2{0}", std::path::MAIN_SEPARATOR);
        screen.lines().find(|l| l.contains(&folder)).unwrap_or_else(|| panic!("{}", screen)).to_string()
    };
    assert!(details(&mut app).contains("save02.zds"));
    press(&mut app, KeyCode::Down);
    add_save("save03.zds", 1_800_000_800);
    press(&mut app, KeyCode::Char('4'));
    assert_shows(&render(&mut app, 130, 30), &["Saves (3 saves", "save03.zds"]);
    assert!(details(&mut app).contains("save01.zds"));

    // While the game runs, the list follows the folder by itself.
    open_menu_entry(&mut app, "Play Current Setup");
    if render(&mut app, 130, 30).contains("[Launch anyway]") {
        press(&mut app, KeyCode::Enter);
    }
    press(&mut app, KeyCode::Char('4'));
    add_save("save04.zds", 1_800_000_900);
    let start = std::time::Instant::now();
    while !render(&mut app, 130, 30).contains("save04.zds") && start.elapsed().as_secs() < 10 {
        app.check_history();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_shows(&render(&mut app, 130, 30), &["Saves (4 saves", "save04.zds", "[T]Stop"]);
    press(&mut app, KeyCode::Char('t'));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_saves_are_listed_by_their_name_in_the_game() {
    let (mut app, dir) = app_with_history("names");
    let saves = dir.join("savegames/doom.id.doom2");
    let write = |file: &str, title: &str, time: u64| {
        let path = saves.join(file);
        common::write_named_save(&path, (title, "Ruins"), "MAP05", "core.pk3", &[], &[]);
        common::set_mtime(&path, time);
    };
    write("save02.zds", "\\u001cGbefore \\u001c[Red]the boss", 1_800_000_700);
    std::fs::write(saves.join("old.zds"), b"not a zip").unwrap();
    common::set_mtime(&saves.join("old.zds"), 1_800_000_800);
    press(&mut app, KeyCode::Char('4'));
    let screen = render(&mut app, 140, 30);
    assert_shows(&screen, &["before the boss   MAP05 - Ruins   save02.zds", "old.zds", "Its name can't be read"]);
    // Overwritten in the game with another name.
    write("save02.zds", "after the boss", 1_800_000_900);
    press(&mut app, KeyCode::Char('4'));
    let screen = render(&mut app, 140, 30);
    assert_shows(&screen, &["after the boss   MAP05 - Ruins"]);
    assert!(!screen.contains("before the boss"), "{}", screen);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_menu_of_the_history_tabs() {
    let (mut app, dir) = app_with_history("menu");
    press(&mut app, KeyCode::Char('3'));
    open_menu_entry(&mut app, "Restore Setup…");
    assert_shows(&render(&mut app, 130, 34), &["Import Setup", "Read from a launch on"]);
    press(&mut app, KeyCode::Esc);
    open_menu_entry(&mut app, "Saves");
    assert!(app.get_menu_commands().iter().all(|(name, _, _)| *name != "Move Up"), "no addon commands here");
    open_menu_entry(&mut app, "What the Save Needs…");
    assert_shows(&render(&mut app, 130, 34), &["Savegame - ", "Map WAD: core.pk3"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_launch_is_recorded_in_the_history() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('l'));
    assert_shows(&render(&mut app, 130, 30), &["running", "2 addons"]);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('t'));
    let start = std::time::Instant::now();
    while app.launches()[0].ended.is_none() && start.elapsed().as_secs() < 5 {
        app.check_console_output();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let launches = app.launches();
    assert_eq!(launches.len(), 1);
    assert!(launches[0].ended.is_some(), "the exit is recorded: {:?}", launches[0]);
}

#[test]
fn test_saves_tab_and_save_inspector() {
    let (mut app, dir) = app_with_history("inspector");
    press(&mut app, KeyCode::Char('l'));
    click_text(&mut app, 130, 34, "[4]Saves");
    assert_shows(&render(&mut app, 130, 34), &["test   MAP07 - Test   save01.zds", "doom.id.doom2", "launch ", "\"test\" · MAP07 - Test · Time: 00:01:00", "Made during the launch on"]);
    press(&mut app, KeyCode::Enter);
    let screen = render(&mut app, 124, 40);
    assert_shows(
        &screen,
        &[
            "save01.zds: \"test\" - MAP07 - Test · Time: 00:01:00",
            "IWAD DOOM2.WAD",
            "Map WAD: core.pk3",
            "✓ LIB1  core.pk3",
            "✗ LIB9  in none of your addons",
            "1. core.pk3",
            "Search nearby folders looks for the files with them in",
            "[Use these addons]",
            "[Restore its launch]",
        ],
    );

    // The older file next to the scan path has LIB9.
    click_text(&mut app, 124, 40, "[Search nearby folders]");
    let start = std::time::Instant::now();
    while !render(&mut app, 124, 40).contains("Found 1 file") && start.elapsed().as_secs() < 5 {
        app.check_save_search();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let screen = render(&mut app, 124, 40);
    assert_shows(&unwrapped(&screen), &["Found 1 file: 1 of 1 unresolved modules now matched", "✓ LIB9", "lib9-v1.pk3 (not an addon yet)"]);
    assert!(!screen.contains("[Search nearby folders]"), "nothing left to search for");

    // Use these addons: the Import preview adds the new file; Esc comes back here, then to the Saves tab.
    assert_shows(&screen, &["[Play this save]"]); // everything it needs was found
    click_text(&mut app, 124, 40, "[Use these addons]");
    assert_shows(&unwrapped(&render(&mut app, 124, 40)), &["Read from a savegame save01.zds", "✓ ", "core.pk3", "+ ", "lib9-v1.pk3 (new, will be added)"]);
    press(&mut app, KeyCode::Esc);
    assert_shows(&render(&mut app, 124, 40), &["✓ LIB9"]);
    press(&mut app, KeyCode::Esc);
    assert_shows(&render(&mut app, 130, 34), &["Saves (1 save, newest first)", "[Enter]What it needs"]);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter); // Use these addons
    press(&mut app, KeyCode::Enter);
    let config = app.config();
    let enabled: Vec<String> = config.get_ordered_enabled().into_iter().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into()).collect();
    assert_eq!(enabled, ["core.pk3"], "reopened: the earlier search result is not kept");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save made with core-1.0.pk3 and guns.pk3 (its recorded launch); core-1.1.pk3 is enabled instead.
fn app_with_playable_save(name: &str) -> (App, std::path::PathBuf) {
    app_with_playable_save_and_iwad(name, "")
}

fn app_with_playable_save_and_iwad(name: &str, iwad: &str) -> (App, std::path::PathBuf) {
    use uzdoom_loader::history::{save, Launch};
    let dir = std::env::temp_dir().join(format!("uzdoom-render-play-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (saves, mods) = (dir.join("savegames/doom.id.doom2"), dir.join("mods"));
    std::fs::create_dir_all(&saves).unwrap();
    std::fs::create_dir_all(&mods).unwrap();
    for (file, size) in [("core-1.0.pk3", 116), ("core-1.1.pk3", 130)] {
        common::write_zip(&mods.join(file), &[("LOADACS", b"Core", false), ("acs/Core.o", &vec![0; size], true)]);
    }
    common::write_zip(&mods.join("guns.pk3"), &[("zscript.txt", b"class BigGun : Weapon {}", true)]);
    let zds = saves.join("save01.zds");
    common::write_save_with(&zds, "MAP07", "DOOM2.WAD", &[("CORE", 100)], &["BigGun", "Zombieman"]);
    let t0 = 1_800_000_000;
    common::set_mtime(&zds, t0 + 600);
    let path = |f: &str| mods.join(f).to_string_lossy().into_owned();
    let mut launch = Launch {
        started: t0,
        ended: Some(t0 + 1800),
        executable: "uzdoom".into(),
        addons: vec![path("core-1.0.pk3"), path("guns.pk3")],
        ..Default::default()
    };
    launch.settings.warp = "7".into();
    let file = dir.join("launches.json");
    save(&file, &[launch]).unwrap();
    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&mods));
    config.settings.iwad = iwad.to_string();
    for addon in config.addons.values_mut() {
        addon.enabled = addon.path.ends_with("core-1.1.pk3");
    }
    (app(config).with_history(Some(file), vec![dir.join("savegames")]), dir)
}

#[test]
fn test_launch_warns_when_the_last_save_would_not_load() {
    let (mut app, dir) = app_with_playable_save("warning");
    press(&mut app, KeyCode::Char('r'));
    let screen = render(&mut app, 100, 30);
    assert_shows(
        &screen,
        &[
            "Your last save won't load with these addons:",
            "save01.zds \"test\", MAP07",
            "• core-1.1.pk3 is enabled instead of core-1.0.pk3",
            "• guns.pk3 isn't enabled",
            "[Launch anyway]   [Play the save]   [Inspect save]   [Cancel]",
        ],
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.launches().len() == 1, "cancelled");
    press(&mut app, KeyCode::Char('r'));
    click_text(&mut app, 100, 30, "[Launch anyway]");
    assert_eq!(app.launches().len(), 2, "launched");
    assert_eq!(app.config().get_ordered_enabled().len(), 1, "the setup stays as it was");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_launch_warning_plays_the_save_with_its_addons() {
    let (mut app, dir) = app_with_playable_save("warning-play");
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, WIDE, 30), &["launched with 2 addons, loading save01.zds"]);
    assert_eq!(app.config().get_ordered_enabled().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);

    // An addon of the save is gone: no button for it, and the file is named.
    let (mut app, dir) = app_with_playable_save("warning-gone");
    std::fs::remove_file(dir.join("mods/core-1.0.pk3")).unwrap();
    press(&mut app, KeyCode::Char('r'));
    let screen = render(&mut app, 100, 30);
    assert_shows(&screen, &["core-1.1.pk3 is another version than the save's", "[Launch anyway]   [Inspect save]"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `app_with_playable_save` with an addon that takes a while to read, right after pressing R.
fn app_checking(name: &str) -> (App, std::path::PathBuf) {
    let (mut app, dir) = app_with_playable_save(name);
    let code = "class Slow : Actor { }\n".repeat(300_000);
    common::write_zip(&dir.join("mods/guns.pk3"), &[("a.zs", code.as_bytes(), true), ("b.zs", b"class BigGun : Weapon {}", true)]);
    app.handle_key(KeyCode::Char('r'), KeyModifiers::NONE);
    (app, dir)
}

#[test]
fn test_reading_addons_before_a_launch_shows_the_progress() {
    let (mut app, dir) = app_checking("checking");
    assert_shows(&render(&mut app, 100, 30), &["Checking whether your last save loads", " addons read"]);
    app.handle_key(KeyCode::Char('r'), KeyModifiers::NONE);
    assert!(app.is_checking(), "other keys do nothing");
    finish_checking(&mut app);
    assert_shows(&render(&mut app, 100, 30), &["Your last save won't load", "guns.pk3 isn't enabled"]);
    press(&mut app, KeyCode::Esc);
    app.handle_key(KeyCode::Char('r'), KeyModifiers::NONE);
    assert!(!app.is_checking(), "what was read is remembered");
    let _ = std::fs::remove_dir_all(&dir);

    let (mut app, dir) = app_checking("checking-cancel");
    app.handle_key(KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.is_checking());
    assert_eq!(app.launches().len(), 1, "not launched");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_launch_warning_only_once_per_setup_and_only_for_the_same_iwad() {
    use uzdoom_loader::history::{record, Launch};
    let (mut app, dir) = app_with_playable_save_and_iwad("once", "/doom/plutonia.wad");
    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, 100, 30), &["launched with 1 addon"]);

    // The same addons were launched after the save was made: no warning again.
    let (mut app, dir2) = app_with_playable_save("once-more");
    let addons = app.config().get_ordered_enabled().iter().map(|(_, p)| p.to_string_lossy().into_owned()).collect();
    record(&dir2.join("launches.json"), &Launch { started: 1_800_009_000, addons, ..Default::default() }).unwrap();
    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, 100, 30), &["launched with 1 addon"]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn test_play_save_from_the_launch_warning() {
    let (mut app, dir) = app_with_playable_save("play");
    press(&mut app, KeyCode::Char('r'));
    click_text(&mut app, 100, 30, "[Inspect save]");
    assert_shows(&render(&mut app, 130, 40), &["✓ CORE  core-1.0.pk3", "guns.pk3 (1: biggun)", "[Play this save]"]);
    click_text(&mut app, 130, 40, "[Play this save]");
    let screen = render(&mut app, WIDE, 30);
    assert_shows(&screen, &["launched with 2 addons, loading save01.zds", "-loadgame save01.zds"]);
    assert!(!screen.contains("-warp"), "the save decides the map:\n{}", screen);
    let enabled: Vec<String> =
        app.config().get_ordered_enabled().iter().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into()).collect();
    assert_eq!(enabled, ["core-1.0.pk3", "guns.pk3"]);

    // While it runs, the inspector says why the save can't be started.
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 130, 40), &["The game is already running"]);
    assert_eq!(app.launches().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_r_on_the_saves_tab_plays_the_selected_save() {
    let (mut app, dir) = app_with_playable_save("r-key");
    press(&mut app, KeyCode::Char('4'));
    assert_shows(&render(&mut app, 130, 30), &["[R]Play this save", "R plays it with those addons"]);
    press(&mut app, KeyCode::Char('r'));
    assert_shows(
        &render(&mut app, WIDE, 30),
        &["launched with 2 addons, loading save01.zds", "Your addons were switched to the save's (Ctrl+Z: back)"],
    );
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, 130, 30), &["The game is already running"]);
    assert_eq!(app.launches().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);

    // Something is missing: the inspector says what, and nothing starts.
    let (mut app, dir) = app_with_playable_save("r-key-missing");
    std::fs::remove_file(dir.join("mods/core-1.0.pk3")).unwrap();
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, 130, 40), &["≠ CORE", "Can't be played yet: some of what it needs"]);
    assert_eq!(app.launches().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);

    // The menu still has the current setup.
    let (mut app, dir) = app_with_playable_save("r-key-menu");
    press(&mut app, KeyCode::Char('4'));
    open_menu_entry(&mut app, "Play Current Setup");
    assert_shows(&render(&mut app, 130, 40), &["Your last save won't load"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_play_save_keeps_a_current_setup_that_loads_it() {
    let (mut app, dir) = app_with_playable_save("keep");
    std::fs::remove_file(dir.join("launches.json")).unwrap();
    common::write_zip(&dir.join("mods/sounds.pk3"), &[("sounds/x.ogg", b"x", false)]);
    open_menu_entry(&mut app, "Rescan Mod Folders");
    open_menu_entry(&mut app, "Enable All");
    let y = render(&mut app, 100, 30).lines().position(|l| l.contains("[x] core-1.1.pk3")).unwrap();
    click_at(&mut app, 5, y as u16); // off: only the save's version of core
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('r'));
    let screen = render(&mut app, WIDE, 30);
    assert_shows(&screen, &["launched with 3 addons, loading save01.zds"]);
    assert!(!screen.contains("were switched"), "{}", screen);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_play_save_without_its_launch_uses_the_needed_files() {
    let (mut app, dir) = app_with_playable_save("no-launch");
    std::fs::remove_file(dir.join("launches.json")).unwrap();
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter); // Play this save
    assert_shows(&render(&mut app, 200, 30), &["launched with 2 addons, loading save01.zds"]);
    assert_eq!(app.launches()[0].addons.len(), 2);

    // Its version of core is gone: nothing would load the save, so there is no Play button.
    let (mut app, dir2) = app_with_playable_save("incomplete");
    std::fs::remove_file(dir2.join("mods/core-1.0.pk3")).unwrap();
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Enter);
    let screen = render(&mut app, 130, 40);
    assert_shows(&screen, &["≠ CORE", "[Use these addons]"]);
    assert!(!screen.contains("[Play this save]"), "{}", screen);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn test_scrollbars_only_when_the_list_overflows() {
    let mut app = app(config());
    let screen = render(&mut app, 100, 24);
    assert!(!screen.contains('↑'), "3 addons fit, so no scrollbar:\n{}", screen);
    press(&mut app, KeyCode::Char('m'));
    assert!(!render(&mut app, 100, 40).contains('↑'), "the menu is as tall as its commands");
    let screen = render(&mut app, 100, 12);
    assert!(screen.contains('↑') && screen.contains('↓'), "a menu taller than the screen scrolls:\n{}", screen);
}

#[test]
fn test_footer_and_header_fit_a_narrow_terminal() {
    let mut wide = app(config());
    let mut config = config();
    config.save_profile("a-rather-long-profile-name");
    config.settings.iwad = "/doom/some-long-iwad-name.wad".to_string();
    let mut app = app(config);
    let screen = render(&mut app, 80, 24);
    assert_shows(&screen, &["[m]Menu", "[H]elp", "[Q]uit", "[R]Play", "NOT FOUND] | Profile: a-rather-long-profile-name*"]);
    assert!(screen.contains("UZDOOM DETECTED]") || screen.contains("UZDOOM NOT FOUND]"), "{}", screen);
    assert!(!screen.contains("0 folders"), "the counts, then the IWAD, go first when the header is too narrow:\n{}", screen);
    assert!(!screen.contains("[Tab]Switch"), "the least important hints go first:\n{}", screen);
    click_text(&mut app, 80, 24, "[H]elp");
    assert_shows(&render(&mut app, 80, 24), &["Help - [H] to close"]);

    let screen = render(&mut wide, 180, 24);
    assert_shows(&screen, &["[Tab]Switch", "[/]Filter", "0 mod folders  |  3 addons"]);
}

#[test]
fn test_footer_follows_the_cursor() {
    let mut app = app(config());
    let footer = |app: &mut App| {
        let screen = render(app, 160, 24);
        screen.lines().last().unwrap().to_string() + screen.lines().find(|l| l.contains("[Q]uit")).unwrap()
    };
    let line = footer(&mut app);
    assert!(line.contains("[Space]All/none | [Enter]Collapse | [W]/[S]Move"), "on a folder: {}", line);
    assert_shows(&render(&mut app, 80, 24), &["[R]Play | [Space]All/none | [m]Menu"]); // the main keys always fit
    click_text(&mut app, 160, 24, "[Enter]Collapse");
    let line = footer(&mut app);
    assert!(line.contains("[Enter]Expand"), "{}", line);
    press(&mut app, KeyCode::Enter);

    press(&mut app, KeyCode::Down);
    let line = footer(&mut app);
    assert!(line.contains("[Space]Disable | [W]/[S]Move") && !line.contains("[Enter]"), "on an addon: {}", line);
    click_text(&mut app, 160, 24, "[Space]Disable");
    assert!(footer(&mut app).contains("[Space]Enable"));

    assert_shows(&render(&mut app, 50, 24), &["Addons (in load order)"]); // the long title doesn't fit
    // Folding and moving are refused while filtering.
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Char('w'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Up);
    let line = footer(&mut app);
    assert!(line.contains("[Space]All/none") && !line.contains("Move") && !line.contains("Collapse"), "{}", line);
    press(&mut app, KeyCode::Esc);

    assert!(footer(&mut app).contains("[R]Play"));
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('1'));
    let line = footer(&mut app);
    assert!(line.contains("[T]Stop") && !line.contains("[R]Play"), "the game is running: {}", line);
}

#[test]
fn test_help_and_menu_are_grouped() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('h'));
    let screen = render(&mut app, 80, 60);
    assert_shows(&screen, &["Basics", "Load order", "Mod Folders", "Later Addons Override Earlier Ones"]);
    assert_eq!(screen.matches("Basics").count(), 1, "the group is in its first row only:\n{}", screen);
    // Nothing is cut off on 80 columns.
    for (label, key) in App::get_help_items() {
        assert!(screen.lines().any(|l| l.contains(label) && l.contains(key)), "{} {}\n{}", label, key, screen);
    }
    press(&mut app, KeyCode::Char('h'));

    press(&mut app, KeyCode::Char('m'));
    let screen = render(&mut app, 80, 40);
    assert_shows(&screen, &["Play      Play", "Selected  Enable / Disable", "Setups    Profiles"]);
    for group in ["Selected", "Setups"] {
        assert_eq!(screen.matches(group).count(), 1, "{} is one block:\n{}", group, screen);
    }
    click_text(&mut app, 80, 40, "Disable All");
    assert_shows(&render(&mut app, 100, 40), &["Enabled: 0/3"]);
}

#[test]
fn test_text_wraps_at_words_and_keeps_its_indent() {
    let mut import = app(config());
    let mut app = app(config());
    let words: Vec<String> = (1..=40).map(|i| format!("word{:02}", i)).collect();
    app.open_import(Some(&format!("uzdoom -file /doom/mods/hud.pk3 +echo {}", words.join(" "))));
    let screen = render(&mut app, 60, 30);
    for word in &words {
        assert!(screen.contains(word.as_str()), "{} was split:\n{}", word, screen);
    }

    press(&mut import, KeyCode::Char('i'));
    let screen = render(&mut import, 80, 24);
    // The help text is wrapped to the box (nothing cut off) and continuation rows stay indented.
    assert_shows(&screen, &["so those stay as they are.", "│   +map MAP01"]);
}

fn undo(app: &mut App) {
    app.handle_key(KeyCode::Char('z'), KeyModifiers::CONTROL);
}

/// Undo a drag and click its message away: it names the addon and moves the list down.
fn undo_drag(app: &mut App) {
    undo(app);
    click_text(app, 100, 34, "Undone:");
    render(app, 100, 34);
}

fn enabled_names(app: &App) -> Vec<String> {
    let name = |p: &std::path::Path| p.file_name().unwrap().to_string_lossy().into_owned();
    app.config().get_ordered_enabled().iter().map(|(_, p)| name(p)).collect()
}

/// Order, enabled state and scan paths: what undo has to bring back.
fn setup_of(app: &App) -> [Vec<String>; 4] {
    let c = app.config();
    [
        c.addon_order.clone(),
        c.addons.iter().map(|(k, a)| format!("{} {}", k, a.enabled)).collect(),
        c.folders.keys().cloned().collect(),
        c.excluded_paths.iter().cloned().collect(),
    ]
}

#[test]
fn test_undo_brings_back_each_change_in_turn() {
    let (mut app, dir) = app_with_playable_save("undo");
    let start = setup_of(&app);
    render(&mut app, 100, 30);
    press(&mut app, KeyCode::Down);
    let mut states = vec![start.clone()];
    for key in [KeyCode::Char('d'), KeyCode::Char('a'), KeyCode::Char('s'), KeyCode::Char(' '), KeyCode::Delete] {
        press(&mut app, key);
        assert_ne!(setup_of(&app), *states.last().unwrap(), "{:?} changes something", key);
        states.push(setup_of(&app));
    }
    assert_shows(&render(&mut app, WIDE, 30), &["(Ctrl+Z undoes)"]);
    states.pop();
    for state in states.iter().rev() {
        undo(&mut app);
        assert_eq!(setup_of(&app), *state);
        assert_shows(&render(&mut app, 100, 30), &["Undone: "]);
    }
    undo(&mut app);
    assert_shows(&render(&mut app, 100, 30), &["Nothing to undo."]);

    // Removing a scan path takes its addons along; both come back.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Delete);
    press(&mut app, KeyCode::Delete); // asks first
    assert!(app.config().addons.is_empty() && app.config().folders.is_empty());
    undo(&mut app);
    assert_eq!(setup_of(&app), start);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_undo_skips_changes_without_effect_and_restores_launch_options() {
    let mut app = app(config());
    render(&mut app, 100, 30);
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('d')); // nothing left to deselect
    undo(&mut app);
    assert!(!enabled_names(&app).is_empty(), "one undo is enough");

    press(&mut app, KeyCode::Char('e'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Right); // skill
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config().settings.skill, Some(1));
    undo(&mut app);
    assert_eq!(app.config().settings.skill, None);
}

#[test]
fn test_removing_a_mod_folder_asks_first() {
    let mut config = config();
    config.folders.insert("/doom/mods".to_string(), uzdoom_loader::config::FolderInfo { expanded: true, selected: false });
    let mut app = app(config);
    press(&mut app, KeyCode::Delete); // on the header of the mod folder
    assert_shows(
        &render(&mut app, 100, 30),
        &["Remove this mod folder from the list?", "/doom/mods", "3 addons (2 enabled) will go with it. The files stay on the disk."],
    );
    press(&mut app, KeyCode::Enter); // Cancel is preselected
    assert_eq!(app.config().addons.len(), 3);
    press(&mut app, KeyCode::Delete);
    press(&mut app, KeyCode::Delete); // again: remove
    assert!(app.config().addons.is_empty() && app.config().folders.is_empty());
    assert_shows(&render(&mut app, 120, 30), &["Removed mod folder /doom/mods (3 addons; Ctrl+Z undoes)"]);
    undo(&mut app);
    assert_eq!(app.config().addons.len(), 3);

    // The Mod Folders tab asks too.
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Delete);
    click_text(&mut app, 100, 30, "[Remove]");
    assert!(app.config().folders.is_empty());
}

#[test]
fn test_undo_after_loading_a_profile() {
    let mut config = config();
    config.save_profile("mine");
    config.set_all_enabled(false);
    config.active_profile = None;
    let mut app = app(config);
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Enter);
    assert!(!enabled_names(&app).is_empty());
    undo(&mut app);
    assert!(enabled_names(&app).is_empty());
    assert_eq!(app.config().active_profile, None);
    assert!(app.config().profiles.contains_key("mine"), "profiles are left alone");
}

#[test]
fn test_repeat_last_launch() {
    let (mut app, dir) = app_with_playable_save("relaunch");
    assert_eq!(enabled_names(&app), ["core-1.1.pk3"]);
    press(&mut app, KeyCode::Char('R'));
    assert_shows(&render(&mut app, 200, 30), &["launched with 2 addons", "-warp 7"]);
    assert_eq!(enabled_names(&app), ["core-1.0.pk3", "guns.pk3"]);
    press(&mut app, KeyCode::Char('R'));
    assert_shows(&render(&mut app, 200, 30), &["already running"]);

    let mut empty = self::app(config());
    press(&mut empty, KeyCode::Char('R'));
    assert_shows(&render(&mut empty, 100, 30), &["Nothing was launched yet."]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn wait_for_exit(app: &mut App) {
    let start = std::time::Instant::now();
    while app.launches().last().unwrap().ended.is_none() && start.elapsed().as_secs() < 5 {
        app.check_console_output();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn test_exit_offers_to_save_the_setup_and_profiles_show_when_they_were_played() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('t'));
    wait_for_exit(&mut app);
    assert_shows(&render(&mut app, 100, 30), &["Press N to save this setup as a profile."]);
    press(&mut app, KeyCode::Char('n'));
    assert_shows(&render(&mut app, 100, 30), &["New profile name:"]);
    type_text(&mut app, "evening");
    press(&mut app, KeyCode::Enter);
    let screen = render(&mut app, 100, 30);
    assert!(!screen.contains("played"), "not launched as this profile yet:\n{}", screen);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('t'));
    wait_for_exit(&mut app);
    assert!(!render(&mut app, 100, 30).contains("Press N"), "a profile has it now");
    press(&mut app, KeyCode::Char('o'));
    assert_shows(&render(&mut app, 120, 30), &["· played 20"]);
}

/// Render until the details pane has read the files.
fn render_details(app: &mut App, width: u16, height: u16) -> String {
    let start = std::time::Instant::now();
    loop {
        let screen = render(app, width, height);
        if !screen.contains("Reading the files") || start.elapsed().as_secs() > 5 {
            return screen;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn test_details_pane_follows_the_cursor() {
    let (mut app, dir) = app_with_playable_save("details");
    render(&mut app, 160, 30);
    press(&mut app, KeyCode::Char('v'));
    let screen = render_details(&mut app, 160, 30);
    assert_shows(&screen, &["3, 1 enabled", "This is one of your mod folders", "[ ] core-1.0.pk3", "[V]Close"]);
    press(&mut app, KeyCode::Down); // still moves in the list
    let screen = render_details(&mut app, 160, 30);
    assert_shows(&screen, &["┌ core-1.0.pk3 ─", "last changed 20", "Maps:      none", "ACS:       CORE (116 bytes)", "Profiles:  none"]);
    let title = screen.lines().find(|l| l.contains("┌ core-1.0.pk3 ─")).unwrap();
    assert_eq!(title.chars().position(|c| c == '┐'), Some(79), "the list keeps the left half:\n{}", screen);
    press(&mut app, KeyCode::Char(' '));
    assert_shows(&render(&mut app, 160, 30), &["[x] core-1.0.pk3", "Clashes with other enabled addons:"]);
    press(&mut app, KeyCode::End);
    assert_shows(&render_details(&mut app, 160, 30), &["┌ guns.pk3 ─", "Classes:   1 ("]);

    // Below the list on narrow terminals.
    let screen = render(&mut app, 80, 24);
    let row = |text: &str| screen.lines().position(|l| l.contains(text)).unwrap();
    assert!(row("┌ guns.pk3 ─") > row("[ ] guns.pk3"), "{}", screen);

    click_text(&mut app, 160, 30, "[V]Close");
    assert!(!render(&mut app, 160, 30).contains("Classes:"));
    press(&mut app, KeyCode::Char('v'));
    press(&mut app, KeyCode::Esc);
    assert!(!render(&mut app, 160, 30).contains("Profiles:"), "Esc closes it");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_clicking_the_details_pane_moves_scrolling_there() {
    let (mut app, dir) = app_with_playable_save("details-scroll");
    // Enough maps to need scrolling.
    let names: Vec<String> = (1..=400).map(|n| format!("maps/MAP{:03}.wad", n)).collect();
    let files: Vec<(&str, &[u8], bool)> = names.iter().map(|n| (n.as_str(), &b"x"[..], false)).collect();
    common::write_zip(&dir.join("mods/core-1.0.pk3"), &files);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('v'));
    let screen = render_details(&mut app, 120, 24);
    assert!(screen.lines().any(|l| l.contains("│            MAP")), "wrapped under the value:\n{}", screen);
    assert_shows(&screen, &["Maps:      400: MAP001", "Click to scroll here", "File:"]);

    let wheel = |app: &mut App, kind| mouse(app, kind, 5, 5); // over the list
    click_text(&mut app, 120, 24, "MAP001");
    wheel(&mut app, MouseEventKind::ScrollDown);
    let screen = render(&mut app, 120, 24);
    assert!(!screen.contains("File:"), "the pane scrolled:\n{}", screen);
    assert_shows(&screen, &["▸  [ ] core-1.0.pk3", "[Esc]Back to list"]);
    press(&mut app, KeyCode::Home);
    assert_shows(&render(&mut app, 120, 24), &["File:", "▸  [ ] core-1.0.pk3"]);
    press(&mut app, KeyCode::End);
    assert_shows(&render(&mut app, 120, 24), &["Profiles:  none", "▸  [ ] core-1.0.pk3"]);

    // A click on the list (or Esc) takes scrolling back; the pane stays open.
    click_text(&mut app, 120, 24, "core-1.1.pk3");
    assert_shows(&render_details(&mut app, 120, 24), &["┌ core-1.1.pk3 ─", "Click to scroll here"]);
    wheel(&mut app, MouseEventKind::ScrollUp);
    assert_shows(&render_details(&mut app, 120, 24), &["┌ core-1.0.pk3 ─", "File:"]);
    press(&mut app, KeyCode::Char('V'));
    press(&mut app, KeyCode::Down);
    assert_shows(&render(&mut app, 120, 24), &["┌ core-1.0.pk3 ─", "[Esc]Back to list"]);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    assert_shows(&render_details(&mut app, 120, 24), &["┌ core-1.1.pk3 ─", "Click to scroll here"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_clashing_addons_are_marked_in_the_tree() {
    let (mut app, dir) = app_with_playable_save("clash");
    assert!(!render(&mut app, 120, 30).contains(" ! "), "one version enabled: nothing to say");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' ')); // core-1.0.pk3 too
    assert_shows(
        &render(&mut app, 120, 30),
        &["core-1.0.pk3  ! another version is enabled too: core-1.1.pk3", "core-1.1.pk3  ! another version"],
    );
    press(&mut app, KeyCode::Char('v'));
    assert_shows(&render(&mut app, 120, 30), &["Clashes with other enabled addons:"]);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    assert!(!render(&mut app, 120, 30).contains(" ! "));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_empty_console_says_how_to_launch() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('5'));
    assert_shows(&render(&mut app, 100, 24), &["Press [R] to launch it"]);
    press(&mut app, KeyCode::Char('r'));
    assert!(!render(&mut app, 100, 24).contains("Press [R] to launch it"));
}

#[test]
fn test_welcome_mentions_import_and_history() {
    let mut app = app(Config::default());
    assert_shows(&render(&mut app, 120, 24), &["[I] imports the addons", "[L] lists past launches"]);
}

#[test]
fn test_short_terminals_get_single_line_bars() {
    let mut app = app(config());
    let screen = render(&mut app, 100, 24);
    let lines: Vec<&str> = screen.lines().collect();
    assert!(lines[0].contains("UZDOOM LOADER") && lines[0].contains("addon"), "{}", screen);
    assert!(lines[1].contains("[1]Addons | [2]Mod Folders"), "{}", screen);
    assert!(lines[23].contains("[Q]uit"), "{}", screen);
    click_text(&mut app, 100, 24, "Mod Folders");
    assert_shows(&render(&mut app, 100, 24), &["Mod Folders (0 folders)"]);
    click_text(&mut app, 100, 24, "[m]Menu");
    assert_shows(&render(&mut app, 100, 24), &["Folder Commands"]);
    press(&mut app, KeyCode::Esc);
    assert!(render(&mut app, 100, 30).lines().next().unwrap().contains('╔'), "borders with enough rows");
}

#[test]
fn test_custom_iwad_in_launch_options() {
    let dir = std::env::temp_dir().join(format!("uzdoom-render-iwad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let iwad = dir.join("my game.wad");
    std::fs::write(&iwad, b"IWAD\0\0\0\0\0\0\0\0").unwrap();
    std::fs::write(dir.join("mod.wad"), b"PWAD\0\0\0\0\0\0\0\0").unwrap();
    let mut app = app(config());
    press(&mut app, KeyCode::Char('e'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Left); // the default wraps around to Custom
    assert_shows(&render(&mut app, 120, 30), &["◀ Custom:", "(empty = engine default)"]);
    type_text(&mut app, "doom2.wad");
    assert_shows(&render(&mut app, 120, 30), &["(the engine looks for it)"]);
    app.handle_key(KeyCode::Char('u'), KeyModifiers::CONTROL);
    type_text(&mut app, &dir.join("mod.wad").to_string_lossy());
    assert_shows(&render(&mut app, 120, 30), &["(not an IWAD)"]);
    app.handle_key(KeyCode::Char('u'), KeyModifiers::CONTROL);
    type_text(&mut app, &iwad.to_string_lossy());
    assert_shows(&render(&mut app, 120, 30), &["file name (my game.wad)"]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config().settings.iwad, iwad.to_string_lossy());

    press(&mut app, KeyCode::Char('e')); // reopens on Custom
    press(&mut app, KeyCode::Tab);
    assert_shows(&render(&mut app, 120, 30), &["Custom:"]);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config().settings.iwad, "", "Custom wraps around to the default");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_missing_files_are_named_in_the_launch_warning_and_inspector() {
    let (app, dir) = app_with_playable_save("unmounted");
    let mut config = app.config().clone();
    for addon in config.addons.values_mut() {
        addon.enabled = !addon.path.ends_with("core-1.1.pk3");
    }
    let mut app = self::app(config).with_history(Some(dir.join("launches.json")), vec![dir.join("savegames")]);
    std::fs::remove_dir_all(dir.join("mods")).unwrap();
    press(&mut app, KeyCode::Char('r'));
    let screen = render(&mut app, 100, 30);
    assert_shows(&screen, &["• core-1.0.pk3: file not found", "• guns.pk3: file not found"]);
    assert!(!screen.contains("isn't enabled") && !screen.contains("no enabled addon"), "{}", screen);
    click_text(&mut app, 100, 30, "[Inspect save]");
    assert_shows(&render(&mut app, 130, 40), &["because the file is missing: 3 addons (is the drive"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Folders a (3 addons), b (2), c (1), d (2), all expanded.
fn app_with_folders() -> App {
    let mut config = Config::default();
    for path in ["a/1", "a/2", "a/3", "b/1", "b/2", "c/1", "d/1", "d/2"] {
        let path = format!("/doom/{}/{}.wad", &path[..1], path.replace('/', ""));
        config.addons.insert(path.clone(), AddonInfo { path: path.clone(), enabled: true });
        config.addon_order.push(path);
    }
    app(config)
}

/// File names in load order, e.g. `a1 a2 b1`.
fn order(app: &App) -> String {
    let stem = |p: &String| std::path::Path::new(p).file_stem().unwrap().to_string_lossy().into_owned();
    app.config().addon_order.iter().map(stem).collect::<Vec<_>>().join(" ")
}

/// Press on `from` (its first letter) and move row by row to where `to` was, drawing in between.
fn drag(app: &mut App, from: &str, to: &str) -> String {
    let screen = render(app, 100, 34);
    let ((x, y), (_, end)) = (find(&screen, from), find(&screen, to));
    mouse(app, MouseEventKind::Down(MouseButton::Left), x, y);
    let mut row = y;
    while row != end {
        row = if end > row { row + 1 } else { row - 1 };
        mouse(app, MouseEventKind::Drag(MouseButton::Left), x, row);
        render(app, 100, 34);
    }
    render(app, 100, 34)
}

fn release(app: &mut App) {
    mouse(app, MouseEventKind::Up(MouseButton::Left), 0, 0);
}

#[test]
fn test_drag_a_folder_between_others() {
    let mut app = app_with_folders();
    assert_eq!(order(&app), "a1 a2 a3 b1 b2 c1 d1 d2");
    let screen = drag(&mut app, "a (", "c1.wad");
    assert_shows(&screen, &["──── drop here ────", "Release to move a after c. [Esc]Cancel"]);
    let line = screen.lines().position(|l| l.contains("drop here")).unwrap();
    assert!(screen.lines().nth(line - 1).unwrap().contains("c1.wad"), "after all of c:\n{}", screen);
    assert!(screen.lines().nth(line + 1).unwrap().contains("d ("), "before d:\n{}", screen);
    assert_eq!(order(&app), "a1 a2 a3 b1 b2 c1 d1 d2", "nothing moves before the release");
    release(&mut app);
    assert_eq!(order(&app), "b1 b2 c1 a1 a2 a3 d1 d2");
    let screen = render(&mut app, 100, 34);
    assert!(cursor_row(&screen).contains("a (") && !screen.contains("drop here"), "{}", screen);

    let screen = drag(&mut app, "d (", "b1.wad");
    assert_shows(&screen, &["Release to move d before b."]);
    release(&mut app);
    assert_eq!(order(&app), "d1 d2 b1 b2 c1 a1 a2 a3");
    // Past the last row: to the end.
    drag(&mut app, "b (", "Drag a row, or press");
    release(&mut app);
    assert_eq!(order(&app), "d1 d2 c1 a1 a2 a3 b1 b2");

    // One undo per drag.
    for before in ["d1 d2 b1 b2 c1 a1 a2 a3", "b1 b2 c1 a1 a2 a3 d1 d2", "a1 a2 a3 b1 b2 c1 d1 d2"] {
        undo(&mut app);
        assert_eq!(order(&app), before);
    }
}

#[test]
fn test_drag_an_addon_within_its_folder() {
    let mut app = app_with_folders();
    assert_shows(&drag(&mut app, "a1.wad", "a2.wad"), &["Release to move a1.wad after a2.wad."]);
    release(&mut app);
    assert_eq!(order(&app), "a2 a1 a3 b1 b2 c1 d1 d2");
    assert!(cursor_row(&render(&mut app, 100, 34)).contains("a1.wad"));
    // Onto the folder's header: first.
    assert_shows(&drag(&mut app, "a3.wad", "a ("), &["Release to move a3.wad before a2.wad."]);
    release(&mut app);
    assert_eq!(order(&app), "a3 a2 a1 b1 b2 c1 d1 d2");
    // Back on its own row: nothing to do, and no undo step.
    drag(&mut app, "a3.wad", "a2.wad");
    let (x, y) = find(&render(&mut app, 100, 34), "a (");
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, y + 1);
    let screen = render(&mut app, 100, 34);
    assert_shows(&screen, &["Drag a3.wad up or down to where it should load."]);
    assert!(!screen.contains("drop here"), "{}", screen);
    release(&mut app);
    assert_eq!(order(&app), "a3 a2 a1 b1 b2 c1 d1 d2");
    undo(&mut app);
    assert_eq!(order(&app), "a2 a1 a3 b1 b2 c1 d1 d2", "a drag that moved nothing is no undo step");
}

#[test]
fn test_drag_an_addon_out_of_its_folder() {
    let mut app = app_with_folders();
    // Between two folders: a header of its own.
    let screen = drag(&mut app, "a1.wad", "c (");
    assert_shows(&screen, &["Release to load a1.wad after b (the file stays in a)."]);
    release(&mut app);
    assert_eq!(order(&app), "a2 a3 b1 b2 a1 c1 d1 d2");
    let screen = render(&mut app, 100, 34);
    assert!(cursor_row(&screen).contains("a1.wad"), "{}", screen);
    assert_eq!(screen.matches("a (").count(), 2, "{}", screen);
    // Into another folder's addons.
    assert_shows(&drag(&mut app, "a3.wad", "b1.wad"), &["Release to load a3.wad after b1.wad, splitting b."]);
    release(&mut app);
    assert_eq!(order(&app), "a2 b1 a3 b2 a1 c1 d1 d2");
    // Back next to its folder: it joins it again.
    assert_shows(&drag(&mut app, "a3.wad", "b1.wad"), &["Release to move a3.wad after a2.wad."]);
    release(&mut app);
    assert_eq!(order(&app), "a2 a3 b1 b2 a1 c1 d1 d2");
    for before in ["a2 b1 a3 b2 a1 c1 d1 d2", "a2 a3 b1 b2 a1 c1 d1 d2", "a1 a2 a3 b1 b2 c1 d1 d2"] {
        undo_drag(&mut app);
        assert_eq!(order(&app), before);
    }
    // Past a collapsed folder: after all of it.
    let (x, y) = find(&render(&mut app, 100, 34), "b (");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    release(&mut app);
    press(&mut app, KeyCode::Left);
    assert!(!render(&mut app, 100, 34).contains("b1.wad"));
    assert_shows(&drag(&mut app, "a1.wad", "b ("), &["Release to move a1.wad after a3.wad."]);
    press(&mut app, KeyCode::Esc);
    let screen = drag(&mut app, "a1.wad", "c ("); // the line has moved b down a row
    assert_shows(&screen, &["Release to load a1.wad after b (the file stays in a)."]);
    release(&mut app);
    assert_eq!(order(&app), "a2 a3 b1 b2 a1 c1 d1 d2");
}

#[test]
fn test_an_addon_lands_where_the_drop_line_was() {
    let start = "a1 a2 a3 b1 b2 c1 d1 d2";
    let file = |line: &str| line.split_whitespace().find_map(|w| w.strip_suffix(".wad")).map(str::to_string);
    for collapsed in [None, Some("b (")] {
        let mut app = app_with_folders();
        if let Some(folder) = collapsed {
            let (x, y) = find(&render(&mut app, 100, 34), folder);
            mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
            release(&mut app);
            press(&mut app, KeyCode::Left);
        }
        let screen = render(&mut app, 100, 34);
        let (top, bottom) = (find(&screen, "a (").1, find(&screen, "d2.wad").1);
        let mut drops = 0;
        for name in ["a1", "a2", "a3", "c1", "d1", "d2"] {
            let (x, y) = find(&screen, &format!("{}.wad", name));
            for row in top..=bottom + 1 {
                mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x + row % 2, y); // no double-click
                mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, row);
                let shown = render(&mut app, 100, 34);
                let lines: Vec<&str> = shown.lines().collect();
                let line = lines.iter().position(|l| l.contains("drop here"));
                release(&mut app);
                let Some(line) = line else {
                    assert_eq!(order(&app), start, "{} at row {}", name, row);
                    continue;
                };
                drops += 1;
                // The addons listed above and below the line, without the dragged one, are its neighbours.
                let not_dragged = |l: &&str| file(l).filter(|f| f != name);
                let above = lines[..line].iter().rev().find_map(not_dragged);
                let below = lines[line..].iter().find_map(not_dragged);
                let after = order(&app);
                assert_ne!(after, start, "{} at row {}", name, row);
                let after: Vec<&str> = after.split(' ').filter(|f| collapsed.is_none() || !f.starts_with('b')).collect();
                let at = after.iter().position(|f| *f == name).unwrap();
                let context = format!("{} at row {}: {:?}\n{}", name, row, after, shown);
                assert_eq!(at.checked_sub(1).map(|i| after[i].to_string()), above, "{}", context);
                assert_eq!(after.get(at + 1).map(|f| f.to_string()), below, "{}", context);
                assert!(cursor_row(&render(&mut app, 100, 34)).contains(name), "{}", context);
                undo_drag(&mut app);
                assert_eq!(order(&app), start);
            }
        }
        assert!(drops > 40, "{} drops", drops);
    }
}

#[test]
fn test_drag_cancelled_or_back_where_it_began_moves_nothing() {
    let start = "a1 a2 a3 b1 b2 c1 d1 d2";
    let mut app = app_with_folders();
    drag(&mut app, "a (", "c (");
    press(&mut app, KeyCode::Esc);
    assert!(!render(&mut app, 100, 34).contains("drop here"));
    release(&mut app);
    assert_eq!(order(&app), start);

    // Released outside the terminal: the next movement has no button.
    drag(&mut app, "a (", "c (");
    mouse(&mut app, MouseEventKind::Moved, 5, 5);
    release(&mut app);
    assert_eq!(order(&app), start);

    // Another key does its job and ends the drag.
    drag(&mut app, "a (", "c (");
    press(&mut app, KeyCode::Char('h'));
    assert_shows(&render(&mut app, 100, 34), &["Help - "]);
    release(&mut app);
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(order(&app), start);

    // Away and back.
    let (x, y) = find(&render(&mut app, 100, 34), "b (");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    for row in [y + 1, y + 2, y + 3, y + 2, y + 1, y] {
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, row);
        render(&mut app, 100, 34);
    }
    assert_shows(&render(&mut app, 100, 34), &["Drag b onto another folder"]);
    release(&mut app);
    assert_eq!(order(&app), start);

    // Moving sideways is still a click, and a filter refuses it like W/S.
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x + 9, y);
    assert!(!render(&mut app, 100, 34).contains("[Esc]Cancel"));
    release(&mut app);
    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Char('1'));
    press(&mut app, KeyCode::Enter);
    drag(&mut app, "a (", "c (");
    assert_shows(&render(&mut app, 100, 34), &["Clear the filter (Esc) to change the load order."]);
    release(&mut app);
    assert_eq!(order(&app), start);
}

#[test]
fn test_drop_line_stays_put_while_the_pointer_rests() {
    let mut app = app_with_folders();
    let screen = render(&mut app, 100, 34);
    let (x, top) = find(&screen, "a (");
    let (_, bottom) = find(&screen, "d2.wad");
    for from in ["a (", "b (", "c (", "d (", "a2.wad", "b1.wad", "c1.wad", "d2.wad"] {
        let (_, y) = find(&screen, from);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
        for row in (top..=bottom).chain((top..=bottom).rev()) {
            mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, row);
            let first = render(&mut app, 100, 34);
            for _ in 0..3 {
                mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x + 1, row); // sideways
                assert_eq!(render(&mut app, 100, 34), first, "{} at row {}", from, row);
            }
        }
        press(&mut app, KeyCode::Esc);
        release(&mut app);
    }
}

#[test]
fn test_drag_scrolls_a_long_list() {
    let mut app = big_app(); // 40 addons in one folder
    let screen = render(&mut app, 100, 24);
    let (x, y) = find(&screen, "addon01.pk3");
    let bottom = screen.lines().position(|l| l.contains("Nothing is ticked")).unwrap() as u16;
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, bottom);
    let start = std::time::Instant::now();
    while !render(&mut app, 100, 24).contains("after addon39") && start.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let screen = render(&mut app, 100, 24);
    assert_shows(&screen, &["addon39.pk3", "drop here", "Release to move addon01.pk3 after addon39.pk3"]);
    // The wheel scrolls too, back up here.
    for _ in 0..20 {
        mouse(&mut app, MouseEventKind::ScrollUp, x, bottom - 5);
    }
    assert_shows(&render(&mut app, 100, 24), &["addon00.pk3", "Release to move addon01.pk3"]);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), x, y - 1);
    assert_shows(&render(&mut app, 100, 24), &["Release to move addon01.pk3 before addon00.pk3"]);
    release(&mut app);
    assert!(order(&app).starts_with("addon01 addon00 addon02"), "{}", order(&app));
}

// ---- Load order view ----------------------------------------------------------------------------

#[test]
fn test_load_order_view_lists_the_enabled_addons() {
    let mut app = app_with_folders();
    app.handle_key(KeyCode::Char('/'), KeyModifiers::NONE);
    type_text(&mut app, "b1");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char(' ')); // b1 off
    press(&mut app, KeyCode::Esc);
    let (x, y) = find(&render(&mut app, 100, 34), "b2.wad");
    click_at(&mut app, x, y);
    press(&mut app, KeyCode::Char('f'));
    let screen = render(&mut app, 100, 34);
    assert_shows(&screen, &["Load order (enabled addons only", "  [x] 1. a1.wad  a", "▸  [x] 4. b2.wad  b", "[x] 7. d2.wad  d", "[F]Folders"]);
    assert!(!screen.contains("b1.wad") && !screen.contains('▼'), "{}", screen);

    // Moves skip the disabled b1 in between.
    press(&mut app, KeyCode::Char('w'));
    assert_eq!(order(&app), "a1 a2 b2 a3 b1 c1 d1 d2");
    assert!(cursor_row(&render(&mut app, 100, 34)).contains("3. b2.wad"));
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(order(&app), "a1 a2 a3 b1 c1 b2 d1 d2");
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Char('s')); // the last one stays
    assert_eq!(order(&app), "a1 a2 a3 b1 c1 b2 d1 d2");

    // Numbers are the places in the whole load order, also with a filter.
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "d2");
    assert_shows(&render(&mut app, 100, 34), &["[x] 7. d2.wad", "(1 match)"]);
    press(&mut app, KeyCode::Esc);

    // Back to the folders, on the same addon.
    press(&mut app, KeyCode::Char('f'));
    let screen = render(&mut app, 100, 34);
    assert!(cursor_row(&screen).contains("[x] d2.wad") && screen.contains("[ ] b1.wad"), "{}", screen);
}

#[test]
fn test_load_order_view_drag_disable_and_refusals() {
    let mut app = app_with_folders();
    press(&mut app, KeyCode::Char('f'));
    let screen = drag(&mut app, "a1.wad", "c1.wad");
    assert_shows(&screen, &["Release to load a1.wad after b2.wad."]); // the line is on the pointer's row
    release(&mut app);
    assert_eq!(order(&app), "a2 a3 b1 b2 a1 c1 d1 d2");
    drag(&mut app, "a1.wad", "a2.wad");
    release(&mut app);
    assert_eq!(order(&app), "a1 a2 a3 b1 b2 c1 d1 d2");

    // Disabling takes it off the list; the cursor stays on its row, now the next addon.
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Char(' '));
    let screen = render(&mut app, 100, 34);
    assert_shows(&screen, &["Disabled a1.wad (Ctrl+Z undoes; F shows all addons)", "▸  [x] 1. a2.wad"]);
    undo(&mut app);
    assert_shows(&render(&mut app, 100, 34), &["[x] 1. a1.wad"]);

    press(&mut app, KeyCode::Left);
    assert_shows(&render(&mut app, 100, 34), &["The load order has no folders"]);
    press(&mut app, KeyCode::Char('a'));
    assert_shows(&render(&mut app, 100, 34), &["Everything in this list is enabled"]);
    press(&mut app, KeyCode::Char('d'));
    assert_shows(&render(&mut app, 100, 34), &["No addon is enabled. Press [F]", "Enabled: 0/8"]);
    press(&mut app, KeyCode::Char('f'));
    assert_shows(&render(&mut app, 100, 34), &["▼ a (3)", "[ ] a1.wad"]);
}

#[test]
fn test_header_names_the_default_game() {
    let dir = std::env::temp_dir().join(format!("uzdoom-render-default-iwad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("uzdoom.ini"), "defaultiwad=DOOM 2: Hell on Earth\n").unwrap();
    let mut app = app(config()).with_history(None, vec![dir.clone()]);
    assert_shows(&render(&mut app, 120, 30), &["|  IWAD: Doom II (default) "]);
    press(&mut app, KeyCode::Char('e'));
    assert_shows(&render(&mut app, 120, 30), &["(engine default: Doom II, the last one picked in the engine)"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_header_shows_the_version_where_it_fits() {
    let version = concat!(" v", env!("CARGO_PKG_VERSION"), " ");
    let mut app = app(config());
    let first = |screen: String| screen.lines().next().unwrap().to_string();
    assert!(first(render(&mut app, 100, 30)).ends_with(&format!("{}╗", version)));
    assert!(first(render(&mut app, 100, 14)).trim_end().ends_with(version.trim_end()), "one-line header");
    let narrow = first(render(&mut app, 34, 30));
    assert!(narrow.contains("UZDOOM LOADER") && !narrow.contains(version), "{}", narrow);
}

#[test]
fn test_filter_on_the_history_and_saves_tabs() {
    let (mut app, dir) = app_with_history("filter");
    press(&mut app, KeyCode::Char('3'));
    assert_shows(&render(&mut app, 130, 30), &["Launch History (2 launches", "[/]Filter"]);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "COOP maps"); // words in any place: the profile and an addon
    let screen = render(&mut app, 130, 30);
    assert_shows(&screen, &["Launch History - filter: COOP maps", "(1 match)", "[Enter]Keep", "[coop]"]);
    press(&mut app, KeyCode::Enter); // keep it: Enter now restores the launch found
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 130, 34), &["Read from a launch on", "✓ /doom/mods/maps.wad"]);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc); // clears the filter, on the same launch
    let screen = render(&mut app, 130, 30);
    assert_shows(&screen, &["Launch History (2 launches", "Saves made then: save01.zds"]);

    // The Saves tab has its own; digits are text while typing.
    press(&mut app, KeyCode::Char('4'));
    assert_shows(&render(&mut app, 130, 30), &["Saves (1 save"]);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "save01 maps.wad");
    assert_shows(&render(&mut app, 130, 30), &["Saves - filter: save01 maps.wad", "(1 match)", "save01.zds"]);
    type_text(&mut app, "x");
    assert_shows(&render(&mut app, 130, 30), &["(0 matches)", "Nothing matches."]);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter); // nothing selected: nothing happens
    press(&mut app, KeyCode::Char('3'));
    assert_shows(&render(&mut app, 130, 30), &["Launch History (2 launches"]);

    // R doesn't start something else when the filter leaves no save.
    press(&mut app, KeyCode::Char('4'));
    assert_shows(&render(&mut app, 130, 30), &["(0 matches)", "[Esc]Clear filter"]);
    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, 130, 30), &["No save matches the filter"]);
    assert_eq!(app.launches().len(), 2, "nothing launched");
    press(&mut app, KeyCode::Char('3'));

    // Switching tabs ends the typing.
    press(&mut app, KeyCode::Char('/'));
    click_text(&mut app, 130, 30, "Addons");
    press(&mut app, KeyCode::Char('f'));
    assert_shows(&render(&mut app, 130, 30), &["Load order (enabled addons only"]);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- App Settings --------------------------------------------------------------------------------

#[test]
fn test_app_settings_folder_names_apply_at_once() {
    let mut config = Config::default();
    for file in ["/media/doom/packs/lexicon/a.wad", "/media/doom/packs/ketx/b.wad"] {
        config.addons.insert(file.to_string(), AddonInfo { path: file.to_string(), enabled: true });
        config.addon_order.push(file.to_string());
    }
    let mut app = app(config);
    press(&mut app, KeyCode::End);
    assert_shows(&render(&mut app, 120, 30), &["▼ lexicon (1)"]);
    press(&mut app, KeyCode::Char(','));
    assert_shows(&render(&mut app, 120, 30), &["App Settings", "▸ Folder names", "◀ Without the shared path ▶"]);
    press(&mut app, KeyCode::Right);
    assert_shows(&render(&mut app, 120, 30), &["◀ Full path ▶"]);
    press(&mut app, KeyCode::Esc);
    assert_shows(&render(&mut app, 120, 30), &["▼ /media/doom/packs/lexicon (1)"]);
    press(&mut app, KeyCode::Char(','));
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left); // around to the last one
    press(&mut app, KeyCode::Char(','));
    assert_shows(&render(&mut app, 120, 30), &["▼ lexicon (1)", "▼ ketx (1)"]);
    assert_eq!(app.config().preferences.folder_names, uzdoom_loader::config::FolderNames::Last);

    // A click changes a value; one outside closes the popup.
    open_menu_entry(&mut app, "App Settings…");
    click_text(&mut app, 120, 30, "Mouse");
    assert!(!app.config().preferences.mouse);
    assert_shows(&render(&mut app, 120, 30), &["▸ Mouse", "◀ Off ▶", "lets the terminal select"]);
    click_at(&mut app, 1, 1);
    assert!(!render(&mut app, 120, 30).contains("App Settings"));
}

#[cfg(unix)]
#[test]
fn test_app_settings_after_launch_and_save_check() {
    use uzdoom_loader::config::AfterLaunch;
    let (mut app, dir) = app_with_playable_save("no-check");
    press(&mut app, KeyCode::Char(','));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Right); // stay on the tab
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' ')); // no check
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, 100, 30), &["launched with 1 addon", "Addons (load order"]);
    assert!(app.is_running());
    let _ = std::fs::remove_dir_all(&dir);

    // Quitting: once the game has run for a moment, not when it ended by then.
    let launch = |stop: bool| {
        let mut config = self::config();
        config.preferences.after_launch = AfterLaunch::Quit;
        let mut app = self::app(config);
        press(&mut app, KeyCode::Char('r'));
        app.check_quit();
        assert!(app.is_running(), "not at once");
        if stop {
            press(&mut app, KeyCode::Char('t'));
        }
        std::thread::sleep(std::time::Duration::from_millis(uzdoom_loader::types::QUIT_AFTER_LAUNCH_MS + 100));
        app.check_console_output();
        app.check_quit();
        app.is_running()
    };
    assert!(!launch(false));
    assert!(launch(true));

    // Nor when the launch replaced the setup: only this session can undo that.
    let (app, dir) = app_with_playable_save("no-quit");
    let mut config = app.config().clone();
    config.preferences.after_launch = AfterLaunch::Quit;
    let mut app = self::app(config).with_history(Some(dir.join("launches.json")), vec![dir.join("savegames")]);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('r'));
    assert_shows(&render(&mut app, WIDE, 30), &["loading save01.zds", "Not quitting, so that Ctrl+Z still works"]);
    std::thread::sleep(std::time::Duration::from_millis(uzdoom_loader::types::QUIT_AFTER_LAUNCH_MS + 100));
    app.check_quit();
    assert!(app.is_running());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_message_shows_how_to_close_it() {
    let mut app = app(config());
    undo(&mut app); // "Nothing to undo."
    for height in [30, 14] {
        assert_shows(&render(&mut app, 100, height), &["Nothing to undo.", "[Esc]Close [x]"]);
    }
    // While typing, Esc is for the text field.
    press(&mut app, KeyCode::Char('/'));
    let screen = render(&mut app, 100, 30);
    assert!(screen.contains(" [x]┐") && !screen.contains("[Esc]Close"), "{}", screen);
    press(&mut app, KeyCode::Enter);
    click_text(&mut app, 100, 30, "[Esc]Close [x]");
    assert!(!render(&mut app, 100, 30).contains("Nothing to undo."));
}

#[test]
fn test_restoring_a_launch_of_a_profile_on_auto() {
    let mut app = app(config());
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "coop");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Enter);
    assert_shows(&render(&mut app, 130, 34), &["(this is your profile 'coop')"]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config().active_profile.as_deref(), Some("coop"));
    assert_eq!(app.config().settings.executable, "", "still Auto");
}

#[test]
fn test_history_details_show_the_setup_before_the_launches() {
    use uzdoom_loader::history::{save, Launch};
    let dir = std::env::temp_dir().join(format!("uzdoom-render-many-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |i: u64| Launch {
        started: 1_800_000_000 + i * 1000,
        ended: Some(1_800_000_500 + i * 1000),
        executable: "uzdoom".into(),
        addons: vec!["/doom/mods/brutal.pk3".into()],
        ..Default::default()
    };
    let file = dir.join("launches.json");
    save(&file, &(0..40).map(run).collect::<Vec<_>>()).unwrap();
    let mut app = app(config()).with_history(Some(file), vec![]);
    press(&mut app, KeyCode::Char('3'));
    assert_shows(&render(&mut app, 100, 28), &["Played 40 times, last ", "Engine: UZDoom", "Addons (1): brutal.pk3", "All launches: "]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_inspecting_a_save_that_is_gone() {
    let (mut app, dir) = app_with_playable_save("gone");
    let saves = dir.join("savegames/doom.id.doom2");
    press(&mut app, KeyCode::Char('r'));
    std::fs::rename(saves.join("save01.zds"), saves.join("other.zds")).unwrap();
    click_text(&mut app, 100, 30, "[Inspect save]");
    assert_shows(&render(&mut app, 100, 30), &["The save is gone.", "other.zds"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_engine_is_first_in_the_top_bar() {
    let mut config = config();
    config.settings.executable = "gzdoom-that-is-missing".into();
    config.settings.iwad = "/doom/doom2.wad".into();
    let mut app = app(config);
    assert_shows(&render(&mut app, 120, 34), &["║  [GZDOOM-THAT-IS-MISSING NOT FOUND]  |  0 mod folders  |  3 addons  |  IWAD: Doom II "]);
    // What doesn't fit is left out after it; on low terminals the title is in the same line.
    assert_shows(&render(&mut app, 60, 34), &["║  [GZDOOM-THAT-IS-MISSING NOT FOUND] | IWAD: Doom II "]);
    assert_shows(&render(&mut app, 120, 24), &[" UZDOOM LOADER   [GZDOOM-THAT-IS-MISSING NOT FOUND]"]);
    press(&mut app, KeyCode::Char('p'));
    assert_shows(&render(&mut app, 120, 34), &["║  [GZDOOM-THAT-IS-MISSING NOT FOUND]  |  0 mod", "[ADD MODE]"]);
}
