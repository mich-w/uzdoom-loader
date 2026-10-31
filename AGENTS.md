# AGENTS.md — uzdoom-loader

Terminal UI addon manager for **UZDoom** / **GZDoom** (Doom source ports). It keeps a list of
WAD/PK3 addons grouped by folder, lets you enable them and set their load order in a tree view,
then launches the game with the enabled addons and shows its output in a Console tab.

Single Rust crate (edition 2021), Linux-first. No network, no database: all state is one JSON file.

## Commands

```bash
cargo build                         # debug build
cargo run --                        # start the TUI with ./uzdoom-loader.json
cargo run -- --fake-launch          # TUI, but "launch" runs a fake process that prints fake output
cargo run -- --folder ~/doom/mods   # import a folder (recursive scan), save config, then start the TUI
cargo run -- a.pk3 b.wad            # import files (enabled), register their parent folders, then TUI
cargo test                          # all tests (tests/*.rs, run against the lib crate)
cargo clippy --all-targets          # lint (currently ~33 warnings, mostly style)
./coverage.sh                       # cargo-llvm-cov → target/coverage/{lcov.info,html/}
```

Coverage needs `cargo install cargo-llvm-cov` and `rustup component add llvm-tools`.

### CLI flags (`src/cli.rs`)

| Flag                     | Meaning                                                                 |
| ------------------------ | ----------------------------------------------------------------------- |
| `FILES...` (positional)  | WAD/PK3 files to import (added as enabled)                              |
| `--folder <DIR>`         | Folder to scan recursively and register as a scan path (repeatable)     |
| `-c, --config <FILE>`    | Config path (default: `./uzdoom-loader.json` in the **current dir**)    |
| `--exec uzdoom\|gzdoom`  | Force the game binary; otherwise auto-detect `uzdoom`, then `gzdoom`    |
| `--fake-launch`          | Use the fake game process (`run::spawn_fake_process`) for UI testing    |
| `--logging`              | Log at debug level to `uzdoom-loader.log` next to the executable        |
| `--debug`                | Debug-level logging (e.g. every key event)                              |

If stdout is not a TTY, the app prints the selected/deselected addons to stderr and exits instead of
starting the TUI.

## Layout

```
src/
  main.rs    entry point: logging setup, CLI import → config save, non-TTY dump, run_tui()
  lib.rs     re-exports all modules so tests/ can use them (main.rs declares the same modules again)
  cli.rs     clap `AppArgs`
  config.rs  Config / Settings / AddonInfo / FolderInfo, JSON load/save, scanning, ordering, missing-file logic
  scan.rs    import_from_files(): files from CLI or add mode → Config
  run.rs     config_path(), launch command building, real + fake game process spawning
  ui.rs      everything TUI (~4000 lines): App state, key/mouse handling, rendering, run_tui() event loop
  types.rs   colors, modifiers, layout sizes, timings, footer strings, ADDON_EXTENSIONS
  utils.rs   is_command_available(), list_files() (path suggestions), resolve_game_exec()
  log.rs     log file path + opening
tests/
  config_tests.rs  Config manipulation (toggle, delete, move, swap_groups, folders, paths)
  ui_tests.rs      App construction, tree building, menu/help lists, config save/load round trips
  utils_tests.rs   is_command_available, resolve_game_exec
```

## Data model

`Config` (`config.rs`) is the only persisted state:

```
addons:             BTreeMap<String, AddonInfo>   // key = file name (e.g. "brutal.pk3") → { path, enabled }
addon_order:        Vec<String>                   // load order; entries are keys of `addons`
folders:            BTreeMap<String, FolderInfo>  // absolute dir → { expanded, selected }
settings:           Settings                      // { show_suggestions, pre_args, post_args }
missing_addons:     Vec<String>                   // recomputed on load by check_addon_paths()
missing_scan_paths: Vec<String>                   // recomputed on load by check_addon_paths()
```

```json
{
  "addons": { "myaddon.pk3": { "path": "/abs/path/myaddon.pk3", "enabled": true } },
  "addon_order": ["myaddon.pk3"],
  "folders": { "/abs/path": { "expanded": true, "selected": false } },
  "settings": { "show_suggestions": true, "pre_args": "prime-run", "post_args": "-skill 4" },
  "missing_addons": [],
  "missing_scan_paths": []
}
```

Things that are easy to get wrong:

- **Addons are keyed by file name, not path.** Two files with the same name in different folders
  collide; the second one is silently skipped.
- **Tree folders are derived, not stored.** `App::get_tree_items()` walks `addon_order` and emits a
  `TreeItem::Folder` whenever the parent dir of the addon path changes, so one directory can appear
  more than once if its addons are not contiguous in the order. Folder group moves (W/S on a folder)
  go through `Config::swap_groups()`, and `track_moved_item()` puts the cursor back on the moved item.
- **`folders` holds two kinds of data.** It is the scan-path list (Scan Paths tab, rescans) *and* the
  tree expand/collapse state. `set_folder_expanded()` inserts missing keys, so expanding a sub-folder
  in the Addons tab turns it into a scan path.
- **Load has side effects.** `Config::load()` rescans every folder in `folders` recursively (new files
  are added disabled) and recomputes the missing lists. If parsing fails it returns an empty default,
  and the TUI saves that on exit.
- **Saving happens only on clean TUI exit** (`run_tui` end), when Edit Args is confirmed, and when
  suggestions are toggled.
- **"fd" names are historical.** The `fd` tool is no longer used. `utils::list_files()` (walkdir,
  depth 1, case-insensitive prefix match) drives the path suggestions and the missing-file search;
  `FD_OUTPUT_LINES_MAX`, `search_with_fd` and `rescan_missing_with_fd` keep their old names.

## Launching (`run.rs`)

`pre_args` and `post_args` are split with `shlex`. If `pre_args` starts with `prime-run`, that becomes the
program and the game binary its argument. The command is built in two places that must stay in sync:
`build_launch_command()` (the logged string) and `spawn_game_process()` (the real `Command`). The game
runs in a background thread with stdout/stderr piped into an `mpsc` channel that
`App::check_console_output()` drains every frame. The Console buffer is capped at
`CONSOLE_OUTPUT_MAX_LINES`. `spawn_fake_process()` imitates this for `--fake-launch` and can be
stopped from the menu ("Terminate Fake").

## TUI (`ui.rs`)

`run_tui()` polls every `TUI_POLL_INTERVAL_MS` (16 ms) and redraws every iteration. `App` holds
everything as flat fields. Modes are booleans or `Option`s, and `handle_key()` checks them in this order:
folder add mode → add mode → folder menu → command menu → launch error → Edit Args → help →
missing report → tab switching → per-tab handlers. Some keys are handled earlier in `run_tui()`
itself: Enter/Esc clear the message bar, Esc closes or cancels the missing report, and ←/→ (with Ctrl, ±10)
move the cursor in the input fields.

Command-menu actions (`MenuAction` → `action_*`) re-implement the Addons tab key handlers
(`handle_addons_tab_key`). If you change one behaviour, change both.

The missing report rescan runs in a thread. It takes `self.config` with `std::mem::replace`, so while
the thread runs, `App` holds an empty default config, and `check_scan_complete()` puts the real one back.

### Keys

| Context                       | Keys                                                                                              |
| ----------------------------- | ------------------------------------------------------------------------------------------------- |
| Everywhere (no popup)         | `Tab` / `Shift+Tab` cycle Addons → Scan Paths → Console; `Enter`/`Esc` dismiss message            |
| Addons                        | `q` quit · `r` launch · `p` add path · `m` menu · `h` help · `e` edit launch args                 |
|                               | `↑↓`/`k j` move (skips missing addons) · `PgUp/PgDn` ±10 · `←/→` collapse/expand                  |
|                               | `Enter` expand folder / toggle addon · `Space` toggle addon / whole folder                        |
|                               | `+`/`=` expand all · `-` collapse all · `a` select all · `d` deselect all                         |
|                               | `w`/`s` move addon or folder group up/down · `Delete` remove addon or folder                      |
| Scan Paths                    | `↑↓`/`k j` · `Space` toggle checkbox · `a`/`d` select/deselect all · `p` add folder               |
|                               | `Delete` remove folder (and its direct addons) · `m` folder menu · `q` quit                       |
| Console                       | `PgUp/PgDn` scroll (PgDn to bottom re-enables autoscroll) · `m` menu · `q` quit                   |
| Add path / Add folder         | type path · `Tab` toggle suggestions · `↑↓` pick · `Enter` fill/confirm · `Esc` cancel            |
| Edit Args (`e`)               | `Tab`/`↑↓` focus · `←→` cursor or button · `Enter` on OK/Cancel · `Esc` close                     |
| Missing report                | `r` rescan · `c` clear missing · `i`/`Esc` ignore (Esc cancels a running scan) · `←→` · `Enter`   |
| Mouse                         | wheel scrolls lists/menus/console · click selects · double-click toggles                          |

Single-letter commands (`q`, `j`, `k`) are matched before text input in the add modes and in Edit
Args, so those letters cannot be typed there. The help popup (`get_help_items`) also lists `G` /
`Shift+G` for the Console, which are not implemented.

## Conventions

- Match the existing style: plain `match` on `KeyCode`, `Style::reset()`-based styling, colors and
  sizes come from `types.rs` constants (add a constant rather than a literal).
- Keep `tracing` logging, but nothing may write to stdout or stderr while the TUI is running (the
  default subscriber writes to stderr; see open bugs).
- New behaviour in `config.rs` gets a test in `tests/config_tests.rs`. Tests use the lib crate
  (`uzdoom_loader::...`), so new items must be `pub`.
- `uzdoom-loader.json` is git-ignored user data. Don't commit it or rely on its contents in tests.
- Dependencies: ratatui 0.29, crossterm 0.28, clap 4 (derive), serde/serde_json, walkdir, shlex,
  tracing/tracing-subscriber, atty (unmaintained; replace with `std::io::IsTerminal`).
