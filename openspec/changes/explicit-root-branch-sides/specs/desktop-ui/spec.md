## MODIFIED Requirements

### Requirement: Node context menu
The system SHALL provide a right-click context menu on nodes containing Add Child (`Tab`), Add Sibling After (`Enter`), Add Sibling Before (`Shift+Enter`), Edit Text, Delete Node (disabled on root), Move Up, Move Down, Promote, Demote (disabled where inapplicable), a separator, Node Text Color…, Node Background Color…, Edge Color… (disabled on root), Reset Colors, a separator, and Toggle Folded (disabled on leaves). When the root is right-clicked, the sibling items SHALL be replaced by `Add Branch Right` (`Enter`) and `Add Branch Left` (no shortcut), listed after `Add Child` (`Tab`). Choosing a command operates on the node that was right-clicked. Choosing `Add Branch Right` on the root SHALL add a new side-less branch on the right, exactly like Enter, Tab and Add Child on the root, so no `POSITION` is written. Choosing `Add Branch Left` SHALL create a root branch with an explicit left side (`POSITION="top_or_left"`).

#### Scenario: Right-click menu targets clicked node
- **WHEN** the user right-clicks an unselected node and chooses Add Child
- **THEN** that node becomes selected and receives the new child, not the previously selected node

#### Scenario: Leaf context menu fold disabled
- **WHEN** the user right-clicks a node with no children
- **THEN** Toggle Folded appears disabled in the context menu

#### Scenario: Root context menu offers branches on both sides
- **WHEN** the user right-clicks the root
- **THEN** the context menu shows `Add Child` (`Tab`), `Add Branch Right` (`Enter`) and `Add Branch Left` (no shortcut) in place of the sibling items; `Add Branch Right` queues the same action as Enter/Tab/Shift+Enter on the root and adds a side-less last root branch on the right (no `POSITION`), `Add Branch Left` adds a last root branch with explicit left side, and both open the new branch for editing

#### Scenario: Add Branch Right writes no POSITION
- **WHEN** the user right-clicks the root and chooses `Add Branch Right`
- **THEN** the new branch has no explicit side and no `POSITION` attribute is written on save, matching Enter, Shift+Enter and Tab on the root
