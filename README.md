# Flipper One PS1 emulator

A lightweight C++20 libretro frontend for PlayStation 1 games, with a 256×144,
64-level grayscale display pipeline and an SDL2 simulator for macOS and Linux.
The intended game target is MediEvil.

## Documentation

| Guide | Contents |
| --- | --- |
| [Setup and usage](docs/setup/README.md) | Dependencies, RetroArch installation, PCSX-ReARMed core, BIOS and game setup, building, running and troubleshooting |
| [Controls](docs/controls/README.md) | Simulator keyboard/mouse/trackpad bindings and a reserved section for the future physical Flipper One mapping |
| [Implementation and development](docs/implementation/README.md) | Architecture, libretro callbacks, DSP, input mapping, audio, persistence, tests and hardware integration |
| [Examples and gallery](docs/examples/README.md) | Simulator screenshots and a section for future physical Flipper One tests |

## Current status

- The simulator displays the processed framebuffer at 1024×576 with
  nearest-neighbor scaling, stereo audio, keyboard and mouse/trackpad input.
- The macOS build, pipeline/input tests, mock-core integration tests and SDL
  smoke test pass. PCSX-ReARMed with MediEvil has reached successful loading;
  full gameplay and Linux compatibility still need validation. A headless
  real-core check encountered a shutdown stall.
- The Flipper hardware backend is a **nonfunctional scaffold** awaiting the
  actual input, audio and display APIs. Selecting `--backend flipper` reports
  an error rather than pretending to communicate with hardware.
- Emulator cores, PS1 BIOS files and games are **not included**. Use legally
  obtained game images and BIOS dumps from your own hardware.

Start with the [setup guide](docs/setup/README.md).
