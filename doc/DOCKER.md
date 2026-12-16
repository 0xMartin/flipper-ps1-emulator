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
Flash adds its own runtime image layer for software Vulkan; FlipStation 1 uses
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
docker stop flipstation1
```

The app can also be reloaded from the managed launcher's `reload` command.
That keeps the container running but terminates the current app process.

## Remote-screen LAN testing

Cast port publication is **off by default**, independently of the existing
localhost FlipCTL preview. To test WebSocket casting from a TV:

```sh
FLIPPER_CAST_ENABLED=1 \
FLIPPER_CAST_BIND=0.0.0.0 \
FLIPPER_CAST_ADVERTISE_IP=192.168.1.8 \
./scripts/flipper --emulator
```

Replace `192.168.1.8` with your computer's reachable LAN IPv4 address. Open
**Play on Remote Screen** in the game menu, select LAN/WebSocket, and launch.
On the TV open `http://192.168.1.8:18900/`. The port is published before the
app starts, but the server listens only after a remote game launch.
For host-browser-only testing, keep `FLIPPER_CAST_BIND=127.0.0.1` and
advertise `127.0.0.1`; this is suitable for WebSocket, not TV access.

Standard builds include WebRTC. To publish its UDP port for testing:

```sh
FLIPPER_CAST_ENABLED=1 \
FLIPPER_CAST_BIND=0.0.0.0 \
FLIPPER_CAST_UDP_PORT=18901 \
FLIPPER_CAST_ADVERTISE_IP=192.168.1.8 \
./scripts/flipper --emulator
```

Select WebRTC/LAN on the device. TCP 18900 serves the viewer and signaling;
UDP 18901 serves local ICE and encrypted RTP/RTCP. Both mappings use matching
host/container ports. The builder compiles bundled OpenH264 and static Opus;
it does not require installing codecs in the read-only runtime image.
The same options work with `python3 scripts/workflow.py run`; see
[configuration](CONFIGURATION.md#optional-docker-cast-mappings) for TOML and
port overrides.

Docker Desktop on macOS runs containers inside a Linux VM. Container addresses
are generally unreachable from a TV, so explicitly advertise the **Mac's LAN
address**, not the VM/container address. TCP publication is usually
straightforward; host-only WebRTC ICE through Desktop's UDP/NAT forwarding
is environment-dependent and is not equivalent to running natively on
Flipper One. Matching UDP ports and an explicit advertised address are
necessary, but do not guarantee that Desktop's NAT path will work. Prefer
WebSocket if ICE fails; no automatic transport fallback hides the error.

Allow the selected TCP/UDP ports in the host firewall. Check Wi-Fi client/AP
isolation, guest networks, VPN routes, and TV browser support. Host AP cannot
manage a physical Wi-Fi radio inside the unprivileged preview; it reports
unavailable instead of adding capabilities or using privileged mode.

The viewer is view/audio-only, but anyone on the exposed network can watch
the game. Do not publish to the internet. Normal preview security defaults,
image tags, bind mounts, and multi-project configuration remain unchanged.
Latency in Docker includes VM/software encoding overhead and does not
predict physical-device performance. See [transport expectations](USAGE.md#transport-and-latency).
