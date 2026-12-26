use std::path::PathBuf;
use std::time::{Duration, Instant};

use uzdoom_loader::config::Settings;
use uzdoom_loader::run::{spawn_game_process, GameEvent, GameProcess, LaunchCommand};

fn settings(pre: &str, post: &str) -> Settings {
    Settings {
        show_suggestions: true,
        pre_args: pre.to_string(),
        post_args: post.to_string(),
        ..Settings::default()
    }
}

fn addons() -> Vec<(String, PathBuf)> {
    vec![
        ("a.pk3".to_string(), PathBuf::from("/mods/a.pk3")),
        ("b c.wad".to_string(), PathBuf::from("/mods/b c.wad")),
    ]
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn test_launch_command_plain() {
    let cmd = LaunchCommand::new(&settings("", ""), "uzdoom", &addons()).unwrap();
    assert_eq!(cmd.program, "uzdoom");
    assert_eq!(cmd.args, strings(&["-file", "/mods/a.pk3", "/mods/b c.wad"]));
    assert!(cmd.env.is_empty());
}

#[test]
fn test_launch_command_no_addons() {
    let cmd = LaunchCommand::new(&settings("", "-skill 4"), "gzdoom", &[]).unwrap();
    assert_eq!(cmd.program, "gzdoom");
    assert_eq!(cmd.args, strings(&["-skill", "4"]));
}

#[test]
fn test_launch_command_wrapper_chain() {
    let cmd = LaunchCommand::new(&settings("gamemoderun mangohud", "+map E1M1"), "uzdoom", &addons()).unwrap();
    assert_eq!(cmd.program, "gamemoderun");
    assert_eq!(
        cmd.args,
        strings(&["mangohud", "uzdoom", "-file", "/mods/a.pk3", "/mods/b c.wad", "+map", "E1M1"])
    );
}

#[test]
fn test_launch_command_prime_run() {
    let cmd = LaunchCommand::new(&settings("prime-run", ""), "uzdoom", &addons()[..1]).unwrap();
    assert_eq!(cmd.program, "prime-run");
    assert_eq!(cmd.args, strings(&["uzdoom", "-file", "/mods/a.pk3"]));
}

#[test]
fn test_launch_command_env_prefix() {
    let cmd = LaunchCommand::new(&settings("DXVK_HUD=1 __GL_SYNC=0 prime-run", ""), "uzdoom", &[]).unwrap();
    assert_eq!(
        cmd.env,
        vec![
            ("DXVK_HUD".to_string(), "1".to_string()),
            ("__GL_SYNC".to_string(), "0".to_string())
        ]
    );
    assert_eq!(cmd.program, "prime-run");
    assert_eq!(cmd.args, strings(&["uzdoom"]));
}

#[test]
fn test_launch_command_env_only() {
    let cmd = LaunchCommand::new(&settings("FOO=bar", ""), "uzdoom", &[]).unwrap();
    assert_eq!(cmd.program, "uzdoom");
    assert_eq!(cmd.env.len(), 1);
    assert!(cmd.args.is_empty());
}

#[cfg(unix)]
#[test]
fn test_launch_command_display_quotes() {
    let cmd = LaunchCommand::new(&settings("", ""), "uzdoom", &addons()).unwrap();
    assert_eq!(cmd.display(), "uzdoom -file /mods/a.pk3 '/mods/b c.wad'");
}

fn log_path(name: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("uzdoom-loader-test-{}", std::process::id()))
        .join(name)
}

#[cfg(unix)]
fn sh(script: &str) -> LaunchCommand {
    LaunchCommand {
        env: vec![("UZL_TEST".to_string(), "env-ok".to_string())],
        program: "sh".to_string(),
        args: vec!["-c".to_string(), script.to_string()],
    }
}

/// Collect events until the process exits (or 10 s pass).
fn collect(game: &GameProcess) -> (Vec<String>, Option<(String, bool)>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut lines = Vec::new();
    while Instant::now() < deadline {
        match game.events.recv_timeout(Duration::from_millis(100)) {
            Ok(GameEvent::Output(line)) => lines.push(line),
            Ok(GameEvent::Exited { message, failed }) => return (lines, Some((message, failed))),
            Err(_) => {}
        }
    }
    (lines, None)
}

#[cfg(unix)]
#[test]
fn test_spawn_game_process_output_and_clean_exit() {
    let path = log_path("clean.log");
    let game = spawn_game_process(&sh("echo out; echo err >&2; printf 'no newline'; echo; echo $UZL_TEST"), "Test", &path);
    let (lines, exit) = collect(&game);
    assert_eq!(lines, strings(&["out", "err", "no newline", "env-ok"]));
    let (message, failed) = exit.expect("process should exit");
    assert!(!failed);
    assert!(message.contains("exited cleanly"), "{}", message);
    assert!(std::fs::read_to_string(&path).unwrap().contains("out"));
}

#[cfg(unix)]
#[test]
fn test_spawn_game_process_failure_status() {
    let game = spawn_game_process(&sh("echo boom; exit 3"), "Test", &log_path("fail.log"));
    let (lines, exit) = collect(&game);
    assert_eq!(lines, strings(&["boom"]));
    let (message, failed) = exit.expect("process should exit");
    assert!(failed);
    assert!(message.contains('3'), "{}", message);
}

#[test]
fn test_spawn_game_process_missing_binary() {
    let cmd = LaunchCommand {
        env: vec![],
        program: "uzdoom-loader-no-such-binary".to_string(),
        args: vec![],
    };
    let game = spawn_game_process(&cmd, "Test", &log_path("missing.log"));
    let (_, exit) = collect(&game);
    let (message, failed) = exit.expect("should report failure");
    assert!(failed);
    assert!(message.starts_with("Failed to start Test"), "{}", message);
}

#[cfg(unix)]
#[test]
fn test_spawn_game_process_stop() {
    let game = spawn_game_process(&sh("echo started; sleep 30"), "Test", &log_path("stop.log"));
    let first = game.events.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(first, GameEvent::Output("started".to_string()));
    game.stop();
    let (_, exit) = collect(&game);
    let (message, failed) = exit.expect("stopped process should exit");
    assert!(!failed);
    assert!(message.contains("stopped"), "{}", message);
}

#[test]
fn test_migrate_legacy_config_copies_once() {
    use uzdoom_loader::run::migrate_legacy_config;
    let dir = std::env::temp_dir().join(format!("uzdoom-loader-migrate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let legacy = dir.join("uzdoom-loader.json");
    let new = dir.join("xdg/uzdoom-loader/config.json");

    assert_eq!(migrate_legacy_config(&legacy, &new), None, "nothing to migrate");

    std::fs::write(&legacy, "{\"old\": true}").unwrap();
    let notice = migrate_legacy_config(&legacy, &new).expect("should migrate");
    assert!(notice.contains("copied"), "{}", notice);
    assert_eq!(std::fs::read_to_string(&new).unwrap(), "{\"old\": true}");
    assert!(legacy.exists(), "legacy file is kept");

    std::fs::write(&legacy, "{\"newer\": true}").unwrap();
    assert_eq!(migrate_legacy_config(&legacy, &new), None, "existing config is never overwritten");
    assert_eq!(std::fs::read_to_string(&new).unwrap(), "{\"old\": true}");
}

#[test]
fn test_launch_command_iwad_skill_warp() {
    let settings = Settings {
        iwad: "/games/doom2.wad".to_string(),
        skill: Some(4),
        warp: " 1  3 ".to_string(),
        post_args: "-nomonsters".to_string(),
        ..Settings::default()
    };
    let cmd = LaunchCommand::new(&settings, "uzdoom", &addons()[..1]).unwrap();
    assert_eq!(
        cmd.args,
        strings(&["-iwad", "/games/doom2.wad", "-skill", "4", "-warp", "1", "3", "-file", "/mods/a.pk3", "-nomonsters"])
    );
}

#[cfg(unix)]
/// Run `script` through a wrapper that forks it (no `exec`), as launcher scripts, systemd-inhibit or
/// firejail do; the forked "game" touches `marker` if it survives `delay` seconds.
fn forking_wrapper(name: &str, game: &str) -> (LaunchCommand, PathBuf) {
    let dir = log_path(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let marker = dir.join("survived");
    let script = format!("echo started; sh -c '{}; touch {}'; true", game, marker.display());
    (sh(&script), marker)
}

#[cfg(unix)]
#[test]
fn test_stop_kills_forked_grandchild() {
    let (cmd, marker) = forking_wrapper("fork-term", "sleep 1");
    let game = spawn_game_process(&cmd, "Test", &marker.with_file_name("game.log"));
    assert_eq!(game.events.recv_timeout(Duration::from_secs(10)).unwrap(), GameEvent::Output("started".to_string()));
    game.stop();
    let (_, exit) = collect(&game);
    assert!(exit.expect("stopped").0.contains("stopped"));
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!marker.exists(), "the forked game survived stop()");
}

#[cfg(unix)]
#[test]
fn test_stop_kills_grandchild_ignoring_sigterm() {
    use uzdoom_loader::types::GAME_STOP_GRACE_MS;
    let (cmd, marker) = forking_wrapper("fork-kill", "trap \"\" TERM; sleep 6");
    let game = spawn_game_process(&cmd, "Test", &marker.with_file_name("game.log"));
    assert_eq!(game.events.recv_timeout(Duration::from_secs(10)).unwrap(), GameEvent::Output("started".to_string()));
    let stopped_at = Instant::now();
    game.stop();
    let (_, exit) = collect(&game);
    assert!(exit.expect("stopped after SIGKILL").0.contains("stopped"));
    let waited = stopped_at.elapsed();
    assert!(waited >= Duration::from_millis(GAME_STOP_GRACE_MS), "Exited only once the group is gone: {:?}", waited);
    std::thread::sleep(Duration::from_millis(6500u64.saturating_sub(waited.as_millis() as u64)));
    assert!(!marker.exists(), "the forked game survived SIGKILL");
}

#[test]
fn test_launch_command_unmatched_quote_is_an_error() {
    let error = LaunchCommand::new(&settings("prime-run", "+name \"Doom guy"), "uzdoom", &[]).unwrap_err();
    assert!(error.starts_with("Post args") && error.contains("unmatched quote"), "{}", error);
    let error = LaunchCommand::new(&settings("DXVK_HUD=1 \"mangohud", ""), "uzdoom", &[]).unwrap_err();
    assert!(error.starts_with("Pre args"), "{}", error);
}

#[cfg(unix)]
#[test]
fn test_launch_command_expands_tilde_like_find_in_path() {
    let home = uzdoom_loader::platform::home_dir().unwrap().to_string_lossy().to_string();
    let cmd = LaunchCommand::new(&settings("~/bin/wrap", ""), "~/games/gzdoom", &[]).unwrap();
    assert_eq!(cmd.program, format!("{}/bin/wrap", home));
    assert_eq!(cmd.args, vec![format!("{}/games/gzdoom", home)]);
    let cmd = LaunchCommand::new(&settings("", ""), "gzdoom", &[]).unwrap();
    assert_eq!(cmd.program, "gzdoom", "names are looked up in PATH, not expanded");
}

#[test]
fn test_launch_command_loading_a_save() {
    let mut s = settings("prime-run", "-loadgame old +map E1M1 +sv_cheats 1 -savedir /elsewhere -nomusic -warp 1 2");
    s.skill = Some(4);
    s.warp = "7".into();
    let save = std::path::Path::new("/saves/doom.id.doom2/save01.zds");
    let cmd = LaunchCommand::loading(&s, "uzdoom", &addons()[..1], save).unwrap();
    assert_eq!(cmd.program, "prime-run");
    let file = addons()[0].1.to_string_lossy().into_owned();
    assert_eq!(
        cmd.args,
        ["uzdoom", "-file", &file, "-savedir", "/saves/doom.id.doom2", "-loadgame", "save01.zds", "+sv_cheats", "1", "-nomusic"],
        "the name in its folder; nothing that starts another map or save"
    );
}

#[test]
fn test_launch_command_passes_patches_with_deh() {
    let addon = |f: &str| (f.to_string(), std::path::PathBuf::from(f));
    let addons = [addon("/m/a.pk3"), addon("/m/fix.DEH"), addon("/m/b.zip"), addon("/m/more.bex")];
    let cmd = LaunchCommand::new(&settings("", "+x"), "uzdoom", &addons).unwrap();
    assert_eq!(cmd.args, ["-file", "/m/a.pk3", "/m/b.zip", "-deh", "/m/fix.DEH", "/m/more.bex", "+x"]);
}
