# Building Flipper PS1

The app is built as a Linux ARM64 AppImage using a Docker-based Rust toolchain.
The host does not need a local Rust installation.

## Where the configuration lives

The configuration is split into two parts by purpose; no setting is defined
in both.

| File | What it configures |
| --- | --- |
| [`Cargo.toml`](../Cargo.toml) | The Rust app itself: package, dependencies, and Cargo features (`cast-webrtc` is a default feature). |
| [`.cargo/config.toml`](../.cargo/config.toml) | Compile-time app settings passed by Cargo, such as `PS1_CAST_MAX_VIEWERS` (remote viewer limit). |
| [`flipper.toml`](../flipper.toml) | The Flipper environment around the app: OS image, Docker build image and caches, AppImage packaging, and the emulated preview (ports, cast, mounts). |

Plain `cargo build` / `cargo test` use only the first two files. The scripts
in `scripts/` read `flipper.toml` and run Cargo inside Docker, which picks up
the same `Cargo.toml` and `.cargo/config.toml`. See
[Configuration](CONFIGURATION.md) for every `flipper.toml` key.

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

## Build the app

```sh
./scripts/build.sh
```

This is equivalent to `./scripts/build.sh --build`. It builds the configured
Rust Docker image, runs the release-mode Rust tests, builds the application,
and packages:

```text
build/flipper-ps1-aarch64.fap.AppImage
```

The builder image and Cargo download/target caches are kept by Docker and in
the project's ignored `build/` directory, respectively. Repeated builds reuse
these caches when possible.

To check for a newer Flipper OS image, run `./scripts/update-os.py`.
See [OS configuration](CONFIGURATION.md#flipper-os-release) for the download,
verification, and import details.

## Build and launch the local preview

```sh
./scripts/build.sh --emulator
```

This builds the app, checks for a usable configured Flipper OS image, then
starts a managed FlipCTL Docker preview. On first use, the launcher asks
whether to import the configured OS. The disk image is several gigabytes and
is read by a privileged helper container mounted read-only; it is not booted.
Both the compressed archive and decompressed image are checked against the
SHA-256 values in [`flipper.toml`](../flipper.toml).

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
python3 scripts/workflow.py import-os
python3 scripts/workflow.py run
python3 scripts/workflow.py run --ui-only
python3 scripts/workflow.py verify-os
```

`run --ui-only` starts FlipCTL without deploying or launching the app.
`import-os` verifies the configured image before importing it; it does not
ask for confirmation, so run it only when you intend to start that download
and privileged helper operation.
