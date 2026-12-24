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
