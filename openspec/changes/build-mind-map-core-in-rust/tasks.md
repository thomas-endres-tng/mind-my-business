# Tasks: Build a Mind-Map Core in Rust

Tasks are ordered by dependency. Check off only when the corresponding tests pass.

## 1. Workspace, Tooling, and Architecture

- [x] 1.1 Create a Cargo workspace at the repository root with crates `mindmap-model`, `mindmap-format`, `mindmap-layout`, `mindmap-editor`, `mindmap-fs`, and `mindmap-app` (binary `mind-my-business`).
- [x] 1.2 Pin Rust edition, MSRV, and toolchain; add `rustfmt.toml`, `clippy` configuration, and CI workflow for macOS, Windows, and Linux (`fmt --check`, `clippy -D warnings`, `test`, release build).
- [x] 1.3 Add core dependencies (`eframe`/`egui`, `clap`, `rfd`, `directories`, `quick-xml` and/or `roxmltree`, `serde`/`serde_json`, `tracing`, `fontdb`, `slotmap`) and dev dependencies (`tempfile`, `proptest`, `egui_kittest`, `criterion`) with license review.
- [x] 1.4 Define crate boundaries and dependency direction; ensure headless crates never depend on `eframe`/window APIs.
- [x] 1.5 Set up `MIND_MY_BUSINESS_CONFIG_DIR` and `MIND_MY_BUSINESS_LOG` environment handling in a small shared bootstrap module.
- [x] 1.6 Add CI steps for headless tests (no display server) and a smoke headless UI test target.

## 2. Document Model (`mindmap-model`)

- [x] 2.1 Implement `NodeId` arena (`slotmap`), `Document`, `Node`, `Side`, `Color`, `TextSource`, and `MapMeta` per design §3.
- [x] 2.2 Implement node accessors (parent/children lookup, child index, depth, subtree iteration, visible-node iteration honoring fold flags) using iterative traversal.
- [x] 2.3 Implement validation: single root, bidirectional parent/child consistency, acyclicity, uniqueness/non-emptiness of IDs, reachability, depth/node limits.
- [x] 2.4 Implement ID allocation: parse existing `ID_*` max suffix, random-seeded non-zero counter, collision check against existing and generated IDs, deterministic under injected seed for tests.
- [x] 2.5 Implement unknown-content structures (`RawXml`, unknown attributes, edge unknown attributes, map-level extras) and owner-attached preservation helpers.
- [x] 2.6 Implement color model with opaque/alpha constructors and helper for blend/composite if needed; keep color parsing in `mindmap-format`.
- [x] 2.7 Add unit tests for model invariants, child ordering, visibility under folding, ID uniqueness, timestamp rules, and unknown content ownership.

## 3. `.mm` Reader/Writer (`mindmap-format`)

- [x] 3.1 Implement byte decoding: UTF-8 with/without BOM, UTF-16 LE/BE with BOM, reject unsupported encodings.
- [x] 3.2 Implement secure XML parsing: no DTD/external entities (reject `<!DOCTYPE`), comments/CDATA/entities/numeric refs, element depth limit, line/column error reporting.
- [x] 3.3 Implement `.mm` structural validation: `<map>` root, exactly one root `<node>`, missing/extra roots errors, size/node/depth limit checks.
- [x] 3.4 Implement node attribute extraction: `TEXT`, `LOCALIZED_TEXT` fallback mapping, `ID`, `CREATED`, `MODIFIED`, `FOLDED`, `POSITION` (modern + legacy), `COLOR`, `ALPHA`, `BACKGROUND_COLOR`, `BACKGROUND_ALPHA`, plus invalid-value handling and warnings.
- [x] 3.5 Implement edge child parsing: `COLOR`, `ALPHA`, preserve other attributes (`WIDTH`, `STYLE`, `DASH`, unknown) and detect multiple edge elements safely.
- [x] 3.6 Implement color syntax parsing (`#rrggbb`, legacy `#rrggbbaa`, `none`, separate alpha) and tests for all cases incl. invalid values.
- [x] 3.7 Implement unknown-content capture for map-level attributes/children and node unknown attributes/child elements, preserving hierarchy/text/order.
- [x] 3.8 Implement missing/duplicate ID repair during load with warnings and first-occurrence retention.
- [x] 3.9 Implement canonical synchronous-free serialization: deterministic attribute order, escaping (`& < > " '`, newline/tab/CR refs), illegal XML 1.0 char sanitization, UTF-8 no BOM, LF, version preservation, unknown content re-emission, child order, edge element emission.
- [x] 3.10 Implement writer for new-node defaults (omit unset attrs, FOLDED only when folded except root, POSITION only for root children with explicit side).
- [x] 3.11 Create `.mm` fixture files (authored/synthetic): minimal map, realistic map, left/right/legacy positions, colors with alpha and legacy alpha, edge color+attrs, multiline/Unicode/emoji/whitespace text, empty text, notes/icons/fonts/styles/attributes unknown XML, localized text, duplicate/missing IDs, malformed XML cases, DTD/entity attacks, UTF-8 BOM, UTF-16, deep/oversized synthetic generators.
- [x] 3.12 Implement golden tests: load→save→reload semantic equality; save→save byte idempotence; unknown XML semantic equivalence; core attribute round-trip.
- [x] 3.13 Add property tests (`proptest`) for arbitrary tree serialization/deserialization round-trip and no-panic parsing of arbitrary bytes.
- [x] 3.14 Add error-message tests (path + line/column, limit errors, encoding errors, multiple roots) confirming no partial document construction.
- [x] 3.15 Ensure parser/writer contain no `unwrap`/`expect` on untrusted data and pass a short fuzz/random-bytes sanity run.

## 4. File Safety Subsystem (`mindmap-fs`)

- [x] 4.1 Implement atomic write helper: same-directory temp file, write, flush/sync, permission preservation, rename/replace, directory fsync on Unix, cleanup on all error paths.
- [x] 4.2 Implement backup helper: copy existing target to `<file>.bak` before overwrite, skip when absent, non-fatal warning on backup failure.
- [x] 4.3 Implement external-modification baseline (mtime, size, content hash) captured at load/save and conflict check (missing file allowed; changed file yields conflict).
- [x] 4.4 Implement autosave writer/cleanup: path-backed `.<name>.autosave`, untitled `<config>/recovery/untitled.mm`, timer-trigger logic with an injectable clock, no state mutation, non-fatal failures.
- [x] 4.5 Implement recovery discovery and parsing usage: sibling autosave detection for an opened file, startup untitled recovery detection, Recover/Discard actions and deletion semantics.
- [x] 4.6 Implement settings store: platform config path resolution, `MIND_MY_BUSINESS_CONFIG_DIR` override, JSON schema/defaults, corrupt-file handling/rename `.invalid`, atomic writes, non-fatal write failure.
- [x] 4.7 Implement recent-files manager: max 10, canonical-path dedupe, prune missing, clear recent, persistence hooks.
- [x] 4.8 Implement read-only detection and file metadata helpers.
- [x] 4.9 Add tests with `tempfile`: atomic failure injection at each step, permission preservation (Unix), backup rotation/failure, autosave round-trip/recovery, corrupt autosave, conflict scenarios, deleted file save, settings resilience, recent-list behavior.

## 5. Headless Editor, Commands, Undo/Redo (`mindmap-editor`)

- [x] 5.1 Implement `Editor` state: document, selection, edit session, undo/redo stacks with state IDs, save point, viewport state, file baseline/path/read-only, document revision.
- [x] 5.2 Implement command framework and `Command` variants from design §5; make every command validate preconditions and return structured errors/no-ops.
- [x] 5.3 Implement add child/sibling commands with fold-unfold, side inheritance, new ID/timestamps, selection, and edit-session start; cancel-creation removes node.
- [x] 5.4 Implement text edit sessions: begin (F2/double-click/new node), live update buffering, commit (single step if changed, timestamp update), cancel restore, commit-on-focus-loss/click ordering.
- [x] 5.5 Implement delete subtree command (root protected, parent selection), storing owned subtree snapshots for undo.
- [x] 5.6 Implement move up/down, promote, demote: boundary checks, target parent unfolding, root side assignment on promote, side clearing on demote.
- [x] 5.7 Implement color commands (text, background, edge, reset colors) with no-op detection and timestamp updates.
- [x] 5.8 Implement fold commands (toggle, unfold+first child, fold all, unfold all) with visible-ancestor selection adjustment.
- [x] 5.9 Implement undo/redo: inverse application, redo clearing on new command, capacity 100 with eviction, save-point integration, selection restoration and reveal, root protection.
- [x] 5.10 Implement dirty tracking (`current_state_id != saved_state_id`, eviction rule) and expose document revision for layout caching.
- [x] 5.11 Implement initial view computation (centered root 100% for new; fit capped at 100% on open) using layout results.
- [x] 5.12 Add unit tests for every command, invalid/disabled cases, edit-session coalescing, undo/redo across all command types, save-point dirty transitions, selection restoration, root protections, timestamps with injected clock.

## 6. Layout Engine (`mindmap-layout`)

- [x] 6.1 Define constants and `TextMeasurer` trait; implement deterministic test measurer and helper result types (`LayoutResult`, `Rect`, `LayoutCache` keyed by document revision/measurement generation).
- [x] 6.2 Implement node measurement: wrapping, explicit newlines, overlong word breaking, padding, minimum sizes, empty text.
- [x] 6.3 Implement side resolution: explicit Left/Right, greedy Inherit balancing by subtree height (ties Right).
- [x] 6.4 Implement iterative subtree-height computation and recursive/iterative placement for root sides and non-root outward chains with exact HGAP/VGAP constants, centered stacks.
- [x] 6.5 Implement folded-subtree exclusion, layout bounds calculation, visible-node list.
- [x] 6.6 Add unit/property tests: exact parent-child gap, vertical sibling gap, stack centering, side balancing, fold exclusion/restore, no overlaps, determinism, deep-chain 5,000 nodes no stack overflow, 10,000-node performance benchmark.
- [x] 6.7 Ensure layout invalidates on text/fold/structure/font changes and not on zoom/pan/selection/colors.

## 7. Viewport, Navigation, and Input Math (`mindmap-editor`)

- [x] 7.1 Implement viewport transform (`world_to_screen`, `screen_to_world`), camera center, zoom, resize behavior, clamping to [0.10, 8.00].
- [x] 7.2 Implement zoom operations: keyboard ×1.25 centered on viewport center + reveal selected if needed; pointer-anchored zoom factor from wheel/pinch delta; actual size; fit-to-window formula.
- [x] 7.3 Implement pan operations (delta in screen/logical px), scroll/wheel/Shift-wheel/trackpad deltas, fit bounds computation with 32px padding.
- [x] 7.4 Implement directional navigation algorithm exactly per `navigation` scoring/tie-break rules; fold-aware outward arrow expansion; hidden node exclusion.
- [x] 7.5 Implement Escape-to-root, selection reveal/minimal pan with 32px margin and oversized-node case, selection update helpers for all commands.
- [x] 7.6 Implement mouse hit testing helpers (node at point, fold indicator at point with 16×16 logical hit area, screen-space order).
- [x] 7.7 Add unit tests: transform round-trip, zoom clamping/anchor invariants, fit cases (large/small/folded/min clamp), resize center, pan, directional navigation fixtures + ties, folded expansion, reveal logic, hit testing at scales.

## 8. Desktop UI Shell (`mindmap-app`)

- [x] 8.1 Set up `eframe` app with single window, min/default sizes, window title logic (dirty `*`, read-only), persisted window geometry restore/save.
- [x] 8.2 Implement custom canvas widget: paint background, cull, edges (Bezier), nodes (rounded rect/fill/border/text), fold indicators, selection halo/outline, hover cursor; paint selected last.
- [x] 8.3 Implement font setup: embedded default font + system fallback discovery (`fontdb`), text measurement implementation for `TextMeasurer`, glyph fallback behavior.
- [x] 8.4 Implement input mapping: mouse click/double-click/right-click/fold indicator, drags (empty left/middle/Space+left), wheel/Shift-wheel, Primary+wheel/pinch zoom, keyboard shortcuts with platform Primary mapping and text-editor/dialog gating.
- [x] 8.5 Implement in-place text editor overlay: live text update + layout, selection/caret, IME handling (Enter during composition not commit), clipboard shortcuts, Tab/Enter commit, Shift+Enter newline, Esc cancel, click-outside commit ordering.
- [x] 8.6 Implement layout-driven repaint scheduling: cache layout by revision; avoid continuous repaint when idle; recompute on changes/measurement generation changes.
- [x] 8.7 Implement menu bar (File/Edit/View/Help) with all commands and enable/disable states, platform shortcut labels, Open Recent submenu with Clear Recent.
- [x] 8.8 Implement node context menu with command enable/disable states and target-node selection.
- [x] 8.9 Implement status bar: zoom percentage (click resets), read-only indicator, transient message timeout/clearing.
- [x] 8.10 Implement modal dialog infrastructure (focus trap, Esc/Enter defaults, in-window overlay) and all dialogs: unsaved-changes prompt, error dialog with details, color picker (16 swatches, hex validation, None, preview), external conflict, recovery prompt, Keyboard Shortcuts, About.
- [ ] 8.11 (PARTIAL: CLI launch, drag-and-drop, native dialogs, prompts, recovery, conflict, autosave, read-only, recent done; runtime OS open-file events while running are not exposed by winit/eframe) Implement file lifecycle integration: native Open/Save As via `rfd`, New/Open/Save/Save As/Close/Quit flows, unsaved prompts, recovery on open/startup, conflict check on save/focus, autosave timer ticks, drag-and-drop, OS open-file handling, read-only handling, recent updates, Save As `.mm` extension rule.
- [x] 8.12 Implement accessibility basics: keyboard operability, focus indicator, accessible labels via AccessKit where supported, contrast and non-color selection cues.
- [x] 8.13 Implement CLI startup integration: parse args with `clap`, open file if valid, error/exit codes, `--help`, `--version`, settings env overrides.
- [x] 8.14 Add headless UI smoke tests (`egui_kittest` or equivalent) for add/edit/delete/undo/color/fold/zoom/fit/unsaved-cancel and color validation.

## 9. Polish, Docs, QA, and Release

- [x] 9.1 Add manual QA checklist covering macOS, Windows, Linux: file dialogs, IME, 150%/200% scaling, trackpad pan/zoom, OS shortcuts, window close/quit, drag-and-drop, open-file association, Wayland/X11.
- [x] 9.2 Add a release benchmark example for serialize/parse/layout on a ~40k-node synthetic map and record baseline results (README / UX review).
- [x] 9.3 Write README and docs: build/run per OS, supported `.mm` subset and preservation guarantees, shortcut table, rendering limitations, file locations (`.bak`, `.autosave`, settings/recovery), testing/benchmark commands, license.
- [x] 9.4 Perform a data-safety audit: verify no untrusted-data panics, all writes atomic, temp cleanup, autosave/recovery paths, no network/shell calls, settings failure tolerance.
- [x] 9.5 Validate every capability spec against implementation tests; run `openspec validate` (if available) and resolve spec/implementation discrepancies.
- [x] 9.6 Run full CI matrix (format, clippy, tests, release build, headless smoke, benchmarks smoke) and fix all failures.
- [ ] 9.7 (PENDING real desktop sessions; checklist in docs/manual-qa.md; automated UI tests pass) Run manual QA on macOS, Windows, and Linux and record results; fix platform-specific issues.
- [ ] 9.8 (PENDING user acceptance review before archiving) Prepare release notes and archive the OpenSpec change so specs are promoted to `openspec/specs/`.

## 10. Follow-up UX Additions

- [x] 10.1 Add quick-action toolbar buttons for Add Child, Add Sibling, Edit Node, and Delete Node with matching enablement rules and accessible labels.
- [x] 10.2 Surrender toolbar/status-button focus after clicks so canvas keyboard shortcuts are not intercepted.
- [x] 10.3 Add explicit UI and editor tests proving Up/Down arrows move selection to visually smaller/larger screen-Y nodes at 100% and zoomed-out views, including nested siblings.
- [x] 10.4 Update OpenSpec desktop-ui and navigation capability specs, README, UX review, and UAT report for the toolbar and navigation verification.
- [x] 10.5 Add painted vector icons (child-plus, sibling-plus, pencil, trash) to the toolbar buttons and remove focus after clicks.
- [x] 10.6 Redesign arrow navigation: Left/Right tree-aware and side-aware; Up/Down select the closest visible node strictly above/below by Euclidean center distance (never automatically jumping to the next branch root), always strictly up/down on screen; add regression tests.
- [x] 10.7 Verify opening/saving honors per-node `FOLDED` state; accept case-insensitive/trimmed boolean spellings; add runtime test proving folded branches stay hidden on open and after save/reopen; clear stale startup dialog when installing a CLI-opened document.
- [x] 10.8 Exclude ancestor nodes from Up/Down candidates so vertical navigation never returns to the parent branch when a branch exists underneath/above; add wide-branch regression test.
- [x] 10.9 Prefer next/previous sibling branch before descending into own children or ascending into parent branch during Up/Down; choose closest node in that branch; keep tree fallback only when no next branch exists. Add regression test.
- [x] 10.10 Add bounded navigation position memory (last 50 movements) so reversing arrow directions (e.g. Left-Left-Right-Right) returns to exact prior positions; clear on non-navigation selection changes; add editor and UI tests.
- [x] 10.11 Keep separate bounded left/right side histories (50 positions each) and restore the last visible node on the requested side when entering from the root, so flows across the main node return to the same node; add editor and UI tests.
- [x] 10.12 Enforce indentation-level navigation rules: Up/Down stay at same depth+side until top/bottom boundary; Left/Right change depth by at most 1 (root enters direct child; preferred remembered child restores deep paths step-by-step); add editor and UI tests.

