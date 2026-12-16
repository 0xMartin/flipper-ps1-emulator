//! Checks game files and reports possible BIOS issues before starting a core.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Checks the core, game and CUE tracks, returning non-blocking warnings.
///
/// `core` and `rom` are file paths; `system` is the BIOS directory.
pub fn check(core: &Path, rom: &Path, system: &Path) -> Result<Vec<String>, String> {
    readable_file(core, "Core")?;
    readable_file(rom, "Game")?;
    let mut warnings = Vec::new();
    if rom
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cue"))
        && !check_cue(rom)?
    {
        warnings.push("Could not check CUE tracks; verify this file manually.".into());
    }

    let entries = fs::read_dir(system)
        .map_err(|error| format!("Cannot read BIOS directory {}: {error}", system.display()))?;
    let mut bios_found = false;
    for entry in entries {
        let entry = entry.map_err(|error| format!("Cannot inspect BIOS directory: {error}"))?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if (name.starts_with("scph") || name == "psxonpsp660.bin") && name.ends_with(".bin") {
            let path = entry.path();
            let metadata = fs::metadata(&path)
                .map_err(|error| format!("Cannot inspect BIOS {}: {error}", path.display()))?;
            if metadata.is_file()
                && matches!(metadata.len(), 524_288 | 4_194_304)
                && File::open(&path).is_ok()
            {
                bios_found = true;
                break;
            }
        }
    }
    if !bios_found {
        warnings.push(format!(
            "No usual BIOS found in {}. The core may use HLE, with lower compatibility.",
            system.display()
        ));
    }
    Ok(warnings)
}

/// Checks that `path` is an openable regular file described by `label`.
fn readable_file(path: &Path, label: &str) -> Result<(), String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("{label} cannot be inspected {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("{label} is not a regular file: {}", path.display()));
    }
    File::open(path)
        .map_err(|error| format!("{label} cannot be opened {}: {error}", path.display()))?;
    Ok(())
}

/// Checks CUE FILE references, returning false when none can be checked.
///
/// `cue` is the sheet path. PCSX tries the literal path, then its basename
/// next to the sheet, including for Windows-style paths.
fn check_cue(cue: &Path) -> Result<bool, String> {
    let data =
        fs::read(cue).map_err(|error| format!("Cannot read CUE {}: {error}", cue.display()))?;
    let mut found = false;
    for (number, line) in data.split(|byte| *byte == b'\n').enumerate() {
        let line = line.trim_ascii();
        let Some(rest) = line.strip_prefix(b"FILE ") else {
            continue;
        };
        let rest = rest.trim_ascii_start();
        let name = if let Some(quoted) = rest.strip_prefix(b"\"") {
            quoted
                .split(|byte| *byte == b'"')
                .next()
                .filter(|name| !name.is_empty() && quoted.get(name.len()) == Some(&b'"'))
        } else {
            rest.split(|byte| byte.is_ascii_whitespace())
                .next()
                .filter(|name| !name.is_empty())
        }
        .ok_or_else(|| {
            format!(
                "Invalid CUE FILE on line {} in {}",
                number + 1,
                cue.display()
            )
        })?;
        found = true;
        let literal = Path::new(OsStr::from_bytes(name));
        let basename = name
            .rsplit(|byte| *byte == b'/' || *byte == b'\\')
            .next()
            .unwrap_or(name);
        let nearby = cue
            .parent()
            .unwrap_or(Path::new("."))
            .join(OsStr::from_bytes(basename));
        if readable_file(literal, "CUE track").is_err()
            && readable_file(&nearby, "CUE track").is_err()
        {
            return Err(format!(
                "CUE track missing or unreadable: {}. Place it next to {}.",
                literal.display(),
                cue.display()
            ));
        }
    }
    Ok(found)
}

#[cfg(test)]
/// Tests launch checks with isolated temporary files.
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    /// Temporary files used by one preflight test.
    struct TestDirectory(PathBuf);

    impl TestDirectory {
        /// Creates a unique test directory with a system directory and core.
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ps1-preflight-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(dir.join("system")).unwrap();
            fs::write(dir.join("core.so"), []).unwrap();
            Self(dir)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("Cannot remove {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn checks_core_and_warns_when_no_usual_bios_exists() {
        let root = TestDirectory::new();
        let core = root.0.join("core.so");
        let rom = root.0.join("game.iso");
        let system = root.0.join("system");
        fs::write(&rom, []).unwrap();
        assert!(
            check(&root.0.join("missing.so"), &rom, &system)
                .unwrap_err()
                .contains("Core cannot be inspected")
        );
        assert!(check(&core, &rom, &system).unwrap()[0].contains("BIOS"));
        File::create(system.join("scph5501.bin"))
            .unwrap()
            .set_len(524_288)
            .unwrap();
        assert!(check(&core, &rom, &system).unwrap().is_empty());
        assert!(check(&core, &root.0.join("missing.iso"), &system).is_err());
    }

    #[test]
    fn checks_multiple_quoted_and_windows_style_cue_tracks() {
        let root = TestDirectory::new();
        let cue = root.0.join("game.cue");
        fs::write(
            &cue,
            "FILE \"track one.bin\" BINARY\n TRACK 01 MODE2/2352\nFILE \"folder\\track two.bin\" BINARY\n TRACK 02 AUDIO\n",
        )
        .unwrap();
        fs::write(root.0.join("track one.bin"), []).unwrap();
        assert!(check_cue(&cue).unwrap_err().contains("track two.bin"));
        fs::write(root.0.join("track two.bin"), []).unwrap();
        assert!(check_cue(&cue).unwrap());
        fs::write(&cue, "FILE \"unfinished BINARY\n").unwrap();
        assert!(check_cue(&cue).unwrap_err().contains("line 1"));
    }

    #[test]
    fn warns_for_unrecognized_cue_without_rejecting_launch() {
        let root = TestDirectory::new();
        let cue = root.0.join("game.cue");
        fs::write(&cue, "CD_ROM_XA\n").unwrap();
        let warnings = check(&root.0.join("core.so"), &cue, &root.0.join("system")).unwrap();
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("CUE tracks"));
        assert!(warnings[1].contains("BIOS"));
    }
}
