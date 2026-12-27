use std::path::PathBuf;
use uzdoom_loader::iwad::{find_iwads, is_iwad, Iwad};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-iwad-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("sub")).unwrap();
    uzdoom_loader::platform::canonicalize(&d).unwrap()
}

#[test]
fn test_is_iwad_by_header_and_name() {
    let d = dir("header");
    std::fs::write(d.join("game.wad"), b"IWAD\x00\x00\x00\x00").unwrap();
    std::fs::write(d.join("mod.wad"), b"PWAD\x00\x00\x00\x00").unwrap();
    std::fs::write(d.join("tiny.wad"), b"IW").unwrap();
    std::fs::write(d.join("doom_complete.pk3"), b"PK").unwrap();
    std::fs::write(d.join("mod.pk3"), b"PK").unwrap();
    std::fs::write(d.join("x.ipk3"), b"PK").unwrap();
    assert!(is_iwad(&d.join("game.wad")));
    assert!(!is_iwad(&d.join("mod.wad")));
    assert!(!is_iwad(&d.join("tiny.wad")));
    assert!(is_iwad(&d.join("doom_complete.pk3")));
    assert!(!is_iwad(&d.join("mod.pk3")));
    assert!(is_iwad(&d.join("x.ipk3")));
    assert!(!is_iwad(&d.join("absent.wad")));
}

#[test]
fn test_find_iwads_in_scan_roots_with_titles() {
    let d = dir("find");
    std::fs::write(d.join("sub/DOOM2.WAD"), b"IWAD....").unwrap();
    std::fs::write(d.join("custom.wad"), b"IWAD....").unwrap();
    std::fs::write(d.join("pwad.wad"), b"PWAD....").unwrap();
    let found: Vec<Iwad> = find_iwads(std::slice::from_ref(&d), None)
        .into_iter()
        .filter(|i| i.path.starts_with(&d))
        .collect();
    let titles: Vec<&str> = found.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, vec!["Doom II", "custom.wad"]);
}

#[test]
fn test_scans_skip_iwads() {
    let d = dir("scan");
    std::fs::write(d.join("doom2.wad"), b"IWAD....").unwrap();
    std::fs::write(d.join("mod.wad"), b"PWAD....").unwrap();
    let mut config = uzdoom_loader::config::Config::default();
    config.add_folders(std::slice::from_ref(&d));
    let labels: Vec<String> = config.addon_order.iter().map(|k| config.addon_label(k)).collect();
    assert_eq!(labels, vec!["mod.wad".to_string()]);
}

#[cfg(unix)]
#[test]
fn test_find_iwads_follows_symlinked_files() {
    let store = dir("link-store");
    let d = dir("link");
    std::fs::write(store.join("doom2.wad"), b"IWAD....").unwrap();
    std::os::unix::fs::symlink(store.join("doom2.wad"), d.join("sub/doom2.wad")).unwrap();
    let found = find_iwads(std::slice::from_ref(&d), None);
    assert!(found.iter().any(|i| i.path == store.join("doom2.wad")), "{:?}", found);
}

#[test]
fn test_flatpak_iwad_dirs_include_dot_config() {
    let home = std::env::temp_dir().join(format!("uzdoom-loader-iwad-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    for app in ["org.zdoom.GZDoom", "org.zdoom.UZDoom", "org.example.Other"] {
        std::fs::create_dir_all(home.join(".var/app").join(app)).unwrap();
    }
    let dirs = uzdoom_loader::iwad::flatpak_iwad_dirs(&home);
    let app = home.join(".var/app/org.zdoom.GZDoom");
    assert!(dirs.contains(&app.join(".config/gzdoom")), "{:?}", dirs);
    assert!(dirs.contains(&home.join(".var/app/org.zdoom.UZDoom/config/uzdoom")));
    assert!(!dirs.iter().any(|d| d.starts_with(home.join(".var/app/org.example.Other"))));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn test_short_names() {
    let short = |p: &str| uzdoom_loader::iwad::Iwad::short_name(std::path::Path::new(p));
    assert_eq!(short("/x/PLUTONIA.WAD"), "Plutonia");
    assert_eq!(short("tnt.wad"), "TNT");
    assert_eq!(short("doom2.wad"), "Doom II");
    assert_eq!(short("mine.wad"), "mine.wad");
}

#[test]
fn test_engine_default_comes_from_the_newest_ini() {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-default-iwad-{}", std::process::id()));
    let (old, new) = (d.join("old"), d.join("new"));
    for dir in [&old, &new] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let dirs = [new.clone(), old.clone(), d.join("none")];
    assert_eq!(uzdoom_loader::iwad::engine_default(&dirs, "UZDoom", None), None, "never started");
    std::fs::write(old.join("uzdoom.ini"), "[GlobalSettings]\ndefaultiwad=Freedoom: Phase 2\n").unwrap();
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options().write(true).open(old.join("uzdoom.ini")).unwrap().set_modified(hour_ago).unwrap();
    assert_eq!(uzdoom_loader::iwad::engine_default(&dirs, "UZDoom", None).as_deref(), Some("Freedoom 2"));
    std::fs::write(new.join("uzdoom.ini"), "[GlobalSettings]\r\ndefaultiwad=DOOM 2: Hell on Earth\r\n").unwrap();
    assert_eq!(uzdoom_loader::iwad::engine_default(&dirs, "UZDoom", None).as_deref(), Some("Doom II"));
    assert_eq!(uzdoom_loader::iwad::engine_default(&dirs, "GZDoom", None), None);
    // A Flatpak has its own folder, and other installs don't look there.
    let app = d.join(".var/app/org.zdoom.UZDoom/config");
    std::fs::create_dir_all(app.join("uzdoom")).unwrap();
    std::fs::write(app.join("uzdoom/uzdoom.ini"), "defaultiwad=Heretic\n").unwrap();
    let all = [new.clone(), old.clone(), app];
    let default = |id| uzdoom_loader::iwad::engine_default(&all, "UZDoom", id);
    assert_eq!(default(Some("org.zdoom.UZDoom")).as_deref(), Some("Heretic"));
    assert_eq!(default(None).as_deref(), Some("Doom II"));
    assert_eq!(default(Some("org.other.UZDoom")).as_deref(), Some("Doom II"));

    std::fs::write(new.join("uzdoom.ini"), "defaultiwad=\n").unwrap();
    assert_eq!(uzdoom_loader::iwad::engine_default(&dirs, "UZDoom", None), None);
    let _ = std::fs::remove_dir_all(&d);
}
