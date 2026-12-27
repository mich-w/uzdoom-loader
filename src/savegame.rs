//! Savegame inspector. A GZDoom/UZDoom savegame (`.zds`) is a zip: `info.json` (engine, IWAD, map,
//! time) and `<map>.map.json`, whose `acsmodules` list every ACS module that was loaded, in order, with
//! its name and size. The engine refuses the save unless the same modules load in the same order, so
//! matching them against the ACS libraries inside the addons tells which addons (and which versions)
//! the save needs. It also refuses a save with an object of a class it doesn't know, so addons whose
//! ZScript / DECORATE defines classes of the save's objects (weapons, monsters, ...) are needed too.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use crate::config::Config;
use crate::history::Launch;
use crate::types::SCRIPT_READERS;

/// Largest file inside a savegame that is decompressed (map json of a big map is a few MB).
const MAX_ENTRY_SIZE: usize = 256 * 1024 * 1024;

/// A savegame's module size is its library file's size minus this header (the same for every
/// module checked against real saves and addons).
pub const ACS_SIZE_OFFSET: u64 = 16;

/// Source files kept next to compiled ACS in addons; they aren't modules.
const ACS_SOURCE_EXTENSIONS: [&str; 6] = ["acs", "c", "txt", "h", "bcs", "md"];

/// Extensions of files that can hold ZScript or DECORATE code (`#include`d files have any name).
const SCRIPT_EXTENSIONS: [&str; 7] = ["", "txt", "zs", "zsc", "zc", "dec", "zscript"];

/// Larger text files aren't searched for classes.
const MAX_SCRIPT_SIZE: u64 = 8 * 1024 * 1024;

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

/// One lump of a WAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WadLump {
    /// Uppercase.
    pub name: String,
    pub offset: u64,
    pub size: u64,
    /// Inside the ACS namespace (`A_START`..`A_END`).
    pub acs: bool,
}

/// The lumps of a WAD, without the ACS namespace markers.
pub fn wad_lumps(path: &Path) -> std::io::Result<Vec<WadLump>> {
    read_wad_lumps(&mut File::open(path)?)
}

/// `wad_lumps` of a WAD that is already open (or in memory).
pub fn read_wad_lumps(file: &mut (impl Read + Seek)) -> std::io::Result<Vec<WadLump>> {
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
            _ => lumps.push(WadLump { name, offset: u32_at(entry, 0) as u64, size: u32_at(entry, 4) as u64, acs: in_acs }),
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

/// Whether the file is a WAD (otherwise a zip). The content decides, like in the engine: some `.wad`
/// files are zips and some `.pk3` are WADs.
pub fn is_wad(path: &Path) -> std::io::Result<bool> {
    let mut magic = [0; 4];
    File::open(path)?.read_exact(&mut magic)?;
    Ok(&magic == b"PWAD" || &magic == b"IWAD")
}

/// The text files of an addon that `wanted` accepts, by (folder, lump name, extension): a pk3's files, or
/// a WAD's lumps (no folder or extension).
fn read_texts(path: &Path, wanted: impl Fn(&str, &str, &str) -> bool) -> std::io::Result<Vec<String>> {
    let mut texts = Vec::new();
    if is_wad(path)? {
        let mut file = File::open(path)?;
        for lump in wad_lumps(path)? {
            if !lump.acs && lump.size <= MAX_SCRIPT_SIZE && wanted("", &lump.name, "") {
                let mut data = vec![0; lump.size as usize];
                file.seek(SeekFrom::Start(lump.offset))?;
                file.read_exact(&mut data)?;
                texts.push(String::from_utf8_lossy(&data).into_owned());
            }
        }
        return Ok(texts);
    }
    for entry in zip_entries(path)? {
        let (dir, file) = entry.name.rsplit_once('/').unwrap_or(("", &entry.name));
        let ext = file.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
        if !file.is_empty() && entry.size <= MAX_SCRIPT_SIZE && wanted(dir, &lump_name(file), &ext) {
            // One file that can't be unpacked doesn't hide the others.
            if let Ok(data) = zip_read(path, &entry) {
                texts.push(String::from_utf8_lossy(&data).into_owned());
            }
        }
    }
    Ok(texts)
}

/// The ACS libraries an addon always loads, whatever the map: the names in its `LOADACS` lumps. (Others
/// only load with a map that imports them.)
pub fn autoloaded_modules(path: &Path) -> std::io::Result<Vec<String>> {
    // A pk3 can be packed inside one folder, which the engine strips.
    let texts = read_texts(path, |dir, name, _| name == "LOADACS" && !dir.contains('/'))?;
    let mut names: Vec<String> = Vec::new();
    for word in texts.iter().flat_map(|t| t.lines()).flat_map(|l| l.split("//").next().unwrap_or("").split_whitespace()) {
        let name = lump_name(word.trim_matches('"'));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

/// The classes (lowercase) an addon defines in ZScript or DECORATE.
pub fn addon_classes(path: &Path) -> std::io::Result<BTreeSet<String>> {
    let wad = is_wad(path)?;
    let texts = read_texts(path, |dir, name, ext| {
        if wad {
            name == "ZSCRIPT" || name == "DECORATE"
        } else {
            let in_acs = dir.split('/').any(|d| d.eq_ignore_ascii_case("acs"));
            !in_acs && (SCRIPT_EXTENSIONS.contains(&ext) || name == "ZSCRIPT" || name == "DECORATE")
        }
    })?;
    Ok(texts.iter().flat_map(|t| script_classes(t)).collect())
}

/// The names (lowercase) after `class` (ZScript) or `actor` (DECORATE) where a definition can start: on
/// a new line, or after `;` or `}`. Comments are skipped; `extend class` and `class<Type>` don't count.
pub fn script_classes(text: &str) -> Vec<String> {
    let mut classes = Vec::new();
    let b = text.as_bytes();
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut i = 0;
    let mut at_start = true;
    let mut after_keyword = false;
    while i < b.len() {
        let c = b[i];
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b[i..].starts_with(b"/*") {
            i += 2;
            while i < b.len() && !b[i..].starts_with(b"*/") {
                i += 1;
            }
            i += 2;
        } else if is_word(c) {
            let start = i;
            while i < b.len() && is_word(b[i]) {
                i += 1;
            }
            let word = text[start..i].to_ascii_lowercase();
            if after_keyword {
                classes.push(word);
                after_keyword = false;
            } else {
                after_keyword = at_start && (word == "class" || word == "actor");
            }
            at_start = false;
        } else {
            if c == b'\n' || c == b';' || c == b'}' {
                at_start = true;
            } else if !c.is_ascii_whitespace() {
                at_start = false;
            }
            if !c.is_ascii_whitespace() && c != b'"' {
                after_keyword = false;
            }
            i += 1;
        }
    }
    classes
}

/// What of an addon matters to a savegame.
#[derive(Debug)]
pub struct AddonScripts {
    /// `acs_libraries`, or why the file can't be read.
    pub libraries: Result<Vec<(String, u64)>, String>,
    /// `autoloaded_modules`.
    pub autoloaded: Vec<String>,
    /// `addon_classes`.
    pub classes: BTreeSet<String>,
}

impl AddonScripts {
    fn libraries(&self) -> &[(String, u64)] {
        self.libraries.as_deref().unwrap_or_default()
    }
}

type FileStamp = (u64, std::time::SystemTime);
type ScriptsRead = HashMap<PathBuf, (FileStamp, Arc<AddonScripts>)>;

/// Addons read so far, with the file's size and last change at the time. Reading a big one takes a while.
static SCRIPTS_READ: LazyLock<Mutex<ScriptsRead>> = LazyLock::new(Mutex::default);

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = path.metadata().ok().filter(|m| m.is_file())?;
    Some((meta.len(), meta.modified().ok()?))
}

fn remembered_scripts(path: &Path, stamp: FileStamp) -> Option<Arc<AddonScripts>> {
    let read = SCRIPTS_READ.lock().unwrap_or_else(|e| e.into_inner());
    read.get(path).filter(|(s, _)| *s == stamp).map(|(_, scripts)| scripts.clone())
}

/// The scripts of the addon at `path`, read again only when its file changed.
pub fn addon_scripts(path: &Path) -> Arc<AddonScripts> {
    let stamp = file_stamp(path);
    if let Some(scripts) = stamp.and_then(|s| remembered_scripts(path, s)) {
        return scripts;
    }
    let (libraries, autoloaded, classes) = (acs_libraries(path), autoloaded_modules(path), addon_classes(path));
    // The file's content can't be read any better next time, but the drive or the permissions may be back.
    let retry = [libraries.as_ref().err(), autoloaded.as_ref().err(), classes.as_ref().err()]
        .iter()
        .flatten()
        .any(|e| e.raw_os_error().is_some());
    let scripts = Arc::new(AddonScripts {
        libraries: libraries.map_err(|e| e.to_string()),
        autoloaded: autoloaded.unwrap_or_default(),
        classes: classes.unwrap_or_default(),
    });
    if let Some(stamp) = stamp.filter(|_| !retry) {
        let mut read = SCRIPTS_READ.lock().unwrap_or_else(|e| e.into_inner());
        read.insert(path.to_path_buf(), (stamp, scripts.clone()));
    }
    scripts
}

/// The files of `paths` that `addon_scripts` would have to read.
pub fn unread_scripts(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let unread = |path: &PathBuf| file_stamp(path).is_some_and(|s| remembered_scripts(path, s).is_none());
    paths.into_iter().filter(unread).collect::<BTreeSet<_>>().into_iter().collect()
}

/// Read `paths` for `addon_scripts`, several at a time, counting the finished ones in `done`.
pub fn read_scripts(paths: &[PathBuf], done: &AtomicUsize) {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(SCRIPT_READERS).min(paths.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(path) = paths.get(next.fetch_add(1, Ordering::SeqCst)) {
                    addon_scripts(path);
                    done.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
    });
}

/// The compiled ACS libraries in an addon, as (lump name, file size): `acs/` files of a pk3 (any
/// depth, e.g. under the folder a pk3 is packed in), or lumps between `A_START` and `A_END` of a WAD.
pub fn acs_libraries(path: &Path) -> std::io::Result<Vec<(String, u64)>> {
    if crate::utils::has_extension(path, crate::types::PATCH_EXTENSIONS) {
        return Ok(Vec::new()); // plain text
    }
    if is_wad(path)? {
        return Ok(wad_lumps(path)?.into_iter().filter(|l| l.acs).map(|l| (l.name, l.size)).collect());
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
    /// Classes (lowercase) of the objects on the current map: the engine's and the addons'.
    pub classes: BTreeSet<String>,
}

fn find_key<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    match value {
        serde_json::Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|v| find_key(v, key))),
        serde_json::Value::Array(items) => items.iter().find_map(|v| find_key(v, key)),
        _ => None,
    }
}

fn read_json(path: &Path, entry: &ZipEntry) -> Result<serde_json::Value, String> {
    let bytes = zip_read(path, entry).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {}", entry.name, e))
}

/// The files in the savegame at `path` and its `info.json`.
fn read_info(path: &Path) -> Result<(Vec<ZipEntry>, serde_json::Value), String> {
    let entries = zip_entries(path).map_err(|e| format!("{}: {} (saves from GZDoom before 3.0 can't be read)", path.display(), e))?;
    let info = entries.iter().find(|e| e.name == "info.json").ok_or("no info.json: not a savegame")?;
    let info = read_json(path, info)?;
    Ok((entries, info))
}

/// What the game's load menu shows for a save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveSummary {
    /// The name typed in the game.
    pub title: String,
    /// Map and level name, e.g. `MAP01 - Entryway`.
    pub level: String,
    /// The rest of its comment: the time played, in the game's language.
    pub time: String,
}

/// Read only a save's summary, much less than `read_save` does.
pub fn read_summary(path: &Path) -> Result<SaveSummary, String> {
    let (_, info) = read_info(path)?;
    let text = |key: &str| info.get(key).and_then(|v| v.as_str()).unwrap_or_default();
    let mut comment = text("Comment").lines().map(plain_text).filter(|l| !l.is_empty());
    Ok(SaveSummary {
        title: plain_text(text("Title")),
        level: comment.next().unwrap_or_else(|| plain_text(text("Current Map"))),
        time: comment.collect::<Vec<_>>().join(" · "),
    })
}

/// `text` without the engine's color codes (0x1C, then a letter or `[name]`) and control characters.
fn plain_text(text: &str) -> String {
    let mut plain = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1c}' {
            if chars.next() == Some('[') {
                chars.by_ref().find(|c| *c == ']');
            }
        } else if !c.is_control() {
            plain.push(c);
        }
    }
    plain.trim().to_string()
}

/// Read a savegame.
pub fn read_save(path: &Path) -> Result<SaveGame, String> {
    let (entries, info) = read_info(path)?;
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
        ..Default::default()
    };
    let map_name = format!("{}.map.json", save.current_map.to_lowercase());
    let map = entries
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(&map_name))
        .or_else(|| entries.iter().find(|e| e.name.ends_with(".map.json")));
    if let Some(map) = map {
        let map = read_json(path, map)?;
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
        if let Some(serde_json::Value::Array(objects)) = find_key(&map, "objects") {
            save.classes = objects
                .iter()
                .filter_map(|o| Some(o.get("classtype")?.as_str()?.to_ascii_lowercase()))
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
    /// Files that make up the save's modules, in the order they have to load, the Map WAD first when
    /// it has no modules of its own; and the files that define classes of its objects (`classes`).
    pub needed: Vec<PathBuf>,
    /// Files needed only for their classes: (file, the classes of the save it defines).
    pub classes: Vec<(PathBuf, Vec<String>)>,
    /// The file named as the save's Map WAD.
    pub map_wad: Option<PathBuf>,
    /// Enabled addons that load modules the save doesn't have (`autoloaded_modules`): (file, module names).
    pub extra: Vec<(PathBuf, Vec<String>)>,
    /// Files that couldn't be read, with the reason.
    pub unreadable: Vec<String>,
    /// How many addons weren't checked because their file is missing.
    pub absent: usize,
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

    /// Every module and the map were found, so loading `needed` should load the save.
    pub fn complete(&self) -> bool {
        self.unresolved().is_empty() && !self.map_wad_missing()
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
    report.absent = config.addons.len() - candidates.len();
    for path in more {
        if !candidates.iter().any(|(p, _)| p == path) {
            candidates.push((path.clone(), false));
        }
    }
    let scripts: Vec<Arc<AddonScripts>> = candidates.iter().map(|(path, _)| addon_scripts(path)).collect();
    for ((path, _), scripts) in candidates.iter().zip(&scripts) {
        if let Err(e) = &scripts.libraries {
            let name = path.file_name().map_or(path.to_string_lossy(), |n| n.to_string_lossy());
            report.unreadable.push(format!("{}: {}", name, e));
        }
    }
    let libraries: Vec<&[(String, u64)]> = scripts.iter().map(|s| s.libraries()).collect();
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

    // Modules each file loads on every map that the save doesn't have in that version: it wasn't loaded.
    let foreign: Vec<Vec<String>> = (0..candidates.len())
        .map(|i| {
            let mut names = if libraries[i].is_empty() { Vec::new() } else { scripts[i].autoloaded.clone() };
            names.retain(|name| {
                libraries[i].iter().any(|(n, _)| n == name) && !save.modules.iter().any(|m| m.name == *name && has(i, m))
            });
            names
        })
        .collect();

    // Files with classes of the save's objects that nothing needed so far defines. Classes no file
    // defines are the engine's (or lost, which can't be told apart here).
    if !save.classes.is_empty() {
        let defined: Vec<BTreeSet<String>> =
            scripts.iter().map(|s| s.classes.intersection(&save.classes).cloned().collect()).collect();
        let mut left = save.classes.clone();
        for (i, (path, _)) in candidates.iter().enumerate() {
            if report.needed.contains(path) {
                left.retain(|c| !defined[i].contains(c));
            }
        }
        let sets: Vec<(usize, &BTreeSet<String>)> = (0..candidates.len())
            .filter(|&i| foreign[i].is_empty() && !report.needed.contains(&candidates[i].0))
            .map(|i| (i, &defined[i]))
            .collect();
        for (i, classes) in cover(left, sets, |i| (!candidates[i].1, i)) {
            report.classes.push((candidates[i].0.clone(), classes));
            report.needed.push(candidates[i].0.clone());
        }
        // Their place in the load order isn't in the save: the current order, if it fits the modules'.
        let position = |p: &PathBuf| candidates.iter().position(|(c, _)| c == p);
        let modules_end = report.needed.len() - report.classes.len();
        if !report.classes.is_empty() && report.needed[..modules_end].is_sorted_by_key(position) {
            report.needed.sort_by_key(position);
        }
    }

    for (i, (path, enabled)) in candidates.iter().enumerate() {
        let names = save.modules.iter().map(|m| m.name.as_str()).collect::<BTreeSet<_>>();
        let extra: Vec<String> = foreign[i].iter().filter(|n| !names.contains(n.as_str())).cloned().collect();
        if *enabled && !report.needed.contains(path) && !extra.is_empty() {
            report.extra.push((path.clone(), extra));
        }
    }
    report.save = save;
    report
}

/// Pick from `sets` (file, classes) until nothing more of `left` can be covered: the file with the most
/// of them first, then the lowest `rank`. Returns each picked file with the classes it adds.
fn cover<K: Ord>(
    mut left: BTreeSet<String>,
    sets: Vec<(usize, &BTreeSet<String>)>,
    rank: impl Fn(usize) -> K,
) -> Vec<(usize, Vec<String>)> {
    let mut picked = Vec::new();
    loop {
        let best = sets
            .iter()
            .map(|(i, set)| (*i, set.intersection(&left).cloned().collect::<Vec<_>>()))
            .filter(|(_, classes)| !classes.is_empty())
            .min_by_key(|(i, classes)| (std::cmp::Reverse(classes.len()), rank(*i)));
        let Some((i, classes)) = best else {
            return picked;
        };
        left.retain(|c| !classes.contains(c));
        picked.push((i, classes));
    }
}

/// Modules named in the line of `load_problems` about the ones no file has.
const UNKNOWN_MODULES_SHOWN: usize = 4;

/// Why the engine would refuse `save` with the `enabled` addons (in load order), one line per addon
/// involved; empty if nothing speaks against it. What the save was made with comes from the `launch` it
/// was written during, when recorded; else, and for modules that launch's files don't have, from the `others`
/// (addons that aren't enabled).
pub fn load_problems(save: &SaveGame, enabled: &[PathBuf], launch: Option<&Launch>, others: &[PathBuf]) -> Vec<String> {
    let name = |p: &Path| p.file_name().map_or(p.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
    let made_with: Vec<PathBuf> = launch.map(|l| l.addons.iter().map(PathBuf::from).collect()).unwrap_or_default();
    let (enabled, absent): (Vec<PathBuf>, Vec<PathBuf>) = enabled.iter().cloned().partition(|p| p.is_file());
    // Enabled addons without their file (e.g. on an unmounted drive) that the save may need: a module
    // nothing else has is taken to be in one of them.
    let absent: Vec<PathBuf> = absent.into_iter().filter(|p| launch.is_none() || made_with.contains(p)).collect();
    let mut needs_absent = false;
    // The same for files of the launch that are gone and not even addons any more.
    let lost: Vec<&PathBuf> = made_with.iter().filter(|p| !absent.contains(p) && !p.is_file()).collect();
    let gone: Vec<&PathBuf> = if launch.is_some() { made_with.iter().collect() } else { others.iter().collect() };
    let gone: Vec<&PathBuf> = gone.into_iter().filter(|p| !enabled.contains(p) && p.is_file()).collect();
    let enabled_scripts: Vec<Arc<AddonScripts>> = enabled.iter().map(|p| addon_scripts(p)).collect();
    let gone_scripts: Vec<Arc<AddonScripts>> = gone.iter().map(|p| addon_scripts(p)).collect();
    let enabled_libs: Vec<&[(String, u64)]> = enabled_scripts.iter().map(|s| s.libraries()).collect();
    let gone_libs: Vec<&[(String, u64)]> = gone_scripts.iter().map(|s| s.libraries()).collect();
    let other_with = |module: &AcsModule| {
        let has = |p: &&PathBuf| {
            addon_scripts(p).libraries().iter().any(|(n, s)| *n == module.name && same_module(*s, module))
        };
        others.iter().filter(|p| launch.is_some() && !enabled.contains(p) && p.is_file()).find(has)
    };
    let mut unknown: Vec<&str> = Vec::new();

    // Addon the save needs → what is enabled instead of it (another version), if anything.
    let mut missing: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut replaced: Vec<usize> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for module in &save.modules {
        // The last file with the library is the one the engine uses.
        let current = (0..enabled.len())
            .rev()
            .find_map(|i| enabled_libs[i].iter().find(|(n, _)| *n == module.name).map(|(_, size)| (i, *size)));
        if current.is_some_and(|(_, size)| same_module(size, module)) {
            continue;
        }
        let from = (0..gone.len()).find(|&g| gone_libs[g].iter().any(|(n, s)| *n == module.name && same_module(*s, module)));
        let from = from.map(|g| gone[g]).or_else(|| other_with(module));
        match (from, current) {
            (Some(file), current) => {
                let instead = current.map(|(i, _)| i);
                replaced.extend(instead);
                let entry = missing.entry(name(file)).or_default();
                *entry = entry.take().or(instead.map(|i| name(&enabled[i])));
            }
            (None, Some((i, _))) => {
                replaced.push(i);
                let problem = format!("{} is another version than the save's", name(&enabled[i]));
                if !problems.contains(&problem) {
                    problems.push(problem);
                }
            }
            (None, None) if !absent.is_empty() || !lost.is_empty() => needs_absent = true,
            (None, None) => unknown.push(&module.name),
        }
    }
    if !unknown.is_empty() {
        let more = unknown.len().saturating_sub(UNKNOWN_MODULES_SHOWN);
        let more = if more > 0 { format!(" (+{})", more) } else { String::new() };
        let names = unknown[..unknown.len().min(UNKNOWN_MODULES_SHOWN)].join(", ");
        problems.push(format!("it needs an addon you don't have, with the scripts {}{}", names, more));
    }

    if !save.classes.is_empty() && !gone.is_empty() {
        let mut left = save.classes.clone();
        for scripts in &enabled_scripts {
            left.retain(|c| !scripts.classes.contains(c));
        }
        let sets: Vec<(usize, &BTreeSet<String>)> = gone_scripts.iter().map(|s| &s.classes).enumerate().collect();
        for (g, _) in cover(left, sets, |g| (!missing.contains_key(&name(gone[g])), g)) {
            missing.entry(name(gone[g])).or_default();
        }
    }

    let map_wad = save.map_wad.trim();
    let has_name = |p: &PathBuf| name(p).eq_ignore_ascii_case(map_wad);
    if !map_wad.is_empty() && !map_wad.eq_ignore_ascii_case(save.game_wad.trim()) && !enabled.iter().any(has_name) {
        if absent.iter().any(has_name) || lost.iter().any(|p| has_name(p)) {
            needs_absent = true;
        } else {
            missing.entry(map_wad.to_string()).or_default();
        }
    }

    for (i, path) in enabled.iter().enumerate() {
        if replaced.contains(&i) || enabled_libs[i].is_empty() {
            continue;
        }
        let extra = enabled_scripts[i]
            .autoloaded
            .iter()
            .any(|m| enabled_libs[i].iter().any(|(n, _)| n == m) && !save.modules.iter().any(|s| s.name == *m));
        if extra {
            problems.push(format!("{} wasn't loaded", name(path)));
        }
    }

    let mut lines: Vec<String> = missing
        .into_iter()
        .map(|(file, instead)| match instead {
            Some(other) => format!("{} is enabled instead of {}", other, file),
            None => format!("{} isn't enabled", file),
        })
        .collect();
    lines.extend(problems);
    if needs_absent {
        lines.extend(absent.iter().chain(lost).map(|p| format!("{}: file not found", name(p))));
    }

    // Same addons, other order: only the ones with ACS matter.
    if lines.is_empty() {
        let with_acs = |p: &&PathBuf| enabled.iter().position(|e| e == *p).is_some_and(|i| !enabled_libs[i].is_empty());
        let now: Vec<&PathBuf> = enabled.iter().filter(with_acs).filter(|p| made_with.contains(p)).collect();
        let then: Vec<&PathBuf> = made_with.iter().filter(with_acs).collect();
        if launch.is_some() && now != then {
            lines.push("the addons load in another order".to_string());
        }
    }
    lines
}

/// Whether the save of a `complete` report loads with the `enabled` addons (in load order): all it needs is among
/// them, the ones with its modules in the order it has them, and nothing adds other modules.
pub fn loads_with(report: &SaveReport, enabled: &[PathBuf]) -> bool {
    let place = |file: &PathBuf| enabled.iter().position(|e| e == file);
    let without_modules = |file: &PathBuf| addon_scripts(file).libraries().is_empty();
    report.needed.iter().all(|file| place(file).is_some())
        && report.needed.iter().filter(|file| !without_modules(file)).is_sorted_by_key(place)
        && report.extra.is_empty()
        && load_problems(&report.save, enabled, None, &[]).is_empty()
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
    let home = crate::platform::home_dir();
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
