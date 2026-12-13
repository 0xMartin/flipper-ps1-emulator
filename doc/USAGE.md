# Installing and using Flipper PS1

## External files

The project does not include PlayStation games, BIOS files, or the emulator
core. Obtain them separately and ensure you have the right to use them.

For a device installation, copy the AppImage into the device's
`~/Apps/Games/` directory. The default data directories are:

```text
~/PS1/cores/pcsx_rearmed_libretro.so
~/PS1/roms/
~/PS1/system/
~/PS1/saves/
```

The core must be an ARM64 build of `pcsx_rearmed_libretro.so`. The game
library scans `roms/` recursively for CUE, CHD, PBP, and ISO files. For CUE
games, include the referenced track files. Put BIOS files in `system/`.

For the Docker preview, the default host locations are the repository's
`build/cores/`, `roms/`, and `system/` directories; preview saves are kept in
`saves/flipper-ps1/`. See [configuration](CONFIGURATION.md) for path
overrides.

> [!TIP]
> Run `./scripts/build.sh --emulator` to build and start the Docker preview.
> The workflow automatically mounts the repository's `roms/` and `system/`
> directories, plus `saves/`, into the emulated Flipper OS. It
> also mounts the configured PS1 core from `build/cores/`; no manual copying
> into the container is needed.

## Selecting and starting a game

Use the D-pad to select a game, then **OK** or **Run** to open its game page.
The launch check verifies that the core, game file, and recognized CUE track
references are available. It does not validate game contents or verify BIOS
authenticity. If a commonly named BIOS with a usual file size is not found,
the app warns that PCSX-ReARMed may use its less-compatible HLE BIOS; BIOS
detection is approximate.

- **Continue** restores both the game's SRAM and its last savestate.
- **Start New Session** loads SRAM but does not restore the savestate. The old
  savestate is replaced the next time the game is saved.
- **Back** saves and returns to the game's page.

If several games share a filename stem, their saves are separated by their
relative ROM paths. Unique game filenames retain the existing root-level save
names. Per-game settings and play history are stored under `.profiles/` in the
save directory.

## Controls and settings

Use the small **Back/Esc** button at the bottom left to return from the game
page to the library, or from input, save, and display settings to the game page.
These menus do not include a separate Back row.

The game page provides per-game input, display, and save settings. Select a
control in the input editor, press **OK** or **Run**, then press the physical
key to bind. Hold **PTT** while pressing a key to bind the modifier layer.
Assigning an already-used key/modifier combination clears its previous
assignment; the same key can be used independently with and without **PTT**.
**Edit** clears the selected binding.

The displayed PS1 face-button labels follow the PCSX-ReARMed libretro mapping:
Cross (B), Square (Y), Circle (A), and Triangle (X). Older versions used
different labels; existing profiles retain their actual key bindings.

Select **Test layout** on the game page to preview the current bindings on the
controller illustration while holding physical keys. **Back** returns to the
game page. L1/L2 and R1/R2 share their shoulder highlights; the stick
highlights represent L3/R3 presses, not analog movement.

Display settings are adjusted with left/right. **Edit** resets display
settings to their defaults. Deleting save files requires a second
confirmation.

## Play on Remote Screen

Open a game's page and select **Play on Remote Screen**. The setup page keeps
**Continue** and **Start New Session** with their normal save semantics, followed
by **Transport: WebSocket / WebRTC** and **Network: LAN / Host AP**. Change selectors
with left/right or OK. Defaults are WebSocket, LAN, and Native resolution.

The **Resolution** row selects **Native** (unchanged core rendering, stream
width limited to 640) or **2x Enhanced** (PCSX ReARMed NEON's actual doubled
internal rendering, stream width limited to 1280). A typical 320x240 game
renders at 640x480 with enhancement; this is not an artificial 1080p upscale.
It improves 3D edges, but does not recreate higher-resolution textures or 2D
artwork, and some high-resolution PS1 video modes are not enhanced.
Enhancement costs CPU and bandwidth; use Native if the game cannot maintain
its frame rate. A core without this option reports an error: select Native.
An explicit `PS1_CAST_WIDTH` overrides the preset's stream width limit.
Only Native and 2x are currently supported, not arbitrary 4x/8x rendering.
Doubling both dimensions creates four times as many pixels. The NEON core
renderer and bounded capture queues limit overhead, but video encoding is
software-based and device performance must be measured rather than assumed.
New local launches never apply the remote enhancement setting. If casting
fails while the game continues locally, the worker restores core defaults
before its next frame and notifies the core through libretro variable updates.

Start the game, then open the displayed `http://IP:port/` on a TV or browser
on the same network. The viewer is embedded in the app; no CDN, internet
connection, STUN server, or TURN server is required. It cannot send controller
input or stop the game. **Enable audio** requires a browser gesture; **Full
screen** also requires browser support and a gesture.
The viewer fills the screen; its information and audio/full-screen controls
appear when the pointer enters the bottom edge and hide when it leaves.
Tab also reveals controls for keyboard navigation; touch the bottom edge on
touch-screen browsers.
Buttons come first and keep stable positions as the information changes.
Regular FPS/latency information updates every two seconds; connection changes
and errors are still reported immediately.

The device shows a two-row address/CPU/battery/power bar and the existing live
PS1 controller illustration. CPU utilization comes from Linux `/proc/stat`;
battery capacity and electrical power come from the battery's Linux sysfs
interface (the same system source used by FlipCTL). Missing measurements show
`N/A`, particularly in Docker. Power is battery electrical flow magnitude, not
a measurement of total wall-plug consumption.

**Back** on the Flipper saves and exits the game and stops the stream, including
when PTT is held. There is no on-screen stop button.
Remote-launched games return to the remote setup menu, retaining transport,
network, and resolution choices; local launches return to the game entry menu.
Game exit, window exit, and stream errors tear down the
server and any owned hotspot. Closing a browser does not stop the game or
server; reconnecting is supported. NetworkManager cleanup failures are reported.

### Transport and latency

- **WebSocket** works on most modern TV browsers. It sends full-color JPEG
  frames (quality 90) to canvas and stereo PCM to Web Audio. Raw video has one replaceable
  slot; audio has four bounded capture slots and a shared 16-chunk history.
  Each viewer independently joins fresh, consecutive audio chunks accumulated
  while waiting for its previous acknowledgement, into batches up to 100 ms.
  Old data and sample-clock gaps are not joined into a misleading continuous batch.
  Viewers acknowledge video/audio separately, with at most one unacknowledged
  message of each kind. Slow sends expire at 100 ms; missing acknowledgements
  disconnect at 750 ms. This grace does not increase the media queue limits.
  The viewer accepts audio up to 250 ms old, starts/refills with an 80 ms
  reserve, and caps scheduled sound at 200 ms. Audio can therefore lag video
  slightly; the reserve absorbs short network/browser stalls, not sustained
  delivery below the sample rate. The auto-hiding status panel reports audio
  gaps (underflows), resets (buffer overruns), and stale-packet drops.
  This bounds application queues, not TCP/Wi-Fi retransmission time.
- **WebRTC** is included in standard builds through the default `cast-webrtc`
  Cargo feature and requires a TV with WebRTC H.264/Opus support.
  It uses real-time baseline H.264, 20 ms
  Opus packets, and UDP/RTP with host-only IPv4 ICE.
  Lost video packets are repaired by NACK retransmission (one round trip)
  instead of freezing until the next keyframe. The encoder never skips frames
  to meet its bitrate; it lowers quality briefly instead. Keyframes are sent on
  receiver request (PLI, at most every 250 ms) plus a 10-second safety interval,
  avoiding periodic large keyframe bursts. One fixed UDP port is
  shared by up to four viewers. It avoids TCP head-of-line blocking but still
  has browser decoder/jitter buffers and software-encoding costs.
  Video targets 2 Mbit/s for width limits up to 640, or 8 Mbit/s for larger
  limits such as the enhanced preset. Both modes still drop stale frames
  rather than accumulating a playback buffer.
  The sender negotiates the RTP `playout-delay` extension and requests
  0 ms minimum/maximum smoothing delay on video packets. This also reaches
  compatible older WebRTC stacks without the newer JavaScript receiver APIs.
  Supported browsers additionally receive minimum-delay JavaScript hints.
  These are best-effort requests, not enforceable limits on network,
  audio/video synchronization, or TV hardware/display buffering.
  PCM drops advance the
  RTP audio clock instead of compressing its timeline or replaying stale sound.
  Unsupported builds report an error rather than silently switching transport.

Bandwidth below is **per viewer**, not a guaranteed link-speed limit:

- WebRTC video targets 2 Mbit/s (0.25 MB/s) for Native and 8 Mbit/s (1 MB/s)
  for the enhanced width limit, plus 96 kbit/s Opus and transport overhead.
  Budget roughly 0.3 MB/s or 1.1 MB/s respectively, with extra capacity for
  Wi-Fi overhead, retransmissions, and keyframe peaks.
- WebSocket bandwidth varies with JPEG complexity and delivered FPS:
  `JPEG bytes/frame * FPS + PCM bytes/second`. At 44.1 kHz stereo i16, PCM
  contributes about 176 kB/s even when muted in the viewer.
  For example, 50 kB JPEGs at 60 FPS need about 3.18 MB/s (25.4 Mbit/s)
  including PCM, before protocol overhead. This is an example, not a measured
  Flipper One result. Slow networks drop frames instead of growing queues.

Expect roughly tens to low hundreds of milliseconds on a healthy LAN, depending
on the device, game, codec, browser, and TV processing. These are expectations,
not measured Flipper One guarantees. Enable the TV's game mode and prefer
Ethernet or uncongested 5 GHz Wi-Fi. The WebSocket indicator estimates capture
age after clock calibration; the WebRTC indicator shows decoder FPS and
average jitter-buffer delay over the last approximately two seconds,
**not** true end-to-end latency. Its minimum/target values, selected-connection
RTT, network jitter, recent packet loss, decode time, and negotiated RTP / JS
hint support help distinguish network stalls from receiver buffering.
Unsupported statistics are shown as `n/a`, not zero. Diagnostics occupy a fixed
two-line area below the buttons, so updates do not move the controls. On narrow
screens, scroll this area (or focus it and use the arrow keys) to read the rest;
hovering also shows the full report.

After updating the app, **reload the TV/browser page too**. Automatic WebSocket
or WebRTC reconnection does not replace the JavaScript in an already-open page.
If playback is immediate on the host browser but the TV's buffer keeps growing,
compare wired Ethernet with Wi-Fi and disable TV motion interpolation / enable
game mode where available. Increasing the stream resolution or bitrate is not
a remedy for growing latency and can worsen congestion.

Headless audio scheduling regression tests require Node.js 18 or newer and no
npm dependencies: `node --test src/web_cast/viewer.test.cjs`.

### LAN and Host AP

LAN binds to available interfaces and discovers local IPv4 viewer addresses.
Use `PS1_CAST_BIND` to restrict the bind interface, or `PS1_CAST_ADVERTISE_IP`
to explicitly advertise a reachable address behind Docker/NAT. See
[configuration](CONFIGURATION.md#remote-screen-runtime-settings).

Host AP is Linux-only and requires NetworkManager (`nmcli`), an AP-capable
Wi-Fi interface, and authorization to manage it. Supply
`PS1_CAST_AP_INTERFACE`, `PS1_CAST_AP_SSID`, and `PS1_CAST_AP_PASSWORD` before
launching. The WPA2 password must be ASCII, 8–63 bytes; the SSID is 1–32 bytes.
No default password is embedded or printed. A temporary uniquely named
connection is created, auto-connect is disabled, and that connection alone is
deleted on teardown. Existing connection profiles are not deleted or edited,
but activating a hotspot on a shared Wi-Fi radio can disconnect its LAN link.
NetworkManager decides how to reactivate the previous connection afterward.
Teardown runs off the UI thread so local gameplay resumes immediately; another
remote launch is held until the previous server/hotspot has finished stopping.

Host AP is explicitly unavailable in Docker or non-Linux previews; the app
does not request elevated privileges or silently fall back to LAN.
For connection issues, check the host firewall, guest-network/AP client
isolation, and whether the TV and device are on the same reachable network.
