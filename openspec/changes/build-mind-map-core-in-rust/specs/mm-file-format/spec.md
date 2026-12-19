## ADDED Requirements

### Requirement: Read `.mm` XML
The system SHALL load mind maps stored as `.mm` XML documents whose root element is `<map>` and which contain exactly one root `<node>` element. It SHALL accept common `.mm` documents regardless of the `version` attribute value, including files without an XML declaration and files with comments, CDATA sections, predefined entities, and numeric character references.

#### Scenario: Open a standard `.mm` map
- **WHEN** a user opens a valid `.mm` file whose `<map>` contains one root `<node>` with nested children
- **THEN** the document loads with the root, all descendant nodes, their text, order, IDs, fold flags, sides, colors, and edge colors mapped into the model

#### Scenario: Version attribute does not block loading
- **WHEN** a `.mm` file declares `version="mind-my-business 0.0.1"` or `version="mind-my-business 0.1.0"` or a newer unknown version string
- **THEN** the file loads successfully and the declared version value is preserved for re-emission on save

#### Scenario: Older POSITION spellings are accepted
- **WHEN** root children use `POSITION="left"` / `POSITION="right"` or `POSITION="top_or_left"` / `POSITION="bottom_or_right"` in any letter case
- **THEN** they are mapped to `Left` and `Right` respectively

### Requirement: Encoding support
The system SHALL decode `.mm` files encoded as UTF-8 (with or without UTF-8 BOM) or UTF-16 LE/BE with BOM, and SHALL reject files in unsupported encodings with a clear error rather than decoding them with replacement characters.

#### Scenario: UTF-8 with BOM
- **WHEN** a valid map file begins with the UTF-8 byte-order mark
- **THEN** it loads normally and the BOM is not included in the root element name or text

#### Scenario: Unsupported encoding is rejected
- **WHEN** the bytes cannot be decoded according to UTF-8 or BOM-marked UTF-16
- **THEN** loading fails with an error naming the file and the encoding problem, and the currently open document is unchanged

### Requirement: XML security and entity handling
The system SHALL NOT resolve external entities or DTDs and MUST NOT perform network or filesystem access while parsing XML. Documents containing a `<!DOCTYPE` declaration or entity expansion constructs SHALL be rejected as unsupported with a parse error, and parsing MUST NOT allow exponential entity expansion.

#### Scenario: External entity attempt is rejected
- **WHEN** a file contains `<!DOCTYPE map [<!ENTITY xxe SYSTEM "file:///etc/passwd">]>` and references `&xxe;`
- **THEN** loading fails with a parse error, no file contents are read, and no part of the document is displayed

#### Scenario: Internal entity expansion attempt is rejected
- **WHEN** a file defines nested internal entities intended to expand to a very large string
- **THEN** loading fails before expansion with an error identifying the file

### Requirement: Structural validation of `.mm` documents
The system SHALL reject a file with a clear, file-identifying error when the root element is not `<map>`, when there is no `<node>` child, when there is more than one root-level `<node>`, when XML is malformed, or when configured safety limits are exceeded. Loading SHALL be all-or-nothing: no partial document is installed and the previously open document remains active.

#### Scenario: Malformed XML reports position
- **WHEN** a file contains malformed XML such as an unclosed `<node>` tag
- **THEN** loading fails with an error dialog containing the file path and an approximate line/column or byte offset, and the current document stays open and unchanged

#### Scenario: Multiple root nodes rejected
- **WHEN** a `<map>` element directly contains two `<node>` elements
- **THEN** loading fails with a message that the map must contain exactly one root node

#### Scenario: Empty or non-map file rejected
- **WHEN** the user attempts to open an empty file or an XML file whose root is `<svg>`
- **THEN** loading fails with a clear error and no new document is created

#### Scenario: Limits enforced
- **WHEN** a map exceeds 256 MiB, 1,000,000 nodes, tree depth 10,000, or XML element nesting depth 10,000
- **THEN** loading fails with a clear limit-exceeded error instead of crashing or hanging, and the previous document remains open

### Requirement: Map-level and node attribute parsing
The system SHALL read the supported attributes on `<node>`: `TEXT`, `LOCALIZED_TEXT`, `ID`, `CREATED`, `MODIFIED`, `FOLDED`, `POSITION`, `COLOR`, `ALPHA`, `BACKGROUND_COLOR`, and `BACKGROUND_ALPHA`; and on the child `<edge>` element: `COLOR` and `ALPHA`. It SHALL also parse the `<map>` element's `version` attribute. Values that are present but invalid for a supported attribute SHALL be preserved verbatim as unknown content and ignored for behavior, with a non-fatal warning.

#### Scenario: Node attributes round-trip
- **WHEN** a node has `TEXT="Idea" ID="ID_5" CREATED="1700000000000" MODIFIED="1700000001000" FOLDED="true" COLOR="#112233" ALPHA="128" BACKGROUND_COLOR="#ffee00" BACKGROUND_ALPHA="200"`
- **THEN** the loaded node has the corresponding text, ID, timestamps, folded=true, text color `#112233` with alpha 128, and background color `#ffee00` with alpha 200

#### Scenario: Invalid timestamp does not fail loading
- **WHEN** a node has `MODIFIED="not-a-number"`
- **THEN** loading succeeds, the node's modification timestamp is treated as absent for behavior, and the raw attribute is preserved and written back on save unless replaced by an edit

#### Scenario: Edge color parsed
- **WHEN** a child node contains `<edge COLOR="#ff8800" ALPHA="64" STYLE="bezier" WIDTH="3"/>`
- **THEN** the node has incoming-edge color `#ff8800` with alpha 64, and `STYLE` and `WIDTH` are preserved for re-emission with the edge

#### Scenario: Localized root text resolves
- **WHEN** a node has `LOCALIZED_TEXT="new_mindmap"` and no `TEXT` attribute
- **THEN** the node's displayed text is `New Mindmap` and the original `LOCALIZED_TEXT` attribute is preserved until the text is edited, at which point `TEXT` is written and `LOCALIZED_TEXT` is removed

### Requirement: Color syntax parsing
The system SHALL parse colors as `#rrggbb` (opaque RGB), legacy `#rrggbbaa` (9 characters, red/green/blue/alpha), or `none` (unset). A separate `ALPHA`, `BACKGROUND_ALPHA`, or edge `ALPHA` attribute SHALL override or supply the alpha channel as an integer from 0 to 255. Invalid color text SHALL be treated as unset for rendering while being preserved verbatim as unknown content.

#### Scenario: Opaque hex color
- **WHEN** `COLOR="#336699"` is parsed with no `ALPHA` attribute
- **THEN** the color is `(0x33, 0x66, 0x99, 255)`

#### Scenario: Legacy 9-character color with alpha last
- **WHEN** `COLOR="#11223380"` is parsed
- **THEN** the color is `(0x11, 0x22, 0x33, 0x80)`

#### Scenario: Separate alpha attribute
- **WHEN** `COLOR="#336699" ALPHA="51"` is parsed
- **THEN** the color is `(0x33, 0x66, 0x99, 51)`

#### Scenario: None means unset
- **WHEN** `COLOR="none"` is parsed
- **THEN** the node's text color is unset and the attribute is not re-emitted as a color value after an edit that resets it

#### Scenario: Invalid color preserved
- **WHEN** `COLOR="#xyz"` is parsed
- **THEN** loading succeeds with a warning, the color is treated as unset for rendering, and the raw `COLOR="#xyz"` attribute is preserved on save

### Requirement: Preserve unsupported attributes and elements
The system SHALL preserve every attribute and child element of `<map>` and `<node>` that is not part of the supported core subset, including their values, names, hierarchy, and text content, and SHALL re-emit them attached to the same map or node on save. This includes notes, icons, fonts, style definitions, attributes, and arbitrary unknown elements.

#### Scenario: Notes and icons survive save
- **WHEN** a map with a node containing an unsupported note element and an unsupported icon element is opened, a different node's text is edited, and the map is saved
- **THEN** the original node still contains semantically equivalent note and icon elements in the same order

#### Scenario: Nested unsupported elements survive save
- **WHEN** the root node contains an unsupported element with several levels of nested child elements (such as style definitions) and the map is saved
- **THEN** the element and all its descendants are present under the root node with semantically equivalent content

#### Scenario: Unknown attributes survive editing other attributes
- **WHEN** a node has an unknown attribute `CUSTOM_FLAG="abc"` and its text is edited
- **THEN** the saved node still contains `CUSTOM_FLAG="abc"` along with the updated `TEXT`

#### Scenario: Unknown map-level elements survive
- **WHEN** a map has unsupported elements as children of `<map>` alongside the root node
- **THEN** those elements are preserved and written back as map children on save

#### Scenario: Non-core values are never executed
- **WHEN** a map contains formulas, scripts, or links in unsupported elements or attributes
- **THEN** the application stores them as inert data, does not evaluate them, does not perform network or file access because of them, and writes them back unchanged

### Requirement: Canonical deterministic serialization
The system SHALL write `.mm` files as UTF-8 without BOM using LF line endings, starting with `<map version="...">`, and SHALL emit supported node attributes in a fixed order followed by unknown attributes sorted lexicographically. The serialized output SHALL be deterministic: the same document state and settings MUST produce byte-identical output, and saving a just-loaded unmodified document twice MUST be byte-identical after the first save.

#### Scenario: Byte-idempotent save
- **WHEN** a map is loaded, saved to a path, and then loaded and saved again to another path without edits
- **THEN** the two saved files are byte-for-byte identical

#### Scenario: XML escaping is correct
- **WHEN** node text contains `A & B < C > D "quoted" 'single'` and newlines and tabs
- **THEN** the saved file is well-formed XML (newlines/tabs encoded as numeric character references in the attribute value) and reloading yields the exact original text

#### Scenario: Invalid XML characters are sanitized
- **WHEN** node text contains a NUL character or another character illegal in XML 1.0
- **THEN** the character is replaced with U+FFFD on write so that the output remains well-formed XML, and all legal characters are unchanged

#### Scenario: Existing file version preserved
- **WHEN** a loaded map has `<map version="mind-my-business 0.0.1">` and is saved
- **THEN** the output map element retains `version="mind-my-business 0.0.1"`

### Requirement: New map defaults
The system SHALL create new maps in memory with a root node whose text is `New Mindmap`, a fresh unique `ID_` identifier, creation and modification timestamps from the current clock, `FOLDED="false"`, and no children, and saving a new map SHALL produce a valid `.mm` document loadable by this application.

#### Scenario: Save a new map
- **WHEN** the user creates a new map and saves it as `example.mm` without edits
- **THEN** the file contains a `<map>` with version `mind-my-business 0.1.0` (or a compatible newer value), exactly one root `<node>` with text `New Mindmap`, `ID_...`, timestamps, and `FOLDED="false"`, and reloading it yields the same single-node map

### Requirement: Node movement, deletion, and new-node serialization
The system SHALL emit child nodes nested inside their parent in child order, SHALL emit no XML for deleted nodes, and SHALL emit new nodes with only their supported attributes (text, fresh ID, timestamps, fold/side/color attributes only when non-default).

#### Scenario: Deleted subtree omitted
- **WHEN** a node and its subtree are deleted and the map is saved
- **THEN** no `<node>` element or preserved content belonging to the deleted subtree appears in the file

#### Scenario: New node is `.mm`-compatible
- **WHEN** a child with text `Child` is added to the root and the map is saved
- **THEN** the child is written as a nested `<node TEXT="Child" ID="ID_..." CREATED="..." MODIFIED="...">` without unsupported or default-valued attributes
