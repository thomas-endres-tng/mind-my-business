## ADDED Requirements

### Requirement: Zoom range and levels
The system SHALL support zoom from 10% (`0.10`) to 800% (`8.00`), inclusive, with default 100%. Zooming in or out SHALL clamp at these bounds without error. Zoom commands SHALL NOT modify the document, its dirty flag, or its undo history.

#### Scenario: Zoom in from default
- **WHEN** the map is at 100% and the user invokes Zoom In
- **THEN** the zoom level increases to the next zoom step (125%) and the status bar zoom indicator updates

#### Scenario: Zoom clamps at maximum
- **WHEN** the map is at 800% and the user invokes Zoom In
- **THEN** zoom stays at 800% and no error occurs

#### Scenario: Zoom clamps at minimum
- **WHEN** the map is at 10% and the user invokes Zoom Out
- **THEN** zoom stays at 10% and no error occurs

#### Scenario: Zoom does not dirty document
- **WHEN** the user zooms a clean document
- **THEN** the document remains clean and the title shows no dirty marker

### Requirement: Keyboard zoom commands
The system SHALL provide `Zoom In` (`Primary+Plus` or `Primary+=`), `Zoom Out` (`Primary+Minus`), `Actual Size` (`Primary+0`, sets zoom to 100%), and `Fit to Window` (`Primary+1`). Keyboard zoom in/out SHALL multiply the current zoom by 1.25 (clamped to [0.10, 8.00]) and SHALL keep the world point at the viewport center fixed; if the selected node becomes completely outside the viewport after the zoom, the viewport SHALL be panned minimally to reveal it.

#### Scenario: Zoom in keeps viewport center anchored
- **WHEN** the user presses Primary+Plus at 100%
- **THEN** zoom becomes 1.25 and the world point previously at the viewport center remains at the viewport center

#### Scenario: Plus key without Shift
- **WHEN** the user presses Primary+= on a US keyboard layout
- **THEN** Zoom In is triggered the same as Primary+Plus

#### Scenario: Actual size resets to 100%
- **WHEN** the zoom is 237% and the user presses Primary+0
- **THEN** zoom becomes exactly 1.0 (100%) anchored at the viewport center and the status bar shows `100%`

### Requirement: Pointer-anchored zoom
The system SHALL support zooming with `Primary` + mouse wheel and with trackpad pinch gestures. Pointer-anchored zoom SHALL change zoom by a multiplicative factor based on the wheel/pinch delta, clamped to [0.10, 8.00], and SHALL keep the world point under the pointer fixed at the same screen position.

#### Scenario: Wheel zoom keeps point under cursor fixed
- **WHEN** the user holds Primary and scrolls the wheel over a specific node
- **THEN** zoom changes according to the delta and the world coordinates under the mouse pointer map to the same screen position before and after the zoom

#### Scenario: Pinch gesture zooms
- **WHEN** the user performs a trackpad pinch gesture over the canvas
- **THEN** zoom changes smoothly and is anchored at the gesture/pointer position, clamped to the zoom range

#### Scenario: Pointer zoom does not pan unexpectedly
- **WHEN** the pointer is over a visible node and zoom changes via Primary+wheel
- **THEN** the node remains under the pointer rather than jumping toward the viewport center

### Requirement: Panning
The system SHALL allow panning the viewport by dragging with the left mouse button on empty canvas, dragging with the middle mouse button anywhere, holding `Space` and dragging with the left mouse button anywhere, scrolling the mouse wheel vertically, `Shift`+wheel horizontally, and trackpad two-finger scrolling. Panning SHALL NOT change zoom, selection, or document state. Selection after panning remains unchanged.

#### Scenario: Drag empty canvas pans
- **WHEN** the user presses the left mouse button on empty canvas, drags 100 logical pixels right, and releases
- **THEN** the content moves 100 logical pixels right on screen, zoom is unchanged, and no node is selected by the gesture

#### Scenario: Space-drag pans over a node
- **WHEN** the user holds Space, presses the left mouse button over a node, and drags
- **THEN** the viewport pans and the node is not selected or edited by the drag

#### Scenario: Middle-button drag pans anywhere
- **WHEN** the user drags with the middle mouse button over any part of the canvas
- **THEN** the viewport pans smoothly without changing selection

#### Scenario: Pan does not dirty or alter selection
- **WHEN** the user pans a clean document with node A selected
- **THEN** the document remains clean and node A remains selected

### Requirement: Fit to window
The system SHALL provide `Fit to Window` which computes the layout bounds of all visible nodes, adds 32 logical pixels of padding on each side, chooses zoom `min(1.0, min(viewport_width / padded_width, viewport_height / padded_height))` clamped to [0.10, 8.00], and centers the layout bounds in the viewport. Fit SHALL NOT zoom above 100%. If the map bounds already fit at 100%, Fit SHALL display at 100% centered.

#### Scenario: Large map fits in window
- **WHEN** the map bounds at 100% are larger than the viewport and the user invokes Fit to Window
- **THEN** the entire layout bounds are visible with 32 logical pixels of padding on the limiting axis, centered in the viewport, at a zoom below 100%

#### Scenario: Small map is not zoomed in
- **WHEN** the map fits comfortably at 100% and Fit to Window is invoked
- **THEN** zoom becomes 100% (not higher) and the map bounds are centered in the viewport

#### Scenario: Fit accounts for folding
- **WHEN** parts of the map are hidden by folded nodes and Fit to Window is invoked
- **THEN** only visible nodes' layout bounds are used, so the folded branches do not shrink the fitted content

#### Scenario: Fit respects zoom minimum
- **WHEN** an extremely large map requires a scale below 10% to fit
- **THEN** zoom clamps to 10% and the map remains centered on its bounds center

### Requirement: Initial view on open
When opening an existing map, the system SHALL center the map's layout bounds and set zoom to the fit-to-window value capped at 100%, so entire small maps appear centered and large maps are fitted. When creating a new map, or after opening a map with only a root node, zoom SHALL be 100% with the root centered. Zoom and pan SHALL NOT be read from or written to the `.mm` file, and any view-related attributes stored in the file SHALL be preserved without affecting the initial view.

#### Scenario: Open a small map
- **WHEN** a 10-node map that fits at 100% is opened
- **THEN** the map is centered, zoom is 100%, and the root is visible

#### Scenario: Open a large map
- **WHEN** a 5,000-node map whose bounds exceed the viewport is opened
- **THEN** the map is fitted to the viewport at a zoom below 100% and centered, with the root visible

#### Scenario: View state not saved
- **WHEN** the user zooms to 300% and pans, then saves the file
- **THEN** the saved `.mm` file content is unchanged with respect to zoom/pan except for document edits, and reopening the file uses the initial-view rule rather than 300%

### Requirement: Coordinate transformation
The system SHALL use a single viewport transform: logical screen position = `(world - camera_center) * zoom + viewport_size / 2`, where `camera_center` is the world coordinate at the viewport center. All painting, hit-testing, navigation reveal, fit, and editor placement SHALL use this transform. On window resize, the same world point SHALL remain at the center of the new viewport and zoom SHALL remain unchanged.

#### Scenario: Resize keeps center
- **WHEN** the window is resized from 800×600 to 1200×800
- **THEN** the world point that was at the viewport center remains at the new viewport center and zoom is unchanged

#### Scenario: Inverse transform consistency
- **WHEN** a screen point is transformed to world coordinates and back to screen coordinates at any valid zoom
- **THEN** the result equals the original screen point within 0.01 logical pixels

### Requirement: Zoom indicator and status bar
The system SHALL display the current zoom as a rounded integer percentage (for example `100%`, `237%`) in the status bar, updated whenever zoom changes.

#### Scenario: Indicator updates live
- **WHEN** the user zooms with the wheel or pinch from 100% to 150%
- **THEN** the status bar shows `150%` during and after the gesture
