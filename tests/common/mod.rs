//! Test helpers shared by several test files: writing small zip (pk3, savegame) and WAD files.
#![allow(dead_code)]

use std::path::Path;

/// A zip with `files` (name, contents, deflate?). CRCs are left 0: nothing here checks them.
pub fn write_zip(path: &Path, files: &[(&str, &[u8], bool)]) {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data, deflate) in files {
        let stored = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
        let method: u16 = if *deflate { 8 } else { 0 };
        let offset = out.len() as u32;
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0, 0, 0]);
        out.extend(method.to_le_bytes());
        out.extend([0; 8]); // time, date, crc
        out.extend((stored.len() as u32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(&stored);

        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20, 0, 20, 0, 0, 0]);
        central.extend(method.to_le_bytes());
        central.extend([0; 8]);
        central.extend((stored.len() as u32).to_le_bytes());
        central.extend((data.len() as u32).to_le_bytes());
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0; 12]); // extra, comment, disk, attributes
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let dir_offset = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(dir_offset.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    std::fs::write(path, out).unwrap();
}

/// Set a file's last write (Unix time).
pub fn set_mtime(path: &Path, secs: u64) {
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

/// A PWAD with `lumps` (name, size: zero bytes); names starting with `acs:` go between A_START and A_END.
pub fn write_wad(path: &Path, lumps: &[(&str, usize)]) {
    let mut data: Vec<u8> = Vec::new();
    let mut dir: Vec<(u32, u32, String)> = Vec::new();
    let acs: Vec<_> = lumps.iter().filter(|(n, _)| n.starts_with("acs:")).collect();
    let mut add = |name: &str, size: usize, data: &mut Vec<u8>| {
        dir.push((12 + data.len() as u32, size as u32, name.to_string()));
        data.extend(std::iter::repeat_n(0u8, size));
    };
    for (name, size) in lumps.iter().filter(|(n, _)| !n.starts_with("acs:")) {
        add(name, *size, &mut data);
    }
    if !acs.is_empty() {
        add("A_START", 0, &mut data);
        for (name, size) in acs {
            add(&name[4..], *size, &mut data);
        }
        add("A_END", 0, &mut data);
    }
    let mut out = b"PWAD".to_vec();
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend((12 + data.len() as u32).to_le_bytes());
    out.extend(&data);
    for (pos, size, name) in dir {
        out.extend(pos.to_le_bytes());
        out.extend(size.to_le_bytes());
        let mut n = [0u8; 8];
        n[..name.len().min(8)].copy_from_slice(&name.as_bytes()[..name.len().min(8)]);
        out.extend(n);
    }
    std::fs::write(path, out).unwrap();
}

/// A savegame (`.zds`) with this info and these ACS modules (name, size) on `map`.
pub fn write_save(path: &Path, map: &str, map_wad: &str, modules: &[(&str, u64)]) {
    write_save_with(path, map, map_wad, modules, &[]);
}

/// `write_save` with objects of these classes on the map.
pub fn write_save_with(path: &Path, map: &str, map_wad: &str, modules: &[(&str, u64)], classes: &[&str]) {
    write_named_save(path, ("test", "Test"), map, map_wad, modules, classes);
}

/// `write_save_with` with this name (typed in the game) and level name; both as in a JSON string.
pub fn write_named_save(
    path: &Path,
    (title, level): (&str, &str),
    map: &str,
    map_wad: &str,
    modules: &[(&str, u64)],
    classes: &[&str],
) {
    let info = format!(
        r#"{{"Software":"UZDoom 5.0.4","Title":"{}","Current Map":"{}","Game WAD":"DOOM2.WAD","Map WAD":"{}","Creation Time":"2026-12-20 23:10:00","Comment":"{} - {}\nTime: 00:01:00"}}"#,
        title, map, map_wad, map, level
    );
    let modules: Vec<String> =
        modules.iter().map(|(n, s)| format!(r#"{{"modname":"{}","modsize":{},"variables":[]}}"#, n, s)).collect();
    let objects: Vec<String> = classes.iter().map(|c| format!(r#"{{"classtype":"{}","health":10}}"#, c)).collect();
    let level = format!(r#"{{"acsmodules":[{}],"objects":[{}]}}"#, modules.join(","), objects.join(","));
    let map_json = format!("{}.map.json", map.to_lowercase());
    write_zip(
        path,
        &[("savepic.png", b"png", false), ("info.json", info.as_bytes(), true), (&map_json, level.as_bytes(), true)],
    );
}
