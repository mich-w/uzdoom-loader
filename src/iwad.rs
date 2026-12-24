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
        "The Ultimate Doom" => "Ultimate Doom",
        "Final Doom: TNT Evilution" => "TNT",
        "Final Doom: The Plutonia Experiment" => "Plutonia",
        "Freedoom: Phase 1" => "Freedoom 1",
        "Freedoom: Phase 2" => "Freedoom 2",
        "The Adventures of Square" => "Square",
        other => other,
    }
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

/// Directories GZDoom/UZDoom look in by default, plus `$DOOMWADDIR` and `$DOOMWADPATH`.
pub fn standard_iwad_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("DOOMWADDIR") {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(path) = std::env::var_os("DOOMWADPATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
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
pub fn find_iwads(scan_roots: &[PathBuf]) -> Vec<Iwad> {
    let shallow = standard_iwad_dirs().into_iter().map(|d| (d, 1));
    let deep = scan_roots.iter().cloned().map(|d| (d, usize::MAX));
    let mut seen = std::collections::HashSet::new();
    let mut iwads = Vec::new();

    for (dir, depth) in shallow.chain(deep) {
        for entry in crate::utils::walk_visible(walkdir::WalkDir::new(&dir).max_depth(depth)) {
            let path = entry.path();
            // `path().is_file()` follows symlinks (`file_type()` would not).
            if path.is_file() && is_iwad(path) {
                let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
                if seen.insert(canonical.clone()) {
                    iwads.push(Iwad::from_path(&canonical));
                }
            }
        }
    }
    iwads.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.path.cmp(&b.path)));
    iwads
}
