//! Savegame inspector: zip/WAD reading, ACS libraries in addons, matching a save's modules.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::{write_save, write_save_with, write_wad, write_zip};
use uzdoom_loader::config::{AddonInfo, Config};
use uzdoom_loader::history::Launch;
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

/// A pk3 with ACS libraries in `acs/`, a LOADACS lump and ZScript code.
fn scripts(path: &Path, libs: &[(&str, usize)], loadacs: &str, zscript: &str) {
    let bodies: Vec<(String, Vec<u8>)> = libs.iter().map(|(n, s)| (format!("acs/{}", n), vec![0; *s])).collect();
    let mut files: Vec<(&str, &[u8], bool)> = bodies.iter().map(|(n, b)| (n.as_str(), b.as_slice(), true)).collect();
    files.push(("LOADACS.txt", loadacs.as_bytes(), false));
    files.push(("zscript/all.zs", zscript.as_bytes(), true));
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
    scripts(&extra, &[("Flash.o", 50), ("Unused.o", 50)], "flash // always\n", "");
    let unloaded = d.join("unloaded.pk3"); // has a library nothing loads
    pk3(&unloaded, &[("Idle.o", 50)]);
    let config = config_with(&[
        (&core_old, false),
        (&maps, true),
        (&core, true),
        (&other, true),
        (&extra, true),
        (&unloaded, true),
    ]);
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

#[test]
fn test_script_classes() {
    let code = "version \"4.10\"\n// class Commented : Actor {}\n/* class Blocked\n : Actor {} */\n\
        class BigGun : Weapon replaces Pistol {\n  class<Actor> type; Default { +FLAG } }\n\
        extend class Zombie { }\nstruct Foo { } class Second\n: Actor { void class_x() { return; } }\n\
        ACTOR \"OldImp\" : DoomImp 3001 { }\nmixin class Mixed { }";
    assert_eq!(script_classes(code), ["biggun", "second", "oldimp"]);
    assert!(script_classes("class").is_empty());
    assert!(script_classes("/* open").is_empty());
}

#[test]
fn test_addon_classes_and_loadacs_from_pk3_and_wad() {
    let d = temp_dir("classes");
    scripts(&d.join("mod.pk3"), &[("Lib1.o", 10)], "Lib1 // comment\n\"MyLongLibrary\"", "class Foo : Actor {}");
    assert_eq!(addon_classes(&d.join("mod.pk3")).unwrap(), BTreeSet::from(["foo".to_string()]));
    assert_eq!(autoloaded_modules(&d.join("mod.pk3")).unwrap(), ["LIB1", "MYLONGLI"]);
    write_wad(&d.join("a.wad"), &[("DECORATE", 40), ("LOADACS", 0)]);
    // write_wad fills lumps with zeros: put code over the DECORATE lump, which starts after the header.
    let mut wad = std::fs::read(d.join("a.wad")).unwrap();
    wad[12..12 + 24].copy_from_slice(b"actor Barrel2 : Barrel {");
    std::fs::write(d.join("a.wad"), wad).unwrap();
    assert_eq!(addon_classes(&d.join("a.wad")).unwrap(), BTreeSet::from(["barrel2".to_string()]));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_scripts_are_read_again_only_when_the_file_changed() {
    let d = temp_dir("remembered");
    let (a, b, gone) = (d.join("a.pk3"), d.join("b.pk3"), d.join("gone.pk3"));
    scripts(&a, &[("Lib1.o", 10)], "Lib1", "class Foo : Actor {}");
    scripts(&b, &[], "", "class Bar : Actor {}");
    assert_eq!(unread_scripts([b.clone(), a.clone(), gone.clone(), a.clone()]), [a.clone(), b.clone()]);
    let done = Default::default();
    read_scripts(&[a.clone(), b.clone()], &done);
    assert_eq!(done.into_inner(), 2);
    assert!(unread_scripts([a.clone(), b.clone()]).is_empty());
    let read = addon_scripts(&a);
    assert_eq!(read.libraries, Ok(vec![("LIB1".to_string(), 10)]));
    assert_eq!((read.autoloaded.clone(), read.classes.len()), (vec!["LIB1".to_string()], 1));
    assert!(std::sync::Arc::ptr_eq(&read, &addon_scripts(&a)));

    scripts(&a, &[("Lib1.o", 11)], "Lib1", "class Foo : Actor {}\nclass Foo2 : Actor {}");
    assert_eq!(unread_scripts([a.clone(), b]), std::slice::from_ref(&a));
    assert_eq!(addon_scripts(&a).classes.len(), 2);
    assert!(addon_scripts(&gone).libraries.is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_inspect_needs_addons_with_the_saves_classes() {
    let d = temp_dir("needs-classes");
    let (guns, core, guns_old, hud, clash) =
        (d.join("guns.pk3"), d.join("core.pk3"), d.join("guns-old.pk3"), d.join("hud.pk3"), d.join("clash.pk3"));
    scripts(&guns, &[], "", "class BigGun : Weapon {}\nclass Shell2 : Ammo {}");
    scripts(&core, &[("Lib1.o", 116)], "Lib1", "class CoreThing : Actor {}");
    scripts(&guns_old, &[], "", "class BigGun : Weapon {}");
    scripts(&hud, &[], "", "class MyHud : BaseStatusBar {}");
    // Has the classes too, but always loads a module the save doesn't have: it can't have been loaded.
    scripts(&clash, &[("Clash.o", 50)], "Clash", "class BigGun : Weapon {}\nclass Shell2 : Ammo {}\nclass X : Actor {}");
    let config = config_with(&[(&clash, true), (&guns, false), (&core, true), (&guns_old, true), (&hud, true)]);
    write_save_with(&d.join("s.zds"), "MAP01", "DOOM2.WAD", &[("LIB1", 100)], &["DoomPlayer", "BigGun", "Shell2", "CoreThing"]);
    let save = read_save(&d.join("s.zds")).unwrap();
    assert!(save.classes.contains("biggun") && save.classes.contains("doomplayer"));
    let report = inspect(save, &config, &[]);
    assert_eq!(report.needed, [guns.clone(), core.clone()], "in the load order");
    assert_eq!(report.classes, [(guns, vec!["biggun".to_string(), "shell2".to_string()])]);
    assert_eq!(report.extra, [(clash, vec!["CLASH".to_string()])]);
    assert!(report.complete());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_load_problems_name_what_differs_from_the_saves_launch() {
    let d = temp_dir("problems");
    let file = |n: &str| d.join(n);
    scripts(&file("lex-1.0.pk3"), &[("Lex.o", 116)], "Lex", "class LexThing : Actor {}");
    scripts(&file("lex-1.1.pk3"), &[("Lex.o", 130)], "Lex", "class LexThing : Actor {}");
    scripts(&file("core.pk3"), &[("Core.o", 66)], "Core", "");
    scripts(&file("guns.pk3"), &[], "", "class BigGun : Weapon {}");
    scripts(&file("sounds.pk3"), &[], "", "");
    scripts(&file("flash.pk3"), &[("Flash.o", 66)], "Flash", "");
    write_zip(&file("maps.pk3"), &[("maps/MAP07.wad", b"x", false)]);
    write_save_with(&file("s.zds"), "MAP07", "maps.pk3", &[("LEX", 100), ("CORE", 50)], &["LexThing", "BigGun", "Zombieman"]);
    let save = read_save(&file("s.zds")).unwrap();
    let paths = |names: &[&str]| names.iter().map(|n| file(n)).collect::<Vec<_>>();
    let made = ["maps.pk3", "lex-1.0.pk3", "core.pk3", "guns.pk3", "sounds.pk3"];
    let launch = Launch { addons: paths(&made).iter().map(|p| p.to_string_lossy().into_owned()).collect(), ..Default::default() };
    let problems = |names: &[&str]| load_problems(&save, &paths(names), Some(&launch), &[]);

    assert!(problems(&made).is_empty());
    assert!(problems(&["maps.pk3", "lex-1.0.pk3", "core.pk3", "guns.pk3"]).is_empty(), "sounds don't matter");
    assert!(problems(&["guns.pk3", "maps.pk3", "lex-1.0.pk3", "core.pk3"]).is_empty(), "no ACS: any order");
    assert_eq!(problems(&["maps.pk3", "lex-1.1.pk3", "core.pk3", "guns.pk3"]), ["lex-1.1.pk3 is enabled instead of lex-1.0.pk3"]);
    assert_eq!(problems(&["maps.pk3", "lex-1.0.pk3", "core.pk3"]), ["guns.pk3 isn't enabled"]);
    assert_eq!(problems(&["maps.pk3", "lex-1.0.pk3", "guns.pk3"]), ["core.pk3 isn't enabled"]);
    assert_eq!(problems(&["lex-1.0.pk3", "core.pk3", "guns.pk3"]), ["maps.pk3 isn't enabled"]);
    assert_eq!(problems(&["maps.pk3", "lex-1.0.pk3", "core.pk3", "guns.pk3", "flash.pk3"]), ["flash.pk3 wasn't loaded"]);
    assert_eq!(problems(&["maps.pk3", "core.pk3", "lex-1.0.pk3", "guns.pk3"]), ["the addons load in another order"]);

    // Without a recorded launch, the disabled addons tell what is missing.
    let others = paths(&["lex-1.0.pk3", "guns.pk3", "sounds.pk3"]);
    let enabled = paths(&["maps.pk3", "lex-1.1.pk3", "core.pk3"]);
    assert_eq!(load_problems(&save, &enabled, None, &others), ["guns.pk3 isn't enabled", "lex-1.1.pk3 is enabled instead of lex-1.0.pk3"]);
    assert_eq!(
        load_problems(&save, &enabled, None, &[]),
        ["lex-1.1.pk3 is another version than the save's"],
        "nothing known has the save's version"
    );

    // Nothing has the save's scripts: one line, not one per module.
    let unknown = load_problems(&save, &paths(&["maps.pk3", "guns.pk3"]), None, &[]);
    assert_eq!(unknown, ["it needs an addon you don't have, with the scripts LEX, CORE"]);

    // The launch's file is gone: another addon with the same script is named, else the file.
    std::fs::rename(file("core.pk3"), file("core-copy.pk3")).unwrap();
    let others = paths(&["core-copy.pk3", "sounds.pk3"]);
    let enabled = paths(&["maps.pk3", "lex-1.0.pk3", "guns.pk3"]);
    assert_eq!(load_problems(&save, &enabled, Some(&launch), &others), ["core-copy.pk3 isn't enabled"]);
    assert_eq!(load_problems(&save, &enabled, Some(&launch), &[]), ["core.pk3: file not found"]);
    std::fs::rename(file("core-copy.pk3"), file("core.pk3")).unwrap();

    // Enabled addons whose files are gone (an unmounted drive) are named as such.
    for f in ["maps.pk3", "lex-1.0.pk3"] {
        std::fs::remove_file(file(f)).unwrap();
    }
    assert_eq!(problems(&made), ["maps.pk3: file not found", "lex-1.0.pk3: file not found"]);
    let _ = std::fs::remove_file(file("sounds.pk3"));
    assert_eq!(
        problems(&["core.pk3", "guns.pk3", "sounds.pk3"]),
        ["sounds.pk3: file not found", "maps.pk3: file not found", "lex-1.0.pk3: file not found"]
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn test_an_unreadable_addon_is_read_again() {
    use std::os::unix::fs::PermissionsExt;
    let d = temp_dir("retry");
    let file = d.join("a.pk3");
    scripts(&file, &[("Core.o", 66)], "Core", "");
    let allow = |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    if std::fs::read(&file).is_err() { // root can read everything
        assert!(addon_scripts(&file).libraries.is_err());
    }
    allow(0o644);
    assert!(addon_scripts(&file).libraries.is_ok());
    assert!(unread_scripts([file.clone()]).is_empty(), "remembered now");
    let _ = std::fs::remove_dir_all(&d);
}
