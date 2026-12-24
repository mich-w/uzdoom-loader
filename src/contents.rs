//! What is inside an addon: its maps (its ACS libraries and classes are read in `savegame`), and which
//! enabled addons get in each other's way: two that have the same map, or two versions of the same mod.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use crate::savegame::{self, WadLump};
use crate::utils::plural_s;

/// Lumps that follow a map's name lump: classic maps, then UDMF.
const MAP_DATA_LUMPS: [&str; 2] = ["THINGS", "TEXTMAP"];

/// Larger WADs inside a pk3 aren't unpacked to look for maps.
const MAX_NESTED_WAD_SIZE: u64 = 256 * 1024 * 1024;

fn wad_maps(lumps: &[WadLump]) -> Vec<String> {
    lumps
        .windows(2)
        .filter(|pair| MAP_DATA_LUMPS.contains(&pair[1].name.as_str()))
        .map(|pair| pair[0].name.clone())
        .collect()
}

/// The maps of an addon, sorted: a WAD's map lumps, or a pk3's `maps/` files and the maps of the WADs
/// at its top level (the engine loads those too).
pub fn addon_maps(path: &Path) -> std::io::Result<Vec<String>> {
    let mut maps = BTreeSet::new();
    if savegame::is_wad(path)? {
        maps.extend(wad_maps(&savegame::wad_lumps(path)?));
        return Ok(maps.into_iter().collect());
    }
    for entry in savegame::zip_entries(path)? {
        let name = entry.name.to_ascii_uppercase();
        let (dir, file) = name.rsplit_once('/').unwrap_or(("", &name));
        let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        if dir.split('/').next_back() == Some("MAPS") && (ext == "WAD" || ext == "MAP") {
            maps.insert(stem.to_string());
        } else if dir.is_empty() && ext == "WAD" && entry.size <= MAX_NESTED_WAD_SIZE {
            if let Ok(lumps) = savegame::zip_read(path, &entry).and_then(|d| savegame::read_wad_lumps(&mut Cursor::new(d))) {
                maps.extend(wad_maps(&lumps));
            }
        }
    }
    Ok(maps.into_iter().collect())
}

/// A file name (without extension) split into the mod's name and its version: `lexicon-core-v1.1` →
/// (`lexiconcore`, `1.1`). A version has a `v` or a dot, so numbers like `map01` or `vol2` aren't one.
pub fn mod_version(stem: &str) -> (String, Option<String>) {
    let chars: Vec<char> = stem.to_lowercase().chars().collect();
    let mut name = String::new();
    let mut version = None;
    let mut i = 0;
    while i < chars.len() {
        let at_start = i == 0 || !chars[i - 1].is_alphanumeric();
        if version.is_none() && at_start {
            if let Some((end, found)) = version_at(&chars, i) {
                version = Some(found);
                i = end;
                continue;
            }
        }
        if chars[i].is_alphanumeric() {
            name.push(chars[i]);
        }
        i += 1;
    }
    (name, version)
}

/// The version starting at `start` (`v1`, `1.0`, `v1_2b`, ...) and where it ends.
fn version_at(chars: &[char], start: usize) -> Option<(usize, String)> {
    let marked = chars[start] == 'v';
    let mut i = start + usize::from(marked);
    let mut version = String::new();
    let mut groups = 0;
    loop {
        let digits: String = chars[i..].iter().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        i += digits.len();
        version.push_str(&digits);
        groups += 1;
        let separator = chars.get(i).is_some_and(|c| *c == '.' || (marked && *c == '_'));
        if !separator || !chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            break;
        }
        version.push('.');
        i += 1;
    }
    if let Some(letter) = chars.get(i).filter(|c| c.is_ascii_alphabetic()) {
        version.push(*letter);
        i += 1;
    }
    let ends = chars.get(i).is_none_or(|c| !c.is_alphanumeric());
    (ends && (marked || groups > 1)).then_some((i, version))
}

/// What to say about each addon of `enabled` (key, file, its maps; in load order) that clashes with
/// another one, by key.
pub fn conflicts(enabled: &[(String, PathBuf, Vec<String>)]) -> BTreeMap<String, Vec<String>> {
    let file = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let identity = |p: &Path| {
        let (name, version) = mod_version(&p.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default());
        (name, version, p.extension().map(|e| e.to_ascii_lowercase()))
    };
    let mut notes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, (key, path, maps)) in enabled.iter().enumerate() {
        for (later_key, later, later_maps) in &enabled[i + 1..] {
            let (a, b) = (identity(path), identity(later));
            if !a.0.is_empty() && (&a.0, &a.2) == (&b.0, &b.2) && (a.1.is_some() || b.1.is_some()) {
                let what = if a.1 == b.1 { "the same mod" } else { "another version" };
                notes.entry(key.clone()).or_default().push(format!("{} is enabled too: {}", what, file(later)));
                notes.entry(later_key.clone()).or_default().push(format!("{} is enabled too: {}", what, file(path)));
            }
            let shared: Vec<&String> = maps.iter().filter(|m| later_maps.contains(m)).collect();
            let named = match shared.as_slice() {
                [] => continue,
                [one] => one.to_string(),
                [one, two] => format!("{} and {}", one, two),
                many => format!("{} map{}", many.len(), plural_s(many.len())),
            };
            notes.entry(key.clone()).or_default().push(format!("{} replaced by {}", named, file(later)));
            notes.entry(later_key.clone()).or_default().push(format!("replaces {} of {}", named, file(path)));
        }
    }
    notes
}

/// Whether a `.zip` is a mod for the engine rather than any archive: it has a lump or folder that mods
/// have at its top level.
pub fn is_mod_zip(path: &Path) -> bool {
    const FOLDERS: [&str; 8] = ["maps", "sprites", "actors", "zscript", "flats", "patches", "acs", "filter"];
    const LUMPS: [&str; 8] =
        ["ZSCRIPT", "DECORATE", "MAPINFO", "ZMAPINFO", "GAMEINFO", "SNDINFO", "LOADACS", "GLDEFS"];
    let mut magic = [0; 4];
    let zip = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && magic.starts_with(b"PK");
    zip && savegame::zip_entries(path).is_ok_and(|entries| {
        entries.iter().any(|e| match e.name.split_once('/') {
            Some((folder, _)) => FOLDERS.contains(&folder.to_ascii_lowercase().as_str()),
            None => LUMPS.contains(&savegame::lump_name(&e.name).as_str()),
        })
    })
}
