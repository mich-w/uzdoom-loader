//! What is inside an addon: its maps (its ACS libraries and classes are read in `savegame`).

use std::collections::BTreeSet;
use std::io::Cursor;
use std::path::Path;

use crate::savegame::{self, WadLump};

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
