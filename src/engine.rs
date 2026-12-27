//! Game engine installs: native ones in `PATH`, Flatpak apps and Snaps.
//!
//! A Flatpak engine is started with `flatpak run --file-forwarding <app id>`: the IWAD and addons are
//! passed between `@@` markers, so Flatpak hands each file to the sandbox through the document portal
//! and the app needs no folder permissions. Files the app can already read keep their path. Without a
//! document portal the files are passed as they are, and `access_warning` names the folders to grant.
//! A Snap can only read the home folder (no top-level hidden folders) and, once connected, removable
//! media; `access_warning` names files outside that.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::utils::{find_in_path, KNOWN_ENGINES};

/// `Settings::executable` / `--exec` value for a Flatpak app: `flatpak:org.zdoom.UZDoom`.
pub const FLATPAK_PREFIX: &str = "flatpak:";
/// Where Snap puts its command launchers (`/snap` is a link to `/var/lib/snapd/snap` on some distros).
pub const SNAP_BIN_DIRS: &[&str] = &["/snap/bin", "/var/lib/snapd/snap/bin"];
/// Folders a Snap reaches through its `removable-media` interface.
pub const REMOVABLE_MEDIA_DIRS: &[&str] = &["/media", "/run/media", "/mnt"];

/// The app id in an executable that names a Flatpak app: `flatpak:<id>`, a bare `<id>`, or its exported launcher.
fn flatpak_id(exec: &str) -> Option<&str> {
    let exec = exec.trim();
    let id = exec.strip_prefix(FLATPAK_PREFIX).unwrap_or(exec.rsplit(['/', '\\']).next().unwrap_or(exec)).trim();
    (id.contains('.') && flatpak_engine(id).is_some()).then_some(id)
}

/// Two `Settings::executable` values that start the same engine: a Flatpak app can be written in several ways.
pub fn same_engine(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || flatpak_id(a).is_some_and(|id| flatpak_id(b) == Some(id))
}

/// The place in `engines` of the one a configured executable starts.
pub fn listed(engines: &[Engine], configured: &str) -> Option<usize> {
    engines.iter().position(|e| same_engine(&e.exec, configured))
}

/// How an engine is packaged, which decides how it is launched and what it can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sandbox {
    None,
    /// Flatpak app id, e.g. `org.zdoom.UZDoom`.
    Flatpak(String),
    /// Snap name, e.g. `gzdoom`.
    Snap(String),
}

/// An engine to pick in Launch Options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    /// The `Settings::executable` value that selects it.
    pub exec: String,
    pub sandbox: Sandbox,
    /// Where it was found; `None` = not installed.
    pub path: Option<PathBuf>,
}

impl Engine {
    /// "gzdoom - /usr/bin/gzdoom", "UZDoom (Flatpak) - org.zdoom.UZDoom", "uzdoom - not found".
    pub fn describe(&self) -> String {
        let place = |path: &Option<PathBuf>| match path {
            Some(path) => crate::ui::display_path(&path.to_string_lossy()),
            None => "not found".to_string(),
        };
        let label = label(&self.exec, &self.sandbox);
        match &self.sandbox {
            // An engine that isn't in `PATH` is chosen by its path: don't show that twice.
            Sandbox::None if crate::platform::is_path(&self.exec) => format!("{} - {}", label, place(&self.path)),
            Sandbox::None => format!("{} - {}", self.exec, place(&self.path)),
            Sandbox::Flatpak(app_id) => format!("{} - {}", label, app_id),
            Sandbox::Snap(_) => format!("{} - {}", label, place(&self.path)),
        }
    }
}

fn label(exec: &str, sandbox: &Sandbox) -> String {
    let name = crate::utils::engine_name(exec);
    match sandbox {
        Sandbox::None => name,
        Sandbox::Flatpak(_) => format!("{} (Flatpak)", name),
        Sandbox::Snap(_) => format!("{} (Snap)", name),
    }
}

/// How to start the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launcher {
    /// Run the program itself (native or Snap).
    Direct(String),
    /// `flatpak run [--file-forwarding] <app id>`.
    Flatpak { app_id: String, forward_files: bool },
}

impl Launcher {
    pub fn for_exec(exec: &str) -> Self {
        match sandbox_of(exec) {
            Sandbox::Flatpak(app_id) => Launcher::Flatpak { app_id, forward_files: document_portal_available() },
            _ => Launcher::Direct(exec.trim().to_string()),
        }
    }
}

/// The known engine a Flatpak app id stands for: its last dotted part (`org.zdoom.UZDoom` → `uzdoom`).
pub fn flatpak_engine(app_id: &str) -> Option<&'static str> {
    let (_, last) = app_id.rsplit_once('.')?;
    let last = last.to_lowercase();
    KNOWN_ENGINES.iter().copied().find(|e| *e == last)
}

/// Directories holding Flatpak's exported app launchers: the user installation, then the system one.
pub fn flatpak_export_dirs() -> Vec<PathBuf> {
    let user = std::env::var_os("FLATPAK_USER_DIR").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| {
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| crate::platform::home_dir().map(|h| h.join(".local/share")))?;
        Some(data.join("flatpak"))
    });
    user.into_iter()
        .map(|d| d.join("exports/bin"))
        .chain(std::iter::once(PathBuf::from("/var/lib/flatpak/exports/bin")))
        .collect()
}

/// Where `exec` is installed: a Flatpak's exported launcher, else what `find_in_path` finds.
pub fn locate(exec: &str) -> Option<PathBuf> {
    match exec.trim().strip_prefix(FLATPAK_PREFIX) {
        Some(app_id) => flatpak_export_dirs().into_iter().map(|d| d.join(app_id.trim())).find(|p| p.is_file()),
        None => find_in_path(exec.trim()),
    }
}

/// How `exec` is packaged. A bare Flatpak app id or its exported launcher counts as Flatpak too.
pub fn sandbox_of(exec: &str) -> Sandbox {
    let exec = exec.trim();
    if let Some(app_id) = exec.strip_prefix(FLATPAK_PREFIX) {
        return Sandbox::Flatpak(app_id.trim().to_string());
    }
    match find_in_path(exec) {
        Some(path) => sandbox_of_path(&path, &flatpak_export_dirs()),
        None => Sandbox::None,
    }
}

/// How the program at `path` is packaged, judged by the directory it is in.
pub fn sandbox_of_path(path: &Path, flatpak_dirs: &[PathBuf]) -> Sandbox {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = path.parent().unwrap_or(Path::new(""));
    if flatpak_dirs.iter().any(|d| d == parent) {
        Sandbox::Flatpak(name)
    } else if SNAP_BIN_DIRS.iter().any(|d| parent == Path::new(d)) {
        // A snap's commands are `<snap>` and `<snap>.<app>`.
        Sandbox::Snap(name.split('.').next().unwrap_or_default().to_string())
    } else {
        Sandbox::None
    }
}

/// Installed Flatpak apps that are known engines, as (app id, exported launcher), user installs first.
fn installed_flatpaks(flatpak_dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut apps: Vec<(String, PathBuf)> = Vec::new();
    for dir in flatpak_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut found: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(id, path)| flatpak_engine(id).is_some() && path.is_file())
            .collect();
        found.sort();
        for (id, path) in found {
            if !apps.iter().any(|(known, _)| *known == id) {
                apps.push((id, path));
            }
        }
    }
    apps
}

/// Folders engines are installed or unzipped to on Windows, where they are rarely in `PATH`: the loader's own
/// folder first, so it can simply be put next to the engine.
fn windows_engine_dirs(engine: &str) -> Vec<PathBuf> {
    let own = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let programs = ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"].into_iter().filter_map(crate::platform::env_dir);
    let local = crate::platform::env_dir("LOCALAPPDATA").map(|d| d.join("Programs"));
    let parents = own.iter().cloned().chain(programs).chain(local);
    own.iter().cloned().chain(parents.map(|d| d.join(engine))).collect()
}

/// Installed engines in auto-detect order: for each of `KNOWN_ENGINES`, the one in `PATH` (on Windows also
/// those in `windows_engine_dirs`), then its Flatpak apps, then a Snap that isn't in `PATH`.
pub fn detect_engines() -> Vec<Engine> {
    let flatpak_dirs = flatpak_export_dirs();
    let flatpaks = installed_flatpaks(&flatpak_dirs);
    let mut engines: Vec<Engine> = Vec::new();
    for &name in KNOWN_ENGINES {
        if let Some(path) = find_in_path(name) {
            let sandbox = sandbox_of_path(&path, &flatpak_dirs);
            engines.push(Engine { exec: name.to_string(), sandbox, path: Some(path) });
        }
        for dir in windows_engine_dirs(name).into_iter().filter(|_| cfg!(windows)) {
            let found = crate::platform::executable_file(&dir.join(name));
            if let Some(path) = found.filter(|p| !engines.iter().any(|e| e.path.as_ref() == Some(p))) {
                let exec = path.to_string_lossy().into_owned();
                engines.push(Engine { exec, sandbox: Sandbox::None, path: Some(path) });
            }
        }
        for (app_id, path) in flatpaks.iter().filter(|(id, _)| flatpak_engine(id) == Some(name)) {
            engines.push(Engine {
                exec: format!("{}{}", FLATPAK_PREFIX, app_id),
                sandbox: Sandbox::Flatpak(app_id.clone()),
                path: Some(path.clone()),
            });
        }
        let has_snap = |engines: &[Engine]| engines.iter().any(|e| e.sandbox == Sandbox::Snap(name.to_string()));
        for dir in SNAP_BIN_DIRS {
            let path = Path::new(dir).join(name);
            if !has_snap(&engines) && find_in_path(&path.to_string_lossy()).is_some() {
                let exec = path.to_string_lossy().into_owned();
                engines.push(Engine { exec, sandbox: Sandbox::Snap(name.to_string()), path: Some(path) });
            }
        }
    }
    engines
}

/// "UZDoom", "UZDoom (Flatpak)", "GZDoom (Snap)": `utils::engine_name` plus how it is packaged.
pub fn engine_label(exec: &str) -> String {
    label(exec, &sandbox_of(exec))
}

/// Flatpak is only on Linux.
#[cfg(windows)]
pub fn document_portal_available() -> bool {
    false
}

/// Whether Flatpak can forward files through the document portal: it is mounted, or D-Bus can start it.
#[cfg(unix)]
pub fn document_portal_available() -> bool {
    let runtime_dir = crate::platform::env_dir("XDG_RUNTIME_DIR")
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    let doc = runtime_dir.join("doc");
    let mounted = std::fs::read_to_string("/proc/self/mountinfo")
        .is_ok_and(|info| info.lines().any(|l| l.split(' ').nth(4).map(Path::new) == Some(doc.as_path())));
    let home = crate::platform::home_dir().unwrap_or_default();
    let service_dirs = [
        home.join(".local/share/dbus-1/services"),
        PathBuf::from("/usr/local/share/dbus-1/services"),
        PathBuf::from("/usr/share/dbus-1/services"),
    ];
    mounted || service_dirs.iter().any(|d| d.join("org.freedesktop.portal.Documents.service").is_file())
}

/// The document id of a path the document portal exported (`/run/user/<uid>/doc/<id>/<name>`, or
/// `.../doc/by-app/<app id>/<id>/<name>`): how a Flatpak engine sees forwarded files, so its log shows
/// these instead of the real paths.
pub fn portal_doc_id(path: &Path) -> Option<String> {
    let parts: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let uid_ok = parts.len() >= 4 && parts[0] == "run" && parts[1] == "user" && parts[2].chars().all(|c| c.is_ascii_digit());
    if !uid_ok || parts[3] != "doc" {
        return None;
    }
    let rest = &parts[4..];
    let id = if rest.first().map(String::as_str) == Some("by-app") { rest.get(2) } else { rest.first() };
    // The id is followed by the file name.
    let tail = if rest.first().map(String::as_str) == Some("by-app") { 4 } else { 2 };
    (rest.len() == tail).then(|| id.cloned()).flatten()
}

/// The host files behind portal document ids (`GetHostPaths`, through busctl). Ids the portal doesn't
/// know, or no portal at all, are left out.
pub fn portal_host_paths(ids: &[String]) -> std::collections::HashMap<String, PathBuf> {
    if ids.is_empty() {
        return Default::default();
    }
    let output = Command::new("busctl")
        .args(["--user", "--timeout=3", "call", "org.freedesktop.portal.Documents", "/org/freedesktop/portal/documents"])
        .args(["org.freedesktop.portal.Documents", "GetHostPaths", "as"])
        .arg(ids.len().to_string())
        .args(ids)
        .output();
    match output {
        Ok(out) if out.status.success() => parse_busctl_host_paths(&String::from_utf8_lossy(&out.stdout)),
        _ => Default::default(),
    }
}

/// busctl's text form of an `a{say}` reply: `a{say} <count> "<id>" <len> <byte>... ...` (each path a
/// NUL-terminated byte string).
pub fn parse_busctl_host_paths(output: &str) -> std::collections::HashMap<String, PathBuf> {
    let mut found = std::collections::HashMap::new();
    let mut words = output.split_whitespace();
    if words.next() != Some("a{say}") {
        return found;
    }
    let count: usize = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
    for _ in 0..count {
        let (Some(id), Some(len)) = (words.next(), words.next().and_then(|w| w.parse::<usize>().ok())) else {
            break;
        };
        let mut bytes: Vec<u8> = words.by_ref().take(len).filter_map(|w| w.parse().ok()).collect();
        if bytes.last() == Some(&0) {
            bytes.pop();
        }
        found.insert(id.trim_matches('"').to_string(), crate::platform::path_from_bytes(bytes));
    }
    found
}

/// The path to hand to a sandbox: symlinks resolved, because the document portal exports a link's
/// target under the link's name, which then doesn't exist. Unresolvable paths are kept.
pub fn real_path(path: &Path) -> PathBuf {
    crate::platform::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Folders a Flatpak app may open, from the `filesystems=` line of `flatpak info --show-permissions`.
/// `host` counts as `/`; `xdg-*`, `host-os`/`host-etc` and denied (`!`) entries are skipped.
pub fn parse_flatpak_filesystems(permissions: &str, home: &Path) -> Vec<PathBuf> {
    let Some(line) = permissions.lines().find_map(|l| l.trim().strip_prefix("filesystems=")) else {
        return Vec::new();
    };
    line.split(';')
        .map(|entry| entry.trim())
        .filter(|entry| !entry.is_empty() && !entry.starts_with('!'))
        .map(|entry| entry.rsplit_once(':').filter(|(_, mode)| ["ro", "rw", "create"].contains(mode)).map_or(entry, |(p, _)| p))
        .filter_map(|entry| match entry {
            "host" => Some(PathBuf::from("/")),
            "home" => Some(home.to_path_buf()),
            _ if entry.starts_with("~/") => Some(home.join(&entry[2..])),
            _ if entry.starts_with('/') => Some(PathBuf::from(entry)),
            _ => None,
        })
        .collect()
}

/// Whether a Snap can read `path` (a real path): non-hidden home files, its own `~/snap/<name>`, and
/// removable media when `removable_media` is connected.
pub fn snap_can_read(path: &Path, home: &Path, snap: &str, removable_media: bool) -> bool {
    if let Ok(rest) = path.strip_prefix(home) {
        let first = rest.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned());
        return match first.as_deref() {
            Some("snap") => rest.starts_with(Path::new("snap").join(snap)),
            Some(first) => !first.starts_with('.'),
            None => true,
        };
    }
    removable_media && REMOVABLE_MEDIA_DIRS.iter().any(|d| path.starts_with(d))
}

/// Whether the snap's `removable-media` plug is connected (`snap connections <snap>`).
fn snap_removable_media_connected(snap: &str) -> bool {
    Command::new("snap")
        .args(["connections", snap])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .is_some_and(|out| {
            String::from_utf8_lossy(&out.stdout).lines().any(|line| {
                let cols: Vec<&str> = line.split_whitespace().collect();
                cols.first() == Some(&"removable-media") && cols.get(2).is_some_and(|slot| *slot != "-")
            })
        })
}

/// What keeps a sandboxed `exec` from opening `files` (IWAD and addons), with the fix; `None` if nothing.
/// Runs `flatpak info` / `snap connections` when it needs to know the granted permissions.
pub fn access_warning(exec: &str, files: &[PathBuf]) -> Option<String> {
    let home = crate::platform::home_dir().unwrap_or_default();
    let files: Vec<PathBuf> = files.iter().map(|f| real_path(f)).collect();
    match (Launcher::for_exec(exec), sandbox_of(exec)) {
        (Launcher::Flatpak { forward_files: true, .. }, _) => None,
        (Launcher::Flatpak { app_id, .. }, _) => flatpak_warning(exec, &app_id, &files, &home),
        (_, Sandbox::Snap(snap)) => snap_warning(exec, &snap, &files, &home),
        _ => None,
    }
}

/// Without the document portal: the folders of `files` the app wasn't granted, as one `flatpak override`.
fn flatpak_warning(exec: &str, app_id: &str, files: &[PathBuf], home: &Path) -> Option<String> {
    let permissions = Command::new("flatpak")
        .args(["info", "--show-permissions", app_id])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    let dirs = flatpak_missing_grants(&parse_flatpak_filesystems(&permissions, home), home, app_id, files);
    if dirs.is_empty() {
        return None;
    }
    let quote = |s: String| crate::platform::quote(&s);
    let grants: Vec<String> =
        dirs.iter().map(|d| quote(format!("--filesystem={}:ro", d.to_string_lossy()))).collect();
    Some(format!(
        "{} can't get files through the document portal (is xdg-desktop-portal installed?), so it only sees \
         folders it was granted. Grant the rest with: flatpak override --user {} {}",
        engine_label(exec),
        grants.join(" "),
        app_id
    ))
}

/// Where a Flatpak app keeps its own data, under the home folder.
const FLATPAK_DATA_DIR: &str = ".var/app";

/// The folder with the app's own data (`~/.var/app/<id>`), which it can always use.
pub fn flatpak_data_dir(app_id: &str) -> PathBuf {
    let home = crate::platform::home_dir().unwrap_or_default();
    home.join(FLATPAK_DATA_DIR).join(app_id)
}

/// Folders holding `files` that `granted` (plus the app's own `~/.var/app/<id>`) doesn't cover, with
/// folders inside another one left out.
pub fn flatpak_missing_grants(granted: &[PathBuf], home: &Path, app_id: &str, files: &[PathBuf]) -> Vec<PathBuf> {
    let own = home.join(FLATPAK_DATA_DIR).join(app_id);
    let mut dirs: Vec<PathBuf> = files
        .iter()
        .filter(|f| !f.starts_with(&own) && !granted.iter().any(|g| f.starts_with(g)))
        .filter_map(|f| f.parent().map(Path::to_path_buf))
        .collect();
    dirs.sort();
    dirs.dedup_by(|later, earlier| later.starts_with(&*earlier));
    dirs
}

/// Files a Snap can't read: outside home (or in a hidden folder there), or on unconnected removable media.
fn snap_warning(exec: &str, snap: &str, files: &[PathBuf], home: &Path) -> Option<String> {
    let name = engine_label(exec);
    let blocked: Vec<String> = files
        .iter()
        .filter(|f| !snap_can_read(f, home, snap, true))
        .map(|f| crate::ui::display_path(&f.to_string_lossy()))
        .collect();
    let on_media = files.iter().filter(|f| !snap_can_read(f, home, snap, false)).count() - blocked.len();
    let mut problems = Vec::new();
    if !blocked.is_empty() {
        problems.push(format!(
            "{} can only read files in your home folder (outside hidden folders) and on removable media; move: {}",
            name,
            blocked.join(", ")
        ));
    }
    if on_media > 0 && !snap_removable_media_connected(snap) {
        problems.push(format!(
            "{} needs removable media access for {}: sudo snap connect {}:removable-media",
            name,
            crate::utils::count_of(on_media, "file"),
            snap
        ));
    }
    (!problems.is_empty()).then(|| problems.join(". "))
}
