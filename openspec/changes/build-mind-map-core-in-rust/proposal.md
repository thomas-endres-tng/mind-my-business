# Proposal: Build a Mind-Map Core in Rust

## Why

Everyday mind-map editing needs only a small, focused set of capabilities:

- open and save existing `.mm` mind maps safely,
- edit the tree (add, edit, delete, move nodes),
- color nodes and edges,
- navigate quickly with keyboard and mouse,
- zoom/pan and lay the map out automatically.

Implementing this core in Rust produces a small, fast, single-binary desktop application while
remaining fully interoperable with `.mm` files. The main risk is data loss when a minimal editor
opens a rich `.mm` file; the specification therefore makes **round-trip
preservation of unsupported content** a first-class requirement, alongside atomic saves, backups,
autosave recovery, and undo/redo.

## What Changes

Build a new Rust workspace at the repository root that provides:

1. **Document model** — a validated tree of nodes with stable `ID_`-style IDs, text,
   colors (text, background, edge), side placement, fold state, timestamps, and opaque storage
   for unsupported XML content.
2. **`.mm` I/O** — tolerant loading of `.mm` XML (including older versions) and
   canonical UTF-8 writing; preserves unknown attributes/elements, notes, styles, node
   order, and identifiers; rejects malformed or unsafe XML without partial loads.
3. **Core editing** — add child/sibling, edit text in place, delete subtree, reorder/promote/
   demote, fold/unfold, and set/reset node text/background/edge colors; single selection; linear
   undo/redo with save-point-aware dirty tracking.
4. **Layout** — automatic, deterministic, overlap-free two-sided horizontal tree layout with text
   wrapping and fold-aware subtree hiding.
5. **Rendering and viewport** — custom-painted canvas, rounded-rectangle nodes, curved edges,
   selection highlight, fold controls; zoom 10%–800% anchored at viewport center or pointer; pan,
   actual size, fit-to-window; high-DPI aware.
6. **Navigation** — deterministic directional arrow-key navigation with fold handling, mouse
   selection, edit-on-double-click, auto-scroll selected node into view, and keyboard shortcuts
   for all editing commands.
7. **File lifecycle and safety** — New/Open/Open Recent/Save/Save As, dirty title markers,
   unsaved-changes prompts, atomic writes preserving permissions, single rotating `.bak` backup,
   periodic autosave with crash-recovery prompts, external-modification conflict detection, and
   read-only handling.
8. **Desktop shell** — in-window menus, context menu, dialogs (color picker, unsaved prompt,
   errors, recovery, conflict, shortcuts help, About), status bar with zoom, native file dialogs,
   drag-and-drop file opening, OS open-file handling, cross-platform shortcuts and window
   lifecycle.
9. **CLI and settings** — optional single file argument, `--help`, `--version`, documented exit
   codes; per-user JSON settings for recent files, last directories, and window size.
10. **Quality bar** — headless-testable core, extensive unit/integration/property/golden tests,
    performance targets for large maps, fuzzing of the parser, fault-injection tests for data
    safety, cross-platform CI and manual QA.

All of this is delivered as an OpenSpec change with capability specs, a design document, and a
phased task list.

## Non-Goals (Out of Scope for v1)

The following are explicitly excluded to keep the application focused. Unsupported data found in
`.mm` files is preserved as inert XML where covered by `mm-file-format`, never executed or
displayed unless stated:

- Plugins, scripting, formulas, AI features, and spell checking.
- Printing and any export formats.
- Editing or rendering of notes, attributes, tags, icons, images, links between nodes, and other
  non-core node content.
- Multiple views/tabs, drag-and-drop node moving, multi-node selection, node-level clipboard
  (copy/cut/paste of subtrees), search/find.
- Preferences/settings UI, keybinding customization, dark theme, map-level background/color
  editing, automatic edge-color palettes, layout modes other than the classic two-sided
  horizontal mind map, animations, UI localization.
- Network sync, cloud storage, telemetry, auto-update.

These may be proposed later as separate OpenSpec changes.

## Capabilities

This change adds the following capabilities (each in its own delta spec):

| Capability | Summary |
|---|---|
| `document-model` | Tree invariants, node properties, IDs, timestamps, color model, folded/side semantics, unknown-content representation |
| `mm-file-format` | `.mm` loading, validation, preservation rules, canonical writing, color/attribute parsing, XML safety |
| `editing` | Commands for creation, text editing, deletion, structural moves, colors, folding |
| `undo-redo` | Undo/redo history, coalescing, selection restoration, save-point integration |
| `layout` | Node measurement, two-sided tree placement, spacing, wrapping, determinism, relayout triggers |
| `rendering` | Canvas, nodes, edges, fold indicators, selection, edit overlay, colors/alpha, DPI, performance |
| `navigation` | Selection model, mouse/keyboard navigation, fold-aware arrow rules, auto-reveal, focus rules |
| `zoom-and-viewport` | Zoom range/shortcuts, anchoring, panning, fit-to-window, coordinate transforms, status display |
| `file-management` | Lifecycle (new/open/save/save-as/close), atomic writes, backups, autosave/recovery, conflicts, recent files |
| `desktop-ui` | Menus, context menu, dialogs, status bar, window title, shortcuts table, accessibility, platforms |
| `cli-and-settings` | CLI arguments, exit codes, settings file, recent files persistence, defaults |
| `error-handling` | Error categories, dialogs, no-data-loss guarantees, limits, logging, panic policy |
| `platform-and-quality` | Platforms, performance, security/privacy, Unicode/IME, testing, benchmarks, licensing |

## Scope Boundaries and Key Decisions

- **Compatibility target:** `.mm` XML (any `version` attribute value) for core node content. Other file formats are not supported.
- **Single document per window:** opening another map replaces the current document after the
  unsaved-changes prompt. Multiple application instances are allowed.
- **Single selection:** exactly one node is selected at all times; multi-select is out of scope.
- **Text colors:** node text color, node background color (rendered as a filled rounded
  rectangle), and incoming edge color. Setting a background color does not change node shape;
  all nodes render as rounded rectangles.
- **Layout:** one fixed two-sided horizontal tree layout; `POSITION` of root children is honored,
  unassigned root children are auto-balanced, all other layout attributes are preserved
  but ignored.
- **Fold state** is persisted in `FOLDED` and is undoable/dirtying.
- **Zoom and pan** are session-only view state; they do not dirty a document and are not written
  to the file.
- **Theme:** a single light theme with high contrast; no dark mode.
- **Node text:** single string, UTF-8, may contain newlines (Shift+Enter in edit mode), wrapped at
  a fixed maximum width for display.
- **Platforms:** macOS, Windows, Linux desktops.

## Impact

- **New files:** `Cargo.toml`, `Cargo.lock`, `crates/*`, `openspec/**`, tests/fixtures, CI config.
- **Dependencies:** added Rust crates listed in `project.md`; all must have licenses compatible with
  GPL-3.0-or-later and remain offline at runtime.
- **Users:** can open existing `.mm` maps, make core edits, and save them; saved maps remain
  valid `.mm` files, with unsupported content preserved.
- **Risks and mitigations:**
  - *Silent data loss on save* → unknown-content preservation spec, canonical writer tests,
    golden round-trip fixtures.
  - *Corrupt files on crash* → atomic temp-file + rename writes, `.bak` backup, autosave recovery.
  - *Crash on hostile/malformed XML* → no external entities, size/depth limits, fuzz tests,
    `Result`-based parsing.
  - *Unexpected UX behavior* → explicit shortcut table, documented behavior in `design.md`.
