## MODIFIED Requirements

### Requirement: Per-node side placement
The system SHALL store a side for each node with the values `Inherit`, `Left`, or `Right`; for children of the root, `Left` and `Right` SHALL be honored by layout, and `Inherit` root children SHALL be placed on the right side; for non-root nodes the side SHALL be preserved but ignored by layout.

#### Scenario: Loaded root child side is honored
- **WHEN** a loaded map has two root children, one with `POSITION="top_or_left"` or legacy `"left"` and one with `POSITION="bottom_or_right"` or legacy `"right"`
- **THEN** the first child is laid out on the left side of the root and the second on the right side

#### Scenario: Side-less root child is placed on the right
- **WHEN** a loaded map has a root child with no `POSITION` attribute
- **THEN** its side is `Inherit` and layout places it on the right side of the root

#### Scenario: New child inherits placement
- **WHEN** a new child is added to a non-root node that lies on the left side of the root
- **THEN** the new node's side is `Inherit` and layout places it further to the left of its parent
