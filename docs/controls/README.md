# Controls

[Project overview](../../README.md) ·
[Setup and usage](../setup/README.md) ·
[Implementation](../implementation/README.md) ·
[Examples](../examples/README.md)

## Simulator (macOS / Linux, SDL2)

The simulator maps the keyboard and mouse/trackpad to a virtual PS1 controller.

### Buttons

| Simulator input | PS1 / virtual control |
| --- | --- |
| Arrow keys | D-pad |
| Z | Cross |
| X | Circle |
| A | Square |
| S | Triangle |
| Q / W | L1 / R1 |
| 1 / 2 | L2 / R2 |
| Enter | Start |
| Backspace | Select |

### Virtual touchpad

| Simulator input | Effect |
| --- | --- |
| Hold left mouse button and drag, or click and drag on a trackpad | Relative virtual touchpad; drives an 8-way D-pad and the left analog stick |
| Release the mouse button, or window loses focus | Virtual stick centers |

Dragging accumulates a virtual stick offset rather than tracking the absolute
cursor position. Movement inside the deadzone (default `0.2`, configurable with
`--deadzone`, range `[0,1)`) is ignored; beyond it, the offset is rescaled into
analog stick values and converted into one of eight digital directions.
Keyboard D-pad and touch directions combine. Whether a game reads the digital
or analog values depends on the core and game.

### Emulator hotkeys

| Key | Effect |
| --- | --- |
| F1 | Toggle amber / raw monochrome palette |
| F2 | Toggle 1× (256×144) / 4× (1024×576) simulator window |
| Escape | Clean exit; saves supported state and SRAM |

The simulator starts at 4×. The 1× mode displays one output pixel per SDL window
pixel; its physical size on the monitor depends on OS display scaling and does
not reproduce the physical dimensions of the Flipper One display.

Closing the window, Ctrl-C/SIGINT or SIGTERM also triggers a clean exit; see
[saves and exit](../setup/README.md#saves-and-exit).

These bindings are a desktop approximation for development. They are not a
confirmed mapping for the final hardware.

## Flipper One (physical hardware)

Not yet defined. The hardware backend is a nonfunctional scaffold, and the
final button/touchpad layout and FlipCTL input API are not yet available. This
section will document the real mapping (D-pad, bottom buttons, Back/App
Switcher, touchpad) once the hardware input interface is known and implemented.

| Flipper One input | PS1 / virtual control |
| --- | --- |
| _TBD_ | _TBD_ |
