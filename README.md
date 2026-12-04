# Flipper One PS1 emulator

A C++20 libretro frontend with a 256×144, 64-level grayscale display pipeline
and an SDL2 desktop simulator. The emulator core, PS1 BIOS and games are **not**
included. The intended target is MediEvil with PCSX-ReARMed or SwanStation, but
compatibility and performance with either core and the eventual Flipper One
hardware have not yet been established.

The libretro host and DSP do not use a windowing system. The simulator uses
SDL2 video and audio. The Flipper backend is a nonfunctional scaffold: selecting
it reports an error immediately. It does not currently drive a display, audio
device, or input device. The executable currently links SDL2 even when the
Flipper backend is selected.

## Requirements

- macOS or Linux, a C++20 compiler, CMake 3.16+, and SDL2 development files.
- A compatible software-rendering libretro core built for the host CPU and OS.
  macOS uses a `.dylib`, Linux uses a `.so`.
- A legally obtained game image supported by that core, e.g. `.cue` (with its
  referenced `.bin` files), `.chd`, or `.pbp`. Support varies by core.
- Any BIOS files required by your chosen core, obtained from your own hardware.
  Consult the core documentation for file names, region, and BIOS requirements.

## Build

### macOS

```sh
brew install cmake sdl2
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
ctest --test-dir build --output-on-failure
```

### Linux (Debian / Ubuntu)

```sh
sudo apt update
sudo apt install build-essential cmake libsdl2-dev
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
ctest --test-dir build --output-on-failure
```

Other distributions need their equivalent C++ compiler, CMake, and SDL2
development packages. SDL2 is required at configure time.

## Run the simulator

Place the core's BIOS files in `system/`, or specify a different directory.
For example:

```sh
./build/flipperone-ps1-emulator \
  --core ~/Library/Application\ Support/RetroArch/cores/pcsx_rearmed_libretro.dylib \
  --rom "/absolute/path/to/MediEvil.cue" \
  --backend sim \
  --system-dir ./system \
  --save-dir ./saves
```

On Linux, use the path to the core's `.so` instead. Paths are examples, not
downloads. Run `./build/flipperone-ps1-emulator --help` for all options. Relative
system and save paths are relative to the working directory; the directories
are created if missing. The core is dynamically loaded; its CPU architecture
must match the executable. Errors are printed to standard error.

The simulator opens a 1024×576 window with nearest-neighbor scaling and starts
with the amber LCD palette. F1 switches between amber and monochrome. Escape,
closing the window, SIGINT (Ctrl-C), SIGTERM, or a core-requested shutdown
exits cleanly and saves supported state and SRAM.

### Controls

| Simulator input | PS1 / virtual control |
| --- | --- |
| Arrow keys | D-pad |
| Z / X | Cross / Circle |
| A / S | Square / Triangle |
| Q / W | L1 / R1 (camera) |
| 1 / 2 | L2 / R2 |
| Enter / Backspace | Start / Select |
| Hold left mouse button and drag, or click and drag on a trackpad | Relative virtual touchpad; mapped to an 8-way D-pad and left analog stick |
| F1 | Toggle palette |
| Escape | Exit and save |

Dragging accumulates a virtual stick offset; releasing the mouse button or
losing window focus centers it. Keyboard D-pad and touch directions combine.
The host exposes digital and analog input queries; the controller type and
whether analog input is used depend on the core/game. This is a desktop
approximation, not a claim about the final physical button layout.

## Display tuning

The input frame is converted from libretro RGB1555 (the default), RGB565, or
XRGB8888 to luminance, area-resampled to exactly 256×144, gamma-adjusted,
contrast/brightness-adjusted, sharpened with a 3×3 unsharp mask, then ordered
dithered into values 0–63. The full source frame is stretched to 16:9; no
aspect-ratio correction or cropping is applied.

Options are `--gamma` (default `0.85`, positive), `--contrast` (default `1.08`,
nonnegative), `--brightness` (default `0.025`), `--sharpen` (default `0.35`,
nonnegative), and `--deadzone` (default `0.2`, range `[0,1)`). Brightness is
an additive normalized value; gamma below 1 lifts shadows. For example:

```sh
./build/flipperone-ps1-emulator --core /path/to/core.so --rom /path/to/game.chd \
  --backend sim --gamma 0.8 --contrast 1.1 --brightness 0.03 --sharpen 0.4
```

## Save files and core configuration

On clean exit, the host writes `<ROM-stem>.srm` when the core exposes save RAM,
and `<ROM-stem>.state` when it supports serialization. Each file is written to
a temporary file and renamed. Both are restored on the next launch, SRAM first,
then state. A saved state may itself contain and override SRAM. An invalid or
incompatible file causes startup to fail rather than overwrite it. Back up or
move incompatible states before switching core versions. ROMs with the same
stem share these filenames: use separate `--save-dir` directories to avoid
collisions, especially across cores. Save files are not guaranteed compatible
between cores. A crash or forced termination cannot trigger clean-exit saves.
Some PS1 cores manage memory-card files themselves through the save directory.

Audio emitted during core initialization or game loading is buffered until the
core supplies its sample rate, then delivered in order. Startup buffering is
limited to 1 MiB; exceeding it reports an error rather than dropping samples or
guessing a sample rate.

The frontend supplies default values for legacy libretro core options. It does
not yet provide a core-options UI or configuration file, multi-disc switching,
hardware-rendered cores, rewind, fast-forward, or multiplayer. Unsupported
libretro environment requests are declined. A core may have additional
requirements or need features beyond this minimal host.

## Development

- `src/core/`: dynamic loading, libretro callbacks, frame pacing, and persistence.
- `src/dsp/`: software conversion, enhancement, dithering, and transport packing.
- `src/input/`: virtual buttons, touch deadzone, D-pad and analog mapping.
- `src/backend/`: backend interfaces, SDL2 simulator, and hardware scaffold.
- `tests/`: deterministic pipeline/input tests and an integration mock core.

`dsp::pack_6bit` packs pixels in display order, four pixels per three bytes,
most-significant bits first, yielding 27,648 bytes per frame. This is a defined
frontend format, **not** a confirmed RP2350B/FlipCTL protocol.

The hardware scaffold marks the future boundaries for Linux evdev input, ALSA
audio (including any NAU8822 setup), and `send_frame_to_rp2350b`. Implement these
only once the real device interfaces and display packing are known; no hardware
transport or pinout is assumed. The host can run without an SDL window only once
a functioning headless backend is implemented, and removing the SDL link from a
hardware-only build would require a separate build configuration.

The mock-core tests exercise core loading, callbacks, persistence and restore,
but do not substitute for testing actual cores, BIOS files, games, audio devices,
or physical hardware.
