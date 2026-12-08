//! FlipCTL button mapping for the experimental digital controller.

use flipctl_app::Key;

#[derive(Default)]
pub struct Buttons {
    held: u16,
    pending: u16,
}

impl Buttons {
    pub fn update(&mut self, key: Key, down: bool) {
        let previous = self.joypad();
        let bit = match key {
            Key::Up => 0,
            Key::Down => 1,
            Key::Left => 2,
            Key::Right => 3,
            Key::Ok => 4,
            Key::Escape => 5,
            Key::View => 6,
            Key::Edit => 7,
            Key::Run => 8,
            Key::Ptt => 9,
            _ => return,
        };
        if down {
            self.held |= 1 << bit;
        } else {
            self.held &= !(1 << bit);
        }
        self.pending |= self.joypad() & !previous;
    }

    pub fn consume(&mut self) -> u16 {
        // Preserve taps that begin and end between two libretro frames.
        let value = self.joypad() | self.pending;
        self.pending = 0;
        value
    }

    pub fn clear(&mut self) {
        self.held = 0;
        self.pending = 0;
    }

    fn joypad(&self) -> u16 {
        let pressed = |bit: u32| self.held & (1_u16 << bit) != 0;
        let mut result = 0;
        for (physical, joypad) in [(0, 4), (1, 5), (2, 6), (3, 7)] {
            if pressed(physical) {
                result |= 1 << joypad;
            }
        }
        let modified = pressed(9);
        for (physical, normal, modified_id) in
            [(4, 0, 13), (5, 1, 10), (6, 8, 11), (7, 9, 12), (8, 3, 2)]
        {
            if pressed(physical) {
                result |= 1 << if modified { modified_id } else { normal };
            }
        }
        result
    }
}

#[cfg(test)]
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
}
