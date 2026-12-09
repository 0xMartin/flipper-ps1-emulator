//! Recursively discovers supported PlayStation images and gives them menu titles.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const SUPPORTED_EXTENSIONS: &[&str] = &["cue", "chd", "pbp", "iso"];

/// One supported game image and the metadata needed to show and save it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameEntry {
    /// Path to the image or cue sheet passed to the libretro core.
    pub path: PathBuf,
    /// Display name derived from the image filename and duplicate-name context.
    pub title: String,
    /// Whether this image can safely use the legacy stem-only save filenames.
    pub save_name_is_unique: bool,
}

/// Scans a ROM tree, sorts supported images, and derives unique menu titles.
///
/// `root` is the directory to scan. The result contains files with supported
/// extensions, or an error if the root or one of its directories cannot be read.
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
    let mut title_counts = HashMap::new();
    for path in &paths {
        *title_counts
            .entry(normalized_title(&display_stem(path)))
            .or_insert(0usize) += 1;
    }
    let mut qualified_title_counts = HashMap::new();
    for path in &paths {
        let relative = path
            .strip_prefix(root)
            .map_err(|error| format!("cannot display {}: {error}", path.display()))?;
        *qualified_title_counts
            .entry(normalized_title(&game_title(relative, false)))
            .or_insert(0usize) += 1;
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
            let title_key = normalized_title(&display_stem(&path));
            let title_is_unique = title_counts
                .get(&title_key)
                .is_some_and(|count| *count == 1);
            let title = game_title(relative, title_is_unique);
            let title = if title_is_unique
                || qualified_title_counts
                    .get(&normalized_title(&title))
                    .is_some_and(|count| *count == 1)
            {
                title
            } else {
                let extension = relative
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .unwrap_or("image");
                format!("{title} ({extension})")
            };
            Ok(GameEntry {
                title,
                path,
                save_name_is_unique,
            })
        })
        .collect()
}

/// Recursively appends supported regular files found below `directory`.
///
/// `root` anchors the search tree, `directory` is the current directory, and
/// `games` receives each matching file path. Directory read errors are returned.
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

/// Returns whether `path` has an extension accepted by the game library.
fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|supported| extension.eq_ignore_ascii_case(supported))
        })
}

/// Creates the menu title from a ROM's relative path.
///
/// A unique filename uses only its stem. Duplicate stems include the parent
/// path and, if needed to distinguish entries in one directory, the extension.
fn game_title(relative: &Path, title_is_unique: bool) -> String {
    let stem = relative
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("Unknown game");
    let title = display_title(stem);
    if title_is_unique {
        return title;
    }

    let parent = relative
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|component| component.as_os_str().to_str())
        .map(display_title)
        .collect::<Vec<_>>()
        .join(" / ");
    if parent.is_empty() {
        let extension = relative
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("image");
        format!("{title} ({extension})")
    } else {
        format!("{parent} / {title}")
    }
}

/// Gets a UTF-8 filename stem for title counting, with a fallback for other names.
fn display_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|name| name.to_str())
        .map(display_title)
        .unwrap_or_else(|| "Unknown game".into())
}

/// Normalizes a display title for case- and separator-insensitive comparisons.
fn normalized_title(title: &str) -> String {
    title
        .chars()
        .filter(|character| *character != '_' && !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Replaces filename underscores with spaces for a readable menu label.
fn display_title(title: &str) -> String {
    title.replace('_', " ")
}

#[cfg(test)]
/// Tests game discovery and display-title generation.
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    /// Temporary directory removed when a library test completes.
    struct TestDirectory(PathBuf);

    impl TestDirectory {
        /// Creates a uniquely named temporary directory for a test.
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
        /// Removes the temporary directory and reports cleanup failures.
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
        assert_eq!(games[1].title, "Disc");
        assert!(games.iter().all(|game| game.save_name_is_unique));
        assert!(games[0].path.ends_with("MediEvil/MediEvil.cue"));
        assert!(games[1].path.ends_with("Other/Disc.PBP"));
    }

    #[test]
    fn uses_parent_path_only_for_duplicate_titles() {
        let root = TestDirectory::new();
        fs::create_dir_all(root.0.join("First")).unwrap();
        fs::create_dir_all(root.0.join("Second")).unwrap();
        fs::write(root.0.join("First/Disc.cue"), []).unwrap();
        fs::write(root.0.join("Second/Disc.cue"), []).unwrap();

        let games = scan_games(&root.0).unwrap();
        assert_eq!(games[0].title, "First / Disc");
        assert_eq!(games[1].title, "Second / Disc");
    }

    #[test]
    fn uses_extension_when_duplicate_titles_share_a_parent_folder() {
        let root = TestDirectory::new();
        fs::create_dir_all(root.0.join("Game")).unwrap();
        fs::write(root.0.join("Game/Disc.cue"), []).unwrap();
        fs::write(root.0.join("Game/Disc.chd"), []).unwrap();

        let games = scan_games(&root.0).unwrap();
        assert_eq!(games[0].title, "Game / Disc (chd)");
        assert_eq!(games[1].title, "Game / Disc (cue)");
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
