# Design: Explicit Root-Branch Sides

## Current Behaviour (main)

- `mindmap-layout::resolve_root_child_sides` assigns `Inherit` root children greedily to the side
  with the smaller accumulated subtree height (ties go right). The same mechanism rebalances
  existing side-less branches on every layout, so adding, moving, folding or resizing a node can
  move an unrelated branch to the other side.
- `Editor::add_sibling_after/before` call `add_child` when the root is selected. On the root they
  create `Inherit` children; the layout decides the side (historically, an earlier version added
  the `before` branch on the left).
- On a root branch, the new sibling copies `node.side`, including `Inherit`.
- `Editor::swap_with_sibling` swaps by child index across all root children, regardless of side.
- `handle_shortcuts` does not act on `Event::Text`; editing starts only via F2 or double-click.

## Change

### Layout (`crates/mindmap-layout`)

- `resolve_root_child_sides` no longer balances by height or redistributes. An explicit `Left`
  child resolves to `Left`; an explicit `Right` child and any `Inherit` child resolve to `Right`.
  This matches Freeplane (`NodeModel.Side.DEFAULT` root children are always drawn on the right via
  `LayoutController.isTopOrLeft`; no layout-time balancing).
- Each side is still laid out as its own vertical stack in child order, centered on the root.
  Folding, resizing and editing never change a root child's side.

### Editor (`crates/mindmap-editor`)

- `Editor::add_root_branch(&mut self, side: Side, now_ms: i64) -> Option<NodeId>` appends a root
  child with the given side through `begin_creation(root, None, side, now_ms)`. It is used only
  by the root context-menu `Add Branch Left`, with `Side::Left`.
- Enter/Shift+Enter/Tab on the root do NOT call `add_root_branch(Inherit)`: `add_sibling_after` /
  `add_sibling_before` delegate to `add_child` on the root, and `add_child` calls
  `begin_creation(root, None, Side::Inherit)`. `add_child` uses `Inherit` for every parent;
  on the root this appends a side-less last branch on the right, and on any other node it is
  unchanged.
- `Editor::add_sibling_after` / `add_sibling_before`: on the root they create a side-less
  (`Inherit`) last child on the right; on a root branch the new sibling copies the selected
  node's `side` (`Inherit` stays `Inherit`, so no `POSITION` is written; `Left` / `Right` are
  copied as-is). No layout result is needed for sibling creation.
- `Editor::move_root_branch(&mut self, up: bool) -> bool`, called from `move_selected_up/down`
  when a root child is selected, moves the branch within its own side group:
  - `group` is the root children in the same left/right group as the selected branch, in child
    order: explicit `Left` children form the left group; all other children (`Right` and
    `Inherit`) form the right group.
  - With `p` the branch's index in `group`, `len = group.len()`, and `delta = -1` for Move Up or
    `+1` for Move Down, the destination is `dest = group[(p + len + delta) % len]`. The branch is
    detached and re-attached to the root at `dest`'s child index in one undoable transaction,
    keeping its side unchanged; the back/forward navigation history is dropped.
  - If the group has only one branch (`len == 1`), the move returns `false` before starting a
    transaction: no undo entry is added and the document is not marked dirty.
  - `can_move_up/down` are false for the root itself and for a root branch whose side group has a
    single branch; for non-root nodes they keep the existing index-based behaviour, and
    non-root-children keep the existing index-based swap.
  - Freeplane difference: Freeplane's `moveNodesInGivenDirection` moves through the concatenated
    list of all left branches then all right branches and records the boundary move as an
    invisible reorder. We stay inside the branch's group and record nothing for a no-op. This
    honours the base change's `undo-redo` requirement "No-op commands (no actual change) MUST NOT
    add undo entries" (`openspec/changes/build-mind-map-core-in-rust/specs/undo-redo/spec.md`), so
    no `undo-redo` delta is needed.
- `Delete` keeps selecting the parent (main's behaviour, matching Freeplane). The sibling-above
  experiment was dropped.

### App (`crates/mindmap-app`)

- The root context menu shows `Add Child` (`Tab`), `Add Branch Right` (`Enter`) and
  `Add Branch Left` (no keyboard shortcut). `Add Branch Right` queues the same action as
  Enter/Shift+Enter/Tab on the root (the existing Add Child action, which calls
  `add_child`/`begin_creation(root, None, Side::Inherit)`), so it appends a side-less branch on
  the right and writes no `POSITION`. Add one new `Action` variant for adding a root branch on
  the left; it calls `add_root_branch(Side::Left, now)` and creates a root branch with explicit
  `Side::Left` (so `POSITION="top_or_left"` is saved) and starts editing it. The Edit menu and
  toolbar are unchanged apart from hover texts.
- `handle_shortcuts`: when no key produced an action and no arrow key or Escape moved the
  selection in this frame, collect `Event::Text` from this frame that is not whitespace-only and
  arrives with no Command, Control or Alt held. On any such text, call
  `start_edit_with_cursor(Some(CursorPlacement::End))` and overwrite `edit_buffer` and the editor
  text with the typed text, so the first character is not lost before the text editor gets focus.
- Key repeat on `Primary+Up` / `Primary+Down` is ignored: only the initial key press queues
  `Move Up` / `Move Down`, so holding the key does not repeat the move.
- On the first frame of every edit session the text editor's undo stack is seeded with the
  original label. The seeding state starts from a fresh `TextEditState::default()` each session,
  so Cmd/Ctrl+Z in a later session never restores text from an earlier session and no stale
  cursor range leaks between sessions.

## Risks / Trade-offs

- Existing maps whose root branches have no `POSITION` change their look: branches previously
  balanced to the left now open on the right. This is the intended Freeplane-compatible behaviour;
  moved or explicitly sided branches keep their side.
- The first printable character replaces the label. Escape cancels the edit and Undo restores the
  old label after the edit was committed. Freeplane's default `key_type_action=EDIT_CURRENT` starts
  editing on a typed key; whether Freeplane replaces the label is unverified.
- Text input methods (IME) and AltGr (`Ctrl+Alt`) combinations do not start editing by typing
  (IME composition that starts without a prior `Event::Text`, e.g. CJK input on a selected node,
  and AltGr keys are not seen as printable text); use F2 or double-click there. This has not
  been verified with a real IME. Left as a known limit.
- Space, Backspace and Delete do not start editing; whitespace never starts editing.
- Move Up/Down on root branches differs from Freeplane at the side-group boundary: Freeplane's
  `moveNodesInGivenDirection` moves through all left branches then all right branches and records
  the boundary move as an invisible reorder, whereas we stay within the branch's side group and
  disable the command when the group has only one branch. No-op moves therefore never create an
  undo entry or mark the document dirty, honouring the base `undo-redo` requirement.
- Move Up/Down never changes a branch's side. A side is chosen with `Add Branch Left` on the root,
  or set by Promote / an explicit side change; there is no keyboard command to flip an existing
  branch's side, matching Freeplane (which has no keyboard command to choose a side either).

## Testing

- Layout tests in `crates/mindmap-layout/src/lib.rs`: side-less (`Inherit`) root children are
  placed on the right; explicit sides are kept.
- Editor unit tests in `crates/mindmap-editor/src/tests.rs` for root-branch moves: wrapping
  inside the branch's side group, explicit left branches, a single-branch group being a no-op
  (no undo entry, document not dirty), and undo/redo.
- UI tests in `crates/mindmap-app/tests/ui_smoke.rs` for typing to edit: typing replaces the
  label; text typed in the frame of an arrow key or Escape does not start editing (the arrow key
  navigates, Escape cancels); typing then Esc cancels; modified keys and whitespace do not start
  editing; undo after typing restores the label across two edit sessions; key repeat does not
  move; Cmd/Ctrl+Up moves a root branch.
