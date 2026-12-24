//! What is inside addons: maps.

mod common;

use std::path::PathBuf;

use common::{write_wad, write_zip};
use uzdoom_loader::contents::*;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-contents-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn test_addon_maps_of_wads_and_pk3s() {
    let d = temp_dir("maps");
    let wad = d.join("a.wad");
    write_wad(&wad, &[("MAP02", 0), ("THINGS", 10), ("LINEDEFS", 14), ("CREDIT", 4), ("E1M1", 0), ("TEXTMAP", 9), ("ENDMAP", 0)]);
    assert_eq!(addon_maps(&wad).unwrap(), ["E1M1", "MAP02"]);
    let inner = std::fs::read(&wad).unwrap();
    let pk3 = d.join("b.pk3");
    write_zip(
        &pk3,
        &[("maps/map07.wad", b"x", false), ("Mod/maps/LongMapName.wad", b"x", true), ("more.wad", &inner, true), ("maps/notes.txt", b"", false)],
    );
    assert_eq!(addon_maps(&pk3).unwrap(), ["E1M1", "LONGMAPNAME", "MAP02", "MAP07"]);
    std::fs::write(d.join("bad.pk3"), b"not a zip at all, really").unwrap();
    assert!(addon_maps(&d.join("bad.pk3")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_mod_version() {
    let split = |s: &str| {
        let (name, version) = mod_version(s);
        (name, version.unwrap_or_default())
    };
    for (stem, name, version) in [
        ("lexicon-core-v1.1", "lexiconcore", "1.1"),
        ("Lexicon_Core_1.0", "lexiconcore", "1.0"),
        ("DoomBlade_v1_2b", "doomblade", "1.2b"),
        ("PB_3.0.4-final", "pbfinal", "3.0.4"),
        ("mod v2", "mod", "2"),
        ("speedmaps-vol1", "speedmapsvol1", ""),
        ("map01", "map01", ""),
        ("doom2_01", "doom201", ""),
        ("1.0", "", "1.0"),
        ("vanilla", "vanilla", ""),
    ] {
        assert_eq!(split(stem), (name.to_string(), version.to_string()), "{}", stem);
    }
}

#[test]
fn test_conflicts_same_maps_and_versions() {
    let addon = |file: &str, maps: &[&str]| {
        (file.to_string(), PathBuf::from("/mods").join(file), maps.iter().map(|m| m.to_string()).collect::<Vec<_>>())
    };
    let notes = conflicts(&[
        addon("a.wad", &["MAP01", "MAP02", "MAP03"]),
        addon("b.wad", &["MAP02"]),
        addon("c.wad", &["MAP01", "MAP02", "MAP03", "MAP04"]),
        addon("lex-1.0.pk3", &[]),
        addon("lex-v1.1.pk3", &[]),
        addon("lex-1.1.wad", &[]), // another kind of file: goes with the pk3
        addon("alone.pk3", &["MAP09"]),
    ]);
    assert_eq!(notes["a.wad"], ["MAP02 replaced by b.wad", "3 maps replaced by c.wad"]);
    assert_eq!(notes["b.wad"], ["replaces MAP02 of a.wad", "MAP02 replaced by c.wad"]);
    assert_eq!(notes["lex-1.0.pk3"], ["another version is enabled too: lex-v1.1.pk3"]);
    assert_eq!(notes["lex-v1.1.pk3"], ["another version is enabled too: lex-1.0.pk3"]);
    assert!(!notes.contains_key("lex-1.1.wad") && !notes.contains_key("alone.pk3"), "{:?}", notes);
}

#[test]
fn test_scans_take_mod_zips_and_patches_but_not_any_archive() {
    let d = temp_dir("types");
    write_zip(&d.join("mod.zip"), &[("ZSCRIPT.txt", b"class A : Actor {}", true)]);
    write_zip(&d.join("sprites.ZIP"), &[("sprites/a.png", b"x", false)]);
    write_zip(&d.join("download.zip"), &[("mymod/mymod.pk3", b"x", false), ("readme.txt", b"x", false)]);
    for file in ["patch.deh", "patch.bex", "mod.pk7", "notes.txt"] {
        std::fs::write(d.join(file), b"Patch File for DeHackEd v3.0").unwrap();
    }
    let mut config = uzdoom_loader::config::Config::default();
    config.add_folders(std::slice::from_ref(&d));
    let names: Vec<String> = config.addon_order.iter().map(|k| config.addon_label(k)).collect();
    assert_eq!(names, ["mod.pk7", "mod.zip", "patch.bex", "patch.deh", "sprites.ZIP"]);
    // Any zip can still be added by hand.
    config.add_files(&[d.join("download.zip")]).unwrap();
    assert_eq!(config.addons.len(), 6);
    let _ = std::fs::remove_dir_all(&d);
}
