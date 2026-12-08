//! Small filesystem helpers shared by the library and configuration code.
//!
//! Writes are atomic (temporary file in the same directory, then rename) so a
//! crash can never leave a half-written `article.json` behind.

use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result};

/// Create a directory and all its parents when missing.
pub fn ensure_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).or_path(path)
}

/// Write `contents` to `path` atomically.
pub fn write_atomic(path: &Path, contents: impl AsRef<[u8]>) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    ensure_dir(parent)?;
    let tmp = temp_path(path);
    std::fs::write(&tmp, contents).or_path(&tmp)?;
    if let Err(source) = std::fs::rename(&tmp, path) {
        // Windows refuses to replace an existing file with `rename` in some
        // situations (e.g. the target is briefly locked). Fall back to a copy:
        // the data still lands on disk, it is just no longer atomic.
        std::fs::write(path, std::fs::read(&tmp).or_path(&tmp)?).or_path(path)?;
        let _ = std::fs::remove_file(&tmp);
        log::warn!("non-atomic fallback writing {}: {source}", path.display());
    }
    Ok(())
}

/// Serialize `value` as pretty JSON and write it atomically.
pub fn write_json_pretty<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut json = serde_json::to_string_pretty(value).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })?;
    json.push('\n');
    write_atomic(path, json)
}

/// Read and deserialize a JSON document.
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let raw = std::fs::read_to_string(path).or_path(path)?;
    serde_json::from_str(&raw).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })
}

/// Remove a file if it exists, ignoring "not found" errors.
pub fn remove_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::io(path, source)),
    }
}

/// Remove a directory tree if it exists.
pub fn remove_dir_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::io(path, source)),
    }
}

/// Copy a file, creating the destination directory when needed.
pub fn copy_file(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        ensure_dir(parent)?;
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|source| Error::io(to, source))
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(|| "tmp".to_string(), |n| n.to_string_lossy().into_owned());
    path.with_file_name(format!(".{name}.tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert!(!dir.path().join(".a.json.tmp").exists());
    }

    #[test]
    fn json_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("value.json");
        let value = serde_json::json!({ "hello": "mundo", "n": 3 });
        write_json_pretty(&path, &value).unwrap();
        let parsed: serde_json::Value = read_json(&path).unwrap();
        assert_eq!(parsed, value);
        assert!(std::fs::read_to_string(&path).unwrap().ends_with('\n'));
    }

    #[test]
    fn remove_missing_file_is_ok() {
        let dir = tempfile::tempdir().unwrap();
        remove_if_exists(&dir.path().join("nope")).unwrap();
    }
}
