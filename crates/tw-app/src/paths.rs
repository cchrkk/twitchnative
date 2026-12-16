//! The app's writable data folder (settings, favorites, history, sign-in) and atomic JSON files.

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_data_dir(p: PathBuf) {
    let _ = DIR.set(p);
}

pub fn data_dir() -> &'static Path {
    DIR.get().map(PathBuf::as_path).unwrap_or_else(|| Path::new("."))
}

pub fn data_file(name: &str) -> PathBuf {
    data_dir().join(name)
}

/// Writes `value` as JSON atomically (temp file + rename), making the data folder if needed.
pub fn write_json<T: Serialize>(name: &str, value: &T) {
    if let Err(e) = tw_core::favorites::atomic_write_json(data_dir(), name, value) {
        crate::log(&format!("data: could not save {name}: {e}"));
    }
}

/// Reads a JSON file; `None` when missing or unreadable (a corrupt file is logged and left as it is).
pub fn read_json<T: DeserializeOwned>(name: &str) -> Option<T> {
    let p = data_file(name);
    let bytes = std::fs::read(&p).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(v) => Some(v),
        Err(e) => {
            crate::log(&format!("data: could not read {}: {e}", p.display()));
            None
        }
    }
}
