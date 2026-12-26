//! Run the real binary: `--launch` (with and without `--fake-launch`) and non-TTY output.

use std::path::{Path, PathBuf};
use std::process::Command;

use uzdoom_loader::config::{AddonInfo, Config};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-cli-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A config with one existing enabled addon, one missing enabled addon and one disabled addon, plus a
/// profile "solo" that enables only the disabled one.
fn write_config(dir: &Path, pre_args: &str) -> PathBuf {
    let mut config = Config::default();
    for (name, enabled) in [("a.pk3", true), ("gone.pk3", true), ("b.pk3", false)] {
        let path = dir.join(name).to_string_lossy().to_string();
        if name != "gone.pk3" {
            std::fs::write(&path, b"").unwrap();
        }
        config.addons.insert(path.clone(), AddonInfo { path: path.clone(), enabled });
        config.addon_order.push(path);
    }
    config.settings.skill = Some(2);
    // Profiles carry launch options too, so the wrapper must be set before the snapshot.
    config.settings.pre_args = pre_args.to_string();
    let mut solo = config.snapshot_profile();
    solo.enabled = vec![dir.join("b.pk3").to_string_lossy().to_string()];
    config.profiles.insert("solo".to_string(), solo);
    let file = dir.join("cfg.json");
    config.save(&file).unwrap();
    file
}

fn loader(config: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_uzdoom-loader"))
        .arg("-c")
        .arg(config)
        .args(["--exec", "uzdoom"])
        .args(args)
        // The launch history goes to $XDG_STATE_HOME/uzdoom-loader/launches.json: keep it here.
        .env("XDG_STATE_HOME", config.parent().unwrap().join("state"))
        .output()
        .unwrap()
}

#[test]
fn test_launch_with_fake_prints_command_and_skips_missing() {
    let d = dir("print");
    let cfg = write_config(&d, "");
    let out = loader(&cfg, &["--launch", "--fake-launch"]);
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let a = d.join("a.pk3");
    assert_eq!(stdout.trim(), format!("uzdoom -skill 2 -file {}", a.display()));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Skipping missing addon gone.pk3"));
}

#[cfg(unix)]
#[test]
fn test_launch_execs_the_game_with_profile() {
    let d = dir("exec");
    let args_file = d.join("args.txt");
    // The wrapper stands in for the game: it records the arguments it was started with.
    let cfg = write_config(&d, &format!("sh -c 'printf \"%s\\n\" \"$@\" > {}' sh", args_file.display()));
    let out = loader(&cfg, &["--profile", "solo", "--launch"]);
    assert!(out.status.success(), "{:?}", out);
    let recorded = std::fs::read_to_string(&args_file).unwrap();
    let expected = format!("uzdoom\n-skill\n2\n-file\n{}\n", d.join("b.pk3").display());
    assert_eq!(recorded, expected);
    let saved = Config::load(&cfg);
    assert_eq!(saved.active_profile.as_deref(), Some("solo"), "the applied profile is saved");

    let history = uzdoom_loader::history::load(&d.join("state/uzdoom-loader/launches.json"));
    assert_eq!(history.len(), 1, "the launch is recorded");
    assert_eq!(history[0].addons, [d.join("b.pk3").to_string_lossy()]);
    assert_eq!(history[0].profile.as_deref(), Some("solo"));
    assert_eq!(history[0].ended, None, "the game replaced the loader");
}

#[test]
fn test_launch_unknown_profile_fails() {
    let d = dir("unknown");
    let cfg = write_config(&d, "");
    let out = loader(&cfg, &["--profile", "nope", "--launch"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Profiles: solo"));
}

#[test]
fn test_non_tty_prints_load_order_to_stdout() {
    let d = dir("nontty");
    let cfg = write_config(&d, "");
    let out = loader(&cfg, &[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(&format!("[x] {}", d.join("a.pk3").display())), "{}", stdout);
    assert!(stdout.contains(&format!("[ ] {}", d.join("b.pk3").display())), "{}", stdout);
}

#[test]
fn test_configured_executable_and_exec_override() {
    let d = dir("executable");
    let cfg = write_config(&d, "");
    let mut config = Config::load(&cfg);
    config.settings.executable = "gzdoom".to_string();
    config.save(&cfg).unwrap();
    let run = |extra: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_uzdoom-loader"))
            .arg("-c")
            .arg(&cfg)
            .args(["--launch", "--fake-launch"])
            .args(extra)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    assert!(run(&[]).starts_with("gzdoom "), "configured executable is used");
    let exec = if cfg!(windows) { r"C:\opt\x\vkdoom" } else { "/opt/x/vkdoom" };
    assert!(run(&["--exec", exec]).starts_with(&format!("{} ", exec)), "--exec overrides it");
    assert_eq!(Config::load(&cfg).settings.executable, "gzdoom", "--exec is not saved");
}

#[test]
fn test_cli_rejects_directory_and_missing_file_arguments() {
    let d = dir("bad-files");
    let cfg = write_config(&d, "");
    let before = std::fs::read_to_string(&cfg).unwrap();
    std::fs::create_dir_all(d.join("folder.pk3")).unwrap();
    let out = loader(&cfg, &[d.join("folder.pk3").to_str().unwrap(), d.join("nope.wad").to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("is a directory") && stderr.contains("nope.wad: not found"), "{}", stderr);
    assert_eq!(std::fs::read_to_string(&cfg).unwrap(), before, "config untouched");
}

#[test]
fn test_launch_refuses_unparseable_args() {
    let d = dir("bad-quote");
    let cfg = write_config(&d, "\"prime-run");
    let out = loader(&cfg, &["--launch", "--fake-launch"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    assert!(out.stdout.is_empty(), "nothing launched/printed: {:?}", out);
    assert!(String::from_utf8_lossy(&out.stderr).contains("Pre args"), "{:?}", out);
}

#[test]
fn test_debug_writes_the_log_file() {
    let d = dir("debug-log");
    let cfg = write_config(&d, "");
    let out = loader(&cfg, &["--debug"]);
    assert!(out.status.success(), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let path = stderr
        .lines()
        .find_map(|l| l.strip_prefix("Logging to "))
        .unwrap_or_else(|| panic!("--debug must log to a file: {}", stderr));
    let log = std::fs::read_to_string(path).unwrap();
    assert!(log.contains(&format!("Config loaded from {}", cfg.display())), "debug log content");
}

#[cfg(unix)]
#[test]
fn test_flatpak_engine_is_auto_detected_and_launched_through_flatpak() {
    let d = dir("flatpak");
    let cfg = write_config(&d, "");
    let exports = d.join("flatpak/exports/bin");
    std::fs::create_dir_all(&exports).unwrap();
    let app = exports.join("org.zdoom.UZDoom");
    std::fs::write(&app, "#!/bin/sh\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
    let run = |extra: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_uzdoom-loader"))
            .arg("-c")
            .arg(&cfg)
            .args(["--launch", "--fake-launch"])
            .args(extra)
            .env("FLATPAK_USER_DIR", d.join("flatpak"))
            .env("PATH", d.join("empty-path")) // no native engine
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    // With a document portal the files come between @@ markers; either way it is `flatpak run <app id>`.
    let auto = run(&[]);
    assert!(auto.starts_with("flatpak run "), "{}", auto);
    assert!(auto.contains("org.zdoom.UZDoom -skill 2 -file"), "{}", auto);
    let chosen = run(&["--exec", "flatpak:org.zdoom.GZDoom"]);
    assert!(chosen.starts_with("flatpak run ") && chosen.contains("org.zdoom.GZDoom -skill 2"), "{}", chosen);
}

#[cfg(unix)]
#[test]
fn test_launch_still_starts_when_the_config_cannot_be_saved() {
    use std::os::unix::fs::PermissionsExt;
    let d = dir("readonly");
    let cfg = write_config(&d, "");
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = loader(&cfg, &["--launch", "--fake-launch"]);
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(out.status.success(), "{:?}", out);
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("uzdoom -skill 2"));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Warning: couldn't save"), "{:?}", out);
}
