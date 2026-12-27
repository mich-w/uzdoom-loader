# Changelog

## 0.5.0 (2026-12-27)

### Added
- The launch history and the savegames are tabs of their own, *History* and *Saves*, instead of a popup. *Console* stays the
  last tab. New saves show up in them while the game runs.
- Saves are listed by their name in the game, with the level and the time played, not just by file name.
- Load order view: `F` lists just the enabled addons, numbered in load order, without folders. Everything works there too:
  dragging, `W` / `S`, the filter and the details.
- `R` on the *Saves* tab plays the selected save with the addons it needs (it used to start the current setup, whatever
  was selected). When some are missing, the save inspector says which.
- *Rescan Mod Folders* in the menu (`M`) of the addon list, to pick up new files without going to the *Mod Folders* tab.
- App Settings (`,`): how folder names are shown, what happens once the game runs (Console, stay on the tab, quit the loader), the
  check of the last save before playing, looking for new addons at startup, path suggestions and the mouse.
- `/` filters the *History* and *Saves* tabs too: by name, level, date, profile or an addon the launch had.
- Without an IWAD in Launch Options, the top bar and Launch Options name the game the engine will run: the one last picked in it.
- Scrollbars follow the pointer when dragged, in every list and text box (in lists they only moved the cursor), and the mouse wheel gets
  faster when turned fast (*Faster scrolling* in App Settings).
- Messages show how to close them: `[Esc]Close [x]` in the corner.
- The version is shown on the right of the top bar.
- The number keys `1` to `5` switch tabs, and the tab bar shows them. On narrow terminals it names only the current tab.

### Changed
- The top bar starts with the engine and whether it was found.
- Restoring a launch or importing a setup is one step: *Load*. Saving it as a profile is optional, and the preview says when it is
  one of your profiles already.
- The warning before a launch names the addons your last save misses instead of their script modules, and *Play the save* starts
  the game in it with the right ones.
- The launch history lists launches in a row with the same setup as one entry, with the time played, failed launches marked and
  how the setup differs from your current one.
- Folders in the addon list are shown without the path they all share (`KETX/SOUNDS` instead of
  `/media/games/doom/KETX/SOUNDS`), so they are easy to tell apart. The one under the cursor shows its full path.
- Play and the save inspector no longer freeze the app while they read big addons: these are read once, several at a
  time, and a popup shows the progress if it takes a moment.
- Removing a whole mod folder with `Delete` asks first (`Delete` again confirms).
- After loading a setup from the *History* or *Saves* tab, the addon list is shown.

### Fixed
- Launch Options shows a Flatpak engine set by its bare app id (`org.zdoom.UZDoom`) as the detected engine, not as *Custom*.

## 0.4.0 (2026-12-26)

### Added
- The project has a license: MIT.
- Ready-made downloads: every release comes with a build for 64-bit Linux that runs on any distribution, and one for
  Windows.
- Windows support (experimental): finds the engine next to the loader, in `PATH` or in Program Files, IWADs next to the
  engine and in Steam's games, saves in *Saved Games* or a portable engine's `Save` folder, and imports `.bat` files.
- Drag and drop in the addon list: drag a folder past other folders, or an addon to any place in the list, to change the
  load order. A line shows where it lands, the list scrolls at its edges, `Esc` cancels and `Ctrl+Z` undoes. An addon
  dropped outside its folder gets a folder row of its own there; its file stays where it is.
- The welcome screen shows the steps to a first launch: whether the engine and an IWAD were found (and what to do if
  not), then add mods, tick them, play. Its keys can be clicked.
- While no addon is ticked, the addon list says what to do next; adding a folder says that its addons start switched off.
- The footer of the addon list shows what the keys do to the item under the cursor (enable or disable an addon, collapse
  or expand a folder), and Stop instead of Play while the game runs.
- Clicking the arrow of a folder in the addon list expands or collapses it.
- Clicking a checkbox toggles it, in the addon list and in Mod Folders.

### Changed
- Help and the command menu are grouped by topic, with the keys to start with first.
- Clearer wording: *Scan Paths* is now *Mod Folders*, *Selected* is *Enabled*, *Run* is *Play*, and the title of the addon
  list says that later addons override earlier ones.

### Fixed
- Collapsing a folder that is listed more than once moved the cursor to another row.

## 0.3.0 (2026-12-24)

### Added
- Conflict check: enabled addons that have the same map, or are two versions of the same mod, are marked in the
  list with what clashes.
- `packaging/PKGBUILD`, to install with `pacman` on Arch and Manjaro.
- *Custom* IWAD in Launch Options: type a path or a file name.
- On terminals with fewer than 30 rows the header, tabs and footer take one line each: 6 more rows for the
  addon list.
- Messages say `1 addon` and `2 addons` instead of `1 addons` or `file(s)`.
- Short game names (Plutonia, TNT) in the header, the Launch History and the Profiles popup.
- Path suggestions mark folders with a plain `+` instead of emoji, whose width differs between terminals.
- The welcome screen mentions Import and the Launch History.
- The command menu is narrower and no longer changes the header.
- The empty Console says how to launch the game.
- More addon types: `.pk7`, `.zip` (scans take only the ones that look like a mod) and DeHackEd patches
  (`.deh`, `.bex`), which are passed with `-deh`.
- Details pane (`V`) in half of the Addons tab, following the cursor: path, size, date, maps, ACS libraries,
  number of classes and the profiles using the addon. Click it (or `Shift+V`) to scroll it with the wheel and
  arrow keys; click the list (or `Esc`) to go back.
- Repeat the last launch with `Shift+R`: its engine, launch options and addons, whatever is enabled now.
- Undo with `Ctrl+Z`: deleting, reordering, (de)selecting, removing scan paths, launch options, and
  loading a profile, an import or a save's setup (up to 50 steps, for this session).
- After the game exits normally, a hint to save the setup as a profile if none has it; `N` does that from
  any tab. The Profiles popup shows when each profile was last played.
- *Play this save* in the save inspector: loads the save's addons and starts the game in the save. Works
  with Flatpak engines too (UZDoom, GZDoom 4.11 or newer).
- Launching warns when the newest save wouldn't load with the enabled addons, and names what differs
  (another version, an addon that isn't enabled or whose file is missing, another order). Asked once per addon setup.
- The save inspector also lists addons without ACS whose weapons, monsters or items are in the save: the
  engine refuses the save without them. It used to say they don't matter.
- The path inputs (`P`) start in the home folder (`~/`) and list its contents right away; typing or
  pasting an absolute path replaces the `~/`, and an empty input lists `/`. The suggestions scroll with
  the wheel and a scrollbar.
- Save inspector (Launch History → Saves tab → `Enter`): reads a savegame's IWAD, map file and ACS
  modules and finds each module in your addons, in another version of one, or nowhere; lists the files
  to load in order, searches the folders next to your scan paths for missing versions, and takes the
  result to the Import preview. Works for saves made before the launch history existed.
- Launch history (`L`): every launch with its engine, launch options, addons in load order and
  profile, and the savegames written during it (found in the engines' save folders, native and
  Flatpak, and `-savedir`). `Enter` restores a launch's setup through the Import preview, to load a
  save that needs those addons. Kept in `~/.local/state/uzdoom-loader/launches.json`.
- Import a setup (`I`, menu *Import Command or Log…*, or `--import`) from a launch command, a script
  that runs the engine, or an engine log (the last game's `game.log` is prefilled): the IWAD, addons in
  load order and launch options, previewed, then saved as a profile, saved and loaded, or applied. Gets
  back the exact addon set a savegame needs. A command's relative paths that aren't found where it ran
  are looked up among the addons and in the scan paths.
- Pasting into text fields works (bracketed paste), including multi-line commands.
- Flatpak and Snap installs of UZDoom / GZDoom / VKDoom / LZDoom are detected (Auto prefers native, then
  Flatpak, then Snap) and listed in Launch Options. A Flatpak is started with `flatpak run
  --file-forwarding`, so addons and the IWAD reach it through the document portal without granting it
  any folders; without a portal, the launch message names the `flatpak override` to run. A Snap gets a
  warning for files it can't read (outside home, hidden folders, unconnected removable media).
- *Custom* executable in Launch Options: type any command, path or `flatpak:<app id>`. `--exec` takes
  `flatpak:<app id>` too.
- IWADs are also looked up in Flatpak engines' data folders (`~/.var/app/<id>/…`) and
  `~/.local/share/games/<engine>`.
- Pick the game executable in Launch Options (Auto, uzdoom, gzdoom, plus vkdoom / lzdoom when
  installed); it is saved and part of profiles. The header shows whether it is installed.
- Mouse support everywhere: tabs, menu items, list rows, buttons (Launch Options, Clear Config, missing
  report), Launch Options fields and ◀ ▶ arrows, path suggestions, the message bar, every `[X]` key hint
  in footers and popup titles, and scrollbars (click the track to jump, drag, or click the arrows).
  Double-click loads a profile or toggles a scan path; clicking outside the menu or help closes it.
- *Clear Config…* in the menus (Addons and Scan Paths): clear all addons and scan paths (keeping launch
  options and profiles) or reset everything, after saving a `config.json.before-clear-<time>` backup.

### Fixed
- Path suggestions were empty in a folder with 50 or more hidden files, such as most home folders:
  hidden and other files no longer count towards the limit (now 500).
- The path input (`P`) is a closed box with the suggestions in their own box below it; the suggestions
  used to cover its bottom border.
- Small terminals: the footer leaves out its least important key hints instead of cutting off
  `[m]Menu`, `[H]elp` and `[Q]uit`; the header drops the counts before the engine status; the Import box
  and the welcome text wrap instead of being cut off.
- Text in the Save inspector, Import preview, launch error and Console wraps between words (it used to
  break mid-word), and wrapped rows keep the line's indentation.
- Scrollbars appear only when there is something to scroll, and their thumb shows the visible part.
- The command menu and help are as tall as their contents (they used to need scrolling even on a big
  screen), and the help's key column no longer shifts after long labels.
- A Flatpak engine starts when the IWAD is a bare name (`doom2.wad`) or a file that's missing (e.g. on
  an unmounted drive): only existing files are forwarded, the rest is passed for the engine to find.
- IWADs in the GZDoom Flatpak's `~/.var/app/org.zdoom.GZDoom/.config/gzdoom` are listed again.
- `--launch` starts the game even when the config can't be saved (read-only, disk full): a warning.
- The missing-files rescan disables an enabled addon it finds at a new path (a file name doesn't prove
  it's the same addon) and says so in the report, as folder rescans already did.
- The Console no longer passes the game's ANSI escape codes to the terminal (which garbled the whole
  screen, e.g. with the ENDOOM screen UZDoom prints on exit): colors are shown, other escape sequences
  and control characters are dropped, and a carriage return overwrites the line like in a terminal.
- A config that exists but can't be read (permissions, I/O error, invalid UTF-8) is no longer silently
  replaced by an empty one: it is backed up like an unparseable config, and if it can't even be copied,
  nothing is saved over it for that session.
- A new file appearing where a relocated addon used to be no longer overwrites that addon (losing its
  enabled state and order, or passing the same file to the game twice).
- Stopping the game (`T`) now stops its whole process group: a wrapper that forks the game (launcher
  script, `systemd-inhibit`, `firejail`, ...) no longer leaves it running. SIGTERM first, SIGKILL after
  3 seconds.
- Adding a single file (command line or `P`) no longer brings back addons you deleted from its folder,
  and no longer adds its folder as an extra scan path when a scan path already covers it.
- Command-line `FILES` are checked first: a directory, a missing file, a non-WAD/PK3 file or an IWAD is
  reported and the loader exits (code 2) without changing the config. A missing file is no longer
  silently replaced by a same-named file found somewhere under your home directory.
- Symlinked addon and IWAD files are found by folder scans (they were ignored), and a symlinked addon
  file added by hand is added as the link (in the link's folder), not as its target.
- A filter that matches nothing can be edited (`/`) and cleared (`Esc` or clicking `[Esc]Clear`) again.
- `Del` on a folder header while filtering deletes only the matching addons listed under it, not every
  addon in the folder (or the whole scan path).
- Collapsing, expand/collapse all, loading a profile or clearing the filter keep the cursor on the same
  header when a folder appears more than once in the load order, so a following `W`/`S` moves the right
  group.
- Unconfirmed Launch Options edits are no longer written by autosave or kept when quitting with
  `Ctrl+C`; only OK saves them.
- `Enter` on *Ignore & Continue* in the missing files report interrupts a running search like `I`/`Esc`
  instead of leaving it running in the background.
- Clicking a footer hint (e.g. `[H]elp`) while typing the filter runs it instead of typing the letter.
- A hand-edited `"skill": 0` no longer crashes Launch Options; out-of-range skills are clamped to 1–5
  on load.
- Pre/post args with an unmatched quote are reported (message bar, or `--launch` exits with code 2)
  instead of the game being launched silently without any of them.
- An executable or wrapper given as `~/...` (or a relative path) is launched from the expanded path; the
  header said DETECTED but the launch failed.
- Saving a symlinked `config.json` (dotfiles repo, Syncthing) writes the link's target instead of
  replacing the link with a regular file. Saves are also fsynced before the atomic rename.
- The missing files search no longer reports one found file as found for two missing addons with the
  same name, and says when a found file already belongs to another addon and wasn't used.
- A failed game exit opens the Launch Error popup over the Scan Paths folder menu too, like over the
  command menu.
- A folder header that appears more than once in the load order shows the number of addons in its own
  group, not the folder's total.
- The Scan Paths folder menu shows `Shift+Tab` for *Switch to Addons* (`Tab` goes to the Console).
- Expanding or collapsing folders while filtering (all folders are shown expanded then) is refused with
  a message instead of silently changing what you see after clearing the filter.
- `--debug` now writes the debug log file (like `--logging`); before, its output was dropped while the
  TUI ran, so it had no visible effect.
- A scan path stored twice with different spellings (`/mods` and `/mods/`) is merged on load instead of
  both being dropped.

### Changed
- Updated all libraries (ratatui 0.30, crossterm 0.29, walkdir 3, shlex 2). Building needs Rust 1.88 or newer.
- A missing addon is only matched to a newly found file of the same name under the same scan path, and
  is then disabled until you check it (the message bar names it). Before, any same-named file in any
  scan path (e.g. another mod's `maps.wad`) silently took over its place and enabled state.
- `--exec` accepts any executable name or path and only applies to that run; it overrides the
  executable chosen in Launch Options instead of being the only way to pick one.

## 0.2.0 (2026-11-01)

### Added
- Launch Options (`E`): IWAD picker (IWADs detected by header in the standard locations and scan paths),
  skill, warp, pre args (env vars / wrappers like `prime-run`) and post args.
- Profiles (`O`): save, load, update, rename and delete named setups (load order, enabled addons, launch
  options). `--profile NAME` applies one at startup.
- `--launch`: start the game without the TUI (with `--fake-launch`: print the command).
- Filter the Addons tree by file name (`/`).
- Add folders and addon files from inside the TUI, including from an empty config.
- Stop the running game (`T`); exit status is reported and failed exits open a scrollable error popup.
- Console: line wrapping, scrolling (arrows, PgUp/PgDn, `g`/`G`), autoscroll toggle.
- Live progress while searching for missing addons.
- Autosave (at most once a second) in addition to saving on exit.

### Changed
- Config moved to `~/.config/uzdoom-loader/config.json`; an old `./uzdoom-loader.json` is copied once.
- Game output goes to `~/.local/state/uzdoom-loader/game.log` (followed by the Console), so the game keeps
  running when the loader quits.
- New addons are keyed by path: same-named files in different folders can coexist. Old configs load as before.
- Folder scans no longer import IWADs as addons.
- Edit Args became Launch Options.
- When stdout is not a terminal, the load order is printed to stdout.

### Fixed
- A rescan could replace the config with an empty one; an unparseable config was overwritten.
- The launch command passed the binary name and every addon twice.
- The missing-file search never found anything.
- `q`, `j` and `k` couldn't be typed in text fields; Backspace and the cursor misbehaved.
- Select All toggled addons instead of selecting them.
- Expanding a folder turned it into a scan path; deleted addons came back on rescan.
- Moving a collapsed folder (or past one) did nothing.
- Mouse clicks hit the wrong row after scrolling; the first Enter after a message was swallowed.
- The terminal was left broken after a crash; log lines garbled the screen.

## 0.1.0 (2026-08-13)

- First version: tree of addons from scan paths, enable/disable, load order, launch UZDoom/GZDoom.
