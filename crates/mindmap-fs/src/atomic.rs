//! Crash-safe file replacement with optional backup.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use mindmap_model::Document;

use crate::{FsError, io_err};

/// Maximum number of symbolic links followed when resolving a save target.
const MAX_SYMLINK_HOPS: usize = 40;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// How [`atomic_write`] treats backups and permissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteOptions {
    /// Copy an existing target to `<file>.bak` before replacing it.
    pub backup: bool,
    /// Owner-only permissions (0600 on Unix) regardless of the existing file.
    /// Otherwise an existing target keeps its permissions and new files get the
    /// platform default.
    pub private: bool,
}

impl WriteOptions {
    /// User documents: keep permissions, keep one backup.
    pub const DOCUMENT: Self = Self {
        backup: true,
        private: false,
    };
    /// Autosaves, settings and other per-user state.
    pub const PRIVATE: Self = Self {
        backup: false,
        private: true,
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveReport {
    pub backup_path: Option<PathBuf>,
    pub warnings: Vec<String>,
}

pub fn backup_path_for(target: &Path) -> PathBuf {
    sibling_path(target, "", ".bak")
}

fn temp_path_for(target: &Path) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let suffix = format!(".tmp-{}-{nanos}-{n}", std::process::id());
    sibling_path(target, ".", &suffix)
}

fn sibling_path(target: &Path, prefix: &str, suffix: &str) -> PathBuf {
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "map.mm".to_string());
    target
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{prefix}{file_name}{suffix}"))
}

/// Follows symbolic links so saving updates the linked file instead of
/// replacing the link itself. Dangling links resolve to their destination.
fn resolve_symlinks(target: &Path) -> io::Result<PathBuf> {
    let mut current = target.to_path_buf();
    for _ in 0..MAX_SYMLINK_HOPS {
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let destination = fs::read_link(&current)?;
                current = if destination.is_absolute() {
                    destination
                } else {
                    current
                        .parent()
                        .unwrap_or_else(|| Path::new("."))
                        .join(destination)
                };
            }
            _ => return Ok(current),
        }
    }
    Err(io::Error::other("too many levels of symbolic links"))
}

/// Injected failures for testing each step of [`atomic_write`].
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailPoint {
    WriteTemp,
    SyncTemp,
    Rename,
}

#[cfg(test)]
thread_local! {
    static FAIL_POINT: std::cell::Cell<Option<FailPoint>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_fail_point(fp: Option<FailPoint>) {
    FAIL_POINT.with(|c| c.set(fp));
}

#[cfg(test)]
fn fail_point_hit(point: FailPoint) -> Option<io::Error> {
    FAIL_POINT.with(|c| {
        (c.get() == Some(point)).then(|| {
            c.set(None);
            io::Error::other(format!("injected {point:?} failure"))
        })
    })
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
enum FailPoint {
    WriteTemp,
    SyncTemp,
    Rename,
}

#[cfg(not(test))]
#[inline(always)]
fn fail_point_hit(_point: FailPoint) -> Option<io::Error> {
    None
}

/// Creates the temporary file with its final permissions already applied, so
/// its content is never more widely readable than the target will be.
fn create_temp(
    path: &Path,
    options: WriteOptions,
    existing: Option<&fs::Metadata>,
) -> io::Result<File> {
    let mut open = OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if options.private {
            open.mode(0o600);
        } else if let Some(meta) = existing {
            open.mode(meta.permissions().mode() & 0o7777);
        }
    }
    #[cfg(not(unix))]
    let _ = (options, existing);
    open.open(path)
}

/// Atomically writes `bytes` to `target`: temp file in the same directory,
/// flush and sync, optional backup, rename, directory sync. Symbolic links are
/// followed. On error the target is untouched and the temp file is removed.
pub fn atomic_write(
    target: &Path,
    bytes: &[u8],
    options: WriteOptions,
) -> Result<SaveReport, FsError> {
    let target = resolve_symlinks(target).map_err(|e| io_err(target, "resolve", e))?;
    let target = target.as_path();
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| io_err(parent, "create directory", e))?;
    let existing = fs::metadata(target).ok().filter(|m| m.is_file());

    // 1. Create, write and sync the temp file.
    let mut attempt = 0u32;
    let (temp_path, mut temp_file) = loop {
        let candidate = temp_path_for(target);
        match create_temp(&candidate, options, existing.as_ref()) {
            Ok(f) => break (candidate, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 5 => attempt += 1,
            Err(e) => return Err(io_err(&candidate, "create temporary file", e)),
        }
    };
    let written = temp_file
        .write_all(bytes)
        .and_then(|()| temp_file.flush())
        .and_then(|()| fail_point_hit(FailPoint::WriteTemp).map_or(Ok(()), Err))
        .map_err(|e| ("write temporary file", e))
        .and_then(|()| {
            temp_file
                .sync_all()
                .and_then(|()| fail_point_hit(FailPoint::SyncTemp).map_or(Ok(()), Err))
                .map_err(|e| ("sync temporary file", e))
        });
    drop(temp_file);
    if let Err((action, e)) = written {
        let _ = fs::remove_file(&temp_path);
        return Err(io_err(&temp_path, action, e));
    }

    // 2. Apply exact permissions (the creation mode above is reduced by the umask).
    let permissions = if options.private {
        private_permissions(&temp_path)
    } else {
        existing.as_ref().map(fs::Metadata::permissions)
    };
    if let Some(permissions) = permissions {
        let _ = fs::set_permissions(&temp_path, permissions);
    }

    // 3. Backup the existing target (best effort, only after temp is fully written).
    let mut report = SaveReport {
        backup_path: None,
        warnings: Vec::new(),
    };
    if options.backup && existing.is_some() {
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
    if let Err(e) =
        fail_point_hit(FailPoint::Rename).map_or_else(|| fs::rename(&temp_path, target), Err)
    {
        let _ = fs::remove_file(&temp_path);
        return Err(io_err(target, "replace", e));
    }

    // 5. Best-effort directory sync on Unix so the rename itself is durable.
    #[cfg(unix)]
    {
        let _ = File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(report)
}

#[cfg(unix)]
fn private_permissions(_path: &Path) -> Option<fs::Permissions> {
    use std::os::unix::fs::PermissionsExt;
    Some(fs::Permissions::from_mode(0o600))
}

/// Windows has no mode bits; per-user directories already restrict access via ACLs.
#[cfg(not(unix))]
fn private_permissions(_path: &Path) -> Option<fs::Permissions> {
    None
}

/// Serializes and atomically saves a document with backup creation.
pub fn save_document(target: &Path, doc: &Document) -> Result<SaveReport, FsError> {
    let xml = mindmap_format::serialize(doc);
    atomic_write(target, xml.as_bytes(), WriteOptions::DOCUMENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn leftover_temps(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp-"))
            .collect()
    }

    #[test]
    fn atomic_write_creates_and_replaces_with_backup() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("map.mm");
        let r1 = atomic_write(&target, b"v1", WriteOptions::DOCUMENT).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v1");
        assert!(r1.backup_path.is_none());
        assert!(!dir.path().join("map.mm.bak").exists());

        let r2 = atomic_write(&target, b"v2", WriteOptions::DOCUMENT).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v2");
        assert_eq!(fs::read(dir.path().join("map.mm.bak")).unwrap(), b"v1");
        assert!(r2.backup_path.is_some());

        atomic_write(&target, b"v3", WriteOptions::DOCUMENT).unwrap();
        assert_eq!(fs::read(dir.path().join("map.mm.bak")).unwrap(), b"v2");
        assert_eq!(fs::read(&target).unwrap(), b"v3");
        assert!(leftover_temps(dir.path()).is_empty());
    }

    #[test]
    fn injected_failures_leave_original_intact_and_cleanup_temp() {
        for fp in [FailPoint::WriteTemp, FailPoint::SyncTemp, FailPoint::Rename] {
            let dir = tempdir().unwrap();
            let target = dir.path().join("map.mm");
            fs::write(&target, b"original").unwrap();
            set_fail_point(Some(fp));
            let err = atomic_write(&target, b"new content", WriteOptions::DOCUMENT).unwrap_err();
            set_fail_point(None);
            assert!(matches!(err, FsError::Io { .. }), "{fp:?}: {err}");
            assert_eq!(fs::read(&target).unwrap(), b"original", "{fp:?}");
            let leftovers = leftover_temps(dir.path());
            assert!(leftovers.is_empty(), "{fp:?}: {leftovers:?}");
        }
    }

    #[test]
    fn backup_failure_is_nonfatal_warning() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("map.mm");
        fs::write(&target, b"v1").unwrap();
        // Make the backup path a directory so fs::copy fails.
        fs::create_dir(dir.path().join("map.mm.bak")).unwrap();
        let report = atomic_write(&target, b"v2", WriteOptions::DOCUMENT).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"v2");
        assert!(report.backup_path.is_none());
        assert!(!report.warnings.is_empty());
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
        let root = loaded.document.root_id();
        assert_eq!(loaded.document.expect_node(root).text, "Hello");
        doc.expect_node_mut(doc.root_id()).text = "Changed".into();
        save_document(&target, &doc).unwrap();
        let backup = fs::read(dir.path().join("doc.mm.bak")).unwrap();
        let backup = mindmap_format::parse_bytes(&backup).unwrap().document;
        assert_eq!(backup.expect_node(backup.root_id()).text, "Hello");
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use std::os::unix::fs::{PermissionsExt, symlink};

        fn mode(path: &Path) -> u32 {
            fs::metadata(path).unwrap().permissions().mode() & 0o777
        }

        #[test]
        fn document_permissions_preserved() {
            let dir = tempdir().unwrap();
            let target = dir.path().join("perm.mm");
            fs::write(&target, b"old").unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
            atomic_write(&target, b"new", WriteOptions::DOCUMENT).unwrap();
            assert_eq!(mode(&target), 0o640);
        }

        #[test]
        fn private_files_are_owner_only_even_when_target_was_not() {
            let dir = tempdir().unwrap();
            let fresh = dir.path().join("fresh.autosave");
            atomic_write(&fresh, b"x", WriteOptions::PRIVATE).unwrap();
            assert_eq!(mode(&fresh), 0o600);
            let existing = dir.path().join("existing.autosave");
            fs::write(&existing, b"old").unwrap();
            fs::set_permissions(&existing, fs::Permissions::from_mode(0o644)).unwrap();
            atomic_write(&existing, b"new", WriteOptions::PRIVATE).unwrap();
            assert_eq!(mode(&existing), 0o600);
        }

        #[test]
        fn temp_file_never_has_wider_permissions_than_target() {
            let dir = tempdir().unwrap();
            let target = dir.path().join("secret.mm");
            fs::write(&target, b"old").unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
            let meta = fs::metadata(&target).unwrap();
            let temp = dir.path().join(".probe.tmp");
            let file = create_temp(&temp, WriteOptions::DOCUMENT, Some(&meta)).unwrap();
            drop(file);
            assert_eq!(mode(&temp) & !0o600, 0, "temp mode {:o}", mode(&temp));
        }

        #[test]
        fn saving_through_a_symlink_updates_the_linked_file() {
            let dir = tempdir().unwrap();
            let real_dir = dir.path().join("real");
            fs::create_dir(&real_dir).unwrap();
            let real = real_dir.join("map.mm");
            fs::write(&real, b"v1").unwrap();
            let link = dir.path().join("link.mm");
            symlink(&real, &link).unwrap();

            let report = atomic_write(&link, b"v2", WriteOptions::DOCUMENT).unwrap();
            assert!(
                fs::symlink_metadata(&link)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(fs::read(&real).unwrap(), b"v2");
            assert_eq!(report.backup_path, Some(real_dir.join("map.mm.bak")));
            assert_eq!(fs::read(real_dir.join("map.mm.bak")).unwrap(), b"v1");
        }

        #[test]
        fn relative_and_dangling_symlinks_resolve_to_their_destination() {
            let dir = tempdir().unwrap();
            let link = dir.path().join("link.mm");
            symlink("target.mm", &link).unwrap();
            atomic_write(&link, b"created", WriteOptions::DOCUMENT).unwrap();
            assert_eq!(fs::read(dir.path().join("target.mm")).unwrap(), b"created");
            assert!(
                fs::symlink_metadata(&link)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
        }

        #[test]
        fn symlink_loops_are_reported() {
            let dir = tempdir().unwrap();
            let a = dir.path().join("a.mm");
            let b = dir.path().join("b.mm");
            symlink(&b, &a).unwrap();
            symlink(&a, &b).unwrap();
            assert!(atomic_write(&a, b"x", WriteOptions::DOCUMENT).is_err());
        }

        #[test]
        fn save_into_read_only_directory_keeps_original() {
            let dir = tempdir().unwrap();
            let sub = dir.path().join("ro");
            fs::create_dir(&sub).unwrap();
            let target = sub.join("map.mm");
            fs::write(&target, b"original").unwrap();
            fs::set_permissions(&sub, fs::Permissions::from_mode(0o555)).unwrap();
            // Privileged users (e.g. root in containers) bypass directory permissions.
            let probe = sub.join("probe");
            if fs::write(&probe, b"").is_ok() {
                let _ = fs::remove_file(&probe);
                fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
                eprintln!("skipping: directory permissions are not enforced for this user");
                return;
            }
            let result = atomic_write(&target, b"new", WriteOptions::DOCUMENT);
            fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(matches!(result, Err(FsError::Io { .. })), "{result:?}");
            assert_eq!(fs::read(&target).unwrap(), b"original");
            assert!(leftover_temps(&sub).is_empty());
        }
    }
}
