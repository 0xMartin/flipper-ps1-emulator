# Docker emulator preview

The preview runs the Flipper OS userspace and FlipCTL in a Linux ARM64
container. It is a convenient development environment, not a full hardware
emulator: it does not emulate the RK3576/RP2350 hardware, and performance or
input behavior may differ from a physical Flipper One.

## What the workflow does

1. Builds the Rust app and packages it as an ARM64 AppImage.
2. Checks that the configured OS image is present and labeled for the
   configured release.
3. If necessary, asks before importing the OS image, or offers to adopt the
   older local `flipper-os-local:latest` image.
4. Starts a container with FlipCTL and deploys the app.
5. Connects host audio when `ffplay` is available.
6. On exit, stops only the container created by this launcher and closes its
   audio processes.

The OS filesystem image is the shared base for both app previews. Flipper
Flash adds its own runtime image layer for software Vulkan; Flipper PS1 uses
the base image directly. Docker shares identical layers between images, so
the per-image sizes displayed by Docker are not necessarily additive.

## Files and security

Game data and saves use Docker bind mounts. Read-only inputs (such as the PS1
core, ROMs, and BIOS directory) are mounted read-only; the save directory is
writable and persists on the host. See [configuration](CONFIGURATION.md) for
the exact mount paths and environment overrides.

The managed container is given a read-only root filesystem, runs as an
unprivileged user, drops Linux capabilities, and uses temporary filesystems
for runtime directories. The OS import is a separate operation: its helper
uses `--privileged` because it must attach a read-only loop device and mount
Btrfs to extract the filesystem. The helper does not boot the OS or modify the
disk image.

The preview binds to localhost only. The default URL is
`http://localhost:18899/`; set `FLIPPER_PORT` to choose another host port.
`FLIPPER_CONTAINER` changes the container name. If that name already exists,
the launcher refuses to take it over; stop it yourself or choose another name.

## Running manually

Start a preview without the managed terminal/audio process:

```sh
python3 scripts/workflow.py run
```

Start FlipCTL without deploying the app:

```sh
python3 scripts/workflow.py run --ui-only
```

The manual workflow does not manage audio or automatically stop the container.
Stop a manually started container yourself, for example:

```sh
docker stop flipper-ps1
```

The app can also be reloaded from the managed launcher's `reload` command.
That keeps the container running but terminates the current app process.
