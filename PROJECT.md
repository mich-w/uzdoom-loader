# uzdoom-loader

Terminal UI addon manager for **UZdoom** (a Doom source port). Browses, selects, and manages Doom WAD/PK3 addon files in a tree view, then launches UZdoom with the selected addons in load order.

## Quick Start

```bash
cargo run -- --folder /path/to/addon-folder --files addon1.pk3
cargo run -- --prime          # launch UZdoom directly via NVIDIA Prime (no TUI)
cargo run -- -c /custom/path.json
cargo run -- --logging        # enable file logging
```

Config defaults to `./uzdoom-loader.json`.

## Architecture

```
main.rs          ← entry point: parses CLI, decides CLI mode vs TUI mode
cli.rs           ← clap argument definitions
log.rs           ← log file path resolution + initialization
run.rs           ← blocking UZdoom launcher (used by --prime CLI mode)
scan.rs          ← file scanner: resolves paths (via fd), imports files/folders into Config
config.rs        ← Config struct, JSON persistence, addon ordering, folder management
types.rs         ← shared constants and types (fd args, UI dimensions, extensions)
ui.rs            ← ratatui CUI: tree view, keyboard/mouse handlers, add modes with fd suggestions
```

**CLI mode:** import folders/files → merge into config → save → exit.
**TUI mode:** load config → run event loop → save config on exit.

## Key Types

### `Config` (config.rs)
```
addons: BTreeMap<String, AddonInfo>    // name → { path, enabled }
addon_order: Vec<String>               // load order (names referencing addons)
folders: BTreeMap<String, FolderInfo>  // folder paths → { expanded, selected }
settings: Settings                     // { show_suggestions }
```

### `AddonInfo` (config.rs)
```
path: String        // absolute path to .wad or .pk3 file
enabled: bool       // whether addon is selected for launch
```

### `FolderInfo` (config.rs)
```
expanded: bool      // whether folder is expanded in tree view
selected: bool      // whether folder is selected for batch operations (Scan Paths tab)
```

### `TreeItem` (ui.rs)
```
Folder { name, expanded, child_count }   // folder header in the tree
File { name, selected }                  // individual addon (checkbox)
```

### `App` (ui.rs) - Additional State
```
add_mode: Option<AddMode>                // addon add mode state
folder_add_mode: Option<FolderAddMode>   // folder add mode state (Scan Paths tab)
folder_menu_mode: bool                   // folder commands menu open/closed
menu_mode: bool                          // help menu popup open/closed
help_mode: bool                          // help view open/closed
missing_report_mode: bool                // missing addons report view open/closed
current_tab: Tab                         // Addons | ScanPaths
```

### `AddMode` / `FolderAddMode` (ui.rs)
```
input: String                    // user's typed path input
suggestions: Vec<AddSuggestion>  // fd results
selected_suggestion: Option<usize>  // currently highlighted suggestion
show_suggestions: bool           // whether to display suggestion list
source_folder: Option<PathBuf>   // addon mode only: parent folder for new addon
```

### `AddSuggestion` (ui.rs)
```
path: String     // full path (with trailing / for directories)
is_folder: bool  // whether suggestion is a directory
```

## Key Code Patterns

### Folder group swap (W/S keys)
`ui.rs` W/S handlers detect if cursor is on a folder, extract the folder's addon names from the tree, then call `config.swap_groups()`. This swaps two adjacent folder groups in `addon_order`. The cursor is tracked via `track_moved_item()` which searches `new_items` for the moved folder/file by name.

### Path parsing for fd suggestions (ui.rs)
`parse_path_parts()` extracts the search base directory and search pattern from user input. Handles `~` expansion, trailing separators, and parent directory resolution. Used by both `update_suggestions()` (addons) and `update_folder_suggestions()` (folders).

### fd suggestion arguments (types.rs)
`FD_ADDON_ARGS` — base args for addon suggestions (files + directories, case-insensitive, max-depth 1).
`FD_FOLDER_ARGS` — base args for folder browsing (directories only, same other options).
`FD_SEARCH_ARGS` — base args for missing addon file search (files only, fixed-strings, scans HOME).

### Folder selection (Scan Paths tab)
Folders in the Scan Paths tab support `[x]`/`[ ]` checkboxes. `config.selected_folder_count()` returns count of selected folders. `select_all_folders()` / `deselect_all_folders()` methods. Toggled via Space key, A/D keys, or folder menu.

### Add mode (addon file/folder input)
`p` key enters add mode with fd suggestions. Enter fills selected suggestion or confirms typed path. Tab toggles suggestion dropdown. Path parsing handles `~`, absolute paths, and trailing separators. Supports adding folders (triggers rescan) or individual .wad/.pk3 files.

### Folder add mode (Scan Paths tab)
`P` key on Scan Paths tab enters folder add mode. Uses `FD_FOLDER_ARGS` (directories only). Enter confirms typed path if not a directory (shows error). Suggestions always show trailing `/`.

### Config persistence
Config is JSON, loaded on startup (defaults to empty if missing), saved on TUI exit via `run_tui()`. Auto-resolves missing addon files on load. `rescan_configured_folders()` walks registered folders and adds new .wad/.pk3 files found.

### Tree building (get_tree_items, ui.rs)
Iterates `addon_order`. Tracks the current folder (derived from addon path parent). Pushes `TreeItem::Folder` when the folder changes, then pushes `TreeItem::File` for each addon in that folder (only if `expanded`).

## Keyboard Shortcuts (TUI)

### Addons Tab
| Key               | Action                                           |
| ----------------- | ------------------------------------------------ |
| `q` / `Esc`       | Quit                                             |
| `r`               | Launch UZdoom (detached)                         |
| `p`               | Enter add mode (path input with fd suggestions)  |
| `Tab`             | Switch to Scan Paths tab                         |
| `Shift+Tab`       | Switch to Scan Paths tab                         |
| `↑` / `k`         | Navigate up                                      |
| `↓` / `j`         | Navigate down                                    |
| `←` / `→`         | Collapse / expand current folder                 |
| `Space` / `Enter` | Toggle addon selection or expand/collapse folder |
| `+` / `=`         | Expand all folders                               |
| `-`               | Collapse all folders                             |
| `a`               | Select all addons                                |
| `d`               | Deselect all addons                              |
| `w` / `W`         | Move item up (folder: swap addon group up)       |
| `s` / `S`         | Move item down (folder: swap addon group down)   |
| `Delete`          | Delete addon or folder                           |
| `m`               | Toggle help menu popup                           |
| `h`               | Toggle help view                                 |
| Mouse scroll      | Navigate                                         |
| Mouse click       | Select item                                      |
| Double-click      | Toggle addon/folder                              |

### Scan Paths Tab
| Key         | Action                             |
| ----------- | ---------------------------------- |
| `Tab`       | Switch to Addons tab               |
| `Shift+Tab` | Switch to Addons tab               |
| `a`         | Select all folders (no message)    |
| `d`         | Deselect all folders (no message)  |
| `p` / `P`   | Add folder (opens folder add mode) |
| `Delete`    | Remove selected folder             |
| `Space`     | Toggle folder selection checkbox   |
| `m`         | Open folder commands menu          |
| `↑` / `↓`   | Navigate folder list               |
| `q` / `Esc` | Quit                               |

### Add Mode (both tabs)
| Key         | Action                                         |
| ----------- | ---------------------------------------------- |
| `Enter`     | Fill selected suggestion or confirm typed path |
| `Tab`       | Toggle suggestion dropdown                     |
| `↑` / `↓`   | Navigate suggestions                           |
| `Esc` / `q` | Cancel add mode                                |

### Folder Add Mode (Scan Paths tab)
| Key         | Action                                         |
| ----------- | ---------------------------------------------- |
| `Enter`     | Fill selected suggestion or confirm typed path |
| `Tab`       | Toggle suggestion dropdown                     |
| `↑` / `↓`   | Navigate suggestions                           |
| `Esc` / `q` | Cancel add mode                                |

### Missing Report Mode
| Key         | Action                                 |
| ----------- | -------------------------------------- |
| `R`         | Rescan missing addons with fd          |
| `C`         | Clear missing addons/paths from config |
| `I` / `Esc` | Ignore & continue (closes report)      |
| `←` / `→`   | Select previous/next option            |
| `↑` / `↓`   | Scroll report text                     |

## Dependencies

- **ratatui** 0.29 — Terminal UI
- **crossterm** 0.28 — Terminal manipulation
- **clap** 4 (derive) — CLI parsing
- **serde** + **serde_json** 1 — JSON persistence
- **walkdir** 2 — Directory walking
- **tracing** + **tracing-subscriber** 0.3 — Structured logging
- **atty** 0.2 — TTY detection

External tool: `fd` (used for path resolution and input suggestions).

## Config File Format

```json
{
  "addons": {
    "myaddon.pk3": { "path": "/absolute/path/to/myaddon.pk3", "enabled": false }
  },
  "addon_order": ["myaddon.pk3", "other.wad"],
  "folders": {
    "/path/to/folder": { "expanded": true, "selected": false }
  },
  "settings": { "show_suggestions": true }
}
```

## Build / Run

```bash
cargo build
cargo run --release
cargo test
```

## Testing

```bash
cargo test                          # run all tests
cargo test --release                # tests with release optimizations
```

### Coverage (local)

Requires: `cargo install cargo-llvm-cov` + `rustup component add llvm-tools`

```bash
./coverage.sh                       # run tests + generate HTML report
cargo llvm-cov --release --all-targets --lcov   # LCOV report → target/coverage/lcov.info
cargo llvm-cov --release --all-targets --html   # HTML report → target/coverage/html/
```

Tests live in `tests/`:
- `tests/config_tests.rs` — 43 tests for Config data manipulation (toggle, delete, move, swap, folder ops, path checks)
- `tests/utils_tests.rs` — 6 tests for utility functions (`is_command_available`, `resolve_game_exec`)

## Current Session Context

### Recent Refactoring
- **fd args moved to types.rs**: `FD_ADDON_ARGS`, `FD_FOLDER_ARGS`, `FD_SEARCH_ARGS` constants centralize fd command arguments.
- **`parse_path_parts()` helper**: Extracts duplicated path parsing (~40 lines) used by both add modes.
- **`render_suggestions_list()` / `render_suggestions()` helpers**: Extracted duplicated suggestion rendering code (~50 lines).
- **File reduced**: ui.rs went from 2925 → 2844 lines (-81 lines). Zero warnings.

### Scan Paths Tab Features
- Folder selection with `[x]`/`[ ]` checkboxes
- Select all (`a`), deselect all (`d`) — no confirmation messages
- Add folder (`P`) with fd suggestions (directories only)
- Folder commands menu (`M`) with Add/Remove/Select All/Deselect All/Rescan

### Bug Fixes
- W/S folder move tracks cursor on folder header (not jumping to first child)
- Enter key in folder add mode: confirms typed path unless a suggestion is explicitly selected
- Report screen: "Ignore & Continue" selected by default (was "Clear Missing")
- Tab bar: uses `REVERSED` selection style (consistent with menus)
- Removed ~320 lines of dead code (unused config methods, unused Separator enum variant)

### `track_moved_item()`
Located in `ui.rs` — called after W/S operations to re-sync `selected_item` after `get_tree_items()` rebuild.
