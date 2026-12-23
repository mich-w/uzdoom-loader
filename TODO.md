# TODO

## To do

### Next: saves
- [ ] Play a save directly: "Play this save" in the Save inspector sets the needed addons and starts the game
      in that save (`-loadgame`; first check that it works in a Flatpak, where the save's path has to be
      readable inside the sandbox)
- [ ] Warn before launching when the newest save wouldn't load with the enabled addons, naming what differs
      (e.g. Lexicon 1.0 → 1.1)

### Everyday use
- [ ] Quick relaunch: one key repeats the last launch; "last played" per profile (both from `launches.json`)
- [ ] After a clean exit, offer to save the setup as a profile if none matches it
- [ ] Undo (`Ctrl+Z`) for deleting, reordering and select/deselect all
- [ ] Export / import a profile as a standalone JSON file

### Knowing the addons
- [ ] Details panel for the selected addon: size, date, maps and ACS modules (`savegame.rs` already reads
      WAD and pk3 contents)
- [ ] Conflict check: enabled addons that replace the same map, or two versions of the same mod
- [ ] More file types: `.pk7`, `.zip`, `.deh` (low priority; pk7 needs a 7z reader)

### Interface
- [ ] More rows for the addon list on short terminals (header, tab bar and footer take 9 of 24)
- [ ] Type an IWAD path in Launch Options; only detected ones can be picked (workaround: add its folder as a
      scan path)
- [ ] Hint in the empty Console ("press R to launch")
- [ ] Narrower command menu, and no "[MENU]" label in the header while it is open
- [ ] Mention Import and Launch History on the welcome screen
- [ ] Short IWAD names ("Plutonia", "TNT") where space is tight, e.g. the history list at 80 columns
- [ ] Plurals: "Scan Paths (1 folders)" and the "(s)" in messages
- [ ] Path suggestions: a plain marker instead of 📁 / 📄 (their width differs between terminals)

### Release
- [ ] Release 0.3.0: version bump, date in CHANGELOG
- [ ] `PKGBUILD`, to install it with `pacman`
- [ ] GitHub Actions: run `scripts/check.sh` on every push

### Verify
- [ ] Real launch with IWAD, skill and warp set (launches through the UZDoom Flatpak with `prime-run` work)
- [ ] Quit the loader while the game is running and check that the game keeps going (output keeps
      landing in `~/.local/state/uzdoom-loader/game.log`)
- [ ] First run from the project folder copies `./uzdoom-loader.json` to `~/.config/uzdoom-loader/config.json`

### Tooling
- [ ] Install `cargo-llvm-cov` + `llvm-tools` if coverage reports are wanted (`./coverage.sh`)

### Code
- [ ] Split `Config::load` (read) from the folder rescan, to speed up startup and testing
- [ ] Don't persist `missing_addons` / `missing_scan_paths` (recomputed on every load)

### Known limitations
- [ ] Launch Options: opening it scans the scan paths for IWADs synchronously, which may lag on huge trees
- [ ] Profiles keep keys of addons deleted later (ignored on load, never pruned)
- [ ] Popups (Launch Options needs 21 rows) are clipped on very small terminals
- [ ] Long folder paths in the tree are cut off at the right edge (no horizontal scroll)
- [ ] Console: when the 1000-line buffer is trimmed, the scroll position shifts by source lines, not display rows

### Optional
- [ ] Delete the old local branches `backup/before-coauthor-removal` and `review-fixes`: they still hold
      `uzdoom-loader-bck.json` (personal paths). `master` and GitHub don't; the `local` remote's `master` does

## Done

### Docs and project
- [x] Rename PROJECT.md to AGENTS.md and update it to match the code
- [x] README (install, first run, keys, CLI, desktop shortcut, files), CHANGELOG, version 0.2.0, `--version`
- [x] AGENTS.md: stdout for non-TTY, full config example; Launch Options naming in `input.rs`
- [x] Release profile: LTO, single codegen unit, stripped (2.4 MB)
- [x] Merge `origin/master` (its console tweak was already superseded locally)
- [x] No co-author / AI attribution lines in commit messages (history rewritten, rule in AGENTS.md)
- [x] Rendering tests with ratatui `TestBackend`, including a no-panic sweep from 1x1 to 200x60
- [x] `scripts/check.sh` (clippy `-D warnings` + tests)
- [x] CLI tests against the real binary (`--launch`, non-TTY output)
- [x] Stop tracking `uzdoom-loader-bck.json`
- [x] One `popup: Option<Popup>` enum instead of separate popup booleans/options in `App`
- [x] Shared `render_list_popup()` for the command menu, help and folder menu
- [x] Split `ui.rs` (~4000 lines) into `src/ui/{mod,state,actions,keys,render}.rs`
- [x] `main.rs` uses the library crate; `atty` replaced with `std::io::IsTerminal`; clippy warning-free

### Data safety
- [x] A rescan can no longer replace the config with an empty one
- [x] A config that fails to parse is backed up (`<name>.invalid-<time>`) before defaults are used
- [x] Atomic saves and autosave once a second; the config is always saved on exit
- [x] Config in `~/.config/uzdoom-loader/config.json` (old `./uzdoom-loader.json` copied once)

### Launching
- [x] Correct command line: binary and addons no longer passed twice; pre-args work as an env/wrapper prefix
- [x] Game output goes to a log file that the Console follows; quitting the loader no longer kills the game
- [x] Exit status reported; failed exits open the error popup; `T` stops the running game
- [x] Enabled addons whose files are missing are skipped and named in the message
- [x] Launch Options (`E`): IWAD picker, skill, warp, pre/post args; Cancel restores everything
- [x] IWADs detected by header in standard dirs and scan paths; scans no longer import them as addons
- [x] Flatpak and Snap installs detected; a Flatpak gets the files through the document portal
- [x] Launch history (`L`) with the saves made during each launch
- [x] Save inspector: which addons, in which versions, a save needs
- [x] Import a setup from a launch command, script or engine log (`I`, `--import`)
- [x] Fake game process for testing (`--fake-launch`)
- [x] `--launch` starts the game without the TUI (for desktop shortcuts); `--fake-launch` prints the command

### Addons and scan paths
- [x] Missing-file search walks scan paths and `$HOME` recursively, in one pass, with live progress
- [x] Moved addons are relocated on rescan
- [x] Same-named files in different folders can coexist (new addons keyed by path)
- [x] Expanding a folder no longer turns it into a scan path (`tree_expanded`)
- [x] Deleted addons stay deleted after a rescan (`excluded_paths`)
- [x] Removing a scan path removes the addons in its subfolders too
- [x] Profiles (`O`, `--profile NAME`): save, load, update, rename and delete named setups
- [x] Filter the Addons tree by file name (`/`)
- [x] Moving a folder group works when folders are collapsed (`Config::move_run`)
- [x] Clear Config (menu): clear addons & scan paths or reset everything, with a backup first
- [x] Mouse clicks on popups, buttons, key hints, tabs and scrollbars (click/drag)
- [x] Choose the executable (uzdoom / gzdoom / …) in Launch Options; saved and part of profiles
- [x] Add folders/addons from inside the TUI, including when the config is empty

### TUI
- [x] Terminal restored after a crash; logs no longer garble the screen
- [x] Text fields: `q`/`j`/`k` can be typed, correct cursor/Backspace, Home/End, word jumps
- [x] Path input: Enter confirms the typed path, `~` and relative paths expanded, errors shown in place
- [x] Path input starts in the home folder and lists it; suggestions no longer empty with many hidden files
- [x] Narrow terminals: the footer and header drop the least important parts; text wraps between words
- [x] Scrollbars only when something overflows; menu and help as tall as their contents
- [x] Missing report scrolls by the popup's real height (`ScrollText`)
- [x] Select All selects (it used to toggle)
- [x] Cursor stays on the same item after changes; mouse clicks hit the right row
- [x] Each tab keeps its own cursor; per-tab menus; `h`/`r`/`e`/`t` work in every tab
- [x] Console: wraps lines, scrolls with arrows/PgUp/PgDn/`g`/`G`, autoscroll toggle (`a`)
- [x] Scrollable launch error popup (last 200 lines)
- [x] Enter no longer swallowed by the message bar; Esc no longer swallowed while typing
- [x] Executable detection cached instead of running every frame
