# Setup and usage

[Project overview](../../README.md) ·
[Controls](../controls/README.md) ·
[Implementation](../implementation/README.md) ·
[Examples](../examples/README.md)

Run terminal commands below from the project root unless stated otherwise.

## FlipCTL app (Linux ARM64)

FlipCTL runs the emulator as an SDL2 Wayland client on a 256×144 output; it
captures frames and forwards keys to the app. It requires the device's SDL2
runtime (`libsdl2-2.0-0`), a compatible ARM64 libretro core and user-provided
BIOS and game files. It does not write directly to SPI or emulate the MCU.

On an Apple Silicon Mac with Docker, internet access, `curl` and `shasum`:

```sh
./build-flipctl-app.sh
```

The script builds and tests in Debian ARM64, verifies pinned AppImage tooling
and writes `build/ps1-aarch64.fap.AppImage`. It never packages the core, BIOS
or games. Install that file as `~/Apps/Games/ps1-aarch64.fap.AppImage` in
FlipCTL. Provide your own files separately:

```text
~/PS1/
  cores/pcsx_rearmed_libretro.so
  system/scph5501.bin
  roms/MediEvil/MediEvil.cue
  roms/MediEvil/MediEvil (Track 1).bin
  roms/MediEvil/MediEvil (Track 2).bin
  saves/
```

Preserve all filenames referenced by the cue sheet. The
[Libretro ARM64 buildbot](https://buildbot.libretro.com/nightly/linux/aarch64/latest/)
provides a PCSX-ReARMed core; verify compatibility and its license separately.
Choose **Apps → Games → PlayStation 1**. The C++ app currently starts the
MediEvil cue above by default. The separate experimental Rust preview has a
Games screen that discovers `.cue`, `.chd`, `.pbp` and `.iso` files under its
configured ROM directory; the selected core must support the chosen image
format.

`PS1_DATA_DIR`, `PS1_CORE`, `PS1_SYSTEM_DIR`, `PS1_SAVE_DIR` and `PS1_ROM`
can override the default paths. `AppRun` also accepts a ROM path as its first
argument. Missing core, BIOS directory or game is reported in the app's log.
Do not distribute BIOS or game files with the bundle.

Audio is enabled by default and requires an available audio output. In a
headless environment without one, create an empty `~/PS1/no-audio` file to
pass `--no-audio`; remove it and restart the app to enable audio again. A
Docker preview needs an audio bridge to play sound on the host. Audio on
physical hardware has not been verified.

Back cleanly exits and writes saves; App Switcher backgrounds the app. The
backend still cannot save if the core blocks or the app is forcibly terminated.
See the [FlipCTL controls](../controls/README.md#flipctl).

<details>
<summary>Desktop simulator setup (macOS / Linux)</summary>

## 1. Install build dependencies

You need a C++20 compiler, CMake 3.16+ and SDL2 development files.

### macOS

Install Apple's command-line developer tools if they are not already installed:

```sh
xcode-select --install
```

With [Homebrew](https://brew.sh/) installed:

```sh
brew install cmake sdl2
```

### Linux (Debian / Ubuntu)

```sh
sudo apt update
sudo apt install build-essential cmake libsdl2-dev
```

Other distributions need their equivalent compiler, CMake and SDL2 development
packages.

## 2. Install RetroArch and the PlayStation core

RetroArch is a convenient way to obtain a libretro core; it is **not required
to remain running**, and this project does not launch it. You can also provide
a separately built compatible core directly.

1. Download the desktop version of [RetroArch](https://www.retroarch.com/platforms.html)
   for your OS and CPU architecture. On macOS, install the app in Applications;
   on Linux, follow the instructions for your chosen distribution/package.
2. Open RetroArch.
3. Go to **Main Menu > Online Updater > Core Downloader**.
4. Download **Sony - PlayStation (PCSX ReARMed)**.
5. Open **Settings > Directory > Cores** and note the actual core directory.
6. Locate `pcsx_rearmed_libretro.dylib` on macOS or
   `pcsx_rearmed_libretro.so` on Linux. Use this file for `--core`.

The usual macOS path is:

```text
~/Library/Application Support/RetroArch/cores/pcsx_rearmed_libretro.dylib
```

Linux paths depend on how RetroArch was installed; use the directory displayed
in its settings rather than assuming a fixed path. Sandboxed packages may store
cores inside their own application data directories.

If Core Downloader is missing, check **Settings > User Interface > Menu Item
Visibility > Show Core Downloader**. Some packaged builds require cores to be
installed through their package manager or manually instead. See the official
[core installation guide](https://docs.libretro.com/guides/download-cores/).
The [Libretro buildbot](https://buildbot.libretro.com/nightly/) also provides
core archives: choose your OS and architecture, then extract the core library.

**Architecture must match:** use an ARM64 core with a native Apple Silicon
build, an x86_64 core with an Intel build, and the matching architecture on Linux.
Choose a software-rendering core; hardware-rendered libretro contexts are not
implemented. SwanStation is another intended target, but compatibility with
this minimal frontend has not been verified.

## 3. Prepare BIOS and game files

The project does not distribute BIOS files or games. Use BIOS dumps from your
own PlayStation and legally obtained game images.

```sh
mkdir -p system saves roms/Game
```

Copy the BIOS files required by your core into `system/`. For example,
`scph5501.bin` is a supported US BIOS for PCSX-ReARMed. Consult the official
[PCSX-ReARMed BIOS documentation](https://docs.libretro.com/library/pcsx_rearmed/#bios)
for supported filenames and checksums. Its HLE BIOS fallback can have
compatibility problems; a valid BIOS dump is recommended.

Copy the game image into `roms/Game/`. A possible layout is:

```text
system/
  scph5501.bin
roms/
  Game/
    Game.cue
    Game.bin
saves/
```

This is only an example: multi-track images may contain multiple `.bin` files.
Preserve every file referenced by the `.cue` and their relative filenames.
Pass the `.cue`, not a single track's `.bin`, for a cue-sheet game.
`.chd` and `.pbp` can also be passed when supported by the chosen core.

`--system-dir` controls the BIOS directory for this frontend. Changing
RetroArch's system directory does not change this project's directory.

## 4. Build and test

The same commands apply to macOS and Linux:

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
ctest --test-dir build --output-on-failure
```

The executable is `build/flipperone-ps1-emulator`. SDL2 is required at configure
time.

## 5. Run the simulator

### macOS

```sh
./build/flipperone-ps1-emulator \
  --core "$HOME/Library/Application Support/RetroArch/cores/pcsx_rearmed_libretro.dylib" \
  --rom "./roms/Game/Game.cue" \
  --backend sim \
  --system-dir ./system \
  --save-dir ./saves
```

### Linux

Replace the example core path with the one shown by RetroArch:

```sh
./build/flipperone-ps1-emulator \
  --core "/absolute/path/to/pcsx_rearmed_libretro.so" \
  --rom "./roms/Game/Game.cue" \
  --backend sim \
  --system-dir ./system \
  --save-dir ./saves
```

Quote paths containing spaces. A shell line-continuation `\` must be the **last
character on the line**, with no trailing spaces. Relative paths are resolved
from the terminal's current working directory. System and save directories are
created if missing.

The simulator starts with a 1024×576 game image at 4× scale. Use the menu bar
above it to switch between 4× and 1×, change the palette, edit display settings
or exit. The bar adds 72 window pixels at 4×, or 18 at 1×. The desktop's display
scaling may affect physical size. See the [controls guide](../controls/README.md).

```sh
./build/flipperone-ps1-emulator --help
```

</details>

## Controls

See the [FlipCTL button mapping](../controls/README.md#flipctl). The same
guide also documents desktop simulator controls.

## Image tuning

Display settings are loaded at startup from a user-specific `display.conf`:

| Platform | Default location |
| --- | --- |
| FlipCTL / Linux | `$XDG_CONFIG_HOME/flipperone-ps1-emulator/display.conf`, if `XDG_CONFIG_HOME` is an absolute path; otherwise `~/.config/flipperone-ps1-emulator/display.conf` |
| macOS simulator | `~/Library/Application Support/flipperone-ps1-emulator/display.conf` |

If the file does not exist, the application creates it and its parent directories
with these defaults:

```ini
# Display pipeline settings. CLI options override these values.
gamma = 0.85
contrast = 1.08
brightness = 0.025
sharpen = 0.35
```

Edit the file and restart the emulator to apply manual file changes. In the
desktop simulator, you can instead open `DISPLAY`, adjust the values and press `SAVE` to
apply them during the current run and write them to this file. Saving through
the dialog rewrites the file, including comments, with the current effective
settings (including any CLI overrides). `CANCEL` discards dialog changes.
Blank lines, whitespace
and `#` comments (including inline comments) are supported. Omitted keys use
defaults; duplicate or unknown keys and invalid numbers produce an error with
the file path and line number. Loading a file does not rewrite it, including on
validation failure.

When invoking the executable directly, use `--display-config` followed by a
path to choose another location (it is also created if missing). The FlipCTL
`AppRun` launcher does not accept this option. The actual path and effective
values are printed at startup.

Priority is **built-in defaults < config file < CLI overrides**, regardless of
argument order. The file itself must be valid even when a CLI override is supplied.
CLI overrides affect only the current run and are not saved to the file.
`--deadzone` remains a CLI-only input option, not a display setting.

| Option | Default | Meaning |
| --- | --- | --- |
| `--gamma` | `0.85` | Positive; values below 1 lift shadows |
| `--contrast` | `1.08` | Nonnegative contrast multiplier |
| `--brightness` | `0.025` | Additive normalized brightness |
| `--sharpen` | `0.35` | Nonnegative unsharp-mask strength |
| `--deadzone` | `0.2` | Simulator touch deadzone in `[0,1)`; FlipCTL touch is not mapped |

For example, append these options when invoking the executable directly
(the FlipCTL `AppRun` launcher does not accept these options):

```sh
--gamma 0.8 --contrast 1.1 --brightness 0.03 --sharpen 0.4
```

The source frame is stretched to 16:9 without aspect-ratio correction or
cropping. See the [display pipeline](../implementation/README.md#display-pipeline)
for processing details.

## Saves and exit

FlipCTL's Back button requests a clean exit. In the desktop simulator, Escape
or closing the window also requests one; Ctrl-C/SIGINT, SIGTERM and a
core-requested shutdown apply to either backend. When the core returns control,
the host writes supported
save RAM to `<ROM-stem>.srm` and save state to `<ROM-stem>.state`. Both are
restored automatically on the next launch. Some PS1 cores also manage their own
memory-card files in the save directory.

When invoking the executable directly, `--no-restore` starts a game from scratch
instead of continuing from the last save; it is not an `AppRun` argument. The
existing `.state` and `.srm` files are
then ignored at startup — but a clean exit still **overwrites** them with the
new session. Back up the old files first, or use a different `--save-dir`, if
you want to keep the previous progress. Memory-card files managed directly by
the core are unaffected by this flag.

Use separate `--save-dir` directories for different cores or games with the same
ROM stem. Save files may be incompatible across core versions. Back up or move
incompatible files before switching versions; restoration failures stop startup
rather than overwrite them. Forced termination or a crash cannot trigger
clean-exit saves.

## Troubleshooting

- **Cannot load core:** verify the path, `.dylib`/`.so` extension and CPU
  architecture. This frontend loads a library, not the RetroArch application.
- **Core rejected game:** check the image format, every `.cue` reference and
  the core's BIOS requirements.
- **BIOS not found:** check `--system-dir` and the core's exact BIOS filenames.
- **Display config error:** correct the reported file/line or select a different
  `--display-config` path. An unreadable/invalid config is not silently ignored.
- **Save restoration error:** back up and move the incompatible `.state` or
  `.srm`, or select a fresh save directory. When invoking the executable
  directly, `--no-restore` skips restoration but a clean exit still overwrites
  the old files.
- **Audio submitted before configuration:** rebuild the current source. The
  host now buffers initialization audio until the core supplies its sample rate.
- **Shutdown stalls:** the host cannot complete a clean exit while a core call
  does not return. A real-core headless check encountered this; full gameplay
  and shutdown compatibility still require validation.
- **`--backend flipper` fails:** the direct hardware backend has been removed;
  use `--backend flipctl` for FlipCTL or `--backend sim` for the desktop simulator.
- **FlipCTL app exits immediately:** inspect FlipCTL's log, verify the ARM64
  core and all paths, and check whether an audio device is available. If no
  audio output is available, use `~/PS1/no-audio` as described above.

For source changes and tests, continue with the
[implementation guide](../implementation/README.md).
