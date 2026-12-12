# Build and preview configuration

The project-specific configuration lives in the repository-root
[`flipper-build.toml`](../flipper-build.toml). The shared workflow is
implemented in [`scripts/workflow.py`](../scripts/workflow.py); the managed
interactive launcher is [`scripts/build.sh`](../scripts/build.sh).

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
./scripts/update-os.py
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

When changing the app name or packaging paths, keep `Cargo.toml`, `AppRun`,
desktop metadata, and the listed assets consistent.

## Emulator

- `[emulator].port` is the default localhost port.
- `[emulator].runtime_dockerfile` is optional. Flash uses it to extend the
  configured OS with its software Vulkan dependencies.
- `[emulator].vulkan_icd` is an optional Vulkan ICD path inside the container.

The `FLIPPER_PORT` and `FLIPPER_CONTAINER` environment variables override the
preview's host port and container name.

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
| `saves/flipper-ps1/` | `/saves` | Writable |

Use `PS1_CORE`, `PS1_ROMS_DIR`, `PS1_SYSTEM_DIR`, and `PS1_SAVE_DIR` to
override the corresponding host paths. These are bind mounts, not copies;
writable save data remains on the host.
