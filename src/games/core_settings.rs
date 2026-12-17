//! Persistent global emulator settings shared by every game.

use super::save;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One selectable global setting and its persisted values.
pub struct Setting {
    /// Stable field name used in the settings file.
    pub id: &'static str,
    /// Menu label.
    pub label: &'static str,
    /// Persisted value and menu label for each choice, in menu order.
    pub choices: &'static [(&'static str, &'static str)],
    /// Index of the choice used when the setting has never been changed.
    pub default: usize,
    /// One-sentence explanation shown by the Help soft key.
    pub help: &'static str,
}

const OFF_ON: &[(&str, &str)] = &[("disabled", "Off"), ("enabled", "On")];

/// Every global setting in menu order.
///
/// Persisted values match the pcsx_rearmed core option values they map to, and
/// defaults match the core's own defaults so unchanged settings are not sent.
pub const SETTINGS: [Setting; 8] = [
    Setting {
        id: "boot_logo",
        label: "BIOS boot logo",
        choices: OFF_ON,
        default: 0,
        help: "Plays the PS1 boot animation when a new session starts. Needs a real BIOS file.",
    },
    Setting {
        id: "bios",
        label: "BIOS",
        choices: &[("auto", "Auto"), ("HLE", "HLE")],
        default: 0,
        help: "Auto uses a BIOS from the system folder. HLE uses the core's built-in replacement.",
    },
    Setting {
        id: "region",
        label: "Region",
        choices: &[("auto", "Auto"), ("NTSC", "NTSC"), ("PAL", "PAL")],
        default: 0,
        help: "Auto follows the game. NTSC runs at 60 Hz and PAL at 50 Hz.",
    },
    Setting {
        id: "turbo_cd",
        label: "Turbo CD loading",
        choices: OFF_ON,
        default: 0,
        help: "Much shorter loading screens. Some games may crash with it on.",
    },
    Setting {
        id: "frameskip",
        label: "Frameskip",
        choices: &[("0", "Off"), ("1", "1"), ("2", "2"), ("3", "3")],
        default: 0,
        help: "Skips up to this many frames when the emulation is too slow.",
    },
    Setting {
        id: "interpolation",
        label: "Sound interpolation",
        choices: &[
            ("simple", "Simple"),
            ("gaussian", "Gaussian"),
            ("cubic", "Cubic"),
            ("off", "Off"),
        ],
        default: 0,
        help: "Sound resampling quality. Off is the fastest, Cubic the smoothest.",
    },
    Setting {
        id: "reverb",
        label: "Audio reverb",
        choices: OFF_ON,
        default: 1,
        help: "The PS1 reverb effect. Turning it off saves CPU time.",
    },
    Setting {
        id: "show_fps",
        label: "Show FPS",
        choices: OFF_ON,
        default: 0,
        help: "Shows the rendered frame rate in the top-right corner while playing.",
    },
];

/// Core option key for each setting index, or `None` for host-side settings.
const CORE_KEYS: [Option<&str>; SETTINGS.len()] = [
    Some("pcsx_rearmed_show_bios_bootlogo"),
    Some("pcsx_rearmed_bios"),
    Some("pcsx_rearmed_region"),
    Some("pcsx_rearmed_cd_turbo"),
    None,
    Some("pcsx_rearmed_spu_interpolation"),
    Some("pcsx_rearmed_spu_reverb"),
    None,
];

const FRAMESKIP: usize = 4;
const SHOW_FPS: usize = 7;

/// Selected choice index for each entry of [`SETTINGS`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CoreSettings {
    values: [usize; SETTINGS.len()],
}

impl Default for CoreSettings {
    /// Selects each setting's default choice.
    fn default() -> Self {
        Self {
            values: SETTINGS.map(|setting| setting.default),
        }
    }
}

impl CoreSettings {
    /// Loads the settings file, using defaults when it or a field is missing.
    pub fn load(path: &Path) -> Result<Self, String> {
        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => {
                return Err(format!("cannot read settings {}: {error}", path.display()));
            }
        };
        let mut fields = HashMap::new();
        for line in contents.lines() {
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("invalid settings entry in {}", path.display()))?;
            if fields.insert(key, value).is_some() {
                return Err(format!(
                    "duplicate settings field '{key}' in {}",
                    path.display()
                ));
            }
        }
        if fields.remove("version") != Some("1") {
            return Err(format!(
                "unsupported settings version in {}",
                path.display()
            ));
        }
        let mut settings = Self::default();
        for (index, setting) in SETTINGS.iter().enumerate() {
            if let Some(value) = fields.remove(setting.id) {
                settings.values[index] = setting
                    .choices
                    .iter()
                    .position(|(choice, _)| *choice == value)
                    .ok_or_else(|| {
                        format!(
                            "invalid '{}' setting in {}: {value}",
                            setting.id,
                            path.display()
                        )
                    })?;
            }
        }
        if let Some(key) = fields.keys().next() {
            return Err(format!(
                "unknown settings field '{key}' in {}",
                path.display()
            ));
        }
        Ok(settings)
    }

    /// Atomically writes these settings to `path`.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut contents = String::from("version=1\n");
        for (index, setting) in SETTINGS.iter().enumerate() {
            contents.push_str(setting.id);
            contents.push('=');
            contents.push_str(setting.choices[self.values[index]].0);
            contents.push('\n');
        }
        save::write_atomic(path, contents.as_bytes())
            .map_err(|error| format!("cannot write settings {}: {error}", path.display()))
    }

    /// Returns the selected choice index of setting `index`.
    pub fn value(&self, index: usize) -> usize {
        self.values[index]
    }

    /// Selects choice `value` of setting `index`, clamped to its last choice.
    pub fn set(&mut self, index: usize, value: usize) {
        self.values[index] = value.min(SETTINGS[index].choices.len() - 1);
    }

    /// Whether the emulator should overlay its measured frame rate.
    pub fn show_fps(&self) -> bool {
        self.values[SHOW_FPS] == 1
    }

    /// Returns the core option overrides for every non-default setting.
    pub fn core_options(&self) -> Vec<(String, String)> {
        let mut options = Vec::new();
        for (index, key) in CORE_KEYS.iter().enumerate() {
            if let Some(key) = key
                && self.values[index] != SETTINGS[index].default
            {
                let value = SETTINGS[index].choices[self.values[index]].0;
                options.push(((*key).into(), value.into()));
            }
        }
        if self.values[FRAMESKIP] != SETTINGS[FRAMESKIP].default {
            options.push((
                "pcsx_rearmed_frameskip_type".into(),
                "fixed_interval".into(),
            ));
            options.push((
                "pcsx_rearmed_frameskip_interval".into(),
                SETTINGS[FRAMESKIP].choices[self.values[FRAMESKIP]].0.into(),
            ));
        }
        options
    }
}

/// Returns the global settings file stored in the save directory.
pub fn settings_path(saves_directory: &Path) -> PathBuf {
    saves_directory.join(".core.settings")
}

#[cfg(test)]
/// Tests settings persistence and core option mapping.
mod tests {
    use super::*;

    #[test]
    fn defaults_send_no_core_options_and_changes_round_trip() {
        let dir = std::env::temp_dir().join(format!("core-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = settings_path(&dir);
        assert_eq!(CoreSettings::load(&path).unwrap(), CoreSettings::default());
        assert!(CoreSettings::default().core_options().is_empty());

        let mut settings = CoreSettings::default();
        settings.set(0, 1);
        settings.set(FRAMESKIP, 2);
        settings.set(6, 0);
        settings.set(SHOW_FPS, 9);
        assert!(settings.show_fps());
        assert_eq!(
            settings.core_options(),
            [
                ("pcsx_rearmed_show_bios_bootlogo", "enabled"),
                ("pcsx_rearmed_spu_reverb", "disabled"),
                ("pcsx_rearmed_frameskip_type", "fixed_interval"),
                ("pcsx_rearmed_frameskip_interval", "2"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
        );
        settings.save(&path).unwrap();
        assert_eq!(CoreSettings::load(&path).unwrap(), settings);

        fs::write(&path, "version=1\nregion=MARS\n").unwrap();
        assert!(CoreSettings::load(&path).is_err());
        fs::write(&path, "version=1\nregion=PAL\n").unwrap();
        assert_eq!(CoreSettings::load(&path).unwrap().value(2), 2);
        fs::remove_dir_all(dir).unwrap();
    }
}
