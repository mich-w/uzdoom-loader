# uzdoom-loader

Terminal UI addon manager for **Uzdoom** (a Doom source port). Browses, selects, and manages Doom WAD/PK3 addon files in a tree view, then launches Uzdoom with the selected addons in load order.

## Quick Start

```bash
cargo run -- --folder /path/to/addon-folder --files addon1.pk3
cargo run -- --prime          # launch Uzdoom directly via NVIDIA Prime (no TUI)
cargo run -- -c /custom/path.json
cargo run -- --logging        # enable file logging
```

Config defaults to `./uzdoom-loader.json`.

## Architecture

```
main.rs          ← entry point: parses CLI, decides CLI mode vs TUI mode
cli.rs           ← clap argument definitions
log.rs           ← log file path resolution + initialization
run.rs           ← blocking Uzdoom launcher (used by --prime CLI mode)
scan.rs          ← file scanner: resolves paths (via fd), imports files/folders into Config
config.rs        ← Config struct, JSON persistence, addon ordering, folder management
ui.rs            ← ratatui CUI: tree view, keyboard/mouse handlers, add mode with fd suggestions
```

**CLI mode:** import folders/files → merge into config → save → exit.
**TUI mode:** load config → run event loop → save config on exit.

## Key Types

### `Config` (config.rs)
```
addons: BTreeMap<String, AddonInfo>    // name → { path, enabled }
addon_order: Vec<String>               // load order (names referencing addons)
folders: BTreeMap<String, FolderInfo>  // folder paths → { expanded }
settings: Settings                     // { show_suggestions }
```

### `TreeItem` (ui.rs)
```
Folder { name, expanded, child_count }   // folder header in the tree
File { name, selected }                  // individual addon (checkbox)
```

### `App` (ui.rs) - Additional State
```
menu_mode: bool                          // help menu popup open/closed
menu_list_state: ListState               // cursor position in help menu
```

## Key Code Patterns

### Folder group swap (W/S keys)
`ui.rs` W/S handlers detect if cursor is on a folder, extract the folder's addon names from the tree, then call `config.swap_groups()`. This swaps two adjacent folder groups in `addon_order`. The cursor is tracked via `track_moved_item()` which searches `new_items` for the moved folder/file by name.

### Path resolution (scan.rs + config.rs)
When importing a file, if it's not an absolute path, `resolve_addon_path()` calls `fd` to search the HOME directory. The parent folder is registered in `folders` for future rescanning (`rescan_configured_folders()` walks registered folders and adds new .wad/.pk3 files found).

### Config persistence
Config is JSON, loaded on startup (defaults to empty if missing), saved on TUI exit via `run_tui()`. Auto-resolves missing addon files on load via `resolve_paths()`.

### Tree building (get_tree_items, ui.rs)
Iterates `addon_order`. Tracks the current folder (derived from addon path parent). Pushes `TreeItem::Folder` when the folder changes, then pushes `TreeItem::File` for each addon in that folder (only if `expanded`).

## Keyboard Shortcuts (TUI)

| Key | Action |
|-----|--------|
| `q` / `Esc` | Quit |
| `r` | Launch Uzdoom (detached) |
| `p` | Enter add mode (path input with fd suggestions) |
| `Tab` | Toggle suggestion dropdown |
| `↑` / `k` | Navigate up |
| `↓` / `j` | Navigate down |
| `←` / `→` | Collapse / expand current folder |
| `Space` / `Enter` | Toggle addon selection or expand/collapse folder |
| `+` / `=` | Expand all folders |
| `-` | Collapse all folders |
| `a` | Select all addons |
| `d` | Deselect all addons |
| `w` / `W` | Move item up (folder: swap addon group up) |
| `s` / `S` | Move item down (folder: swap addon group down) |
| `Delete` | Delete addon or folder |
| `m` | Toggle help menu popup |
| Mouse scroll | Navigate |
| Mouse click | Select item |
| Double-click | Toggle addon/folder |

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
    "/path/to/folder": { "expanded": true }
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

## Current Session Context

- **Bug fixes applied:** W/S folder move now tracks cursor on the folder header (not jumping to first child).
- **Refactoring done:** Removed ~320 lines of dead code (unused config methods, unused Separator enum variant), extracted `track_moved_item()` helper, removed unused `_items_before` variable. Zero warnings.
- **`track_moved_item()`** is in `ui.rs` — called after W/S/S operations to re-sync `selected_item` after `get_tree_items()` rebuild.
