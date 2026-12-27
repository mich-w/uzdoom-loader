//! IWAD (base game data) detection: by WAD header, in the usual install locations and scan paths.

use std::io::Read;
use std::path::{Path, PathBuf};


/// Known IWAD file names (lowercase) and the game they contain.
const KNOWN_IWADS: &[(&str, &str)] = &[
    ("doom.wad", "The Ultimate Doom"),
    ("doom1.wad", "Doom (shareware)"),
    ("doomu.wad", "The Ultimate Doom"),
    ("doom2.wad", "Doom II"),
    ("doom2f.wad", "Doom II (French)"),
    ("tnt.wad", "Final Doom: TNT Evilution"),
    ("plutonia.wad", "Final Doom: The Plutonia Experiment"),
    ("doom_complete.pk3", "Doom Complete"),
    ("freedoom1.wad", "Freedoom: Phase 1"),
    ("freedoom2.wad", "Freedoom: Phase 2"),
    ("freedm.wad", "FreeDM"),
    ("heretic.wad", "Heretic"),
    ("heretic1.wad", "Heretic (shareware)"),
    ("hexen.wad", "Hexen"),
    ("strife1.wad", "Strife"),
    ("chex.wad", "Chex Quest"),
    ("chex3.wad", "Chex Quest 3"),
    ("hacx.wad", "HACX"),
    ("harm1.wad", "Harmony"),
    ("rekkrsa.wad", "REKKR"),
    ("blasphem.wad", "Blasphemer"),
    ("square1.pk3", "The Adventures of Square"),
];

/// A game title cut down for lists and the header: `Final Doom: The Plutonia Experiment` → `Plutonia`.
pub fn short_title(title: &str) -> &str {
    match title {
        "The Ultimate Doom" | "The Ultimate DOOM" => "Ultimate Doom",
        "DOOM 2: Hell on Earth" => "Doom II",
        "Final Doom: TNT Evilution" | "Final Doom: TNT - Evilution" => "TNT",
        "Final Doom: The Plutonia Experiment" | "Final Doom: Plutonia Experiment" => "Plutonia",
        "Freedoom: Phase 1" => "Freedoom 1",
        "Freedoom: Phase 2" => "Freedoom 2",
        "The Adventures of Square" => "Square",
        other => other,
    }
}

/// The game an engine runs without `-iwad`: the one last picked in its own dialog, which its ini remembers by title
/// (`defaultiwad`). `dirs`: the engines' folders (`history::save_dirs`); the newest `<engine>.ini` in them counts. A
/// Flatpak (`app_id`) has folders of its own, which other installs of the engine don't use.
pub fn engine_default(dirs: &[PathBuf], engine: &str, app_id: Option<&str>) -> Option<String> {
    let engine = engine.to_lowercase();
    let file = format!("{}.ini", engine);
    let of_app = |dir: &Path, id: Option<&str>| {
        let names: Vec<_> = dir.iter().collect();
        names.windows(3).any(|n| n[0] == ".var" && n[1] == "app" && id.is_none_or(|id| n[2] == id))
    };
    let changed = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let newest = |apps: bool| {
        let own = dirs.iter().filter(|d| if apps { of_app(d, app_id) } else { !of_app(d, None) });
        let inis = own.flat_map(|d| [d.join(&file), d.join(&engine).join(&file)]);
        inis.filter_map(|p| changed(&p).map(|t| (t, p))).max().map(|(_, ini)| ini)
    };
    // A Flatpak allowed to may use the native folder instead.
    let ini = app_id.and_then(|_| newest(true)).or_else(|| newest(false))?;
    let text = String::from_utf8_lossy(&std::fs::read(ini).ok()?).into_owned();
    let title = text.lines().find_map(|l| l.trim().strip_prefix("defaultiwad="))?.trim().to_string();
    (!title.is_empty()).then(|| short_title(&title).to_string())
}

/// Whether the file name is a known IWAD (no need for the file to exist).
pub fn is_known_iwad_name(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    KNOWN_IWADS.iter().any(|(known, _)| *known == name)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iwad {
    pub path: PathBuf,
    /// Game title for known IWADs, otherwise the file name.
    pub title: String,
}

impl Iwad {
    /// `short_title` of the IWAD at `path`.
    pub fn short_name(path: &Path) -> String {
        short_title(&Self::from_path(path).title).to_string()
    }

    pub fn from_path(path: &Path) -> Self {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let title = KNOWN_IWADS
            .iter()
            .find(|(name, _)| *name == file_name)
            .map(|(_, title)| title.to_string())
            .unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().to_string());
        Iwad { path: path.to_path_buf(), title }
    }
}

/// True for `.wad`/`.iwad` files whose header says `IWAD`, `.ipk3` files, and known IWAD names in PK3
/// form.
pub fn is_iwad(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "wad" | "iwad" => {
            let mut magic = [0u8; 4];
            std::fs::File::open(path)
                .and_then(|mut f| f.read_exact(&mut magic))
                .is_ok_and(|_| &magic == b"IWAD")
        }
        "ipk3" => true,
        "pk3" => {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            KNOWN_IWADS.iter().any(|(known, _)| *known == name)
        }
        _ => false,
    }
}

/// IWAD folders of Flatpak engines in `home`: their sandbox config and data dirs in
/// `~/.var/app/<app id>/`.
pub fn flatpak_iwad_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let flatpak_data = home.join(".var/app");
    let mut apps: Vec<(PathBuf, &str)> = std::fs::read_dir(&flatpak_data)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| crate::engine::flatpak_engine(&e.file_name().to_string_lossy()).map(|name| (e.path(), name)))
        .collect();
    apps.sort();
    for (app, engine) in apps {
        dirs.push(app.join("config").join(engine));
        // Apps that keep $HOME/.config persisted (the GZDoom Flatpak does).
        dirs.push(app.join(".config").join(engine));
        dirs.push(app.join(".local/share/games").join(engine));
        dirs.push(app.join("data/games").join(engine));
        dirs.push(app.join("data/games/doom"));
        dirs.push(app.join("data/doom"));
    }
    dirs
}

/// Where Steam's Doom engine games keep their IWADs, below `steamapps/common` (UZDoom's `d_steam.cpp`).
const STEAM_IWAD_DIRS: &[&str] = &[
    "Doom 2/base",
    "Final Doom/base",
    "Heretic Shadow of the Serpent Riders/base",
    "Hexen/base",
    "Hexen Deathkings of the Dark Citadel/base",
    "Ultimate Doom/base",
    "Ultimate Doom/base/doom2",
    "Ultimate Doom/base/tnt",
    "Ultimate Doom/base/plutonia",
    "DOOM 3 BFG Edition/base/wads",
    "Strife",
    "Ultimate Doom/rerelease/DOOM_Data/StreamingAssets",
    "Ultimate Doom/rerelease",
    "Doom 2/rerelease/DOOM II_Data/StreamingAssets",
    "Doom 2/finaldoombase",
    "Master Levels of Doom/doom2",
    "Heretic + Hexen/dos/base/heretic",
    "Heretic + Hexen/dos/base/hexen",
    "Heretic + Hexen/dos/base/hexendk",
];

/// The library folders in Steam's `libraryfolders.vdf`: its `"path"  "D:\\Games"` lines.
pub fn steam_libraries(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| line.trim().strip_prefix("\"path\"")?.trim().strip_prefix('"')?.strip_suffix('"'))
        .map(|path| PathBuf::from(path.replace("\\\\", "\\")))
        .collect()
}

/// On Windows: the installed engines' own folders, `Documents\My Games\<engine>` and Steam's games.
fn windows_iwad_dirs() -> Vec<PathBuf> {
    let engines = crate::engine::detect_engines();
    let mut dirs: Vec<PathBuf> = engines.iter().filter_map(|e| e.path.as_ref()?.parent().map(Path::to_path_buf)).collect();
    if let Some(home) = crate::platform::home_dir() {
        dirs.extend(crate::utils::KNOWN_ENGINES.iter().map(|e| home.join("Documents").join("My Games").join(e)));
    }
    if let Some(steam) = crate::platform::env_dir("ProgramFiles(x86)").map(|d| d.join("Steam")) {
        let vdf = std::fs::read_to_string(steam.join("config").join("libraryfolders.vdf")).unwrap_or_default();
        let mut libraries = steam_libraries(&vdf);
        libraries.push(steam);
        for library in libraries {
            let games = library.join("steamapps").join("common");
            dirs.extend(STEAM_IWAD_DIRS.iter().map(|d| games.join(d)));
        }
    }
    dirs
}

/// Directories GZDoom/UZDoom look in by default, plus `$DOOMWADDIR` and `$DOOMWADPATH`.
pub fn standard_iwad_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("DOOMWADDIR") {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(path) = std::env::var_os("DOOMWADPATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    if cfg!(windows) {
        dirs.extend(windows_iwad_dirs());
        return dirs;
    }
    if let Some(home) = crate::platform::home_dir() {
        for sub in [".local/share/games/doom", ".local/share/doom"] {
            dirs.push(home.join(sub));
        }
        for engine in crate::utils::KNOWN_ENGINES {
            dirs.push(home.join(".config").join(engine));
            dirs.push(home.join(".local/share/games").join(engine));
        }
        dirs.extend(flatpak_iwad_dirs(&home));
    }
    for dir in [
        "/usr/share/games/doom",
        "/usr/local/share/games/doom",
        "/usr/share/doom",
        "/usr/local/share/doom",
    ] {
        dirs.push(PathBuf::from(dir));
    }
    dirs
}

/// IWADs directly inside the standard directories and anywhere under `scan_roots`, sorted by title.
/// `engine_dir`: the folder of the engine to launch, which looks there too.
pub fn find_iwads(scan_roots: &[PathBuf], engine_dir: Option<PathBuf>) -> Vec<Iwad> {
    let shallow = standard_iwad_dirs().into_iter().chain(engine_dir).map(|d| (d, 1));
    let deep = scan_roots.iter().cloned().map(|d| (d, usize::MAX));
    let mut seen = std::collections::HashSet::new();
    let mut iwads = Vec::new();

    for (dir, depth) in shallow.chain(deep) {
        for entry in crate::utils::walk_visible(walkdir::WalkDir::new(&dir).max_depth(depth)) {
            let path = entry.path();
            // `path().is_file()` follows symlinks (`file_type()` would not).
            if path.is_file() && is_iwad(path) {
                let canonical = crate::platform::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
                if seen.insert(canonical.clone()) {
                    iwads.push(Iwad::from_path(&canonical));
                }
            }
        }
    }
    iwads.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.path.cmp(&b.path)));
    iwads
}
