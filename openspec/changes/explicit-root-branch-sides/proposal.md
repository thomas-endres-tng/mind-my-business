# Proposal: Explicit Root-Branch Sides

## Why

The layout currently balances root children without a stored side by subtree height, so a branch
without `POSITION` can end up on the left or the right and can move to the other side when another
branch is added, folded or resized. Freeplane does not do this: a root child with the default side
is always drawn on the right. Matching Freeplane makes the root layout predictable and makes a
branch's side an explicit property the user controls rather than a side effect of tree heights.

Keyboard commands also need to follow Freeplane closely: on the root, Enter, Shift+Enter and Tab all add a
branch on the right; on a root branch, Enter and Shift+Enter add a sibling on the same side before
or after it. Move Up/Down on root branches stay within the branch's own side group, with one
deliberate difference from Freeplane at the group boundary (see item 5). And renaming a selected
node should start on typing, without F2 or a double-click.

## What Changes

1. **Layout: side-less root branches are always on the right.** Root children without a stored side
   (`Side::Inherit`, no `POSITION` in the file) are drawn on the right, like Freeplane's
   `LayoutController.isTopOrLeft`. Height-based balancing and layout-time redistribution are
   removed. Explicit `Left` and `Right` sides are still honoured. Existing maps whose root branches
   have no `POSITION` therefore open with all root branches on the right.
2. **Enter, Shift+Enter and Tab on the root all add a right branch.** The new branch is appended
   last, has no explicit side, is selected, and starts in edit mode.
3. **Siblings of a root branch copy its side.** Enter adds a sibling after the selected branch and
   Shift+Enter one before it, on the same side. A branch without a stored side gets a sibling
   without a stored side, so no `POSITION` is written. Nothing is pinned or rebalanced.
4. **Choosing a side.** The root's context menu offers `Add Child` (`Tab`), `Add Branch Right`
   (`Enter`) and `Add Branch Left` (no shortcut). `Add Branch Right` behaves like Enter, Tab and
   Add Child on the root: it appends a branch on the right without an explicit side, so no
   `POSITION` is written. `Add Branch Left` creates a branch with an explicit left side (`POSITION="top_or_left"`
   on save). Only branches given an explicit side this way (or through Promote / an explicit side
   change) have a saved `POSITION`; values are `top_or_left` / `bottom_or_right`, the same values
   Freeplane writes. No keyboard shortcut adds a left branch.
5. **Move Up / Move Down on root branches stay within the branch's side group.** Explicit left
   branches form one group and all other root branches (explicit right and side-less) form the
   other. `Move Up` / `Move Down` moves the branch one slot within its own group, wraps first
   <-> last inside that group, never changes its side, is one undoable change, and is not repeated
   while the key is held. When the branch's group has only one branch, the commands are disabled
   and do nothing: no undo entry is added and the document is not marked dirty. Freeplane differs
   here: its `moveNodesInGivenDirection` moves through all left branches then all right branches
   and records the boundary move as an invisible reorder; we do not record no-op moves, honouring
   the base undo-redo rule that no-op commands add no undo entries. Nothing happens on the root
   itself.
6. **Delete still selects the parent.** The experiment to select the sibling above after a delete
   was dropped; delete keeps main's behaviour (Freeplane selects the parent or nearest visible
   ancestor).
7. **Typing starts editing.** A printable character typed on a selected node starts editing and
   replaces the label (Freeplane's default `key_type_action=EDIT_CURRENT` starts editing on a typed
   key; whether Freeplane replaces the label is unverified). Escape cancels; Cmd/Ctrl+Z restores
   the old label. Cmd/Ctrl/Alt combinations and whitespace do not start editing, and a character
   typed in the same frame as an arrow key or Escape does not start editing.

## Impact

- Affected code: `crates/mindmap-layout` (root side resolution), `crates/mindmap-editor`
  (root branch creation, sibling creation, root-branch move), `crates/mindmap-app`
  (shortcuts, context menu, editor undo seeding), `README.md`, `docs/manual-qa.md`, and the
  in-app shortcut list (Keyboard Shortcuts dialog).
- Affected specs: `layout`, `document-model`, `platform-and-quality`, `editing` and `desktop-ui`
  (delta specs in `specs/`; the base change `build-mind-map-core-in-rust` is not archived yet, so
  its requirement text is what gets modified).
- No file-format change: explicit sides are still stored as `POSITION` with the values Freeplane
  writes (`top_or_left` / `bottom_or_right`); legacy `left` / `right` are still read. Fewer
  branches may get a `POSITION` written than before because side-less branches stay side-less.
- Behaviour change for existing files: a map whose root branches have no `POSITION` previously
  appeared split between left and right; it now opens with all root branches on the right.
  Freeplane shows such files the same way.

## Decisions

- Side-less root branches are placed on the right rather than left or balanced, matching
  Freeplane.
- New root branches from Enter/Shift+Enter/Tab are side-less (shown right); `Add Branch Left`,
  Promote and explicit side changes write an explicit `POSITION`.
- Move Up/Down on a root branch reorders it only within its own side group (explicit left
  branches together, right and side-less branches together), wrapping inside the group without
  changing its side. Unlike Freeplane, the move never crosses the group boundary, a single-branch
  group is disabled, and no-op moves never create an undo entry or dirty the document. Key
  repeat on Move Up/Down is ignored.
- Typing replaces the label instead of appending. Escape cancels the edit and Undo restores the
  old label. Text input methods (IME) and AltGr combinations do not start editing by typing
  (known limit: use F2 or double-click).
- Delete selects the parent; the sibling-above selection experiment is not part of this change.
