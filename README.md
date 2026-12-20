# uzdoom-loader

A terminal UI for managing Doom addons (WAD/PK3) and launching **UZDoom** or **GZDoom** with them.

- Keep your mod folders as **scan paths**; every WAD/PK3 inside them shows up in a tree, grouped by folder.
- Tick the addons you want, set their **load order**, pick an **IWAD**, skill and starting map.
- Save setups as **profiles** and launch them from the TUI or straight from a desktop shortcut.
- The game's output is shown in a **Console** tab; errors open a scrollable popup.

![Addons tab: mod folders as a tree in load order, with enabled addons ticked](docs/screenshots/addons.png)

Linux only. Needs a GZDoom-family engine: `uzdoom`, `gzdoom`, `vkdoom` or `lzdoom` in `PATH`
(or any executable chosen in Launch Options or with `--exec`).

## Screenshots

| Launch Options | Profiles | Console |
| :---: | :---: | :---: |
| [![Launch Options popup: executable, IWAD, skill, warp, pre/post args](docs/screenshots/launch-options.png)](docs/screenshots/launch-options.png) | [![Profiles popup listing saved setups](docs/screenshots/profiles.png)](docs/screenshots/profiles.png) | [![Console tab showing the game's output](docs/screenshots/console.png)](docs/screenshots/console.png) |
| Engine, IWAD, skill, warp and wrapper commands | Named setups: load order, addons, options | The game's output, live |

## Install

Needs a Rust toolchain ([rustup](https://rustup.rs)).

```bash
cargo install --path .          # installs ~/.cargo/bin/uzdoom-loader
# or
cargo build --release           # binary in target/release/uzdoom-loader
```

## First run

```bash
uzdoom-loader --folder ~/games/doom/mods    # register a mod folder (scanned recursively) and open the TUI
uzdoom-loader                               # later: just open the TUI
```

You can also add folders or single files from inside the TUI with `P`.

1. Tick addons with `Space`, reorder with `W` / `S` (on a folder header this moves the whole group).
2. Press `E` for **Launch Options**: pick the executable (UZDoom, GZDoom, … or Auto), the IWAD and the
   skill with `←` / `→`, set a warp, add wrapper commands such as `prime-run` or `gamemoderun` in
   *Pre args*. These are saved, and profiles remember them too.
3. Press `R` to launch. Output appears in the Console tab; `T` stops the game.
4. Press `O` for **Profiles**, then `N` to save this setup under a name.

## Keys

| Where           | Keys                                                                                     |
| --------------- | ---------------------------------------------------------------------------------------- |
| Everywhere      | `Tab` switch tab · `R` launch · `T` stop · `E` launch options · `O` profiles · `M` menu · `H` help · `Q` quit |
| Addons          | `↑↓` move · `Space` toggle · `Enter` toggle / expand · `W`/`S` reorder · `/` filter · `A`/`D` all / none · `Del` remove · `P` add path |
| Scan Paths      | `P` add folder · `R` rescan · `Space` check · `Del` remove checked / current             |
| Console         | `↑↓` `PgUp/PgDn` scroll · `G` bottom (autoscroll) · `A` toggle autoscroll                  |

`H` shows the full list.

**Mouse:** click tabs, rows, menu items, buttons and any `[X]` key hint in the footer or a popup title.
Scrollbars can be clicked or dragged. Double-click toggles an addon, a scan path checkbox, or loads a
profile. Clicking outside the menu or help closes it.

**Starting over:** `M` → *Clear Config…* removes all addons and scan paths (launch options and profiles
are kept), or resets everything. The current config is backed up to `config.json.before-clear-<time>`
first. To drop just one oversized folder, select it in the Scan Paths tab and press `Del`.

## Command line

```bash
uzdoom-loader [FILES...] [--folder DIR]...   # add .wad/.pk3 files (enabled) / folders, then open the TUI
uzdoom-loader --profile coop                 # open the TUI with a profile applied
uzdoom-loader --profile coop --launch        # start the game directly, no TUI
uzdoom-loader --profile coop --launch --fake-launch   # just print the command it would run
uzdoom-loader --exec gzdoom                  # use gzdoom for this run (name in PATH or a full path)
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
| Debug log            | `uzdoom-loader.log` next to the binary, with `--logging` or `--debug` |

An older `./uzdoom-loader.json` in the current directory is copied to the new location on first run.
A config that can't be read or parsed is backed up to `config.json.invalid-<time>` before starting empty.
If even the backup fails (e.g. the file is unreadable), the loader starts empty and does not save over
the file for that session.

IWADs are looked up in `$DOOMWADDIR`, `$DOOMWADPATH`, `~/.config/uzdoom`, `~/.config/gzdoom`,
`~/.local/share/games/doom`, `/usr/share/games/doom` and your scan paths.

## Development

See [AGENTS.md](AGENTS.md) for the architecture, data model and conventions, and [CHANGELOG.md](CHANGELOG.md)
for changes. Run `./scripts/check.sh` (clippy + tests) before committing.

The screenshots are drawn from the real UI with demo data: `./scripts/screenshots.sh` regenerates
`docs/screenshots/` (needs `rsvg-convert` and the DejaVu Sans Mono font).
