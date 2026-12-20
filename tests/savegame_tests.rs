//! Savegame inspector: zip/WAD reading, ACS libraries in addons, matching a save's modules.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::{write_save, write_wad, write_zip};
use uzdoom_loader::config::{AddonInfo, Config};
use uzdoom_loader::savegame::*;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-save-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A pk3 whose ACS libraries are `libs` (file name, size); also a source file and a sprite.
fn pk3(path: &Path, libs: &[(&str, usize)]) {
    let bodies: Vec<(String, Vec<u8>)> = libs.iter().map(|(n, s)| (format!("Mod/ACS/{}", n), vec![0; *s])).collect();
    let mut files: Vec<(&str, &[u8], bool)> = bodies.iter().map(|(n, b)| (n.as_str(), b.as_slice(), true)).collect();
    files.push(("Mod/ACS/source.acs", b"script 1 OPEN {}", false));
    files.push(("sprites/x.png", b"png", false));
    write_zip(path, &files);
}

fn config_with(files: &[(&Path, bool)]) -> Config {
    let mut config = Config::default();
    for (path, enabled) in files {
        let p = path.to_string_lossy().to_string();
        config.addons.insert(p.clone(), AddonInfo { path: p.clone(), enabled: *enabled });
        config.addon_order.push(p);
    }
    config
}

fn module(name: &str, size: u64) -> AcsModule {
    AcsModule { name: name.into(), size }
}

#[test]
fn test_zip_entries_and_reading() {
    let d = temp_dir("zip");
    let zip = d.join("a.zip");
    write_zip(&zip, &[("stored.txt", b"hello", false), ("dir/deflated.txt", &[7u8; 5000], true)]);
    let entries = zip_entries(&zip).unwrap();
    assert_eq!(entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["stored.txt", "dir/deflated.txt"]);
    assert_eq!(zip_read(&zip, &entries[0]).unwrap(), b"hello");
    assert_eq!(zip_read(&zip, &entries[1]).unwrap(), vec![7u8; 5000]);
    assert!(entries[1].compressed_size < 5000);
    std::fs::write(d.join("not.zip"), b"PWAD and more").unwrap();
    assert!(zip_entries(&d.join("not.zip")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_acs_libraries_in_pk3_and_wad_by_content() {
    let d = temp_dir("libs");
    pk3(&d.join("mod.pk3"), &[("PredictiveAim.o", 968), ("cvars", 120)]);
    let libs = acs_libraries(&d.join("mod.pk3")).unwrap();
    assert_eq!(libs, [("PREDICTI".to_string(), 968), ("CVARS".to_string(), 120)], "8-character names, no sources");

    // A WAD named .pk3: the content decides.
    write_wad(&d.join("wad.pk3"), &[("MAP01", 10), ("acs:MYLIB", 40), ("DEHACKED", 5)]);
    assert_eq!(acs_libraries(&d.join("wad.pk3")).unwrap(), [("MYLIB".to_string(), 40)]);
    assert_eq!(lump_name("GetMapNumber.o"), "GETMAPNU");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_read_save() {
    let d = temp_dir("read");
    let zds = d.join("save01.zds");
    write_save(&zds, "MAP07", "maps.pk3", &[("lexicon", 6780), ("LEXGUI", 28260)]);
    let save = read_save(&zds).unwrap();
    assert_eq!((save.software.as_str(), save.game_wad.as_str(), save.map_wad.as_str()), ("UZDoom 5.0.4", "DOOM2.WAD", "maps.pk3"));
    assert_eq!(save.current_map, "MAP07");
    assert_eq!(save.modules, [module("LEXICON", 6780), module("LEXGUI", 28260)]);
    std::fs::write(d.join("old.zds"), b"\x89PNG old format").unwrap();
    assert!(read_save(&d.join("old.zds")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_inspect_matches_modules_by_name_and_size() {
    let d = temp_dir("inspect");
    let (maps, core, core_old, other, extra) =
        (d.join("maps.pk3"), d.join("core.pk3"), d.join("core-v1.pk3"), d.join("other.pk3"), d.join("flashlight.pk3"));
    write_zip(&maps, &[("maps/MAP07.wad", b"x", false)]);
    pk3(&core, &[("Lib1.o", 116), ("Lib2.o", 216)]); // the save's version (+16)
    pk3(&core_old, &[("Lib1.o", 116)]); // also has Lib1, but fewer of the save's modules
    pk3(&other, &[("Lib3.o", 999)]); // another version of Lib3
    pk3(&extra, &[("Flash.o", 50)]);
    let config = config_with(&[(&core_old, false), (&maps, true), (&core, true), (&other, true), (&extra, true)]);
    let save = SaveGame {
        map_wad: "MAPS.PK3".into(),
        modules: vec![module("LIB1", 100), module("LIB2", 200), module("LIB3", 300), module("LIB4", 10)],
        ..Default::default()
    };
    let report = inspect(save, &config, &[]);
    assert_eq!(report.modules[0].1, ModuleMatch::Found(vec![core.clone(), core_old.clone()]), "the most covering first");
    assert_eq!(report.modules[1].1, ModuleMatch::Found(vec![core.clone()]));
    assert_eq!(report.modules[2].1, ModuleMatch::OtherVersion(vec![(other.clone(), 999)]));
    assert_eq!(report.modules[3].1, ModuleMatch::Missing);
    assert_eq!(report.needed, [maps.clone(), core.clone()], "the Map WAD first, then the module files");
    assert_eq!(report.map_wad, Some(maps));
    assert_eq!(report.extra, [(extra, vec!["FLASH".to_string()])], "enabled, with a module the save lacks");
    assert_eq!(report.unresolved(), [module("LIB3", 300), module("LIB4", 10)]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_search_finds_other_versions_near_the_scan_paths() {
    let d = temp_dir("search");
    let current = d.join("mods/current");
    let old = d.join("mods/old");
    std::fs::create_dir_all(&current).unwrap();
    std::fs::create_dir_all(&old).unwrap();
    pk3(&current.join("core.pk3"), &[("Lib1.o", 50)]);
    pk3(&old.join("core-v1.pk3"), &[("Lib1.o", 116)]);
    pk3(&old.join("unrelated.pk3"), &[("Other.o", 116)]);

    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&current));
    assert_eq!(search_roots(&config), [d.join("mods")], "the folder the scan path is in");

    let skip: BTreeSet<PathBuf> = config.addons.values().map(|a| PathBuf::from(&a.path)).collect();
    let wanted = [module("LIB1", 100)];
    let found = search_libraries(&search_roots(&config), &wanted, &[], &skip, &AtomicBool::new(false), &mut |_, _| {});
    assert_eq!(found, [old.join("core-v1.pk3")]);
    let none = search_libraries(&search_roots(&config), &wanted, &[], &skip, &AtomicBool::new(true), &mut |_, _| {});
    assert!(none.is_empty(), "cancelled");

    let save = SaveGame { modules: wanted.to_vec(), game_wad: "doom2.wad".into(), path: d.join("s.zds"), ..Default::default() };
    let report = inspect(save, &config, &found);
    assert_eq!(report.needed, [old.join("core-v1.pk3")]);
    let iwads = [PathBuf::from("/w/plutonia.wad"), PathBuf::from("/w/DOOM2.WAD")];
    let imported = to_imported(&report, &iwads);
    assert_eq!(imported.files, [old.join("core-v1.pk3")]);
    assert_eq!(imported.iwad.as_deref(), Some("/w/DOOM2.WAD"), "the save's IWAD, by file name");
    assert_eq!(imported.source, "savegame s.zds");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_search_roots_stay_off_drive_roots_and_home() {
    let mut config = Config::default();
    for folder in ["/run/media/u/DRIVE/doom", "/run/media/u/DRIVE/doom/sub", "/mnt/x"] {
        config.folders.insert(folder.into(), uzdoom_loader::config::FolderInfo { expanded: true, selected: false });
    }
    assert_eq!(search_roots(&config), [PathBuf::from("/mnt/x"), PathBuf::from("/run/media/u/DRIVE/doom")]);
}

#[test]
fn test_search_finds_the_map_wad_by_name() {
    let d = temp_dir("mapwad");
    std::fs::create_dir_all(d.join("mods/current")).unwrap();
    std::fs::create_dir_all(d.join("mods/maps")).unwrap();
    write_wad(&d.join("mods/maps/UTAKATA.wad"), &[("MAP01", 10)]);
    let mut config = Config::default();
    config.add_folders(&[d.join("mods/current")]);
    let save = SaveGame { map_wad: "utakata.wad".into(), game_wad: "DOOM2.WAD".into(), ..Default::default() };
    let report = inspect(save.clone(), &config, &[]);
    assert!(report.map_wad_missing());
    let names = vec![save.map_wad.clone()];
    let found = search_libraries(&search_roots(&config), &[], &names, &BTreeSet::new(), &AtomicBool::new(false), &mut |_, _| {});
    assert_eq!(found, [d.join("mods/maps/UTAKATA.wad")]);
    let report = inspect(save, &config, &found);
    assert_eq!(report.needed, [d.join("mods/maps/UTAKATA.wad")]);

    let in_iwad = SaveGame { map_wad: "DOOM2.WAD".into(), game_wad: "doom2.wad".into(), ..Default::default() };
    let report = inspect(in_iwad, &config, &[]);
    assert!(report.map_in_iwad() && !report.map_wad_missing(), "a map from the IWAD isn't searched for");
    let _ = std::fs::remove_dir_all(&d);
}
