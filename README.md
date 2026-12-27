<p align="center">
  <img src="docs/art/logo.gif" alt="uzdoom-loader: UZDOOM LOADER in burning metal letters between two torches" width="820">
</p>

A terminal UI for managing Doom addons (WAD/PK3) and launching **UZDoom** or **GZDoom** with them.

- Add your **mod folders**; every WAD, PK3, PK7, mod ZIP and DeHackEd patch inside them shows up in a tree, grouped by folder.
- Tick the addons you want, set their **load order**, pick an **IWAD**, skill and starting map.
- Save setups as **profiles** and launch them from the TUI or straight from a desktop shortcut.
- The game's output is shown in a **Console** tab; errors open a scrollable popup.

<p align="center">
  <img src="docs/art/demo.gif" alt="Ticking two addons, dragging a folder up the load order, folding another one, opening the help and launching the game" width="820">
</p>

For Linux and, experimentally, Windows. Needs a GZDoom-family engine: UZDoom, GZDoom, VKDoom or LZDoom, installed
natively, as a **Flatpak** or as a **Snap** (or any executable you choose in Launch Options or with `--exec`).

## Install

Download the archive for your system from the [Releases page](https://github.com/mich-w/uzdoom-loader/releases), unpack
it and run `uzdoom-loader`. The Linux build runs on any 64-bit distribution.

The **Windows** build is new and experimental. Put `uzdoom-loader.exe` into the folder with `uzdoom.exe` or `gzdoom.exe`,
and it finds the game by itself. It isn't signed, so Windows may ask before it runs it the first time.

Or build it yourself with Rust 1.88 or newer ([rustup](https://rustup.rs)):

```bash
cargo install --path .          # installs ~/.cargo/bin/uzdoom-loader
# or
cargo build --release           # binary in target/release/uzdoom-loader
```

On Arch and Manjaro, as a package that `pacman` manages (builds the last commit of the checkout):

```bash
cd packaging && makepkg -si
```

## First run

```bash
uzdoom-loader --folder ~/games/doom/mods    # register a mod folder (scanned recursively) and open the TUI
uzdoom-loader                               # later: just open the TUI
```

Tick addons, drag them into order and press `R` to play. You can also start without a folder: the app then shows the
steps to a first launch.

## Main keys

| Key | | Key | |
| :---: | --- | :---: | --- |
| `Space` | tick an addon, or a whole folder | `R` | play |
| `W` / `S` | move it up or down | `Shift+R` | repeat the last launch |
| `P` | add a folder or file | `E` | launch options: engine, IWAD, skill, warp |
| `/` | filter by name | `O` | profiles |
| `V` | details of an addon | `1` - `5` | switch tabs: addons, mod folders, launch history, saves, console |
| `Ctrl+Z` | undo | `H` | help with all keys |

The mouse works too: click checkboxes, folder arrows, tabs and `[X]` hints, and drag to reorder.

## Screenshots

| Launch Options | Profiles | Console |
| :---: | :---: | :---: |
| [![Launch Options popup: executable, IWAD, skill, warp, pre/post args](docs/screenshots/launch-options.png)](docs/screenshots/launch-options.png) | [![Profiles popup listing saved setups](docs/screenshots/profiles.png)](docs/screenshots/profiles.png) | [![Console tab showing the game's output](docs/screenshots/console.png)](docs/screenshots/console.png) |
| Engine, IWAD, skill, warp and wrapper commands | Named setups: load order, addons, options | The game's output, live |

| Details | Import | Savegame |
| :---: | :---: | :---: |
| [![Details pane with the maps and scripts of an addon](docs/screenshots/details.png)](docs/screenshots/details.png) | [![Import preview with the addons in load order](docs/screenshots/import.png)](docs/screenshots/import.png) | [![Save inspector: the modules a save needs and the files to load](docs/screenshots/savegame.png)](docs/screenshots/savegame.png) |
| What is inside an addon, and what it clashes with | A setup from a launch command, script or game log | Which addons an old save needs |

## More

- [Manual](docs/MANUAL.md): every feature, key, option and file in detail
- [Flatpak and Snap installs](docs/MANUAL.md#flatpak-and-snap-installs)
- [Command line](docs/MANUAL.md#command-line) and [desktop shortcut for a profile](docs/MANUAL.md#desktop-shortcut-for-a-profile)
- [Changelog](CHANGELOG.md)

## Development

See [AGENTS.md](AGENTS.md) for the architecture, data model and conventions. Run `./scripts/check.sh` (clippy + tests)
before committing. `./scripts/screenshots.sh` redraws the screenshots and the demo from the real UI, and
`./scripts/readme_art.py` the logo.

## License and credits

uzdoom-loader is free software under the [MIT license](LICENSE).

The torches in the logo come from [Freedoom](https://freedoom.github.io), under its [BSD licence](docs/art/CREDITS.md).
This is a fan-made tool, not affiliated with id Software or the UZDoom and GZDoom projects. DOOM is a trademark of
id Software LLC.
