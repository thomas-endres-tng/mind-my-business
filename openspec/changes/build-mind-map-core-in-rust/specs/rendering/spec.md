## ADDED Requirements

### Requirement: Infinite canvas rendering
The system SHALL render the mind map on a custom-painted infinite canvas filling the editing area, using a single light theme with canvas background `#FAFAF8` (or an equivalent light neutral), without requiring visible scrollbars. Nodes and edges SHALL be drawn at their world-space layout positions transformed by the current viewport center and zoom.

#### Scenario: Empty state shows root
- **WHEN** a new map is displayed
- **THEN** the canvas fills the window and the single root node is visible, centered, and selectable at 100% zoom

#### Scenario: Content outside viewport is culled
- **WHEN** the map bounds extend far beyond the visible viewport
- **THEN** the renderer skips drawing nodes and edges whose screen-space rectangles do not intersect the viewport (plus a small margin), while panning reveals them correctly

### Requirement: Node painting
The system SHALL paint every visible node as a rounded rectangle with corner radius 6 logical pixels, border width 1.5, and layout-computed size. Default fill SHALL be white with a light neutral border; when a background color is set, the fill SHALL be that color (with alpha composited); text SHALL use the node's text color when set or a dark default text color otherwise. Text SHALL be rendered with the body font at 14 logical pixels, wrapped according to layout, and vertically centered within the node padding.

#### Scenario: Default node appearance
- **WHEN** a node has no colors set
- **THEN** it is drawn with default white fill, neutral border, and dark default text that meets at least 4.5:1 contrast against white

#### Scenario: Background color fills node
- **WHEN** a node has background color `#FFD54F`
- **THEN** the node's rounded rectangle is filled with `#FFD54F` and its text is still painted using the node's text color or default

#### Scenario: Text color changes only glyphs
- **WHEN** a node has text color `#D32F2F` and no background color
- **THEN** its text glyphs are painted `#D32F2F` while the node fill and border remain default

#### Scenario: Semi-transparent colors composite
- **WHEN** a loaded node has background or text color with alpha less than 255
- **THEN** the color is alpha-composited over what lies beneath it (canvas for fill, node fill/canvas for text) rather than drawn opaque

### Requirement: Edge painting
The system SHALL draw an edge from each visible non-root node to its visible parent as a smooth cubic Bezier curve connecting the midpoint of the parent's facing edge to the midpoint of the child's facing edge, with horizontal control tangents. Edge stroke width SHALL be 1.5 logical pixels scaled by zoom. Edge color SHALL be the child node's incoming-edge color when set, otherwise default gray `#808080`; alpha SHALL be honored. No edge SHALL be drawn to hidden descendants of folded nodes or from the root.

#### Scenario: Edge connects parent and child midpoints
- **WHEN** a visible right-side child is painted
- **THEN** its edge starts at the vertical midpoint of the parent's right edge and ends at the vertical midpoint of the child's left edge

#### Scenario: Edge color applied to incoming edge
- **WHEN** a non-root node has edge color `#1565C0`
- **THEN** the edge between its parent and itself is painted `#1565C0`, and edges to other children keep their own colors or the default gray

#### Scenario: Folded children have no edges
- **WHEN** a node is folded
- **THEN** no edges are painted between it and its hidden children

### Requirement: Fold indicators
The system SHALL draw a fold indicator adjacent to the outward edge of every visible node that has children: white circular background with gray border and a `+` glyph when folded or a `−` glyph when expanded. The indicator SHALL have a clickable hit area of at least 16×16 logical pixels, SHALL visually highlight on hover, and SHALL be drawn for root nodes as well (on the right side).

#### Scenario: Folded node shows plus indicator
- **WHEN** a node with children is folded
- **THEN** a circular `+` indicator appears next to it and clicking it unfolds the node

#### Scenario: Expanded node shows minus indicator
- **WHEN** a node with children is expanded
- **THEN** a circular `−` indicator appears next to it and clicking it folds the node

#### Scenario: Leaf has no indicator
- **WHEN** a node has no children
- **THEN** no fold indicator is drawn for it

#### Scenario: Indicator click area is forgiving
- **WHEN** the user clicks within 8 logical pixels of the center of the fold indicator, even outside the visible circle
- **THEN** the node's fold state is toggled

### Requirement: Selection highlight
The system SHALL clearly mark the selected node with a two-layer highlight: a light outer halo and a 2-logical-pixel blue `#2563EB` outline around the node rectangle, visible against any node background color. The selected node SHALL be painted above other nodes. Selection SHALL scale with zoom so the outline stays proportionally visible at all zoom levels.

#### Scenario: Selected node is visible on dark background
- **WHEN** a node with a black background color is selected
- **THEN** the white halo plus blue outline remain clearly distinguishable around its perimeter

#### Scenario: Selection painted above neighbors
- **WHEN** the selected node's highlight overlaps another node's border at high zoom
- **THEN** the selected node and its highlight are drawn on top

### Requirement: In-place text editor rendering
While editing a node, the system SHALL render an in-place text editor covering the node's area with a visible caret, matching font size and scaling, selection highlight for selected text, and IME candidate window positioned at the caret. The node SHALL grow and reflow live as text is typed, and the editor SHALL show the same wrapped text as the layout.

#### Scenario: Caret visible while editing
- **WHEN** the user enters edit mode on a node at 100% zoom
- **THEN** a blinking or steady caret is visible at the insertion point inside the node area

#### Scenario: Editor scales with zoom
- **WHEN** the user edits a node at 200% zoom
- **THEN** the editor text and caret are rendered at the scaled size matching the node, including on a high-DPI display

### Requirement: Viewport-consistent hit testing
The system SHALL use the same world-to-screen transform and node rectangles for painting, mouse hit-testing, fold-indicator hit-testing, and in-place editor placement, so that clicks and visual elements always align at every zoom level and DPI scale factor.

#### Scenario: Click selects the visibly clicked node
- **WHEN** the user clicks inside a node's rendered rectangle at any zoom between 10% and 800% and any OS scale factor
- **THEN** that node becomes selected

#### Scenario: Hit test matches high-DPI rendering
- **WHEN** the OS display scale factor is 1.5 or 2.0
- **THEN** clicks at the visual center of a node and its fold indicator hit the expected targets

### Requirement: High-DPI and crisp rendering
The system SHALL respect the operating system's display scale factor and scale changes (including moving the window between monitors with different DPI), rendering text and vector shapes crisply. Layout SHALL remain in logical pixels independent of OS scale; only painting and input coordinate conversion apply the scale factor.

#### Scenario: DPI change keeps layout intact
- **WHEN** the window moves from a 1x display to a 2x display
- **THEN** nodes remain at the same world layout positions relative to each other, the rendered content appears at the same logical size, and hit-testing remains correct

### Requirement: Rendering performance
The system SHALL render without continuous repainting when the document and viewport are idle. On the reference machine, panning/zooming a map with up to 2,000 visible nodes SHOULD sustain at least 30 frames per second, and a 50,000-node map with a small viewport SHOULD only paint nodes intersecting the viewport.

#### Scenario: Idle application does not burn CPU
- **WHEN** no input, autosave, or animation is occurring
- **THEN** the application does not continuously redraw frames at full rate

#### Scenario: Large map pans smoothly
- **WHEN** a 10,000-node map is opened and the user pans at a zoom level showing about 1,000 nodes
- **THEN** rendering remains interactive and culled off-screen nodes are not painted

### Requirement: Text rendering and Unicode fallback
The system SHALL render node text using an embedded default font with fallback to available operating-system fonts for scripts not covered by the embedded font, so that common non-Latin text (for example CJK, Cyrillic, Greek, Arabic, Devanagari) and emoji are displayed when suitable system fonts exist. If no glyph is available, the renderer SHALL draw a replacement glyph and MUST NOT alter or drop the underlying text.

#### Scenario: Non-Latin text displays or degrades safely
- **WHEN** a node contains Japanese text and the OS provides a CJK font
- **THEN** the characters are displayed using the fallback font and remain unchanged in the document

#### Scenario: Missing glyph does not corrupt data
- **WHEN** a node contains a character with no available font glyph
- **THEN** a replacement box is rendered while the stored text and saved `.mm` value remain the exact original character
