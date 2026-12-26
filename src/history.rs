//! Launch history: what every launch loaded (engine, launch options, addons in order) and when it
//! ran, kept in `$XDG_STATE_HOME/uzdoom-loader/launches.json`. A savegame is matched to the launch it
//! was written during, so the setup it needs can be restored (as an import, `to_imported`).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::Settings;

/// Launches kept in the file; older ones are dropped.
pub const HISTORY_MAX_LAUNCHES: usize = 300;

/// A save written up to this long after a launch's recorded end still belongs to it (the end is
/// recorded when the loader sees the game exit).
pub const SAVE_MATCH_GRACE_SECS: u64 = 60;

/// How deep save folders are searched (`savegames/<game id>/<file>.zds` and the like).
const SAVE_SEARCH_DEPTH: usize = 5;

/// One launch of the game.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    /// Unix time the game was started.
    pub started: u64,
    /// Unix time the loader saw it exit; `None` if it didn't (still running, `--launch`, loader quit).
    #[serde(default)]
    pub ended: Option<u64>,
    /// The executable it ran (`flatpak:<app id>`, a name or a path).
    pub executable: String,
    /// Launch options (IWAD, skill, warp, pre/post args) at the time.
    pub settings: Settings,
    /// Addon files, in load order, that were passed to the game.
    pub addons: Vec<String>,
    /// The active profile, if one was loaded.
    #[serde(default)]
    pub profile: Option<String>,
    /// How it ended (exit message), when known.
    #[serde(default)]
    pub exit: Option<String>,
}

/// A savegame file and when it was last written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub path: PathBuf,
    /// Unix time of the last write.
    pub modified: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `$XDG_STATE_HOME/uzdoom-loader/launches.json` (next to the game log).
pub fn default_path() -> PathBuf {
    crate::log::game_log_path().with_file_name("launches.json")
}

/// The launches in `path`, oldest first. A missing or unreadable file is an empty history.
pub fn load(path: &Path) -> Vec<Launch> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Write `launches` (the newest `HISTORY_MAX_LAUNCHES`) atomically.
pub fn save(path: &Path, launches: &[Launch]) -> std::io::Result<()> {
    let keep = &launches[launches.len().saturating_sub(HISTORY_MAX_LAUNCHES)..];
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(keep).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, path)
}

/// Add `launch` to the file at `path`.
pub fn record(path: &Path, launch: &Launch) -> std::io::Result<()> {
    let mut launches = load(path);
    launches.push(launch.clone());
    save(path, &launches)
}

/// Record the end of the launch started at `started` in the file at `path`.
pub fn finish(path: &Path, started: u64, ended: u64, exit: &str) -> std::io::Result<()> {
    let mut launches = load(path);
    let Some(launch) = launches.iter_mut().rev().find(|l| l.started == started) else {
        return Ok(());
    };
    launch.ended = Some(ended);
    launch.exit = Some(exit.to_string());
    save(path, &launches)
}

/// Where engines keep their saves: their config and data folders, native and Flatpak.
pub fn save_dirs() -> Vec<PathBuf> {
    let Some(home) = crate::platform::home_dir() else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    if cfg!(windows) {
        for engine in crate::utils::KNOWN_ENGINES {
            dirs.push(home.join("Saved Games").join(engine));
            dirs.push(home.join("Documents").join("My Games").join(engine));
        }
        dirs.extend(crate::engine::detect_engines().iter().filter_map(|e| portable_save_dir(&e.exec)));
        return dirs;
    }
    for engine in crate::utils::KNOWN_ENGINES {
        dirs.push(home.join(".config").join(engine));
        dirs.push(home.join(".local/share/games").join(engine));
    }
    let mut apps: Vec<PathBuf> = std::fs::read_dir(home.join(".var/app"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| crate::engine::flatpak_engine(&e.file_name().to_string_lossy()).is_some())
        .map(|e| e.path())
        .collect();
    apps.sort();
    for app in apps {
        for sub in ["config", ".config", "data", ".local/share"] {
            dirs.push(app.join(sub));
        }
    }
    dirs
}

/// Where a portable engine on Windows keeps its saves: `Save` next to the executable.
pub fn portable_save_dir(exec: &str) -> Option<PathBuf> {
    let exec = crate::engine::locate(exec).filter(|_| cfg!(windows))?;
    Some(exec.with_file_name("Save"))
}

/// The folder given with `-savedir` in `post_args`, if any.
pub fn savedir_arg(settings: &Settings) -> Option<PathBuf> {
    let args = crate::platform::split(&settings.post_args)?;
    let i = args.iter().position(|a| a.eq_ignore_ascii_case("-savedir"))?;
    args.get(i + 1).map(|d| crate::input::expand_path(d))
}

/// Every `.zds` savegame under `dirs`, newest first.
pub fn find_saves(dirs: &[PathBuf]) -> Vec<Save> {
    let mut saves: Vec<Save> = Vec::new();
    for dir in dirs {
        for entry in walkdir::WalkDir::new(dir).max_depth(SAVE_SEARCH_DEPTH).into_iter().filter_map(Result::ok) {
            let path = entry.path();
            let is_save = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zds"));
            if !is_save || !entry.file_type().is_file() || saves.iter().any(|s| s.path == path) {
                continue;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            saves.push(Save { path: path.to_path_buf(), modified });
        }
    }
    saves.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
    saves
}

/// When the launch at `index` of `launches` (oldest first) ended for matching saves: its recorded
/// end, else the next launch's start, else now.
pub fn effective_end(launches: &[Launch], index: usize) -> u64 {
    let launch = &launches[index];
    launch
        .ended
        .or_else(|| launches.get(index + 1).map(|next| next.started))
        .unwrap_or_else(now)
}

/// The launch (index into `launches`, oldest first) a save written at `modified` belongs to: the
/// latest one that started before it and hadn't ended (plus `SAVE_MATCH_GRACE_SECS`) yet.
pub fn launch_for_save(launches: &[Launch], modified: u64) -> Option<usize> {
    (0..launches.len()).rev().find(|&i| {
        let end = effective_end(launches, i);
        launches[i].started <= modified && modified <= end.saturating_add(SAVE_MATCH_GRACE_SECS)
    })
}

/// A launch as an import: its engine, launch options and addons, previewed like any other source.
pub fn to_imported(launch: &Launch) -> crate::import::Imported {
    let s = &launch.settings;
    crate::import::Imported {
        source: format!("launch on {}", format_time(launch.started)),
        executable: Some(launch.executable.clone()),
        pre_args: Some(s.pre_args.clone()),
        post_args: Some(s.post_args.clone()),
        iwad: Some(s.iwad.clone()),
        skill: Some(s.skill),
        warp: Some(s.warp.clone()),
        files: launch.addons.iter().map(PathBuf::from).collect(),
        ..Default::default()
    }
}

/// Local time as `YYYY-MM-DD HH:MM`.
pub fn format_time(secs: u64) -> String {
    match crate::platform::local_time(secs) {
        Some([year, month, day, hour, minute]) => format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}"),
        None => secs.to_string(),
    }
}

/// `HH:MM` of `end`, or its full date when it's another day than `start`.
pub fn format_end(start: u64, end: u64) -> String {
    let (start, end) = (format_time(start), format_time(end));
    match (start.split_once(' '), end.split_once(' ')) {
        (Some((day, _)), Some((end_day, time))) if day == end_day => time.to_string(),
        _ => end,
    }
}
