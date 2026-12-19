## ADDED Requirements

### Requirement: Automatic tree layout
The system SHALL compute a deterministic world-space layout for all visible nodes after every layout-affecting change (text edit or commit, node creation/deletion, structural move, fold/unfold, fold all/unfold all, or font/metrics change). Layout SHALL NOT depend on zoom, pan, window size, or randomization.

#### Scenario: Adding a node relayouts automatically
- **WHEN** a child node is added to the selected node
- **THEN** all visible nodes are repositioned by the layout engine before the next frame is rendered, with the new child placed relative to its parent

#### Scenario: Zoom does not change layout
- **WHEN** the user zooms from 100% to 300%
- **THEN** every node's world-space position and size remain identical; only the view transform changes

#### Scenario: Same input yields same layout
- **WHEN** the same document, fold states, and text measurements are laid out twice
- **THEN** every node's rectangle is exactly identical in both results

### Requirement: Node measurement and text wrapping
The system SHALL size each visible node from its measured wrapped text plus fixed padding: horizontal padding 12 logical pixels per side, vertical padding 8 per side, border width 1.5, minimum width 24, minimum height 28, corner radius 6, base font size 14 logical pixels, and maximum text width 320 logical pixels. Newlines SHALL start new lines, wrapping SHALL occur at word boundaries where possible and at character boundaries for words longer than the maximum width, and empty text SHALL produce the minimum-size node.

#### Scenario: Short text uses natural width
- **WHEN** a node contains `Hi`
- **THEN** its width is the measured width of `Hi` plus 24 logical pixels (or minimum 24 if smaller) and its height is the measured text height plus 16 logical pixels (minimum 28)

#### Scenario: Long text wraps instead of growing infinitely
- **WHEN** a node contains a paragraph wider than 320 logical pixels at 14px
- **THEN** its text is wrapped into multiple lines no wider than 320 logical pixels, its measured height increases accordingly, and the full text remains stored unchanged

#### Scenario: Explicit newlines are respected
- **WHEN** a node's text contains `"A\nB"`
- **THEN** it is measured as two lines and rendered on two lines

#### Scenario: Empty text has minimum size
- **WHEN** a node has empty text
- **THEN** it is laid out with width 24 and height 28 logical pixels so it remains visible and clickable

#### Scenario: Unbreakable long word breaks
- **WHEN** a node contains a single word of 200 characters with no spaces
- **THEN** the word wraps at character boundaries so that line width does not exceed 320 logical pixels

### Requirement: Horizontal spacing and parent-child placement
The system SHALL place children of a node extending outward from the node's side with a horizontal gap of 48 logical pixels between the parent's outer edge and the child's facing edge, and a vertical gap of 16 logical pixels between consecutive sibling subtree blocks. Each parent's child subtrees SHALL be stacked in child order and the stack centered vertically on the parent's center.

#### Scenario: Right-side child placement
- **WHEN** a parent with rectangle `[x, y, w, h]` on the right side has a child of width `cw`
- **THEN** the child's left edge is at `parent.x + parent.width + 48` and the child's vertical center is the center of its subtree block

#### Scenario: Left-side mirror placement
- **WHEN** a parent on the left side has a child of width `cw`
- **THEN** the child's right edge is at `parent.x - 48`

#### Scenario: Sibling subtrees separated by vertical gap
- **WHEN** two sibling subtrees are stacked on the same side
- **THEN** the second subtree's bounding box begins exactly 16 logical pixels below the first subtree's bounding box

#### Scenario: Children stack centered on parent
- **WHEN** a node has children with subtree heights 100 and 60
- **THEN** the combined stack height is `100 + 16 + 60 = 176` and the stack spans from `parent.center_y - 88` to `parent.center_y + 88`

### Requirement: Two-sided root layout and side balancing
The system SHALL split the root's visible children into left and right groups: children with explicit `Left` or `Right` side go to that side; children with `Inherit` side SHALL be assigned greedily in child order to the side whose accumulated subtree height is smaller, with ties assigned to `Right`. Each side SHALL be laid out as its own vertical stack centered on the root's vertical center, with the root itself centered at world origin `(0, 0)`.

#### Scenario: Explicit sides honored
- **WHEN** the root has children A (explicit `Left`) and B (explicit `Right`)
- **THEN** A is placed to the left of the root and B to the right, with the root center at `(0, 0)`

#### Scenario: Inherited root children balance by height
- **WHEN** the root has three `Inherit` children of equal subtree height 100
- **THEN** the first goes to the right (tie), the second to the left (left now smaller), and the third to either side whose accumulated height is smaller, producing a deterministic balanced arrangement

#### Scenario: Root has no children
- **WHEN** the document contains only the root
- **THEN** the layout bounds equal the root's rectangle centered at `(0, 0)`

### Requirement: Folded subtrees excluded from layout
The system SHALL exclude all descendants of folded nodes from layout, bounds, edge painting, and hit-testing. A folded node SHALL be treated as a leaf for height calculation while its hidden children remain unmodified in the document.

#### Scenario: Folding shrinks layout
- **WHEN** a node with a large visible subtree is folded
- **THEN** the layout result contains rectangles only for the folded node and other visible nodes, the folded node's subtree height equals its own height, and the map bounds shrink accordingly

#### Scenario: Unfolding restores layout
- **WHEN** the folded node is unfolded again
- **THEN** the original positions and bounds of its descendants are reproduced exactly

#### Scenario: Hidden nodes are not hit-testable
- **WHEN** a node is hidden under a folded ancestor
- **THEN** clicking at the screen location where it would have been placed does not select it

### Requirement: Non-overlapping layout
The system SHALL produce a layout in which no two visible node rectangles overlap and no two sibling subtree bounding boxes on the same side overlap. Every child's rectangle SHALL lie entirely on its parent's outward side without crossing the parent.

#### Scenario: No sibling subtree overlap
- **WHEN** a parent has multiple visible children with arbitrary descendant trees
- **THEN** for every pair of consecutive child subtrees on the same side, the lower subtree's bounding-box top is at or below the upper subtree's bottom plus the vertical gap, and no node rectangles intersect

#### Scenario: Left and right sides do not collide
- **WHEN** the root has visible subtrees on both sides
- **THEN** every left-side node lies entirely left of the root and every right-side node lies entirely to the right of the root, with at least the 48-pixel gap to the root's respective edge

### Requirement: Layout bounds
The system SHALL compute the union bounding box of all visible node rectangles plus the 48/16 gaps implicitly represented by positions; this bounds rectangle SHALL be used for fit-to-window and for the initial centered view.

#### Scenario: Bounds include all visible nodes
- **WHEN** a map with nodes extending far left and far right is laid out
- **THEN** the layout bounds contain every visible node rectangle, and fit-to-window fits the entire bounds in the viewport with padding

### Requirement: Layout performance and depth safety
The system SHALL compute layout in linear time relative to the number of visible nodes and without unbounded recursion, supporting trees up to the configured depth limit of 10,000 without stack overflow. On the reference machine, layout of 10,000 visible nodes SHOULD complete within 50 milliseconds.

#### Scenario: Deep tree does not overflow stack
- **WHEN** a chain of 5,000 visible nodes is laid out
- **THEN** layout completes without stack overflow and places each node as the single child of its parent

#### Scenario: Large tree remains responsive
- **WHEN** a synthetic map with 10,000 visible nodes is loaded and edited
- **THEN** layout completes within the performance target and the UI remains interactive

### Requirement: Layout ignores unsupported layout attributes
The system SHALL always use the classic two-sided horizontal layout regardless of any other layout-related attributes stored in the file, while preserving those attributes unchanged when saving.

#### Scenario: Unsupported layout attributes preserved
- **WHEN** a map contains an unsupported layout attribute on a node
- **THEN** the node is laid out with the standard two-sided horizontal algorithm and the attribute is still written back unchanged on save
