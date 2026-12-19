## ADDED Requirements

### Requirement: User-visible error reporting
The system SHALL present every user-triggered failure as a clear, non-crashing response: a modal error dialog for open/save/conflict failures with a concise summary, the affected path where relevant, an expandable technical-details section, and an OK/Dismiss button; inline validation messages for color input; and non-modal status/log messages for non-fatal warnings such as autosave or backup failures. Error dialogs MUST NOT contain raw panic backtraces in the primary message.

#### Scenario: Open error dialog content
- **WHEN** opening a malformed `.mm` file fails
- **THEN** an error dialog shows a plain summary naming the file and the parse problem, expandable technical details including position, and an OK button that returns focus to the unchanged editor

#### Scenario: Save error dialog content
- **WHEN** saving fails due to permissions or disk full
- **THEN** an error dialog explains the operation failed, states that the original file was not changed, and returns to the dirty document after dismissal

### Requirement: All-or-nothing loading
File loading SHALL be atomic with respect to application state: a failure at any stage (I/O, decoding, XML parsing, validation, limits) MUST leave the previously open document, its dirty flag, undo history, selection, and viewport untouched. No partially parsed nodes may be displayed.

#### Scenario: Parse failure leaves previous document intact
- **WHEN** the user has an edited dirty document open and attempts to open a corrupt file
- **THEN** after dismissing the error, the dirty document is still open with its exact content, selection, undo stack, and unsaved-changes state

### Requirement: Never silently lose data on save
A failed or cancelled save MUST NOT modify the on-disk target file, MUST keep the document dirty, and MUST NOT clear the undo history or change the document path. Temporary files MUST be removed on failure. Autosave files MUST remain available for recovery.

#### Scenario: Save failure invariants
- **WHEN** an atomic save fails at any step before replacement completes
- **THEN** the target file content on disk is unchanged, the temp file is gone, the document remains dirty, and autosave remains active

#### Scenario: Cancelled Save As preserves state
- **WHEN** Save As is cancelled after modifying the filename field
- **THEN** the document path, dirty state, and original file remain unchanged

### Requirement: Unsaved-changes protection
The system MUST NOT discard dirty in-memory changes on New, Open, Quit, Close, OS open-file events, drag-and-drop opens, or window close without explicit user selection of `Don't Save` or successful `Save`. If the save chosen in the prompt fails, the pending action SHALL be aborted and the document kept open.

#### Scenario: Quit with dirty document never auto-discards
- **WHEN** the user quits with a dirty document and dismisses or cancels the prompt
- **THEN** the application remains open with the dirty document intact

#### Scenario: Crash does not discard autosaved data
- **WHEN** the application exits abnormally after an autosave
- **THEN** the next launch/open offers recovery from the autosave rather than deleting it

### Requirement: Safety limits and denial-of-service protection
The system SHALL enforce input limits before or during parsing (file size 256 MiB, node count 1,000,000, tree depth 10,000, XML element depth 10,000), SHALL reject DTD/entity expansion, SHALL avoid unbounded recursion in parsing, layout, rendering, and deletion, and SHALL NOT execute any code or commands embedded in `.mm` files.

#### Scenario: Oversized file rejected safely
- **WHEN** the user attempts to open a 300 MiB `.mm` file
- **THEN** loading fails immediately with a size-limit error and the application remains responsive and the previous document intact

#### Scenario: Deeply nested XML rejected before stack overflow
- **WHEN** a file contains 50,000 nested XML elements
- **THEN** parsing stops at the configured depth limit with a clear error and does not crash the process

#### Scenario: Embedded script not executed
- **WHEN** a `.mm` file contains a script, a formula, or a `javascript:` link in unsupported content
- **THEN** the data is preserved verbatim as inert XML and never evaluated, opened, or sent anywhere

### Requirement: Panic containment and diagnostics
The system SHALL avoid panicking on untrusted input or recoverable I/O failures by propagating `Result` errors. If an unexpected panic occurs, a top-level panic hook SHALL log a diagnostic message to stderr and the process SHALL exit with a non-zero status without corrupting any map file (guaranteed by atomic writes). On the next launch, existing autosave files SHALL remain available for recovery.

#### Scenario: Random input does not panic parser
- **WHEN** the parser is fed arbitrary random byte sequences in tests/fuzzing
- **THEN** it returns success or an error and never panics, hangs, or allocates unbounded memory

#### Scenario: Crash leaves recoverable autosave
- **WHEN** the process is killed or panics while a document has autosaved changes
- **THEN** the autosave file remains on disk and recovery is offered at the next opportunity

### Requirement: Logging without sensitive leakage
The system SHALL log diagnostics to stderr at a configurable verbosity level via environment variable (for example `MIND_MY_BUSINESS_LOG`), including file paths and error details needed for troubleshooting, and SHALL NOT log node text contents, clipboard data, or any network credentials. Logging failures MUST NOT affect application behavior.

#### Scenario: Debug logging opt-in
- **WHEN** `MIND_MY_BUSINESS_LOG=debug` is set
- **THEN** verbose diagnostic messages about file operations and UI actions appear on stderr; when unset, only warnings/errors are emitted

#### Scenario: Node contents not logged
- **WHEN** a node with private text is edited or loaded at debug log level
- **THEN** log output contains identifiers/paths/errors but not the node's text content

### Requirement: Graceful handling of missing or changed resources
The system SHALL handle missing default directories, unreadable recent files, deleted current files, missing system fonts, and unavailable native file-dialog backends with clear errors or graceful fallbacks rather than crashing. On Linux, if a portal-based file dialog is unavailable, the application SHALL report a clear error explaining how to enable/install the dialog backend, or fall back to a built-in path-entry dialog.

#### Scenario: Current file deleted externally then save pressed
- **WHEN** the current path-backed file is deleted by another process and the user saves
- **THEN** the save recreates the file atomically without a conflict error and reports success

#### Scenario: Missing system font fallback
- **WHEN** no system fallback font can be loaded for a script
- **THEN** the application still starts, renders replacement glyphs for unavailable characters, and preserves all text data unchanged

#### Scenario: File dialog backend failure
- **WHEN** the native file dialog cannot be opened on a Linux system lacking a portal
- **THEN** an actionable error appears (and/or an internal path-entry fallback opens) instead of crashing or doing nothing
