use std::os::unix::fs::PermissionsExt;
use uzdoom_loader::utils::{auto_detect_game_exec, engine_name, find_in_path, is_command_available, resolve_game_exec, KNOWN_ENGINES};

#[test]
fn test_is_command_available_known_command() {
    // `ls` should always be available on a standard Linux system
    assert!(is_command_available("ls"));
}

#[test]
fn test_is_command_available_unknown_command() {
    assert!(!is_command_available("this_is_not_a_real_command_xyz123"));
}

#[test]
fn test_find_in_path_by_path_requires_executable_bit() {
    let dir = std::env::temp_dir().join(format!("uzdoom-loader-exec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("mydoom");
    std::fs::write(&exe, b"#!/bin/sh\n").unwrap();
    let path = exe.to_string_lossy().to_string();
    assert_eq!(find_in_path(&path), None, "not executable yet");
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(find_in_path(&path), Some(exe));
    assert_eq!(find_in_path(&dir.to_string_lossy()), None, "directories don't count");
    assert_eq!(find_in_path(""), None);
}

#[test]
fn test_resolve_game_exec_precedence() {
    assert_eq!(resolve_game_exec(Some("gzdoom"), "uzdoom"), "gzdoom", "--exec wins");
    assert_eq!(resolve_game_exec(Some("/opt/doom/uzdoom"), ""), "/opt/doom/uzdoom", "any path is accepted");
    assert_eq!(resolve_game_exec(None, " gzdoom "), "gzdoom", "then the configured one");
    assert_eq!(resolve_game_exec(Some("  "), ""), auto_detect_game_exec(), "blank means not set");
    assert_eq!(resolve_game_exec(None, ""), auto_detect_game_exec(), "then auto-detect");
}

#[test]
fn test_auto_detect_prefers_known_engines_in_order() {
    let detected = auto_detect_game_exec();
    assert!(KNOWN_ENGINES.contains(&detected.as_str()));
    let first_installed = KNOWN_ENGINES.iter().find(|e| is_command_available(e));
    assert_eq!(Some(detected.as_str()), first_installed.copied().or(Some("uzdoom")));
}

#[test]
fn test_engine_name() {
    assert_eq!(engine_name("uzdoom"), "UZDoom");
    assert_eq!(engine_name("/usr/bin/gzdoom"), "GZDoom");
    assert_eq!(engine_name("vkdoom"), "VKDoom");
    assert_eq!(engine_name("/opt/x/odamex"), "odamex");
}
