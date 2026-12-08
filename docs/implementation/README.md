# Implementation and development

[Project overview](../../README.md) ·
[Setup and usage](../setup/README.md) ·
[Controls](../controls/README.md) ·
[Examples](../examples/README.md)

## FlipCTL Wayland app

`FlipctlBackend` creates a 256×144 SDL window for FlipCTL's Wayland compositor,
converts the 6-bit processed frame into 8-bit grayscale and receives the
compositor's forwarded key events. A held PTT modifier exposes PS1 shoulder
buttons and Select; focus loss clears all held keys. Back exits through the
normal host lifecycle.

The app manifest and `AppRun` are in `packaging/flipctl/`. ROM selection is
kept outside the backend: the launcher accepts a path and currently defaults
to MediEvil. The FlipCTL and simulator backends share SDL queued audio.
FlipCTL handles screen transport; this backend does not speak to the RP2350.
See [FlipCTL setup](../setup/README.md#flipctl-app-linux-arm64) and
[controls](../controls/README.md#flipctl).

## Architecture

The project is a CMake C++20 executable with a backend-independent emulation,
image-processing and input layer.

```text
libretro core
  ├─ video callback → grayscale / scaling / enhancement / dithering → display backend
  ├─ audio callbacks → startup buffering / PCM submission → audio backend
  └─ input queries ← virtual controller mapper ← input backend
```

| Location | Responsibility |
| --- | --- |
| [main.cpp](../../src/main.cpp) | CLI parsing, backend selection and signal handlers |
| [core/](../../src/core/) | Dynamic loading, minimal libretro ABI, callbacks, pacing and persistence |
| [dsp/](../../src/dsp/) | Display processing, persistent display configuration and packed 6-bit transport buffer |
| [input/](../../src/input/) | Virtual PS1 buttons, touch deadzone and stick/D-pad conversion |
| [backend/](../../src/backend/) | FlipCTL display/audio/input, SDL2 simulator and hardware scaffold |
| [tests/](../../tests/) | Pipeline/input tests, mock core and host integration tests |
| [CMakeLists.txt](../../CMakeLists.txt) | Targets, SDL2 dependency, C++20 and test registration |

The executable target is `flipperone-ps1-emulator`. Compilation uses
`-Wall -Wextra -O2`. The host and DSP do not depend on a GUI or windowing system;
the current executable nevertheless links SDL2 for FlipCTL and the simulator.

## Libretro host

[LibretroHost](../../src/core/libretro_host.h) loads a compatible `.dylib` or
`.so` with `dlopen`/`dlsym`, verifies API version 1 and installs environment,
video, single-sample audio, batch audio, input-poll and input-state callbacks.
The frontend supports one active core and controller port 0.

Content is passed by full path when requested by the core; otherwise it is read
into a buffer retained by the host. The core provides its frame rate and audio
sample rate. The run loop polls backend input, runs one emulated frame and paces
execution with a steady clock.

Supported environment requests include software pixel formats, system/save
directories, logging, legacy core-option defaults and timing updates.
Unsupported requests are declined. The minimal declarations are in
[libretro_abi.h](../../src/core/libretro_abi.h).

Core-option settings made in RetroArch are not imported. This frontend does
not yet have a core-options UI/configuration file, hardware-rendered contexts,
multi-disc switching, rewind, fast-forward or multiplayer.

## Display pipeline

[DisplayPipeline](../../src/dsp/display_pipeline.h) produces
`std::array<uint8_t, 256 * 144>` with values in `0..63`:

1. Decode libretro RGB1555 (default), RGB565 or XRGB8888, respecting row pitch.
2. Convert RGB to weighted luminance.
3. Area/box-resample to exactly 256×144.
4. Apply gamma lift, then contrast and additive brightness.
5. Apply a lightweight 3×3 unsharp mask.
6. Apply 4×4 Bayer ordered dithering and quantize to 64 levels.

Defaults are gamma `0.85`, contrast `1.08`, brightness `0.025` and sharpen
`0.35`. The full image is stretched to 16:9; aspect-ratio correction and cropping
are not currently implemented.

[display_config.cpp](../../src/dsp/display_config.cpp) loads or creates the
user's `display.conf` before a backend is initialized. It uses the macOS
Application Support directory or the Linux XDG config directory, with an
explicit `--display-config` override. The simple `key = number` format requires
no additional library; numbers use the classic locale. Missing keys retain
defaults. Unknown/duplicate keys, malformed values and I/O errors stop startup.
Validation is shared with the pipeline constructor. CLI values take precedence
without rewriting the file. Simulator dialog saves replace the active file
with the current effective settings and apply them to subsequent frames.
See [image tuning](../setup/README.md#image-tuning)
for paths and examples.

`dsp::pack_6bit` packs pixels in display order, four pixels per three bytes,
most-significant bits first. One frame occupies **27,648 bytes**. This is a
frontend-defined format, **not a confirmed RP2350B or FlipCTL protocol**.

## Input mapping

[InputMapper](../../src/input/input_mapper.h) represents D-pad directions,
Cross, Circle, Square, Triangle, L1/R1, L2/R2, Start and Select using libretro
joypad IDs. It also answers left analog-stick queries.

Touch coordinates are normalized, clamped and processed with a configurable
radial deadzone. The remaining range is rescaled into analog movement and
converted to eight directional sectors for digital movement. Discrete buttons
and touch directions combine.

The simulator accumulates relative mouse/trackpad dragging into a virtual
stick position and centers it on release or focus loss. The final physical
touchpad and button layout are not assumed.

## Audio

The core supplies signed 16-bit, interleaved stereo PCM. The SDL2 backend
configures its queued audio device with the core's sample rate.

A core may emit audio during initialization or `retro_load_game`, before the
host can query its timing. The host buffers that startup audio and delivers it
in order once the backend is configured. Buffering is limited to **1 MiB**;
exceeding the limit produces an explicit error instead of dropping samples or
guessing a sample rate. Both single-sample and batch callbacks use this path.

During playback the SDL audio backend bounds audio latency by discarding an
overgrown queue and logging the overrun.

## Persistence and lifecycle

On clean exit, the host serializes supported state and writes exposed save RAM.
Each file is written to a temporary file and renamed. Restoration loads SRAM
first, then state; the state may itself contain and override SRAM.

- `<ROM-stem>.srm`: save RAM, when exposed by the core.
- `<ROM-stem>.state`: serialization, when supported.
- Additional memory-card files may be managed directly by a PS1 core.

With `--no-restore`, startup skips loading `.state` and `.srm`, so the game
starts from scratch; clean-exit persistence still runs and overwrites them.
Core-managed memory-card files are not affected by this flag.

Invalid or incompatible files stop startup instead of being overwritten. Use
separate save directories to avoid ROM-stem and core-version collisions.
Callbacks capture errors for the host to report rather than throw exceptions
through the libretro C interface.

Signals request shutdown; clean-exit persistence can only happen after the
active core call returns. Forced termination and crashes do not save.

## Backends and future hardware

[backend.h](../../src/backend/backend.h) defines `IDisplayBackend`,
`IAudioBackend` and `IInputBackend`, combined by `Backend`.

### Flipper One direct-hardware scaffold

[FlipperHardwareBackend](../../src/backend/flipper_hardware_backend.cpp)
is deliberately nonfunctional and reports an explicit error when selected.
Its boundaries are intended for:

- Linux evdev input through `/dev/input/event*`.
- ALSA audio and any required NAU8822 codec configuration.
- A raw framebuffer/SPI/USB or FlipCTL transport.
- The `send_frame_to_rp2350b(const uint8_t* data, size_t len)` hook.

Implement these only when the actual device interfaces, permissions and
display format are known. No pinout or transport protocol is assumed. A
hardware-only build without the SDL2 dependency requires a separate build
configuration.

## Building and testing changes

On Apple Silicon with Docker, the FlipCTL build also runs the tests:

```sh
./build-flipctl-app.sh
```

See [FlipCTL setup](../setup/README.md#flipctl-app-linux-arm64) for
prerequisites and installation.

<details>
<summary>Desktop development build (macOS / Linux)</summary>

Install dependencies using the [setup guide](../setup/README.md#1-install-build-dependencies),
then run:

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
ctest --test-dir build --output-on-failure
```

</details>

Available tests:

| Test | Coverage |
| --- | --- |
| `pipeline_tests` | Pixel-format conversion (incl. RGB1555 top bit and 565/1555 equivalence), luminance weights, pitch, block and fractional box scaling, maximum core geometry, gamma/contrast/brightness/sharpen behavior and clamping, determinism, exact Bayer dither pattern and tile distribution, 6-bit pack round trip, input mapping, 8-way sectors, deadzone rescaling, button independence and rejection of invalid settings, frames, touches and buttons |
| `host_tests` | Mock-core loading, environment contract (can-dupe, directories, options, unknown commands), duplicate-frame handling, input port isolation, startup/runtime audio order, persistence, restoration, `--no-restore`, stop-flag shutdown, lifecycle misuse (run before load, double load, second host) and rejection of missing cores/ROMs, corrupt state and mismatched SRAM without overwriting |
| `flipctl_backend_tests` | FlipCTL button chords, key release, focus loss and clean Back exit |
| `flipctl_smoke` | Full FlipCTL backend with the mock core and SDL dummy video |
| `simulator_smoke` | Complete executable with mock core and SDL dummy video/audio drivers |
| `simulator_backend_tests` | Menu scale changes, palette selection, settings save/cancel and live pipeline update, and exit |
| `display_config_tests` | User config paths, default file creation/reload, partial profiles, comments, invalid settings and I/O failures |
| `display_config_cli` | End-to-end creation, file loading, CLI priority without rewriting the profile, and invalid-config exit diagnostics |

For host/audio changes in the desktop build above, a targeted run is:

```sh
ctest --test-dir build -R '^(host_tests|flipctl_smoke|flipctl_backend_tests|simulator_smoke)$' --output-on-failure
```

Mock tests do not prove compatibility with commercial games, real BIOS files,
audio devices or hardware. macOS and Linux ARM64 tests pass, and PCSX-ReARMed
startup has been observed in a Docker preview; full gameplay and physical
hardware still need validation. Record new visual results in the
[examples gallery](../examples/README.md).

## CI and releases

GitHub Actions workflows live in [.github/workflows/](../../.github/workflows/):

- **CI** ([ci.yml](../../.github/workflows/ci.yml)) builds and runs the test
  suite on Linux x86_64 for every pull request and push to `main`. The SDL
  smoke test runs headlessly via SDL dummy drivers. macOS is not covered by
  CI; build and test locally when changing platform-specific code.
- **Release** ([release.yml](../../.github/workflows/release.yml)) is started
  manually from the repository's **Actions** tab (workflow_dispatch) with a
  version number. On GitHub's arm64 runners (available for public
  repositories) it builds, tests and packages a single `linux-arm64` tarball —
  the Flipper One target platform — with a SHA-256 checksum, then creates a
  `v<version>` GitHub release with the artifact. The binary dynamically links
  SDL2 and includes the FlipCTL and simulator backends. The release workflow
  does not create the FlipCTL AppImage; use `build-flipctl-app.sh` for that.
  Direct hardware access remains a scaffold.

Pull requests use the shared
[pull request template](../../.github/pull_request_template.md).

<details>
<summary>Desktop SDL2 simulator backend</summary>

### SDL2 simulator

[SimulatorBackend](../../src/backend/simulator_backend.cpp) provides:

- 1024×576 image at 4× or 256×144 at 1×, with nearest-neighbor scaling and
  an additional 18 logical pixels for the menu bar.
- Mouse-accessible menu for scale, amber/monochrome palette, display settings
  and exit. Saving display settings applies them without restarting.
- Queued stereo PCM playback.
- Keyboard buttons and relative mouse/trackpad input.

</details>
