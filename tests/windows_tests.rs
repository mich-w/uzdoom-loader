//! What is different on Windows: folders, commands, batch files, finding engines, starting and stopping games.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};
use uzdoom_loader::config::{Config, Settings};
use uzdoom_loader::engine::{detect_engines, engine_label};
use uzdoom_loader::import::{expand_batch_variables, parse_command, parse_source, script_to_line};
use uzdoom_loader::input::expand_path;
use uzdoom_loader::run::{default_config_path, spawn_game_process, GameEvent, GameProcess, LaunchCommand};
use uzdoom_loader::ui::{display_path, App};
use uzdoom_loader::utils::{engine_name, find_in_path};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uzdoom-win-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    uzdoom_loader::platform::canonicalize(&dir).unwrap()
}

fn paths(paths: &[&str]) -> Vec<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

#[test]
fn test_user_folders() {
    let config = default_config_path();
    assert_eq!(config, PathBuf::from(std::env::var("APPDATA").unwrap()).join(r"uzdoom-loader\config.json"));
    let log = uzdoom_loader::log::game_log_path();
    assert_eq!(log, PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join(r"uzdoom-loader\game.log"));
    let home = std::env::var("USERPROFILE").unwrap();
    assert_eq!(expand_path("~/doom/a.pk3"), PathBuf::from(format!(r"{}\doom\a.pk3", home)));
    assert_eq!(expand_path("C:/Doom/a.pk3").to_string_lossy(), r"C:\Doom\a.pk3", "one spelling for a file");
    assert_eq!(display_path(&format!(r"{}\doom", home)), r"~\doom");
    let saves = uzdoom_loader::history::save_dirs();
    assert!(saves.contains(&PathBuf::from(format!(r"{}\Saved Games\uzdoom", home))), "{:?}", saves);
}

#[test]
fn test_scanned_folders_have_plain_paths() {
    let dir = temp_dir("scan");
    std::fs::create_dir_all(dir.join("mods")).unwrap();
    std::fs::write(dir.join(r"mods\a.pk3"), b"PK").unwrap();
    let mut config = Config::default();
    config.add_folders(&[PathBuf::from(format!("{}/mods", dir.display()))]);
    let path = format!(r"{}\mods\a.pk3", dir.display());
    assert_eq!(config.addon_order, [path.as_str()], r"no \\?\ and no /");
}

#[test]
fn test_programs_are_found_by_name_and_path() {
    let dir = temp_dir("programs");
    std::fs::write(dir.join("GZDoom.exe"), b"").unwrap();
    std::fs::write(dir.join("notes.txt"), b"").unwrap();
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    assert_eq!(find_in_path(&path("GZDoom.exe")), Some(dir.join("GZDoom.exe")));
    assert!(find_in_path(&path("gzdoom")).is_some(), ".exe can be left out");
    assert_eq!(find_in_path(&path("notes.txt")), None, "not a program");
    assert!(find_in_path("cmd").is_some());
    assert_eq!(engine_name(&path("GZDoom.exe")), "GZDoom");
    assert_eq!(engine_label(&path("GZDoom.exe")), "GZDoom");
}

#[test]
fn test_engine_next_to_the_loader_is_detected() {
    let own = std::env::current_exe().unwrap();
    let engine = own.with_file_name("lzdoom.exe");
    std::fs::write(&engine, b"").unwrap();
    let found = detect_engines().into_iter().find(|e| e.path.as_deref() == Some(&engine));
    let iwad = own.with_file_name("windows-test.wad");
    std::fs::write(&iwad, b"IWAD\0\0\0\0\0\0\0\0").unwrap();
    let iwads = uzdoom_loader::iwad::find_iwads(&[], None);
    std::fs::remove_file(&engine).unwrap();
    std::fs::remove_file(&iwad).unwrap();
    let found = found.expect("detected");
    assert_eq!(found.exec, engine.to_string_lossy(), "launched by its path");
    assert_eq!(found.describe(), format!("LZDoom - {}", display_path(&engine.to_string_lossy())));
    assert!(iwads.iter().any(|i| i.path.file_name() == iwad.file_name()), "IWADs next to an engine are found: {:?}", iwads);
}

#[test]
fn test_launch_command_with_windows_paths() {
    let settings = Settings { post_args: r#"-savedir "D:\My Saves" +map MAP01"#.into(), ..Settings::default() };
    let addons = [("a".to_string(), PathBuf::from(r"C:\My Mods\a.pk3"))];
    let command = LaunchCommand::new(&settings, r"C:\Doom\uzdoom.exe", &addons).unwrap();
    assert_eq!(command.args, ["-file", r"C:\My Mods\a.pk3", "-savedir", r"D:\My Saves", "+map", "MAP01"]);
    let shown = command.display();
    assert_eq!(shown, r#"C:\Doom\uzdoom.exe -file "C:\My Mods\a.pk3" -savedir "D:\My Saves" +map MAP01"#);
    let again = parse_command(&shown, Path::new(r"C:\")).unwrap();
    assert_eq!(again.executable.as_deref(), Some(r"C:\Doom\uzdoom.exe"));
    assert_eq!(again.files, paths(&[r"C:\My Mods\a.pk3"]));
    assert_eq!(again.post_args.as_deref(), Some(r#"-savedir "D:\My Saves" +map MAP01"#));
}

#[test]
fn test_import_batch_file() {
    let dir = temp_dir("batch");
    let bat = dir.join("play coop.bat");
    let script = "@echo off\r\nrem gzdoom -file old.wad\r\n:: a note\r\ncd /d D:\\Games\\Doom\r\n\
                  start \"Doom time\" /wait gzdoom.exe -iwad doom2.wad ^\r\n  -file mods\\a.pk3 \"%~dp0b c.wad\" -skill 4\r\n";
    std::fs::write(&bat, script).unwrap();
    let imported = parse_source(&format!("\"{}\"", bat.display()), Path::new(r"C:\")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("gzdoom.exe"));
    assert_eq!(imported.pre_args.as_deref(), Some(""));
    assert_eq!(imported.iwad.as_deref(), Some("doom2.wad"));
    assert_eq!(imported.skill, Some(Some(4)));
    assert_eq!(imported.files, [PathBuf::from(r"D:\Games\Doom\mods\a.pk3"), dir.join("b c.wad")]);

    // Pasted, it becomes one line and means the same.
    let line = script_to_line(&script.replace("%~dp0", r"C:\x\"));
    let pasted = parse_command(&line, Path::new(r"C:\")).unwrap();
    assert_eq!(pasted.files, paths(&[r"D:\Games\Doom\mods\a.pk3", r"C:\x\b c.wad"]), "{}", line);
}

#[test]
fn test_import_engine_log() {
    let log = "adding C:/Doom/uzdoom.pk3, 734 lumps\r\nadding C:/Doom/freedoom2.wad, 3610 lumps\r\n\
               adding C:/Doom/lights.pk3, 7 lumps\r\nadding D:/My Mods/a.pk3, 2 lumps\r\n";
    let imported = uzdoom_loader::import::parse_log(log).unwrap();
    assert_eq!(imported.iwad.as_deref(), Some(r"C:\Doom\freedoom2.wad"));
    assert_eq!(imported.files.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>(), [r"D:\My Mods\a.pk3"]);
}

#[test]
fn test_batch_variables() {
    let expand = |text: &str| expand_batch_variables(text, Path::new(r"C:\play"));
    let home = std::env::var("USERPROFILE").unwrap();
    assert_eq!(expand("cd %USERPROFILE%\\doom"), format!("cd {}\\doom", home));
    assert_eq!(expand("%~dp0a.wad 100% %NO_SUCH_THING% %USERPROFILE%"), format!("C:\\play\\a.wad 100% %NO_SUCH_THING% {}", home));
}

#[test]
fn test_typed_absolute_path_replaces_the_home_start() {
    let dir = temp_dir("typed");
    std::fs::create_dir_all(dir.join("mods")).unwrap();
    let mut app = App::new(Config::default(), dir.join("config.json"), "uzdoom", true).with_history(None, vec![]);
    app.handle_key(KeyCode::Char('p'), KeyModifiers::NONE);
    for c in format!(r"{}\", dir.display()).chars() {
        app.handle_key(KeyCode::Char(c), KeyModifiers::NONE);
    }
    let mut terminal = Terminal::new(TestBackend::new(200, 24)).unwrap();
    terminal
        .draw(|f| {
            let items = app.get_tree_items();
            app.draw(f, &items);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let screen: Vec<String> = (0..24).map(|y| (0..200).map(|x| buffer[(x, y)].symbol()).collect()).collect();
    let screen = screen.join("\n");
    assert!(screen.contains(&format!(r"> {}\ ", dir.display())), "no ~/ in front of it:\n{}", screen);
    assert!(screen.contains("mods/"), "its folders are suggested:\n{}", screen);
}

fn cmd(script: &str) -> LaunchCommand {
    LaunchCommand { env: vec![], program: "cmd".into(), args: vec!["/c".into(), script.into()] }
}

fn wait_for_exit(game: &GameProcess) -> (Vec<String>, String, bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut lines = Vec::new();
    while Instant::now() < deadline {
        match game.events.recv_timeout(Duration::from_millis(100)) {
            Ok(GameEvent::Output(line)) => lines.push(line.trim_end().to_string()),
            Ok(GameEvent::Exited { message, failed }) => return (lines, message, failed),
            Err(_) => {}
        }
    }
    panic!("still running; output: {:?}", lines);
}

#[test]
fn test_game_output_and_exit_code() {
    let dir = temp_dir("output");
    let (lines, message, failed) = wait_for_exit(&spawn_game_process(&cmd("echo hello&exit 0"), "Test", &dir.join("a.log")));
    assert_eq!((lines, failed), (vec!["hello".to_string()], false), "{}", message);
    let (_, message, failed) = wait_for_exit(&spawn_game_process(&cmd("exit 3"), "Test", &dir.join("b.log")));
    assert!(failed && message.contains('3'), "{}", message);
}

#[test]
fn test_stop_ends_what_the_wrapper_started() {
    let dir = temp_dir("stop");
    let survived = dir.join("survived");
    // The inner cmd stands in for a game that a wrapper started.
    let script = dir.join("game.cmd");
    std::fs::write(&script, format!("@ping -n 10 127.0.0.1 >nul\r\n@echo x>\"{}\"\r\n", survived.display())).unwrap();
    let game = spawn_game_process(&cmd(&format!("echo started&cmd /c {}", script.display())), "Test", &dir.join("game.log"));
    assert_eq!(game.events.recv_timeout(Duration::from_secs(10)).map(|e| matches!(e, GameEvent::Output(_))), Ok(true));
    game.stop();
    let (_, message, failed) = wait_for_exit(&game);
    assert!(!failed && message.contains("stopped"), "{}", message);
    std::thread::sleep(Duration::from_secs(10));
    assert!(!survived.exists(), "the inner process went on");
}

#[test]
fn test_launch_without_tui_starts_the_game() {
    let dir = temp_dir("launch");
    let game = dir.join("uzdoom.cmd");
    std::fs::write(&game, format!("@echo %* > \"{}\"\r\n", dir.join("args.txt").display())).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_uzdoom-loader"))
        .arg("-c")
        .arg(dir.join("config.json"))
        .args(["--launch", "--exec"])
        .arg(&game)
        .env("LOCALAPPDATA", dir.join("state"))
        .status()
        .unwrap();
    assert!(status.success());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !dir.join("args.txt").exists() {
        assert!(Instant::now() < deadline, "the game didn't start");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(dir.join(r"state\uzdoom-loader\launches.json").is_file(), "and is in the history");
}
