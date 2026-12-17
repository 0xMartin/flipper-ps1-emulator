//! Persistent per-game input, display, and play-history settings.

use super::save;
use crate::emulation::display::{Pipeline, Settings};
use crate::emulation::input::InputLayout;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Persistent preferences and play history for one ROM path.
#[derive(Clone, Copy)]
pub struct GameProfile {
    /// Unix timestamp of the most recent launch.
    pub last_played: Option<u64>,
    /// Per-game controller bindings.
    pub input: InputLayout,
    /// Per-game image pipeline controls.
    pub display: Settings,
    /// Whether the game is pinned to the top of the library.
    pub favorite: bool,
}

impl Default for GameProfile {
    /// Creates a profile with the original input and display defaults.
    fn default() -> Self {
        Self {
            last_played: None,
            input: InputLayout::default(),
            display: Settings::default(),
            favorite: false,
        }
    }
}

impl GameProfile {
    /// Loads a profile file, returning defaults when no profile exists yet.
    pub fn load(path: &Path) -> Result<Self, String> {
        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("cannot read profile {}: {error}", path.display())),
        };

        let mut fields = HashMap::new();
        for line in contents.lines() {
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("invalid profile entry in {}", path.display()))?;
            if fields.insert(key, value).is_some() {
                return Err(format!(
                    "duplicate profile field '{key}' in {}",
                    path.display()
                ));
            }
        }
        if fields.get("version") != Some(&"1") {
            return Err(format!("unsupported profile version in {}", path.display()));
        }

        let last_played = match required(&fields, "last_played", path)? {
            "none" => None,
            value => Some(value.parse::<u64>().map_err(|error| {
                format!(
                    "invalid last-played timestamp in {}: {error}",
                    path.display()
                )
            })?),
        };
        let display = Settings {
            gamma: parse_setting(&fields, "gamma", path)?,
            contrast: parse_setting(&fields, "contrast", path)?,
            brightness: parse_setting(&fields, "brightness", path)?,
            sharpen: parse_setting(&fields, "sharpen", path)?,
        };
        Pipeline::new(display)
            .map_err(|error| format!("invalid display settings in {}: {error}", path.display()))?;
        let input = InputLayout::decode(required(&fields, "input", path)?)
            .map_err(|error| format!("invalid input layout in {}: {error}", path.display()))?;
        let favorite = match fields.get("favorite").copied() {
            None | Some("0") => false,
            Some("1") => true,
            Some(_) => return Err(format!("invalid favorite flag in {}", path.display())),
        };

        for key in fields.keys() {
            if !matches!(
                *key,
                "version"
                    | "last_played"
                    | "gamma"
                    | "contrast"
                    | "brightness"
                    | "sharpen"
                    | "input"
                    | "favorite"
            ) {
                return Err(format!(
                    "unknown profile field '{key}' in {}",
                    path.display()
                ));
            }
        }

        Ok(Self {
            last_played,
            input,
            display,
            favorite,
        })
    }

    /// Atomically writes this profile to `path`.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        Pipeline::new(self.display)
            .map_err(|error| format!("invalid display settings: {error}"))?;
        let last_played = self
            .last_played
            .map_or_else(|| "none".into(), |timestamp| timestamp.to_string());
        let contents = format!(
            "version=1\nlast_played={last_played}\ngamma={:.6}\ncontrast={:.6}\nbrightness={:.6}\nsharpen={:.6}\ninput={}\nfavorite={}\n",
            self.display.gamma,
            self.display.contrast,
            self.display.brightness,
            self.display.sharpen,
            self.input.encode(),
            u8::from(self.favorite),
        );
        save::write_atomic(path, contents.as_bytes())
            .map_err(|error| format!("cannot write profile {}: {error}", path.display()))
    }

    /// Stores the current Unix time as this game's latest launch time.
    pub fn mark_played(&mut self) -> Result<(), String> {
        self.last_played = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|error| format!("system clock is before the Unix epoch: {error}"))?
                .as_secs(),
        );
        Ok(())
    }

    /// Formats the last launch time as a concise relative label for the menu.
    pub fn last_played_label(&self) -> String {
        let Some(timestamp) = self.last_played else {
            return "Never".into();
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs());
        let elapsed = now.saturating_sub(timestamp);
        if elapsed < 60 {
            "Just now".into()
        } else if elapsed < 60 * 60 {
            format!("{} min ago", elapsed / 60)
        } else if elapsed < 24 * 60 * 60 {
            format!("{} hr ago", elapsed / (60 * 60))
        } else {
            format!("{} days ago", elapsed / (24 * 60 * 60))
        }
    }
}

/// Derives a private per-game profile path from its relative ROM path.
///
/// `rom` is the selected image, `roms_directory` anchors its identity, and
/// `saves_directory` stores the hidden `.profiles` tree.
pub fn profile_path(
    rom: &Path,
    roms_directory: &Path,
    saves_directory: &Path,
) -> Result<PathBuf, String> {
    let relative_rom = rom
        .strip_prefix(roms_directory)
        .map_err(|error| format!("ROM is outside its library directory: {error}"))?;
    if relative_rom
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("ROM path contains a non-normal path component".into());
    }
    let mut filename = OsString::from(
        relative_rom
            .file_name()
            .ok_or("ROM has no filename for its profile")?,
    );
    filename.push(".profile");
    let parent = relative_rom.parent().unwrap_or_else(|| Path::new(""));
    Ok(saves_directory
        .join(".profiles")
        .join(parent)
        .join(filename))
}

/// Looks up a required text field, reporting the profile path when absent.
fn required<'a>(
    fields: &'a HashMap<&str, &str>,
    key: &str,
    path: &Path,
) -> Result<&'a str, String> {
    fields
        .get(key)
        .copied()
        .ok_or_else(|| format!("missing profile field '{key}' in {}", path.display()))
}

/// Parses and validates one floating-point display setting.
fn parse_setting(fields: &HashMap<&str, &str>, key: &str, path: &Path) -> Result<f32, String> {
    required(fields, key, path)?
        .parse::<f32>()
        .map_err(|error| format!("invalid '{key}' setting in {}: {error}", path.display()))
}

#[cfg(test)]
/// Tests stable profile paths, profile persistence, and validation.
mod tests {
    use super::*;
    use crate::emulation::input::{Binding, PhysicalKey};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    /// Temporary directory removed when a profile test completes.
    struct TestDirectory(PathBuf);

    impl TestDirectory {
        /// Creates a unique temporary directory for profile tests.
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "flipctl-profile-{}-{}",
                std::process::id(),
                NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        /// Removes temporary profile data after the test.
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove test directory {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn profile_paths_are_stable_and_distinct_for_duplicate_rom_names() {
        let root = TestDirectory::new();
        let roms = root.0.join("roms");
        let saves = root.0.join("saves");
        let first = profile_path(&roms.join("One/Disc.cue"), &roms, &saves).unwrap();
        let second = profile_path(&roms.join("Two/Disc.cue"), &roms, &saves).unwrap();
        assert_eq!(first, saves.join(".profiles/One/Disc.cue.profile"));
        assert_ne!(first, second);
    }

    #[test]
    fn rejects_profile_paths_that_could_escape_the_profile_directory() {
        assert!(
            profile_path(
                Path::new("roms/../outside.cue"),
                Path::new("roms"),
                Path::new("saves")
            )
            .is_err()
        );
    }

    #[test]
    fn saves_and_loads_a_game_profile() {
        let root = TestDirectory::new();
        let path = root.0.join("game.profile");
        let mut expected = GameProfile {
            last_played: Some(1_234_567),
            favorite: true,
            ..Default::default()
        };
        expected.display.gamma = 1.2;
        expected
            .input
            .set_binding(
                0,
                Some(Binding {
                    key: PhysicalKey::View,
                    ptt: true,
                }),
            )
            .unwrap();

        expected.save(&path).unwrap();
        let actual = GameProfile::load(&path).unwrap();
        assert_eq!(actual.last_played, expected.last_played);
        assert!(actual.favorite);
        assert_eq!(actual.input, expected.input);
        assert_eq!(actual.input.binding(11), None);
        assert!((actual.display.gamma - expected.display.gamma).abs() < 0.00001);

        let mut reset = actual;
        reset.input = InputLayout::default();
        reset.save(&path).unwrap();
        let restored = GameProfile::load(&path).unwrap();
        assert_eq!(restored.input, InputLayout::default());
        assert_eq!(restored.last_played, Some(1_234_567));
        assert!((restored.display.gamma - 1.2).abs() < 0.00001);
    }

    #[test]
    fn rejects_corrupt_profiles_instead_of_silently_using_defaults() {
        let root = TestDirectory::new();
        let path = root.0.join("game.profile");
        fs::write(&path, "version=1\ngamma=NaN\n").unwrap();
        assert!(GameProfile::load(&path).is_err());
    }
}
