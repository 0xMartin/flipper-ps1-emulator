# Flipper PS1

PlayStation 1 frontend for Flipper OS using FlipCTL and an external libretro
PCSX-ReARMed core. The application is written in Rust; the core is a separate
native library. Games, BIOS and core are not included.

## Source structure

- `src/emulation/` contains the libretro host and the game, input, display, and
  audio runtime.
- `src/games/` contains ROM discovery, launch checks, profiles, and save files.
- `src/ui/` contains the Slint UI, controller illustration, and application
  modules for menus, input, settings, and the game session.
- `src/test_support/` contains shared test fixtures.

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
checks the core, game file and CUE track references before launch. A missing
or unreadable file blocks launch; the check does not validate the library or
disc contents. If no usual BIOS filename and size is detected, a warning
allows starting anyway: PCSX-ReARMed may use its less compatible HLE BIOS.
BIOS detection is approximate and does not verify the BIOS contents or cover
every possible core version. CUE formats that cannot be checked are also
reported as a warning. The game page also opens per-game input, display, and
save settings. Input bindings are
captured by selecting a control and pressing **OK** or **Run**, then pressing
the desired physical key; hold **PTT** with that key to bind the modifier
layer. **Edit** clears the selected binding, or resets display settings to
defaults when on the display page. Display values use left/right; save deletion
requires a second confirmation. Per-game settings and play
history are stored under the hidden `.profiles/` directory inside the save
directory.

The input editor labels PS1 face buttons according to their PCSX-ReARMed
libretro mapping: Cross (B), Square (Y), Circle (A), and Triangle (X). Older
versions mislabeled Square, Circle, and Triangle. Existing profiles keep their
actual bindings, so adjust them in the editor if their intended labels differed.
Select **Test layout** on the game page to see the selected game's current
bindings highlighted on the controller while holding the physical keys.
**Back** returns to the game page. L1/L2 and R1/R2 share their respective
shoulder highlights; the stick highlights represent L3/R3 presses, not analog
movement.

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

If the emulator is running, first press **Back** in the game and wait for the
game page to reappear and progress to save. Then run
`./scripts/redeploy-emulator.sh`. It builds and tests the AppImage, stops the
old container automatically without an Enter prompt, and launches the new
build. If saving fails, do not run the script until the on-screen retry
instructions have been followed. Finally, reload http://localhost:18899/ and
select the game.

The rebuild does not touch the running container or its saves, and restarting
keeps saves in `saves/flipper-ps1/`. If `FLIPPER_CONTAINER` or `FLIPPER_PORT`
was customized, use that container name and port instead. There is no live
reload; repeat this command after each code change. If no emulator container is
running, the script builds and launches one without waiting for confirmation.

## Flipper OS

Install `build/flipper-ps1-aarch64.fap.AppImage` as a FlipCTL app. By default
it uses `~/PS1/cores/pcsx_rearmed_libretro.so`, `~/PS1/roms`, `~/PS1/system`
and `~/PS1/saves`. Set `PS1_DATA_DIR` to change the default `~/PS1` base
directory, or override individual paths using `PS1_CORE`, `PS1_ROMS_DIR`,
`PS1_SYSTEM_DIR` and `PS1_SAVE_DIR`. Place the ARM64 `pcsx_rearmed_libretro.so`
at the reported core path and add ROMs and BIOS files to their respective
directories. In the library, use the
D-pad to select a game and **OK** or **Run** to open its game page. **Continue**
restores SRAM and savestate; **Start New Session** keeps SRAM but skips the old
savestate. **Back** from a game saves and returns to its game page. The
input editor captures a key for the selected PS1 control; hold **PTT** while
pressing a key to assign it to the modifier layer. Assigning an already-used
key and modifier combination clears its previous assignment; the same key can
still be used separately with and without **PTT**. Press **Edit** to clear one
assignment or **View** (Reset) and confirm to restore the default layout for
this game.
Display settings are adjusted with left/right; **Edit** resets them to
defaults. Deleting SRAM and savestate files requires confirmation.

The Docker preview runs FlipCTL in a container, not a full RK3576/RP2350
emulation. Physical hardware support has not yet been verified.
