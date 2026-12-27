use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::types::ADDON_EXTENSIONS;

#[derive(Serialize, Deserialize, Clone)]
#[derive(Default)]
pub struct Config {
    /// Addons by key. Keys are opaque IDs: new addons use their absolute path, older configs used the
    /// file name. Show `addon_label()` to users and read `AddonInfo::path` for the file.
    pub addons: BTreeMap<String, AddonInfo>,
    pub addon_order: Vec<String>,
    /// Scan paths: folders searched recursively for addons on load and rescan.
    pub folders: BTreeMap<String, FolderInfo>,
    /// Expanded/collapsed state of folders in the Addons tree (any addon parent dir).
    #[serde(default)]
    pub tree_expanded: BTreeMap<String, bool>,
    /// The Addons tab lists the enabled addons in load order, without folders.
    #[serde(default)]
    pub order_view: bool,
    /// Addon files the user deleted that live under a scan path; rescans skip them.
    #[serde(default)]
    pub excluded_paths: BTreeSet<String>,
    #[serde(default)]
    pub settings: Settings,
    /// How the loader itself behaves (App Settings); not part of profiles.
    #[serde(default)]
    pub preferences: Preferences,
    /// Named snapshots of load order, enabled addons and launch options.
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
    /// Profile last saved or loaded; the header marks it modified when the current state differs.
    #[serde(default)]
    pub active_profile: Option<String>,
    #[serde(default)]
    pub missing_addons: Vec<String>,
    #[serde(default)]
    pub missing_scan_paths: Vec<String>,
    /// Problem found while loading (e.g. unreadable JSON), shown once in the TUI message bar.
    #[serde(skip)]
    pub load_warning: Option<String>,
    /// Config file this config must not be saved over: it exists but could neither be loaded nor
    /// backed up (see `Config::load`). `save()` to this path fails.
    #[serde(skip)]
    pub protected_path: Option<PathBuf>,
}

/// How the addon list names folders.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FolderNames {
    /// Without the path they all share.
    #[default]
    Short,
    Full,
    /// Only the last folder of the path.
    Last,
}

/// What the loader does once the game was started.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AfterLaunch {
    #[default]
    Console,
    Stay,
    Quit,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Preferences {
    pub folder_names: FolderNames,
    pub after_launch: AfterLaunch,
    /// Warn before a launch when the newest save won't load.
    pub check_save: bool,
    /// Rescan the scan paths when the config is loaded.
    pub scan_at_start: bool,
    /// Capture the mouse; off leaves it to the terminal (selecting text).
    pub mouse: bool,
    /// Scroll further per step while the wheel is turned fast.
    pub fast_wheel: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            folder_names: FolderNames::default(),
            after_launch: AfterLaunch::default(),
            check_save: true,
            scan_at_start: true,
            mouse: true,
            fast_wheel: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub show_suggestions: bool,
    #[serde(default)]
    pub pre_args: String,
    #[serde(default)]
    pub post_args: String,
    /// IWAD passed with `-iwad`; empty lets the engine choose.
    #[serde(default)]
    pub iwad: String,
    /// `-skill` 1..=5; `None` uses the engine default.
    #[serde(default)]
    pub skill: Option<u8>,
    /// Arguments for `-warp` (e.g. `1 3` or `7`); empty starts normally.
    #[serde(default)]
    pub warp: String,
    /// Game executable (name in `PATH` or a path); empty = auto-detect (`utils::KNOWN_ENGINES`).
    #[serde(default)]
    pub executable: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_suggestions: true,
            pre_args: String::new(),
            post_args: String::new(),
            iwad: String::new(),
            skill: None,
            warp: String::new(),
            executable: String::new(),
        }
    }
}

impl Settings {
    /// Fix values a hand-edited config may have out of range: `skill` is clamped to 1..=5.
    pub fn normalize(&mut self) {
        self.skill = self.skill.map(|s| s.clamp(1, 5));
    }
}

/// What `Config::import_setup` produced.
#[derive(Debug, Clone, Default)]
pub struct ImportResult {
    /// The imported setup as a profile (not saved or applied yet).
    pub profile: Profile,
    /// Files that weren't addons yet and were added (disabled).
    pub added: Vec<String>,
    /// Files that couldn't be added, with the reason.
    pub problems: Vec<String>,
    /// Enabled addons that scanning the new files' folders found at a new path and disabled
    /// (`ScanSummary::disabled`).
    pub disabled: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Full load order (addon keys) when the profile was saved.
    pub addon_order: Vec<String>,
    /// Keys of the enabled addons.
    pub enabled: Vec<String>,
    /// Launch options; `show_suggestions` is not restored.
    pub settings: Settings,
}

impl Profile {
    /// Enabled addon keys in load order.
    pub fn launch_order(&self) -> Vec<&String> {
        self.addon_order.iter().filter(|k| self.enabled.contains(k)).collect()
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AddonInfo {
    pub path: String,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct FolderInfo {
    pub expanded: bool,
    #[serde(default)]
    pub selected: bool,
}


impl Config {
    pub fn load(path: &Path) -> Self {
        // Read bytes, not a String: invalid UTF-8 is then a parse error like any other bad JSON.
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                info!("No config at {} yet, starting with defaults", path.display());
                return Config::default();
            }
            Err(e) => {
                warn!("Cannot read config {}: {}", path.display(), e);
                return Self::unusable(path, &format!("could not be read ({})", e));
            }
        };
        info!("Config loaded from {}", path.display());
        let mut loaded: Self = match serde_json::from_slice(&bytes) {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to parse config: {}, using default", e);
                return Self::unusable(path, &format!("is invalid ({})", e));
            }
        };
        loaded.settings.normalize();
        for profile in loaded.profiles.values_mut() {
            profile.settings.normalize();
        }
        loaded.normalize_order();
        loaded.normalize_scan_paths();
        let summary =
            if loaded.preferences.scan_at_start { loaded.rescan_configured_folders() } else { ScanSummary::default() };
        if !summary.disabled.is_empty() {
            loaded.load_warning = Some(format!(
                "Found at a new path and disabled until you check them: {}",
                summary.disabled.join(", ")
            ));
        }
        loaded.check_addon_paths();
        loaded
    }

    /// Empty config for a file that exists but can't be used (`problem` says why). The file is copied
    /// to `<name>.invalid-<time>` first; if even that fails, the returned config refuses to save over
    /// it (`protected_path`), so the original is never replaced by an empty config.
    fn unusable(path: &Path, problem: &str) -> Self {
        let mut config = Config::default();
        let warning = match Self::backup_invalid(path) {
            Ok(backup) => format!(
                "Config {} {}. It was backed up to {}; starting empty.",
                path.display(), problem, backup.display()
            ),
            Err(err) => {
                config.protected_path = Some(path.to_path_buf());
                format!(
                    "Config {} {} and could not be backed up ({}); starting empty. Changes will NOT be saved this session.",
                    path.display(), problem, err
                )
            }
        };
        warn!("{}", warning);
        config.load_warning = Some(warning);
        config
    }

    /// Copy an unparseable config aside so the empty default saved on exit doesn't destroy it.
    fn backup_invalid(path: &Path) -> io::Result<PathBuf> {
        let backup = Self::backup_path(path, "invalid");
        fs::copy(path, &backup)?;
        Ok(backup)
    }

    /// `<config>.<tag>-<unix time>` next to `path`.
    pub fn backup_path(path: &Path, tag: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}-{}", tag, stamp));
        path.with_file_name(name)
    }

    /// Forget all addons and scan paths (and the tree state, exclusions and missing lists that go with
    /// them). Launch options and profiles are kept; profiles match again once the same folders are added.
    pub fn clear_addons(&mut self) {
        self.addons.clear();
        self.addon_order.clear();
        self.folders.clear();
        self.tree_expanded.clear();
        self.excluded_paths.clear();
        self.missing_addons.clear();
        self.missing_scan_paths.clear();
    }

    /// Back to a fresh config: also drops launch options and profiles (App Settings are kept).
    pub fn reset(&mut self) {
        let show_suggestions = self.settings.show_suggestions;
        let protected_path = self.protected_path.take();
        *self = Config { preferences: self.preferences.clone(), ..Config::default() };
        self.settings.show_suggestions = show_suggestions;
        self.protected_path = protected_path;
    }

    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }

    /// Write the config atomically (temp file, fsync, rename) so a crash can't leave a truncated file.
    /// A symlinked config (dotfiles, Syncthing) stays a symlink: its target is written instead.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if self.protected_path.as_deref() == Some(path) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("not saving over {}: it could not be loaded or backed up", path.display()),
            ));
        }
        let target = Self::symlink_target(path).unwrap_or_else(|| path.to_path_buf());
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp_name = target.file_name().unwrap_or_default().to_os_string();
        tmp_name.push(".tmp");
        let tmp = target.with_file_name(tmp_name);
        {
            use std::io::Write;
            let mut file = fs::File::create(&tmp)?;
            file.write_all(self.to_json()?.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp, &target)?;
        if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
            // Make the rename itself durable; not every filesystem supports syncing a directory.
            let _ = fs::File::open(dir).and_then(|d| d.sync_all());
        }
        info!("Config saved to {}", target.display());
        Ok(())
    }

    /// Final file a symlinked `path` points to (even if it doesn't exist yet), or `None` if `path` is
    /// not a symlink.
    fn symlink_target(path: &Path) -> Option<PathBuf> {
        if !fs::symlink_metadata(path).ok()?.file_type().is_symlink() {
            return None;
        }
        crate::platform::canonicalize(path).ok().or_else(|| {
            // Dangling link: follow it one step (relative targets are relative to the link's folder).
            let link = fs::read_link(path).ok()?;
            Some(path.parent().map(|dir| dir.join(&link)).unwrap_or(link))
        })
    }

    pub fn selected_count(&self) -> usize {
        self.addon_order
            .iter()
            .filter(|n| self.addons.get(*n).map(|a| a.enabled).unwrap_or(false))
            .count()
    }

    pub fn total_count(&self) -> usize {
        self.addons.len()
    }

    pub fn check_addon_paths(&mut self) {
        let mut missing = Vec::new();
        for (name, addon) in &self.addons {
            if !Path::new(&addon.path).exists() {
                missing.push(name.clone());
            }
        }
        self.missing_addons = missing;

        let mut missing_paths = Vec::new();
        for folder_path in self.folders.keys() {
            if !Path::new(folder_path).exists() {
                missing_paths.push(folder_path.clone());
            }
        }
        self.missing_scan_paths = missing_paths;
    }

    pub fn clear_missing_addons(&mut self) {
        let mut addons_to_remove = Vec::new();
        for name in &self.missing_addons {
            if self.addons.contains_key(name) {
                addons_to_remove.push(name.clone());
                self.addon_order.retain(|n| n != name);
                self.addons.remove(name);
            }
        }
        self.missing_addons.clear();

        let scan_path_count = self.missing_scan_paths.len();
        for path in &self.missing_scan_paths {
            self.folders.remove(path);
        }
        self.missing_scan_paths.clear();

        info!("Removed {} missing addons and {} missing mod folders from config", addons_to_remove.len(), scan_path_count);
    }

    /// Where to look for missing addons: existing scan folders first, then `$HOME`.
    pub fn missing_search_roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = self
            .folders
            .keys()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .collect();
        roots.extend(crate::platform::home_dir());
        roots
    }

    /// (key, file name) of every missing addon, the input for `search_missing_addons`.
    pub fn missing_file_names(&self) -> Vec<(String, String)> {
        self.missing_addons
            .iter()
            .filter(|key| self.addons.contains_key(*key))
            .map(|key| (key.clone(), self.addon_label(key)))
            .collect()
    }

    /// Record paths found by `search_missing_addons` and keep the rest marked as missing. A found file
    /// that another addon already uses is ignored. Returns how many addons got a new path.
    /// A file name doesn't prove it is the same addon (many mods ship a `maps.wad`), so an enabled
    /// addon that gets a new path is disabled and named in `MissingApplied::disabled`, as in a rescan.
    pub fn apply_missing_search(&mut self, result: &MissingSearch) -> MissingApplied {
        let mut applied = MissingApplied::default();
        for (key, path) in &result.found {
            let path = path.to_string_lossy().to_string();
            if self.key_for_path(&path).is_some() {
                continue;
            }
            if let Some(info) = self.addons.get_mut(key) {
                info.path = path;
                if info.enabled {
                    info.enabled = false;
                    applied.disabled.push(self.addon_label(key));
                }
                self.missing_addons.retain(|k| k != key);
                applied.applied += 1;
            }
        }
        applied
    }

    /// File name shown for an addon (falls back to the key).
    pub fn addon_label(&self, key: &str) -> String {
        self.addons
            .get(key)
            .and_then(|a| Path::new(&a.path).file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| key.to_string())
    }

    /// Unused key for a new addon at `path`: the path itself, or `path#2`, `path#3`, ... when that is
    /// taken (a relocated addon keeps its old path as key while its file lives elsewhere).
    pub fn fresh_key(&self, path: &str) -> String {
        if !self.addons.contains_key(path) {
            return path.to_string();
        }
        (2..)
            .map(|n| format!("{}#{}", path, n))
            .find(|key| !self.addons.contains_key(key))
            .expect("unbounded range")
    }

    pub fn key_for_path(&self, path: &str) -> Option<String> {
        self.addons
            .iter()
            .find(|(_, a)| a.path == path)
            .map(|(key, _)| key.clone())
    }

    pub fn snapshot_profile(&self) -> Profile {
        Profile {
            addon_order: self.addon_order.clone(),
            enabled: self
                .addon_order
                .iter()
                .filter(|k| self.addons.get(*k).is_some_and(|a| a.enabled))
                .cloned()
                .collect(),
            settings: self.settings.clone(),
        }
    }

    /// Save the current state as `name` (replacing a profile with that name) and make it active.
    pub fn save_profile(&mut self, name: &str) {
        self.profiles.insert(name.to_string(), self.snapshot_profile());
        self.active_profile = Some(name.to_string());
    }

    /// Turn an imported setup into a profile without changing the current one: files it names that
    /// aren't addons yet are added (disabled, through `add_files`), and the profile enables exactly its
    /// files, in its order, ahead of everything else. Settings it doesn't name are taken from the current
    /// ones. Files that can't be added (missing, IWADs, ...) are listed in `ImportResult::problems`.
    /// Find the files of an import that were given as relative paths and aren't in the folder they
    /// were resolved from (`imported.base_dir`), and the document portal paths of a Flatpak engine's
    /// log that the portal couldn't map back (matched by file name): among the addons (in load order),
    /// then under the scan paths. A match ends with the whole relative path (`Lexicon/base.pk3` matches
    /// `.../mods/Lexicon/base.pk3`, not `.../other/base.pk3`). Found files replace the others and are
    /// listed in `imported.located`.
    pub fn locate_imported_files(&self, imported: &mut crate::import::Imported) {
        use std::path::Component;
        let base = imported.base_dir.clone();
        // (index in files, the relative path without leading `..`/`.`, what the source said)
        let missing: Vec<(usize, PathBuf, String)> = imported
            .files
            .iter()
            .enumerate()
            .filter_map(|(i, file)| {
                if crate::engine::portal_doc_id(file).is_some() {
                    let name = PathBuf::from(file.file_name()?);
                    return Some((i, name, file.to_string_lossy().into_owned()));
                }
                if file.exists() {
                    return None;
                }
                let given = file.strip_prefix(base.as_ref()?).ok()?;
                let tail: PathBuf = given
                    .components()
                    .rev()
                    .take_while(|c| matches!(c, Component::Normal(_)))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                (!tail.as_os_str().is_empty()).then(|| (i, tail, given.to_string_lossy().into_owned()))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let mut found: Vec<Vec<PathBuf>> = vec![Vec::new(); missing.len()];
        let add = |path: &Path, found: &mut Vec<Vec<PathBuf>>| {
            for (j, (_, tail, _)) in missing.iter().enumerate() {
                if path.ends_with(tail) && !found[j].iter().any(|p| p == path) {
                    found[j].push(path.to_path_buf());
                }
            }
        };
        for key in &self.addon_order {
            if let Some(addon) = self.addons.get(key) {
                add(Path::new(&addon.path), &mut found);
            }
        }
        let wanted: std::collections::HashSet<std::ffi::OsString> = missing
            .iter()
            .zip(&found)
            .filter(|(_, f)| f.is_empty())
            .filter_map(|((_, tail, _), _)| tail.file_name().map(|n| n.to_os_string()))
            .collect();
        if !wanted.is_empty() {
            for root in self.folders.keys() {
                for entry in crate::utils::walk_visible(walkdir::WalkDir::new(root).sort_by_file_name()) {
                    if wanted.contains(entry.file_name()) && entry.path().is_file() {
                        add(entry.path(), &mut found);
                    }
                }
            }
        }
        for ((i, _, given), paths) in missing.into_iter().zip(found) {
            if let Some(path) = paths.first() {
                imported.files[i] = path.clone();
                imported.located.push(crate::import::Located { given, path: path.clone(), matches: paths.len() });
            }
        }
    }

    /// The profile that is the same setup as `imported`, if there is one. Only when all its files are addons already:
    /// nothing is added to find out.
    pub fn profile_like(&self, imported: &crate::import::Imported) -> Option<String> {
        let known = |f: &PathBuf| self.key_for_path(&Self::resolve_addon_path(f).to_string_lossy()).is_some();
        if self.profiles.is_empty() || !imported.files.iter().all(known) {
            return None;
        }
        let mut config = self.clone();
        let profile = config.import_setup(imported).profile;
        config.apply_profile_data(&profile);
        config.matching_profile().cloned()
    }

    pub fn import_setup(&mut self, imported: &crate::import::Imported) -> ImportResult {
        let mut result = ImportResult::default();
        let before: BTreeMap<String, (String, bool)> =
            self.addons.iter().map(|(k, a)| (k.clone(), (a.path.clone(), a.enabled))).collect();
        let mut keys: Vec<String> = Vec::new();
        for file in &imported.files {
            let path = Self::resolve_addon_path(file).to_string_lossy().to_string();
            let key = match self.key_for_path(&path) {
                Some(key) => Some(key),
                None => match self.add_files(std::slice::from_ref(file)) {
                    Ok(summary) => {
                        result.disabled.extend(summary.disabled);
                        result.added.push(path.clone());
                        self.key_for_path(&path)
                    }
                    Err(problems) => {
                        result.problems.extend(problems);
                        None
                    }
                },
            };
            if let Some(key) = key.filter(|k| !keys.contains(k)) {
                keys.push(key);
            }
        }
        // add_files enabled what it added; the current setup stays as it was, except for addons its
        // scans relocated (disabled until checked, listed in `disabled`).
        for (key, addon) in self.addons.iter_mut() {
            addon.enabled = before.get(key).is_some_and(|(path, enabled)| *enabled && *path == addon.path);
        }

        let mut settings = self.settings.clone();
        if let Some(v) = &imported.executable {
            settings.executable = v.clone();
        }
        if let Some(v) = &imported.pre_args {
            settings.pre_args = v.clone();
        }
        if let Some(v) = &imported.post_args {
            settings.post_args = v.clone();
        }
        if let Some(v) = &imported.iwad {
            settings.iwad = v.clone();
        }
        if let Some(v) = imported.skill {
            settings.skill = v;
        }
        if let Some(v) = &imported.warp {
            settings.warp = v.clone();
        }
        let mut addon_order = keys.clone();
        addon_order.extend(self.addon_order.iter().filter(|k| !keys.contains(k)).cloned());
        result.profile = Profile { addon_order, enabled: keys, settings };
        result
    }

    /// Make `profile` the current setup (load order, enabled addons, launch options except
    /// `show_suggestions`) without naming it; returns how many of its addons no longer exist.
    pub fn apply_profile_data(&mut self, profile: &Profile) -> usize {
        let mut order: Vec<String> =
            profile.addon_order.iter().filter(|k| self.addons.contains_key(*k)).cloned().collect();
        for key in &self.addon_order {
            if !order.contains(key) {
                order.push(key.clone());
            }
        }
        self.addon_order = order;
        for (key, addon) in self.addons.iter_mut() {
            addon.enabled = profile.enabled.contains(key);
        }
        let show_suggestions = self.settings.show_suggestions;
        self.settings = Settings { show_suggestions, ..profile.settings.clone() };
        profile.enabled.iter().filter(|k| !self.addons.contains_key(*k)).count()
    }

    /// Restore a profile: its order first (addons added since then keep their relative order at the
    /// end), exactly its enabled addons, and its launch options. Returns how many of its addons no
    /// longer exist.
    pub fn apply_profile(&mut self, name: &str) -> Option<usize> {
        let profile = self.profiles.get(name)?.clone();
        let missing = self.apply_profile_data(&profile);
        self.active_profile = Some(name.to_string());
        Some(missing)
    }

    pub fn delete_profile(&mut self, name: &str) {
        self.profiles.remove(name);
        if self.active_profile.as_deref() == Some(name) {
            self.active_profile = None;
        }
    }

    /// Rename a profile; refuses to overwrite another one.
    pub fn rename_profile(&mut self, from: &str, to: &str) -> bool {
        if from == to || self.profiles.contains_key(to) {
            return from == to;
        }
        let Some(profile) = self.profiles.remove(from) else {
            return false;
        };
        self.profiles.insert(to.to_string(), profile);
        if self.active_profile.as_deref() == Some(from) {
            self.active_profile = Some(to.to_string());
        }
        true
    }

    /// True when the active profile would launch something different from the current state
    /// (enabled addons in order, or launch options).
    pub fn active_profile_modified(&self) -> bool {
        self.active_profile.as_ref().and_then(|n| self.profiles.get(n)).is_some_and(|p| self.differs_from(p))
    }

    /// A profile that would launch the same as the current state, if there is one: the active one, else the first.
    pub fn matching_profile(&self) -> Option<&String> {
        let matching = |name: &&String| self.profiles.get(*name).is_some_and(|p| !self.differs_from(p));
        self.active_profile.iter().find(matching).or_else(|| self.profiles.keys().find(matching))
    }

    /// `profile` would launch something different from the current state.
    fn differs_from(&self, profile: &Profile) -> bool {
        let current = self.snapshot_profile();
        let existing: Vec<&String> = profile
            .launch_order()
            .into_iter()
            .filter(|k| self.addons.contains_key(*k))
            .collect();
        let same_engine = crate::engine::same_engine(&current.settings.executable, &profile.settings.executable);
        let compared = |s: &Settings| Settings { show_suggestions: true, executable: String::new(), ..s.clone() };
        let settings_differ = !same_engine || compared(&current.settings) != compared(&profile.settings);
        existing != current.launch_order() || settings_differ
    }

    pub fn set_all_enabled(&mut self, enabled: bool) {
        for addon in self.addons.values_mut() {
            addon.enabled = enabled;
        }
    }

    /// Add addons (in `other`'s order) and folders that this config doesn't have yet. Addons are
    /// matched by path; an addon enabled in `other` gets enabled here too.
    pub fn merge(&mut self, other: Config) {
        for key in &other.addon_order {
            let Some(addon) = other.addons.get(key) else {
                continue;
            };
            match self.key_for_path(&addon.path) {
                Some(existing) => {
                    if addon.enabled {
                        if let Some(info) = self.addons.get_mut(&existing) {
                            info.enabled = true;
                        }
                    }
                }
                None => {
                    let key = if self.addons.contains_key(key) { self.fresh_key(&addon.path) } else { key.clone() };
                    self.addons.insert(key.clone(), addon.clone());
                    self.addon_order.push(key);
                }
            }
        }
        for (folder, info) in other.folders {
            self.folders.entry(folder).or_insert(info);
        }
    }

    pub fn toggle_addon(&mut self, key: &str) {
        if let Some(info) = self.addons.get_mut(key) {
            info.enabled = !info.enabled;
        }
    }

    pub fn delete_addon(&mut self, key: &str) {
        if let Some(addon) = self.addons.remove(key) {
            if self.is_under_scan_path(Path::new(&addon.path)) {
                self.excluded_paths.insert(addon.path);
            }
        }
        self.addon_order.retain(|n| n != key);
    }

    /// Delete one tree folder: a scan path is removed entirely (see `remove_scan_path`); otherwise the
    /// addons directly inside it are deleted, and files under a scan path are remembered in
    /// `excluded_paths` so a rescan doesn't bring them back.
    pub fn delete_folder(&mut self, folder_path: &str) {
        if self.folders.contains_key(folder_path) {
            self.remove_scan_path(folder_path);
            self.tree_expanded.remove(folder_path);
            return;
        }
        for name in &self.addons_in_folder(folder_path) {
            self.delete_addon(name);
        }
        self.tree_expanded.remove(folder_path);
    }

    /// Stop scanning `folder_path` and drop every addon found under it (recursively), except ones
    /// another scan path still covers.
    pub fn remove_scan_path(&mut self, folder_path: &str) {
        self.folders.remove(folder_path);
        let root = Path::new(folder_path);
        let to_remove: Vec<String> = self
            .addons
            .iter()
            .filter(|(_, a)| {
                let path = Path::new(&a.path);
                path.starts_with(root) && !self.is_under_scan_path(path)
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in &to_remove {
            self.addons.remove(name);
        }
        self.addon_order.retain(|n| !to_remove.contains(n));
        self.excluded_paths.retain(|p| !Path::new(p).starts_with(root));
        self.missing_scan_paths.retain(|p| p != folder_path);
    }

    pub fn is_under_scan_path(&self, path: &Path) -> bool {
        self.folders.keys().any(|folder| path.starts_with(folder))
    }

    /// Scan paths nested inside another scan path are redundant (scans are recursive). Older versions
    /// added them when a tree folder was expanded, so move them to `tree_expanded`.
    /// The same folder spelled differently ("/mods" and "/mods/") is merged into one entry first.
    pub fn normalize_scan_paths(&mut self) {
        let folders = std::mem::take(&mut self.folders);
        for (key, info) in folders {
            let normalized = Path::new(&key).components().collect::<PathBuf>().to_string_lossy().to_string();
            self.folders.entry(normalized).or_insert(info);
        }
        let keys: Vec<String> = self.folders.keys().cloned().collect();
        for key in &keys {
            let nested = keys
                .iter()
                .any(|other| other != key && Path::new(key).starts_with(other));
            if nested {
                if let Some(info) = self.folders.remove(key) {
                    self.tree_expanded.entry(key.clone()).or_insert(info.expanded);
                }
            }
        }
    }

    pub fn addon_path(&self, key: &str) -> Option<PathBuf> {
        self.addons.get(key).map(|a| PathBuf::from(&a.path))
    }

    pub fn rescan_configured_folders(&mut self) -> ScanSummary {
        let mut summary = ScanSummary::default();
        let configured_paths: Vec<String> = self.folders.keys().cloned().collect();
        for folder_path in &configured_paths {
            match crate::platform::canonicalize(Path::new(folder_path)) {
                Ok(canonical) => self.import_scanned(&canonical, &mut summary),
                Err(e) => warn!("Cannot canonicalize folder {}: {}", folder_path, e),
            }
        }
        if summary != ScanSummary::default() {
            info!("Folders rescan: {}", summary.describe());
        }
        summary
    }

    /// Add the addons found under `folder` (disabled, keyed by path). A missing addon that was under the
    /// same scan path, with the same file name, is pointed at a newly found file instead ("relocated"),
    /// keeping its key and load order. A file name alone doesn't prove it is the same addon (many mods
    /// ship a `maps.wad`), so a relocated addon that was enabled is disabled and named in the summary
    /// for the user to check.
    fn import_scanned(&mut self, folder: &Path, summary: &mut ScanSummary) {
        for path in Self::scan_folder_for_addons(folder) {
            if self.excluded_paths.contains(&path) || self.key_for_path(&path).is_some() {
                continue;
            }
            let file_name = Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let moved = self
                .addons
                .iter_mut()
                .find(|(_, a)| {
                    let old = Path::new(&a.path);
                    old.starts_with(folder)
                        && !old.exists()
                        && old.file_name().is_some_and(|n| n.to_string_lossy() == file_name)
                });
            match moved {
                Some((key, existing)) => {
                    info!("Addon {} moved: {} -> {}", key, existing.path, path);
                    existing.path = path;
                    summary.relocated += 1;
                    if existing.enabled {
                        existing.enabled = false;
                        summary.disabled.push(file_name);
                    }
                }
                None => {
                    info!("Adding new addon from folder: {}", path);
                    let key = self.fresh_key(&path);
                    self.addon_order.push(key.clone());
                    self.addons.insert(key, AddonInfo { path, enabled: false });
                    summary.added += 1;
                }
            }
        }
    }

    /// Absolute paths of all addon files under `folder` (`ADDON_EXTENSIONS`; a `.zip` only if it looks
    /// like a mod, since any archive can be one; IWADs excluded: they are picked in Launch
    /// Options), skipping hidden and trash directories. Symlinked files count (as the link's path);
    /// symlinked directories are not entered.
    fn scan_folder_for_addons(folder: &std::path::Path) -> Vec<String> {
        crate::utils::walk_visible(walkdir::WalkDir::new(folder).sort_by_file_name())
            .filter(|e| {
                e.path().is_file()
                && ADDON_EXTENSIONS.contains(
                    &e.path().extension().map(|ext| ext.to_string_lossy().to_lowercase()).as_deref().unwrap_or("")
                )
                && !crate::iwad::is_iwad(e.path())
                && (!crate::utils::has_extension(e.path(), &["zip"]) || crate::contents::is_mod_zip(e.path()))
            })
            .map(|entry| entry.path().to_string_lossy().to_string())
            .collect()
    }

    pub fn get_ordered_enabled(&self) -> Vec<(String, PathBuf)> {
        self.addon_order
            .iter()
            .filter_map(|name| {
                self.addons
                    .get(name)
                    .filter(|a| a.enabled)
                    .map(|a| (name.clone(), PathBuf::from(&a.path)))
            })
            .collect()
    }

    pub fn set_folder_expanded(&mut self, folder_path: &str, expanded: bool) {
        self.tree_expanded.insert(folder_path.to_string(), expanded);
    }

    /// Tree folders are expanded unless collapsed by the user (or by an older config's scan path entry).
    pub fn get_folder_expanded(&self, folder_path: &str) -> bool {
        self.tree_expanded
            .get(folder_path)
            .copied()
            .or_else(|| self.folders.get(folder_path).map(|f| f.expanded))
            .unwrap_or(true)
    }

    pub fn toggle_folder_selection(&mut self, folder_path: &str) {
        if let Some(folder) = self.folders.get_mut(folder_path) {
            folder.selected = !folder.selected;
        }
    }

    /// Enable all of `keys`, or disable them all if they are all enabled already.
    pub fn toggle_group(&mut self, keys: &[String]) {
        let all_enabled = keys
            .iter()
            .all(|k| self.addons.get(k).is_some_and(|a| a.enabled));
        for key in keys {
            if let Some(addon) = self.addons.get_mut(key) {
                addon.enabled = !all_enabled;
            }
        }
    }

    pub fn toggle_addons_in_folder(&mut self, folder_path: &str) {
        let keys = self.addons_in_folder(folder_path);
        self.toggle_group(&keys);
    }

    /// Keys (in load order) of the addons directly inside `folder` (see `addon_folder`).
    pub fn addons_in_folder(&self, folder: &str) -> Vec<String> {
        self.addon_order
            .iter()
            .filter(|key| self.addons.contains_key(*key) && self.addon_folder(key) == folder)
            .cloned()
            .collect()
    }

    pub fn select_all_folders(&mut self) {
        for folder in self.folders.values_mut() {
            folder.selected = true;
        }
    }

    pub fn deselect_all_folders(&mut self) {
        for folder in self.folders.values_mut() {
            folder.selected = false;
        }
    }

    pub fn selected_folder_count(&self) -> usize {
        self.folders.values().filter(|f| f.selected).count()
    }

    pub fn move_up(&mut self, name: &str) {
        if let Some(pos) = self.addon_order.iter().position(|n| n == name) {
            if pos > 0 {
                self.addon_order.swap(pos, pos - 1);
            }
        }
    }

    pub fn move_down(&mut self, name: &str) {
        if let Some(pos) = self.addon_order.iter().position(|n| n == name) {
            if pos < self.addon_order.len() - 1 {
                self.addon_order.swap(pos, pos + 1);
            }
        }
    }

    /// Directory an addon lives in, as shown in the tree ("Root" if its path has no parent).
    pub fn addon_folder(&self, key: &str) -> String {
        self.addons
            .get(key)
            .and_then(|a| Path::new(&a.path).parent().map(|p| p.to_string_lossy().to_string()))
            .unwrap_or_else(|| "Root".to_string())
    }

    /// The path all addon folders start with, which says nothing about any of them: their names are shown
    /// without it. `None` when there is nothing to gain: a single folder, or next to nothing in common.
    pub fn shared_folder(&self) -> Option<PathBuf> {
        let folders: BTreeSet<PathBuf> = self.addons.keys().map(|key| PathBuf::from(self.addon_folder(key))).collect();
        let mut rest = folders.iter();
        let mut shared = rest.next()?.clone();
        for folder in rest {
            while !folder.starts_with(&shared) {
                if !shared.pop() {
                    return None; // nothing in common: other drives, or relative paths
                }
            }
        }
        // A folder with the others in it keeps its name.
        if folders.contains(&shared) {
            shared.pop();
        }
        let home = crate::platform::home_dir();
        (folders.len() > 1 && shared.parent().is_some() && home.is_none_or(|h| !h.starts_with(&shared))).then_some(shared)
    }

    /// Contiguous runs of `addon_order` with the same folder, as (folder, index range). Each run is one
    /// folder header in the Addons tree. Keys without an addon belong to the run they sit in.
    pub fn folder_runs(&self) -> Vec<(String, std::ops::Range<usize>)> {
        let mut runs: Vec<(String, std::ops::Range<usize>)> = Vec::new();
        for (i, key) in self.addon_order.iter().enumerate() {
            let folder = (self.addons.contains_key(key)).then(|| self.addon_folder(key));
            match (runs.last_mut(), folder) {
                (Some((_, range)), None) => range.end = i + 1,
                (Some((last, range)), Some(folder)) if *last == folder => range.end = i + 1,
                (_, folder) => runs.push((folder.unwrap_or_default(), i..i + 1)),
            }
        }
        runs
    }

    /// Swap run `run` (see `folder_runs`) with its neighbour above (`direction < 0`) or below. Returns the
    /// run index the moved block ends up in (runs of the same folder that become adjacent merge), or
    /// `None` when there is no neighbour in that direction.
    pub fn move_run(&mut self, run: usize, direction: isize) -> Option<usize> {
        let runs = self.folder_runs();
        let target = run.checked_add_signed(direction.signum())?;
        if run >= runs.len() || target >= runs.len() || direction == 0 {
            return None;
        }
        let (upper, lower) = if direction < 0 { (target, run) } else { (run, target) };
        let upper = runs[upper].1.clone();
        let lower = runs[lower].1.clone();
        let moved_start = if direction < 0 { upper.start } else { upper.start + lower.len() };

        let swapped: Vec<String> = self.addon_order[lower.clone()]
            .iter()
            .chain(&self.addon_order[upper.clone()])
            .cloned()
            .collect();
        self.addon_order.splice(upper.start..lower.end, swapped);

        self.folder_runs().iter().position(|(_, range)| range.contains(&moved_start))
    }

    /// Move run `run` (see `folder_runs`) to before run `gap` (the number of runs: to the end). Returns the
    /// run index the moved block ends up in, or `None` if it stays where it is.
    pub fn move_run_to(&mut self, run: usize, gap: usize) -> Option<usize> {
        let runs = self.folder_runs();
        if run >= runs.len() || gap > runs.len() || gap == run || gap == run + 1 {
            return None;
        }
        let range = runs[run].1.clone();
        let mut at = runs.get(gap).map_or(self.addon_order.len(), |(_, r)| r.start);
        let block: Vec<String> = self.addon_order.drain(range.clone()).collect();
        if at > range.start {
            at -= block.len();
        }
        self.addon_order.splice(at..at, block);
        self.folder_runs().iter().position(|(_, range)| range.contains(&at))
    }

    /// Move addon `key` to before what is at `place` in the load order now (its length: to the end).
    pub fn move_addon_to(&mut self, key: &str, place: usize) {
        let Some(from) = self.addon_order.iter().position(|k| k == key) else {
            return;
        };
        if place <= self.addon_order.len() {
            let moved = self.addon_order.remove(from);
            self.addon_order.insert(place - usize::from(place > from), moved);
        }
    }

    /// Drop order entries without an addon (and duplicates); append addons missing from the order.
    pub fn normalize_order(&mut self) {
        let mut seen = BTreeSet::new();
        let addons = &self.addons;
        self.addon_order
            .retain(|key| addons.contains_key(key) && seen.insert(key.clone()));
        for key in self.addons.keys() {
            if !seen.contains(key) {
                self.addon_order.push(key.clone());
            }
        }
    }

    /// Absolute path for an addon file: the parent directory is canonicalized, the file name is kept,
    /// so a symlinked addon stays the link (and its folder stays the link's folder).
    pub fn resolve_addon_path(path: &Path) -> PathBuf {
        let parent = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        match (crate::platform::canonicalize(&parent), path.file_name()) {
            (Ok(dir), Some(name)) => dir.join(name),
            _ => path.to_path_buf(),
        }
    }

    /// Why `path` can't be added as an addon file, or `None` if it can: it must be an existing
    /// addon file (`ADDON_EXTENSIONS`, symlinks are followed) that isn't an IWAD.
    pub fn addon_file_problem(path: &Path) -> Option<String> {
        let is_addon = path
            .extension()
            .is_some_and(|ext| ADDON_EXTENSIONS.contains(&ext.to_string_lossy().to_lowercase().as_str()));
        let problem = if !path.exists() {
            "not found"
        } else if path.is_dir() {
            "is a directory (use --folder or add it as a folder)"
        } else if !path.is_file() || !is_addon {
            "only .wad, .pk3, .pk7, .zip, .deh and .bex files can be added"
        } else if crate::iwad::is_iwad(path) {
            "is an IWAD (pick it in Launch Options)"
        } else {
            return None;
        };
        Some(problem.to_string())
    }

    /// Add addon files named explicitly (CLI arguments or the Add path input), enabled. Nothing is
    /// changed unless every file is a usable addon (see `addon_file_problem`); otherwise the errors
    /// ("<path>: <problem>") are returned. A file that is already an addon is enabled; a file deleted
    /// earlier is no longer excluded. Each file's folder is registered as a scan path and scanned
    /// (new files there are added disabled, excluded ones stay out) unless a scan path covers it.
    pub fn add_files(&mut self, files: &[PathBuf]) -> Result<ScanSummary, Vec<String>> {
        let errors: Vec<String> = files
            .iter()
            .filter_map(|f| Self::addon_file_problem(f).map(|p| format!("{}: {}", f.display(), p)))
            .collect();
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut summary = ScanSummary::default();
        for file in files {
            let resolved = Self::resolve_addon_path(file);
            let path = resolved.to_string_lossy().to_string();
            self.excluded_paths.remove(&path);
            match self.key_for_path(&path) {
                Some(key) => {
                    if let Some(addon) = self.addons.get_mut(&key) {
                        addon.enabled = true;
                    }
                }
                None => {
                    info!("Adding addon file: {}", path);
                    let key = self.fresh_key(&path);
                    self.addons.insert(key.clone(), AddonInfo { path, enabled: true });
                    self.addon_order.push(key);
                }
            }
            if let Some(parent) = resolved.parent() {
                if !self.is_under_scan_path(parent) {
                    info!("Registered folder for rescanning: {}", parent.display());
                    self.folders
                        .insert(parent.to_string_lossy().to_string(), FolderInfo { expanded: true, selected: false });
                    self.import_scanned(parent, &mut summary);
                }
            }
        }
        Ok(summary)
    }

    pub fn add_folders(&mut self, folder_paths: &[PathBuf]) -> ScanSummary {
        let mut summary = ScanSummary::default();
        for folder in folder_paths {
            let canonical = crate::platform::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
            let folder_str = canonical.to_string_lossy().to_string();

            self.folders.entry(folder_str.clone())
                .or_insert_with(|| FolderInfo { expanded: true, selected: false });
            // Adding a folder explicitly brings back files deleted from it earlier.
            self.excluded_paths.retain(|p| !Path::new(p).starts_with(&canonical));

            self.import_scanned(&canonical, &mut summary);
        }
        summary
    }
}

/// What a folder scan changed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScanSummary {
    pub added: usize,
    /// Known addons whose file was missing and was found at a new path.
    pub relocated: usize,
    /// File names of relocated addons that were enabled and got disabled until the user checks them.
    pub disabled: Vec<String>,
}

impl ScanSummary {
    /// Short human-readable description, e.g. "3 new addons, 1 relocated".
    pub fn describe(&self) -> String {
        let mut parts = vec![format!("{} new addon{}", self.added, crate::utils::plural_s(self.added))];
        if self.relocated > 0 {
            parts.push(format!("{} relocated", self.relocated));
        }
        if !self.disabled.is_empty() {
            parts.push(format!("disabled until you check them: {}", self.disabled.join(", ")));
        }
        parts.join(", ")
    }
}

/// Outcome of a missing-addon search; produced off the UI thread, applied with
/// What `Config::apply_missing_search` changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MissingApplied {
    /// Addons that got a new path.
    pub applied: usize,
    /// File names of those that were enabled and were disabled until the user checks them.
    pub disabled: Vec<String>,
}

/// `Config::apply_missing_search`.
pub struct MissingSearch {
    pub found: Vec<(String, PathBuf)>,
    pub report: String,
}

/// Live state of a running missing-addon search, read by the UI while the worker thread updates it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SearchProgress {
    pub dirs_scanned: usize,
    pub found: usize,
    pub current_dir: String,
}

/// Look for each missing addon (key, file name) under `roots` (one recursive walk for all of them).
pub fn search_missing_addons(missing: &[(String, String)], roots: &[PathBuf], cancel: &AtomicBool) -> MissingSearch {
    search_missing_addons_with_progress(missing, roots, cancel, &Mutex::new(SearchProgress::default()))
}

/// `search_missing_addons`, reporting each directory visited to `progress`.
pub fn search_missing_addons_with_progress(
    missing: &[(String, String)],
    roots: &[PathBuf],
    cancel: &AtomicBool,
    progress: &Mutex<SearchProgress>,
) -> MissingSearch {
    let mut report = String::new();
    if missing.is_empty() {
        report.push_str("No missing addons to rescan.\n");
        return MissingSearch { found: Vec::new(), report };
    }

    for root in roots {
        report.push_str(&format!("Searching {}\n", root.display()));
    }
    let names: Vec<String> = missing.iter().map(|(_, name)| name.clone()).collect();
    let found_map = find_files_by_name_with_progress(roots, &names, cancel, &mut |dir, found| {
        if let Ok(mut p) = progress.lock() {
            p.dirs_scanned += 1;
            p.found = found;
            p.current_dir = dir.to_string_lossy().to_string();
        }
    });

    let mut found = Vec::new();
    let mut used = std::collections::HashSet::new();
    for (key, name) in missing {
        match found_map.get(name) {
            // One file per name is found; it can't be the new path of two missing addons.
            Some(path) if !used.insert(path.clone()) => report.push_str(&format!(
                "  Not found: {} (only one file with this name was found, given to the addon above)\n",
                name
            )),
            Some(path) => {
                report.push_str(&format!("  Found: {} -> {}\n", name, path.display()));
                found.push((key.clone(), path.clone()));
            }
            None => report.push_str(&format!("  Not found: {}\n", name)),
        }
    }

    if cancel.load(Ordering::SeqCst) {
        report.push_str("\nScan interrupted by user.\n");
    }
    let total = missing.len();
    let still_missing = total - found.len();
    if still_missing == 0 {
        report.push_str(&format!("\nRescan complete: {}/{} addons found.\n", found.len(), total));
    } else {
        report.push_str(&format!(
            "\nRescan complete: {}/{} found, {} still missing.\n",
            found.len(), total, still_missing
        ));
    }

    MissingSearch { found, report }
}

/// Walk `roots` (skipping hidden and trash directories, staying on one filesystem) and return the
/// first file found for each of `names`. Stops early once everything is found or `cancel` is set.
pub fn find_files_by_name(
    roots: &[PathBuf],
    names: &[String],
    cancel: &AtomicBool,
) -> std::collections::HashMap<String, PathBuf> {
    find_files_by_name_with_progress(roots, names, cancel, &mut |_, _| {})
}

/// `find_files_by_name`, calling `on_dir(directory, files found so far)` for every directory visited.
pub fn find_files_by_name_with_progress(
    roots: &[PathBuf],
    names: &[String],
    cancel: &AtomicBool,
    on_dir: &mut dyn FnMut(&Path, usize),
) -> std::collections::HashMap<String, PathBuf> {
    let mut wanted: std::collections::HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut found = std::collections::HashMap::new();

    for root in roots {
        for entry in crate::utils::walk_visible(walkdir::WalkDir::new(root).same_file_system(true)) {
            if wanted.is_empty() || cancel.load(Ordering::SeqCst) {
                return found;
            }
            if entry.file_type().is_dir() {
                on_dir(entry.path(), found.len());
                continue;
            }
            if !entry.path().is_file() {
                continue;
            }
            if let Some(name) = entry.file_name().to_str() {
                if wanted.remove(name) {
                    found.insert(name.to_string(), entry.path().to_path_buf());
                }
            }
        }
    }
    found
}
