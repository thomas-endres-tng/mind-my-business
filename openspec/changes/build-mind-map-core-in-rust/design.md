# Design: mind-my-business Core

## 1. Goals and Constraints

- Correct, lossless round-tripping of `.mm` files for core content and opaque
  preservation of unsupported content.
- Simple, predictable editing and navigation.
- Headless-testable core; thin GUI shell.
- Cross-platform desktop (macOS, Windows, Linux), high-DPI aware, no network access.

## 2. Workspace Layout

```
Cargo.toml                      # workspace, pinned toolchain/MSRV
crates/
  mindmap-model/                # pure data structures + invariants
  mindmap-format/               # .mm XML reader/writer + colors + validation
  mindmap-layout/               # TextMeasurer trait + layout engine
  mindmap-editor/               # headless controller: selection, commands, undo, viewport, navigation
  mindmap-fs/                   # atomic saves, backups, autosave, settings, conflict detection
  mindmap-app/                  # eframe/egui binary `mind-my-business`
tests/fixtures/                 # sample .mm files (hand-authored/minimal)
```

Dependency direction is strictly acyclic:
`mindmap-model` ← `mindmap-format`, `mindmap-layout` ← `mindmap-editor` ← `mindmap-fs` / `mindmap-app`.
`mindmap-app` owns all I/O orchestration and dialogs; `mindmap-editor` never touches the
filesystem directly except through injected paths/state.

## 3. Data Model

### 3.1 Arena tree

```rust
pub struct Document {
    pub root: NodeId,
    pub nodes: SlotMap<NodeId, Node>,      // slotmap or generational arena
    pub map_meta: MapMeta,                  // version attr, unknown map attrs/children
    pub revision: u64,                      // bumped on every semantic mutation
}

pub struct NodeId(u32);                     // internal, never persisted

pub struct Node {
    pub xml_id: String,                     // persisted ID="ID_123"
    pub text: String,                       // persisted TEXT (or resolved LOCALIZED_TEXT)
    pub text_source: TextSource,            // Text | Localized { raw_key }
    pub created_ms: Option<i64>,            // CREATED
    pub modified_ms: Option<i64>,           // MODIFIED
    pub folded: bool,                       // FOLDED
    pub side: Side,                         // Inherit | Left | Right (POSITION)
    pub side_raw: Option<String>,           // unknown/legacy POSITION preserved if untouched
    pub text_color: Option<Color>,          // COLOR + ALPHA
    pub background_color: Option<Color>,    // BACKGROUND_COLOR + BACKGROUND_ALPHA
    pub edge_color: Option<Color>,          // <edge COLOR> + ALPHA
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub unknown_attrs: Vec<(String, String)>,
    pub unknown_children: Vec<RawXml>,      // notes, icons, styles, any other element
    pub edge_unknown_attrs: Vec<(String, String)>, // WIDTH/STYLE/DASH etc.
}
```

Invariants (validated after load and maintained by commands):

1. Exactly one root; `root.parent == None`.
2. Every non-root node has exactly one parent; parent's `children` contains it exactly once.
3. No cycles; all nodes reachable from root.
4. `xml_id` non-empty and unique within the map.
5. `children` order is meaningful and preserved.
6. Only root children interpret `side`; non-root `side` is preserved but ignored by layout.

### 3.2 Colors

```rust
pub struct Color { r: u8, g: u8, b: u8, a: u8 } // a == 255 for opaque
```

- File representation for nodes/edges: `COLOR="#rrggbb"` plus optional `ALPHA="0..255"`; same for
  `BACKGROUND_COLOR` / `BACKGROUND_ALPHA`. `"none"` → unset.
- Legacy 9-char `#rrggbbaa` (alpha in the last two hex digits) accepted on read. Invalid color strings are left untouched in
  `unknown_attrs` and treated as unset, with a non-fatal warning.
- Writing an edited color always emits `#rrggbb` and omits `ALPHA` when alpha is 255. Editing a
  color always sets alpha to 255.
- Edge element attributes other than `COLOR`/`ALPHA` (e.g. `WIDTH`, `STYLE`, `DASH`) are kept in
  `edge_unknown_attrs` and re-emitted.

### 3.3 Unknown-content preservation (`RawXml`)

Parsing builds a small DOM (`XmlElement { name, attrs: Vec<(String,String)>, children:
Vec<XmlChild>, text, ... }`). Known fields are extracted into typed model fields; every other
element/attribute is retained as raw data:

- Unknown attributes on `<map>` and `<node>`: stored name/value pairs, re-emitted with original
  values. Attributes that become known/edited are removed from the unknown set.
- Child elements other than the supported `<edge>` (notes, icons, fonts, style definitions, and
  any other element) are stored as ordered raw subtrees and re-emitted under the same node, so
  nested style definitions on the root node are preserved automatically.
- Map-level siblings of the root `<node>` (other elements and XML comments) are preserved in
  `map_meta`.
- Unknown attributes/elements are never interpreted or executed. They are dropped only when the
  owning node/subtree is deleted, or when the owning attribute is superseded by an edit.
- `LOCALIZED_TEXT` on editable nodes: if `TEXT` is absent, display resolves `new_mindmap` →
  `"New Mindmap"` and otherwise shows the raw key. While unedited, `LOCALIZED_TEXT` is preserved;
  once text is edited, `TEXT` is written and `LOCALIZED_TEXT` is removed.
- When writing a node, supported attributes are emitted first in canonical order, followed by
  sorted unknown attributes. Supported `<edge>` is emitted (if any color or preserved edge attrs),
  followed by preserved raw child elements in their original relative order.

## 4. File Format Reader/Writer

### 4.1 Reading pipeline

1. Check file size ≤ 256 MiB; read bytes.
2. Detect UTF-8 BOM / UTF-16 LE/BE BOM and decode; reject unsupported encodings with an error.
3. Parse XML with DTD/external-entity resolution disabled (reject `<!DOCTYPE` / entity expansion).
4. Validate root element is `<map>`; find its single root `<node>` child (whitespace/comments
   ignored). Zero or multiple roots → error including path and line/column.
5. Walk node tree iteratively (no recursion; depth limit 10,000; node count limit 1,000,000).
6. Assign IDs: keep the first occurrence of a valid ID; generate new unique `ID_<decimal>` for
   missing or duplicate IDs; log a warning. Generated IDs are `ID_` + a non-zero random-seeded
   counter combined with the max numeric suffix observed in the document, checked against the
   existing set and against IDs generated so far.
7. Parse supported attributes/elements; collect unknown content.
8. Validate tree invariants and return `Document` + warnings.

Errors never mutate the currently open document. Parser code returns `Result` and contains no
panics on arbitrary bytes (fuzz-tested).

### 4.2 Writing pipeline

- Serialize to an in-memory buffer first (so serialization failures cannot produce partial files).
- Output UTF-8 without BOM, LF newlines, `<?xml ...?>` omitted.
- Root: `<map version="...">`; preserve loaded `version` attribute, or use
  `mind-my-business 0.1.0` for new maps. Preserve unknown map attributes.
- Emit map-level preserved elements/comments before/around root as loaded.
- Attribute escaping: `&` → `&amp;`, `<` → `&lt;`, `>` → `&gt;`, `"` → `&quot;`, `'` → `&apos;`;
  `\n` → `&#xa;`, `\r` → `&#xd;`, `\t` → `&#x9;` inside attribute values. Characters not legal
  in XML 1.0 (including NUL) are replaced with U+FFFD before serialization.
- Node attribute order: `TEXT`, `LOCALIZED_TEXT` (if preserved), `ID`, `CREATED`, `MODIFIED`,
  `FOLDED` (only when folded; root always emits `FOLDED="false"` or `"true"`), `POSITION` (only
  for root children with explicit side), `COLOR`, `ALPHA`, `BACKGROUND_COLOR`, `BACKGROUND_ALPHA`,
  then sorted unknown attributes.
- Canonical child order per node: `<edge .../>` first (if needed), then raw preserved elements in
  original order, then child `<node>` elements in child order.
- Deterministic output: saving an unmodified loaded document produces semantically identical XML,
  and save→load→save with no edits is byte-for-byte idempotent.
- Pretty-printing: 2-space indentation for readability; text content only inside preserved raw
  subtrees (emitted verbatim or re-indented without changing text nodes). Preservation requirement
  is semantic XML equivalence; raw subtree whitespace is preserved.

### 4.3 Color parsing rules

See §3.2. Edge `ALPHA` and node `ALPHA`/`BACKGROUND_ALPHA` values are parsed as `u8`; out-of-range
or non-numeric values are left untouched in unknown attrs and ignored for rendering.

## 5. Headless Editor and Commands

```rust
pub enum Command {
    AddChild { parent: NodeId },
    AddSiblingAfter { node: NodeId },
    AddSiblingBefore { node: NodeId },
    EditText { node: NodeId, new_text: String },       // one undo step per edit session
    DeleteSubtree { node: NodeId },
    MoveUp { node: NodeId },
    MoveDown { node: NodeId },
    Promote { node: NodeId },
    Demote { node: NodeId },
    SetTextColor { node: NodeId, color: Option<Color> },
    SetBackgroundColor { node: NodeId, color: Option<Color> },
    SetEdgeColor { node: NodeId, color: Option<Color> },
    SetFolded { node: NodeId, folded: bool },
    FoldAll,
    UnfoldAll,
}
```

- All mutations flow through `Editor::apply(command)`; the UI never mutates the model directly.
- Undo uses inverse commands/snapshots: deleted subtrees are stored as owned snapshot trees;
  text edits store old/new; color and fold commands store old values; moves store indices.
- Selection and viewport are editor state, not document state.
- `Editor` tracks: `doc`, `selection: NodeId`, `edit_session: Option<EditSession>`, undo stack,
  redo stack, `save_point: Option<usize>` (or history id), viewport `{ camera_center: (f64,f64),
  zoom: f32 }`, file path, read-only/external baseline metadata.

### 5.1 Save-point dirty tracking

- Each commit pushes a command with a monotonically increasing state id; saving records the
  current state id. `dirty = current_state_id != saved_state_id`.
- Undoing/redoing can return to the saved state, clearing `dirty`.
- If history eviction removes the saved state, the document remains dirty until saved again.

### 5.2 Text editing sessions

- Entering edit mode creates an `EditSession` capturing original text.
- Keystrokes update a transient live text (layout updates live so the node grows as needed).
- Commit produces one `EditText` command only if text changed. Cancel restores original text,
  layout, and selection.
- Newly created nodes enter edit mode immediately; cancelling removes the new node and restores
  previous selection (creation + edit collapsed into one undo step on commit, or removed on
  cancel).

## 6. Layout Engine

### 6.1 Constants (logical px at 100% zoom)

| Constant | Value |
|---|---|
| Base font size | 14.0 |
| Node horizontal padding | 12.0 each side |
| Node vertical padding | 8.0 top and bottom |
| Node border width | 1.5 |
| Corner radius | 6.0 |
| Min node width / height | 24.0 / 28.0 |
| Max text width | 320.0 (wrap after) |
| Horizontal gap (parent edge → child edge) | 48.0 |
| Vertical gap (between sibling subtrees) | 16.0 |
| Fit padding | 32.0 |
| Fold indicator radius / offset | 7.0 / 6.0 outside node edge |

### 6.2 Measurement

`TextMeasurer` trait abstracts font measurement (`measure(text, font_size, max_width) -> Vec2`),
implemented by egui in the app and by a deterministic test measurer in headless tests (e.g.,
fixed 8×16 px per character or fontdue-based). Node size accounts for embedded newlines, word
wrapping at `max_text_width`, and character-level breaking for overlong words. Node text is
preserved exactly, including leading/trailing spaces and empty strings (empty text yields minimum
node size).

### 6.3 Placement algorithm

Inputs: document, fold states, measurer, constants. Output: `LayoutResult { rects: HashMap<NodeId,
Rect>, bounds: Rect, visible: Vec<NodeId> }`.

1. Hidden set = all descendants of folded nodes. Excluded from layout and edges.
2. **Side resolution for root children:** explicit `Left`/`Right` are kept. `Inherit` children are
   assigned greedily in child order to the side with smaller accumulated subtree height (tie goes
   to `Right`).
3. **Subtree height** for a node on its outward side:
   `height(n) = max(node_height(n), sum(height(child_i)) + VGAP*(k-1))` over visible children.
   Folded nodes have no visible children so `height = node_height`.
4. **Placement:** root center at world `(0,0)`. Define `subtree_height(node)` from step 3, and
   define `place(node, cx, cy, side)` recursively (or with an explicit stack):
   - Record the node's rectangle centered at `(cx, cy)`. For a node on side `Right`, the node's
     left edge is `cx - width/2`; for a node on side `Left`, its right edge is `cx + width/2`.
   - Let `H = sum(subtree_height(child_i)) + VGAP*(k-1)` over the node's visible children.
   - Set `top = cy - H/2`.
   - For each child `i` in child order:
     - `child_cy = top + subtree_height(child_i)/2`.
     - If side is `Right`: `child_cx = node.right + HGAP + child.width/2`.
     - If side is `Left`: `child_cx = node.left - HGAP - child.width/2`.
     - Call `place(child_i, child_cx, child_cy, side)`.
     - `top += subtree_height(child_i) + VGAP`.
   - For the root, place the root at `(0, 0)` once, then run the child-stacking loop separately
     for the resolved `Right` child group and the resolved `Left` child group, both centered on
     the root's center y. For non-root nodes, all visible children extend on the node's own side.
   - Because `subtree_height(node) >= node.height` and the children stack is centered on the node,
     the node's own rectangle fits inside a vertical band of height `subtree_height(node)`
     centered at `cy`. Sibling subtree blocks are stacked with `VGAP` between bands, and left/right
     sides are separated by the root, so no visible nodes overlap.
5. Bounds = union of all visible node rectangles; if empty (impossible; root always visible),
   use root rect.

The layout is computed synchronously after any layout-affecting model change (live edit text,
node creation/deletion, structural moves, fold changes, or font/measurement changes). Color
changes, selection, zoom, and panning never recompute layout.

**Complexity:** O(N) per layout; target < 50 ms for 10,000 visible nodes. Use iterative traversal
to avoid stack overflow on deep trees (renderer and layout must not recurse unboundedly; stack
depth capped by input limit 10,000 — prefer explicit stacks).

### 6.4 Layout limitations

- Only the horizontal two-sided classic mind-map layout is implemented; other layout-related
  attributes in the file are preserved but ignored visually.
- Node shapes are always rounded rectangles; shape attributes are preserved but not rendered
  differently.
- Style definitions and style references are preserved but not evaluated; only explicit node
  colors and edge colors affect rendering.

## 7. Rendering and Interaction

### 7.1 Coordinate transform

World-to-screen: `screen = (world - camera_center) * zoom + viewport_size / 2` in logical pixels,
then multiplied by `pixels_per_point` by egui. Screen-to-world is the inverse. Hit-testing uses
the same transform and laid-out rectangles (`world rect` → screen rect), guaranteeing clicks
match pixels.

### 7.2 Painting order

1. Fill viewport with canvas background `#FAFAF8`.
2. Cull to visible world rect expanded by margin.
3. Paint edges (cubic Bezier, control points offset horizontally by 50% of dx; 1.5 px * zoom,
   color = child edge color or `#808080`, alpha honored; skip edges to hidden nodes).
4. Paint nodes: rounded rect (`radius 6 * zoom`), fill = background color or `#FFFFFF`, border =
   `#CFD4DC` (or darker blend of background), text (`#1F2328` or text color), wrapped per layout.
5. Fold indicator for nodes with children: circle on outward side (`Right` for right-side/root,
   `Left` for left-side), white fill, gray border, `+`/`−` glyph; hover highlight; drawn above
   edges.
6. Selection highlight: outer white halo + 2 px blue `#2563EB` outline around selected node (and
   around fold indicator hit area if hovered). Selected node painted last among nodes.
7. Edit overlay: in-place text editor at node rect with same font/scale, caret, IME support;
   live text shown.

### 7.3 Interaction events

- Left-click node: select.
- Double-click node: select + enter edit mode with cursor at click (if not already editing).
- F2: edit selected (select all text).
- Click fold indicator: toggle fold (does not change selection unless node was unselected? Keep
  selection on clicked node).
- Right-click node: select + open context menu.
- Left-drag on empty canvas, middle-drag anywhere, Space+left-drag anywhere: pan.
- Mouse wheel: pan vertically; Shift+wheel: pan horizontally; Primary+wheel or trackpad pinch:
  zoom anchored at pointer.
- Keyboard handling priority: active modal dialog > active text editor > menu accelerators /
  canvas shortcuts. Printable characters in edit mode go to text editor (IME-aware).
- Dragging a file onto the window opens it (with unsaved prompt).

## 8. Undo/Redo

- Command pattern with stored inverses; deleted subtrees stored as deep-owned snapshots
  (including unknown XML, IDs, timestamps, fold, colors, side).
- History capacity 100 steps (oldest evicted; redo stack cleared on new command).
- One user action = one undo step: text edit session, color dialog apply, each structural command,
  fold command, FoldAll/UnfoldAll.
- Selection after undo/redo: prefer node referenced by the command if it exists in the restored
  document; else nearest existing ancestor (usually parent/root).
- Save point: history tracks state ids (see §5.1).

## 9. Persistence, Backups, Autosave

- **Atomic save:** serialize to memory; write to sibling temp file `.name.mm.tmp-<pid>-<rand>`
  with create-new; flush/sync; copy permissions from existing file (Unix); rename over target;
  fsync parent directory (Unix). On any failure remove temp, leave original untouched.
- **Backup:** before replacing an existing file, copy current on-disk file to `<file>.bak`
  (overwrite old `.bak`). Failure logs warning and is surfaced non-modally; save continues.
- **Autosave:** timer every 60 s, only if dirty and changed since last autosave.
  - Path-backed docs: write `<dir>/.<name>.mm.autosave` atomically.
  - Untitled docs: write `<config-dir>/recovery/untitled-<session>.mm` atomically.
  - Autosave doesn't alter path/dirty/save-point. Successful manual save deletes the autosave.
  - "Don't Save"/discard deletes the autosave. Normal close after clean state no autosave remains.
- **Recovery:** when opening a file with a sibling autosave (or on startup for untitled recovery
  files), prompt Recover / Discard. Recover parses the autosave into the document (path = original
  path, dirty = true, baseline = original file stat if exists); parse failure reports error and
  leaves original untouched. Discard deletes the autosave file.
- **External modification:** store baseline `(mtime, len, content_hash)` at load/save. Before save
  and on window focus, stat the target; if it changed, block normal save and show conflict dialog:
  Overwrite / Save As… / Cancel. Reload-from-disk is a future enhancement.
- **Read-only:** file permissions checked at open; if not writable, status bar and title indicate
  read-only; Save shows error suggesting Save As; Save As works to a writable location.

## 10. Settings

- JSON file in platform config directory:
  - macOS: `~/Library/Application Support/mind-my-business/settings.json`
  - Windows: `%APPDATA%\mind-my-business\settings.json`
  - Linux: `$XDG_CONFIG_HOME/mind-my-business/settings.json` or `~/.config/mind-my-business/settings.json`
- Fields: `recent_files` (max 10, absolute paths, most recent first), `last_open_dir`,
  `last_save_dir`, `window: { width, height, maximized }`.
- Missing/corrupt file → defaults with warning; corrupt file renamed `.invalid` if possible.
- Atomic writes; write failures ignored with stderr warning.
- Environment override `MIND_MY_BUSINESS_CONFIG_DIR` (for tests and portable use) replaces the config
  directory.

## 11. UI Shell (egui)

- Full-window canvas plus top menu bar; no side panels/toolbars in v1 (all actions in menus,
  context menu, and shortcuts).
- In-window modal layer for dialogs (color picker, prompts, errors, shortcuts help, About).
- Native file dialogs via `rfd` (Open/Save As); default filter `Mind Maps (*.mm)`.
- Status bar: zoom percentage (`100%`), document state/read-only indicator, transient messages
  (e.g. "Saved", "No previous sibling to move before").
- Color dialog custom egui widget: 16-swatch palette, `#rrggbb` text input with validation,
  "None (reset)" option, live-preview swatch, Apply/Cancel. Reset command resets all three colors
  on selected node.
- Error dialog: summary, expandable details, OK. Copy-details button optional.
- Window title: `<* if dirty><name>< (read-only) if readonly> — mind-my-business`; `<name>` is file name
  or `Untitled`.

## 12. Testing Strategy

- **Unit:** model invariants; commands; undo; color parse/write; escaping; ID generation; layout
  geometry; navigation selection; viewport transforms; fit calculation; settings parsing.
- **Integration:** temp-dir filesystem tests for atomic save (including injected write/rename
  failures), backup rotation, autosave/recovery, conflict detection, recent-file pruning.
- **Golden fixtures:** load → save → reload; byte-idempotence; unknown XML equality; fixtures with
  notes/styles/icons/links; colors with alpha; old POSITION values; duplicate/missing IDs;
  UTF-8/Unicode/emoji/newlines; malformed XML; BOM/UTF-16; oversized/depth-limited docs.
- **Property tests (`proptest`):** arbitrary node trees round-trip; parser never panics on random
  bytes; layout has no sibling-subtree overlaps and preserves gaps; undo/redo restores exact
  snapshot.
- **UI headless smoke (`egui_kittest`)**: create child/edit/delete, color apply, fold, zoom, fit,
  prompt cancel paths.
- **Manual QA checklist per OS:** native dialogs, IME text entry, HiDPI/scale changes, trackpad
  pan/zoom, keyboard shortcuts (Cmd vs Ctrl), window close with dirty doc, drag-and-drop.
- **Benchmarks:** 10k-node synthetic map parse, layout, and frame time; tracked with criterion.
- **Fuzzing (cargo-fuzz) optional in CI nightly:** XML parser target.

## 13. Error and Limit Policy

- Limits: file size 256 MiB, node count 1,000,000, tree depth 10,000, XML element depth 10,000.
  Exceeding → clear load error; no partial document.
- All filesystem writes atomic; no operation may leave a truncated target.
- No `unwrap`/`expect` on untrusted data paths (parser, filesystem); errors propagated and shown.
- Top-level panic hook logs to stderr and exits non-zero; autosave files remain for recovery.

## 14. Shortcut Summary

| Action | Shortcut |
|---|---|
| New map | Primary+N |
| Open | Primary+O |
| Save | Primary+S |
| Save As | Primary+Shift+S |
| Quit | Primary+Q (macOS; Alt+F4/other OS close on Windows/Linux) |
| Undo / Redo | Primary+Z / Primary+Shift+Z (Primary+Y also on Win/Linux) |
| Add child | Tab |
| Add sibling after | Enter |
| Add sibling before | Shift+Enter |
| Edit text | F2 (or double-click) |
| Commit edit | Enter (Shift+Enter inserts newline) |
| Cancel edit | Esc |
| Delete subtree | Delete or Backspace |
| Move up / down | Primary+Up / Primary+Down |
| Promote / demote | Primary+Left / Primary+Right |
| Toggle fold | Space |
| Unfold and select first child | Shift+Space |
| Fold all / Unfold all | menu only (View) |
| Select root | Esc |
| Directional navigation | Arrow keys |
| Zoom in / out | Primary+Plus or Primary+= / Primary+Minus |
| Actual size | Primary+0 |
| Fit to window | Primary+1 |
| Pan | Wheel (Shift+wheel horizontal), middle-drag, Space+drag, drag empty canvas |
| Zoom at pointer | Primary+wheel, pinch gesture |
| Text field clipboard/undo/select all | Primary+X/C/V/Z/A inside edit mode |

Shortcut details and edge rules are specified in `desktop-ui`, `editing`, `navigation`, and
`zoom-and-viewport`; this table is a summary only.
