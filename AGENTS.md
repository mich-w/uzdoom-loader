# AGENTS.md — uzdoom-loader

Terminal UI addon manager for **UZDoom** / **GZDoom** (Doom source ports). It keeps a list of
WAD/PK3 addons grouped by folder, lets you enable them and set their load order in a tree view,
then launches the game with the enabled addons and shows its output in a Console tab.

Single Rust crate (edition 2021), Linux-first; Windows is supported too (experimental). No network, no database: all state is one JSON file.

## Commands

```bash
cargo build                         # debug build
cargo run --                        # start the TUI with ~/.config/uzdoom-loader/config.json
cargo run -- --fake-launch          # TUI, but "launch" runs a fake process that prints fake output
cargo run -- --folder ~/doom/mods   # import a folder (recursive scan), save config, then start the TUI
cargo run -- a.pk3 b.wad            # add files (enabled), register their folders unless already scanned, then TUI
cargo test                          # all tests (tests/*.rs, run against the lib crate)
cargo clippy --all-targets          # lint (keep it warning-free)
./scripts/check.sh                  # clippy with -D warnings + all tests; run before committing (CI: .github/workflows/check.yml)
./scripts/package.sh x86_64-unknown-linux-musl linux-x86_64   # release archive → dist/ (needs the rustup target)
./coverage.sh                       # cargo-llvm-cov → target/coverage/{lcov.info,html/}
./scripts/screenshots.sh            # README screenshots → docs/screenshots/*.png, docs/art/demo.gif (examples/screenshots.rs + rsvg-convert)
./scripts/readme_art.py             # animated README logo → docs/art/logo.gif (Pillow, NumPy, ImageMagick, freedoom2.wad)
```

Coverage needs `cargo install cargo-llvm-cov` and `rustup component add llvm-tools`.

### CLI flags (`src/cli.rs`)

| Flag                     | Meaning                                                                 |
| ------------------------ | ----------------------------------------------------------------------- |
| `FILES...` (positional)  | WAD/PK3 files to add, enabled (`Config::add_files`; a bad path exits 2) |
| `--folder <DIR>`         | Folder to scan recursively and register as a scan path (repeatable)     |
| `-c, --config <FILE>`    | Config path (default: `$XDG_CONFIG_HOME/uzdoom-loader/config.json`)     |
| `--exec <NAME\|PATH>`    | Game executable for this run only (not saved); overrides Launch Options; `flatpak:<app id>` for a Flatpak |
| `--fake-launch`          | Use the fake game process (`run::spawn_fake_process`) for UI testing    |
| `--logging`              | Log at debug level to `uzdoom-loader.log` next to the executable        |
| `--profile <NAME>`       | Apply a saved profile at startup                                        |
| `--launch`               | Start the game without the TUI (`exec`s it); with `--fake-launch`, print the command |
| `--import <CMD\|FILE>`   | Open the TUI with the Import popup reading this command, script or engine log |
| `--debug`                | Same as `--logging` (debug level, e.g. every key event, to the log file) |

`--launch` (`main::launch_without_tui`) runs before the non-TTY check, because desktop launchers have no TTY.
It saves the config (so an applied `--profile` stays active), skips missing addons with a note on stderr,
and replaces the process with the game via `LaunchCommand::exec()`. An unknown `--profile` with `--launch`
exits with code 2.

If stdout is not a TTY, the app prints the load order (`[x]`/`[ ]` + path) to stdout and exits instead
of starting the TUI.

### Releases

Set the version in `Cargo.toml` and give `CHANGELOG.md` its `## <version> (<date>)` heading (it becomes the release notes),
commit, then push a tag `v<version>`. `.github/workflows/release.yml` runs the checks, builds the archives with
`scripts/package.sh` and puts them in a draft of a GitHub release, which is published by hand; it stops if the tag and `Cargo.toml` differ. Started by
hand (Actions tab) it only builds, for trying the archives. They include `LICENSE` (MIT) and the licences of all crates
(`scripts/third_party_licenses.py`).

## Layout

```
src/
  main.rs    entry point: logging setup, CLI import → config save, non-TTY dump, run_tui()
  lib.rs     declares all modules; main.rs and tests/ use them through the `uzdoom_loader` crate
  cli.rs     clap `AppArgs`
  ansi.rs    game output with ANSI escape codes → styled runs (SGR colors kept, other escapes dropped)
  config.rs  Config / Settings / AddonInfo / FolderInfo, JSON load/save, scanning, ordering, missing-file logic
  contents.rs maps inside an addon (`addon_maps`), clashes between enabled ones (`conflicts`, by map and
             `mod_version` of the file name; `App::update_conflicts` recomputes when the enabled set changes)
  history.rs launch history (`launches.json`), savegame search, matching saves to launches
  savegame.rs savegame inspector: zip/WAD readers (miniz_oxide inflate), ACS modules of a save vs. addons
  import.rs  parse a launch command / script / engine log (`adding …, N lumps`) into `Imported`
  engine.rs  engine installs (PATH, Flatpak, Snap), Launcher, file forwarding, sandbox access warnings
  platform.rs what differs between Linux and Windows: user folders, finding executables, splitting/quoting command
             lines, starting, stopping and replacing processes, local time
  run.rs     config_path(), launch command building, real + fake game process spawning
  iwad.rs    IWAD detection (header check, standard dirs, scan paths) and game titles
  input.rs   edit_text() single-line editing (char-index cursor), expand_path() (~ and relative paths)
  ui/
    mod.rs     App struct and UI types (TreeItem, AddMode, Tab, MenuAction…), run_tui(), InputCapture, event loop
    state.rs   App::new, tree building + cursor tracking, game/scan/console state, autosave, path confirm
    actions.rs action_* commands shared by keys and menus, menu/help definitions
    keys.rs    keyboard + mouse dispatch per tab and popup
    render.rs  all drawing
    details.rs details pane of the Addons tab (`V`): `DetailsPane`, reading addons in a thread, keys, drawing
    drag.rs    drag and drop in the addon tree: drop target, auto-scroll, the move on release
    history_tabs.rs the History and Saves tabs: `HistoryLists`, reading them (`switch_tab`, `check_history`), keys, drawing
    checking.rs reading the addons in threads before a check against a save (`after_reading`, `Popup::Checking`)
    welcome.rs welcome screen of the Addons tab (no addons yet): steps to a first launch, engine and IWAD check
    app_settings.rs App Settings popup (`,`): rows of `Config::preferences`, `FolderLabels` (folder names in the lists)
    scrolling.rs scrollbars held with the mouse (`ScrollbarGrab`), the wheel (`Wheel`), `scroll_by()` / `scroll_to_row()` for every `ScrollTarget`
    undo.rs    Ctrl+Z: `remember()` before a change, `action_undo()`
    scroll_text.rs ScrollText: wrapped, row-scrolled text box (Console, launch error, missing report)
  types.rs   colors, modifiers, layout sizes, timings, footers (`Footer::fit`), ADDON_EXTENSIONS
  utils.rs   is_command_available(), list_files() (path suggestions), resolve_game_exec()
  log.rs     log file path + opening
tests/
  config_tests.rs  Config manipulation (toggle, delete, move, swap_groups, folders, paths)
  ui_tests.rs      App construction, tree building, menu/help lists, config save/load round trips
  run_tests.rs     LaunchCommand shapes, real process output/exit/stop via `sh -c`
  input_tests.rs   text editing keys, path expansion
  iwad_tests.rs    IWAD header detection, find_iwads, scans skipping IWADs
  profile_tests.rs save/apply/rename/delete profiles, modified detection, persistence
  cli_tests.rs     the real binary: --launch (exec via a sh wrapper, --fake-launch printing), non-TTY output
  render_tests.rs  App::draw into ratatui's TestBackend: screen content per tab/popup, no panic at any size
  utils_tests.rs   is_command_available, resolve_game_exec
  path_input_tests.rs path input start, suggestions and scrolling, with a fake $HOME
  import_tests.rs  command/script/log parsing, Config::import_setup
  history_tests.rs recording, save matching, finding saves, launch → import
  contents_tests.rs maps of WADs and pk3s, mod versions, conflicts
  savegame_tests.rs zip/WAD reading, ACS libraries, module matching, nearby search
  common/mod.rs    test helpers: write_zip, write_wad, write_save (also used by examples/screenshots.rs)
  ansi_tests.rs    SGR colors (named, 256, truecolor), modifiers, dropped escapes, carriage returns
  platform_tests.rs Windows quoting, `\\?\` prefixes, Steam libraries (pure functions, run everywhere)
  windows_tests.rs only on Windows: folders, engine detection, .bat import, starting and stopping processes
  engine_tests.rs  Flatpak ids / Snap paths, flatpak launch with @@ forwarding, permission parsing, snap access
packaging/
  PKGBUILD         pacman package built from the checkout's last commit (`cd packaging && makepkg -si`)
examples/
  screenshots.rs   draws App into a TestBackend with demo data (temp $HOME, stub `uzdoom`) and writes SVGs; `Demo`
                   plays a mouse session for docs/art/demo.gif
docs/
  MANUAL.md        the full reference: every feature, key, flag and file (README.md is the short version)
  art/             logo and demo GIFs of the README; Freedoom sprites only (never id Software's art), licence in CREDITS.md
```

## Data model

The config lives at `run::default_config_path()`. If that file doesn't exist and the old default
`./uzdoom-loader.json` (current dir) does, `run::migrate_legacy_config()` copies it over once and shows
a notice. The old file is never deleted or overwritten.

`Config` (`config.rs`) is the only persisted state:

```
addons:             BTreeMap<String, AddonInfo>   // opaque key (new: absolute path; old configs: file name) → { path, enabled }
addon_order:        Vec<String>                   // load order; entries are keys of `addons`
folders:            BTreeMap<String, FolderInfo>  // scan paths: absolute dir → { expanded, selected(checkbox) }
tree_expanded:      BTreeMap<String, bool>        // Addons tree folder → expanded (missing = expanded)
order_view:         bool                          // Addons tab shows the enabled addons in load order, no folders
excluded_paths:     BTreeSet<String>              // deleted addon files under a scan path; rescans skip them
preferences:        Preferences                   // App Settings, not in profiles: { folder_names, after_launch, check_save, scan_at_start, mouse, fast_wheel }
settings:           Settings                      // { show_suggestions, pre_args, post_args, iwad, skill, warp, executable }
profiles:           BTreeMap<String, Profile>     // name → { addon_order, enabled (keys), settings }
active_profile:     Option<String>                // last saved/loaded profile
missing_addons:     Vec<String>                   // recomputed on load by check_addon_paths()
missing_scan_paths: Vec<String>                   // recomputed on load by check_addon_paths()
```

```json
{
  "addons": { "/abs/path/myaddon.pk3": { "path": "/abs/path/myaddon.pk3", "enabled": true } },
  "addon_order": ["/abs/path/myaddon.pk3"],
  "folders": { "/abs/path": { "expanded": true, "selected": false } },
  "tree_expanded": { "/abs/path/sub": false },
  "excluded_paths": ["/abs/path/unwanted.wad"],
  "settings": {
    "show_suggestions": true, "pre_args": "prime-run", "post_args": "+sv_cheats 1",
    "iwad": "/usr/share/games/doom/doom2.wad", "skill": 4, "warp": "1"
  },
  "profiles": {
    "coop": {
      "addon_order": ["/abs/path/myaddon.pk3"],
      "enabled": ["/abs/path/myaddon.pk3"],
      "settings": { "show_suggestions": true, "pre_args": "", "post_args": "", "iwad": "", "skill": null, "warp": "" }
    }
  },
  "active_profile": "coop",
  "missing_addons": [],
  "missing_scan_paths": []
}
```

Things that are easy to get wrong:

- **Addon keys are opaque IDs.** New addons are keyed by absolute path; configs written before that
  use the file name, and both keep working, so never derive a key from a path. A relocated addon keeps
  its old key, so a new file at that old path gets `Config::fresh_key()` (`<path>#2`, ...): always use
  it when inserting an addon. Find addons by file with
  `key_for_path()`, show `addon_label()` (the file name), and read `AddonInfo::path`. Same-named files in
  different folders coexist. All scans go through `Config::import_scanned()` (returns a `ScanSummary`):
  a known path is skipped, and a missing addon with the same file name that was under the same scan
  path gets the new path ("relocated", keeping its key and order). A file name doesn't prove it is the
  same addon, so a relocated addon that was enabled is disabled and listed in `ScanSummary::disabled`
  (shown in the rescan message, and by `load()` through `load_warning`). `merge()` also matches by path.
- **Tree folders are derived, not stored.** `App::get_tree_items()` walks `addon_order` and emits a
  `TreeItem::Folder` whenever the parent dir of the addon path changes, so one directory can appear
  more than once if its addons are not contiguous in the order. Each header is one run from
  `Config::folder_runs()` (contiguous `addon_order` entries with the same `addon_folder()`). `W`/`S` on a
  folder call `Config::move_run(run, ±1)`, which swaps the whole run with its neighbour; this also works
  when folders are collapsed, and adjacent runs of the same folder merge. On a file, `move_up`/`move_down`
  swap it with the next entry in the order, which may cross into another folder (that is how you
  interleave load order). `Config::load()` runs `normalize_order()` (drops dangling and duplicate keys,
  appends addons missing from the order).
- **Load order view** (`Config::order_view`, `f`): `get_tree_items()` then has only the enabled addons, no `TreeItem::Folder`
  rows. Moving and dragging go past the listed neighbour (`move_addon_to`), over the disabled addons in between.
- **Folder names in the tree** leave out `Config::shared_folder()`, the path all addon folders start with (`FolderLabels`, by `Preferences::folder_names`);
  only the header under the cursor adds the full path. `TreeItem::Folder::name` is always the full path.
- **Scan paths vs. tree folders.** The UI and the README call scan paths *mod folders* (tab `Mod Folders`); the code and
  the config keep the old name. `folders` holds only scan paths. Tree expand/collapse state lives in
  `tree_expanded` (`get_folder_expanded` falls back to an old `folders[..].expanded`, then `true`).
  On load, `normalize_scan_paths()` moves scan paths nested in another scan path (old versions created
  them on expand) into `tree_expanded`.
- **Profiles.** `save_profile()` snapshots the order, the enabled keys and `settings`. `apply_profile()`
  restores them (profile order first, addons added since appended at the end, `show_suggestions`
  kept) and returns how many of its addons no longer exist. `active_profile_modified()` compares what
  would launch (enabled keys in order + launch options) and drives the `*` in the header.
- **Deleting.** `delete_addon` / `delete_folder` (tree) record files under a scan path in
  `excluded_paths`, so the next rescan doesn't re-add them. Deleting a tree folder that *is* a scan path
  asks first (`Popup::ConfirmRemove`, like the Scan Paths tab), then calls `remove_scan_path`, which drops every addon under it recursively. Adding a folder explicitly
  (`add_folders`) clears exclusions under it; adding a file (`add_files`) clears only that file's.
- **File types.** `types::ADDON_EXTENSIONS`. A scan takes a `.zip` only if `contents::is_mod_zip()`; adding one by
  hand takes any. `PATCH_EXTENSIONS` (`.deh`, `.bex`) go after `-deh` instead of `-file`. `.pk7` (7z) can be loaded
  but its contents aren't read.
- **Adding files.** `Config::add_files()` (CLI `FILES` and the Add path input) first checks every path
  with `addon_file_problem()` (existing `.wad`/`.pk3`, not a directory, not an IWAD) and changes nothing
  if one fails; a missing file is never replaced by a same-named one found elsewhere. Paths go through
  `resolve_addon_path()` (parent canonicalized, a symlinked file stays the link). The file's folder
  becomes a scan path and is scanned (respecting exclusions) only if no scan path covers it yet.
- **Load has side effects.** `Config::load()` rescans every folder in `folders` recursively (unless `preferences.scan_at_start` is off) (new files
  are added disabled) and recomputes the missing lists. If reading or parsing fails (invalid UTF-8 is
  a parse error; only `NotFound` means "no config yet"), the file is copied to
  `<name>.invalid-<unix time>` and an empty default is returned with `load_warning` set (shown in
  the message bar). If that copy fails too, `protected_path` is set: `save()` to that path returns an
  error and the TUI skips autosave and the exit save, so the original file is never replaced.
- **Importing.** `import::parse_source()` reads a command (or a script's last engine line) or an engine
  log into `Imported` (`None` fields = not in the source, kept). A script is split into statements
  (lines, `;`, `&&`, ...): the last one with a known engine (else the last loading files) is used, and
  `cd` before it sets `base_dir`. A log drops engine files (`/app/...`, engine pk3s, autoload) and maps
  document portal paths back (`engine::portal_host_paths`, busctl). Relative command paths are resolved
  from `base_dir`; `Config::locate_imported_files()` replaces missing ones with an addon (load order
  first) or a file under a scan path whose path ends with the relative path, noted in `located`.
  `Config::import_setup()` adds files that
  aren't addons yet (disabled, via `add_files`) and returns a `Profile` (imported addons enabled, in order,
  ahead of the rest) without changing the current setup; the Import popup (`Popup::Import`) then loads it unnamed
  (`apply_profile_data`), or under the typed name (`profiles.insert` + `apply_profile`), or only saves it. `Config::profile_like()`
  finds the profile that is the same setup.
- **Clearing.** `Config::clear_addons()` empties addons, order, scan paths, tree state, exclusions and
  the missing lists but keeps `settings` and `profiles`; `reset()` returns to defaults (keeps only
  `show_suggestions` and `preferences`). The UI (`App::clear_config`, menu-only via `MenuAction::ClearConfig` /
  `FolderMenuAction::ClearConfig`, confirmation in `Popup::ClearConfirm` with Cancel preselected) first saves
  the current config to `Config::backup_path(file, "before-clear")`.
- **Saving.** `Config::save()` is atomic (writes `<file>.tmp`, fsyncs, then renames). A symlinked config
  stays a symlink: the link's target is written (and its `.tmp` lives next to the target). The TUI autosaves at most
  once per `AUTOSAVE_INTERVAL_MS` when the serialized config changed (`App::autosave`), and saves again
  on exit.
- **File search.** `utils::list_files()` (one directory, case-insensitive prefix match, sorted)
  drives the path suggestions. Missing addons are found by `config::find_files_by_name()`: one
  recursive walk over the scan folders and then `$HOME`, skipping hidden and trash dirs. (Older versions
  shelled out to `fd`; that is gone.)

## Launching (`run.rs`, `engine.rs`, `iwad.rs`)

The executable is `--exec` (this run only, `App::exec_override`) else `Settings::executable` (empty =
auto) else the first of `engine::detect_engines()`, resolved by `utils::resolve_game_exec()` /
`App::game_exec()`. `detect_engines()` goes through `utils::KNOWN_ENGINES` (uzdoom, gzdoom, vkdoom,
lzdoom) and lists for each the one in `PATH`, then Flatpak apps whose id ends in the engine name
(`flatpak_engine()`: `org.zdoom.UZDoom` → uzdoom; found in `flatpak_export_dirs()`, user before system),
then a Snap in `SNAP_BIN_DIRS`. A Flatpak is stored as `flatpak:<app id>` (`FLATPAK_PREFIX`); its exported
launcher or bare app id in `PATH` counts as Flatpak too (`sandbox_of()`). `engine::locate()` says where an
executable is (`utils::find_in_path()` for names and paths: must be an executable file; `~` and relative
paths are expanded, and `LaunchCommand::new` expands the binary and a wrapper program the same way). The
header shows `engine_label()` ("UZDoom (Flatpak)") + DETECTED / NOT FOUND first (`App::exec_available()`,
re-checked only when the executable changes). Being in `Settings`, the executable is part of profiles.

Launch Options lists uzdoom and gzdoom in `PATH` (marked when missing), every other detected engine, and
*Custom* (a text field between the ◀ ▶ arrows: `LaunchOptionsEdit::{exec_choice, custom_exec}`); a
configured executable that isn't listed opens as Custom. The IWAD selector works the same way
(`iwad_choice`, `custom_iwad`).

**Sandboxes.** `engine::Launcher::for_exec()` turns a Flatpak into `flatpak run [--file-forwarding] <app id>`
(wrappers from `pre_args` still go first). With a document portal (`document_portal_available()`: mounted
at `$XDG_RUNTIME_DIR/doc` or D-Bus activatable), the IWAD (only if `run::iwad_file()` finds it: flatpak
aborts on a forwarded path it can't open, so a bare name goes as it is) and the addons go between `@@` markers, so the
app needs no folder permissions; their symlinks are resolved first (`real_path()`), because the portal
exports a link's target under the link's name. `engine::access_warning()` (TUI: message bar + a `!` line in
the Console; `--launch`: stderr) explains what still blocks a launch: without a portal, the folders the
Flatpak wasn't granted (`flatpak info --show-permissions` → `parse_flatpak_filesystems()`, as one
`flatpak override` command); for a Snap, files outside home / in top-level hidden folders, and removable
media while `removable-media` isn't connected (`snap connections`).

Launch options are stored in `Settings`: `iwad` (path, empty = engine default), `skill` (1..=5),
`warp` (passed after `-warp`), `pre_args`, and `post_args`. `iwad::is_iwad()` checks for an `IWAD` header
(or `.ipk3` / a known IWAD `.pk3` name). Folder scans skip IWADs, so they never become addons. Scans count symlinked files (test
`entry.path().is_file()`, not `file_type()`, which doesn't follow links) but don't enter symlinked dirs.
`iwad::engine_default()` reads the game
run without `-iwad` from the engine's ini (`defaultiwad`, in the `save_dirs`; a Flatpak's own folder first); shown in the header and Launch Options (`App::default_iwad`).
`find_iwads()` looks directly inside `standard_iwad_dirs()` (`$DOOMWADDIR`, `$DOOMWADPATH`,
`~/.config/{uzdoom,gzdoom}`, `/usr/share/games/doom`, …) and recursively under the scan paths.

`LaunchCommand::new(settings, binary, addons)` builds the command line, and both the real and the
fake launcher use it. It returns `Err` when `pre_args`/`post_args` can't be split (`split_args`, e.g. an
unmatched quote): the TUI shows it in the message bar and `--launch` exits 2, nothing is launched. `pre_args` is a command prefix: leading `NAME=value` tokens become env vars, and
the rest is a wrapper chain (`prime-run`, `gamemoderun mangohud`, …) that gets the binary as its first
argument. Addons are passed once, after `-file`, followed by `post_args`. `display()` gives the
shell-quoted form shown in the Console. Argument order: wrapper/env, binary, `-iwad`, `-skill`, `-warp`,
`-file <addons>`, then post args.

`spawn_game_process()` starts the game in its own process group, with stdout/stderr going to
`log::game_log_path()` (`$XDG_STATE_HOME/uzdoom-loader/game.log`) instead of a pipe, so the game survives
the loader exiting. A thread follows that file and sends `GameEvent::Output` lines, then one
`GameEvent::Exited { message, failed }`. `GameProcess::stop()` signals the whole process group (wrappers
that fork the game included): SIGTERM, then SIGKILL after `GAME_STOP_GRACE_MS`, from the follower thread
(the UI never blocks); `Exited` is sent once no process of the group is left. `spawn_fake_process()`
(`--fake-launch`) produces the same events. With `AfterLaunch::Quit`, `check_quit()` ends the loop
`QUIT_AFTER_LAUNCH_MS` after a launch unless the game ended by then; a launch that replaced the setup calls `stay_for_undo()`.
In the TUI, `App::game` holds the running process,
`check_console_output()` drains it every frame, and a failed exit opens the Launch Error popup with
the last console lines.

**Launch history** (`history.rs`). Every launch is recorded as a `history::Launch` (start, end, executable,
`Settings`, addon paths, active profile, exit message) in `history::default_path()`
(`$XDG_STATE_HOME/uzdoom-loader/launches.json`, newest `HISTORY_MAX_LAUNCHES` kept). The TUI records it in
`run_uzdoom` (`App::record_launch`) and its end when `Exited` arrives (`finish_launch`); `--launch` records
it without an end, right before `exec`. With `--fake-launch` nothing is written: launches are kept in
`App::history` only. The History tab's rows are `setup_groups()` (launches in a row with `Launch::same_setup`), compared with
the current setup by `Launch::changes_to()`. A save belongs to the launch it was written during (`launch_for_save`: started before
it, and its end, else the next launch's start, plus `SAVE_MATCH_GRACE_SECS` not yet passed). Saves are
`.zds` files under `history::save_dirs()` (`~/.config/<engine>`, `~/.local/share/games/<engine>`, the
Flatpak apps' folders) and any `-savedir` in post args. The History tab lists launches newest
first; Enter turns the selected one into an `Imported` (`to_imported`) and opens the Import preview with
`PreviewBack::Tab`, so Esc there goes back to the list. `App::history_lists` holds what the History and Saves tabs show:
always change tabs with `switch_tab()`, which reads it anew; while the game runs `check_history()` does so every
`HISTORY_REFRESH_MS`. A refresh keeps the selected launch and save, or stays on the newest. Tests pass `App::with_history(file, save_dirs)`.

**Save inspector** (`savegame.rs`, `Popup::Save`, from the Saves tab). `read_save()` reads
`info.json` and the current map's `<map>.map.json` (`acsmodules`: `modname`, `modsize`) from the `.zds`
zip. `acs_libraries()` lists an addon's compiled ACS: pk3 files in an `acs` folder (any depth, sources
skipped) or WAD lumps between `A_START`/`A_END`; the format comes from the first bytes, not the
extension. Names are 8-character lump names (`lump_name`), and a library file is `ACS_SIZE_OFFSET` (16)
bytes bigger than the save's `modsize`. `inspect()` matches by name and size (`ModuleMatch::Found` /
`OtherVersion` / `Missing`), picks per module the file with most of the save's modules, and builds
`needed` (Map WAD first, then files in module order) and `extra` (enabled addons that always load modules
the save lacks: `autoloaded_modules()`, the `LOADACS` lump; other libraries load only with a map that imports
them). The engine also gives up on a save with an object of an unknown class ("Unknown object class … in
savegame", checked with UZDoom 5.0.4), so files defining classes of `SaveGame::classes`
(`addon_classes()`: ZScript/DECORATE definitions) are in `needed` too, listed in `classes`. Classes no file
defines are taken for the engine's own. The Search button runs `search_libraries()` in a thread over `search_roots()` (each scan path's
parent folder, unless that is `/`, home or a drive root) and re-inspects with what it found.
"Play this save" (also `r` on the Saves tab, `action_play_selected_save`; `SavePopup::play`, set by `App::play_setup`; no button when it is `None`) uses the recorded
launch if its files still fit the save, else `needed` when `SaveReport::complete()`; it applies the setup and calls
`start_game(Some(save))`. `LaunchCommand::build()` then adds `-savedir <folder> -loadgame <name>`: UZDoom and
GZDoom 4.11+ look the name up in the save folder and don't take a path. Skill, warp and post args that
start another map or save are left out, and a Flatpak gets `--filesystem=<folder>` for that run unless the
save is in its own `~/.var/app/<id>`.

**Launch warning** (`Popup::LaunchWarning`). `r` and the menu go through `App::launch_or_warn()`:
`launch_warning()` reads the newest save of the configured IWAD and `savegame::load_problems()` compares it
with the enabled addons, using the launch it was made in (or the disabled addons) to name what is
missing; enabled addons whose file is gone (unmounted drive) are listed as "file not found". `LaunchWarning::play` (`play_setup()`) is what its *Play the save* button loads. No warning once the same addons were launched after the save was written.
Checks against a save go through `App::after_reading()`: `savegame::addon_scripts()` remembers what was read of each addon (by
size and last change), and files not read yet are read in threads first (`read_scripts`), with `Popup::Checking` when that takes
longer than `CHECKING_GRACE_MS`. Read an addon for a save check only with `addon_scripts()`, after `after_reading()`.
`ImportPopup::back` (`PreviewBack`) says where Esc in the preview leads: the typed source, the tab, or the save inspector.

## TUI (`src/ui/`)

Each child module is an `impl App` block that starts with `use super::*;`. Methods called from another
module are `pub(super)`. `App` fields are private to `ui` and visible to all of its children.

`run_tui()` polls every `TUI_POLL_INTERVAL_MS` (16 ms) and redraws every iteration. Whatever is on top of
the tabs is `App::popup: Option<Popup>` (menu, folder menu, help, missing report, launch error, Clear
Config confirmation, Profiles, Launch Options, launch warning, or the Add path input), so at most one is open. `handle_key()`,
`draw()` and the mouse wheel each `match` on it first, and fall through to tab switching and the
per-tab handlers when it is `None`. `is_popup_active()` means any popup except the path input
(`is_add_mode()`). A failed game exit opens `Popup::LaunchError` (`show_launch_error`) only when no popup holding
input is open (none, Menu, Folder Menu or Help); otherwise the exit message stays in the message bar. The event loop dismisses the message bar
with Enter/Esc first. `Ctrl+C` quits from anywhere.

All text fields (path inputs and Launch Options) go through `input::edit_text()`. In those modes, only
`Esc`, `Tab`, `↑↓`, `Enter` (and ←→ on Launch Options selectors) are commands; every other key is text. Both path
inputs are `Popup::AddPath(AddMode)` (`folders_only` tells them apart). They start with `PATH_INPUT_START` (`~/`): a `/`
typed right after it starts over at the root (`AddMode::restart_path`, so absolute paths can be typed or pasted), and
Enter on the untouched start is refused, so a stray Enter doesn't scan the home folder. An empty input lists `/`.
Suggestions are refreshed on every edit (filtered first, then cut to `MAX_PATH_SUGGESTIONS`), and
nothing is highlighted until ↑/↓ is pressed, so Enter confirms the typed path by default. An invalid path
keeps the input open and shows `AddMode::error` in its title. Launch Options (`Popup::LaunchOptions(LaunchOptionsEdit)`)
edits `config.settings` in place, keeps a snapshot in `backup`, and restores
it on Esc/Cancel and on quit (Ctrl+C). While it is open, autosave (`save_if_changed`) writes `backup`
instead of the unconfirmed settings. Its IWAD list comes from `iwad::find_iwads()` when the popup opens.

The Addons tab welcome screen is derived from `config.addons.is_empty()` (`is_welcome()`), not
stored. `Tab::ALL` is the order of the tab bar and of the number keys. Each tab has its own cursor: `selected_item` (Addons tree index, kept in sync with
`list_state`) and `scan_selected` (Scan Paths). The list widgets own their scroll offset; mouse
hit-testing uses `ListState::offset()`. Tree operations use `cursor_anchor()` / `reselect()`, which put
the cursor back on the same addon or the header of the same run (a folder can have several headers)
after the tree changes; an addon hidden by a collapse lands on its run's header. The Console, the launch error
popup, the missing report and the details pane each scroll through a `ScrollText` (`ui/scroll_text.rs`: `console_view`,
`launch_error_view`, `report_view`). It wraps the text to the box width when drawn (`wrap_rows`: at the last
space that fits, continuation rows indented like the line; ANSI colors go through
`ansi::styled_runs` and other escapes are dropped, so game output never reaches the terminal raw), scrolls
in display rows, and with `follow` set stays at the bottom (scrolling to the bottom turns it back on).
Every scrollbar is drawn by `draw_scrollbar` (thumb = the visible part, nothing when everything fits;
lists register their scrollbar click region only then). The footer is a `types::Footer` (status + hints
with an importance) and `Footer::fit` leaves out the least important hints for narrow terminals; the
header likewise drops the folder/addon counts, then the IWAD. Below `COMPACT_BELOW_HEIGHT` rows the header,
message, tab bar and footer are one line each without borders (render code checks the area's height). The command menu, folder menu and help
(`render_list_popup`) are as tall as their rows, with the key column after the longest label.
`get_menu_commands()` depends on the tab, and the Console gets a short menu.

The History and Saves tabs have filters of their own (`HistoryLists::fill_rows()`: every word must be in `launch_text()` /
`save_text()`); `App::filter_cursor` belongs to the current tab's filter.

The tree filter (`App::filter`, edited while `filter_cursor` is `Some`) is applied in
`get_tree_items()`: only addons whose label contains it (case-insensitive) are listed, and all folders
are expanded. While filtering, `a`/`d`, and Space and `Delete` on a folder act on the listed addons only
(`visible_addon_keys`, `listed_under_cursor_header`), and `w`/`s` and expanding/collapsing folders
(←/→, Enter, `+`/`-`, arrow click, double-click) are refused with a message. The event loop dismisses the message bar with Esc only
when no text input is active; Enter clears it and still acts. On launch, enabled addons
whose files are missing are skipped and named in the message.

Addons tab keys (`handle_addons_tab_key`) and command-menu entries (`MenuAction`) call the same
`action_*` methods. Add behaviour there, not in the key handler.

The missing report rescan (`search_missing_addons_with_progress`) runs in a thread that gets only the
(key, file name) pairs and the search roots. It updates `App::scan_progress` (an `Arc<Mutex<SearchProgress>>`),
and `check_scan_complete()` shows that in the report every frame, then applies the result with
`Config::apply_missing_search()`, which disables relocated addons that were enabled (`MissingApplied::disabled`,
named in the report). `Esc` cancels it through `scan_cancel`.

A failed game exit opens the Launch Error popup: the last `LAUNCH_ERROR_TAIL_LINES` console lines,
scrollable, opened at the bottom (`ScrollText::following()`).

**Details pane** (`details.rs`). `App::details` is `Some` while it is open (not a `Popup`: the list keeps working).
`split_for_details()` halves the content area: beside the list from `DETAILS_BESIDE_MIN_WIDTH` columns on, else
below it. Every frame `DetailsPane::show()` gets the item under the cursor; what needs the disk (`read_item`)
is read in a thread, one job at a time, and cached by path, size and last change, so never read files for it
while drawing. Profiles and clashes come from the config each frame. `focused` decides where the wheel and
the scroll keys go: a click on the pane or `Shift+V` sets it, a click on the list, `/` or `Esc` clears it. All
other keys keep acting on the list.

**Undo** (`undo.rs`). Every action that changes the setup calls `remember(label)` first (`remember_setup` when it
replaces the whole setup), which keeps a clone of the config. `action_undo()` restores addons, order,
scan paths, exclusions and settings from it, keeps what was added since, never touches `profiles`, and
skips steps that changed nothing. New actions that change the setup must call it too. Clearing the config
empties the steps (it writes a backup).

**Drag and drop** (`drag.rs`). A left press on a tree row (not on its arrow or checkbox) sets `App::tree_drag`; it becomes a
drag when the pointer reaches another row. `drop_target()` works out where the item lands: a folder before/after the
folder under the pointer (`Config::move_run_to`), an addon anywhere in the load order (`Config::move_addon_to`): outside
its run it gets a header of its own (splitting the run it is dropped into), next to a run of its folder it joins that. The drop
line is an extra list row, so `retarget_drag` takes it into account when mapping the pointer to a tree row, and only runs
when the pointer moves or the list scrolls. While dragging, the list is drawn without a selection, so that it stays at
the offset the drag scrolled to. The move (and its undo step) happens on release; any key, a popup, a tab change or a
mouse move without a button ends the drag.

**Mouse.** Render code records clickable areas in `App::click_regions` (cleared at the start of every
`draw()`) with `add_click(rect, ClickTarget)`. `add_hint_clicks(line, x, y, max_x)` makes every
`[X]Label` hint of a `styled_title` line clickable as key X (`hint_key()` maps labels; `[G]` stays
uppercase, other letters are lowercased, and multi-key hints like `[←→]` are skipped). While the filter
is being typed, a clicked hint other than `[Enter]`/`[Esc]` ends the editing first, so it is a command, not text. A left click runs
the last region under the pointer (`keys.rs::click`), so later-drawn popups win. Every popup first
registers a full-screen `ClickTarget::Backdrop` so clicks never reach what is behind it: `closes: true`
for the command menu, folder menu and help, `false` for everything else. The footer is drawn before
content and popups for that reason. Scrollbars register `ClickTarget::Scrollbar(ScrollTarget)` (`scrolling.rs`): the end
cells scroll by a row, the track jumps, and a `ScrollbarGrab` moves the view as far as the pointer goes until `Up`, taking a
list's cursor along when it would be out of sight. The wheel scrolls whatever is on top (`handle_mouse_event`; a list moves its cursor), `Wheel::turn()` rows per step.
Double-click (`is_double_click`, same cell within `MOUSE_DOUBLE_CLICK_MS`) loads a profile or toggles a
scan path checkbox. In the lists one click on a control acts (`is_control_or_double_click`): the arrow of a folder row
(its first `TREE_ARROW_WIDTH` columns) or a checkbox (`TREE_CHECKBOX`, `SCAN_CHECKBOX`; keep them in step with the row
formats in `render.rs`); elsewhere in the row a double-click does the same.

`run_tui()` runs the loop in `ratatui::run` (raw mode, alternate screen, a panic hook that restores them) with an
`InputCapture` inside it (mouse capture, bracketed paste, quiet stderr logging, and its own panic hook).
`ratatui::run` panics when the terminal can't be set up, so `enable_raw_mode()` is tried first. It always saves the config afterwards, even if the loop
returned an error.

### Keys

| Context                       | Keys                                                                                              |
| ----------------------------- | ------------------------------------------------------------------------------------------------- |
| Everywhere (no popup)         | `1`-`5` tab · `Tab` / `Shift+Tab` cycle Addons → Scan Paths → History → Saves → Console · `Enter`/`Esc` dismiss message · `Ctrl+C` quit |
| Common (all tabs)             | `q` quit · `r` launch (Scan Paths: rescan) · `R` repeat last launch · `Ctrl+Z` undo · `n` save as new profile · `t` stop game · `h` help · `e` launch options · `o` profiles · `i` import · `l` History tab · `,` app settings · `m` menu |
| Addons                        | `↑↓`/`k j` move · `PgUp/PgDn` ±10 · `Home/End`/`g G` first/last · `←/→` collapse/expand · `p` add path |
|                               | `Enter` expand folder / toggle addon · `Space` toggle addon / whole folder                        |
|                               | `+`/`=` expand all · `-` collapse all · `a` select all · `d` deselect all                         |
|                               | `w`/`s` move addon or folder group up/down · `v` details pane · `Shift+V` scroll keys to the pane / list · `Esc` back to the list, then close the pane · `Delete` remove addon or folder                      |
|                               | `/` filter by file name (`Enter` keep, `Esc` clear) · `Esc` clears an active filter · `f` load order view / folders |
| Scan Paths                    | `↑↓`/`k j` `PgUp/PgDn` `Home/End` · `Space` check · `a`/`d` check/uncheck all · `p` add folder     |
|                               | `r` rescan · `Delete` remove checked (or current) scan paths and their addons · `m` folder menu   |
| Console                       | `↑↓`/`k j` `PgUp/PgDn` scroll · `g`/`Home` top · `G`/`End` bottom + autoscroll · `a` autoscroll    |
| Add path / Add folder         | type path · `Tab` toggle suggestions · `↑↓` pick · `Enter` use pick / confirm · `Esc` cancel      |
| Launch Options (`e`)          | `Tab`/`↑↓` focus · `←→` change executable / IWAD / skill (executable *Custom*: type a command, path or `flatpak:<id>`; IWAD *Custom*: a path or file name) · `Enter` save (Cancel button: discard) · `Esc` discard |
| Any text field                | `←→` `Home` `End` · `Ctrl+←/→` word · `Backspace`/`Delete` · `Ctrl+W` word · `Ctrl+U` to start   |
| Profiles (`o`)                | `↑↓` select · `Enter` load · `n` new from current · `u` update · `r` rename · `Delete`×2 delete · `Esc` close |
| Launch Error popup            | `↑↓`/`k j` `PgUp/PgDn` `g/G` scroll · wheel · `Enter`/`Esc` close                                |
| Missing report                | `r` rescan · `c` clear missing · `i`/`Esc` ignore (both cancel a running scan first) · `←→` · `Enter` |
| History, Saves                | `↑↓`/`k j` `PgUp/PgDn` `Home/End` select · `Enter` / double-click restore launch / inspect save · Saves: `r` play the save · `/` filter |
| Save inspector                | `Tab`/`←→` button · `Enter` run · `↑↓` `PgUp/PgDn` `g` scroll · `Esc` stop search / back      |
| Launch warning                | `←→`/`Tab` button · `Enter` run (Launch anyway / Play the save / Inspect save / Cancel) · `Esc` cancel |
| Import (`i`)                  | type/paste a command or script/log path · `Enter` read · preview: `Enter` load · type a name to save it as a profile · `Tab` button · `Enter` run · `↑↓` `PgUp/PgDn` scroll · `Esc` back |
| Mouse                         | wheel scrolls · click tabs, list rows, menu items, buttons, `[X]` hints · scrollbars: click/drag · one click on a folder arrow or checkbox · drag a folder or addon to reorder · double-click toggles / loads a profile · click outside menu/help closes it |

## Windows

`src/platform.rs` holds everything with `#[cfg(windows)]`; elsewhere use `cfg!(windows)` for a different value or place.
Never use `$HOME`, `contains('/')`, `shlex` or `fs::canonicalize` directly: use `platform::home_dir()`, `is_path()`, `split()`
/ `quote()` and `canonicalize()` (std's gives `\\?\C:\...`). `expand_path()` turns `/` into `\`, because paths are compared
as text.

- Engines write to stdout only with `-stdout` (`start_game` adds it).
- Processes are stopped with `taskkill /T`, first asking the windows to close, then with `/F`. A process can't be replaced:
  `--launch` starts the game and ends.
- Tests with `sh`, symlinks, permissions or literal `/unix/paths` are `#[cfg(unix)]`; Windows ones are in `windows_tests.rs`.
- CI runs clippy and the tests on Windows (`check.yml`). On Linux they run under Wine:

```bash
rustup target add x86_64-pc-windows-gnullvm     # linker: llvm-mingw (github.com/mstorsjo/llvm-mingw), its bin/ in PATH
export WINEPREFIX=/tmp/uzl-wine                 # Wine links Documents etc. to the real folders: replace those links
CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang \
CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS="-C target-feature=+crt-static" \
CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUNNER=wine \
cargo test --lib --bins --tests --target x86_64-pc-windows-gnullvm
```

Wine's console doesn't pass on the TUI's escape codes properly: to look at the screen, use a real Windows terminal.

## Conventions

- Match the existing style: plain `match` on `KeyCode`, `Style::reset()`-based styling, colors and
  sizes come from `types.rs` constants (add a constant rather than a literal).
- Use `tracing` for logging, never `println!`/`eprintln!` while the TUI is running. The stderr
  subscriber writes through `log::StderrUnlessTui`, which drops output while `log::TUI_ACTIVE` is set.
- When a change alters what the Addons tab, Launch Options, Profiles or Console look like, rerun
  `./scripts/screenshots.sh` so the README screenshots stay current.
- UI changes get a check in `tests/render_tests.rs` (render with `TestBackend`, assert on the text),
  and new popups go into `test_no_panic_at_any_size`. New clickable elements register a region while
  drawing (`add_click` / `add_hint_clicks`); test them with `click_text` in `render_tests.rs`.
- New behaviour in `config.rs` gets a test in `tests/config_tests.rs`. Tests use the lib crate
  (`uzdoom_loader::...`), so new items must be `pub`.
- `uzdoom-loader.json` is git-ignored user data. Don't commit it or rely on its contents in tests.
- Dependencies: ratatui 0.30, crossterm 0.29, clap 4 (derive), serde/serde_json, walkdir, shlex,
  tracing/tracing-subscriber, libc (`killpg` for stopping the game, `localtime_r`), miniz_oxide (inflate
  for savegames and pk3s; the zip format itself is read in `savegame.rs`). Prefer std over new crates (e.g. `std::io::IsTerminal`).
- User-visible changes get a line in `CHANGELOG.md` (under an "Unreleased" heading until a version bump);
  keep `docs/MANUAL.md` (and `README.md` where it mentions them) in sync when keys, flags or file locations change.
- Commit messages: no `Co-Authored-By:` trailers or other AI/tool attribution lines (e.g.
  "Generated with ..."), in commits or PR descriptions.
