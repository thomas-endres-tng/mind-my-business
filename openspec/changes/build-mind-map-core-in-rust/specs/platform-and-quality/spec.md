## ADDED Requirements

### Requirement: Supported platforms and build
The system SHALL build and run on macOS 13+, Windows 10/11, and Linux x86_64 desktop environments (X11 and Wayland). `cargo build --release` SHALL produce a single runnable `mind-my-business` executable on each platform. The project SHALL pin a minimum supported Rust version in `Cargo.toml` and build with the current stable Rust toolchain.

#### Scenario: Release build on each OS
- **WHEN** `cargo build --release` is run on each supported platform with the pinned toolchain
- **THEN** it succeeds and produces `mind-my-business` (or `mind-my-business.exe` on Windows) that launches successfully

#### Scenario: Linux Wayland and X11
- **WHEN** the application is launched on a Linux desktop using X11 or Wayland
- **THEN** the window renders, accepts input, and opens/saves maps with the normal flows

### Requirement: Headless-testable core architecture
All document model, file-format, layout, navigation, undo/redo, viewport, and file-management logic SHALL be implemented in library crates independent of the GUI event loop, with no global mutable state and injectable clock/filesystem where needed, so that tests can exercise them without a display server.

#### Scenario: Core tests run headlessly
- **WHEN** the test suite runs in a CI environment with no display server
- **THEN** all model, format, layout, navigation, undo, viewport, and file-management tests compile and pass without opening a window

#### Scenario: Deterministic tests with injected clock
- **WHEN** a unit test creates or edits nodes using an injected fixed clock
- **THEN** generated `CREATED`/`MODIFIED` timestamps are exactly the fixed clock values and tests do not depend on wall time

### Requirement: Performance targets
On a reference machine (4-core laptop, release build), the system SHOULD meet these targets:
- cold startup to interactive window ≤ 1.0 s;
- open a 10,000-node `.mm` file ≤ 1.0 s (including parse and initial layout);
- layout of 10,000 visible nodes ≤ 50 ms;
- commit/relayout latency for single-node edits ≤ 100 ms at 10,000 nodes;
- pan/zoom on a map with 2,000 visible nodes ≥ 30 fps;
- idle CPU usage under 1% with no continuous repainting;
- resident memory ≤ 200 MB for a 10,000-node map.

#### Scenario: Large map open benchmark
- **WHEN** the benchmark loads a generated 10,000-node map and measures parse plus initial layout
- **THEN** it reports a time within the target or flags a regression in CI benchmark results

#### Scenario: Idle CPU check
- **WHEN** the application is idle with a map open and no input for 10 seconds
- **THEN** it does not continuously repaint and consumes negligible CPU

### Requirement: Data safety verification
The test suite SHALL include automated tests for atomic save failure, backup creation/rotation, autosave creation and recovery, external-modification conflict detection, unsaved prompt behavior, and unknown-XML preservation, using temporary directories and fault injection. Tests MUST NOT rely on manual inspection for these guarantees.

#### Scenario: Fault injection save test
- **WHEN** a test injects a failure at each write/sync/rename step of the save pipeline
- **THEN** every case asserts the original file is intact, no temp file remains, and the document remains dirty

#### Scenario: Recovery round-trip test
- **WHEN** a test writes an autosave via the autosave subsystem, starts a fresh editor session, and chooses Recover
- **THEN** the recovered document content equals the pre-crash in-memory content and is marked dirty

### Requirement: File-format test coverage
The test suite SHALL include fixtures and tests for: minimal and standard `.mm` files, older/newer version strings, left/right and legacy `POSITION` values, text colors with and without alpha, legacy 9-char colors, edge colors and edge attributes, multi-line and Unicode/emoji text, missing and duplicate IDs, unsupported content (notes, icons, styles, links, attributes), `LOCALIZED_TEXT`, malformed XML, unsupported encoding, DTD/entity attempts, oversized/deeply nested inputs, and byte-idempotent save round-trips. Fixtures SHALL be authored for this project or synthetic.

#### Scenario: Golden round-trip suite
- **WHEN** every valid fixture is loaded, saved, reloaded, and saved again
- **THEN** the first and second saves are byte-identical and the reloaded document's core model and preserved unknown XML are semantically equal to the original

#### Scenario: Malformed corpus never panics
- **WHEN** the malformed and fuzz-generated corpus is passed to the loader
- **THEN** each input yields either a valid document or a structured error and no panic or hang occurs

### Requirement: Layout and navigation test coverage
The test suite SHALL verify layout determinism, node measurement rules, spacing constants, side balancing, folded-subtree exclusion, non-overlap of sibling subtrees and node rectangles, bounds calculation, directional navigation rules with tie-breakers, fold-aware arrow behavior, and auto-reveal panning.

#### Scenario: Layout property tests
- **WHEN** property-based tests generate random valid trees with random fold states and text lengths
- **THEN** assertions confirm no node overlaps, every child is placed on the correct side at the exact gap, sibling subtree blocks have the required vertical gap, and layout is deterministic

#### Scenario: Navigation fixture tests
- **WHEN** navigation tests run on fixed layouts with known node centers
- **THEN** each arrow key selects the expected node per the scoring and tie-break rules or leaves selection unchanged when no candidate exists

### Requirement: UI smoke test coverage
The test suite SHALL include automated headless UI smoke tests (for example with `egui_kittest` or an equivalent harness) covering: creating a map, adding and editing a node, deleting and undoing, applying a color, folding, zooming, fit-to-window, and canceling the unsaved prompt. Manual QA checklists SHALL cover platform-specific behavior (native dialogs, IME, DPI scaling, trackpad gestures, OS open-file events, window close).

#### Scenario: Headless smoke test passes in CI
- **WHEN** CI runs the UI smoke tests on a headless runner
- **THEN** the simulated add/edit/delete/undo/color/fold/zoom/fit/prompt flows pass without a physical display

#### Scenario: Manual QA checklist executed per release
- **WHEN** a release is prepared
- **THEN** the checklist is run on macOS, Windows, and Linux and results are recorded, including IME input, 150%/200% display scaling, and trackpad zoom

### Requirement: Security and privacy
The system SHALL NOT perform network access, telemetry, analytics, crash reporting uploads, auto-updates, or shell command execution. All `.mm` content SHALL be treated as untrusted data; no scripts, formulas, macros, links, or embedded objects SHALL be executed. File access SHALL be limited to paths the user selects or passes via the CLI, adjacent backup/autosave files, and the application config/recovery directory.

#### Scenario: No outbound sockets
- **WHEN** an integration test runs the application with network access blocked or monitored
- **THEN** no outbound network connections are attempted during startup, editing, loading, or saving

#### Scenario: No shell execution
- **WHEN** a map file contains shell-like text or script content
- **THEN** the application treats it as text/XML and does not spawn processes

### Requirement: Unicode and text input support
The system SHALL store, edit, and save arbitrary Unicode text losslessly, support IME composition for languages that require it, support standard text-editing shortcuts (`Primary+C/V/X/A/Z`) inside the node editor, and degrade display gracefully with fallback fonts/replacement glyphs if a glyph cannot be rendered.

#### Scenario: Emoji and CJK round-trip
- **WHEN** a node is edited to contain CJK characters, combining marks, and emoji
- **THEN** the exact code points are stored and written to the file and reloaded identically

#### Scenario: Standard editing shortcuts in text field
- **WHEN** the user is editing node text and selects all, copies, and pastes text using platform shortcuts
- **THEN** the text field behaves like a standard single/multi-line text editor and does not trigger document commands

### Requirement: Licensing
The project's license SHALL be chosen and documented by the repository owner, and all dependencies SHALL have licenses compatible with that choice.

#### Scenario: Self-contained build
- **WHEN** the Rust project is built
- **THEN** it requires only the Rust toolchain and the declared crate dependencies at build or run time

#### Scenario: Third-party license inventory
- **WHEN** dependencies are added
- **THEN** their licenses are recorded (for example via `cargo-about` or a NOTICE file) and verified compatible with the project license

### Requirement: Documentation
The project SHALL document: how to build and run on each platform, the `.mm` compatibility scope and preservation guarantees, every supported shortcut, known rendering limitations, the settings/backup/autosave file locations, and how to run tests and benchmarks.

#### Scenario: User-facing shortcut and compatibility docs
- **WHEN** a new contributor reads the README and docs
- **THEN** they find accurate build instructions, the shortcut table, the list of supported/excluded features, and file-safety behavior descriptions matching the implemented specs
