# PlayStation 1 emulator for Flipper One

A PlayStation 1 emulator frontend targeting the **Flipper One** and its built-in
256×144 monochrome display with 64 grayscale levels (6-bit).

This repository contains the source code for:

- **A lightweight C++20 libretro frontend** that dynamically loads a PS1
  emulator core (e.g. PCSX-ReARMed), runs it headlessly without any GUI/X11
  dependency, and handles input mapping, audio, frame pacing and save
  persistence.
- **An image post-processing pipeline** that converts each emulated frame to
  grayscale, downscales it to exactly 256×144 and tunes it for a small
  monochrome display: gamma lift for dark scenes, contrast/brightness boost,
  edge sharpening and 4×4 ordered dithering quantized to 64 levels.
- **An SDL2 desktop simulator** (macOS/Linux) that allows basic emulator
  operation — including the display pipeline simulating the look of the
  Flipper One screen — to be developed and verified on a desktop, without
  physical Flipper One hardware. It renders the 256×144 output at 4× scale
  with a toggleable amber LCD palette, plays audio and maps keyboard and
  mouse/trackpad to the virtual PS1 controller.
- **A FlipCTL Wayland app** that presents processed frames at 256×144 and
  maps FlipCTL's forwarded keys to a PS1 controller.
- **A hardware backend scaffold** prepared for the real Flipper One
  (evdev input, ALSA audio, display transport), to be implemented once the
  device APIs are available.

## Documentation

| Guide | Contents |
| --- | --- |
| [Setup and usage](docs/setup/README.md) | Dependencies, RetroArch installation, PCSX-ReARMed core, BIOS and game setup, building, running and troubleshooting |
| [Controls](docs/controls/README.md) | Simulator keyboard/mouse/trackpad bindings and a reserved section for the future physical Flipper One mapping |
| [Implementation and development](docs/implementation/README.md) | Architecture, libretro callbacks, DSP, input mapping, audio, persistence, tests and hardware integration |
| [Examples and gallery](docs/examples/README.md) | Simulator screenshots and a section for future physical Flipper One tests |

## Current status

- The simulator displays the processed framebuffer at 4× or 1× with
  nearest-neighbor scaling, stereo audio, keyboard and mouse/trackpad input.
- The macOS build, pipeline/input tests, mock-core integration tests and SDL
  smoke test pass. PCSX-ReARMed with MediEvil has reached successful loading;
  extended gameplay still needs validation. A macOS headless
  real-core check encountered a shutdown stall.
- The FlipCTL app has been tested with PCSX-ReARMed and MediEvil in an ARM64
  Docker-based Flipper OS preview. It has not been tested on physical hardware.
  See [FlipCTL setup](docs/setup/README.md#flipctl-app-linux-arm64) and
  [controls](docs/controls/README.md#flipctl).
- The Flipper hardware backend is a **nonfunctional scaffold** awaiting the
  actual input, audio and display APIs. Selecting `--backend flipper` reports
  an error rather than pretending to communicate with hardware.
- Emulator cores, PS1 BIOS files and games are **not included**. Use legally
  obtained game images and BIOS dumps from your own hardware.

Start with the [setup guide](docs/setup/README.md).
