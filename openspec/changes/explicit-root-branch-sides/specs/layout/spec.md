## MODIFIED Requirements

### Requirement: Two-sided root layout and side balancing
The system SHALL split the root's visible children into left and right groups: children with explicit `Left` side go to the left group; children with explicit `Right` side and children with `Inherit` side SHALL go to the right group. Each side SHALL be laid out as its own vertical stack centered on the root's vertical center, with the root itself centered at world origin `(0, 0)`. The layout SHALL NOT balance or redistribute root children by subtree height, and SHALL NOT move a root child to the other side because another branch was added, folded, resized or deleted.

#### Scenario: Explicit sides honored
- **WHEN** the root has children A (explicit `Left`) and B (explicit `Right`)
- **THEN** A is placed to the left of the root and B to the right, with the root center at `(0, 0)`

#### Scenario: Side-less root children are placed on the right
- **WHEN** the root has three `Inherit` children of different subtree heights
- **THEN** all three are placed on the right of the root in child order, and none is placed on the left

#### Scenario: Side-less mirror of Freeplane root layout
- **WHEN** the root has children A (explicit `Left`), B (`Inherit`), and C (explicit `Right`)
- **THEN** A is placed on the left and B and C are placed on the right in child order

#### Scenario: Root has no children
- **WHEN** the document contains only the root
- **THEN** the layout bounds equal the root's rectangle centered at `(0, 0)`
