# Final User Acceptance Test Report

Date: 2026-12-17

## Result

**PASS** for the automated acceptance journey and all automated spec-level tests.
Manual desktop-session checks (native dialog visuals, IME feel, trackpad, multi-OS) remain listed
in `docs/manual-qa.md` because this environment has no interactive display/GPU adapter.

## Automated Acceptance Journey

Test: `crates/mindmap-app/tests/acceptance.rs::user_acceptance_journey_on_realistic_map`

Starting point: the hand-written `fixtures/maps/features.mm` map (with its preserved
style definitions).

1. **Launch** existing `.mm`: title is `accepted.mm — mind-my-business`, document clean, root selected,
   zoom/status shows `100%`, preserved unsupported content present.
2. **Create + multiline edit**: Tab creates child, types `Milestone 1`, `Shift+Enter` inserts a
   newline, types `Details line`, Enter commits. Node text is `"Milestone 1\nDetails line"`,
   document is dirty and title shows `*`.
3. **Colors**: Background Color dialog → Yellow swatch → Apply sets `#fdd835`; Edge Color dialog →
   typed hex `#1565c0` → Apply sets `#1565c0`.
4. **Second branch + reorder**: adds `Second branch`, `Cmd+Up` reorders above the first branch,
   `Cmd+Z` restores original order.
5. **Grandchild + navigation + folding**: adds `Subtask`, `ArrowLeft` selects the parent
   geometrically, `Space` folds and unfolds, subtree remains intact.
6. **Zoom**: `Cmd+=` → 125% (status bar confirmed), `Cmd+0` → 100%, `Cmd+1` fits (≤100%).
7. **Save**: `Cmd+S` saves, `.bak` backup is created, dirty marker clears, saved XML contains new
   text and hex color, reparses with the expected node count, and unsupported content is
   preserved. A fresh app instance reopens the saved file cleanly and finds the new branch.
8. **Quit**: clean quit requests exit successfully.

Result: **pass** (1 test, 0 failures).

## Full Automated Suite Snapshot

- **163 tests passing**, 0 failed, 0 ignored.
- Breakdown: model 8, format 23 (including 3 property + 2 real-map suites covering the optional
  local `.mm` files), layout 13 (including property suite), editor 31, fs 18, app unit 11,
  app lifecycle 20, app UI smoke 38, app acceptance 1.
- Follow-up UI verification: icon toolbar buttons for Add Child / Add Sibling / Edit Node /
  Delete Node; focus surrender after button clicks; Up/Down closest-node navigation verified
  (including stacked branches, strict screen-Y direction at 100%/zoomed-out); fold state
  preservation on open/save/reopen verified with a closed+open branch test; Up/Down ancestor
  exclusion verified so vertical navigation never returns to the parent branch when a branch is
  underneath/above; next-branch-first vertical navigation verified against own-child descent,
  parent ascent, and no-next-branch fallback; bounded navigation memory verified for exact
  Left-Left-Right-Right round-trips, non-navigation reset, and the 50-movement limit; separate
  left/right side histories verified across root-crossing flows with detours in both directions;
  indentation constraints verified (Up/Down same-level-first with boundary-only level change;
  Left/Right never skipping more than one depth level, including deepest-path restoration) (all
  pass).
- `cargo fmt --check`: pass.
- `cargo clippy --workspace --all-targets -- -D warnings`: pass.
- Cross-target `cargo check` for Windows MSVC and Linux GNU: pass.
- Release binary builds; CLI help/version, missing file, malformed file, and usage errors return
  documented exit codes (0/1/2).
- Release benchmark on ~39,701 nodes: serialize ~10 ms, parse+validate ~37 ms, layout ~14 ms.
- UX review completed with 23 findings fixed and regression-tested (`docs/ux-review.md`).

## Sign-off Notes

- Automated acceptance confirms the requested core workflows: editing, node add/edit/delete,
  colors, navigation, load/save, zoom, layout, undo/redo, recovery, and realistic `.mm` map
  compatibility with preservation of unsupported content.
- Outstanding non-automatable checks: real desktop visual/IME/trackpad checks on macOS, Windows,
  and Linux (checklist provided), plus runtime OS open-file events while the app is already
  running, which the current `winit`/`eframe` stack does not expose.
