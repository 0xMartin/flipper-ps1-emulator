# Flipper PS1

PlayStation 1 frontend for Flipper OS using FlipCTL and an external libretro
PCSX-ReARMed core. The application is written in Rust; the core is a separate
native library. Games, BIOS and core are not included.

## Local Docker preview

Requires Docker, curl, zstd and (for audio) FFmpeg/ffplay. First import the
official Flipper OS image with `./scripts/import-os.sh` if the Docker image
`flipper-os-local:latest` does not already exist. This downloads build 2515,
checks its SHA-256, expands a 6 GiB image under `build/`, and uses a privileged
helper container to read its filesystem. It does not boot the OS.
Import can take several minutes; wait for `Imported flipper-os-local:latest`.
If interrupted, rerun the import script: it verifies and reuses a complete
disk image. If verification fails, move that image aside and rerun it.

Place an ARM64 `pcsx_rearmed_libretro.so` in `build/cores/`, BIOS files in
`system/` and games in `roms/`. The library searches recursively for CUE, CHD,
PBP and ISO files. For CUE games include the referenced track files.

Select a game with **OK** or **Run** to open its game page. **Continue** loads
both its SRAM and savestate; **Start New Session** loads SRAM but skips the old
savestate, which is replaced the next time the game is saved. The game page
also opens per-game input, display, and save settings. Input bindings are
captured by selecting a control and pressing **OK** or **Run**, then pressing
the desired physical key; hold **PTT** with that key to bind the modifier
layer. **Edit** clears the selected binding, or resets display settings to
defaults when on the display page. Display values use left/right; save deletion
requires a second confirmation. Per-game settings and play
history are stored under the hidden `.profiles/` directory inside the save
directory.

```sh
./scripts/build.sh         # tests and builds the ARM64 AppImage
./scripts/run-emulator.sh  # starts FlipCTL and opens Flipper PS1
./scripts/audio.sh         # optional: play audio on the host
```

Open http://localhost:18899/. To start FlipCTL without the app, use
`./scripts/run-emulator.sh --ui-only`. `FLIPPER_PORT` and `FLIPPER_CONTAINER`
select a different port and container name. `PS1_CORE`, `PS1_ROMS_DIR`,
`PS1_SYSTEM_DIR` and `PS1_SAVE_DIR` override the default absolute host paths.
Saves default to `saves/flipper-ps1/`. ROMs with a unique filename keep the
existing root-level save names. If multiple ROMs have the same filename stem,
their saves are stored separately under paths mirroring `roms/`; existing
ambiguous root-level saves are left untouched rather than assigned to a game.

Back saves and returns to the selected game's page. Close the game before
stopping the container with `docker stop flipper-ps1`; the launcher will not
replace an existing container. Audio is played by the host, not streamed to
the browser.

### Deploy code changes

The running container uses the AppImage copied into it at startup; editing
source files does not update it. After changing code:

1. Run `./scripts/build.sh` to test and rebuild the AppImage.
2. In the running game, press **Back** and wait for the game page to reappear;
   progress is saved. If saving fails, follow the on-screen retry instructions.
3. Run `docker stop flipper-ps1`, then `./scripts/run-emulator.sh`.
4. Reload http://localhost:18899/ and select the game.

The rebuild does not touch the running container or its saves, and restarting
keeps saves in `saves/flipper-ps1/`. If `FLIPPER_CONTAINER` or `FLIPPER_PORT`
was customized, use that container name and port instead. There is no live
reload; repeat these steps after each code change.

## Flipper OS

Install `build/flipper-ps1-aarch64.fap.AppImage` as a FlipCTL app. By default
it uses `~/PS1/cores/pcsx_rearmed_libretro.so`, `~/PS1/roms`, `~/PS1/system`
and `~/PS1/saves`. Set `PS1_DATA_DIR` to change the default `~/PS1` base
directory, or override individual paths using `PS1_CORE`, `PS1_ROMS_DIR`,
`PS1_SYSTEM_DIR` and `PS1_SAVE_DIR`. To create the required directories from
a terminal, run:

```sh
~/Apps/Games/flipper-ps1.fap.AppImage --init
```

This creates the core directory and the ROM, system and save directories using
the configured paths. It does not download or create the core, BIOS or games.
Place the ARM64 `pcsx_rearmed_libretro.so` at the reported core path and add
ROMs and BIOS files to their respective directories. In the library, use the
D-pad to select a game and **OK** or **Run** to open its game page. **Continue**
restores SRAM and savestate; **Start New Session** keeps SRAM but skips the old
savestate. **Back** from a game saves and returns to its game page. The
input editor captures a key for the selected PS1 control; hold **PTT** while
pressing a key to assign it to the modifier layer, and press **Edit** to clear
an assignment. Display settings are adjusted with left/right; **Edit** resets
them to defaults. Deleting SRAM and savestate files requires confirmation.

The Docker preview runs FlipCTL in a container, not a full RK3576/RP2350
emulation. Physical hardware support has not yet been verified.
