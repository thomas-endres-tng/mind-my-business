## ADDED Requirements

### Requirement: New, Open, and Open Recent lifecycle
The system SHALL provide `New` (`Primary+N`), `Open…` (`Primary+O`), and `Open Recent ▸` menu commands. Opening SHALL use a native file dialog filtered to `.mm` files by default (with an option to show all files), load the selected file using `mm-file-format`, replace the current document on success, remember the file's directory as `last_open_dir`, and add the file to the recent-files list. Open Recent SHALL list up to 10 existing recently opened files, most recent first, with a `Clear Recent` action.

#### Scenario: Open a valid file
- **WHEN** the user opens `/tmp/maps/plan.mm` through the file dialog
- **THEN** the document is replaced by the loaded map, the window title shows `plan.mm — mind-my-business` without a dirty marker, and `plan.mm` becomes the newest recent entry

#### Scenario: Open failure preserves current document
- **WHEN** opening a selected file fails due to malformed XML or an unreadable path
- **THEN** an error dialog is shown and the previously open document, its dirty state, and its undo history remain intact

#### Scenario: Recent files list prunes missing paths
- **WHEN** a recent entry points to a file that no longer exists and the user selects it
- **THEN** the entry is removed from the recent list, a non-blocking message states that the file no longer exists, and the current document is not replaced

#### Scenario: Clear recent files
- **WHEN** the user selects `File > Open Recent > Clear Recent`
- **THEN** the recent list is emptied in memory and in settings while the current document stays open

#### Scenario: Cancel file dialog
- **WHEN** the user cancels the native Open dialog
- **THEN** no document change occurs and no error is shown

### Requirement: Save and Save As
The system SHALL provide `Save` (`Primary+S`) and `Save As…` (`Primary+Shift+S`). `Save` SHALL save to the document's current path, or behave as `Save As…` for an untitled document. `Save As…` SHALL use a native save dialog with default name `Untitled.mm`, default directory `last_save_dir`, and `.mm` appended when the chosen filename has no extension. Saving SHALL serialize using `mm-file-format`, write atomically, and on success clear the dirty flag, update the window title, update the document's path (for Save As), update last save directory, and add the path to recent files.

#### Scenario: Save existing document
- **WHEN** the user edits a map and presses Primary+S
- **THEN** the file at the current path is atomically replaced with the serialized document, the dirty marker disappears, and a brief `Saved` status message appears

#### Scenario: Save untitled invokes Save As
- **WHEN** the user invokes Save on a document that has never been saved
- **THEN** the native Save As dialog opens and no write occurs until the user confirms a path

#### Scenario: Extension added on Save As
- **WHEN** the user enters `ideas` as the Save As filename
- **THEN** the file is saved as `ideas.mm`

#### Scenario: Save As updates document identity
- **WHEN** a document originally at `/a/one.mm` is saved via Save As to `/b/two.mm`
- **THEN** the document's path becomes `/b/two.mm`, the title shows `two.mm`, the recent list gains `/b/two.mm`, and the document is clean

#### Scenario: Cancel Save As does nothing
- **WHEN** the user cancels the native Save As dialog
- **THEN** the document stays dirty, its path is unchanged, and no file is written

### Requirement: Atomic file writes
The system SHALL write saved data to a temporary file in the same directory as the target, flush and sync it, preserve the target's permissions where the platform supports it, and then atomically replace the target (rename). On any write, sync, permission, or rename error the system SHALL delete the temporary file, leave the original target file untouched, keep the document dirty, and show an error dialog.

#### Scenario: Failure during temporary write preserves original
- **WHEN** an injected error occurs while writing the temporary file
- **THEN** the original file remains byte-for-byte unchanged, the temp file is removed, the document remains dirty, and an error dialog is displayed

#### Scenario: Interrupted replace leaves valid file
- **WHEN** the process is killed after the temp file is fully written but before or after rename
- **THEN** the target is either the complete old file or the complete new file, never a truncated mixture

#### Scenario: Existing permissions preserved
- **WHEN** a file with mode `0640` on Unix is saved
- **THEN** the replaced file retains mode `0640` (subject to platform support)

#### Scenario: Permission denied reports error
- **WHEN** the user saves to a file or directory they cannot write
- **THEN** an error dialog explains the failure, the original file (if any) is unchanged, and the document remains dirty

### Requirement: Single rotating backup file
Before replacing an existing file on Save or Save As over an existing file, the system SHALL copy the existing on-disk file to `<file>.bak` in the same directory, overwriting any previous `.bak`. Backups SHALL NOT be created for new files or when the target does not yet exist. A backup failure SHALL be reported as a non-fatal warning and SHALL NOT prevent the save from proceeding. Backup files SHALL NOT be created when the save would fail before replacement.

#### Scenario: Backup created before overwrite
- **WHEN** an existing `notes.mm` containing version 1 is saved with version 2 content
- **THEN** `notes.mm.bak` contains version 1 content and `notes.mm` contains version 2 content

#### Scenario: Backup rotates
- **WHEN** `notes.mm` is saved a second time after another edit
- **THEN** `notes.mm.bak` contains the previous saved version (version 2), replacing the older backup

#### Scenario: No backup for new file
- **WHEN** a new document is saved as `fresh.mm` in a directory without that file
- **THEN** no `fresh.mm.bak` is created

#### Scenario: Backup failure does not block save
- **WHEN** creating the `.bak` copy fails but the target itself is writable
- **THEN** the save still completes successfully, the document becomes clean, and a non-modal warning is logged or shown in the status area

### Requirement: Autosave for dirty documents
The system SHALL periodically (every 60 seconds while a document is dirty and changed since the last autosave) write an autosave snapshot atomically. For path-backed documents the snapshot SHALL be `<dir>/.<filename>.autosave` (for example `.notes.mm.autosave`); for untitled documents it SHALL be stored as `<config-dir>/recovery/untitled.mm`. Autosave MUST NOT modify the original map file, the document path, the dirty flag, or the undo history. A successful manual save or a discard action SHALL delete the corresponding autosave file. Autosave failures SHALL be logged and SHALL NOT interrupt editing.

#### Scenario: Autosave writes snapshot while dirty
- **WHEN** a saved document has unsaved edits at the 60-second autosave tick
- **THEN** `.notes.mm.autosave` contains the current in-memory map including unsaved edits, while `notes.mm` remains at its last manually saved content and the document stays dirty

#### Scenario: Autosave skipped when clean
- **WHEN** the document has no changes since the last save or last autosave
- **THEN** no autosave file is written

#### Scenario: Manual save removes autosave
- **WHEN** a document with an autosave file is manually saved successfully
- **THEN** the autosave file is deleted

#### Scenario: Autosave write failure is non-fatal
- **WHEN** writing the autosave snapshot fails due to disk permissions
- **THEN** the failure is logged or shown as a non-blocking warning and editing continues normally

### Requirement: Crash recovery prompt
On opening a file for which a sibling autosave file exists, or on application startup when `<config-dir>/recovery/untitled.mm` exists, the system SHALL prompt the user to `Recover` or `Discard` the autosaved changes. Choosing Recover SHALL attempt to load the autosave as a document associated with the original path (for a sibling autosave) or as an untitled document (for the recovery file), mark it dirty, and keep the autosave until the next manual save. Choosing Discard SHALL delete the autosave and continue opening the original file (for a sibling autosave) or discard the untitled recovery. If the autosave cannot be parsed, the system SHALL report an error and leave the original file untouched.

#### Scenario: Recover unsaved edits after crash
- **WHEN** the application restarts after a crash with `.notes.mm.autosave` present and the user opens `notes.mm` and chooses Recover
- **THEN** the editor shows the autosaved document content with `notes.mm` as its path, marked dirty, and saving overwrites `notes.mm` and removes the autosave file

#### Scenario: Discard autosave
- **WHEN** the recovery prompt for `notes.mm` is shown and the user chooses Discard
- **THEN** `.notes.mm.autosave` is deleted and `notes.mm` is loaded normally

#### Scenario: Corrupt autosave handled safely
- **WHEN** the autosave file exists but contains malformed XML and the user chooses Recover
- **THEN** an error dialog is shown, the original file remains untouched and usable, and the application does not crash

#### Scenario: Untitled recovery on startup
- **WHEN** the application starts and `<config-dir>/recovery/untitled.mm` exists from a previous crashed session
- **THEN** the application prompts Recover/Discard before showing the new untitled map; Recover opens the recovery file as a dirty untitled document, while Discard deletes it and creates a fresh untitled map; the recovery file is never deleted without user consent

### Requirement: Unsaved changes prompt
When the document is dirty and the user attempts New, Open, Quit/Close window, or drop/open another file, the system SHALL show a modal prompt with `Save`, `Don't Save`, and `Cancel`. `Save` SHALL perform the save flow (including Save As for untitled documents) and continue the original action only if the save succeeds. `Don't Save` SHALL discard changes, delete any autosave for that document, and continue. `Cancel` SHALL abort the pending action and keep the current document open and unchanged.

#### Scenario: Cancel aborts close
- **WHEN** the document is dirty and the user closes the window and chooses Cancel
- **THEN** the window stays open with the document and undo history intact

#### Scenario: Don't Save discards changes
- **WHEN** the document is dirty and the user chooses New, then selects Don't Save
- **THEN** the current edits are discarded, any autosave for that document is removed, and a fresh untitled map is created

#### Scenario: Save then continue
- **WHEN** the document is dirty and the user chooses Open, then Save, and the save succeeds
- **THEN** the document is saved and clean, and the Open dialog appears to choose the next file

#### Scenario: Failed save cancels pending action
- **WHEN** the user chooses Save in the prompt but the save fails or the Save As dialog is cancelled
- **THEN** the originally requested action (New/Open/Close) is not performed and the document remains open and dirty

### Requirement: Window close and application quit
The system SHALL handle window-close requests and application quit requests through the unsaved-changes prompt. On a clean document, closing SHALL exit immediately. Closing or quitting MUST NOT silently discard dirty changes.

#### Scenario: Close clean document exits
- **WHEN** the document is clean and the user closes the window or quits
- **THEN** the application exits without a prompt

#### Scenario: Quit with dirty document prompts
- **WHEN** the document is dirty and the user quits with the OS shortcut or menu
- **THEN** the Save/Don't Save/Cancel prompt appears and Cancel keeps the application running

### Requirement: External modification conflict detection
The system SHALL record a baseline of the last loaded or saved file's modification time, size, and content hash. Before saving and when the window regains focus after loading a path-backed file, it SHALL check whether the file on disk differs from the baseline. If the file was modified externally, the system SHALL NOT silently overwrite it; it SHALL present a conflict dialog with `Overwrite`, `Save As…`, and `Cancel`. `Overwrite` proceeds with the save; `Save As…` opens the save dialog; `Cancel` aborts the save and keeps the document dirty. If the file was deleted externally, saving SHALL be allowed (creating the file) without a conflict.

#### Scenario: External edit detected before save
- **WHEN** another program modifies `notes.mm` after it was opened and the user presses Save
- **THEN** a conflict dialog appears offering Overwrite, Save As…, and Cancel, and no write occurs until the user chooses

#### Scenario: Overwrite chosen
- **WHEN** the conflict dialog is shown and the user chooses Overwrite
- **THEN** the normal atomic save/backup flow runs and the document becomes clean with the new on-disk baseline

#### Scenario: Cancel conflict keeps dirty
- **WHEN** the conflict dialog is shown and the user chooses Cancel
- **THEN** the disk file is unchanged and the document remains dirty

#### Scenario: Conflict surfaced on window focus
- **WHEN** the window regains focus and the on-disk file's baseline differs while the document is clean
- **THEN** a non-destructive notice or conflict dialog informs the user; the document is not silently overwritten or reloaded

### Requirement: Read-only files
The system SHALL allow opening files without write permission. Such a document SHALL be marked read-only in the status bar and window title; normal Save SHALL fail with an explanatory error suggesting Save As, while Save As to a writable location SHALL succeed.

#### Scenario: Open read-only file
- **WHEN** a user opens a `.mm` file with read-only permissions
- **THEN** the map loads and the window indicates read-only state

#### Scenario: Save As escapes read-only
- **WHEN** a read-only document is edited and saved via Save As to a writable path
- **THEN** the new file is written successfully, the document now refers to the new path, and read-only indication clears

### Requirement: File drag-and-drop and OS open events
The system SHALL accept a dropped `.mm` file (or any file offered by the OS open-file event, double-clicked file association, or CLI argument) through the same open flow, including the unsaved-changes prompt and error handling. Dropping multiple files SHALL open the first supported file and ignore the rest with a status message.

#### Scenario: Drop a map file on window
- **WHEN** the user drops `plan.mm` onto the application window
- **THEN** the open flow runs for `plan.mm`, prompting to save first if the current document is dirty

#### Scenario: Drop non-map file
- **WHEN** the user drops a file that fails `.mm` loading
- **THEN** an error dialog is shown and the current document is preserved

### Requirement: Recent files persistence
The system SHALL persist up to 10 recent file paths in user settings across sessions, deduplicated by canonical path (keeping the most recent position), newest first, and SHALL ignore failures to persist without affecting the editing session.

#### Scenario: Recent list survives restart
- **WHEN** the user opens `a.mm` and then `b.mm`, quits, and restarts
- **THEN** `File > Open Recent` lists `b.mm` first and `a.mm` second

#### Scenario: Duplicate recent entries collapse
- **WHEN** `a.mm` is opened again after `b.mm`
- **THEN** the list contains `a.mm` once at the top followed by `b.mm`

### Requirement: Save preserves file content semantics
Saving SHALL serialize the entire current in-memory document, including unsupported content preserved from the loaded file, and SHALL NOT write partial files, lock files, or extra files other than the single `.bak` backup and autosave file described above. Temporary files SHALL be cleaned up on success and failure.

#### Scenario: Only expected files after save
- **WHEN** a map is saved successfully
- **THEN** the directory contains the target file and at most its `.bak` backup, and no leftover temporary files from the save

#### Scenario: Preserved content written on save
- **WHEN** a loaded map with unsupported elements is saved after core edits
- **THEN** the saved file contains the core edits plus the preserved unsupported elements from the `mm-file-format` rules
