//! Most-recently-used file list.

use std::fs;
use std::path::{Path, PathBuf};

pub const RECENT_FILES_LIMIT: usize = 10;

fn canonical_or_absolute(path: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(path) {
        return c;
    }
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

/// Adds a path to the recent list (newest first, deduplicated, max 10).
pub fn add_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    let key = canonical_or_absolute(path);
    recent.retain(|p| canonical_or_absolute(p) != key);
    recent.insert(0, key);
    recent.truncate(RECENT_FILES_LIMIT);
}

pub fn remove_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    let key = canonical_or_absolute(path);
    recent.retain(|p| canonical_or_absolute(p) != key);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn recent_files_management() {
        let dir = tempdir().unwrap();
        let mut recent = Vec::new();
        let paths: Vec<PathBuf> = (0..12)
            .map(|i| dir.path().join(format!("file{i}.mm")))
            .collect();
        for path in &paths {
            add_recent(&mut recent, path);
        }
        assert_eq!(recent.len(), 10);
        assert_eq!(recent[0], paths[11]);
        let file5 = paths[5].clone();
        add_recent(&mut recent, &file5);
        assert_eq!(recent.len(), 10);
        assert_eq!(recent[0], file5);
        assert_eq!(recent.iter().filter(|p| **p == file5).count(), 1);
        remove_recent(&mut recent, &file5);
        assert!(!recent.iter().any(|p| **p == file5));
        assert_eq!(recent.len(), 9);
    }
}
