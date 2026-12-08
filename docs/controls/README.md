# Controls

[Project overview](../../README.md) ·
[Setup and usage](../setup/README.md) ·
[Implementation](../implementation/README.md) ·
[Examples](../examples/README.md)

## FlipCTL

These are FlipCTL's forwarded Wayland keys; the physical device has not yet
been tested. In the browser, enable **Show controls** to see key labels.

| Flipper input | Browser key | PS1 control |
| --- | --- | --- |
| D-pad | arrows | D-pad |
| Ok | Enter | Cross |
| Esc | Z | Square |
| View | X | Circle |
| Edit | V | Triangle |
| Run | B | Start |
| PTT + Esc | A + Z | L1 |
| PTT + View | A + X | R1 |
| PTT + Edit | A + V | L2 |
| PTT + Ok | A + Enter | R2 |
| PTT + Run | A + B | Select |
| Back | Backspace | Clean exit and save |
| App Switcher | Tab | FlipCTL app switcher |

Hold PTT while pressing the other button. Power is reserved. The touchpad and
analog sticks are not mapped. Focus loss releases held buttons.

The experimental Rust preview uses the same mapping while playing. Back saves
and returns to Games; after a save error, Back retries and Esc returns to Games
without saving. In Games, Up/Down selects a title, Ok/Run launches it, and
Back/Esc quits the preview.

<details>
<summary>Desktop simulator controls (macOS / Linux, SDL2)</summary>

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
| Escape | Close the settings dialog, or exit and save when it is closed |

### Simulator menu

Click the bar above the image:

| Button | Effect |
| --- | --- |
| `4X SIZE` / `1X SIZE` | Toggle the game image between 4× and 1× |
| `AMBER` / `MONO` | Toggle amber and raw monochrome palettes |
| `DISPLAY` | Open display pipeline settings |
| `EXIT` | Clean exit; saves supported state and SRAM |

In `DISPLAY`, click `-` or `+` to adjust gamma, contrast, brightness and
sharpening. `SAVE` applies the values to subsequent frames and saves them to the
active display configuration file. `CANCEL` or Escape discards the edits.
The game continues running while the dialog is open, but gameplay input is
disabled until it closes. Menu clicks do not operate the virtual touchpad.

The simulator starts at 4×. The game image is 256×144 in 1× mode; the menu
adds 18 pixels above it, making the window content 256×162. At 4× the image is
1024×576 and the window content is 1024×648. Physical size depends on OS display
scaling and does not reproduce the physical dimensions of the Flipper display.

Closing the window, Ctrl-C/SIGINT or SIGTERM also triggers a clean exit; see
[saves and exit](../setup/README.md#saves-and-exit).

These bindings are a desktop approximation for development. They are not a
confirmed mapping for the final hardware.

</details>
