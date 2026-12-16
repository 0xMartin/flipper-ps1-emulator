<p align="center">
  <img src="doc/img/title.png" alt="FlipStation 1" width="100%">
</p>

<p align="center">Unofficial PlayStation 1 emulator frontend for Flipper One</p>

<p align="center">
  <a href="https://github.com/0xMartin/flipper-ps1-emulator/actions/workflows/ci.yml"><img src="https://github.com/0xMartin/flipper-ps1-emulator/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/0xMartin/flipper-ps1-emulator/releases/latest"><img src="https://img.shields.io/github/v/release/0xMartin/flipper-ps1-emulator?display_name=tag" alt="Latest release"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/language-Rust-orange?logo=rust" alt="Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License"></a>
</p>

<p align="center"><sub>Uses the libretro interface also used by RetroArch, with an external PCSX-ReARMed core.</sub></p>

FlipStation 1 is an unofficial, community-made app that brings a
controller-friendly PS1 game library and emulator frontend to Flipper One.
Browse games, configure controls and display options, and manage per-game
saves from the device's compact interface. The emulator core, BIOS files, and
games are supplied separately and are not included.

<p align="center">
  <img src="doc/img/menu_and_game.png" alt="FlipStation 1 game library and in-game display" width="100%">
</p>



> [!WARNING]
> The application has only been tested in the Docker-based preview so far.
> It has not yet been tested on a physical Flipper One device.

See the [FlipStation 1 video test](https://youtu.be/vWg6OyE4HEo) for a short
demonstration.

## Play on Remote Screen

Casts full-color gameplay and audio to an embedded
TV/browser viewer while Flipper One displays live controller diagnostics and
system telemetry. Standard builds include both transports: WebRTC (H.264/Opus
over local UDP/RTP) is the default selection, and WebSocket is a compatibility
fallback.
Choose LAN or a Linux NetworkManager Host AP.
Choose native or enhanced 2x rendering. Back saves and stops the game and stream,
then returns to remote setup with the selected options retained.
See [remote-screen usage](doc/USAGE.md#play-on-remote-screen) and
[opt-in Docker LAN testing](doc/DOCKER.md#remote-screen-lan-testing).

<p align="center">
  <img src="doc/img/remote_screen_play.png" alt="Remote screen playing" width="67%">
  <img src="doc/img/remote_screen.gif" alt="Remote screen" width="27%">
</p>

> [!NOTE]
> **Why WebRTC?** Unlike AirPlay, Chromecast, or Miracast, it needs no special TV apps, dongles, or vendor support and WebRTC keeps game lag much lower than standard video casting. Together with the WebSocket fallback, it works right in the built-in browser of almost any TV (including older models) or monitor with a browser.

## Build and preview

```sh
./scripts/flipper --build
./scripts/flipper --emulator
```

The first command tests and builds the ARM64 AppImage. The second builds the
app and launches a local FlipCTL preview in Docker.

> [!WARNING]
> The Docker preview workflow has currently been tested only on macOS with
> Apple Silicon (ARM64). Linux hosts are supported but not yet verified; see
> the [Linux notes](doc/BUILDING.md#linux-hosts).

## Documentation

- __[Installing games, controls, and saves](doc/USAGE.md)__
- [Building the app and using the launcher](doc/BUILDING.md)
- [Docker emulator and preview](doc/DOCKER.md)
- [Build and OS configuration](doc/CONFIGURATION.md)
- [Troubleshooting](doc/TROUBLESHOOTING.md)

## Contributing

Pull requests are welcome. Please read the [contribution guide](CONTRIBUTING.md)
before submitting changes.

## License

> [!NOTE]
> This repository contains only the FlipStation 1 application and its frontend
> for the PCSX-ReARMed core. The core itself, PlayStation BIOS files, and
> games are not included. Obtain them separately and ensure you have the
> necessary rights to use them.

Released under the [MIT License](LICENSE).

**Author:** [0xM4R71N](https://github.com/0xMartin)
