# Manual

Everything uzdoom-loader does, in detail. For a quick look, see the [README](../README.md).

- [First run](#first-run)
- [Details pane](#details-pane)
- [Importing a setup](#importing-a-setup-eg-to-load-an-old-save)
- [Launch history](#launch-history)
- [Which addons does a save need?](#which-addons-does-a-save-need)
- [Launch warning](#launch-warning)
- [Keys](#keys)
- [Flatpak and Snap installs](#flatpak-and-snap-installs)
- [Windows](#windows)
- [Command line](#command-line)
- [Files](#files)

## First run

```bash
uzdoom-loader --folder ~/games/doom/mods    # register a mod folder (scanned recursively) and open the TUI
uzdoom-loader                               # later: just open the TUI
```

Without any addons yet, the Addons tab shows the steps to a first launch and what is already in place:

![Welcome screen: engine and IWAD found, then add mods, tick them and play](screenshots/welcome.png)

You can also add folders or single files from inside the TUI with `P`: it lists your home folder to pick
from, or type or paste any path.

New files in your mod folders are found at the next start, or right away with *Rescan Mod Folders* in the menu (`M`).

1. Tick addons with `Space`, reorder by dragging or with `W` / `S` (on a folder header this moves the whole group).
2. Press `E` for **Launch Options**: pick the executable (Auto, each detected install, or *Custom* to
   type a command or path), the IWAD (*Custom*: type a path or file name) and the skill with `←` / `→`, set a warp, add wrapper commands such
   as `prime-run` or `gamemoderun` in *Pre args*. These are saved, and profiles remember them too.
3. Press `R` to launch. Output appears in the Console tab; `T` stops the game.
4. Press `O` for **Profiles**, then `N` to save this setup under a name.

## Load order view

`F` switches between the folders with all your addons and the load order: just the enabled addons, numbered, each
with its folder behind it. Drag them or use `W` / `S` there too (they skip the disabled addons in between); an addon
you disable leaves the list. The loader remembers which view you use.

![Load order view: the enabled addons, numbered, with their folders](screenshots/load-order.png)

## Details pane

`V` opens a pane next to the list (below it on terminals narrower than 100 columns) with what is in the
addon under the cursor: size, date, maps, ACS libraries, how many classes it defines, the profiles using it
and clashes with other enabled addons. It follows the cursor. Click the pane, or press `Shift+V`, to make the
wheel and `↑↓` scroll it; click the list or press `Esc` to go back. `V` closes it.

![Details pane next to the addon list, with the maps and scripts of the addon under the cursor](screenshots/details.png)

## Importing a setup (e.g. to load an old save)

UZDoom/GZDoom refuse a savegame unless the same ACS-carrying addons are loaded in the same order
("Level was saved with a different set or order of ACS modules"), and the engine has no switch to
skip that check. If you still have the command you launched it with, or its output, press `I` (or
`--import`) to get that exact setup back:

- **a launch command**, typed or pasted: `flatpak run org.zdoom.UZDoom -iwad … -file a.pk3 b.pk3 +map MAP07`
  (executable, wrappers, IWAD, skill, warp, addons in order, other arguments as post args);
- **a script** that runs the engine (its last command that does; a quoted path with spaces is fine).
  Relative paths are read from the script's folder, or where it `cd`s before the command (for a typed
  command: the current directory); a file that isn't there is looked up among your addons and in the
  mod folders, matching the whole relative path (`Lexicon/base.pk3` finds `…/mods/Lexicon/base.pk3`);
- **an engine log**: the input starts with the last game's log
  (`~/.local/state/uzdoom-loader/game.log`), so `I` then `Enter` imports the session you just played.
  A log lists the IWAD and every addon in load order (`adding …, N lumps`), not the launch options.
  The engine's own files and autoload folders are left out, and files a Flatpak engine got through
  the document portal (`/run/user/…/doc/…`) are mapped back to where they really are.

![Import preview: executable, IWAD, launch options and the addons in load order](screenshots/import.png)

The preview marks each addon as known (✓), new (+, will be added) or unusable (✗). **Load** (`Enter`)
enables the imported addons in that order and disables everything else. To keep the setup as a profile too, type
a name first; **Only save profile** saves it without loading. If the setup is one of your profiles already, the preview
says which.

## Launch history

Every launch is recorded (engine, launch options, addons in load order, profile, when it started and
ended). The **History** tab (`3` or `L`) lists them, newest first, with the savegames written during each one. They're found in the
engines' save folders, native and Flatpak, and in any `-savedir`. Select the launch a save came from and
press `Enter` to get that setup back through the same preview as Import.

Launches in a row with the same setup (engine, launch options, addons and their order) share one entry: `×5` says how
many, with the time played in all of them. `! failed` marks launches the game didn't end cleanly. Each entry also says how it
differs from what you have now: `+2 -1 addons` means that restoring it enables two addons and disables one. The box
below names them and lists every launch with its exit message.

![History tab: past launches with their saves, and the details of the selected one](screenshots/history.png)

## Which addons does a save need?

For saves made before the history existed (or by a game started some other way), the **Saves** tab
(`4`) lists every savegame, newest first, with the name you gave it in the game and its level. `R` plays the
selected one with the addons it needs; `Enter` shows what those are, read from the save itself. While the game
runs, new saves show up in both tabs by themselves.

![Saves tab: savegames with their names, levels and launches](screenshots/saves.png)

A save records its IWAD, its map's file and every ACS module that was loaded, by name and size, in
order. The inspector finds each module in your addons (`✓`), in another version of an addon (`≠`, the
size differs) or nowhere (`✗`), and lists the files to load, in order. **Search nearby folders** looks
through the folders that contain your mod folders for other versions that have the missing modules (often
an older release of a mod sitting next to the new one). **Use these addons** takes the list to the
Import preview; **Restore its launch** does the same with the recorded launch, when there is one.
The engine also refuses a save with weapons, monsters or items it doesn't know, so addons without ACS that
define some of the save's objects are listed too. Others (sounds, textures, most HUDs) don't matter.

**Play this save** (or `R` in the list) does it in one step: it makes the save's setup the current one and starts
the game right in the save. That setup is its recorded launch, else your current one if the save loads with
it, else just the files the save needs; `Ctrl+Z` brings back the one you had. The button is there when everything
the save needs was found; `R` opens the inspector when something is missing. New saves go to the same folder as the played one. It works in UZDoom and in
GZDoom 4.11 or newer; older versions expect `-loadgame` in another form.

![Save inspector: the save's ACS modules, where each one is, and the files to load](screenshots/savegame.png)

## Launch warning

When you press `R` and your newest save wouldn't load with the enabled addons, the loader says what differs
(an addon that isn't enabled, another version of it, a file that is gone, another load order) before it
launches. **Launch anyway** goes on; it won't ask again for the same addons until you save again. **Play the save**
switches to the addons the save was made with and starts the game in it, like `R` on the Saves tab; `Ctrl+Z` brings yours back.
**Inspect save** opens the save inspector. Saves of another IWAD than the one in Launch Options don't count.

![Launch warning: the last save and the addons that differ](screenshots/launch-warning.png)

## Keys

| Where           | Keys                                                                                     |
| --------------- | ---------------------------------------------------------------------------------------- |
| Everywhere      | `1`-`5` or `Tab` / `Shift+Tab` switch tab · `R` launch · `Shift+R` repeat the last launch · `Ctrl+Z` undo · `T` stop · `E` launch options · `O` profiles · `N` save as new profile · `I` import · `,` app settings · `L` launch history · `M` menu · `H` help · `Q` quit |
| Addons          | `↑↓` move · `Space` toggle · `Enter` toggle / expand · `V` details pane · `Shift+V` scroll in it · `W`/`S` reorder · `/` filter · `F` load order view · `A`/`D` all / none · `Del` remove (asks for a whole mod folder) · `P` add path |
| Mod Folders     | `P` add folder · `R` rescan · `Space` check · `Del` remove checked / current (asks first) |
| History, Saves  | `↑↓` `PgUp/PgDn` `Home/End` select · `/` filter · `Enter` or double-click restore the launch / inspect the save · Saves: `R` play the selected save |
| Console         | `↑↓` `PgUp/PgDn` scroll · `G` bottom (autoscroll) · `A` toggle autoscroll                  |

`H` shows the full list.

**Mouse:** click tabs, rows, menu items, buttons and any `[X]` key hint in the footer or a popup title.
Scrollbars can be clicked or dragged, and the wheel gets faster when you turn it fast. Click a checkbox to toggle it and a folder's arrow to
expand or collapse it; double-clicking the name does the same. Double-click a profile to load it.
Drag a folder past other folders, or an addon to any place in the list, to change the load order; a line shows where
it will land. `Esc` cancels, `Ctrl+Z` undoes. Clicking outside the menu or help closes it.
An addon dropped outside its folder gets a folder row of its own there, because the list always shows the load order:
the same folder can be listed more than once. The file itself is never moved, and dragging the addon back next to its
folder joins them again.

**Clashes:** an enabled addon is marked with `!` when another one replaces its maps (the later in the list
wins) or is another version of the same mod, judged by the file names. `V` lists every clash.

**App settings:** `,` (or `M` → *App Settings…*) changes how the loader itself behaves:

- *Folder names:* without the path all your folders share, the full path, or just the last folder.
- *After starting the game:* show the Console, stay on the tab, or quit the loader (the game keeps running; the
  history then can't record how it ended). It stays open when the
  game ends at once, when the launch message has a warning, and when the launch replaced your setup, so that you can undo that.
- *Check my last save before playing:* the [launch warning](#launch-warning).
- *Look for new addons at startup:* turn it off if your drives are slow; *Rescan Mod Folders* looks for them any time.
- *Suggest paths while typing*, and *Mouse:* off leaves it to the terminal, to select and copy text.
- *Faster scrolling:* off makes every step of the wheel scroll the same distance.

They belong to the app, not to profiles; what the game is started with is in Launch Options.

**Starting over:** `M` → *Clear Config…* removes all addons and mod folders (launch options and profiles
are kept), or resets everything. The current config is backed up to `config.json.before-clear-<time>`
first. To drop just one oversized folder, select it in the Mod Folders tab and press `Del`.

## Flatpak and Snap installs

Engines installed as a Flatpak (e.g. `org.zdoom.UZDoom`, user or system install) or a Snap are detected
alongside the ones in `PATH`. *Auto* picks by engine (UZDoom, GZDoom, VKDoom, LZDoom), preferring a native
install, then a Flatpak, then a Snap.

**Flatpak needs no folder permissions.** The loader starts it as
`flatpak run --file-forwarding org.zdoom.UZDoom … -file @@ <addons> @@`, so Flatpak hands each addon and
the IWAD to the sandbox through the document portal; files it can already read keep their path. This
needs `xdg-desktop-portal` (installed on most desktops). Without it, the files are passed as they are and
the launch message tells you which folders to grant, e.g.
`flatpak override --user --filesystem=/path/to/mods:ro org.zdoom.UZDoom`. Files used by your own *Post
args* aren't forwarded.

**Snap** can only read files in your home folder (not in hidden folders such as `~/.local`) and, once
connected, removable media. The launch message names files it can't reach and, for USB drives, the fix:
`sudo snap connect gzdoom:removable-media`.

To pick one by hand: `--exec flatpak:org.zdoom.UZDoom` or *Custom* in Launch Options. A path or name in
`PATH` works too.

## Windows

Support for Windows is experimental. Use it in Windows Terminal; the old console window has fewer characters and colors.

- **Engine**: found in the folder of `uzdoom-loader.exe`, in `PATH`, and in a folder named after the engine (`UZDoom`,
  `GZDoom`, …) next to the loader, in Program Files or in `%LOCALAPPDATA%\Programs`. For any other place, press `E`, go
  to *Custom* and type the path.
- **IWADs**: found next to the engine, in `Documents\My Games\<engine>`, in Steam's Doom games and in your mod folders.
- **Saves**: found in `Saved Games\<engine>`, or in the `Save` folder of a portable engine.
- **Pre and post args**: put `"..."` around anything with a space (`-savedir "D:\My Saves"`). A backslash is just a
  backslash. In a command, `""` inside quotes stands for one quote.
- **Import** reads commands and `.bat` files: `cd /d`, `start`, `%~dp0`, `%VARIABLES%` and `^` line ends are understood.
- **Shortcut for a profile**: make a shortcut to `uzdoom-loader.exe` and add `--profile coop --launch` to its target.

## Command line

```bash
uzdoom-loader [FILES...] [--folder DIR]...   # add addon files (enabled) / folders, then open the TUI
uzdoom-loader --profile coop                 # open the TUI with a profile applied
uzdoom-loader --profile coop --launch        # start the game directly, no TUI
uzdoom-loader --profile coop --launch --fake-launch   # just print the command it would run
uzdoom-loader --exec gzdoom                  # use gzdoom for this run (name in PATH or a full path)
uzdoom-loader --exec flatpak:org.zdoom.UZDoom   # use a Flatpak app for this run
uzdoom-loader --import ~/bin/play.sh         # import a setup from a launch command, script or game log
uzdoom-loader -c other.json                  # use another config file
uzdoom-loader | cat                          # not a terminal: print the load order and exit
```

### Desktop shortcut for a profile

`~/.local/share/applications/doom-coop.desktop`:

```ini
[Desktop Entry]
Type=Application
Name=Doom (coop mods)
Exec=uzdoom-loader --profile coop --launch
Icon=applications-games
Categories=Game;
```

## Files

| What                 | Where                                                     |
| -------------------- | --------------------------------------------------------- |
| Config               | `~/.config/uzdoom-loader/config.json` (`$XDG_CONFIG_HOME`) |
| Last game's output   | `~/.local/state/uzdoom-loader/game.log` (`$XDG_STATE_HOME`) |
| Launch history       | `~/.local/state/uzdoom-loader/launches.json` (last 300 launches) |
| Debug log            | `uzdoom-loader.log` next to the binary, with `--logging` or `--debug` |

On Windows the config is in `%APPDATA%\uzdoom-loader` and the other two in `%LOCALAPPDATA%\uzdoom-loader`.

An older `./uzdoom-loader.json` in the current directory is copied to the new location on first run.
A config that can't be read or parsed is backed up to `config.json.invalid-<time>` before starting empty.
If even the backup fails (e.g. the file is unreadable), the loader starts empty and does not save over
the file for that session.

IWADs are looked up in `$DOOMWADDIR`, `$DOOMWADPATH`, `~/.config/uzdoom`, `~/.config/gzdoom`,
`~/.local/share/games/doom`, `/usr/share/games/doom` and your mod folders.
