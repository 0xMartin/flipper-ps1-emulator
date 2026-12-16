//! Save file naming and atomic file replacement.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// Paths to an emulator's SRAM and serialized-state save files.
pub struct SavePaths {
    /// Battery-backed RAM or memory-card save file.
    pub sram: PathBuf,
    /// Serialized emulator-state file.
    pub state: PathBuf,
}

impl SavePaths {
    /// Derives save paths from the ROM and save directory layout.
    ///
    /// Unique names use the ROM stem; duplicate names preserve relative ROM
    /// directories. A ROM outside `roms_directory` is rejected.
    ///
    /// `rom` is the selected image, `roms_directory` is the library root,
    /// `directory` is the save root, and `save_name_is_unique` controls whether
    /// the legacy stem-only naming scheme is safe to use.
    pub fn new(
        rom: &Path,
        roms_directory: &Path,
        directory: &Path,
        save_name_is_unique: bool,
    ) -> Result<Self, String> {
        let relative_rom = rom
            .strip_prefix(roms_directory)
            .map_err(|error| format!("ROM is outside its library directory: {error}"))?;
        if relative_rom
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err("ROM path contains a non-normal path component".into());
        }
        let path = |extension: &str| -> Result<PathBuf, String> {
            let mut name = if save_name_is_unique {
                OsString::from(rom.file_stem().ok_or("ROM has no filename")?)
            } else {
                OsString::from(relative_rom.file_name().ok_or("ROM has no filename")?)
            };
            name.push(extension);
            let parent = if save_name_is_unique {
                directory.to_path_buf()
            } else {
                directory.join(relative_rom.parent().unwrap_or_else(|| Path::new("")))
            };
            Ok(parent.join(name))
        };
        Ok(Self {
            sram: path(".srm")?,
            state: path(".state")?,
        })
    }
}

/// Reads an optional save only when it exists and has the exact expected size.
///
/// Missing files return `None`; malformed or inaccessible files return an error.
/// `path` is the save file to read, and `expected_size` is the required byte count.
pub fn read_optional(path: &Path, expected_size: usize) -> Result<Option<Vec<u8>>, String> {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    let metadata = file
        .metadata()
        .map_err(|error| format!("cannot inspect {}: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() != expected_size as u64 || expected_size == 0 {
        return Err(format!("invalid save size: {}", path.display()));
    }
    let mut data = Vec::new();
    file.read_to_end(&mut data)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    if data.is_empty() || data.len() != expected_size {
        return Err(format!("invalid save size: {}", path.display()));
    }
    Ok(Some(data))
}

/// Writes save data through a unique temporary file and atomic rename.
///
/// The parent directory is created as needed. Temporary files are cleaned up
/// after a failed write or rename.
/// `path` is the destination file, and `data` is the complete save payload.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!("cannot create save directory {}: {error}", parent.display())
        })?;
    }
    let name = path.file_name().ok_or("save path has no filename")?;
    for _ in 0..64 {
        let mut temp_name = OsString::from(name);
        temp_name.push(format!(
            ".tmp.{}.{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let temp = path.with_file_name(temp_name);
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("cannot create {}: {error}", temp.display())),
        };
        let result = file.write_all(data).and_then(|_| file.sync_all());
        drop(file);
        if let Err(error) = result.and_then(|_| fs::rename(&temp, path)) {
            if let Err(cleanup) = fs::remove_file(&temp) {
                eprintln!("cannot remove temporary save {}: {cleanup}", temp.display());
            }
            return Err(format!("cannot write {}: {error}", path.display()));
        }
        return Ok(());
    }
    Err(format!(
        "cannot create a unique temporary file for {}",
        path.display()
    ))
}

/// Removes a save file, treating an already-missing file as successfully removed.
pub fn remove_optional(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot remove {}: {error}", path.display())),
    }
}

/// Removes the selected game's SRAM and savestate files only.
pub fn remove_game_saves(paths: &SavePaths) -> Result<(), String> {
    remove_optional(&paths.sram)?;
    remove_optional(&paths.state)
}

#[cfg(test)]
/// Tests save path derivation and atomic replacement.
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    /// Temporary directory that removes itself after the test fixture is dropped.
    struct TestDirectory(PathBuf);

    impl TestDirectory {
        /// Creates an isolated temporary test directory.
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock is after Unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "flipctl-save-test-{}-{nonce}-{}",
                std::process::id(),
                NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        /// Removes the temporary directory after the test fixture leaves scope.
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove test directory {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn keeps_legacy_save_paths_for_unique_rom_names() {
        let root = TestDirectory::new();
        let roms = root.0.join("roms");
        let saves = root.0.join("saves");
        fs::create_dir_all(roms.join("Game")).unwrap();
        let rom = roms.join("Game/Disc.cue");

        let paths = SavePaths::new(&rom, &roms, &saves, true).unwrap();
        assert_eq!(paths.sram, saves.join("Disc.srm"));
        assert_eq!(paths.state, saves.join("Disc.state"));
    }

    #[test]
    fn rejects_save_paths_that_could_escape_the_save_directory() {
        assert!(
            SavePaths::new(
                Path::new("roms/../outside.cue"),
                Path::new("roms"),
                Path::new("saves"),
                true
            )
            .is_err()
        );
    }

    #[test]
    fn isolates_duplicate_names_by_relative_rom_path_and_writes_nested_saves() {
        let root = TestDirectory::new();
        let roms = root.0.join("roms");
        let saves = root.0.join("saves");
        fs::create_dir_all(roms.join("First")).unwrap();
        fs::create_dir_all(roms.join("Second")).unwrap();
        let first = SavePaths::new(&roms.join("First/Disc.cue"), &roms, &saves, false).unwrap();
        let second = SavePaths::new(&roms.join("Second/Disc.cue"), &roms, &saves, false).unwrap();
        let variant = SavePaths::new(&roms.join("First/Disc.chd"), &roms, &saves, false).unwrap();

        assert_ne!(first.sram, second.sram);
        assert_ne!(first.sram, variant.sram);
        assert_eq!(first.sram, saves.join("First/Disc.cue.srm"));
        assert_eq!(second.sram, saves.join("Second/Disc.cue.srm"));
        assert_eq!(variant.sram, saves.join("First/Disc.chd.srm"));
        write_atomic(&first.sram, &[1, 2, 3]).unwrap();
        assert_eq!(fs::read(&first.sram).unwrap(), [1, 2, 3]);
        assert!(!saves.join("Disc.srm").exists());
    }

    #[test]
    fn removes_only_the_requested_game_saves_and_ignores_missing_files() {
        let root = TestDirectory::new();
        let roms = root.0.join("roms");
        let saves = root.0.join("saves");
        let first = SavePaths::new(&roms.join("One/Disc.cue"), &roms, &saves, false).unwrap();
        let second = SavePaths::new(&roms.join("Two/Disc.cue"), &roms, &saves, false).unwrap();
        write_atomic(&first.sram, &[1]).unwrap();
        write_atomic(&first.state, &[2]).unwrap();
        write_atomic(&second.sram, &[3]).unwrap();

        remove_game_saves(&first).unwrap();
        remove_game_saves(&first).unwrap();
        assert!(!first.sram.exists());
        assert!(!first.state.exists());
        assert_eq!(fs::read(&second.sram).unwrap(), [3]);
    }
}
