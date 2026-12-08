# Examples and gallery

[Project overview](../../README.md) ·
[Setup and usage](../setup/README.md) ·
[Controls](../controls/README.md) ·
[Implementation](../implementation/README.md)

## FlipCTL preview

MediEvil reached its title screen and new-game sequence through FlipCTL on
Debian ARM64 in Docker Desktop on Apple Silicon, using PCSX-ReARMed
`r26l-178-g7392607` and the default display tuning. Start and Cross were tested
through the browser; this does not establish full gameplay, sound, performance,
or physical-device compatibility. See [FlipCTL setup](../setup/README.md#flipctl-app-linux-arm64)
and [controls](../controls/README.md#flipctl).

| FlipCTL 1 | FlipCTL 2 | FlipCTL 3 |
| --- | --- | --- |
| ![MediEvil in the FlipCTL preview, gameplay](../img/img-4.png) | ![MediEvil in the FlipCTL preview, cave scene](../img/img-5.png) | ![MediEvil in the FlipCTL preview, New Game menu](../img/img-6.png) |

These images show the FlipCTL preview of the Flipper One interface running in
Docker, not photographs of a physical device.

## Physical Flipper One tests

No physical hardware test images are available yet. This section is reserved
for real display photographs and test results.

<details>
<summary>Desktop SDL2 simulator screenshots</summary>

## SDL2 simulator

These are simulator screenshots, not photographs of a physical Flipper One.
The output represents the 256×144, 64-level grayscale pipeline displayed in
the desktop simulator.

| Screenshot 1 | Screenshot 2 | Screenshot 3 |
| --- | --- | --- |
| ![Flipper One desktop simulator screenshot 1](../img/img-1.png) | ![Flipper One desktop simulator screenshot 2](../img/img-2.png) | ![Flipper One desktop simulator screenshot 3](../img/img-3.png) |

See the [desktop setup](../setup/README.md#1-install-build-dependencies) to
reproduce a simulator run.
Screenshots alone do not establish performance, complete gameplay compatibility
or physical display quality.

</details>

## Adding new images

Store screenshots and future hardware photographs in [docs/img/](../img/).
Reference them here with relative Markdown image links. Prefer descriptive
filenames, such as `sim-medievil-amber.png` or
`flipper-medievil-display.jpg`, for new images.

For each new result, record:

- Simulator screenshot or real hardware photograph.
- Game, core and core version.
- OS/CPU for simulator runs, or hardware/firmware revision for device tests.
- Display tuning and amber/monochrome palette.
- What was tested and any known issues; include measured FPS only when measured.

Keep simulator and physical hardware results in their respective sections.
