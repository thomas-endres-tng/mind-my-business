## ADDED Requirements

### Requirement: Undoable document mutations
The system SHALL maintain a linear undo history for every committed document mutation: adding nodes, editing text, deleting subtrees, moving/reordering/promoting/demoting nodes, setting/resetting text, background, and edge colors, toggling fold state, Fold All, and Unfold All. Selection changes, zoom, pan, dialog cancellation, and failed operations MUST NOT create undo entries.

#### Scenario: Each edit type is undoable
- **WHEN** the user performs any supported mutation and then invokes Undo
- **THEN** the document returns to the exact state before that mutation, including node tree, text, colors, fold flags, IDs, timestamps, side placement, and preserved unknown XML

#### Scenario: Non-mutations are not undoable
- **WHEN** the user selects another node, zooms, pans, opens and cancels a dialog, or attempts a disabled command
- **THEN** the undo stack is unchanged and Undo is unavailable if it was previously unavailable

#### Scenario: Undo of creation removes node
- **WHEN** the user creates a child via Tab, types `Hello`, presses Enter to commit, and then invokes Undo once
- **THEN** the new node is removed and selection returns to the parent; the entire create-and-edit action is one undo step

### Requirement: Redo and history branching
The system SHALL provide Redo (`Primary+Shift+Z`, and `Primary+Y` on Windows/Linux) to reapply undone commands in reverse order. Performing any new document mutation after undoing SHALL discard the redo stack.

#### Scenario: Redo restores undone edit
- **WHEN** the user edits a node, invokes Undo, then invokes Redo
- **THEN** the edited state is restored with the same text, colors, structure, and selection behavior

#### Scenario: New edit clears redo
- **WHEN** the user performs two edits, undoes one, and then edits a different node
- **THEN** Redo becomes unavailable and the undone second edit cannot be reapplied

### Requirement: History capacity
The system SHALL retain at least 100 undo steps. When the capacity is exceeded, the oldest undo steps SHALL be discarded; discarding steps MUST NOT corrupt the current document or allow redo past the retained boundary.

#### Scenario: Long history limited safely
- **WHEN** a user performs 150 undoable edits
- **THEN** at least the most recent 100 edits can be undone and redone correctly, and the document remains valid after exhausting the retained history

### Requirement: Selection restoration on undo/redo
After Undo or Redo, the system SHALL select the node primarily affected by the command if that node exists in the restored document; if it does not exist, the system SHALL select the nearest existing ancestor (ultimately the root). The selection SHALL be visible (folded ancestors unfolded if needed) or moved to the nearest visible ancestor.

#### Scenario: Undo edit keeps node selected
- **WHEN** a node is edited and then Undo is invoked while another node is selected
- **THEN** the affected node becomes selected and its restored text is visible

#### Scenario: Undo delete restores selection
- **WHEN** a subtree is deleted and Undo restores it
- **THEN** the restored node is selected and any folded ancestor that would hide it is unfolded

### Requirement: Save-point dirty integration
The system SHALL associate the saved state with a position in the undo history so that `dirty` is true exactly when the current history position differs from the last saved position. Undoing back to the saved position SHALL clear the dirty flag; redoing away from it SHALL set it again. If the saved position is evicted because history exceeds capacity, the document SHALL remain dirty until saved again.

#### Scenario: Save then edit then undo
- **WHEN** a document is saved, edited (dirty), and then undone back to the saved state
- **THEN** the document becomes clean and closing it does not prompt to save

#### Scenario: Redo after returning to save point dirties again
- **WHEN** the document is clean after undoing to the save point and the user redoes the edit
- **THEN** the document becomes dirty again

#### Scenario: Eviction of save point stays dirty
- **WHEN** the save point is evicted from the undo history by more than the capacity of new edits and all those edits are undone
- **THEN** the document remains dirty because the exact saved state cannot be recreated by undo

### Requirement: Coalesced and atomic undo steps
The system SHALL record exactly one undo step per user action: an entire text editing session (from entering edit mode to committing), one color dialog Apply, one structural command, one fold toggle, one Fold All/Unfold All command, and one new-node creation combined with its initial text edit. No-op commands (no actual change) MUST NOT add undo entries.

#### Scenario: Text session coalesced
- **WHEN** the user types fifty characters into a node and commits with Enter
- **THEN** pressing Undo once restores the text from before the edit session, not an intermediate prefix

#### Scenario: No-op edit not recorded
- **WHEN** the user applies the same color the node already has
- **THEN** no undo entry is added and the dirty state is unchanged

### Requirement: Undo during text editing
While an in-place text editor is active, `Primary+Z` and `Primary+Shift+Z` SHALL operate on the text editor's own text history and MUST NOT trigger document-level undo or redo. Document-level undo/redo SHALL only apply when no text editor or modal dialog is active.

#### Scenario: Undo inside editor does not undo node creation
- **WHEN** a new child is being edited and the user types text then presses Primary+Z inside the text field
- **THEN** the typed text is undone within the field while the new node and edit session remain active

#### Scenario: Undo after committing edits document
- **WHEN** no editor is active and the user presses Primary+Z
- **THEN** the document-level Undo command executes
