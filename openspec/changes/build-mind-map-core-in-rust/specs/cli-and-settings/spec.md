## ADDED Requirements

### Requirement: Command-line interface
The binary `mind-my-business` SHALL accept the following invocation forms:
- `mind-my-business` — launch with a new untitled map;
- `mind-my-business <FILE>` — if `<FILE>` exists and is readable, launch and open it through the normal load flow; if `<FILE>` does not exist or is a directory, print an error to stderr and exit with status 1 without opening a window;
- `mind-my-business --help` / `-h` — print usage, options, and exit codes to stdout and exit 0;
- `mind-my-business --version` / `-V` — print the application name and version to stdout and exit 0;
- unknown options or more than one positional file — print a usage error to stderr and exit 2.

#### Scenario: Launch with no arguments
- **WHEN** the user runs `mind-my-business` with no arguments
- **THEN** a window opens with a new untitled map containing the root node `New Mindmap`

#### Scenario: Launch with existing file
- **WHEN** the user runs `mind-my-business /home/user/maps/plan.mm` and the file exists and is valid
- **THEN** a window opens showing that map with the root selected and the initial view applied

#### Scenario: Launch with nonexistent file
- **WHEN** the user runs `mind-my-business /no/such/file.mm`
- **THEN** stderr reports that the file does not exist, the process exits with status 1, and no window is shown

#### Scenario: Help and version
- **WHEN** the user runs `mind-my-business --help` or `mind-my-business --version`
- **THEN** the requested text is printed to stdout, no window opens, and the exit code is 0

#### Scenario: Invalid usage
- **WHEN** the user runs `mind-my-business --unknown-flag` or `mind-my-business a.mm b.mm`
- **THEN** a usage error is printed to stderr and the exit code is 2

### Requirement: Exit status codes
The application SHALL exit with status 0 after a normal quit, with status 1 when startup fails due to a file load error or a runtime fatal error reported before opening, and with status 2 for command-line usage errors. A failed open triggered from inside the running GUI SHALL NOT terminate the process.

#### Scenario: Normal quit exits zero
- **WHEN** the user closes a clean window or quits normally
- **THEN** the process exits with status 0

#### Scenario: Startup file failure exits one
- **WHEN** the file supplied on the command line exists but contains malformed XML
- **THEN** the application reports the error (stderr and/or error dialog before exit) and exits with a non-zero status without modifying the file

### Requirement: Settings file location
The system SHALL store persistent user settings as a human-readable JSON file in the platform configuration directory:
- macOS: `~/Library/Application Support/mind-my-business/settings.json`
- Windows: `%APPDATA%\mind-my-business\settings.json`
- Linux: `$XDG_CONFIG_HOME/mind-my-business/settings.json`, falling back to `~/.config/mind-my-business/settings.json`.

The environment variable `MIND_MY_BUSINESS_CONFIG_DIR`, when set and non-empty, SHALL override the configuration directory root (used for tests and portable setups).

#### Scenario: Settings written in platform config directory
- **WHEN** the application saves recent files on Linux with `XDG_CONFIG_HOME=/tmp/cfg`
- **THEN** settings are written to `/tmp/cfg/mind-my-business/settings.json`

#### Scenario: Environment override honored
- **WHEN** `MIND_MY_BUSINESS_CONFIG_DIR=/tmp/testcfg` is set
- **THEN** all settings and untitled recovery files use `/tmp/testcfg` regardless of OS defaults

### Requirement: Persisted settings content
The settings file SHALL store: `recent_files` (array of up to 10 absolute path strings, most recent first), `last_open_dir` (optional path), `last_save_dir` (optional path), and `window` (`width`, `height`, `maximized`). Missing fields SHALL take documented defaults (empty recent list, no last dirs, 1024×768, not maximized). Unknown JSON fields SHALL be ignored and preserved or dropped without error.

#### Scenario: Round-trip settings
- **WHEN** the user opens a file, saves as another file, resizes the window, and restarts
- **THEN** recent files, last directories, and window size are restored from the JSON settings

#### Scenario: Defaults for fresh install
- **WHEN** no settings file exists
- **THEN** the application starts with default window size, empty recent list, and default file dialog directories without error

### Requirement: Settings resilience and atomicity
The system SHALL read settings safely: a missing file yields defaults silently; unreadable, malformed JSON, or wrong-typed fields SHALL produce a warning and fall back to defaults without crashing. If possible, a corrupt settings file SHALL be renamed to `settings.json.invalid` before being overwritten. Settings writes SHALL be atomic (temp file + rename) and write failures MUST NOT crash the app or affect document editing; failures are logged to stderr.

#### Scenario: Corrupt settings file
- **WHEN** `settings.json` contains truncated invalid JSON at startup
- **THEN** the application starts with default settings, logs a warning, and does not crash

#### Scenario: Read-only config directory
- **WHEN** the settings directory is not writable
- **THEN** the application still runs and edits documents; settings changes are simply not persisted and a warning is logged

#### Scenario: Invalid window dimensions
- **WHEN** settings contain `width: -5` or non-numeric dimensions
- **THEN** defaults are used for window size and the rest of the valid settings are still applied where possible

### Requirement: No network, telemetry, or hidden persistence
The system SHALL make no network connections and collect no telemetry. Persistent data SHALL be limited to the settings file, recent-file paths, window geometry, map files explicitly saved by the user, their `.bak` backups, and autosave/recovery files in the documented locations.

#### Scenario: Fresh profile shows only documented files
- **WHEN** the user runs the app with an isolated config directory, opens a map, edits it, and saves
- **THEN** the only files created outside the user's map directory are the documented settings/recovery files in that config directory, and no network traffic occurs
