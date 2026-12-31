## MODIFIED Requirements

### Requirement: Add child node
The system SHALL provide an `Add Child` command (shortcut `Tab`) that appends a new child as the last child of the selected node, unfolds the selected node if it was folded, selects the new child, and enters in-place text editing on it with empty text. When the selected node is the root, the new child SHALL be created without an explicit side (`Inherit`, shown on the right) and appended as the last root child, so `Tab`, `Enter` and `Shift+Enter` on the root all add a branch on the right.

#### Scenario: Add child to selected node
- **WHEN** node `A` with children `[B]` is selected and the user presses Tab
- **THEN** `A`'s children become `[B, New]`, `New` is selected and in edit mode with an empty text field, and the map layout updates to show it

#### Scenario: Add child to folded node
- **WHEN** folded node `A` is selected and the user presses Tab
- **THEN** `A` is unfolded, a new last child is added, selected, and opened for editing with all previous children visible

#### Scenario: Cancel creation with Escape
- **WHEN** a new child is being edited for the first time and the user presses Esc
- **THEN** the new node is removed, the previous node is selected, and no undo step is left behind

#### Scenario: Tab on root adds a right branch
- **WHEN** the root is selected and the user presses Tab
- **THEN** a new last root child without an explicit side is created, shown on the right, selected, and opened for editing

### Requirement: Add sibling nodes
The system SHALL provide `Add Sibling After` (`Enter`) and `Add Sibling Before` (`Shift+Enter`) commands. On a non-root selected node, they SHALL insert a new node immediately after or before the selected node under the same parent, unfold the parent if folded, select the new node, and enter edit mode with empty text. When the selected node is a root branch, the new sibling SHALL be created with the same side as the selected node, and a selected branch without an explicit side (`Inherit`) SHALL get a sibling without an explicit side, so no `POSITION` attribute is written. On the root node, `Enter`, `Shift+Enter` and `Tab` SHALL all behave as `Add Child`: they add a new root child without an explicit side (shown on the right), appended last, selected, and opened for editing.

#### Scenario: Add sibling after
- **WHEN** the second child `B` of `[A, B, C]` is selected and the user presses Enter
- **THEN** the children become `[A, B, New, C]` and `New` is selected and in edit mode

#### Scenario: Add sibling before
- **WHEN** the first child `A` of `[A, B]` is selected and the user presses Shift+Enter
- **THEN** the children become `[New, A, B]` and `New` is selected and in edit mode

#### Scenario: Enter on root adds a right branch
- **WHEN** the root node is selected and the user presses Enter
- **THEN** a new last root child without an explicit side, shown on the right, is created, selected, and opened for editing

#### Scenario: Shift+Enter on root adds a right branch
- **WHEN** the root node is selected and the user presses Shift+Enter
- **THEN** a new last root child without an explicit side, shown on the right, is created, selected, and opened for editing

#### Scenario: Sibling of a root branch keeps its side and order
- **WHEN** root branches `A` and `B` have explicit `Left` side and `B` is selected
- **THEN** pressing Enter creates a new left branch immediately after `B`, and pressing Shift+Enter creates one immediately before `B`; both are selected and opened for editing

#### Scenario: Sibling of a side-less root branch writes no POSITION
- **WHEN** a root branch without an explicit side is selected and the user presses Enter or Shift+Enter
- **THEN** the new sibling is created without an explicit side and no `POSITION` attribute is added to either branch

### Requirement: In-place text editing
The system SHALL allow editing the selected node's text via the `Edit Text` command (`F2`), a double-click on the node, by typing a printable character as specified in `Start editing by typing`, or by committing a newly created node; SHALL show an in-place text editor at the node's position with a visible caret; SHALL support Unicode input and IME composition; SHALL display live text changes with live layout updates; and SHALL commit the edit on `Enter`, on focus loss, or on clicking another node, and cancel it on `Escape`.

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

### Requirement: Move node among siblings and levels
The system SHALL provide structural commands: `Move Up` (`Primary+Up`) swaps the selected node with its preceding sibling; `Move Down` (`Primary+Down`) swaps it with its following sibling; `Promote` (`Primary+Left`) moves the selected node so it becomes the next sibling of its parent; and `Demote` (`Primary+Right`) moves the selected node to become the last child of its preceding sibling. Invalid operations SHALL be disabled and no-ops. Selection SHALL remain on the moved node. Moving into or out of a folded parent SHALL unfold the target parent. On a root child, `Move Up` and `Move Down` SHALL follow `Moving root branches within their side group`. On the root itself, `Move Up` and `Move Down` SHALL be disabled and do nothing.

#### Scenario: Reorder siblings
- **WHEN** children `[A, B, C]` exist and `B` is selected, Move Up is invoked
- **THEN** children become `[B, A, C]` and `B` remains selected; Move Down then yields `[A, B, C]` again

#### Scenario: Move boundary is a no-op
- **WHEN** the first child of a non-root node is selected and Move Up is invoked, or the last child of a non-root node is selected and Move Down is invoked
- **THEN** the document and its child order are unchanged

#### Scenario: Move on root is a no-op
- **WHEN** the root node is selected and Move Up or Move Down is invoked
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

## ADDED Requirements

### Requirement: Add root branch on a side
The system SHALL provide `Add Branch Right` (shortcut `Enter`) and `Add Branch Left` (no keyboard shortcut) commands in the root's context menu. Each SHALL append a new root child as the last root child, select it, and enter edit mode with empty text. `Add Branch Right` SHALL behave exactly like `Add Child`, Enter, Tab and Shift+Enter on the root: it creates a branch without an explicit side (`Inherit`, shown on the right), so no `POSITION` is written. `Add Branch Left` SHALL create the branch with an explicit `Left` side so that `POSITION="top_or_left"` is written on save. No keyboard shortcut adds a left branch.

#### Scenario: Context menu Add Branch Right
- **WHEN** the user right-clicks the root and chooses `Add Branch Right`
- **THEN** a new side-less root child is created on the right below the existing right branches, selected, and opened for editing, and no `POSITION` is written for it

#### Scenario: Context menu Add Branch Left
- **WHEN** the user right-clicks the root and chooses `Add Branch Left`
- **THEN** a new root child with explicit `Left` side is created below the existing left branches, selected, and opened for editing, and its `POSITION="top_or_left"` is saved

### Requirement: Moving root branches within their side group
`Move Up` and `Move Down` on a root branch SHALL move the branch one slot within its own side group, where explicit `Left` branches form one group and all other root branches (explicit `Right` and `Inherit`) form the other group, each in child order. The move SHALL wrap from the first slot to the last and from the last to the first within that group. A move SHALL NOT change the branch's side. Each move SHALL be a single undoable change that restores the previous order on Undo. When the branch's side group contains only one branch, `Move Up` and `Move Down` SHALL be disabled and SHALL do nothing: no undo entry is added and the document is not marked dirty. On the root itself, `Move Up` and `Move Down` SHALL be disabled and do nothing. Holding `Primary+Up` or `Primary+Down` (key repeat) SHALL NOT repeat a move.

#### Scenario: Move a root branch up within its group
- **WHEN** root branches `A` and `B` both have side `Right` and `B` is selected and the user invokes Move Up
- **THEN** `B` is shown above `A` on the right and `B` keeps side `Right`

#### Scenario: Move wraps within the group and keeps the side
- **WHEN** the first branch in its side group is selected and the user invokes Move Up
- **THEN** the branch takes the last slot in its group and its side is unchanged; Move Down on the last slot wraps it to the first slot in the same group with its side unchanged

#### Scenario: Explicit left branch among right branches stays in its group
- **WHEN** root branches are `L` (explicit `Left`), `R1` (right) and `R2` (right), and `R1` is selected and the user invokes Move Down
- **THEN** the right group order becomes `[R2, R1]` while `L` stays on the left with side `Left`, and `R1` and `R2` keep their sides; invoking Move Up or Move Down on `L` does not move it into the right group

#### Scenario: Single-branch group is disabled and adds no undo entry
- **WHEN** a root branch is the only branch in its side group, for example a single explicit `Left` branch among right branches, and the user invokes Move Up or Move Down
- **THEN** the command is disabled, the child order and every branch's side are unchanged, no undo entry is added, and the document remains not dirty

#### Scenario: Undo restores the order
- **WHEN** a root branch was moved and the user invokes Undo
- **THEN** the root's child order and every branch's side are restored to their state before the move

#### Scenario: Move on the root does nothing
- **WHEN** the root is selected and the user invokes Move Up or Move Down
- **THEN** the document and its child order are unchanged

#### Scenario: Key repeat does not repeat a move
- **WHEN** the user holds `Primary+Up` or `Primary+Down` on a root branch and the key repeats
- **THEN** only the initial key press moves the branch one slot; repeated key events do not move it again

### Requirement: Start editing by typing
The system SHALL start editing the selected node when the user types a printable character without Command, Control or Alt, and the typed characters SHALL replace the node's previous text. Whitespace SHALL NOT start editing; Space, Backspace, and Delete SHALL keep their existing commands. Escape SHALL cancel the edit, and Undo SHALL restore the old label after the edit was committed (also directly in the text editor after an edit started by typing). A printable character that arrives in the same frame as an arrow key or Escape SHALL NOT start editing; the navigation or cancel happens instead.

#### Scenario: Typing replaces the label
- **WHEN** node `A` labelled `Old` is selected, no edit is active, and the user types `New`
- **THEN** the in-place editor is open on `A` and contains `New`

#### Scenario: Escape cancels typing edit
- **WHEN** the user typed over a selected node's label and presses Escape
- **THEN** editing is cancelled and the node's text is unchanged

#### Scenario: Undo restores the replaced label
- **WHEN** the user typed `New` over the label `Old` of a node, committed the edit with Enter, and presses Undo
- **THEN** the node's text is `Old` again

#### Scenario: Modified keys do not start editing
- **WHEN** a node is selected and the user presses a key with Command, Control or Alt held
- **THEN** no edit is started by the key

#### Scenario: Whitespace does not start editing
- **WHEN** a node is selected and the user types Space, Tab or another whitespace character
- **THEN** no edit is started and existing Space/Tab commands run as before

#### Scenario: Typing after navigation or Escape in the same frame
- **WHEN** the user presses an arrow key or Escape and a printable character arrives while that key press is being handled
- **THEN** the arrow key navigates or Escape performs its normal action, and no edit is started
