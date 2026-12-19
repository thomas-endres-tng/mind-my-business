//! Per-user configuration directory and persisted settings.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::atomic::{WriteOptions, atomic_write};
use crate::recent::RECENT_FILES_LIMIT;
use crate::{FsError, create_private_dir_all, io_err};

/// Persisted window size defaults and lower bounds.
pub const DEFAULT_WINDOW_WIDTH: f32 = 1024.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 768.0;
pub const MIN_WINDOW_WIDTH: f32 = 640.0;
pub const MIN_WINDOW_HEIGHT: f32 = 480.0;

const CONFIG_DIR_ENV: &str = "MIND_MY_BUSINESS_CONFIG_DIR";
const APP_DIR_NAME: &str = "mind-my-business";

/// Resolves the platform configuration directory, honoring `MIND_MY_BUSINESS_CONFIG_DIR`.
pub fn config_dir() -> Result<PathBuf, FsError> {
    config_dir_from(|key| std::env::var_os(key))
}

/// Resolves the configuration directory from an environment lookup function.
fn config_dir_from(env: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, FsError> {
    let non_empty = |key: &str| {
        env(key)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = non_empty(CONFIG_DIR_ENV) {
        return Ok(dir);
    }
    if cfg!(target_os = "macos") {
        let home = non_empty("HOME").ok_or(FsError::ConfigDirUnavailable)?;
        Ok(home
            .join("Library")
            .join("Application Support")
            .join(APP_DIR_NAME))
    } else if cfg!(target_os = "windows") {
        if let Some(appdata) = non_empty("APPDATA") {
            return Ok(appdata.join(APP_DIR_NAME));
        }
        let profile = non_empty("USERPROFILE").ok_or(FsError::ConfigDirUnavailable)?;
        Ok(profile.join("AppData").join("Roaming").join(APP_DIR_NAME))
    } else {
        if let Some(xdg) = non_empty("XDG_CONFIG_HOME") {
            return Ok(xdg.join(APP_DIR_NAME));
        }
        let home = non_empty("HOME").ok_or(FsError::ConfigDirUnavailable)?;
        Ok(home.join(".config").join(APP_DIR_NAME))
    }
}

/// Creates a fresh, private, session-only configuration directory under the
/// system temp directory, for when no per-user config directory exists.
///
/// The name is unpredictable and the directory must not exist yet, so another
/// user cannot pre-create or redirect it.
pub fn fallback_config_dir() -> Result<PathBuf, FsError> {
    let base = std::env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut last_error = None;
    for attempt in 0..16u32 {
        let candidate = base.join(format!(
            "{APP_DIR_NAME}-{}-{nanos:x}-{attempt}",
            std::process::id()
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last_error = Some(e),
            Err(e) => return Err(io_err(&candidate, "create directory", e)),
        }
    }
    Err(io_err(
        &base,
        "create a private directory in",
        last_error.unwrap_or_else(|| io::Error::other("no unique name available")),
    ))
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
                // Best effort: a stale `.invalid` file may not exist, and if the rename
                // fails the corrupt file is simply overwritten by the next save.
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

    /// Atomically writes settings as an owner-only file; creates the parent directory.
    pub fn save(&self, settings: &Settings) -> Result<(), FsError> {
        let mut clean = settings.clone();
        clean.sanitize();
        let json = serde_json::to_vec_pretty(&clean)
            .map_err(|e| io_err(&self.path, "serialize settings for", io::Error::other(e)))?;
        if let Some(parent) = self.path.parent() {
            create_private_dir_all(parent)?;
        }
        atomic_write(&self.path, &json, WriteOptions::PRIVATE).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tempfile::tempdir;

    fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn config_dir_override_and_platform_defaults() {
        let dir = config_dir_from(env(&[(CONFIG_DIR_ENV, "/custom/cfg"), ("HOME", "/h")]));
        assert_eq!(dir.unwrap(), PathBuf::from("/custom/cfg"));

        // An empty override is ignored.
        let vars = [
            (CONFIG_DIR_ENV, ""),
            ("HOME", "/h"),
            ("APPDATA", "/appdata"),
            ("XDG_CONFIG_HOME", "/xdg"),
        ];
        let expected = if cfg!(target_os = "macos") {
            PathBuf::from("/h/Library/Application Support/mind-my-business")
        } else if cfg!(target_os = "windows") {
            PathBuf::from("/appdata").join("mind-my-business")
        } else {
            PathBuf::from("/xdg/mind-my-business")
        };
        assert_eq!(config_dir_from(env(&vars)).unwrap(), expected);
        assert_eq!(
            config_dir_from(env(&[])).unwrap_err(),
            FsError::ConfigDirUnavailable
        );
    }

    #[test]
    fn fallback_config_dir_is_fresh_and_private() {
        let a = fallback_config_dir().unwrap();
        let b = fallback_config_dir().unwrap();
        assert_ne!(a, b);
        assert!(a.is_dir() && b.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&a).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);
        }
        fs::remove_dir(a).unwrap();
        fs::remove_dir(b).unwrap();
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

    #[cfg(unix)]
    #[test]
    fn settings_file_and_new_config_dir_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let config = dir.path().join("new-config");
        let store = SettingsStore::new(config.join("settings.json"));
        store.save(&Settings::default()).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(store.path()), 0o600);
        assert_eq!(mode(&config), 0o700);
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
    fn settings_save_into_unusable_directory_returns_error() {
        let dir = tempdir().unwrap();
        // A path below a regular file cannot be created.
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, b"x").unwrap();
        let store = SettingsStore::new(blocker.join("settings.json"));
        let err = store.save(&Settings::default()).unwrap_err();
        assert!(matches!(err, FsError::Io { .. }));
    }
}
