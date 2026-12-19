## ADDED Requirements

### Requirement: Initial selection
On opening a map or creating a new map, the system SHALL select the root node. Selection SHALL always be a single visible node; if the selected node would become hidden by a fold operation, the nearest visible ancestor SHALL become selected instead.

#### Scenario: Open selects root
- **WHEN** a valid map is opened
- **THEN** its root node is selected and visible

#### Scenario: Folding an ancestor moves hidden selection
- **WHEN** a descendant is selected and the user folds an ancestor of that descendant via Fold All or another fold command
- **THEN** the nearest visible ancestor of the previously selected node becomes selected

#### Scenario: Folding the selected node keeps selection
- **WHEN** the selected node itself is folded
- **THEN** it remains visible and remains selected

### Requirement: Mouse selection and opening
The system SHALL select a node on single left-click, select and enter edit mode on double-click, toggle fold on fold-indicator click, and open a context menu on right-click while selecting the clicked node. Clicking empty canvas SHALL leave selection unchanged; dragging on empty canvas SHALL pan the viewport. Dragging from a node SHALL NOT move the node (drag-and-drop node moving is out of scope).

#### Scenario: Single click selects
- **WHEN** the user left-clicks a non-selected visible node
- **THEN** that node becomes selected without entering edit mode or dirtying the document

#### Scenario: Double-click edits
- **WHEN** the user double-clicks a node
- **THEN** the node is selected and enters text edit mode with the caret at the click position

#### Scenario: Right-click opens context menu on clicked node
- **WHEN** the user right-clicks a node
- **THEN** that node becomes selected and the node context menu opens for it

#### Scenario: Empty-canvas click keeps selection
- **WHEN** the user clicks on empty canvas without dragging
- **THEN** the previously selected node remains selected

### Requirement: Arrow key directional navigation
When the canvas has keyboard focus and no text editor, modal dialog, or open menu is consuming input, arrow keys SHALL navigate as follows:

- **Left/Right (tree-aware, at most one indentation level per press):** Every Left/Right press MUST change tree depth by at most 1. For a non-root node, the horizontal arrow pointing outward toward its children side (`Right` for a right-side node, `Left` for a left-side node) SHALL unfold the node if folded (selection stays), or select one direct visible child if expanded: the most recently visited visible child of that node if remembered, otherwise its first visible child. The opposite horizontal arrow SHALL select its direct parent. For the root, `Right`/`Left` SHALL select a direct child on that side (the most recently visited visible direct child on that side if remembered, otherwise the first visible child on that side); when the root is folded with children, either horizontal arrow SHALL unfold it while keeping selection on the root. Left/Right MUST NEVER skip or jump more than one indentation level (including when restoring remembered positions across the root or following remembered children).
- **Up/Down (same indentation level first; level change only at boundaries):**
  1. **Stay on the current indentation level:** Let the current indentation level be the current node's tree depth together with its side of the root (root children on left/right sides form separate groups; the root itself is depth 0). Up SHALL select the visible node at exactly the same depth and root side whose center is strictly above the current center by more than 0.5 logical pixels and is nearest in vertical distance (ties: smaller horizontal offset, then reading order, then node ID). Down SHALL do the same for nodes strictly below. This applies across branches: Up/Down MUST NEVER change indentation level while a same-level candidate exists in that direction, even if a node at another depth (such as the parent branch root or one of the current node's own children) is geometrically closer.
  2. **Level change only at top/bottom boundary:** If and only if no visible node at the current indentation level lies strictly in that direction (the current node is at the top of its level for Up, or the bottom of its level for Down), Up/Down MAY move to a different indentation level. It SHALL prefer the closest visible node strictly above/below at a different depth on the same side, excluding the current node's ancestors; if none exists, it MAY fall back to the closest visible ancestor/root node strictly in that direction. For the root (depth 0), all visible nodes at other depths are eligible. If none lies strictly in that direction, selection stays unchanged.
  - Vertical moves MUST always strictly decrease (Up) or increase (Down) screen-space center Y. Hidden descendants of folded nodes MUST NOT be candidates.
- Vertical navigation MUST always move strictly upward (`Up`: smaller screen-space center Y) or strictly downward (`Down`: larger screen-space center Y). Hidden descendants of folded nodes MUST NOT be candidates.

#### Scenario: Right enters first child and Left returns to parent
- **WHEN** a right-side node has visible children and Right is pressed, then Left is pressed
- **THEN** selection moves to its first child and then back to its parent

#### Scenario: Left-side branch mirrors horizontal navigation
- **WHEN** a left-side node has visible children and Left is pressed, then Right is pressed
- **THEN** selection moves to its first child and then back to its parent

#### Scenario: Root left and right enter the corresponding side
- **WHEN** the root is selected with children on both sides and Right or Left is pressed
- **THEN** selection moves to the first visible root child on the requested side, or stays on the root if that side has no visible children

#### Scenario: Down chooses the closest node in the next branch
- **WHEN** two branches are stacked vertically on the same side, each with children, and the last child of the upper branch is selected and Down is pressed
- **THEN** selection moves to the child of the lower branch that is closest in distance (typically the vertically aligned child), NOT automatically to the lower branch's root node

#### Scenario: Up mirrors closest-node selection
- **WHEN** the closest eligible node above the current node is a child of the previous branch
- **THEN** Up selects that closest child rather than the previous branch's root

#### Scenario: Vertical navigation never selects the parent/ancestor branch
- **WHEN** a node has a sibling branch underneath (or above) it and pressing Down (or Up) would otherwise find its own parent, grandparent, or root geometrically closer
- **THEN** those ancestor nodes are ignored and selection moves to the closest non-ancestor node in the branch underneath (or above), never back into the parent branch

#### Scenario: Next branch wins over own children and parent
- **WHEN** branch A (depth 1, with children) is selected and a sibling branch B (depth 1) exists below it, and Down is pressed
- **THEN** selection moves to branch B at depth 1, NOT into A's depth-2 children and NOT to the root/parent; symmetrically Up from B moves to A at depth 1 rather than into B's children or the root

#### Scenario: Up/Down never changes indentation level while same-level nodes exist
- **WHEN** two stacked branches A and B each have depth-2 children A1, A2 and B1, B2, and A2 is selected and Down is pressed
- **THEN** selection moves to B1 at depth 2 (not to branch root B at depth 1); another Down moves to B2 at depth 2; at B2 (bottom of depth 2) Down may change level only if a different-level node exists below

#### Scenario: Level change only at top or bottom boundary
- **WHEN** the selected node is at depth 1 with a depth-1 sibling below it and Down is pressed
- **THEN** selection moves to that depth-1 sibling without descending; only from the bottommost depth-1 node may Down descend into a closer different-level node (e.g., a child), and symmetrically only the topmost node of a level may move to a different level on Up

#### Scenario: Left/Right never skips indentation levels
- **WHEN** the user crosses from a deep left chain (depth 3 → 2 → 1) to the root and then presses Left repeatedly
- **THEN** each Left press changes depth by at most 1: root → depth-1 branch → remembered depth-2 child → remembered depth-3 child, ending at the same deep node without ever jumping more than one level in a single press

#### Scenario: Up always decreases screen Y
- **WHEN** Up or Down changes selection at any zoom level
- **THEN** Up strictly decreases and Down strictly increases the selected node's screen-space center Y; when no candidate lies strictly in that direction selection stays unchanged

#### Scenario: Hidden nodes are ignored
- **WHEN** the geometrically closest node in a direction is hidden under a folded ancestor
- **THEN** it is skipped and the next closest visible node is chosen, or selection stays unchanged if none exists

### Requirement: Bounded navigation position memory with separate left/right histories
The system SHALL remember the last 50 successful arrow-navigation movements (from-node, to-node, direction). When the user presses the arrow opposite to the most recent remembered movement and the current selection is still the remembered destination (and the remembered origin is still visible), the system SHALL move back to the remembered origin instead of computing a fresh target. Repeating opposite presses SHALL continue unwinding remembered movements (for example `Left, Left, Right, Right` returns to the exact starting node, even when it was not the first child).

In addition, the system SHALL maintain **separate bounded histories for the left and right sides of the root** (up to 50 remembered positions each). Every successful navigation move SHALL record the origin and destination nodes on their respective side of the root. When the root node is selected and `Left` or `Right` is pressed to enter a side, the system SHALL return to the most recent visible remembered **direct child of the root** on that side if one exists, otherwise to the first visible child on that side; deeper remembered children are then followed one indentation level at a time on subsequent outward presses (preferred visible child). Consequently, going from a direct left-side child to the root, then to the right side (including optional navigation within the right side), then back to the root and to the left again SHALL return to the same left-side child as before; the symmetric flow works for the right side, and deeper nodes are restored step by step without skipping indentation levels. Memory (both the movement stack and the two side histories) SHALL be bounded to 50 entries per structure; older entries are forgotten and normal navigation resumes. Non-navigation selection changes (mouse click, node creation/deletion, undo/redo, fold hiding selection, text creation) SHALL clear the navigation memory.

#### Scenario: Left-left-right-right round-trip
- **WHEN** a non-first child `A2` is selected and Left, Left, Right, Right are pressed in sequence (moving to parent, grandparent, then back)
- **THEN** selection ends on `A2`, not on its first sibling `A1`

#### Scenario: Opposite vertical movement returns to the previous node
- **WHEN** Down moves from node X to a node in the next branch below and Up is then pressed
- **THEN** selection returns to X using remembered position rather than recomputing a potentially different closest node

#### Scenario: Memory is limited to 50 movements
- **WHEN** more than 50 arrow movements occur without reversal and the user then reverses direction repeatedly
- **THEN** at most the last 50 movements are replayed; after unwinding them, the next arrow press performs normal navigation and the oldest movement is not recalled

#### Scenario: Crossing the main node preserves side-specific position
- **WHEN** the user starts at a non-first direct left-side child, jumps to the parent/root, crosses to the right side and navigates around there (including moves that break simple backtracking), returns to the root with Left, and presses Left again
- **THEN** selection lands on the exact left-side child they were at before crossing the root (not the first left child); the symmetric flow from right to left and back restores the exact right-side child; for deeper remembered nodes, subsequent outward presses follow the remembered child path one indentation level per press

#### Scenario: Separate side histories are bounded
- **WHEN** more than 50 navigation positions are recorded on a side
- **THEN** that side's history keeps only the 50 most recent positions, independently of the other side's history

#### Scenario: Non-navigation selection clears memory
- **WHEN** the user clicks a different node (or the selection changes due to edit/undo/fold) between arrow movements
- **THEN** subsequent arrows compute normal targets rather than returning along the previous arrow path

#### Scenario: Invalid remembered nodes are skipped
- **WHEN** a remembered origin node no longer exists or is hidden
- **THEN** the stale memory is discarded and normal navigation proceeds safely

### Requirement: Fold-aware outward arrow behavior
When the selected node is folded and has children and the user presses the arrow key pointing outward toward its children's side (`Right` for a right-side node; `Left` for a left-side node; either Left or Right for the root), the system SHALL unfold the node and keep selection on it instead of moving selection. Pressing the outward key again SHALL move to the first visible child. Hidden descendants MUST NOT be navigation candidates.

#### Scenario: Right expands folded right-side node
- **WHEN** a folded right-side node with children is selected and Right is pressed
- **THEN** the node unfolds, selection stays on it, and no other node is selected

#### Scenario: Second Right enters child
- **WHEN** the node was just unfolded by Right and Right is pressed again
- **THEN** selection moves to the first visible child

#### Scenario: Hidden nodes skipped as candidates
- **WHEN** a subtree is hidden under a folded ancestor
- **THEN** arrow navigation never selects any hidden node

### Requirement: Escape selects root
When the canvas is focused and not editing, pressing `Escape` SHALL select the root node. If the root is already selected, `Escape` SHALL leave selection unchanged.

#### Scenario: Jump to root
- **WHEN** a deep descendant is selected and Escape is pressed
- **THEN** the root becomes selected and the viewport scrolls if necessary to make it visible

### Requirement: Keyboard shortcuts focus gating
Canvas shortcuts (arrow navigation, Space, Shift+Space, Tab, Enter, Shift+Enter, Delete/Backspace, F2, Escape, zoom shortcuts) SHALL only act on the canvas when no text editor, modal dialog, or open menu is consuming input. In edit mode, text-editing keys MUST NOT trigger tree navigation or node creation, except for the defined commit/cancel keys (`Enter` commit, `Shift+Enter` newline, `Esc` cancel, `Tab` commit).

#### Scenario: Arrow keys move caret while editing
- **WHEN** a text editor is active and the user presses Left or Right
- **THEN** the caret moves inside the text field and selection does not change to another node

#### Scenario: Space types while editing
- **WHEN** a text editor is active and the user presses Space
- **THEN** a space character is inserted into the node text and the fold state is not toggled

#### Scenario: Dialog consumes shortcuts
- **WHEN** a modal dialog such as the color picker is open and the user presses Delete or Escape
- **THEN** the keys affect the dialog only (Escape cancels the dialog) and do not delete a node or change selection

### Requirement: Auto-reveal selected node
After keyboard navigation or any selection change that could place the selected node outside the viewport, the system SHALL minimally pan the viewport (without changing zoom) so that the selected node's rectangle becomes fully visible with a 32-logical-pixel margin, unless the node is larger than the viewport in which case its top-left is aligned with the viewport margin.

#### Scenario: Navigating off-screen reveals node
- **WHEN** the user presses an arrow key to select a node currently outside the viewport
- **THEN** the viewport pans just enough to bring the node fully into view with the margin, leaving zoom unchanged

#### Scenario: Already visible selection does not jump
- **WHEN** the newly selected node is already fully visible with margin
- **THEN** the viewport does not move

#### Scenario: Large node reveal
- **WHEN** the selected node is wider or taller than the viewport
- **THEN** its top-left corner (with margin) is brought into view at the current zoom

### Requirement: Selection after editing commands
The system SHALL select the newly created node and enter edit mode after Add Child/Add Sibling; keep selection on the edited node after committing an edit; select the parent after deleting a node; keep selection on the moved node after reorder/promote/demote; keep selection on the toggled node after fold/unfold; and restore selection on undo/redo as specified in `undo-redo`.

#### Scenario: Creation selects and edits new node
- **WHEN** Add Child completes creating a node
- **THEN** that new node is selected and in edit mode, and the viewport reveals it if needed

#### Scenario: Deletion selects parent
- **WHEN** a node is deleted with Delete
- **THEN** its parent becomes selected and is revealed

#### Scenario: Move keeps moved node selected
- **WHEN** a node is moved up or demoted
- **THEN** the moved node remains selected and is revealed in its new position

### Requirement: Keyboard scrolling and navigation accessibility
In addition to arrow selection, the canvas SHALL support mouse-wheel vertical panning, `Shift`+wheel horizontal panning, and trackpad two-finger scrolling at all times when no modal dialog intercepts them. All selection and fold actions SHALL have keyboard equivalents so the whole map tree can be traversed without a mouse.

#### Scenario: Wheel pans prior to selection movement
- **WHEN** the user scrolls the mouse wheel over the canvas
- **THEN** the viewport pans vertically and selection does not change

#### Scenario: Shift+wheel pans horizontally
- **WHEN** the user holds Shift and scrolls the mouse wheel
- **THEN** the viewport pans horizontally and selection does not change
