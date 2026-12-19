# Clean Code Review (Second Pass)

## Method

- Read through all production modules and tests with attention to naming, single responsibility,
  duplication, error handling, panics, dead code, visibility, and test quality.
- Ran `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and the
  full test suite.
- Searched for `unwrap`/`expect` outside tests, `TODO`/`FIXME`/`HACK`/`dbg!`, and stale helpers.

## Findings and Cleanup Applied

| # | Finding | Action |
|---|---|---|
| C1 | Oversized `app.rs` mixed unrelated UI and file responsibilities. | Split into six focused submodules (see architecture review A1); largest module is now ~570 lines. |
| C2 | Dead state/member `context_menu_node` duplicated `context_menu_target`; unused `_target` parameter on `context_menu_ui`. | Removed field, assignments, and parameter. |
| C3 | Dead test/debug leftovers: unused `_default_window()` helper in `main.rs`, unused `side_for_node` and `_unused_helpers` in editor. | Removed along with now-unused imports. |
| C4 | `save_current` used `is_none()` followed by `unwrap()` on the same field. | Replaced with `let Some(path) = ... else { ... }`, eliminating a panic path. |
| C5 | Inconsistent warning output (`eprintln!` in app code vs logging helper). | App warnings now go through `logging::warn`; startup CLI diagnostics remain direct stderr output. |
| C6 | Parser alpha handling was order-dependent. | Rewritten as a clean two-phase resolution with explicit preservation of invalid/unused raw attributes and a regression test. |
| C7 | Test-only dummy lines and unused imports (`Side`/`SaveOutcome` placeholders in acceptance test, unused imports in tests) were left from drafting. | Removed; `clippy --all-targets -D warnings` passes. |
| C8 | Duplicated menu item definitions between menu bar and node context menu. | Reviewed and retained intentionally: the two surfaces differ in enablement rules (e.g., root-only commands) and labels/shortcuts, and each is a small linear block that mirrors its UI directly. A command-registry abstraction would add indirection without a current maintenance problem. |
| C9 | `Document::expect_node` panics via `expect`. | Kept deliberately as an internal invariant accessor after validation/edit commands; all untrusted input paths use `Result`. Name and doc comment make the contract explicit, and it is used heavily in tests. |

## Metrics After Cleanup

- `cargo fmt --all --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `TODO`/`FIXME`/`XXX`/`HACK`/`dbg!`: 0 occurrences
- Non-test `unwrap`/`expect`: none on untrusted or fallible paths (only `expect_node` invariant
  accessor and unit tests)
- Production source: ~9,000 lines across six crates; tests: ~2,700 lines
- App crate split: `app.rs` 528, `actions.rs` 193, `canvas_ui.rs` 395, `dialogs.rs` 569,
  `files.rs` 359, `menus.rs` ~430, `shortcuts.rs` 113, `icons.rs` ~95 lines

## Test Quality Review

- Unit tests assert behavior and edge cases rather than implementation details.
- Property tests cover parser/writer round-trips, no-panic arbitrary bytes, layout non-overlap,
  gaps, determinism, and fold/unfold invariants.
- Integration tests use real temporary directories and fault injection for all atomic-save
  failure stages; UI tests drive the actual `AppState` through egui with accessibility checks.
- Real-map validation uses hand-written fixture maps; the acceptance
  test starts from a realistic map and walks a complete user journey.

## Decision

The codebase is **clean enough for v1** with no known correctness or maintainability blockers left
from this review.
