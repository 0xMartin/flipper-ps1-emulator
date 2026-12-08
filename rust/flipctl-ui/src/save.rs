//! Save naming and atomic file replacement compatible with the C++ host.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub struct SavePaths {
    pub sram: PathBuf,
    pub state: PathBuf,
}

impl SavePaths {
    pub fn new(rom: &Path, directory: &Path) -> Result<Self, String> {
        let stem = rom.file_stem().ok_or("ROM has no filename")?;
        let path = |extension: &str| {
            let mut name = OsString::from(stem);
            name.push(extension);
            directory.join(name)
        };
        Ok(Self {
            sram: path(".srm"),
            state: path(".state"),
        })
    }
}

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

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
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
