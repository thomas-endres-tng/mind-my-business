# Architecture Review (Second Pass)

## Scope and Method

Reviewed the completed workspace against the OpenSpec architecture and the user requirements:
crate boundaries, dependency direction, ownership of state, error strategy, persistence safety,
UI/core separation, and testability. Verified with dependency inspection (`cargo tree`), source
review, `cargo clippy --workspace --all-targets -- -D warnings`, the full test suite, cross-target
compile checks, and the release benchmark.

## Verified Structure

- Acyclic workspace dependencies:
  - `mindmap-model` (pure data, no I/O/UI)
  - `mindmap-format` → model
  - `mindmap-layout` → model
  - `mindmap-editor` → model, layout
  - `mindmap-fs` → model, format
  - `mindmap-app` → all of the above, plus `eframe`/`egui`, `rfd`, `serde`/`serde_json`
- Core logic remains headless-testable: 149 tests pass without a display or GPU; only the app
  crate pulls in the GUI stack.
- Document mutation flows through `mindmap-editor`; the UI/action layer never edits the tree
  directly. Persistence in `mindmap-fs` owns atomic writes, backups, autosave, settings, recent
  files, and baseline/conflict detection.
- Timestamps are explicit parameters (`now_ms`) in editor operations, so tests are deterministic;
  the app supplies wall-clock time only at the boundary.
- Snapshots provide simple, exact undo/redo (100 steps). Trade-off: memory scales with history
  depth on very large maps; deliberate for v1 correctness, documented in the design.

## Findings and Actions

| # | Finding | Assessment | Action |
|---|---|---|---|
| A1 | `crates/mindmap-app/src/app.rs` had grown to ~2,479 lines and mixed state setup, menus, canvas input, shortcuts, dialogs, and file lifecycle. | Maintainability risk: a single change could touch unrelated concerns. | Split into focused modules with no root file over ~570 lines: `app.rs` (state/bootstrap/frame loop), `app/actions.rs`, `app/canvas_ui.rs`, `app/shortcuts.rs`, `app/menus.rs`, `app/dialogs.rs`, `app/files.rs`. Behavior unchanged; all tests re-run green. |
| A2 | Replacing a dirty document after “Don’t Save” deleted the old autosave before the replacement actually happened. If the native Open dialog was then cancelled, the still-open dirty document lost its autosave. | Data-safety edge case. | Autosave cleanup is now tied to actual replacement/quit: `install_new_document`/`install_open_document` remove the previous dirty document’s autosave only when replacing; recovery keeps its autosave until a manual save; quitting after discarding cleans it. Added/updated tests for Don’t Save + New and recovery preservation. |
| A3 | Parser depended on attribute order for `ALPHA`/`BACKGROUND_ALPHA` (alpha before color was treated as unknown). | Robustness gap for third-party/hand-edited `.mm` files. | Two-phase attribute parsing resolves alpha after color regardless of order; alpha without color is still preserved as unknown XML. Added regression test. |
| A4 | Free-function helpers were private to the old single file and some methods had overly broad visibility needs after extraction. | Module cohesion/API clarity. | Child modules use `pub(super)` for cross-module methods and keep filesystem helpers scoped to `app::files`; only genuinely reusable/test-facing APIs are `pub`. |
| A5 | Accessibility/contrast and shortcut handling needed architectural choices rather than one-off patches. | Correctness/accessibility. | Palette contrast is a tested pure helper in `palette.rs`; shortcut handling lives in one module with explicit modifier precedence; modal/dialog code centralized in `dialogs.rs`. |
| A6 | Snapshot-based undo copies the full document per step. | Acceptable v1 trade-off; worst-case memory on very large maps with 100 steps. | Retained for correctness and simplicity; documented. Future optimization (inverse deltas) does not require public API changes. |
| A7 | Native file dialogs are blocking calls on the UI thread. | Acceptable desktop behavior (OS modal); potential brief UI pause while dialog is open. | Documented as intentional v1 trade-off; no background file IO is performed during editing. |
| A8 | Runtime OS open-file events while already running are unavailable through the current `winit`/`eframe` stack. | Framework limitation, not an architecture defect. | CLI launch, drag-and-drop, and OS open-at-launch are supported and tested; limitation is recorded in `tasks.md` and `docs/manual-qa.md`. |

## Decision

The architecture is **accepted for v1**. Boundaries are now enforced by crate structure and by
the module split in the app crate; the remaining items are documented trade-offs or framework
limitations rather than structural problems.

# Third Pass: Architecture, Security, Clean Code and Test Strategy

Follow-up to an external review. All findings were addressed; verified with `cargo fmt`,
`cargo clippy -D warnings`, the full test suite (including 20,000-case property runs), the
minimum Rust version toolchain, `cargo deny`, `cargo llvm-cov` (85% lines) and parser fuzzing.

| # | Finding | Resolution |
|---|---|---|
| B1 | Tree invariants were enforced only by convention: `Node` links/IDs and `Editor` document/selection/edit were public. | `Node::{xml_id, parent, children}` are private (read accessors; by-value builders only for detached nodes passed to `Document::from_parts`). `Document` revision/map metadata are private. `Editor` exposes `doc()`, `selected_id()`, `edit_session()`; mutation only through commands. Tests set the branch side through the new undoable `set_branch_side` command. |
| B2 | Undo copied the whole document per step (A6). | `Document` records before-images of touched nodes into a `ChangeSet` while a change is open; `revert` returns the inverse for redo. A color change on a 10k-node map now stores one node (benchmark: under 1 µs per edit/undo/redo step). The revision counter is monotonic, including across undo/redo. |
| B3 | `mindmap-editor` was one 2,400-line file; file state lived in the editor; `fs` mixed concerns. | Editor split into `lib.rs` (commands/history), `navigation.rs`, `viewport.rs` and `tests.rs`. File path/read-only state moved to `AppState`. `mindmap-fs` split into `atomic`, `autosave`, `baseline`, `recent` and `settings` modules. `AppState` exposes only the fields integration tests drive. |
| B4 | `generate_id` scanned all nodes. | O(1): the allocator stays above every numeric ID suffix, an invariant guaranteed by private IDs. |
| S1 | Autosave/temp files could be readable by other users. | Temp files are created with the final mode; autosaves, settings and recovery/config directories are owner-only (0600/0700). |
| S2 | Predictable shared `/tmp` config fallback. | `fallback_config_dir` creates a fresh, unpredictable, private directory; the app exits if that fails. |
| S3 | Saving replaced symlinks with regular files. | `atomic_write` resolves symlink chains (including relative and dangling ones; loops are errors). |
| S4 | DOCTYPE text scan rejected valid files; UTF-8 input was copied twice. | DOCTYPE is rejected from the XML reader's own event; UTF-8 input is borrowed. |
| S5 | Comment escaping could produce invalid XML. | `escape_comment` breaks every `--` and a trailing `-`. |
| S6 | Unpinned actions, broad release permissions, `curl \| sh`, any tag released, no supply-chain checks. | Actions are SHA-pinned, `contents: read` by default, release only for `v*` after full CI, checksum-verified rustup installer for Forgejo, pinned toolchain, `--locked` everywhere, `cargo deny` (advisories, licenses, sources), MSRV job. |
| T1 | Real-map tests passed silently in CI (reference folder is gitignored). | Hand-written fixture maps in `fixtures/maps/` always run (UTF-8, UTF-16 LE/BE). The reference sweep is an explicit `#[ignore]` test that fails if the folder is missing. |
| T2 | Benchmark could not fail. | Enforced budgets with exit code 1; CI runs it with a factor of 2 for runner noise. |
| T3 | No editor property tests. | Random command sequences check validity, visible selection, bounded history, exact undo-to-start and redo-to-end. |
| T4 | Weak tests. | Assertion-free and std-only tests replaced; the read-only directory test skips explicitly when privileges bypass permissions; env-var mutation replaced by an injectable lookup. |
| T5 | No fuzzing or coverage. | libFuzzer target `fuzz/parse_map` (weekly), mutation-based parser property test, `cargo llvm-cov` with an 80% line floor. |

Issues found by the new tests while implementing this pass:

- **Saves not idempotent:** stray text inside `<node>`/`<map>` gained indentation on every save.
  The text is now trimmed where the writer re-indents content.
- **Wrong minimum Rust version:** the MSRV was declared as 1.95, but a locked dependency requires
  1.96. Corrected and enforced in CI.
- **Silently dropped attribute:** `LOCALIZED_TEXT` next to `TEXT` was discarded and is now
  preserved.
- **Duplicate IDs created on save (fuzzing):** IDs that differed only in characters XML forbids
  were accepted as unique, but became identical after saving. Such characters are now normalized
  on load, including those decoded from character references.
- **Unreadable output (fuzzing):** invalid element and attribute names (e.g. `D"`) were accepted
  and written back verbatim. Names are now validated against the XML 1.0 `Name` rule on load.
- **Panic in test UI only:** the acceptance UI test panicked on CJK text because egui's test fonts
  lack those glyphs and the test harness turns missing glyphs into panics. The app itself uses
  system fonts with a placeholder-box fallback, so it was never affected.
