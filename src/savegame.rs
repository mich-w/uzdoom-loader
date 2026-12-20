//! Savegame inspector. A GZDoom/UZDoom savegame (`.zds`) is a zip: `info.json` (engine, IWAD, map,
//! time) and `<map>.map.json`, whose `acsmodules` list every ACS module that was loaded, in order, with
//! its name and size. The engine refuses the save unless the same modules load in the same order, so
//! matching them against the ACS libraries inside the addons tells which addons (and which versions)
//! the save needs.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::config::Config;

/// Largest file inside a savegame that is decompressed (map json of a big map is a few MB).
const MAX_ENTRY_SIZE: usize = 256 * 1024 * 1024;

/// A savegame's module size is its library file's size minus this header (the same for every
/// module checked against real saves and addons).
pub const ACS_SIZE_OFFSET: u64 = 16;

/// Source files kept next to compiled ACS in addons; they aren't modules.
const ACS_SOURCE_EXTENSIONS: [&str; 6] = ["acs", "c", "txt", "h", "bcs", "md"];

// ---- Zip ----------------------------------------------------------------------------------------

/// One file in a zip archive (central directory entry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    pub name: String,
    /// 0 = stored, 8 = deflate.
    pub method: u16,
    pub compressed_size: u64,
    pub size: u64,
    header_offset: u64,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn bad(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_string())
}

/// The files in the zip at `path` (pk3 or savegame), from its central directory.
pub fn zip_entries(path: &Path) -> std::io::Result<Vec<ZipEntry>> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    // End of central directory: 22 bytes, plus a comment of up to 64 KiB.
    let tail_len = len.min(22 + 65535);
    file.seek(SeekFrom::Start(len - tail_len))?;
    let mut tail = vec![0; tail_len as usize];
    file.read_exact(&mut tail)?;
    let eocd = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(|| bad("not a zip file"))?;
    let count = u16_at(&tail, eocd + 10) as usize;
    let dir_size = u32_at(&tail, eocd + 12) as u64;
    let dir_offset = u32_at(&tail, eocd + 16) as u64;
    if dir_offset == u32::MAX as u64 || dir_offset + dir_size > len {
        return Err(bad("zip64 or damaged zip"));
    }
    file.seek(SeekFrom::Start(dir_offset))?;
    let mut dir = vec![0; dir_size as usize];
    file.read_exact(&mut dir)?;

    let mut entries = Vec::with_capacity(count);
    let mut i = 0;
    while i + 46 <= dir.len() && u32_at(&dir, i) == 0x0201_4b50 {
        let name_len = u16_at(&dir, i + 28) as usize;
        let extra_len = u16_at(&dir, i + 30) as usize;
        let comment_len = u16_at(&dir, i + 32) as usize;
        let name_end = (i + 46 + name_len).min(dir.len());
        entries.push(ZipEntry {
            name: String::from_utf8_lossy(&dir[i + 46..name_end]).into_owned(),
            method: u16_at(&dir, i + 10),
            compressed_size: u32_at(&dir, i + 20) as u64,
            size: u32_at(&dir, i + 24) as u64,
            header_offset: u32_at(&dir, i + 42) as u64,
        });
        i += 46 + name_len + extra_len + comment_len;
    }
    Ok(entries)
}

/// The contents of `entry` of the zip at `path` (stored or deflated).
pub fn zip_read(path: &Path, entry: &ZipEntry) -> std::io::Result<Vec<u8>> {
    if entry.size as usize > MAX_ENTRY_SIZE {
        return Err(bad("file in the archive is too big"));
    }
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(entry.header_offset))?;
    let mut header = [0; 30];
    file.read_exact(&mut header)?;
    if u32_at(&header, 0) != 0x0403_4b50 {
        return Err(bad("damaged zip (local header)"));
    }
    let skip = u16_at(&header, 26) as i64 + u16_at(&header, 28) as i64;
    file.seek(SeekFrom::Current(skip))?;
    let mut data = vec![0; entry.compressed_size as usize];
    file.read_exact(&mut data)?;
    match entry.method {
        0 => Ok(data),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&data, MAX_ENTRY_SIZE)
            .map_err(|e| bad(&format!("can't decompress {}: {:?}", entry.name, e.status))),
        m => Err(bad(&format!("unsupported compression method {}", m))),
    }
}

// ---- WAD ----------------------------------------------------------------------------------------

/// The lumps of a WAD: (name, size, inside the ACS namespace `A_START`..`A_END`).
pub fn wad_lumps(path: &Path) -> std::io::Result<Vec<(String, u64, bool)>> {
    let mut file = File::open(path)?;
    let mut header = [0; 12];
    file.read_exact(&mut header)?;
    if &header[..4] != b"PWAD" && &header[..4] != b"IWAD" {
        return Err(bad("not a WAD file"));
    }
    let count = u32_at(&header, 4) as u64;
    let offset = u32_at(&header, 8) as u64;
    if count > 1_000_000 {
        return Err(bad("damaged WAD"));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut dir = vec![0; (count * 16) as usize];
    file.read_exact(&mut dir)?;
    let mut in_acs = false;
    let mut lumps = Vec::new();
    for entry in dir.as_chunks::<16>().0 {
        let name: String = entry[8..16].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
        let name = name.to_ascii_uppercase();
        match name.as_str() {
            "A_START" => in_acs = true,
            "A_END" => in_acs = false,
            _ => lumps.push((name, u32_at(entry, 4) as u64, in_acs)),
        }
    }
    Ok(lumps)
}

// ---- Addons -------------------------------------------------------------------------------------

/// The 8-character lump name the engine gives a file: its stem, uppercased, cut to 8 characters.
pub fn lump_name(file_name: &str) -> String {
    let stem = file_name.split_once('.').map_or(file_name, |(stem, _)| stem);
    stem.chars().take(8).collect::<String>().to_ascii_uppercase()
}

/// The compiled ACS libraries in an addon, as (lump name, file size): `acs/` files of a pk3 (any
/// depth, e.g. under the folder a pk3 is packed in), or lumps between `A_START` and `A_END` of a WAD.
pub fn acs_libraries(path: &Path) -> std::io::Result<Vec<(String, u64)>> {
    // The content decides, like in the engine: some `.wad` files are zips and some `.pk3` are WADs.
    let mut magic = [0; 4];
    File::open(path)?.read_exact(&mut magic)?;
    if &magic == b"PWAD" || &magic == b"IWAD" {
        return Ok(wad_lumps(path)?.into_iter().filter(|(_, _, acs)| *acs).map(|(n, s, _)| (n, s)).collect());
    }
    Ok(zip_entries(path)?
        .into_iter()
        .filter_map(|e| {
            let (dir, file) = e.name.rsplit_once('/')?;
            let in_acs = dir.split('/').any(|d| d.eq_ignore_ascii_case("acs"));
            let ext = file.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
            (in_acs && !file.is_empty() && !ACS_SOURCE_EXTENSIONS.contains(&ext.as_str()))
                .then(|| (lump_name(file), e.size))
        })
        .collect())
}

// ---- Savegame -----------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcsModule {
    pub name: String,
    pub size: u64,
}

/// What a savegame says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveGame {
    pub path: PathBuf,
    pub title: String,
    pub comment: String,
    pub software: String,
    pub game_wad: String,
    pub map_wad: String,
    pub current_map: String,
    pub creation_time: String,
    /// ACS modules of the current map, in load order.
    pub modules: Vec<AcsModule>,
}

fn find_key<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    match value {
        serde_json::Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|v| find_key(v, key))),
        serde_json::Value::Array(items) => items.iter().find_map(|v| find_key(v, key)),
        _ => None,
    }
}

/// Read a savegame.
pub fn read_save(path: &Path) -> Result<SaveGame, String> {
    let entries = zip_entries(path).map_err(|e| format!("{}: {} (saves from GZDoom before 3.0 can't be read)", path.display(), e))?;
    let read_json = |entry: &ZipEntry| -> Result<serde_json::Value, String> {
        let bytes = zip_read(path, entry).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {}", entry.name, e))
    };
    let info = entries.iter().find(|e| e.name == "info.json").ok_or("no info.json: not a savegame")?;
    let info = read_json(info)?;
    let text = |key: &str| info.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let mut save = SaveGame {
        path: path.to_path_buf(),
        title: text("Title"),
        comment: text("Comment"),
        software: text("Software"),
        game_wad: text("Game WAD"),
        map_wad: text("Map WAD"),
        current_map: text("Current Map"),
        creation_time: text("Creation Time"),
        modules: Vec::new(),
    };
    let map_name = format!("{}.map.json", save.current_map.to_lowercase());
    let map = entries
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(&map_name))
        .or_else(|| entries.iter().find(|e| e.name.ends_with(".map.json")));
    if let Some(map) = map {
        let map = read_json(map)?;
        if let Some(serde_json::Value::Array(modules)) = find_key(&map, "acsmodules") {
            save.modules = modules
                .iter()
                .filter_map(|m| {
                    Some(AcsModule {
                        name: m.get("modname")?.as_str()?.to_ascii_uppercase(),
                        size: m.get("modsize")?.as_u64()?,
                    })
                })
                .collect();
        }
    }
    Ok(save)
}

// ---- Matching -----------------------------------------------------------------------------------

/// Where a module of the save is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleMatch {
    /// Files with this module at the same size: the version the save was made with (best first).
    Found(Vec<PathBuf>),
    /// Files with a module of that name but another size (another version), with that size.
    OtherVersion(Vec<(PathBuf, u64)>),
    Missing,
}

/// A savegame checked against the addons (and other files searched).
#[derive(Debug, Clone, Default)]
pub struct SaveReport {
    pub save: SaveGame,
    /// Each module of the save and where it is.
    pub modules: Vec<(AcsModule, ModuleMatch)>,
    /// Files that make up the save's modules, in the order they have to load; the Map WAD first when
    /// it has no modules of its own.
    pub needed: Vec<PathBuf>,
    /// The file named as the save's Map WAD.
    pub map_wad: Option<PathBuf>,
    /// Enabled addons that would add modules the save doesn't have: (file, module names).
    pub extra: Vec<(PathBuf, Vec<String>)>,
    /// Files that couldn't be read, with the reason.
    pub unreadable: Vec<String>,
}

impl SaveReport {
    /// Modules no file has at the right size.
    pub fn unresolved(&self) -> Vec<AcsModule> {
        self.modules.iter().filter(|(_, m)| !matches!(m, ModuleMatch::Found(_))).map(|(m, _)| m.clone()).collect()
    }

    /// The map comes from the IWAD (`Map WAD` is the `Game WAD`).
    pub fn map_in_iwad(&self) -> bool {
        self.save.map_wad.trim().eq_ignore_ascii_case(self.save.game_wad.trim())
    }

    /// The save's Map WAD (when it isn't the IWAD) is in none of the files checked.
    pub fn map_wad_missing(&self) -> bool {
        self.map_wad.is_none() && !self.save.map_wad.trim().is_empty() && !self.map_in_iwad()
    }
}

fn same_module(library_size: u64, module: &AcsModule) -> bool {
    library_size == module.size + ACS_SIZE_OFFSET || library_size == module.size
}

/// Check `save` against every addon of `config` whose file exists, then `more` files (not addons, e.g.
/// found by `search_libraries`).
pub fn inspect(save: SaveGame, config: &Config, more: &[PathBuf]) -> SaveReport {
    let mut report = SaveReport::default();
    // (file, enabled addon, position: addons in load order first)
    let mut candidates: Vec<(PathBuf, bool)> = config
        .addon_order
        .iter()
        .filter_map(|k| config.addons.get(k))
        .map(|a| (PathBuf::from(&a.path), a.enabled))
        .filter(|(p, _)| p.is_file())
        .collect();
    for path in more {
        if !candidates.iter().any(|(p, _)| p == path) {
            candidates.push((path.clone(), false));
        }
    }
    let mut libraries: Vec<Vec<(String, u64)>> = Vec::new();
    for (path, _) in &candidates {
        libraries.push(acs_libraries(path).unwrap_or_else(|e| {
            let name = path.file_name().map_or(path.to_string_lossy(), |n| n.to_string_lossy());
            report.unreadable.push(format!("{}: {}", name, e));
            Vec::new()
        }));
    }
    let has = |i: usize, module: &AcsModule| libraries[i].iter().any(|(n, s)| *n == module.name && same_module(*s, module));
    // Several files can have a module (versions of a mod often share an unchanged library): the one
    // with the most of the save's modules wins, then an enabled addon, then the first.
    let coverage: Vec<usize> = (0..candidates.len()).map(|i| save.modules.iter().filter(|m| has(i, m)).count()).collect();
    let rank = |i: &usize| (std::cmp::Reverse(coverage[*i]), !candidates[*i].1, *i);

    for module in &save.modules {
        let mut found: Vec<usize> = (0..candidates.len()).filter(|&i| has(i, module)).collect();
        found.sort_by_key(rank);
        let matched = if let Some(&best) = found.first() {
            if !report.needed.contains(&candidates[best].0) {
                report.needed.push(candidates[best].0.clone());
            }
            ModuleMatch::Found(found.iter().map(|&i| candidates[i].0.clone()).collect())
        } else {
            let other: Vec<(PathBuf, u64)> = (0..candidates.len())
                .filter_map(|i| libraries[i].iter().find(|(n, _)| *n == module.name).map(|(_, s)| (candidates[i].0.clone(), *s)))
                .collect();
            if other.is_empty() { ModuleMatch::Missing } else { ModuleMatch::OtherVersion(other) }
        };
        report.modules.push((module.clone(), matched));
    }

    let map_wad = save.map_wad.trim();
    let mut maps: Vec<usize> = (0..candidates.len())
        .filter(|&i| !map_wad.is_empty() && candidates[i].0.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(map_wad)))
        .collect();
    maps.sort_by_key(|i| (!report.needed.contains(&candidates[*i].0), rank(i)));
    report.map_wad = maps.first().map(|&i| candidates[i].0.clone());
    if let Some(map) = &report.map_wad {
        if !report.needed.contains(map) {
            report.needed.insert(0, map.clone());
        }
    }

    let names: BTreeSet<&str> = save.modules.iter().map(|m| m.name.as_str()).collect();
    for (i, (path, enabled)) in candidates.iter().enumerate() {
        if !enabled || report.needed.contains(path) {
            continue;
        }
        let extra: Vec<String> =
            libraries[i].iter().filter(|(n, _)| !names.contains(n.as_str())).map(|(n, _)| n.clone()).collect();
        if !extra.is_empty() {
            report.extra.push((path.clone(), extra));
        }
    }
    report.save = save;
    report
}

/// Progress of `search_libraries`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchEvent {
    /// Files checked so far, and the folder being searched.
    Progress(usize, PathBuf),
    /// Files with at least one of the wanted modules at its size.
    Done(Vec<PathBuf>),
}

/// Look through the WAD/pk3/zip files under `roots` (hidden and trash folders skipped, `skip` files
/// left out) for ones holding any of `wanted` at the save's size, or named one of `names` (the Map
/// WAD, any case); stops early when `cancel` is set.
pub fn search_libraries(
    roots: &[PathBuf],
    wanted: &[AcsModule],
    names: &[String],
    skip: &BTreeSet<PathBuf>,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(usize, &Path),
) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut checked = 0;
    for root in roots {
        for entry in crate::utils::walk_visible(walkdir::WalkDir::new(root).sort_by_file_name()) {
            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                return found;
            }
            let path = entry.path();
            if entry.file_type().is_dir() {
                progress(checked, path);
                continue;
            }
            let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if !["wad", "pk3", "zip", "ipk3"].contains(&ext.as_str()) || skip.contains(path) || found.iter().any(|f| f == path) {
                continue;
            }
            checked += 1;
            let name = entry.file_name().to_string_lossy();
            if names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                found.push(path.to_path_buf());
                continue;
            }
            if wanted.is_empty() {
                continue;
            }
            let Ok(libs) = acs_libraries(path) else { continue };
            if wanted.iter().any(|m| libs.iter().any(|(n, s)| *n == m.name && same_module(*s, m))) {
                found.push(path.to_path_buf());
            }
        }
    }
    found
}

/// Where to look for addon versions a save needs: the folder each scan path is in (other versions of
/// a mod usually sit next to it), or the scan path itself when that folder is `/`, a mount point's
/// parent or the home folder.
pub fn search_roots(config: &Config) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut roots: Vec<PathBuf> = Vec::new();
    for folder in config.folders.keys() {
        let folder = PathBuf::from(folder);
        let parent = folder.parent().map(Path::to_path_buf);
        // `/`, `/x/y`, home, or a removable drive's root (`/run/media/<user>/<drive>`, `/media/<user>/<drive>`).
        let too_wide = |p: &Path| {
            let depth = p.components().count();
            depth <= 3
                || Some(p) == home.as_deref()
                || (p.starts_with("/run/media") && depth <= 5)
                || (p.starts_with("/media") && depth <= 4)
        };
        let root = match parent {
            Some(p) if !too_wide(&p) => p,
            _ => folder,
        };
        if !roots.iter().any(|r| root.starts_with(r)) {
            roots.retain(|r| !r.starts_with(&root));
            roots.push(root);
        }
    }
    roots
}

/// The setup a save needs, as an import: the needed files in order (everything else disabled; files
/// that aren't addons yet get added) and the save's IWAD when one with that file name is known
/// (`iwads`: the current one first).
pub fn to_imported(report: &SaveReport, iwads: &[PathBuf]) -> crate::import::Imported {
    let game_wad = report.save.game_wad.trim();
    let iwad = iwads
        .iter()
        .find(|p| !game_wad.is_empty() && p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(game_wad)))
        .map(|p| p.to_string_lossy().into_owned());
    let name = report.save.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    crate::import::Imported {
        source: format!("savegame {}", name),
        iwad,
        files: report.needed.clone(),
        ..Default::default()
    }
}
