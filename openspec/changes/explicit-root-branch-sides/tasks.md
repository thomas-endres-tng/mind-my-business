# Tasks: Explicit Root-Branch Sides

## 1. Layout

- [x] 1.1 Resolve `Inherit` root children to the right; remove height-based balancing and
      redistribution while keeping explicit `Left`/`Right` sides.
- [x] 1.2 Update layout tests: side-less root children go on the right and explicit sides are kept.

## 2. Editor

- [x] 2.1 Route Tab/Enter/Shift+Enter on the root through `add_child` ->
      `begin_creation(root, None, Side::Inherit)` (a side-less last branch on the right); add
      `add_root_branch(side, now)` and use it only for the context-menu `Add Branch Left`.
- [x] 2.2 Make root-branch siblings copy the selected branch's side (Inherit stays Inherit; no
      `POSITION` written) and insert before/after as requested.
- [x] 2.3 Implement Move Up/Down on root branches within the branch's own side group (explicit
      left branches together, right and side-less branches together, each in child order): move
      one slot, wrap first <-> last inside the group, keep the side unchanged, one undo step;
      disabled and no-op (no undo entry, document not dirty) when the group has a single branch or
      on the root; ignore key repeat.
- [x] 2.4 Keep delete selecting the parent (drop the sibling-above experiment).
- [x] 2.5 Add editor unit tests for root-branch moves (wrap inside the group, explicit left
      branches, single-branch group no-op, undo/redo).

## 3. App

- [x] 3.1 Show `Add Child` (Tab), `Add Branch Right` (Enter) and `Add Branch Left` (no shortcut)
      in the root context menu. `Add Branch Right` queues the same action as Enter/Tab/Shift+Enter
      on the root (side-less right branch, no `POSITION`); add one new `Action` variant for the
      left variant calling `add_root_branch(Side::Left, now)` (explicit left branch,
      `POSITION="top_or_left"`). No keyboard shortcut adds a left branch.
- [x] 3.2 Start editing on a typed printable character, seed the buffer with it and seed the
      text editor's undo stack from a fresh `TextEditState::default()` with the old label; ignore
      whitespace and Command/Ctrl/Alt, ignore typing in a frame where an arrow key or Escape moved
      the selection, and ignore key repeat on Primary+Up/Down.
- [x] 3.3 Update the Keyboard Shortcuts dialog, `README.md` and `docs/manual-qa.md` to match:
      Enter/Shift+Enter/Tab on the root add a right branch, context menu adds left/right branches,
      typing replaces the label, root-branch Move Up/Down stays within its side group and keeps
      sides (disabled with a single branch in the group), delete selects the parent, and the
      IME/AltGr known limit is documented.

## 4. Verification

- [x] 4.1 Add UI tests for typing to edit (replaces label, typed text in the frame of an arrow key
      or Escape only navigates/cancels, typing then Esc cancels, modified keys and whitespace do
      not start editing, undo after typing restores the label across two edit sessions), key
      repeat does not move, and Cmd/Ctrl+Up moves a root branch.
- [x] 4.2 Run `cargo test`, `cargo clippy`, `cargo fmt --check` (final results recorded in the
      final report).
