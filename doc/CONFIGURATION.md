# Build and preview configuration

The project-specific configuration lives in the repository-root
[`Flipper.toml`](../Flipper.toml). It configures the Flipper environment
around the app (OS image, Docker build, packaging, preview); the app itself is
configured by `Cargo.toml` and `.cargo/config.toml` (see
[Building](BUILDING.md#where-the-configuration-lives)). The shared workflow is
implemented in [`scripts/workflow.py`](../scripts/workflow.py); the managed
interactive launcher is [`scripts/flipper`](../scripts/flipper).

## Flipper OS release

The `[os]` table selects the downloaded image:

| Key | Purpose |
| --- | --- |
| `url` | HTTPS URL of the compressed `.img.zst` disk image. |
| `archive_sha256` | SHA-256 of the downloaded archive. |
| `image_sha256` | SHA-256 of the decompressed disk image. |
| `partition_offset` | Byte offset of the root filesystem partition. |
| `subvolume` | Btrfs subvolume containing the Flipper OS root. |

To check for the latest regular official build for the configured image
variant and update the configuration interactively, run:

```sh
./scripts/update-os
```

The script displays the current and latest build numbers and asks before
making changes. If you agree, it downloads the image, verifies its archive
checksum against the official manifest, computes the decompressed image
checksum, and checks the configured partition and Btrfs subvolume with a
privileged Docker helper using a read-only mount. This requires `curl`, `zstd`,
Docker, and several GB of free disk space. The verified archive is retained
for retries. If the `@Minimal` profile is missing but `@Basic` is available,
the updater asks before switching profiles. The verified disk image is cached
under `build/os-images/`; the next emulator run will ask before importing it.
The check confirms that FlipCTL exists at the configured location; it does not
guarantee that the new build is otherwise compatible with the application.
No existing Docker images are removed or updated by this script.

When selecting another release, update the URL and both checksums together.
Use the official [Flipper One full-image listing](https://dl-linux-images.flipp.dev/full-img/)
and the per-build `manifest.json` to find image paths and published archive
checksums. Confirm that the image is for the intended board, then verify its
partition layout and subvolume before importing. A changed URL alone is not
enough to make another image compatible.

The release configuration determines the Docker OS image tag. Changing any
`[os]` value creates a different identity; old tags and downloaded images are
left untouched. The old `flipper-os-local:latest` is not silently trusted.
When it exists, the managed launcher can adopt it only after confirmation.
Adoption does not verify its original OS release; that state is recorded on
the image and a warning is shown when the image is used.

## App and build

- `[app].name` is the executable/app identifier. It must match the Rust
  package and packaging assets.
- `[build].dockerfile` is the Dockerfile used for the Rust build environment.
- `[build].image` is its Docker image tag.
- `[build].tools_dir`, `cargo_home`, and `target_dir` select local build/cache
  paths, relative to the project root.
- `[build].packaging_files` lists files copied into the AppImage.
- `[build].cargo_features` is an optional array of extra Cargo feature names.
  This project does not set it: `cast-webrtc` is a Cargo default feature in
  `Cargo.toml`, so standard builds include both WebSocket and WebRTC.
  `FLIPPER_CARGO_FEATURES` overrides it with comma-separated names (empty
  clears the configured feature list, but does not disable Cargo default
  features). This mechanism is generic, not PS1-specific.

The maximum number of simultaneous remote viewers (WebSocket and WebRTC) is a
compile-time setting in `.cargo/config.toml` (`[env] PS1_CAST_MAX_VIEWERS`,
1–8, default 2). Cargo applies it to every build, inside or outside the
workflow; an environment variable of the same name overrides it. Extra viewers
are rejected (HTTP 503 / "Maximum WebRTC viewers reached"). Changing it
requires a rebuild.

A custom WebSocket-only build can use `cargo build --no-default-features`
inside the Linux Rust build environment; its remote menu then defaults to
WebSocket. The standard launcher deliberately includes WebRTC and selects it
by default; changing transport in the menu does not require rebuilding.
WebRTC codecs and UDP media are initialized only when WebRTC is selected.

When changing the app name or packaging paths, keep `Cargo.toml`, `AppRun`,
desktop metadata, and the listed assets consistent.

## Emulator

- `[emulator].port` is the default localhost port.
- `[emulator].runtime_dockerfile` is optional. Flash uses it to extend the
  configured OS with its software Vulkan dependencies.
- `[emulator].vulkan_icd` is an optional Vulkan ICD path inside the container.

The `FLIPPER_PORT` and `FLIPPER_CONTAINER` environment variables override the
preview's host port and container name.

## Remote screen runtime settings

Casting starts only from the game's remote-screen setup page.

| Variable | Default / purpose |
| --- | --- |
| `PS1_CAST_BIND` | `0.0.0.0`; use a specific local IPv4 to restrict listening. |
| `PS1_CAST_PORT` | `18900`; HTTP viewer, WebSocket, and WebRTC signaling TCP port. |
| `PS1_CAST_UDP_PORT` | `18901`; single WebRTC ICE/RTP/RTCP UDP mux port. |
| `PS1_CAST_ADVERTISE_IP` | Optional reachable unicast IPv4; overrides discovered viewer addresses and WebRTC host candidates. |
| `PS1_CAST_WIDTH` | Overrides the Resolution preset's maximum stream width (Native: 640; 2x Enhanced: 1280), 160–1280, rounded to even pixels. No artificial upscaling except tiny codec geometry. |
| `PS1_CAST_FPS` | `60`; encoding target, 1–60 FPS, independent of emulation timing. |
| `PS1_CAST_AP_INTERFACE` | Required for Host AP, e.g. `wlan0`. |
| `PS1_CAST_AP_SSID` | Required Host AP network name. |
| `PS1_CAST_AP_PASSWORD` | Required WPA2 secret; never commit it to configuration or scripts. |

Remote output stays full-color and preserves source frame aspect ratio;
per-game grayscale tuning continues to affect only the local screen.
The enhanced preset requests `pcsx_rearmed_neon_enhancement_enable=enabled`
before core initialization, only for remote launches. Unsupported core options
fail visibly instead of silently presenting upscaled native rendering.
If streaming stops while the game continues locally, the emulation worker
restores the core default of this remote-only option through libretro variable
updates before the next frame; global Settings options stay applied. Remote resolution choices are retained for future remote
launches, but are never applied to a new local launch.
WebSocket JPEG quality is 90; WebRTC video targets 2 Mbit/s for width limits
up to 640 and 8 Mbit/s for larger limits. Larger frames require more CPU and
LAN bandwidth; capture and network queues remain bounded.
Invalid settings fail visibly. No external ICE servers or remote input are enabled.
The viewer is unauthenticated and unencrypted over HTTP/WebSocket: use only a
trusted local network. WebRTC media is DTLS-SRTP encrypted, but HTTP signaling
and viewer access are still unauthenticated. Never expose these ports publicly.

## Optional Docker cast mappings

The optional `[cast]` table is understood by the shared workflow; projects
without it retain the existing behavior.

| Key | Default / purpose |
| --- | --- |
| `enabled` | `false`; no cast ports are published. |
| `environment_prefix` | Generic default `FLIPPER_CAST`; this project sets `PS1_CAST` for the app's runtime variable names. |
| `bind` | `127.0.0.1`; host publish address, distinct from the container bind. |
| `http_port` | `18900`; same TCP port inside/outside the container. |
| `udp_port` | Omitted; optionally publish the same UDP port inside/outside. |
| `advertise_ip` | Optional Docker host LAN IPv4, passed to the app. |

Overrides: `FLIPPER_CAST_ENABLED=0/1`, `FLIPPER_CAST_BIND`,
`FLIPPER_CAST_PORT`, `FLIPPER_CAST_UDP_PORT`, and
`FLIPPER_CAST_ADVERTISE_IP`. Values are validated, including when publication
is disabled. Explicit LAN testing uses `FLIPPER_CAST_BIND=0.0.0.0` or a
specific host LAN address. The FlipCTL preview itself remains localhost-only,
and read-only rootfs, user, dropped capabilities, and mount conventions remain
unchanged. Cast settings do not affect OS identity or image tags.

The workflow forwards cast bind/port/advertisement settings. To set additional
runtime variables in a manual container launch, pass explicit Docker `-e`
arguments; arbitrary host environment variables are not copied into the app.
See [Docker LAN testing](DOCKER.md#remote-screen-lan-testing).

## Mount declarations

Each `[[mount]]` table describes one bind mount:

| Key | Purpose |
| --- | --- |
| `source` | Host file/directory, relative to the repository or absolute. |
| `target` | Absolute destination path inside the container. |
| `environment` | Environment variable used to override `source`; the app receives the container `target` in this variable. |
| `kind` | `file` or `directory`, validated before launch. |
| `read_only` | Required boolean; mount read-only when `true`, writable when `false`. |
| `create` | Optional; create a missing writable directory when `true`. |

Current PS1 mappings:

| Host source | Container path | Mode |
| --- | --- | --- |
| `build/cores/pcsx_rearmed_libretro.so` | `/inputs/core.so` | Read-only |
| `roms/` | `/inputs/roms` | Read-only |
| `system/` | `/inputs/system` | Read-only |
| `saves/flipstation1/` | `/saves` | Writable |

Use `PS1_CORE`, `PS1_ROMS_DIR`, `PS1_SYSTEM_DIR`, and `PS1_SAVE_DIR` to
override the corresponding host paths. These are bind mounts, not copies;
writable save data remains on the host.
