# PlayStation 1 emulator for Flipper One

A PlayStation 1 emulator frontend targeting the **Flipper One** and its built-in
256×144 monochrome display with 64 grayscale levels (6-bit).

## FlipCTL: build and run

On an Apple Silicon Mac with Docker, internet access, `curl` and `shasum`:

```sh
./build-flipctl-app.sh
```

The script builds and tests the Linux ARM64 app, producing
`build/ps1-aarch64.fap.AppImage`. Install it in FlipCTL and supply a compatible
ARM64 libretro core, your own BIOS and game files separately; none are bundled.
The C++ app launcher defaults to MediEvil; the experimental Rust preview has a
Games screen that discovers supported images under the ROM directory. See the
[FlipCTL setup guide](docs/setup/README.md#flipctl-app-linux-arm64) and
[controls](docs/controls/README.md#flipctl).

The app is an SDL2 Wayland client: FlipCTL handles display transport and
forwards button events. It has been tested with PCSX-ReARMed and MediEvil in an
ARM64 Docker-based Flipper OS preview, **not on physical hardware**.

The shared C++20 libretro frontend handles input, audio, frame pacing and
saves. Its display pipeline converts each frame to 256×144 grayscale with
gamma, contrast, brightness, sharpening and 6-bit ordered dithering.

### Experimental Rust UI

The separate Rust prototype uses official FlipCTL/Slint components and can
display a running game, play audio, and restore and persist saves in an
experimental fullscreen preview. Touchpad input, game selection and display
settings are not implemented. It does not replace the C++ app.
On Apple Silicon with Docker, first run `./build-flipctl-app.sh` to prepare
the AppImage tools, then run:

```sh
./build-rust-ui-prototype.sh
```

This runs the prototype tests and creates
`build/ps1-ui-prototype-aarch64.fap.AppImage`. To browse and play games in a
separate Docker-based FlipCTL instance, provide the F1Emulator directory and
the PS1 data directory containing `cores`, `system`, and `roms`:

```sh
./run-rust-ui-preview.sh /path/to/F1Emulator /path/to/PS1
```

Open `http://localhost:18899/`. In **Games**, use Up/Down and OK to launch a
listed `.cue`, `.chd`, `.pbp` or `.iso` image; actual support depends on the
selected core. Back returns to Games after saving; if saving fails, Back
retries and Esc returns to Games without saving. Saves are kept in
`saves/rust-preview/`, separate from existing C++ saves. The `.srm` and
`.state` files use the C++ host's naming and format; compatibility depends on
the same game and a compatible core version. The original preview on port 8899
is unchanged.

To replace a previously running Rust preview, first use Back to save and exit
the game, then stop the old container and rerun the script:

```sh
docker stop f1-rust-ps1-preview
./run-rust-ui-preview.sh /path/to/F1Emulator /path/to/PS1
```

On macOS, play the container's audio through the speakers in another terminal
(requires `ffplay`):

```sh
/path/to/F1Emulator/run-flipper-audio.sh f1-rust-ps1-preview
```

Audio is not streamed to the browser. Before stopping the container, use Back
and wait for the FlipCTL menu; `docker stop f1-rust-ps1-preview` does not save
an active game. See the [FlipCTL controls](docs/controls/README.md#flipctl).

The browser preview applies an orange display tint; the app sends grayscale
pixels. Physical hardware and extended gameplay are not yet tested. Review
the licenses of FlipCTL/Slint and their dependencies before distributing the
prototype.

On Linux ARM64 the diagnostic can be run directly:

```sh
build/rust-ui/release/flipctl-ps1-ui-prototype --probe-core CORE ROM SYSTEM_DIR SAVE_DIR
```

The directories must already exist. Use a disposable save directory: the
diagnostic does not restore or persist frontend saves, but the core itself may
write files. It is not a playable emulator.

## Documentation

| Guide | Contents |
| --- | --- |
| [Setup and usage](docs/setup/README.md) | FlipCTL AppImage build, core and game setup, installation and troubleshooting |
| [Controls](docs/controls/README.md) | FlipCTL button mapping and desktop simulator controls |
| [Implementation and development](docs/implementation/README.md) | FlipCTL backend, architecture, DSP, audio, persistence and tests |
| [Examples and gallery](docs/examples/README.md) | FlipCTL preview results and desktop simulator screenshots |

## Current status

- FlipCTL preview and app build have been tested on Apple Silicon with Docker.
  Physical-device behavior and extended gameplay still need validation.
- Emulator cores, PS1 BIOS files and games are **not included**. Use legally
  obtained game images and BIOS dumps from your own hardware.

<details>
<summary>Desktop simulator and development</summary>

The SDL2 simulator for macOS/Linux supports 4× or 1× rendering, an optional
amber palette, stereo audio, keyboard and mouse/trackpad input. It is a
development aid, not a physical-device test.

The macOS build, pipeline/input tests, mock-core integration tests and SDL
smoke test pass. A macOS headless real-core check encountered a shutdown stall.
See the [desktop setup](docs/setup/README.md#1-install-build-dependencies) and
[simulator controls](docs/controls/README.md#simulator-macos--linux-sdl2).

</details>
