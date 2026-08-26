use uzdoom_loader::utils::{is_command_available, resolve_game_exec};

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
fn test_resolve_game_exec_uzdoom() {
    assert_eq!(resolve_game_exec(Some("uzdoom")), "uzdoom");
}

#[test]
fn test_resolve_game_exec_gzdoom() {
    assert_eq!(resolve_game_exec(Some("gzdoom")), "gzdoom");
}

#[test]
fn test_resolve_game_exec_unknown_falls_back() {
    let result = resolve_game_exec(Some("unknown_doom"));
    assert!(result == "uzdoom" || result == "gzdoom");
}

#[test]
fn test_resolve_game_exec_none_falls_back() {
    let result = resolve_game_exec(None);
    assert!(result == "uzdoom" || result == "gzdoom");
}
