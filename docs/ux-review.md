# UX Review — mind-my-business v0.1

## Method

- Heuristic walkthrough of every screen, menu, dialog, and keyboard/mouse flow against the
  `desktop-ui`, `editing`, `navigation`, `zoom-and-viewport`, and `file-management` specs.
- Accessibility-tree inspection and interaction tests via `egui_kittest` (AccessKit): every test
  frame runs the harness accessibility check (no unnamed input widgets), and UI flows are driven
  through accessible labels, keyboard events, and pointer events.
- Geometry and hit-testing review using the same layout/viewport transform as painting at 1x, 2x
  DPI, and zoom extremes (10%–800%).
- Contrast checks computed with WCAG relative luminance (palette text, default node text, error
  and warning labels, selection ring with white halo on any fill).
- Automated regression tests added for each issue found below. The final suite includes 163
  tests, including 38 headless egui UI tests and a full acceptance journey with the harness
  accessibility check enabled on every frame.
- Visual snapshot rendering (`egui_kittest` wgpu snapshots) could not run in the sandbox because
  no GPU adapter was available; visual polish beyond geometry/contrast is covered by the manual
  QA checklist in `docs/manual-qa.md` for each OS.

## Findings and Fixes Applied

| # | Finding | Severity | Fix / verification |
|---|---|---|---|
| 1 | Holding Space and dragging to pan would also toggle folding of the selected node. | High (unexpected document edit) | Space toggling now happens on key release and is suppressed if Space was used during a pointer pan; Shift+Space still unfolds immediately. Verified by fold/zoom UI test and code path review. |
| 2 | Pressing Enter/Space/Delete on a focused status/menu control could compete with canvas shortcuts. Modal dialogs, text editing, menus/popups, and text entry gate shortcuts; menu bar is disabled behind modals. | Medium | Shortcut handler runs only when no dialog/edit/popup is active; text editor consumes its keys. Verified by edit-focus-gating UI test. |
| 3 | In-progress text edits were not considered dirty for close/New/Open/Quit, and menu Save could miss the active text. | High (data loss risk) | Close requests, New/Open/Quit prompts, and Save/Save As now commit an active edit first, then evaluate dirty state/prompt normally. Added lifecycle test (`active_edit_is_committed_before_file_actions_and_prompts`). |
| 4 | Newly created, moved, undone, or unfolded-selected nodes could become selected off-screen. | Medium (lost selection) | Creation, delete, move/promote/demote, fold/unfold, undo/redo now relayout and minimally reveal the selection. Verified by editor viewport tests and app action flow. |
| 5 | Double-click edit overlay did not receive keyboard focus on the frame it was created, so typing immediately did nothing. | High (broken interaction) | Overlay renders on the following frame when edit mode starts from a double-click, allowing focus request/placement to apply; caret is placed at the click position. Added double-click UI test. |
| 6 | Double-click detection relied on toolkit timing and was fragile for synthetic/short clicks. | Medium | Added wall-clock click tracking (400 ms, 8 px) in addition to toolkit detection; resets after double-click/triple-click to avoid accidental re-entry. Verified by UI tests. |
| 7 | Color swatch labels used a brightness heuristic that gave dark text on mid-gray (#808080) below WCAG AA contrast. | Medium (accessibility) | Replaced with WCAG relative-luminance contrast selection between black and white; unit test asserts every one of the 16 swatches reaches ≥ 4.5:1. |
| 8 | Color dialog did not visibly indicate that “None (Reset)” was the current value when opened on an unset color. | Low | “None (Reset)” receives the selection outline when no color is active; invalid hex clears the highlight and disables Apply. |
| 9 | Save errors did not explicitly reassure that the original file was untouched. | Medium (trust) | Save error dialog summary now states “The original file was not changed.”; details retain the OS error. Verified by lifecycle failure test. |
| 10 | Menu/dialog shortcuts rendered with Unicode modifier symbols (`⌘`, `⇧`, arrows) that can be missing from bundled fonts on some systems, risking tofu/panic in tests. | Medium | Use plain platform names (`Cmd`, `Ctrl`, `Shift`, `Up/Down/Left/Right`) consistently in menus and the shortcuts dialog. Verified by kittest (missing-glyph policy panics on any missing glyph). |
| 11 | Node text editor, hex color input, and path entry input had no accessible names. | Medium (accessibility) | Added AccessKit labels (“Node text”, “Hex color”, “File path”). Kittest accessibility check passes on all frames. |
| 12 | Dialogs supported Escape but not a default Enter action. | Medium | Enter now triggers Save in the unsaved prompt, Apply in a valid color dialog, OK in error/notice/shortcuts/about, confirm in path entry, Recover in recovery prompt, and safe Cancel in conflict dialog. |
| 13 | Fold indicator visual shrinks at low zoom and could become too hard to hit. | Medium | Hit testing now uses a minimum 8-logical-pixel radius (16×16 logical px target) in screen space while the drawing scales with zoom; covered by zoomed-out hit-test unit test. |
| 14 | Child nodes created on folded parents could remain hidden; fold-indicator click on unselected node could leave selection hidden. | Medium | Add-child/sibling/demote unfolds target parent as part of one undoable transaction; selection always resolves to nearest visible ancestor. Covered by editor tests. |
| 15 | External-change notice and save conflict could repeat/spam or overwrite silently. | High (data safety) | Baseline (mtime, size, content hash) is checked before save and on focus; saves show Overwrite / Save As / Cancel and never write until chosen; deletion allows safe recreate. Verified by conflict UI + lifecycle tests. |
| 16 | Recent file entries that disappeared could cause silent no-op. | Low | Selecting a missing recent entry removes it, persists settings, shows a status message, and leaves the current document intact. |
| 17 | Recovery prompt could delete an unreadable autosave or hide the error. | Medium | Corrupt autosave shows an error dialog and leaves the loaded original open/usable; Discard is the only action that deletes it. |
| 18 | `Primary+Shift+S`/`Primary+Shift+Z`/`Shift+Space` could be shadowed by less specific shortcuts because egui matches shortcuts logically. | High (wrong command) | Most-specific shortcuts are checked first (Save As, Redo, Shift+Enter/Shift+Space before their unshifted variants). Verified by UI shortcut tests. |
| 19 | Send window-title updates every frame caused constant repaint / busy loop. | Medium (performance) | Title command is sent only when the title actually changes; idle clean documents schedule no repaint. Kittest settles in a few frames. |
| 20 | No feedback for invalid hex typing or disabled Apply. | Low | Inline validation message appears, preview stays accurate, Apply is disabled while invalid; tested through real typed input and AccessKit state. |
| 21 | `Shift+Enter` in the node editor committed the edit instead of inserting a newline because the toolkit’s logical shortcut matching ignores extra Shift. | High (editing behavior) | Enter/Tab interception in the editor now explicitly requires no Shift/Alt/Command/Ctrl, leaving `Shift+Enter` for the multiline TextEdit. Covered by the `shift_enter_inserts_newline_and_plain_enter_commits` UI test. |
| 22 | In-progress text edit was not committed before Save/New/Open/Quit/close decisions. | High (data loss) | Covered by finding 3 and its lifecycle test; also re-verified with window-close requests. |
| 23 | Tab in the node editor could be interpreted as Add Child after committing. | Medium | Tab is consumed and commits only; UI test confirms no child is created. |
| 24 | Core node actions were only reachable from menus, shortcuts, or the context menu; mouse-first users needed discoverable buttons. | Medium (discoverability) | Added a toolbar below the menu bar with `Add Child`, `Add Sibling`, `Edit Node`, `Delete Node`, matching menu/shortcut behavior and disabled states, with hover explanations. Covered by `toolbar_buttons_create_edit_and_delete_nodes`. |
| 25 | Clickable toolbar/status buttons could retain keyboard focus and compete with canvas shortcuts (e.g., Space/Enter activating a button). | Medium | Buttons surrender focus on click; regression test confirms Space folds rather than re-triggering the toolbar and Undo works immediately after toolbar Delete. |
| 26 | Navigation iterations: geometric scoring could jump across the map to distant nodes; the sibling/ancestor-climb replacement jumped to the next/previous branch root instead of the closest node. | High (navigation felt wrong) | Final design: Left/Right stay tree-aware and side-aware; Up/Down select the closest visible node strictly above/below by Euclidean center distance (with deterministic tie-breaks) and never blindly jump to the next branch root. Always strictly screen-up/down. Covered by editor and UI tests including two stacked branches where Down from the upper branch's last child picks the lower branch's closest child. |
| 27 | Toolbar buttons were text-only. | Low (visual clarity) | Added four distinct painted vector icons (add-child node+plus, sibling-plus, pencil, trash can) passed to the buttons as atoms; icons inherit button text color/disabled state and have no font-glyph dependency. Toolbar tests and accessibility labels remain intact. |
| 28 | Folding reported on opening a file: ensure folded branches are not auto-expanded and fold state follows the map. | High (data/UX) | Verified runtime layout/canvas hide descendants of `FOLDED="true"` nodes on open and after save/reopen; parser now accepts case-insensitive/trimmed `FOLDED` values; added a UI test with closed+open branches verifying visibility and persistence, and cleared stale startup dialogs when installing a CLI-opened document. |
| 29 | Up/Down closest-node selection could land on the current node's parent/root branch when the root was geometrically close below/above, instead of the branch underneath/above. | High (navigation) | Excluded the current node's full ancestor chain (parent through root) from Up/Down candidates. Horizontal inward arrows still reach parents. Added a UI regression test with a short top branch and a wide lower branch where the root lies geometrically between them; Down/Up must land in the other branch and never on root/ancestors. |
| 30 | Up/Down could descend into the selected branch's own children or ascend to its parent even when a next/previous sibling branch existed in that direction. | High (navigation) | Vertical navigation now searches for the next/previous visible sibling branch first (climbing ancestor sibling branches when needed) and selects the closest node inside that branch. Own children/ancestors are only considered when no next branch exists at any level. Added UI regression test with sibling branches A and B each having children: Down from A lands in B (never A's child/root), Up from B lands in A, and Down from the last branch falls back to its own children. |
| 31 | Left/Right round-trips such as Left-Left-Right-Right did not return to the starting child when it was not the first child, because re-entering a parent always chose its first child. | Medium (navigation predictability) | Added a bounded navigation position memory of the last 50 successful arrow movements. Reversing the latest movement returns to the exact remembered origin (continuing to unwind on repeated opposite presses), while non-navigation selection changes clear the memory. Verified by editor tests (round-trip, clear-on-click, 50-move bound with a branching chain) and a UI test for Left-Left-Right-Right returning to the second child. |
| 32 | A single shared navigation history lost the prior position on a side when crossing the main/root node and navigating on the other side (especially after moves that break immediate reversal). | Medium (navigation flow) | Added separate bounded left/right side histories (50 positions each), updated on every successful navigation move. Pressing Left/Right from the root returns to the most recent visible remembered direct child on that side (falling back to the first child), and subsequent presses follow preferred remembered children one level at a time. Verified by editor tests for both symmetric crossing flows with detours and a UI test for Left-side → root → right side → root → left-side returning to the same non-first left node. |
| 33 | Up/Down could change indentation level while same-level nodes existed; Left/Right restoration across root could jump multiple indentation levels in one press. | High (navigation semantics) | Vertical navigation now works level-first by tree depth + root side: same-level nearest node strictly above/below always wins; level change is allowed only at the top/bottom boundary of that level (same-side non-ancestor different-depth first, then ancestor/root fallback). Horizontal navigation is strictly ≤1 depth level per press: root enters a direct child only, and entering a branch follows remembered/preferred visible children step-by-step. Added editor and UI tests asserting depth deltas of 1 and same-depth vertical traversal across stacked branches. |

## Confirmed Positive Behaviors

- Clear hierarchy: menu bar, full-window canvas with neutral `#FAFAF8` background, compact status
  bar with clickable zoom percentage and read-only badge.
- Nodes are rounded rectangles with sufficient padding, wrapped text, subtle default border, and
  high-contrast text; selected node has a white halo plus blue outline visible on any background.
- Fold indicators (`+`/`−`) sit outside the node edge with hover feedback and do not obscure text.
- Colors are explicit per property (text, background, incoming edge), with live preview and reset.
- Destructive/irreversible operations are undoable; deletion requires no modal confirmation
  because Undo is always available and selection lands on the parent.
- Dialogs are centered modal overlays with backdrop, keyboard trapping, Escape/cancel semantics,
  and explicit button labels; technical error details are collapsed by default.
- Status messages are transient and non-blocking; long-lived actionable dialogs never auto-dismiss.
- All commands are reachable from menus and the shortcuts help dialog; shortcuts match platform
  conventions (Cmd on macOS, Ctrl on Windows/Linux).
- Empty states are sensible: a new map always contains a visible centered root; empty-text nodes
  keep the minimum 24×28 logical px box so they remain clickable.
- No continuous animation/flashing; zoom/pan do not dirty the document.

## Verdict

**Pass for the v0.1 core UX baseline** with the findings above fixed and covered by automated
tests. Remaining items are either explicit product non-goals (see `openspec/project.md`) or
platform-integration checks that require a real desktop session and are listed in
`docs/manual-qa.md` (native dialog appearance, OS file-association open events on macOS/Windows,
trackpad feel, and screen-reader traversal beyond the baseline AccessKit labels).
