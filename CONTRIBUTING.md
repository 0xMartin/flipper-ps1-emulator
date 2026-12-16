# Contributing

Thank you for considering a contribution to FlipStation 1. Bug reports,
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

Run the project build and Rust test suite, then the formatting and Clippy
checks used by CI:

```sh
./scripts/flipper --build
python3 scripts/workflow.py lint
```

Changes to `scripts/` or the remote-screen viewer also have quick tests:

```sh
python3 -m unittest discover -s scripts/tests
node --test src/web_cast/viewer.test.cjs
```

For changes to the local emulator workflow, also run the preview when a
compatible Docker environment is available:

```sh
./scripts/flipper --emulator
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

## Releasing (maintainers)

1. Bump `version` in `Cargo.toml` (and the matching entry in `Cargo.lock`)
   and merge it to `main`.
2. Wait for CI to pass on that commit.
3. Run the **Release** workflow. It reads the version from `Cargo.toml`,
   refuses to run if `v<version>` already exists or CI has not passed, then
   builds and publishes the AppImage with its SHA-256 checksum.

## Code of conduct

Be respectful and constructive in issues, reviews, and discussions. Assume
good intent, focus feedback on the work, and help keep the project welcoming
to contributors with different experience levels.
