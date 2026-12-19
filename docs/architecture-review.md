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
