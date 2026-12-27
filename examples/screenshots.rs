//! Render README screenshots from the real `App::draw` with demo data.
//!
//! `cargo run --example screenshots -- <out-dir>` writes one SVG per screen; `scripts/screenshots.sh`
//! converts them to PNG, and the frames in `demo/` (with their durations in `demo/frames.txt`) to the
//! animated `docs/art/demo.gif`. The demo lives in a temporary `$HOME` with empty addon files, a stub `uzdoom`
//! in `PATH` that prints some startup lines, and IWADs with a real `IWAD` header.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::{backend::TestBackend, Terminal};
use uzdoom_loader::config::Config;
use uzdoom_loader::ui::App;

#[path = "../tests/common/mod.rs"]
mod common;

const WIDTH: u16 = 132;
const HEIGHT: u16 = 32;
const CELL_W: f64 = 9.0;
const CELL_H: f64 = 19.0;
const FONT_SIZE: f64 = 15.0;
const PAD: f64 = 14.0;
const BG: &str = "#1d1f21";
const FG: &str = "#c5c8c6";

const ADDONS: &[(&str, bool)] = &[
    ("gameplay/smooth-weapons.pk3", true),
    ("gameplay/gameplay-tweaks.pk3", true),
    ("gameplay/monster-pack.pk3", false),
    ("maps/speedmaps-vol1.wad", true),
    ("maps/techbase-e1.wad", false),
    ("maps/hell-gate.wad", false),
    ("visual/brightmaps.pk3", true),
    ("visual/dynamic-lights.pk3", true),
    ("visual/hi-res-sprites.pk3", false),
    ("hud/widescreen-hud.pk3", true),
    ("hud/minimap.pk3", false),
    ("music/metal-soundtrack.pk3", true),
];

const STUB_GAME: &str = r#"#!/bin/sh
echo "UZDoom startup (demo engine)"
echo "OS: Linux 6.x, x86_64"
echo "M_LoadDefaults: Load system defaults."
echo "W_Init: Init WADfiles."
for f in "$@"; do case "$f" in *.wad|*.pk3) echo " adding ${f##*/}";; esac; done
sleep 0.2
echo "I_Init: Setting up machine state."
echo "V_Init: allocate screen buffer."
echo "S_Init: Setting up sound."
echo "ST_Init: Init status bar."
echo "Vulkan device: AMD Radeon RX (RADV)"
echo "P_Init: Init Playloop state."
echo "R_Init: Init renderer."
echo "D_CheckNetGame: Checking network game status."
echo "player 1 of 1 (1 nodes)"
echo ""
echo "MAP01 - Entryway"
echo ""
echo "Picked up a shotgun."
echo "Picked up the armor."
sleep 30
"#;

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "docs/screenshots".into()));
    fs::create_dir_all(&out).unwrap();
    let home = std::env::temp_dir().join(format!("uzdoom-loader-screenshots-{}", std::process::id()));
    let mods = setup_demo_home(&home);

    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&mods));
    let key = |config: &Config, rel: &str| config.key_for_path(&mods.join(rel).to_string_lossy()).unwrap();
    // Load order: the folders in the order of ADDONS.
    config.addon_order = ADDONS.iter().map(|(rel, _)| key(&config, rel)).collect();
    config.set_folder_expanded(&mods.join("music").to_string_lossy(), false);
    let iwad = |name: &str| home.join(".local/share/games/doom").join(name).to_string_lossy().into_owned();
    let enable = |config: &mut Config, rels: &[&str]| {
        config.set_all_enabled(false);
        for rel in rels {
            let k = key(config, rel);
            config.addons.get_mut(&k).unwrap().enabled = true;
        }
    };
    config.settings.pre_args = "gamemoderun".into();
    config.settings.post_args = "+vid_fps 1".into();

    enable(&mut config, &["visual/brightmaps.pk3", "visual/dynamic-lights.pk3", "hud/widescreen-hud.pk3"]);
    config.settings.iwad = iwad("doom2.wad");
    config.settings.skill = Some(3);
    config.save_profile("vanilla+");

    enable(&mut config, &["maps/speedmaps-vol1.wad", "hud/minimap.pk3"]);
    config.settings.iwad = iwad("plutonia.wad");
    config.settings.skill = Some(4);
    config.settings.warp = "7".into();
    config.save_profile("speedrun");

    let enabled: Vec<&str> = ADDONS.iter().filter(|(_, on)| *on).map(|(rel, _)| *rel).collect();
    enable(&mut config, &enabled);
    config.settings.iwad = iwad("doom2.wad");
    config.settings.warp = String::new();
    config.save_profile("coop");

    write_history(&home, &config);

    let config_file = home.join(".config/uzdoom-loader/config.json");
    let mut first_run = App::new(Config::default(), config_file.clone(), "uzdoom", false);
    shot(&mut first_run, &out, "welcome");
    let mut app = App::new(config, config_file, "uzdoom", false);

    // Cursor on an addon a few rows down.
    for _ in 0..3 {
        press(&mut app, KeyCode::Down);
    }
    shot(&mut app, &out, "addons");

    // The details pane: read in a thread, started by the first frame.
    for _ in 0..2 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Char('v'));
    shot(&mut app, &out, "details");
    std::thread::sleep(Duration::from_millis(300));
    shot(&mut app, &out, "details");
    press(&mut app, KeyCode::Char('v'));
    for _ in 0..2 {
        press(&mut app, KeyCode::Up);
    }

    press(&mut app, KeyCode::Char('f'));
    shot(&mut app, &out, "load-order");
    press(&mut app, KeyCode::Char('f'));

    press(&mut app, KeyCode::Char('e'));
    shot(&mut app, &out, "launch-options");
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('o'));
    shot(&mut app, &out, "profiles");
    press(&mut app, KeyCode::Esc);

    let mods_dir = mods.display();
    app.open_import(Some(&format!(
        "gamemoderun flatpak run org.zdoom.UZDoom -iwad {home}/.local/share/games/doom/plutonia.wad -skill 4 \
         -file {mods_dir}/maps/hell-gate.wad {mods_dir}/gameplay/smooth-weapons.pk3 {mods_dir}/hud/minimap.pk3 \
         {home}/Downloads/new-monsters.pk3 +map MAP07",
        home = home.display()
    )));
    shot(&mut app, &out, "import");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Down);
    shot(&mut app, &out, "history");
    press(&mut app, KeyCode::Char('4'));
    shot(&mut app, &out, "saves");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    shot(&mut app, &out, "savegame");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('1'));

    // The newest save doesn't fit the enabled addons: the warning comes first.
    press(&mut app, KeyCode::Char('r'));
    shot(&mut app, &out, "launch-warning");
    press(&mut app, KeyCode::Enter);
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(50));
        app.check_console_output();
    }
    shot(&mut app, &out, "console");
    press(&mut app, KeyCode::Char('t'));
    std::thread::sleep(Duration::from_millis(300));
    app.check_console_output();

    let config = Config { active_profile: None, ..app.config().clone() };
    drop(app);
    Demo::new(config, home.join("demo.json"), out.join("demo")).play();

    let _ = fs::remove_dir_all(&home);
}

/// A short session with the mouse, as frames of an animation.
struct Demo {
    app: App,
    out: PathBuf,
    /// Duration of each frame written so far, in ms.
    frames: Vec<u64>,
    screen: Buffer,
    pointer: (u16, u16),
    pressed: bool,
}

impl Demo {
    const SIZE: (u16, u16) = (104, 30);

    fn new(config: Config, file: PathBuf, out: PathBuf) -> Self {
        fs::create_dir_all(&out).unwrap();
        // No savegames, so no launch warning.
        let app = App::new(config, file, "uzdoom", false).with_history(None, vec![]);
        let screen = Buffer::empty(ratatui::layout::Rect::new(0, 0, Self::SIZE.0, Self::SIZE.1));
        Demo { app, out, frames: Vec::new(), screen, pointer: (70, 22), pressed: false }
    }

    fn frame(&mut self, ms: u64) {
        self.screen = draw(&mut self.app, Self::SIZE);
        let svg = to_svg(&self.screen, Some((self.pointer, self.pressed)));
        fs::write(self.out.join(format!("{:03}.svg", self.frames.len())), svg).unwrap();
        self.frames.push(ms);
    }

    /// Cell of the first `text` on the screen.
    fn find(&self, text: &str) -> (u16, u16) {
        let area = self.screen.area;
        let len = text.chars().count() as u16;
        let row = |x: u16, y: u16| (x..x + len).map(|x| self.screen[(x, y)].symbol()).collect::<String>();
        (0..area.height)
            .flat_map(|y| (0..area.width - len).map(move |x| (x, y)))
            .find(|&(x, y)| row(x, y) == text)
            .unwrap_or_else(|| panic!("no {text:?} on the screen"))
    }

    fn mouse(&mut self, kind: MouseEventKind) {
        let (column, row) = self.pointer;
        self.app.handle_mouse_event(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE });
    }

    /// Glide to the cell `dx` right of `text`; with the button down, drag along.
    fn go(&mut self, text: &str, dx: u16) {
        let (x, y) = self.find(text);
        let (from, to) = (self.pointer, (x + dx, y));
        let far = from.0.abs_diff(to.0) / 8 + from.1.abs_diff(to.1);
        let steps = if self.pressed { from.1.abs_diff(to.1) } else { far.clamp(3, 9) };
        for i in 1..=steps {
            let at = |a: u16, b: u16| (a as f64 + (b as f64 - a as f64) * i as f64 / steps as f64).round() as u16;
            self.pointer = (at(from.0, to.0), at(from.1, to.1));
            if self.pressed {
                self.mouse(MouseEventKind::Drag(MouseButton::Left));
            }
            self.frame(if self.pressed { 130 } else { 50 });
        }
    }

    fn press(&mut self, ms: u64) {
        self.pressed = true;
        self.mouse(MouseEventKind::Down(MouseButton::Left));
        self.frame(ms);
    }

    fn release(&mut self, ms: u64) {
        self.pressed = false;
        self.mouse(MouseEventKind::Up(MouseButton::Left));
        self.frame(ms);
    }

    fn click(&mut self, text: &str, dx: u16, ms: u64) {
        self.go(text, dx);
        self.press(120);
        self.release(ms);
    }

    fn play(mut self) {
        self.frame(1200);
        self.click("[ ] monster-pack", 1, 500);
        self.click("[ ] minimap", 1, 700);
        self.go("mods/hud", 6);
        self.press(300);
        self.go("mods/maps", 6);
        self.frame(700);
        self.release(1100);
        self.click("▼ ~/games/doom/mods/maps", 0, 600);
        self.click("[H]elp", 1, 1600);
        press(&mut self.app, KeyCode::Esc);
        self.frame(400);
        self.click("[R]Play", 1, 300);
        for _ in 0..5 {
            std::thread::sleep(Duration::from_millis(120));
            self.app.check_console_output();
            self.frame(150);
        }
        self.frame(2600);
        press(&mut self.app, KeyCode::Char('t'));
        std::thread::sleep(Duration::from_millis(300));
        self.app.check_console_output();
        let durations: Vec<String> = self.frames.iter().map(u64::to_string).collect();
        fs::write(self.out.join("frames.txt"), durations.join("\n")).unwrap();
    }
}

/// A fake `$HOME` with the demo mods, two IWADs and a stub game executable in `PATH`.
fn setup_demo_home(home: &Path) -> PathBuf {
    let mods = home.join("games/doom/mods");
    for (rel, _) in ADDONS {
        let path = mods.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"PWAD\0\0\0\0\0\0\0\0").unwrap();
    }
    // ACS libraries for the save inspector (sizes are the save's + 16).
    for (rel, libs) in [
        ("gameplay/smooth-weapons.pk3", &[("acs/SmoothWeapons.o", 1216)][..]),
        ("gameplay/gameplay-tweaks.pk3", &[("acs/Tweaks.o", 2064), ("acs/cvars.o", 9000)][..]),
        ("music/metal-soundtrack.pk3", &[("acs/RANDMUS.o", 10540)][..]),
        ("hud/widescreen-hud.pk3", &[("acs/WSHud.o", 400)][..]),
    ] {
        let bodies: Vec<(&str, Vec<u8>)> = libs.iter().map(|(n, s)| (*n, vec![0; *s])).collect();
        let files: Vec<(&str, &[u8], bool)> = bodies.iter().map(|(n, b)| (*n, b.as_slice(), true)).collect();
        common::write_zip(&mods.join(rel), &files);
    }
    common::write_wad(&mods.join("maps/speedmaps-vol1.wad"), &[("MAP01", 0), ("THINGS", 64), ("MAP02", 0), ("THINGS", 64), ("acs:SPDMAPS", 3416)]);
    let downloads = home.join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    fs::write(downloads.join("new-monsters.pk3"), b"PWAD\0\0\0\0\0\0\0\0").unwrap();
    let iwads = home.join(".local/share/games/doom");
    fs::create_dir_all(&iwads).unwrap();
    for name in ["doom2.wad", "freedoom2.wad", "plutonia.wad"] {
        fs::write(iwads.join(name), b"IWAD\0\0\0\0\0\0\0\0").unwrap();
    }
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let game = bin.join("uzdoom");
    fs::write(&game, STUB_GAME).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&game, fs::Permissions::from_mode(0o755)).unwrap();
    // `gamemoderun` in pre args: a stub that just runs its arguments.
    let wrapper = bin.join("gamemoderun");
    fs::write(&wrapper, "#!/bin/sh\nexec \"$@\"\n").unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();

    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    std::env::set_var("PATH", path);
    std::env::set_var("HOME", home);
    std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
    std::env::set_var("XDG_STATE_HOME", home.join(".local/state"));
    std::env::set_var("TZ", "UTC"); // launch history times come out the same everywhere
    std::env::set_current_dir(home).unwrap(); // the Import preview names it (relative paths)
    std::env::remove_var("DOOMWADDIR");
    std::env::remove_var("DOOMWADPATH");
    mods
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(code, KeyModifiers::NONE);
}

fn shot(app: &mut App, out: &Path, name: &str) {
    let svg = to_svg(&draw(app, (WIDTH, HEIGHT)), None);
    fs::write(out.join(format!("{}.svg", name)), svg).unwrap();
}

fn draw(app: &mut App, (width, height): (u16, u16)) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })
        .unwrap();
    terminal.backend().buffer().clone()
}

fn color(c: Color, default: &str) -> String {
    match c {
        Color::Reset => default,
        Color::Black => "#1d1f21",
        Color::Red => "#e06c75",
        Color::Green => "#98c379",
        Color::Yellow => "#e5c07b",
        Color::Blue => "#61afef",
        Color::Magenta => "#c678dd",
        Color::Cyan => "#56b6c2",
        Color::Gray => "#abb2bf",
        Color::DarkGray => "#6b717d",
        Color::LightRed => "#be5046",
        Color::LightGreen => "#b5e890",
        Color::LightYellow => "#f0d197",
        Color::LightBlue => "#8cc8ff",
        Color::LightMagenta => "#de9ef0",
        Color::LightCyan => "#7fd8e3",
        Color::White => "#ffffff",
        Color::Rgb(r, g, b) => return format!("#{:02x}{:02x}{:02x}", r, g, b),
        Color::Indexed(_) => default,
    }
    .to_string()
}

/// Line weights (0 none, 1 single, 2 double) towards up, down, left, right for box-drawing characters.
fn box_lines(c: char) -> Option<[u8; 4]> {
    Some(match c {
        '─' => [0, 0, 1, 1],
        '│' => [1, 1, 0, 0],
        '┌' | '╭' => [0, 1, 0, 1],
        '┐' | '╮' => [0, 1, 1, 0],
        '└' | '╰' => [1, 0, 0, 1],
        '┘' | '╯' => [1, 0, 1, 0],
        '├' => [1, 1, 0, 1],
        '┤' => [1, 1, 1, 0],
        '┬' => [0, 1, 1, 1],
        '┴' => [1, 0, 1, 1],
        '┼' => [1, 1, 1, 1],
        '═' => [0, 0, 2, 2],
        '║' => [2, 2, 0, 0],
        '╔' => [0, 2, 0, 2],
        '╗' => [0, 2, 2, 0],
        '╚' => [2, 0, 0, 2],
        '╝' => [2, 0, 2, 0],
        _ => return None,
    })
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `pointer`: the mouse pointer's cell and whether the button is down.
fn to_svg(buf: &Buffer, pointer: Option<((u16, u16), bool)>) -> String {
    let (w, h) = (buf.area.width, buf.area.height);
    let total_w = w as f64 * CELL_W + 2.0 * PAD;
    let total_h = h as f64 * CELL_H + 2.0 * PAD;
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{total_w}" height="{total_h}" viewBox="0 0 {total_w} {total_h}">"#
    );
    let _ = writeln!(s, r#"<rect width="100%" height="100%" rx="10" fill="{BG}"/>"#);
    let _ = writeln!(
        s,
        r#"<g font-family="DejaVu Sans Mono, Noto Sans Mono, monospace" font-size="{FONT_SIZE}" transform="translate({PAD} {PAD})">"#
    );

    for y in 0..h {
        let top = y as f64 * CELL_H;
        let mut x = 0;
        while x < w {
            let cell = &buf[(x, y)];
            let reversed = cell.modifier.contains(Modifier::REVERSED);
            let (fg, bg) = (color(cell.fg, FG), color(cell.bg, BG));
            let (fg, bg) = if reversed { (bg, fg) } else { (fg, bg) };
            let symbol = cell.symbol();
            let ch = symbol.chars().next().unwrap_or(' ');
            let left = x as f64 * CELL_W;
            let wide = symbol.chars().any(|c| c as u32 >= 0x1F000);

            if bg != BG {
                let cells = if wide { 2.0 } else { 1.0 };
                let _ = writeln!(
                    s,
                    r#"<rect x="{left}" y="{top}" width="{}" height="{CELL_H}" fill="{bg}" shape-rendering="crispEdges"/>"#,
                    CELL_W * cells + 0.5
                );
            }
            if let Some(lines) = box_lines(ch) {
                draw_box(&mut s, left, top, lines, &fg);
            } else if ch == '█' {
                let _ = writeln!(s, r#"<rect x="{left}" y="{top}" width="{CELL_W}" height="{CELL_H}" fill="{fg}" shape-rendering="crispEdges"/>"#);
            } else if ch != ' ' {
                let mut attrs = String::new();
                if cell.modifier.contains(Modifier::BOLD) {
                    attrs.push_str(r#" font-weight="bold""#);
                }
                if cell.modifier.contains(Modifier::ITALIC) {
                    attrs.push_str(r#" font-style="italic""#);
                }
                if cell.modifier.contains(Modifier::DIM) {
                    attrs.push_str(r#" opacity="0.6""#);
                }
                if cell.modifier.contains(Modifier::UNDERLINED) {
                    attrs.push_str(r#" text-decoration="underline""#);
                }
                let font = if wide { r#" font-family="Noto Color Emoji""# } else { "" };
                let _ = writeln!(
                    s,
                    r#"<text x="{}" y="{}" fill="{fg}"{attrs}{font}>{}</text>"#,
                    left,
                    top + CELL_H * 0.76,
                    esc(symbol)
                );
            }
            x += if wide { 2 } else { 1 };
        }
    }
    if let Some(((column, row), pressed)) = pointer {
        let (x, y) = (column as f64 * CELL_W + CELL_W / 2.0, row as f64 * CELL_H + CELL_H / 2.0);
        if pressed {
            let _ = writeln!(s, r##"<circle cx="{x}" cy="{y}" r="15" fill="#ffffff" fill-opacity="0.35"/>"##);
        }
        let _ = writeln!(
            s,
            r##"<path transform="translate({x} {y})" d="M0 0 V19 L4.5 15 L7.5 22 L11 20.5 L8 14 H14 Z" fill="#ffffff" stroke="#000000" stroke-width="1.4"/>"##
        );
    }
    s.push_str("</g>\n</svg>\n");
    s
}

/// Draw a box-drawing character as lines, so borders join up between cells.
fn draw_box(s: &mut String, left: f64, top: f64, [up, down, l, r]: [u8; 4], fg: &str) {
    let (cx, cy) = (left + CELL_W / 2.0, top + CELL_H / 2.0);
    let double = up == 2 || down == 2 || l == 2 || r == 2;
    let offsets: &[f64] = if double { &[-2.0, 2.0] } else { &[0.0] };
    // Direction of the perpendicular arm (+1 right/down, -1 left/up, 0 none), to close corners.
    let side = |a: u8, b: u8| if b > 0 && a == 0 { 1.0 } else if a > 0 && b == 0 { -1.0 } else { 0.0 };
    let (h, v) = (side(l, r), side(up, down));
    let mut line = |x1: f64, y1: f64, x2: f64, y2: f64| {
        let _ = writeln!(
            s,
            r#"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{fg}" stroke-width="1.2" stroke-linecap="square" shape-rendering="crispEdges"/>"#
        );
    };
    for &o in offsets {
        if up > 0 {
            line(cx + o, top, cx + o, cy - h * o);
        }
        if down > 0 {
            line(cx + o, cy + h * o, cx + o, top + CELL_H);
        }
        if l > 0 {
            line(left, cy + o, cx - v * o, cy + o);
        }
        if r > 0 {
            line(cx + v * o, cy + o, left + CELL_W, cy + o);
        }
    }
}

/// A few past launches of the demo profiles, and saves written during two of them.
fn write_history(home: &Path, config: &uzdoom_loader::config::Config) {
    use uzdoom_loader::history::{default_path, save, Launch};
    let day = 1_797_850_800; // 2026-12-21 10:00 UTC
    let launch = |profile: &str, started: u64, minutes: u64| {
        let p = &config.profiles[profile];
        Launch {
            started,
            ended: Some(started + minutes * 60),
            executable: "uzdoom".into(),
            settings: p.settings.clone(),
            addons: p.enabled.iter().map(|k| config.addons[k].path.clone()).collect(),
            profile: Some(profile.into()),
            exit: Some("UZDoom exited normally".into()),
        }
    };
    let launches = [
        launch("vanilla+", day - 3 * 86400 + 7200, 25),
        launch("speedrun", day - 86400 + 36000, 40),
        launch("coop", day - 86400 + 43200, 95),
        launch("coop", day + 3600, 70),
    ];
    save(&default_path(), &launches).unwrap();
    let saves = home.join(".local/share/games/uzdoom/savegames/doom.id.doom2");
    fs::create_dir_all(&saves).unwrap();
    for (name, title, at) in [
        ("save01.zds", "before the red key", day - 86400 + 45000),
        ("save02.zds", "cyberdemon, low ammo", day - 86400 + 47400),
        ("auto00.zds", "Autosave 2026-12-21 12:30:00", day + 5400),
    ] {
        let file = saves.join(name);
        common::write_named_save(
            &file,
            (title, "Rusty Gate"),
            "MAP02",
            "speedmaps-vol1.wad",
            &[("SPDMAPS", 3400), ("SMOOTHWE", 1200), ("TWEAKS", 2048), ("CVARS", 8120), ("RANDMUS", 10524), ("HUDSTATS", 640)],
            &[],
        );
        let mtime = std::time::UNIX_EPOCH + Duration::from_secs(at);
        fs::File::options().write(true).open(&file).unwrap().set_modified(mtime).unwrap();
    }
}
