# Installing and using FlipStation 1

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
`saves/flipstation1/`. See [configuration](CONFIGURATION.md) for path
overrides.

> [!TIP]
> Run `./scripts/flipper --emulator` to build and start the Docker preview.
> The workflow automatically mounts the repository's `roms/` and `system/`
> directories, plus `saves/`, into the emulated Flipper OS. It
> also mounts the configured PS1 core from `build/cores/`; no manual copying
> into the container is needed.

## Selecting and starting a game

Use the D-pad to select a game, then **OK** to open its game page, or **Run**
to play it straight away (same as **Continue**).
The launch check verifies that the core, game file, and recognized CUE track
references are available. It does not validate game contents or verify BIOS
authenticity. If a commonly named BIOS with a usual file size is not found,
the app warns that PCSX-ReARMed may use its less-compatible HLE BIOS; BIOS
detection is approximate.

- **Continue** restores both the game's SRAM and its last savestate.
- **Start New Session** asks for confirmation, then loads SRAM but does not
  restore the savestate. The old savestate is replaced the next time the game
  is saved.
- **Back** saves and returns to the game's page.

If several games share a filename stem, their saves are separated by their
relative ROM paths. Unique game filenames retain the existing root-level save
names. Per-game settings, favorites, and play history are stored under
`.profiles/` in the save directory. Global emulator settings are stored in
`.core.settings` in the save directory.

## Controls and settings

The soft buttons under the screen follow the Flipper conventions on every page:

- **Esc** (✕) opens the **main menu** (Settings, About, Quit) in the library,
  on the game page, and on the Remote Screen page. On other pages and in
  dialogs it goes back or cancels.
- The round **Back** button goes back one page (in the library it also opens
  the main menu).
- **View** (≡) shows help for the highlighted row. In the library it switches
  the view instead.
- **Edit** (⛶) opens options or resets the current page.
- **Run** (✓) runs the page's main action, usually **Play**.
- **OK** activates the highlighted row.

| Page | View | Edit | Run |
| --- | --- | --- | --- |
| Library | All / Favorites / Recent | Pin or unpin favorite | Play (Continue) |
| Game page | Help | Options: input layout or display settings | Play (Continue) |
| Remote Screen | Help | Reset remote options | Play remotely (Continue) |
| Input editor | Help | Clear binding | Capture key |
| Display settings | Help | Reset | Play (Continue) |
| Manage saves | Help | Delete saves... | Select |
| Settings | Help | Reset to defaults | Change value |

The library's **Favorites** view lists only pinned games and **Recent** lists
played games, most recent first. Favorites are marked with a star before the title and listed at the top of the
library; unpinning a game returns it to its normal position.

The **Settings** page, opened from the main menu, is shared by all games and
applies from their next launch. **Back** returns to the page it was opened
from:

| Setting | Choices | Notes |
| --- | --- | --- |
| BIOS boot logo | Off (default) / On | Plays the PS1 boot animation on a new session; needs a real BIOS. |
| BIOS | Auto / HLE | HLE uses the core's built-in BIOS replacement. |
| Region | Auto / NTSC / PAL | Forces the console region (60 or 50 Hz). |
| Turbo CD loading | Off / On | Shorter loading; some games may crash. |
| Frameskip | Off / 1 / 2 / 3 | Skips up to that many frames when emulation is too slow. |
| Sound interpolation | Simple / Gaussian / Cubic / Off | |
| Audio reverb | On (default) / Off | Off saves CPU time. |
| Show FPS | Off / On | Shows the rendered frame rate in the top-right corner. |

**Left**/**Right** or **OK** also changes the selected value. **About** in the
main menu shows the app name, version, author, and repository link.

The game page lists Continue, Start New Session, Play on Remote Screen, Test
layout, and Manage saves. Its **Options** soft button (**Edit**) opens the
per-game **Edit input layout** and **Display settings** pages. Select a
control in the input editor, press **OK** or **Run**, then press the physical
key to bind. Hold **PTT** while pressing a key to bind the modifier layer.
**Restore default layout** at the bottom of the list resets every binding after
a confirmation.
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

Open a game's page and select **Play on Remote Screen**. The setup page offers
**Continue** and **Start New Session** (normal save behavior), followed by
three selectors changed with left/right or OK:

- **Transport:** **WebRTC** (default) or **WebSocket**.
- **Network:** **LAN** (default) or **Host AP**.
- **Resolution:** **Native** (default) or **2x Enhanced**, PCSX ReARMed's
  real doubled internal rendering (typically 640x480). It sharpens 3D edges
  but not textures or 2D artwork, and costs CPU and bandwidth. Local play
  always uses native rendering.

After launching, open the displayed `http://IP:port/` in a TV or computer
browser on the same network. No internet connection is needed. The page is
view-only: it cannot send input or stop the game. **Enable audio** and **Full
screen** require a click (browser policy). Controls and connection statistics
stay visible until the picture starts, then appear when the pointer reaches
the bottom edge or a key is pressed. The viewer script avoids modern
JavaScript syntax, so WebSocket mode also works in older TV browsers such as
Panasonic Viera (Chrome 23); WebRTC needs a current browser.

If the page stays black (common with older TV browsers), open
`http://<address>/info`. The diagnostics page works without modern JavaScript
and lists the app version, transport, viewer count, the browser's user agent,
which browser features the viewer needs are missing, and a WebSocket
connection test. The viewer itself shows a visible error when its script
cannot run, and the device log records accepted and rejected viewers.

The Flipper screen shows the stream address, CPU load, battery and power
(`N/A` when unavailable, for example in Docker) above a live controller view.
**Back** saves, exits the game, stops the stream, and returns to the remote
setup menu. Closing the browser does not stop the game; reloading reconnects.

### Transport and latency

- **WebRTC** (recommended) sends H.264 video and Opus audio over UDP, with
  lost packets retransmitted and a minimal receiver buffer. It needs a browser
  with WebRTC H.264 support and, behind Docker/NAT, the UDP port published.
  Uses about 0.3 MB/s (Native) or 1.1 MB/s (2x) per viewer.
- **WebSocket** is a compatibility fallback sending JPEG frames and raw PCM
  over TCP. It works in more browsers but uses more bandwidth (several MB/s)
  and is more prone to stutter and audio gaps on Wi-Fi.

On a healthy LAN expect tens to low hundreds of milliseconds of latency,
depending largely on the TV. Enable the TV's game mode and prefer Ethernet or
uncongested 5 GHz Wi-Fi. The on-page statistics are diagnostics, not true
end-to-end latency. **After updating the app, reload the TV page** to load
the new viewer.

### LAN and Host AP

**LAN** serves the stream on the local network. Behind Docker/NAT set
`PS1_CAST_ADVERTISE_IP` to a reachable address; see
[configuration](CONFIGURATION.md#remote-screen-runtime-settings).

**Host AP** creates a temporary Wi-Fi hotspot (Linux with NetworkManager
`nmcli` only; unavailable in Docker). Set `PS1_CAST_AP_INTERFACE`,
`PS1_CAST_AP_SSID`, and `PS1_CAST_AP_PASSWORD` (WPA2, 8–63 ASCII characters)
before launching. The hotspot is removed when the stream stops; existing
connection profiles are not modified, though a shared Wi-Fi radio may
temporarily leave its LAN.

If the TV cannot connect, check the host firewall, guest-network/AP client
isolation, and that both devices are on the same network.
