//! Discovers supported PlayStation images in the configured ROM directory.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const SUPPORTED_EXTENSIONS: &[&str] = &["cue", "chd", "pbp", "iso"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameEntry {
    pub path: PathBuf,
    pub title: String,
    pub save_name_is_unique: bool,
}

pub fn scan_games(root: &Path) -> Result<Vec<GameEntry>, String> {
    if !root.is_dir() {
        return Err(format!("ROM directory does not exist: {}", root.display()));
    }

    let mut paths = Vec::new();
    collect_games(root, root, &mut paths)?;
    paths.sort_by(|left, right| {
        left.to_string_lossy()
            .to_lowercase()
            .cmp(&right.to_string_lossy().to_lowercase())
    });

    let mut stem_counts = HashMap::new();
    for path in &paths {
        if let Some(stem) = path.file_stem() {
            *stem_counts.entry(stem.to_os_string()).or_insert(0usize) += 1;
        }
    }

    paths
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| format!("cannot display {}: {error}", path.display()))?;
            let save_name_is_unique = path
                .file_stem()
                .and_then(|stem| stem_counts.get(stem))
                .is_some_and(|count| *count == 1);
            Ok(GameEntry {
                title: game_title(relative),
                path,
                save_name_is_unique,
            })
        })
        .collect()
}

fn collect_games(root: &Path, directory: &Path, games: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(directory)
        .map_err(|error| format!("cannot read ROM directory {}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry
            .map_err(|error| format!("cannot read an entry in {}: {error}", directory.display()))?;
        let file_type = entry
            .file_type()
            .map_err(|error| format!("cannot inspect {}: {error}", entry.path().display()))?;
        if file_type.is_dir() {
            collect_games(root, &entry.path(), games)?;
        } else if file_type.is_file() && is_supported_image(&entry.path()) {
            games.push(entry.path());
        }
    }
    Ok(())
}

fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|supported| extension.eq_ignore_ascii_case(supported))
        })
}

fn game_title(relative: &Path) -> String {
    let stem = relative
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("Unknown game");
    let parent_name = relative
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    if parent_name.is_some_and(|parent| same_title(parent, stem)) {
        return display_title(stem);
    }

    let mut display_path = relative.to_path_buf();
    display_path.set_extension("");
    display_path
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .map(display_title)
        .collect::<Vec<_>>()
        .join(" / ")
}

fn same_title(left: &str, right: &str) -> bool {
    let normalize = |value: &str| {
        value
            .chars()
            .filter(|character| *character != '_' && !character.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    normalize(left) == normalize(right)
}

fn display_title(title: &str) -> String {
    title.replace('_', " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock is after Unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "flipctl-game-library-{}-{nonce}-{}",
                std::process::id(),
                NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove test directory {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn discovers_supported_images_recursively_and_sorts_them() {
        let root = TestDirectory::new();
        fs::create_dir_all(root.0.join("MediEvil")).unwrap();
        fs::create_dir_all(root.0.join("Other")).unwrap();
        fs::write(root.0.join("MediEvil/MediEvil.cue"), []).unwrap();
        fs::write(root.0.join("Other/Disc.PBP"), []).unwrap();
        fs::write(root.0.join("Other/track.bin"), []).unwrap();
        fs::write(root.0.join("notes.txt"), []).unwrap();

        let games = scan_games(&root.0).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "MediEvil");
        assert_eq!(games[1].title, "Other / Disc");
        assert!(games.iter().all(|game| game.save_name_is_unique));
        assert!(games[0].path.ends_with("MediEvil/MediEvil.cue"));
        assert!(games[1].path.ends_with("Other/Disc.PBP"));
    }

    #[test]
    fn marks_duplicate_rom_stems_as_not_unique_for_legacy_saves() {
        let root = TestDirectory::new();
        fs::create_dir_all(root.0.join("First")).unwrap();
        fs::create_dir_all(root.0.join("Second")).unwrap();
        fs::write(root.0.join("First/Disc.cue"), []).unwrap();
        fs::write(root.0.join("Second/Disc.chd"), []).unwrap();

        let games = scan_games(&root.0).unwrap();
        assert_eq!(games.len(), 2);
        assert!(games.iter().all(|game| !game.save_name_is_unique));
    }

    #[test]
    fn displays_underscores_as_spaces_without_repeating_matching_folder_name() {
        let root = TestDirectory::new();
        fs::create_dir_all(root.0.join("CrashBandicoot3")).unwrap();
        fs::write(root.0.join("CrashBandicoot3/Crash_Bandicoot_3.cue"), []).unwrap();

        let games = scan_games(&root.0).unwrap();
        assert_eq!(games[0].title, "Crash Bandicoot 3");
    }

    #[test]
    fn rejects_a_missing_rom_directory() {
        let root = TestDirectory::new();
        let missing = root.0.join("missing");
        assert!(scan_games(&missing)
            .unwrap_err()
            .contains("ROM directory does not exist"));
    }
}
