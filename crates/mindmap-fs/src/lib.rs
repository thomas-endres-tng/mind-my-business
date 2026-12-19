//! Filesystem safety and persistence helpers: atomic writes, backups, autosave,
//! settings storage, recent files, and external-modification detection.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

mod atomic;
mod autosave;
mod baseline;
mod recent;
mod settings;

pub use atomic::{SaveReport, WriteOptions, atomic_write, backup_path_for, save_document};
pub use autosave::{
    AUTOSAVE_INTERVAL, AutosaveTracker, autosave_path_for, recovery_dir, remove_autosave,
    should_autosave, untitled_autosave_path, write_autosave,
};
pub use baseline::{
    FileBaseline, capture_baseline, is_externally_modified, is_file_read_only, read_bytes,
};
pub use recent::{RECENT_FILES_LIMIT, add_recent, remove_recent};
pub use settings::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, Settings,
    SettingsStore, WindowSettings, config_dir, fallback_config_dir,
};

pub(crate) use mindmap_format::MAX_FILE_BYTES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    Io {
        path: PathBuf,
        action: &'static str,
        message: String,
    },
    TooLarge {
        path: PathBuf,
        size: u64,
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

pub(crate) fn io_err(path: &Path, action: &'static str, err: io::Error) -> FsError {
    FsError::Io {
        path: path.to_path_buf(),
        action,
        message: err.to_string(),
    }
}

/// Creates a directory (and missing parents) readable only by the current user on Unix.
pub(crate) fn create_private_dir_all(path: &Path) -> Result<(), FsError> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(path)
        .map_err(|e| io_err(path, "create directory", e))
}
