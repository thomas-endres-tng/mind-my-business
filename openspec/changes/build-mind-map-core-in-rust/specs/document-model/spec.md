## ADDED Requirements

### Requirement: Single-root ordered tree
The system SHALL model each mind map as a tree containing exactly one root node, where every other node has exactly one parent and an ordered list of children, and the order of children SHALL be preserved across edits, undo, and save/load cycles.

#### Scenario: New map has exactly one root
- **WHEN** a new mind map is created
- **THEN** the document contains exactly one root node with no parent and no children, and that root is selected

#### Scenario: Child order is preserved
- **WHEN** a node has children `[A, B, C]` and the document is saved and loaded again
- **THEN** iterating the node's children yields exactly `[A, B, C]` in that order

#### Scenario: Tree invariants are enforced
- **WHEN** any edit command is applied to the document
- **THEN** every node remains reachable from the root exactly once and no cycle or second parent can be created

### Requirement: Node text content
The system SHALL store each node's text as an arbitrary UTF-8 string, allowing empty strings, leading and trailing spaces, newlines, tabs, and any Unicode scalar value valid in XML 1.0.

#### Scenario: Multiline and Unicode text survives editing
- **WHEN** a node is edited to contain `"Line 1\nLine 2 — 日本語 😀"` and the changes are committed
- **THEN** the node's stored text equals that exact string, including the newline and Unicode characters

#### Scenario: Empty text is valid
- **WHEN** the user commits an empty string as node text
- **THEN** the node remains in the document with empty text and renders with the minimum node size

#### Scenario: Text is never silently trimmed
- **WHEN** a node's text has leading or trailing spaces
- **THEN** those spaces remain part of the stored text after load, edit without touching spaces, and save

### Requirement: Stable node identifiers
The system SHALL give every node a non-empty identifier that is unique within its map, SHALL preserve identifiers loaded from a file whenever they are valid and not duplicated, and SHALL generate new identifiers of the form `ID_<positive-decimal-integer>` that do not collide with any existing or previously generated identifier in the document's editing session.

#### Scenario: Existing identifiers are kept
- **WHEN** a map containing nodes with IDs `ID_101`, `ID_202`, and `CUSTOM_ABC` is loaded and then saved without structural changes
- **THEN** the saved file assigns `ID_101`, `ID_202`, and `CUSTOM_ABC` to the same nodes

#### Scenario: New identifiers never collide
- **WHEN** a node is created in a map that already contains `ID_1` through `ID_1000`
- **THEN** the new node receives an `ID_` identifier distinct from every ID already present and from IDs previously generated in the session, and the identifier remains stable across further saves and edits

#### Scenario: Missing or duplicate IDs are repaired on load
- **WHEN** the file contains a node without an `ID` attribute and two nodes sharing the ID `ID_7`
- **THEN** loading assigns fresh unique IDs to the node lacking an ID and to the later duplicate, keeps `ID_7` on the first occurrence, and reports a non-fatal warning

### Requirement: Per-node side placement
The system SHALL store a side for each node with the values `Inherit`, `Left`, or `Right`; for children of the root, `Left` and `Right` SHALL be honored by layout, and `Inherit` root children SHALL be placed by automatic balancing; for non-root nodes the side SHALL be preserved but ignored by layout.

#### Scenario: Loaded root child side is honored
- **WHEN** a loaded map has two root children, one with `POSITION="top_or_left"` or legacy `"left"` and one with `POSITION="bottom_or_right"` or legacy `"right"`
- **THEN** the first child is laid out on the left side of the root and the second on the right side

#### Scenario: New child inherits placement
- **WHEN** a new child is added to a non-root node that lies on the left side of the root
- **THEN** the new node's side is `Inherit` and layout places it further to the left of its parent

### Requirement: Fold state
The system SHALL store a folded flag for every node; a node with children and `folded = true` hides all of its descendants from layout, rendering, hit-testing, and navigation without modifying or deleting those descendants.

#### Scenario: Folded node keeps its subtree
- **WHEN** a node with three children is folded
- **THEN** its three children and their descendants remain in the document in their original order and parent relationships, are not visible, and reappear unchanged when the node is unfolded

#### Scenario: Leaf folding has no effect
- **WHEN** a leaf node (no children) is toggled folded
- **THEN** it remains a leaf, no descendants exist, and no visible layout change occurs even if the flag is stored

### Requirement: Node timestamps
The system SHALL store optional creation and last-modification timestamps per node as non-negative Unix epoch milliseconds corresponding to the `.mm` `CREATED` and `MODIFIED` attributes. Nodes created in the app SHALL receive both timestamps from the current clock; editing a node's text or colors SHALL set its `MODIFIED` timestamp to the current clock while preserving `CREATED`. Structural moves, side changes, fold changes, and creation of children SHALL NOT alter the timestamps of nodes whose text and colors were not edited; loading and saving without edits SHALL NOT alter timestamps.

#### Scenario: Created node gets timestamps
- **WHEN** a node is created at time T
- **THEN** its creation and modification timestamps both equal T in epoch milliseconds

#### Scenario: Editing updates only modification time
- **WHEN** a node created at time T1 has its text edited at time T2
- **THEN** its creation timestamp remains T1 and its modification timestamp becomes T2

#### Scenario: Load and save preserve timestamps
- **WHEN** a map with `CREATED` and `MODIFIED` values is loaded and saved without editing those nodes
- **THEN** the same numeric values are written for those nodes

### Requirement: Color properties
The system SHALL store three independent optional color properties per node: text color, background color, and incoming-edge color. Each color SHALL be an RGBA value with 8 bits per channel; unset (`None`) SHALL be distinct from black (`#000000`) and from transparent. Loading MAY produce colors with alpha less than 255; setting a color through the UI SHALL store an opaque color.

#### Scenario: Unset color differs from black
- **WHEN** a node has no text color set and another node has text color `#000000`
- **THEN** the two nodes are distinguished in the model and the unset node renders with the application default text color

#### Scenario: Colors are independent
- **WHEN** the text color of a node is changed while its background and edge colors are set
- **THEN** only the text color changes and the background and edge colors retain their previous values

#### Scenario: Root has no incoming edge
- **WHEN** an edge color is requested for the root node
- **THEN** the edge-color command is unavailable and the root has no incoming-edge color

### Requirement: Unknown content is attached to its owner
The system SHALL retain unsupported attributes and child elements as opaque inert data attached to the map or node that owned them in the loaded file, so that subsequent saves can re-emit them under the same owner unless that owner is deleted or the specific attribute is superseded by an edit.

#### Scenario: Unsupported node child stays with its node
- **WHEN** a map contains a node with an unsupported note element and the node's text is edited and the map is saved
- **THEN** the note element is still present under that same node in the saved file with unchanged content

#### Scenario: Deleting a node removes its unknown content
- **WHEN** a node carrying an unsupported child element is deleted and the map is saved
- **THEN** that child element is no longer present in the saved file

### Requirement: Document validation
The system SHALL validate structural invariants after loading and before accepting any command result: exactly one root, acyclic parent/child links, every node reachable exactly once, unique non-empty IDs, and no child references to non-existent nodes.

#### Scenario: Invalid command result is rejected
- **WHEN** an internal operation would produce a node with two parents or a cycle
- **THEN** the operation fails without changing the document and an error is reported

#### Scenario: Valid loaded document passes validation
- **WHEN** a well-formed `.mm` file containing arbitrary depth within configured limits is loaded
- **THEN** validation succeeds and every node's parent/children links are consistent in both directions
