# Installing and using Flipper PS1

## External files

The project does not include PlayStation games, BIOS files, or the emulator
core. Obtain them separately and ensure you have the right to use them.

For a device installation, copy the AppImage into the device's
`~/Apps/Games/` directory. The default data directories are:

```text
~/PS1/cores/pcsx_rearmed_libretro.so
~/PS1/roms/
~/PS1/system/
~/PS1/saves/
```

The core must be an ARM64 build of `pcsx_rearmed_libretro.so`. The game
library scans `roms/` recursively for CUE, CHD, PBP, and ISO files. For CUE
games, include the referenced track files. Put BIOS files in `system/`.

For the Docker preview, the default host locations are the repository's
`build/cores/`, `roms/`, and `system/` directories; preview saves are kept in
`saves/flipper-ps1/`. See [configuration](CONFIGURATION.md) for path
overrides.

> [!TIP]
> Run `./scripts/build.sh --emulator` to build and start the Docker preview.
> The workflow automatically mounts the repository's `roms/` and `system/`
> directories, plus `saves/`, into the emulated Flipper OS. It
> also mounts the configured PS1 core from `build/cores/`; no manual copying
> into the container is needed.

## Selecting and starting a game

Use the D-pad to select a game, then **OK** or **Run** to open its game page.
The launch check verifies that the core, game file, and recognized CUE track
references are available. It does not validate game contents or verify BIOS
authenticity. If a commonly named BIOS with a usual file size is not found,
the app warns that PCSX-ReARMed may use its less-compatible HLE BIOS; BIOS
detection is approximate.

- **Continue** restores both the game's SRAM and its last savestate.
- **Start New Session** loads SRAM but does not restore the savestate. The old
  savestate is replaced the next time the game is saved.
- **Back** saves and returns to the game's page.

If several games share a filename stem, their saves are separated by their
relative ROM paths. Unique game filenames retain the existing root-level save
names. Per-game settings and play history are stored under `.profiles/` in the
save directory.

## Controls and settings

Use the small **Back/Esc** button at the bottom left to return from the game
page to the library, or from input, save, and display settings to the game page.
These menus do not include a separate Back row.

The game page provides per-game input, display, and save settings. Select a
control in the input editor, press **OK** or **Run**, then press the physical
key to bind. Hold **PTT** while pressing a key to bind the modifier layer.
Assigning an already-used key/modifier combination clears its previous
assignment; the same key can be used independently with and without **PTT**.
**Edit** clears the selected binding.

The displayed PS1 face-button labels follow the PCSX-ReARMed libretro mapping:
Cross (B), Square (Y), Circle (A), and Triangle (X). Older versions used
different labels; existing profiles retain their actual key bindings.

Select **Test layout** on the game page to preview the current bindings on the
controller illustration while holding physical keys. **Back** returns to the
game page. L1/L2 and R1/R2 share their shoulder highlights; the stick
highlights represent L3/R3 presses, not analog movement.

Display settings are adjusted with left/right. **Edit** resets display
settings to their defaults. Deleting save files requires a second
confirmation.
