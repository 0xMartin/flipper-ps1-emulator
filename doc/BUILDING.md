# Building FlipStation 1

The app is built as a Linux ARM64 AppImage using a Docker-based Rust toolchain.
The host does not need a local Rust installation.

## Where the configuration lives

The configuration is split into two parts by purpose; no setting is defined
in both.

| File | What it configures |
| --- | --- |
| [`Cargo.toml`](../Cargo.toml) | The Rust app itself: package, dependencies, and Cargo features (`cast-webrtc` is a default feature). |
| [`.cargo/config.toml`](../.cargo/config.toml) | Compile-time app settings passed by Cargo, such as `PS1_CAST_MAX_VIEWERS` (remote viewer limit). |
| [`Flipper.toml`](../Flipper.toml) | The Flipper environment around the app: OS image, Docker build image and caches, AppImage packaging, and the emulated preview (ports, cast, mounts). |

Plain `cargo build` / `cargo test` use only the first two files. The scripts
in `scripts/` read `Flipper.toml` and run Cargo inside Docker, which picks up
the same `Cargo.toml` and `.cargo/config.toml`. See
[Configuration](CONFIGURATION.md) for every `Flipper.toml` key.

## Scripts layout

| Path | Purpose |
| --- | --- |
| `scripts/flipper` | Interactive launcher: build, then optionally run the Docker preview. |
| `scripts/workflow.py` | Shared workflow library and lower-level commands (see below). |
| `scripts/update-os` | Finds the latest Flipper OS image and updates `Flipper.toml`. |
| `scripts/check-no-ps1-content` | Fails if game, BIOS, or save data is tracked (used by CI). |
| `scripts/docker/` | Rust builder `Dockerfile` and the preview container `entrypoint.sh`. |
| `scripts/tests/` | Python unit tests: `python3 -m unittest discover -s scripts/tests`. |

## Requirements

- Python 3.11 or newer (the launcher and shared workflow use Python 3.11's
  standard-library `tomllib` module).
- Docker with Linux ARM64 image support.
- `curl` to download the pinned AppImage packaging tools.
- `zstd` only when importing a Flipper OS image for the local preview.
- FFmpeg/`ffplay` for audio from the local preview. Audio is optional.

On macOS, the launcher can start Docker Desktop if it is installed but stopped.
If a supported tool is missing, it may offer to install it with Homebrew.
Review each prompt before accepting.

### Linux hosts

The scripts also run on Linux with the regular Docker Engine; this is not yet
verified as thoroughly as macOS on Apple Silicon.

- Start the Docker daemon yourself and add your user to the `docker` group
  (or use a context that does not need `sudo`). Install the tools above with
  your package manager; the launcher only offers Homebrew installs on macOS.
- Everything targets `linux/arm64`. ARM64 hosts run natively. On x86_64,
  install QEMU user emulation (for example `qemu-user-static` with
  `binfmt-support`, or `docker run --privileged --rm tonistiigi/binfmt --install arm64`);
  builds are then several times slower.
- Build and preview containers run as your host user, so files in `build/`
  and `saves/` stay owned by you. Other ids than 1000 get a generated
  `/etc/passwd` entry in the preview (stored in `build/preview-identity/`).
- Rootless Docker and Podman are not supported: the OS import uses a
  privileged helper with `losetup`.

## Build the app

```sh
./scripts/flipper
```

This is equivalent to `./scripts/flipper --build`. It builds the configured
Rust Docker image, runs the release-mode Rust tests, builds the application,
and packages:

```text
build/flipstation1-aarch64.fap.AppImage
```

The builder image and Cargo download/target caches are kept by Docker and in
the project's ignored `build/` directory, respectively. Repeated builds reuse
these caches when possible.

To check for a newer Flipper OS image, run `./scripts/update-os`.
See [OS configuration](CONFIGURATION.md#flipper-os-release) for the download,
verification, and import details.

## Build and launch the local preview

```sh
./scripts/flipper --emulator
```

This builds the app, checks for a usable configured Flipper OS image, then
starts a managed FlipCTL Docker preview. On first use, the launcher asks
whether to import the configured OS. The disk image is several gigabytes and
is read by a privileged helper container mounted read-only; it is not booted.
Both the compressed archive and decompressed image are checked against the
SHA-256 values in [`Flipper.toml`](../Flipper.toml).

If the older `flipper-os-local:latest` image is present, the launcher offers
to use it after explicit confirmation instead of downloading another image.
Because its original release metadata is unavailable, the adopted image is
marked as unverified and a warning is displayed when it is used.

The preview process stays in the terminal until `quit` or Ctrl+C. Its
interactive commands are:

| Command | Action |
| --- | --- |
| `reload` | Rebuild and restart the app within the running container. |
| `logs` | Show recent container logs. |
| `status` | Show whether the preview is running and its URL. |
| `help` | Show available commands. |
| `quit` | Stop the managed preview and exit. |

Reloading or exiting while a game is running may lose unsaved progress. Use
the game's **Back** action and wait for the game page before stopping when
possible.

## Lower-level workflow commands

The Python workflow can be run directly for individual operations:

```sh
python3 scripts/workflow.py build
python3 scripts/workflow.py build --skip-tests
python3 scripts/workflow.py lint
python3 scripts/workflow.py import-os
python3 scripts/workflow.py run
python3 scripts/workflow.py run --ui-only
python3 scripts/workflow.py verify-os
```

`build --skip-tests` builds the AppImage without `cargo test`; the release
workflow uses it for commits that already passed CI. `lint` runs
`cargo fmt --check` and `cargo clippy -- -D warnings` in the builder container,
as CI does.
`run --ui-only` starts FlipCTL without deploying or launching the app.
`import-os` verifies the configured image before importing it; it does not
ask for confirmation, so run it only when you intend to start that download
and privileged helper operation.
