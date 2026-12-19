## ADDED Requirements

### Requirement: New map initialization
The system SHALL create a new document with one root node labeled `New Mindmap`, selected, not in edit mode, with zoom 100%, and the root centered in the viewport. Creating a new map SHALL mark the document clean (`dirty = false`) and untitled.

#### Scenario: Start with a new map
- **WHEN** the user chooses File > New
- **THEN** an untitled clean document appears with one selected root node labeled `New Mindmap`, centered at 100% zoom

### Requirement: Add child node
The system SHALL provide an `Add Child` command (shortcut `Tab`) that appends a new child as the last child of the selected node, unfolds the selected node if it was folded, selects the new child, and enters in-place text editing on it with empty text.

#### Scenario: Add child to selected node
- **WHEN** node `A` with children `[B]` is selected and the user presses Tab
- **THEN** `A`'s children become `[B, New]`, `New` is selected and in edit mode with an empty text field, and the map layout updates to show it

#### Scenario: Add child to folded node
- **WHEN** folded node `A` is selected and the user presses Tab
- **THEN** `A` is unfolded, a new last child is added, selected, and opened for editing with all previous children visible

#### Scenario: Cancel creation with Escape
- **WHEN** a new child is being edited for the first time and the user presses Esc
- **THEN** the new node is removed, the previous node is selected, and no undo step is left behind

### Requirement: Add sibling nodes
The system SHALL provide `Add Sibling After` (`Enter`) and `Add Sibling Before` (`Shift+Enter`) commands. On a non-root selected node, they SHALL insert a new node immediately after or before the selected node under the same parent, unfold the parent if folded, select the new node, and enter edit mode with empty text. On the root node, both commands SHALL behave as `Add Child`, because a root cannot have siblings.

#### Scenario: Add sibling after
- **WHEN** the second child `B` of `[A, B, C]` is selected and the user presses Enter
- **THEN** the children become `[A, B, New, C]` and `New` is selected and in edit mode

#### Scenario: Add sibling before
- **WHEN** the first child `A` of `[A, B]` is selected and the user presses Shift+Enter
- **THEN** the children become `[New, A, B]` and `New` is selected and in edit mode

#### Scenario: Sibling command on root adds child
- **WHEN** the root node is selected and the user presses Enter or Shift+Enter
- **THEN** a new last child of the root is created, selected, and opened for editing

#### Scenario: Sibling inherits explicit root-side placement
- **WHEN** a root child with explicit `Left` side is selected and a sibling after it is created
- **THEN** the new sibling is created with `Left` side so it stays on the same side; if the selected root child has `Inherit` side, the new sibling also has `Inherit` side

### Requirement: In-place text editing
The system SHALL allow editing the selected node's text via the `Edit Text` command (`F2`), a double-click on the node, or by committing a newly created node; SHALL show an in-place text editor at the node's position with a visible caret; SHALL support Unicode input and IME composition; SHALL display live text changes with live layout updates; and SHALL commit the edit on `Enter`, on focus loss, or on clicking another node, and cancel it on `Escape`.

#### Scenario: Edit existing text with F2
- **WHEN** a node with text `Old` is selected and the user presses F2
- **THEN** an in-place editor opens with the text `Old` selected, and typing `New` followed by Enter replaces the text with `New`, keeps selection on the node, and adds exactly one undo step

#### Scenario: Double-click places cursor
- **WHEN** the user double-clicks inside the text of a node
- **THEN** the node becomes selected, edit mode begins, the caret is placed at the clicked position, and no text is changed until the user types

#### Scenario: Shift+Enter inserts newline
- **WHEN** the user is in edit mode and presses Shift+Enter
- **THEN** a newline is inserted into the node text and the edit session remains active; pressing plain Enter commits the edit

#### Scenario: Escape cancels edit
- **WHEN** the user is editing an existing node's text and has typed changes, then presses Esc
- **THEN** the node's text, layout, and selection revert to their state before editing began and no undo step is added

#### Scenario: Clicking elsewhere commits
- **WHEN** the user is editing text and clicks on empty canvas or another node
- **THEN** the edit is committed first, the click is then processed against the updated layout, and the edit produces one undo step if text changed

#### Scenario: IME composition is not interrupted
- **WHEN** an IME composition session is active in the text editor and the user presses Enter to confirm a candidate
- **THEN** the Enter is consumed by the IME and does NOT commit the node edit; only a later Enter outside composition commits

#### Scenario: Tab commits edit
- **WHEN** the user is editing text and presses Tab
- **THEN** the current edit is committed (if changed) and the Tab is not inserted into the node text

#### Scenario: Unchanged text creates no undo step
- **WHEN** the user enters edit mode and leaves it without changing the text
- **THEN** the document remains clean, no undo step is added, and the modification timestamp is not changed

### Requirement: Delete subtree
The system SHALL provide a `Delete Node` command (`Delete` or `Backspace` when not editing) that removes the selected node and all of its descendants from the document. The root node MUST NOT be deletable: the command SHALL be disabled for the root and do nothing if invoked. After deleting a non-root node, its parent SHALL be selected.

#### Scenario: Delete node with children
- **WHEN** a non-root node with children is selected and Delete is pressed
- **THEN** the node and its entire subtree are removed, its parent is selected, layout updates, and the document becomes dirty

#### Scenario: Root cannot be deleted
- **WHEN** the root node is selected and Delete is pressed
- **THEN** the document is unchanged and no node is removed

#### Scenario: Delete restores via undo
- **WHEN** a deleted subtree is restored with Undo
- **THEN** all nodes, order, text, colors, IDs, timestamps, fold states, and preserved unknown XML return in their original positions

### Requirement: Move node among siblings and levels
The system SHALL provide structural commands: `Move Up` (`Primary+Up`) swaps the selected node with its preceding sibling; `Move Down` (`Primary+Down`) swaps it with its following sibling; `Promote` (`Primary+Left`) moves the selected node so it becomes the next sibling of its parent; and `Demote` (`Primary+Right`) moves the selected node to become the last child of its preceding sibling. Invalid operations SHALL be disabled and no-ops. Selection SHALL remain on the moved node. Moving into or out of a folded parent SHALL unfold the target parent.

#### Scenario: Reorder siblings
- **WHEN** children `[A, B, C]` exist and `B` is selected, Move Up is invoked
- **THEN** children become `[B, A, C]` and `B` remains selected; Move Down then yields `[A, B, C]` again

#### Scenario: Move boundary is a no-op
- **WHEN** the first child is selected and Move Up is invoked, or the last child is selected and Move Down is invoked
- **THEN** the document and its child order are unchanged

#### Scenario: Demote under previous sibling
- **WHEN** children `[A, B]` exist, `B` is selected, and Demote is invoked
- **THEN** `B` becomes the last child of `A` (the previous sibling), and if `A` was folded it is unfolded

#### Scenario: Demote without previous sibling is unavailable
- **WHEN** the first child of a parent is selected and Demote is invoked
- **THEN** the operation is disabled and the document is unchanged

#### Scenario: Promote child to sibling level
- **WHEN** node `C` is a child of `B`, where `B` is a child of `A`, and `C` is selected and Promote is invoked
- **THEN** `C` becomes the sibling immediately after `B`, under `A`

#### Scenario: Promote boundaries
- **WHEN** the root or a direct child of the root is selected and Promote is invoked
- **THEN** the operation is disabled because it would create a sibling of the root or above it, and the document is unchanged

#### Scenario: Promote to root child assigns side
- **WHEN** a node from the left branch of the root is promoted to become a direct child of the root
- **THEN** it receives explicit `Left` side so it stays on the same visual side; a promote from the right branch receives `Right`

### Requirement: Color dialogs and commands
The system SHALL provide commands `Node Text Color…`, `Node Background Color…`, and `Edge Color…` for the selected node (edge color disabled for the root), each opening a dialog with a palette of at least 16 named swatches, a `#rrggbb` hex input, a `None (Reset)` option, a preview, and Apply/Cancel buttons. Invalid hex input SHALL display inline validation and disable Apply. Applying SHALL set the chosen color with full opacity (or clear the color on None) on the selected node, close the dialog, and create one undo step only if the value changed. The system SHALL also provide a `Reset Colors` command that clears all three colors on the selected node in one undo step.

#### Scenario: Apply background color from palette
- **WHEN** the Background Color dialog is open for a node and the user picks a swatch and presses Apply
- **THEN** the node's background color becomes that opaque RGB color, the node renders with that fill, the document becomes dirty, and one undo step is recorded

#### Scenario: Hex input validation
- **WHEN** the user types `#12zz00` into the hex field
- **THEN** the field shows an inline error and Apply is disabled

#### Scenario: Reset a color to default
- **WHEN** the user selects None in the Text Color dialog and applies
- **THEN** the node's text color becomes unset, it renders with the default text color, and the color attribute is no longer emitted for that node after save

#### Scenario: Cancel leaves node unchanged
- **WHEN** the user opens a color dialog, changes the selection in the dialog, and presses Cancel or Esc
- **THEN** the node's color is unchanged and no undo step or dirty flag change occurs

#### Scenario: Edge color on root is unavailable
- **WHEN** the root node is selected
- **THEN** the Edge Color command is disabled in menus and context menu

#### Scenario: Alpha color replaced when edited
- **WHEN** a loaded node has a semi-transparent background color and the user applies a new opaque color
- **THEN** the new color has alpha 255 and the old `BACKGROUND_ALPHA` attribute is removed on save

### Requirement: Fold and unfold commands
The system SHALL provide `Toggle Folded` (`Space`) on the selected node when it has children, `Unfold and Select First Child` (`Shift+Space`), `Fold All`, and `Unfold All`. Folding operations SHALL preserve the selected node unless it becomes hidden, in which case the nearest visible ancestor SHALL be selected. Fold operations SHALL be undoable and SHALL mark the document dirty.

#### Scenario: Toggle fold changes visibility
- **WHEN** a node with children is expanded and Space is pressed
- **THEN** the node becomes folded, all descendants disappear from the canvas and layout bounds, a `+` fold indicator shows on the node, and selection stays on the node

#### Scenario: Toggle fold on leaf does nothing
- **WHEN** a leaf node is selected and Space is pressed
- **THEN** no document change, dirty flag change, or undo step occurs

#### Scenario: Shift+Space unfolds and selects child
- **WHEN** a folded node with children is selected and Shift+Space is pressed
- **THEN** the node is unfolded and its first visible child is selected; if the node is a leaf or has no children, nothing changes

#### Scenario: Fold all hides selection under visible ancestor
- **WHEN** Fold All is invoked while a deeply nested node is selected
- **THEN** every node with children becomes folded, the selection moves to the nearest visible ancestor (the root or a node left visible), and one undo step is recorded

#### Scenario: Unfold all reveals subtree
- **WHEN** Unfold All is invoked
- **THEN** every node's folded flag becomes false, all nodes become visible, selection remains valid, and one undo step is recorded

### Requirement: Single selection model
The system SHALL maintain exactly one selected node at all times. Clicking a node SHALL select it. Selection changes SHALL NOT modify the document or dirty flag. Commands requiring a selected node SHALL always operate on the single current selection.

#### Scenario: Selection is never empty
- **WHEN** the user clicks on empty canvas
- **THEN** the current selection stays selected and the document remains unchanged

#### Scenario: Selection change does not dirty document
- **WHEN** the user selects a different node
- **THEN** the document's dirty flag, modification timestamps, undo history, and save state are unchanged

### Requirement: Dirty document tracking
The system SHALL mark the document dirty after every committed document mutation and SHALL track whether the current in-memory state matches the last saved/loaded state so that undoing back to the save point makes the document clean again. Selection changes, viewport zoom/pan, opening dialogs, and failed/cancelled edits MUST NOT mark the document dirty.

#### Scenario: Edit marks dirty
- **WHEN** a node's text is changed and the edit committed
- **THEN** the document becomes dirty and the window title shows a dirty marker

#### Scenario: Undo to save point clears dirty
- **WHEN** a document is saved, then edited once, then the edit is undone
- **THEN** the document is clean again and the title's dirty marker disappears

#### Scenario: Zoom does not dirty
- **WHEN** the user zooms and pans a saved document
- **THEN** the document remains clean and no undo step is created
