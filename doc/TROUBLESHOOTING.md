# Troubleshooting

## The launcher asks to import Flipper OS

The launcher uses a release-specific Docker tag and will not assume that an
unlabeled `flipper-os-local:latest` image matches the configured release.
If the old image is present, the managed launcher offers to adopt it after
confirmation. The adopted image is marked unverified and produces a warning.
Otherwise, accept the import prompt to download and validate the configured
release. See [OS configuration](CONFIGURATION.md#flipper-os-release).

## Docker image is missing or has the wrong label

Check that Docker Desktop/the Docker daemon is running and that the command
uses the same Docker context where the image is installed:

```sh
docker context show
docker image ls
python3 scripts/workflow.py verify-os
```

If you changed the OS settings, the workflow expects a new image tag. Run
`./scripts/build.sh --emulator` and choose whether to import the configured
release. Do not manually label an unrelated OS image as verified.

## A required game, core, or directory is missing

The launcher validates configured mount sources before starting the
container. Check the PS1 core, ROM, BIOS, and save paths listed in
[Installing and using Flipper PS1](USAGE.md), or inspect
[`flipper-build.toml`](../flipper-build.toml) and the `PS1_*` environment
overrides.

## The preview port is occupied

The default preview port is `18899`. Choose a free localhost port:

```sh
FLIPPER_PORT=19001 ./scripts/build.sh --emulator
```

An existing container is never taken over. Set a different container name
with `FLIPPER_CONTAINER`, or stop the existing container yourself after
saving the game.

## Audio is unavailable

Preview audio is optional and requires `ffplay` on the host. Install FFmpeg
if desired; otherwise, the app continues without host audio. The managed
launcher reports audio setup errors in the terminal.

## The game does not launch

Confirm that the core is an ARM64 `pcsx_rearmed_libretro.so`, that the ROM
format is supported, and that CUE-referenced tracks are present. Check the
in-app launch warnings for missing files or a missing recognized BIOS. The
BIOS check is heuristic and does not verify BIOS contents.
