# mind-my-business — Project Context

## Purpose

mind-my-business is a small, fast, cross-platform desktop mind-mapping application written in Rust.
It uses the `.mm` XML file format so existing mind maps can be opened, edited, and saved again
without data loss.

The project deliberately stays small. Everything included is needed for everyday mind-map
editing: create/open/save maps, add/edit/delete/color/move nodes,
fold/unfold, navigate, zoom/pan, and automatic tree layout.

## Product Name and Binary

- Project name: **mind-my-business**
- Main binary: `mind-my-business`
- Release assets: `mind-my-business-<platform>`
- Environment variables: `MIND_MY_BUSINESS_CONFIG_DIR`, `MIND_MY_BUSINESS_LOG`
- Configuration directory name: `mind-my-business`
- Internal crate prefix: `mindmap-` (for example `mindmap-model`, `mindmap-format`, `mindmap-layout`)

## Technology Stack

- **Language:** Rust (stable toolchain, edition 2024, MSRV pinned in `Cargo.toml`).
- **GUI:** `eframe` / `egui` for a custom-painted infinite canvas, in-window menus and dialogs.
- **File dialogs:** native dialogs via `rfd`.
- **XML:** a streaming or DOM XML parser that does not resolve external entities (`quick-xml`
  and/or `roxmltree`); file format code must never perform network or arbitrary file access.
- **CLI:** `clap`.
- **Settings paths:** `directories`.
- **Logging:** `tracing` to stderr.
- **Fonts:** embedded default proportional font plus optional system-font fallback discovery
  (`fontdb`) for non-Latin scripts.
- **Testing:** built-in test harness, `tempfile`, `proptest`, and `egui_kittest` (or equivalent
  headless egui harness) for UI-level smoke tests.
- **Benchmarks:** `criterion`.

The project is licensed under GPL-3.0-or-later. Dependencies must have licenses compatible with GPL-3.0-or-later and must not introduce network or telemetry behavior.

## Architecture Overview

The implementation is a Cargo workspace with strict separation between headless logic and UI:

| Crate | Responsibility |
|---|---|
| `mindmap-model` | Document tree, nodes, colors, IDs, folding, unknown-XML preservation types, validation |
| `mindmap-format` | `.mm` XML reader/writer, color parsing, entity-safe parsing, canonical serialization |
| `mindmap-layout` | Text-measurement abstraction and deterministic mind-map tree layout |
| `mindmap-editor` | Headless editor controller: commands, selection, navigation, undo/redo, viewport/zoom math, save-point/dirty tracking |
| `mindmap-fs` | Atomic file writes, backups, autosave/recovery, external-modification detection, settings persistence |
| `mindmap-app` | Binary `mind-my-business`: eframe UI, menus, dialogs, input handling, file pickers, platform integration |

All core logic (model, parsing, writing, layout, navigation, undo, viewport) MUST be testable
without a display server. The UI layer is a thin shell over `mindmap-editor`.

## `.mm` Format Conventions

- `.mm` files are written as UTF-8 XML without an XML declaration, beginning with
  `<map version="mind-my-business 0.1.0">` (older files may carry older version strings such as
  `mind-my-business 0.0.1`).
- The map contains exactly one root `<node>` with nested `<node>` children.
- Node text is stored in the `TEXT` attribute (or `LOCALIZED_TEXT` for built-in strings such as
  `new_mindmap`); newlines are encoded as numeric character references (`&#xa;`).
- Node attributes used by core features include `ID`, `CREATED`, `MODIFIED`, `FOLDED`,
  `POSITION`, `COLOR`, `ALPHA`, `BACKGROUND_COLOR`, and `BACKGROUND_ALPHA`.
- Directional relationships are stored in `POSITION="top_or_left"` / `POSITION="bottom_or_right"`
  (legacy `left` / `right` are also accepted).
- Edges are child elements `<edge COLOR="#rrggbb" ALPHA="n" .../>` on the child node.
- Colors are `#rrggbb`, with an optional separate alpha attribute (`0`–`255`); `"none"` means
  unset; legacy 9-character `#rrggbbaa` values (alpha last) are accepted on read.
- All other elements and attributes (for example notes, icons, links, or style definitions) are
  out of scope for editing/rendering, but MUST be preserved when present so saving a map never
  destroys existing data.
- This project uses a single `.bak` plus atomic writes and an autosave recovery file (see `file-management`).

## Scope Summary

### Included (v1)

- Viewing and editing `.mm` mind maps on macOS, Windows, and Linux.
- Tree model with one root and ordered children.
- Add child, add sibling (after/before), edit text (multi-line), delete subtree, undo/redo.
- Reorder siblings and promote/demote nodes via keyboard/menu commands.
- Text color, background color, and incoming-edge color per node, plus reset.
- Fold/unfold, fold all/unfold all.
- Automatic deterministic two-sided tree layout with wrapping and fixed layout constants.
- Keyboard and mouse navigation with selection, auto-reveal, and fold controls.
- Zoom (10%–800%), pan, actual size, fit-to-window, cursor-anchored wheel/pinch zoom.
- Open, New, Save, Save As, backups, autosave crash recovery, recent files, dirty tracking,
  unsaved-changes prompts, external-modification conflict detection.
- Preserving unsupported `.mm` attributes/elements on round-trip.
- Error dialogs, CLI argument handling, persistent user settings, cross-platform shortcuts,
  high-DPI scaling, and baseline accessibility.

### Excluded (Non-Goals)

Explicitly out of scope for this project: plugins, scripting, formulas, AI features, printing,
exports, spell checking, editing or rendering of notes, attributes, tags, icons, images, and links
between nodes, multiple map views or tabs, drag-and-drop node moving, multi-node selection, node
clipboards (copy/cut/paste of subtrees), search/find, preferences UI, dark theme, map-level
color/background editing, layout modes other than the classic two-sided mind map, and UI
localization (English only in v1).

Unsupported data is still preserved verbatim on save where specified by `mm-file-format`.

## Conventions

- Requirements use RFC 2119 keywords (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`).
- Each requirement has at least one testable scenario in `WHEN` / `THEN` form.
- "Primary" modifier means **Command (⌘)** on macOS and **Control** on Windows/Linux.
- "Logical pixels" are device-independent layout units at zoom 1.0; the renderer multiplies by
  both zoom and the OS display scale factor when painting.
- Dimensions and gaps are expressed in logical pixels unless a file-format unit string is being
  parsed or written.
- Colors are opaque RGB unless explicitly noted; alpha from loaded files is honored on display
  and preserved until the color is edited.
- "Visible node" means a node that is not a descendant of a folded node.
- "Dirty" means the document state differs from its last saved/loaded state (undo back to the
  save point clears it).

## OpenSpec Layout

This change is described as an OpenSpec change:

```
openspec/
  project.md
  changes/build-mind-map-core-in-rust/
    proposal.md
    design.md
    tasks.md
    specs/<capability>/spec.md
```

Capability specs are delta specs (`## ADDED Requirements`). When the change is implemented and
archived, OpenSpec promotes them to `openspec/specs/<capability>/spec.md`.
