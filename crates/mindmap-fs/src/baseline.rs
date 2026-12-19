//! Reading map files and detecting changes made by other programs.

use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::{FsError, MAX_FILE_BYTES, io_err};

fn content_hash(bytes: &[u8]) -> u64 {
    // FNV-1a 64-bit: deterministic, fast, sufficient for change detection.
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBaseline {
    pub mtime_ns: Option<u128>,
    pub len: u64,
    /// Content hash; `None` for files above the map size limit (not read).
    pub hash: Option<u64>,
}

/// Captures the on-disk baseline for a file. Returns Ok(None) if it does not exist.
/// Files larger than the map size limit are compared by size and time only.
pub fn capture_baseline(path: &Path) -> io::Result<Option<FileBaseline>> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let hash = if meta.len() <= MAX_FILE_BYTES as u64 {
        Some(content_hash(&fs::read(path)?))
    } else {
        None
    };
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    Ok(Some(FileBaseline {
        mtime_ns,
        len: meta.len(),
        hash,
    }))
}

/// Returns true when the file exists on disk and differs from the baseline.
/// A deleted file returns false (saving may recreate it).
pub fn is_externally_modified(path: &Path, baseline: &FileBaseline) -> bool {
    match capture_baseline(path) {
        Ok(None) => false,
        Ok(Some(current)) => &current != baseline,
        Err(_) => true,
    }
}

/// Returns true when the existing file has no write permission bits.
pub fn is_file_read_only(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o222 == 0
    }
    #[cfg(not(unix))]
    {
        meta.permissions().readonly()
    }
}

/// Reads a map file with a size pre-check.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, FsError> {
    let meta = fs::metadata(path).map_err(|e| io_err(path, "read metadata of", e))?;
    if meta.len() > MAX_FILE_BYTES as u64 {
        return Err(FsError::TooLarge {
            path: path.to_path_buf(),
            size: meta.len(),
        });
    }
    fs::read(path).map_err(|e| io_err(path, "read", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn baseline_detects_external_modification_and_deletion() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("map.mm");
        fs::write(&path, b"v1").unwrap();
        let base = capture_baseline(&path).unwrap().unwrap();
        assert!(base.hash.is_some());
        assert!(!is_externally_modified(&path, &base));
        fs::write(&path, b"v2 modified").unwrap();
        assert!(is_externally_modified(&path, &base));
        fs::remove_file(&path).unwrap();
        assert!(!is_externally_modified(&path, &base));
    }

    #[test]
    fn baseline_of_oversized_file_is_not_read() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("huge.mm");
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
        let base = capture_baseline(&path).unwrap().unwrap();
        assert_eq!(base.hash, None);
        assert_eq!(base.len, MAX_FILE_BYTES as u64 + 1);
        assert!(!is_externally_modified(&path, &base));
        file.set_len(10).unwrap();
        assert!(is_externally_modified(&path, &base));
    }

    #[test]
    fn read_bytes_size_limit() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("missing.mm");
        assert!(matches!(read_bytes(&missing), Err(FsError::Io { .. })));
        let small = dir.path().join("small.mm");
        fs::write(&small, b"abc").unwrap();
        assert_eq!(read_bytes(&small).unwrap(), b"abc");
    }

    #[test]
    fn read_bytes_rejects_oversized_file_via_metadata() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("huge.mm");
        let file = fs::File::create(&path).unwrap();
        file.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
        let err = read_bytes(&path).unwrap_err();
        assert!(matches!(err, FsError::TooLarge { .. }), "{err:?}");
    }

    #[test]
    fn is_file_read_only_follows_the_readonly_flag() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("map.mm");
        fs::write(&path, b"x").unwrap();
        assert!(!is_file_read_only(&path));
        let set_readonly = |readonly: bool| {
            let mut perms = fs::metadata(&path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(readonly);
            fs::set_permissions(&path, perms).unwrap();
        };
        set_readonly(true);
        assert!(is_file_read_only(&path));
        set_readonly(false);
        assert!(!is_file_read_only(&path));
        assert!(!is_file_read_only(&dir.path().join("missing.mm")));
    }

    #[cfg(unix)]
    #[test]
    fn is_file_read_only_detects_unix_mode_bits() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let path = dir.path().join("map.mm");
        fs::write(&path, b"x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(is_file_read_only(&path));
        // Writable by the group only still counts as writable.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o464)).unwrap();
        assert!(!is_file_read_only(&path));
    }
}
