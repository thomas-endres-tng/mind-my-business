//! Filesystem safety and persistence helpers: atomic writes, backups, autosave,
//! settings storage, recent files, and external-modification detection.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mindmap_format::{self, MAX_FILE_BYTES};
use mindmap_model::Document;
use serde::{Deserialize, Serialize};

pub const RECENT_FILES_LIMIT: usize = 10;
pub const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(60);
pub const DEFAULT_WINDOW_WIDTH: f32 = 1024.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 768.0;
pub const MIN_WINDOW_WIDTH: f32 = 640.0;
pub const MIN_WINDOW_HEIGHT: f32 = 480.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    Io {
        path: PathBuf,
        action: &'static str,
        message: String,
    },
    TooLarge {
        path: PathBuf,
        size: usize,
    },
    ConfigDirUnavailable,
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FsError::Io {
                path,
                action,
                message,
            } => write!(f, "could not {action} `{}`: {message}", path.display()),
            FsError::TooLarge { path, size } => write!(
                f,
                "`{}` is too large ({size} bytes; maximum is {MAX_FILE_BYTES})",
                path.display()
            ),
            FsError::ConfigDirUnavailable => write!(f, "could not determine user config directory"),
        }
    }
}

impl std::error::Error for FsError {}

fn io_err(path: &Path, action: &'static str, err: io::Error) -> FsError {
    FsError::Io {
        path: path.to_path_buf(),
        action,
        message: err.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Config directory & settings
// ---------------------------------------------------------------------------

/// Resolves the platform configuration directory, honoring `MIND_MY_BUSINESS_CONFIG_DIR`.
pub fn config_dir() -> Result<PathBuf, FsError> {
    if let Ok(dir) = std::env::var("MIND_MY_BUSINESS_CONFIG_DIR")
        && !dir.is_empty()
    {
        return Ok(PathBuf::from(dir));
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or(FsError::ConfigDirUnavailable)?;
        Ok(home
            .join("Library")
            .join("Application Support")
            .join("mind-my-business"))
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Ok(PathBuf::from(appdata).join("mind-my-business"));
        }
        let base = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .ok_or(FsError::ConfigDirUnavailable)?;
        Ok(base
            .join("AppData")
            .join("Roaming")
            .join("mind-my-business"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return Ok(PathBuf::from(xdg).join("mind-my-business"));
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or(FsError::ConfigDirUnavailable)?;
        Ok(home.join(".config").join("mind-my-business"))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WindowSettings {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            maximized: false,
        }
    }
}

impl WindowSettings {
    pub fn sanitized(&self) -> Self {
        let mut out = self.clone();
        if !out.width.is_finite() || out.width < MIN_WINDOW_WIDTH {
            out.width = DEFAULT_WINDOW_WIDTH;
        }
        if !out.height.is_finite() || out.height < MIN_WINDOW_HEIGHT {
            out.height = DEFAULT_WINDOW_HEIGHT;
        }
        out
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub recent_files: Vec<PathBuf>,
    pub last_open_dir: Option<PathBuf>,
    pub last_save_dir: Option<PathBuf>,
    pub window: WindowSettings,
}

impl Settings {
    pub fn sanitize(&mut self) {
        self.recent_files.truncate(RECENT_FILES_LIMIT);
        self.window = self.window.sanitized();
    }
}

#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn default_store() -> Result<Self, FsError> {
        let dir = config_dir()?;
        Ok(Self::new(dir.join("settings.json")))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads settings; missing file yields defaults. Corrupt files are renamed to
    /// `settings.json.invalid` when possible and yield defaults plus a warning.
    pub fn load(&self) -> (Settings, Option<String>) {
        let bytes = match fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Settings::default(), None),
            Err(e) => {
                return (
                    Settings::default(),
                    Some(format!(
                        "could not read settings `{}`: {e}",
                        self.path.display()
                    )),
                );
            }
        };
        match serde_json::from_slice::<Settings>(&bytes) {
            Ok(mut settings) => {
                settings.sanitize();
                (settings, None)
            }
            Err(e) => {
                let invalid = self.path.with_file_name("settings.json.invalid");
                let _ = fs::remove_file(&invalid);
                let _ = fs::rename(&self.path, &invalid);
                (
                    Settings::default(),
                    Some(format!(
                        "settings file was invalid ({e}); defaults restored and corrupt file moved to `{}`",
                        invalid.display()
                    )),
                )
            }
        }
    }

    /// Atomically writes settings; creates the parent directory.
    pub fn save(&self, settings: &Settings) -> Result<(), FsError> {
        let mut clean = settings.clone();
        clean.sanitize();
        let json = serde_json::to_vec_pretty(&clean)
            .map_err(|e| io_err(&self.path, "serialize settings for", io::Error::other(e)))?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, "create directory", e))?;
        }
        atomic_write(&self.path, &json, false).map(|_| ())
    }
}

// ---------------------------------------------------------------------------
// Recent files
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// File baseline / external modification
// ---------------------------------------------------------------------------

fn content_hash(bytes: &[u8]) -> u64 {
    // FNV-1a 64-bit: deterministic, fast, sufficient for change detection.
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBaseline {
    pub mtime_ns: Option<u128>,
    pub len: u64,
    pub hash: u64,
}

/// Captures the on-disk baseline for a file. Returns Ok(None) if it does not exist.
pub fn capture_baseline(path: &Path) -> io::Result<Option<FileBaseline>> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let bytes = fs::read(path)?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    Ok(Some(FileBaseline {
        mtime_ns,
        len: meta.len(),
        hash: content_hash(&bytes),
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
            size: meta.len() as usize,
        });
    }
    fs::read(path).map_err(|e| io_err(path, "read", e))
}

// ---------------------------------------------------------------------------
// Atomic writes and backups
// ---------------------------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveReport {
    pub backup_path: Option<PathBuf>,
    pub warnings: Vec<String>,
}

pub fn backup_path_for(target: &Path) -> PathBuf {
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "map.mm".to_string());
    target
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{file_name}.bak"))
}

fn temp_path_for(target: &Path) -> PathBuf {
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "map.mm".to_string());
    let pid = std::process::id();
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    target
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".{file_name}.tmp-{pid}-{nanos}-{n}"))
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailPoint {
    WriteTemp,
    SyncTemp,
    Rename,
}

#[cfg(test)]
thread_local! {
    static FAIL_POINT: std::cell::RefCell<Option<FailPoint>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_fail_point(fp: Option<FailPoint>) {
    FAIL_POINT.with(|c| *c.borrow_mut() = fp);
}

#[cfg(test)]
fn take_fail_point(wanted: FailPoint) -> bool {
    FAIL_POINT.with(|c| {
        let mut b = c.borrow_mut();
        if *b == Some(wanted) {
            *b = None;
            true
        } else {
            false
        }
    })
}

#[cfg(not(test))]
fn failpoint_hit(_wanted: FailPointKind) -> bool {
    false
}

#[cfg(test)]
fn failpoint_hit(wanted: FailPointKind) -> bool {
    let fp = match wanted {
        FailPointKind::WriteTemp => FailPoint::WriteTemp,
        FailPointKind::SyncTemp => FailPoint::SyncTemp,
        FailPointKind::Rename => FailPoint::Rename,
    };
    take_fail_point(fp)
}

#[derive(Debug, Clone, Copy)]
enum FailPointKind {
    WriteTemp,
    SyncTemp,
    Rename,
}

/// Atomically writes `bytes` to `target`: temp file in the same directory, sync,
/// optional backup, preserve permissions, rename. On error the target is untouched.
pub fn atomic_write(target: &Path, bytes: &[u8], make_backup: bool) -> Result<SaveReport, FsError> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| io_err(parent, "create directory", e))?;

    // 1. Create and write temp file.
    let mut attempt = 0u32;
    let (temp_path, mut temp_file) = loop {
        let candidate = temp_path_for(target);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(f) => break (candidate, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 5 => {
                attempt += 1;
                continue;
            }
            Err(e) => return Err(io_err(&candidate, "create temporary file", e)),
        }
    };

    let cleanup = |path: &Path| {
        let _ = fs::remove_file(path);
    };

    if let Err(e) = temp_file.write_all(bytes) {
        drop(temp_file);
        cleanup(&temp_path);
        return Err(io_err(&temp_path, "write temporary file", e));
    }
    if let Err(e) = temp_file.flush() {
        drop(temp_file);
        cleanup(&temp_path);
        return Err(io_err(&temp_path, "flush temporary file", e));
    }
    if failpoint_hit(FailPointKind::WriteTemp) {
        drop(temp_file);
        cleanup(&temp_path);
        return Err(io_err(
            &temp_path,
            "write temporary file",
            io::Error::other("injected write failure"),
        ));
    }
    if let Err(e) = temp_file.sync_all() {
        drop(temp_file);
        cleanup(&temp_path);
        return Err(io_err(&temp_path, "sync temporary file", e));
    }
    if failpoint_hit(FailPointKind::SyncTemp) {
        drop(temp_file);
        cleanup(&temp_path);
        return Err(io_err(
            &temp_path,
            "sync temporary file",
            io::Error::other("injected sync failure"),
        ));
    }
    drop(temp_file);

    // 2. Preserve existing target permissions.
    if let Ok(meta) = fs::metadata(target) {
        let _ = fs::set_permissions(&temp_path, meta.permissions());
    }

    // 3. Backup existing target (best effort, only after temp is fully written).
    let mut report = SaveReport {
        backup_path: None,
        warnings: Vec::new(),
    };
    if make_backup && target.is_file() {
        let backup = backup_path_for(target);
        match fs::copy(target, &backup) {
            Ok(_) => report.backup_path = Some(backup),
            Err(e) => report.warnings.push(format!(
                "could not create backup `{}`: {e}",
                backup.display()
            )),
        }
    }

    // 4. Rename temp over target.
    if failpoint_hit(FailPointKind::Rename) {
        cleanup(&temp_path);
        return Err(io_err(
            target,
            "replace",
            io::Error::other("injected rename failure"),
        ));
    }
    if let Err(e) = fs::rename(&temp_path, target) {
        cleanup(&temp_path);
        return Err(io_err(target, "replace", e));
    }

    // 5. Best-effort directory sync on Unix.
    #[cfg(unix)]
    {
        let _ = std::fs::File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(report)
}

/// Serializes and atomically saves a document with backup creation.
pub fn save_document(target: &Path, doc: &Document) -> Result<SaveReport, FsError> {
    let xml = mindmap_format::serialize(doc);
    atomic_write(target, xml.as_bytes(), true)
}

// ---------------------------------------------------------------------------
// Autosave and recovery
// ---------------------------------------------------------------------------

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

/// Writes an autosave snapshot atomically, creating parent directories.
pub fn write_autosave(path: &Path, doc: &Document) -> Result<(), FsError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, "create autosave directory", e))?;
    }
    let xml = mindmap_format::serialize(doc);
    atomic_write(path, xml.as_bytes(), false).map(|_| ())
}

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
    fn atomic_write_creates_and_replaces_with_backup() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("map.mm");
        let r1 = atomic_write(&target, b"v1", true).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v1");
        assert!(r1.backup_path.is_none());
        assert!(!dir.path().join("map.mm.bak").exists());

        let r2 = atomic_write(&target, b"v2", true).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v2");
        assert_eq!(fs::read(dir.path().join("map.mm.bak")).unwrap(), b"v1");
        assert!(r2.backup_path.is_some());

        let _ = atomic_write(&target, b"v3", true).unwrap();
        assert_eq!(fs::read(dir.path().join("map.mm.bak")).unwrap(), b"v2");
        assert_eq!(fs::read(&target).unwrap(), b"v3");
        // No leftover temp files.
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(!names.iter().any(|n| n.contains(".tmp-")), "{names:?}");
    }

    #[test]
    fn injected_failures_leave_original_intact_and_cleanup_temp() {
        for fp in [FailPoint::WriteTemp, FailPoint::SyncTemp, FailPoint::Rename] {
            let dir = tempdir().unwrap();
            let target = dir.path().join("map.mm");
            fs::write(&target, b"original").unwrap();
            set_fail_point(Some(fp));
            let err = atomic_write(&target, b"new content", true).unwrap_err();
            set_fail_point(None);
            assert!(matches!(err, FsError::Io { .. }), "{fp:?}: {err}");
            assert_eq!(fs::read(&target).unwrap(), b"original", "{fp:?}");
            let leftovers: Vec<_> = fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.contains(".tmp-"))
                .collect();
            assert!(leftovers.is_empty(), "{fp:?}: {leftovers:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn permissions_preserved() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let target = dir.path().join("perm.mm");
        fs::write(&target, b"old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        atomic_write(&target, b"new", true).unwrap();
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }

    #[test]
    fn save_document_roundtrip_and_backup() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("doc.mm");
        let mut doc = Document::new(1);
        doc.expect_node_mut(doc.root_id()).text = "Hello".into();
        let report = save_document(&target, &doc).unwrap();
        assert!(report.backup_path.is_none());
        let loaded = mindmap_format::parse_bytes(&fs::read(&target).unwrap()).unwrap();
        assert_eq!(
            loaded.document.expect_node(loaded.document.root_id()).text,
            "Hello"
        );
        doc.expect_node_mut(doc.root_id()).text = "Changed".into();
        save_document(&target, &doc).unwrap();
        assert_eq!(
            mindmap_format::parse_bytes(&fs::read(dir.path().join("doc.mm.bak")).unwrap())
                .unwrap()
                .document
                .expect_node(loaded.document.root_id())
                .text,
            "Hello"
        );
    }

    #[cfg(unix)]
    #[test]
    fn save_to_permission_denied_keeps_original() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let sub = dir.path().join("ro");
        fs::create_dir(&sub).unwrap();
        let target = sub.join("map.mm");
        fs::write(&target, b"original").unwrap();
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o555)).unwrap();
        let result = atomic_write(&target, b"new", true);
        // Running as root would bypass permissions; skip assertions in that case.
        if result.is_err() {
            assert_eq!(fs::read(&target).unwrap(), b"original");
        }
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn baseline_detects_external_modification_and_deletion() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("map.mm");
        fs::write(&path, b"v1").unwrap();
        let base = capture_baseline(&path).unwrap().unwrap();
        assert!(!is_externally_modified(&path, &base));
        fs::write(&path, b"v2 modified").unwrap();
        assert!(is_externally_modified(&path, &base));
        fs::remove_file(&path).unwrap();
        assert!(!is_externally_modified(&path, &base));
    }

    #[test]
    fn autosave_paths_and_roundtrip() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("notes.mm");
        let auto = autosave_path_for(&file);
        assert_eq!(auto, dir.path().join(".notes.mm.autosave"));
        let mut doc = Document::new(5);
        doc.expect_node_mut(doc.root_id()).text = "Recovered".into();
        write_autosave(&auto, &doc).unwrap();
        assert!(auto.exists());
        let parsed = mindmap_format::parse_bytes(&fs::read(&auto).unwrap()).unwrap();
        assert_eq!(
            parsed.document.expect_node(parsed.document.root_id()).text,
            "Recovered"
        );
        remove_autosave(&auto);
        assert!(!auto.exists());

        let cfg = dir.path().join("cfg");
        let untitled = untitled_autosave_path(&cfg);
        assert_eq!(untitled, cfg.join("recovery").join("untitled.mm"));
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

    #[test]
    fn settings_roundtrip_defaults_and_corruption() {
        let dir = tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.json"));
        let (s, warn) = store.load();
        assert_eq!(s, Settings::default());
        assert!(warn.is_none());

        let s = Settings {
            recent_files: vec![PathBuf::from("/tmp/a.mm")],
            last_open_dir: Some(PathBuf::from("/tmp")),
            window: WindowSettings {
                width: 1280.0,
                height: 800.0,
                maximized: true,
            },
            ..Settings::default()
        };
        store.save(&s).unwrap();
        let (loaded, warn) = store.load();
        assert!(warn.is_none());
        assert_eq!(loaded, s);

        // Invalid dimensions sanitize.
        fs::write(
            store.path(),
            br#"{"window":{"width":-5,"height":-10},"recent_files":[]}"#,
        )
        .unwrap();
        let (loaded, warn) = store.load();
        assert!(warn.is_none());
        assert_eq!(loaded.window, WindowSettings::default());
        assert!(!dir.path().join("settings.json.invalid").exists());

        // Malformed JSON renames to .invalid and restores defaults.
        fs::write(store.path(), b"{ not json").unwrap();
        let (loaded, warn) = store.load();
        assert!(warn.is_some());
        assert_eq!(loaded, Settings::default());
        assert!(dir.path().join("settings.json.invalid").exists());
        assert!(!store.path().exists());
    }

    #[test]
    fn settings_defaults_for_wrong_types() {
        let dir = tempdir().unwrap();
        let store = SettingsStore::new(dir.path().join("settings.json"));
        fs::write(
            store.path(),
            br#"{"window":{"width":-5,"height":-10},"recent_files":"nope"}"#,
        )
        .unwrap();
        let (loaded, warn) = store.load();
        // Wrong type for recent_files fails deserialization -> corrupt handling.
        assert!(warn.is_some());
        assert_eq!(loaded, Settings::default());

        fs::write(store.path(), br#"{"window":{"width":-5,"height":100}}"#).unwrap();
        let (loaded, warn) = store.load();
        assert!(warn.is_none());
        assert_eq!(loaded.window.width, DEFAULT_WINDOW_WIDTH);
        assert_eq!(loaded.window.height, DEFAULT_WINDOW_HEIGHT);
    }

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

    #[test]
    fn read_bytes_size_limit() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("missing.mm");
        assert!(matches!(read_bytes(&p), Err(FsError::Io { .. })));
        let p2 = dir.path().join("small.mm");
        fs::write(&p2, b"abc").unwrap();
        assert_eq!(read_bytes(&p2).unwrap(), b"abc");
    }

    #[cfg(unix)]
    #[test]
    fn read_only_permission_detection() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("ro.mm");
        fs::write(&p, b"x").unwrap();
        let mut perms = fs::metadata(&p).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&p, perms).unwrap();
        let meta = fs::metadata(&p).unwrap();
        assert!(meta.permissions().readonly());
        let mut perms = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(&p, perms).unwrap();
    }

    #[test]
    fn config_dir_env_override() {
        // This test manipulates a process-wide env var; keep it self-contained in one thread.
        let old = std::env::var_os("MIND_MY_BUSINESS_CONFIG_DIR");
        unsafe { std::env::set_var("MIND_MY_BUSINESS_CONFIG_DIR", "/tmp/mm-test-cfg") };
        assert_eq!(config_dir().unwrap(), PathBuf::from("/tmp/mm-test-cfg"));
        match old {
            Some(v) => unsafe { std::env::set_var("MIND_MY_BUSINESS_CONFIG_DIR", v) },
            None => unsafe { std::env::remove_var("MIND_MY_BUSINESS_CONFIG_DIR") },
        }
    }

    #[test]
    fn backup_failure_is_nonfatal_warning() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("map.mm");
        fs::write(&target, b"v1").unwrap();
        // Make the backup path a directory so fs::copy fails.
        fs::create_dir(dir.path().join("map.mm.bak")).unwrap();
        let report = atomic_write(&target, b"v2", true).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v2");
        assert!(report.backup_path.is_none());
        assert!(!report.warnings.is_empty());
    }

    #[test]
    fn read_bytes_rejects_oversized_file_via_metadata() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("huge.mm");
        let file = fs::File::create(&path).unwrap();
        file.set_len((MAX_FILE_BYTES as u64) + 1).unwrap();
        let err = read_bytes(&path).unwrap_err();
        assert!(matches!(err, FsError::TooLarge { .. }), "{err:?}");
    }

    #[test]
    fn is_file_read_only_detects_mode_bits() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("map.mm");
        fs::write(&path, b"x").unwrap();
        assert!(!is_file_read_only(&path));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o444);
            fs::set_permissions(&path, perms).unwrap();
            assert!(is_file_read_only(&path));
            let mut perms = fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o644);
            fs::set_permissions(&path, perms).unwrap();
        }
    }

    #[test]
    fn settings_read_only_directory_does_not_panic() {
        let dir = tempdir().unwrap();
        // Path under a regular file cannot create directories; save returns Err.
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, b"x").unwrap();
        let store = SettingsStore::new(blocker.join("settings.json"));
        let err = store.save(&Settings::default()).unwrap_err();
        assert!(matches!(err, FsError::Io { .. }));
    }
}
