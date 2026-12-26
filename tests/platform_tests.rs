use std::path::PathBuf;

use uzdoom_loader::iwad::steam_libraries;
use uzdoom_loader::platform::{quote, quote_windows, split, split_windows, without_verbatim_prefix};

#[test]
fn test_split_windows_keeps_backslashes() {
    let args = |line| split_windows(line).unwrap();
    assert_eq!(args(r#"C:\Doom\uzdoom.exe  -file "C:\My Mods\a.pk3""#), [r"C:\Doom\uzdoom.exe", "-file", r"C:\My Mods\a.pk3"]);
    assert_eq!(args(r#""C:\Doom\" x"#), [r"C:\Doom\", "x"], "a backslash doesn't escape the quote");
    assert_eq!(args(r#"-file "C:\Bob's maps"\a.wad "" end"#), ["-file", r"C:\Bob's maps\a.wad", "", "end"]);
    assert_eq!(args("  "), Vec::<String>::new());
    assert_eq!(split_windows(r#"-name "Doom guy"#), None, "unclosed quote");
}

#[test]
fn test_quoted_arguments_read_back() {
    for arg in ["", "a.pk3", r"C:\My Mods\", "say \"hi\" now", "\"", "it's", "a&b;c", r"\\nas\doom\x.wad"] {
        assert_eq!(split_windows(&quote_windows(arg)).unwrap(), [arg], "{}", quote_windows(arg));
        assert_eq!(split(&quote(arg)).unwrap(), [arg]);
    }
    assert_eq!(quote_windows(r"C:\Doom\a.pk3"), r"C:\Doom\a.pk3", "nothing to quote");
}

#[test]
fn test_verbatim_prefix_is_dropped() {
    let plain = |path: &str| without_verbatim_prefix(path);
    assert_eq!(plain(r"\\?\C:\Doom").as_deref(), Some(r"C:\Doom"));
    assert_eq!(plain(r"\\?\UNC\nas\doom").as_deref(), Some(r"\\nas\doom"));
    assert_eq!(plain(r"C:\Doom"), None);
    assert_eq!(plain(r"\\?\Volume{1}\x"), None, "only reachable with the prefix");
    assert_eq!(plain(&format!(r"\\?\C:\{}", "x".repeat(300))), None, "too long without it");
}

#[test]
fn test_steam_libraries() {
    let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";
    assert_eq!(steam_libraries(vdf), [PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"D:\SteamLibrary")]);
    assert!(steam_libraries("").is_empty());
}
