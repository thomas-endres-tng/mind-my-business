//! Periodic autosave snapshots and crash recovery locations.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mindmap_model::Document;

use crate::atomic::{WriteOptions, atomic_write};
use crate::{FsError, create_private_dir_all};

pub const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(60);

pub fn autosave_path_for(file: &Path) -> PathBuf {
    let file_name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "map.mm".to_string());
    file.parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".{file_name}.autosave"))
}

pub fn recovery_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("recovery")
}

pub fn untitled_autosave_path(config_dir: &Path) -> PathBuf {
    recovery_dir(config_dir).join("untitled.mm")
}

/// Writes an owner-only autosave snapshot atomically, creating a private parent
/// directory if needed (unsaved content must not be readable by other users).
pub fn write_autosave(path: &Path, doc: &Document) -> Result<(), FsError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        create_private_dir_all(parent)?;
    }
    let xml = mindmap_format::serialize(doc);
    atomic_write(path, xml.as_bytes(), WriteOptions::PRIVATE).map(|_| ())
}

/// Removes an autosave file. A missing file is not an error.
pub fn remove_autosave(path: &Path) {
    let _ = fs::remove_file(path);
}

/// Tracker deciding when the next periodic autosave is due.
#[derive(Debug, Clone)]
pub struct AutosaveTracker {
    pub interval: Duration,
    last_check: Option<Instant>,
    last_autosaved_revision: Option<u64>,
}

impl AutosaveTracker {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_check: None,
            last_autosaved_revision: None,
        }
    }

    pub fn reset(&mut self, now: Instant) {
        self.last_check = Some(now);
    }

    pub fn mark_saved_or_discarded(&mut self) {
        self.last_autosaved_revision = None;
    }

    /// Returns true when autosave is due at `now` and the document has changed
    /// since the last autosaved revision. Advances the interval timer when due.
    pub fn tick(&mut self, now: Instant, dirty: bool, revision: u64) -> bool {
        let due = match self.last_check {
            None => {
                self.last_check = Some(now);
                false
            }
            Some(last) => now.duration_since(last) >= self.interval,
        };
        if !due {
            return false;
        }
        self.last_check = Some(now);
        should_autosave(dirty, revision, self.last_autosaved_revision)
    }

    pub fn record_autosaved(&mut self, revision: u64) {
        self.last_autosaved_revision = Some(revision);
    }
}

pub fn should_autosave(dirty: bool, revision: u64, last_autosaved_revision: Option<u64>) -> bool {
    dirty && last_autosaved_revision != Some(revision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn autosave_paths_and_roundtrip() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("notes.mm");
        let auto = autosave_path_for(&file);
        assert_eq!(auto, dir.path().join(".notes.mm.autosave"));
        let mut doc = Document::new(5);
        doc.expect_node_mut(doc.root_id()).text = "Recovered".into();
        write_autosave(&auto, &doc).unwrap();
        let parsed = mindmap_format::parse_bytes(&fs::read(&auto).unwrap()).unwrap();
        assert_eq!(
            parsed.document.expect_node(parsed.document.root_id()).text,
            "Recovered"
        );
        remove_autosave(&auto);
        assert!(!auto.exists());
        remove_autosave(&auto);

        let cfg = dir.path().join("cfg");
        let untitled = untitled_autosave_path(&cfg);
        assert_eq!(untitled, cfg.join("recovery").join("untitled.mm"));
    }

    #[cfg(unix)]
    #[test]
    fn autosaves_and_recovery_dir_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let doc = Document::new(1);

        // Next to a world-readable map, the autosave is still private.
        let map = dir.path().join("shared.mm");
        fs::write(&map, b"<map/>").unwrap();
        fs::set_permissions(&map, fs::Permissions::from_mode(0o644)).unwrap();
        let auto = autosave_path_for(&map);
        write_autosave(&auto, &doc).unwrap();
        assert_eq!(mode(&auto), 0o600);

        let untitled = untitled_autosave_path(&dir.path().join("cfg"));
        write_autosave(&untitled, &doc).unwrap();
        assert_eq!(mode(&untitled), 0o600);
        assert_eq!(mode(untitled.parent().unwrap()), 0o700);
    }

    #[test]
    fn autosave_tracker_interval_and_revision() {
        let mut tracker = AutosaveTracker::new(Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(!tracker.tick(t0, true, 5));
        assert!(!tracker.tick(t0 + Duration::from_secs(30), true, 5));
        assert!(tracker.tick(t0 + Duration::from_secs(61), true, 5));
        tracker.record_autosaved(5);
        assert!(!tracker.tick(t0 + Duration::from_secs(122), true, 5));
        assert!(tracker.tick(t0 + Duration::from_secs(183), true, 6));
        assert!(!should_autosave(false, 7, None));
        assert!(!should_autosave(true, 7, Some(7)));
        assert!(should_autosave(true, 7, Some(6)));
    }
}
