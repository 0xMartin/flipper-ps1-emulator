//! Per-game FlipCTL key mapping for the libretro digital controller.

use flipctl_app::Key;

/// A physical FlipCTL key that can be bound to a libretro control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PhysicalKey {
    /// D-pad up.
    Up,
    /// D-pad down.
    Down,
    /// D-pad left.
    Left,
    /// D-pad right.
    Right,
    /// Center/confirm key.
    Ok,
    /// Escape key.
    Escape,
    /// View key.
    View,
    /// Edit key.
    Edit,
    /// Run key.
    Run,
}

impl PhysicalKey {
    /// Physical keys in the stable order used by profile files.
    const ALL: [Self; 9] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Ok,
        Self::Escape,
        Self::View,
        Self::Edit,
        Self::Run,
    ];

    /// Converts a FlipCTL key to a bindable physical key.
    pub fn from_key(key: Key) -> Option<Self> {
        match key {
            Key::Up => Some(Self::Up),
            Key::Down => Some(Self::Down),
            Key::Left => Some(Self::Left),
            Key::Right => Some(Self::Right),
            Key::Ok => Some(Self::Ok),
            Key::Escape => Some(Self::Escape),
            Key::View => Some(Self::View),
            Key::Edit => Some(Self::Edit),
            Key::Run => Some(Self::Run),
            _ => None,
        }
    }

    /// Returns the stable numeric identifier used to store this key.
    fn index(self) -> u8 {
        self as u8
    }

    /// Resolves a stable numeric identifier from a profile file.
    fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(usize::from(index)).copied()
    }

    /// Returns the physical key's held-state bit.
    fn mask(self) -> u16 {
        1_u16 << self.index()
    }

    /// Returns a concise label suitable for the menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Ok => "OK",
            Self::Escape => "Esc",
            Self::View => "View",
            Self::Edit => "Edit",
            Self::Run => "Run",
        }
    }
}

/// One physical key assignment, optionally active while PTT is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    /// Physical key assigned to the libretro control.
    pub key: PhysicalKey,
    /// Whether PTT must be held along with `key`.
    pub ptt: bool,
}

/// Configurable bindings for the sixteen standard libretro joypad controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputLayout {
    bindings: [Option<Binding>; 16],
}

impl Default for InputLayout {
    /// Creates the original FlipCTL mapping, including its PTT modifier layer.
    fn default() -> Self {
        let mut bindings = [None; 16];
        bindings[0] = Some(Binding {
            key: PhysicalKey::Ok,
            ptt: false,
        });
        bindings[1] = Some(Binding {
            key: PhysicalKey::Escape,
            ptt: false,
        });
        bindings[2] = Some(Binding {
            key: PhysicalKey::Run,
            ptt: true,
        });
        bindings[3] = Some(Binding {
            key: PhysicalKey::Run,
            ptt: false,
        });
        bindings[4] = Some(Binding {
            key: PhysicalKey::Up,
            ptt: false,
        });
        bindings[5] = Some(Binding {
            key: PhysicalKey::Down,
            ptt: false,
        });
        bindings[6] = Some(Binding {
            key: PhysicalKey::Left,
            ptt: false,
        });
        bindings[7] = Some(Binding {
            key: PhysicalKey::Right,
            ptt: false,
        });
        bindings[8] = Some(Binding {
            key: PhysicalKey::View,
            ptt: false,
        });
        bindings[9] = Some(Binding {
            key: PhysicalKey::Edit,
            ptt: false,
        });
        bindings[10] = Some(Binding {
            key: PhysicalKey::Escape,
            ptt: true,
        });
        bindings[11] = Some(Binding {
            key: PhysicalKey::View,
            ptt: true,
        });
        bindings[12] = Some(Binding {
            key: PhysicalKey::Edit,
            ptt: true,
        });
        bindings[13] = Some(Binding {
            key: PhysicalKey::Ok,
            ptt: true,
        });
        Self { bindings }
    }
}

impl InputLayout {
    /// Returns the assigned key for one zero-based libretro joypad button.
    pub fn binding(&self, button: usize) -> Option<Binding> {
        self.bindings.get(button).copied().flatten()
    }

    /// Sets or clears one zero-based libretro joypad button assignment.
    ///
    /// Assigning a binding clears the same key and PTT combination from other
    /// controls. An invalid button index leaves the layout unchanged.
    pub fn set_binding(&mut self, button: usize, binding: Option<Binding>) -> Result<(), String> {
        if button >= self.bindings.len() {
            return Err(format!("invalid libretro button index: {button}"));
        }
        if let Some(binding) = binding {
            for slot in &mut self.bindings {
                if *slot == Some(binding) {
                    *slot = None;
                }
            }
        }
        self.bindings[button] = binding;
        Ok(())
    }

    /// Returns a human-readable assignment for one libretro button.
    pub fn binding_label(&self, button: usize) -> String {
        match self.binding(button) {
            Some(binding) if binding.ptt => format!("PTT+{}", binding.key.label()),
            Some(binding) => binding.key.label().into(),
            None => "Unbound".into(),
        }
    }

    /// Encodes all button assignments in a stable comma-separated format.
    pub fn encode(&self) -> String {
        self.bindings
            .iter()
            .map(|binding| match binding {
                None => "-".into(),
                Some(binding) if binding.ptt => format!("m{}", binding.key.index()),
                Some(binding) => binding.key.index().to_string(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Decodes the stable comma-separated binding format used by profiles.
    pub fn decode(encoded: &str) -> Result<Self, String> {
        let fields = encoded.split(',').collect::<Vec<_>>();
        if fields.len() != 16 {
            return Err(format!(
                "expected 16 input bindings, found {}",
                fields.len()
            ));
        }
        let mut bindings = [None; 16];
        for (button, field) in fields.into_iter().enumerate() {
            if field == "-" {
                continue;
            }
            let (ptt, value) = match field.strip_prefix('m') {
                Some(value) => (true, value),
                None => (false, field),
            };
            let index = value
                .parse::<u8>()
                .map_err(|error| format!("invalid input binding '{field}': {error}"))?;
            let key = PhysicalKey::from_index(index)
                .ok_or_else(|| format!("invalid physical key index in binding '{field}'"))?;
            bindings[button] = Some(Binding { key, ptt });
        }
        Ok(Self { bindings })
    }
}

/// Display labels for the sixteen standard libretro joypad controls.
pub const BUTTON_LABELS: [&str; 16] = [
    "Cross (B)",
    "Square (Y)",
    "Select",
    "Start",
    "Up",
    "Down",
    "Left",
    "Right",
    "Circle (A)",
    "Triangle (X)",
    "L1",
    "R1",
    "L2",
    "R2",
    "L3",
    "R3",
];

/// Tracks physical button state and short taps across libretro frames.
pub struct Buttons {
    held: u16,
    pending: u16,
    layout: InputLayout,
}

impl Buttons {
    /// Creates button state using the supplied per-game input layout.
    pub fn with_layout(layout: InputLayout) -> Self {
        Self {
            held: 0,
            pending: 0,
            layout,
        }
    }

    /// Updates one physical key's held state and remembers newly pressed buttons.
    ///
    /// `key` is the physical FlipCTL key, and `down` is true on press and false
    /// on release.
    pub fn update(&mut self, key: Key, down: bool) {
        let previous = self.joypad();
        let mask = if key == Key::Ptt {
            1_u16 << 9
        } else if let Some(key) = PhysicalKey::from_key(key) {
            key.mask()
        } else {
            return;
        };
        if down {
            self.held |= mask;
        } else {
            self.held &= !mask;
        }
        self.pending |= self.joypad() & !previous;
    }

    /// Returns the current joypad state, retaining presses too brief for a frame.
    pub fn consume(&mut self) -> u16 {
        // Preserve taps that begin and end between two libretro frames.
        let value = self.joypad() | self.pending;
        self.pending = 0;
        value
    }

    /// Returns currently held libretro controls without consuming pending taps.
    pub fn pressed(&self) -> u16 {
        self.joypad()
    }

    /// Clears held and pending button state.
    pub fn clear(&mut self) {
        self.held = 0;
        self.pending = 0;
    }

    /// Maps physical held buttons to the libretro joypad bit mask.
    fn joypad(&self) -> u16 {
        let ptt_held = self.held & (1_u16 << 9) != 0;
        let mut result = 0_u16;
        for (button, binding) in self.layout.bindings.iter().enumerate() {
            let Some(binding) = binding else {
                continue;
            };
            if self.held & binding.key.mask() == 0 {
                continue;
            }
            let has_modified_binding = self
                .layout
                .bindings
                .iter()
                .flatten()
                .any(|candidate| candidate.key == binding.key && candidate.ptt);
            if binding.ptt && !ptt_held || !binding.ptt && ptt_held && has_modified_binding {
                continue;
            }
            result |= 1 << button;
        }
        result
    }
}

impl Default for Buttons {
    /// Creates input state with the default FlipCTL key layout.
    fn default() -> Self {
        Self::with_layout(InputLayout::default())
    }
}

#[cfg(test)]
/// Tests for physical-to-libretro button mapping and tap retention.
mod tests {
    use super::*;

    #[test]
    fn maps_and_releases_buttons_and_modifier() {
        let mut keys = Buttons::default();
        keys.update(Key::Up, true);
        assert_eq!(keys.consume(), 1 << 4);
        keys.update(Key::Ok, true);
        assert_eq!(keys.consume(), (1 << 4) | 1);
        keys.update(Key::Ptt, true);
        assert_eq!(keys.consume(), (1 << 4) | (1 << 13));
        keys.update(Key::Ok, false);
        keys.update(Key::Ptt, false);
        assert_eq!(keys.consume(), 1 << 4);
        keys.update(Key::Up, false);
        assert_eq!(keys.consume(), 0);
    }

    #[test]
    fn retains_a_short_press_until_the_next_frame() {
        let mut keys = Buttons::default();
        keys.update(Key::Ok, true);
        keys.update(Key::Ok, false);
        assert_eq!(keys.consume(), 1);
        assert_eq!(keys.consume(), 0);
        keys.update(Key::Up, true);
        keys.clear();
        assert_eq!(keys.consume(), 0);
    }

    #[test]
    fn face_button_labels_match_the_libretro_inputs_sent_to_the_core() {
        let layout = InputLayout::decode(&InputLayout::default().encode()).unwrap();
        for (label, key, expected_id) in [
            ("Cross (B)", Key::Ok, 0),
            ("Square (Y)", Key::Escape, 1),
            ("Circle (A)", Key::View, 8),
            ("Triangle (X)", Key::Edit, 9),
        ] {
            let button = BUTTON_LABELS
                .iter()
                .position(|&item| item == label)
                .unwrap();
            let mut keys = Buttons::with_layout(layout);
            keys.update(key, true);
            assert_eq!(button, expected_id, "{label}");
            assert_eq!(keys.consume(), 1 << button, "{label}");
        }
    }

    #[test]
    fn uses_per_game_bindings_and_round_trips_them() {
        let mut layout = InputLayout::default();
        layout.set_binding(8, None).unwrap();
        layout
            .set_binding(
                0,
                Some(Binding {
                    key: PhysicalKey::View,
                    ptt: false,
                }),
            )
            .unwrap();
        assert_eq!(InputLayout::decode(&layout.encode()).unwrap(), layout);

        let mut keys = Buttons::with_layout(layout);
        keys.update(Key::View, true);
        assert_eq!(keys.consume(), 1);
    }

    #[test]
    fn assigning_a_binding_unbinds_its_previous_control_but_keeps_other_layer() {
        let mut layout = InputLayout::default();
        let plain = Binding {
            key: PhysicalKey::Ok,
            ptt: false,
        };
        let modified = Binding {
            key: PhysicalKey::Ok,
            ptt: true,
        };
        layout.set_binding(8, Some(plain)).unwrap();
        assert_eq!(layout.binding(0), None);
        assert_eq!(layout.binding(8), Some(plain));
        assert_eq!(layout.binding(13), Some(modified));

        layout.set_binding(9, Some(modified)).unwrap();
        assert_eq!(layout.binding(13), None);
        assert_eq!(layout.binding(9), Some(modified));
        assert_eq!(layout.binding(8), Some(plain));
        assert_eq!(InputLayout::decode(&layout.encode()).unwrap(), layout);

        layout.set_binding(9, Some(modified)).unwrap();
        layout.set_binding(0, None).unwrap();
        assert_eq!(layout.binding(9), Some(modified));
        let before = layout;
        assert!(layout.set_binding(16, Some(plain)).is_err());
        assert_eq!(layout, before);
    }

    #[test]
    fn rejects_invalid_saved_binding_layouts() {
        assert!(InputLayout::decode("0,1").is_err());
        assert!(InputLayout::decode("9,-,-,-,-,-,-,-,-,-,-,-,-,-,-,-").is_err());
    }
}
