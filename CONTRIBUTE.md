# Contributing

Thank you for considering a contribution to Flipper PS1. Bug reports,
documentation improvements, and focused pull requests are welcome.

## Before you start

- For a substantial feature or a change to the emulator/runtime architecture,
  open an issue first so the approach can be discussed.
- Check existing issues and pull requests before starting duplicate work.
- Keep each pull request focused, and explain the user-visible impact.

## Development setup

The application is written in Rust and targets Linux ARM64. The recommended
build uses Docker, so the host does not need an ARM64 Rust toolchain.

Requirements:

- Python 3.11 or newer
- Docker with Linux ARM64 image support
- `curl`
- `zstd` for the first Flipper OS import used by the local preview
- FFmpeg/`ffplay` for optional preview audio

Read [Building the app](doc/BUILDING.md) and [Docker preview](doc/DOCKER.md)
for setup details. The OS image is a multi-gigabyte download; the launcher
asks before importing it. You can build the AppImage without importing the OS.

## Validate your changes

Run the project build and Rust test suite:

```sh
./scripts/build.sh --build
```

For changes to the local emulator workflow, also run the preview when a
compatible Docker environment is available:

```sh
./scripts/build.sh --emulator
```

Describe the exact checks you ran in your pull request. If you did not test on
physical Flipper One hardware, please say so.

## Pull requests

Include:

- A concise summary of the change and its motivation.
- Relevant test or build results.
- Screenshots or a short recording for visible UI changes, when practical.
- Any compatibility or configuration changes users need to know about.

Keep unrelated formatting or refactoring out of the pull request. Do not
include copyrighted game images, BIOS files, or third-party emulator cores;
these must be obtained and distributed by users separately.
CI rejects tracked content in `roms/`, `system/`, and `saves/` (except for
their empty `.gitkeep` directory placeholders).

## Code of conduct

Be respectful and constructive in issues, reviews, and discussions. Assume
good intent, focus feedback on the work, and help keep the project welcoming
to contributors with different experience levels.
