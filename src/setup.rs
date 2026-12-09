//! Initializes the external data directories used by Flipper PS1.

use std::fs;
use std::path::{Path, PathBuf};

/// Creates the core, ROM, system, and save directories without modifying files.
///
/// `core` is the expected libretro shared-library path; only its parent
/// directory is created. The remaining arguments are directories to create.
pub fn initialize_directories(
    core: &Path,
    roms: &Path,
    system: &Path,
    saves: &Path,
) -> Result<(), String> {
    if core.file_name().is_none() {
        return Err(format!("core path must name a file: {}", core.display()));
    }
    let core_directory = core_directory(core);
    for (name, directory) in [
        ("core", core_directory.as_path()),
        ("ROM", roms),
        ("system", system),
        ("save", saves),
    ] {
        fs::create_dir_all(directory).map_err(|error| {
            format!(
                "cannot create {name} directory {}: {error}",
                directory.display()
            )
        })?;
    }
    Ok(())
}

/// Returns the directory that should contain the libretro core library.
///
/// A relative filename without a parent is placed in the current directory.
pub fn core_directory(core: &Path) -> PathBuf {
    core.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    /// Temporary directory removed when a setup test completes.
    struct TestDirectory(PathBuf);

    impl TestDirectory {
        /// Creates a uniquely named temporary directory for a test.
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock is after Unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "flipper-ps1-setup-{}-{nonce}-{}",
                std::process::id(),
                NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        /// Removes the temporary directory and reports cleanup failures.
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove test directory {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn creates_data_directories_idempotently_without_creating_the_core() {
        let root = TestDirectory::new();
        let core = root.0.join("PS1/cores/pcsx_rearmed_libretro.so");
        let roms = root.0.join("PS1/roms");
        let system = root.0.join("PS1/system");
        let saves = root.0.join("PS1/saves");

        initialize_directories(&core, &roms, &system, &saves).unwrap();
        initialize_directories(&core, &roms, &system, &saves).unwrap();

        assert!(core_directory(&core).is_dir());
        assert!(roms.is_dir());
        assert!(system.is_dir());
        assert!(saves.is_dir());
        assert!(!core.exists());
    }
}
