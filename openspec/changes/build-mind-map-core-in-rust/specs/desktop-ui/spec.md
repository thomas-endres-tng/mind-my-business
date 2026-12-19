## ADDED Requirements

### Requirement: Main window layout
The system SHALL provide a single main window containing a menu bar at the top, the mind-map canvas filling the remaining content area, and a status bar at the bottom. The window SHALL have a minimum size of 640×480 logical pixels and a default size of 1024×768 logical pixels. No side panels or toolbars are required.

#### Scenario: Default window opens
- **WHEN** the application launches without stored window geometry
- **THEN** a 1024×768 logical-pixel window opens containing the menu bar, canvas, and status bar

#### Scenario: Minimum window size enforced
- **WHEN** the user attempts to resize the window below 640×480
- **THEN** the window cannot be made smaller than 640×480 logical pixels

### Requirement: Menu bar and commands
The system SHALL provide a menu bar with the menus `File`, `Edit`, `View`, and `Help` containing at least the following commands:
- File: New, Open…, Open Recent ▸ (with Clear Recent), Save, Save As…, Quit;
- Edit: Undo, Redo, Add Child, Add Sibling After, Add Sibling Before, Edit Text, Delete Node, Move Up, Move Down, Promote, Demote, Node Text Color…, Node Background Color…, Edge Color…, Reset Colors;
- View: Zoom In, Zoom Out, Actual Size, Fit to Window, Toggle Folded, Unfold and Select First Child, Fold All, Unfold All, Center on Selection;
- Help: Keyboard Shortcuts, About.

Commands SHALL be disabled or visibly unavailable when not applicable (for example Undo when history is empty, Delete/Promote when root is selected, Edge Color when root is selected).

#### Scenario: All commands accessible from menus
- **WHEN** the user opens each menu
- **THEN** every command listed above appears under its menu with its shortcut shown where one exists

#### Scenario: Context-dependent commands disabled
- **WHEN** the root node is selected
- **THEN** Delete Node, Move Up, Move Down, Promote, Demote, and Edge Color are disabled in the Edit menu, while Edit Text and the other color commands remain enabled

#### Scenario: Undo disabled when history empty
- **WHEN** a freshly opened document has no undo entries
- **THEN** Undo is disabled in the menu and Primary+Z does nothing

### Requirement: Node context menu
The system SHALL provide a right-click context menu on nodes containing Add Child, Add Sibling After, Add Sibling Before (disabled on root), Edit Text, Delete Node (disabled on root), Move Up, Move Down, Promote, Demote (disabled where inapplicable), a separator, Node Text Color…, Node Background Color…, Edge Color… (disabled on root), Reset Colors, a separator, and Toggle Folded (disabled on leaves). Choosing a command operates on the node that was right-clicked.

#### Scenario: Right-click menu targets clicked node
- **WHEN** the user right-clicks an unselected node and chooses Add Child
- **THEN** that node becomes selected and receives the new child, not the previously selected node

#### Scenario: Leaf context menu fold disabled
- **WHEN** the user right-clicks a node with no children
- **THEN** Toggle Folded appears disabled in the context menu

### Requirement: Keyboard shortcut handling and platform modifiers
The system SHALL implement the shortcut table in design.md §14. The `Primary` modifier SHALL map to Command (⌘) on macOS and Control on Windows/Linux. Shortcut labels in menus SHALL display the platform-appropriate modifier symbols/names. On macOS, `Primary+Q` SHALL map to Quit; on Windows/Linux, the standard OS window close shortcut SHALL invoke the close flow.

#### Scenario: macOS uses Command
- **WHEN** the application runs on macOS and the user presses Command+S
- **THEN** the Save command executes; Control+S does not trigger Save and falls through or is ignored

#### Scenario: Windows/Linux uses Control
- **WHEN** the application runs on Windows or Linux and the user presses Control+S
- **THEN** the Save command executes

#### Scenario: Backspace deletes on macOS
- **WHEN** a non-root node is selected, the canvas has focus, and the user presses the Delete/Backspace key
- **THEN** the subtree is deleted, matching the Delete Node command

#### Scenario: Shortcuts do not fire while typing
- **WHEN** a text editor is active and the user types the letter `z` or presses Primary+Z
- **THEN** text input/undo occurs in the editor and no document-level command like zoom or node deletion fires

#### Scenario: Menu accelerators suppressed behind modal dialogs
- **WHEN** a modal dialog is open and the user presses Primary+S or Delete
- **THEN** the dialog consumes or blocks the key; no save or node deletion occurs behind the dialog

### Requirement: Dialog behavior
The system SHALL provide modal in-window dialogs for unsaved-changes prompts, the color picker, error messages, external-modification conflicts, crash recovery, Keyboard Shortcuts help, and About. Dialogs SHALL trap keyboard focus, be dismissible with `Escape` where cancel is a valid action, support `Enter` for the default button, and display a visible focus indicator. The unsaved-changes dialog SHALL offer Save, Don't Save, and Cancel with Escape mapping to Cancel. Error dialogs SHALL present a concise message plus expandable technical details and an OK/Dismiss action.

#### Scenario: Escape cancels color dialog
- **WHEN** the color dialog is open and the user presses Escape
- **THEN** the dialog closes without applying changes and focus returns to the canvas

#### Scenario: Escape maps to Cancel in unsaved prompt
- **WHEN** the unsaved-changes prompt is shown and the user presses Escape
- **THEN** the prompt closes as Cancel and the previously requested action does not proceed

#### Scenario: Shortcuts help lists all bindings
- **WHEN** the user opens Help > Keyboard Shortcuts
- **THEN** a searchable or scrollable dialog lists every shortcut from design.md §14 with platform-appropriate modifier names

#### Scenario: About dialog shows product info
- **WHEN** the user opens Help > About
- **THEN** a dialog shows the application name, version, brief description, `.mm` format compatibility note, and license text placeholder or reference

### Requirement: Color picker dialog
The system SHALL present a modal color dialog containing a palette of at least 16 named swatches (black, white, grays, red, orange, yellow, green, teal, cyan, blue, indigo, purple, pink, brown), a text field accepting `#rrggbb` in either case, a `None (Reset)` option, a live preview swatch, and Apply/Cancel buttons. Invalid hex text SHALL show an inline message and keep Apply disabled. The dialog SHALL open with the node's current color selected or None highlighted.

#### Scenario: Palette selection applies
- **WHEN** the user picks the `red` swatch in the Node Text Color dialog and presses Apply
- **THEN** the node's text color becomes that swatch's RGB value with alpha 255 and the dialog closes

#### Scenario: Hex input accepted with or without uppercase
- **WHEN** the user enters `#1a2B3c` and presses Apply
- **THEN** the color becomes RGB `(0x1A, 0x2B, 0x3C)` with alpha 255

#### Scenario: Invalid hex disables apply
- **WHEN** the hex field contains `red` or `#12345`
- **THEN** an inline validation message appears and the Apply button is disabled

### Requirement: Status bar
The system SHALL provide a status bar showing: current zoom percentage, read-only indicator when applicable, and space for transient status messages (such as `Saved`, `No previous sibling to move before`, or recovery notices). Clicking the zoom indicator SHALL reset zoom to 100% (Actual Size). Transient messages SHALL clear after a few seconds or when replaced.

#### Scenario: Zoom indicator updates and resets
- **WHEN** the user zooms to 150% and clicks the `150%` status-bar indicator
- **THEN** zoom resets to 100% and the indicator shows `100%`

#### Scenario: Read-only indicator appears
- **WHEN** a read-only file is opened
- **THEN** the status bar shows a read-only indicator until the document is saved under a new writable path

#### Scenario: Saved message shown
- **WHEN** a save succeeds
- **THEN** the status bar briefly shows `Saved`

### Requirement: Window title and dirty indicator
The system SHALL set the window title to `<name> — mind-my-business`, prefixing `*` when the document is dirty and appending ` (read-only)` when the current file is read-only. `<name>` SHALL be the file name (not full path) for path-backed documents and `Untitled` for new unsaved documents.

#### Scenario: Untitled document title
- **WHEN** the application starts with a new map
- **THEN** the title is `Untitled — mind-my-business` with no dirty prefix

#### Scenario: Dirty title
- **WHEN** the user edits a node in `plan.mm`
- **THEN** the title changes to `*plan.mm — mind-my-business`

#### Scenario: Clean after save
- **WHEN** the document is saved successfully
- **THEN** the title returns to `plan.mm — mind-my-business`

#### Scenario: Read-only title
- **WHEN** a read-only `plan.mm` is opened
- **THEN** the title includes ` (read-only)` after the file name and before the application name

### Requirement: Window geometry persistence
The system SHALL persist the main window's logical width, height, and maximized state in user settings on normal exit (or periodically on change) and restore them at next launch if valid for an available display; invalid or off-screen geometry SHALL fall back to the default size. Window position persistence beyond what the OS provides is not required.

#### Scenario: Restore saved window size
- **WHEN** the user resizes the window to 1280×800, quits normally, and relaunches
- **THEN** the window opens at 1280×800 logical pixels

#### Scenario: Corrupt geometry falls back
- **WHEN** settings contain zero or negative window dimensions
- **THEN** the application opens with the default 1024×768 size instead of failing

### Requirement: Accessibility baseline
The system SHALL ensure every command and dialog is operable by keyboard alone, display a visible focus/selection indicator that does not rely solely on color, use default-theme text contrast of at least 4.5:1, expose accessible names/roles to the platform accessibility layer where the UI toolkit supports it (AccessKit on supported platforms), and support OS high-contrast/scale settings as far as the toolkit allows. No flashing content or timed auto-dismiss of actionable dialogs SHALL exist.

#### Scenario: Full keyboard operation
- **WHEN** a user has no pointing device
- **THEN** they can create, edit, delete, fold, color (via dialog keyboard navigation), navigate, save, and open maps using only the keyboard

#### Scenario: Selection visible without color
- **WHEN** the user is color-blind or views a grayscale screenshot
- **THEN** the selected node is still identifiable by the additional outline/halo shape around its rectangle

### Requirement: Drag-and-drop and OS integration
The system SHALL accept files dragged onto the window and OS "open file" events through the normal open flow, and SHALL present native file dialogs on all three supported platforms. The application SHALL NOT require network access, telemetry consent, or login.

#### Scenario: Open file via OS association
- **WHEN** the user double-clicks a `.mm` file in the OS file manager while the app is not running
- **THEN** the application launches and opens that file (or starts with a new map and opens the file once ready)

#### Scenario: Offline operation
- **WHEN** the application runs with no network connection or network sandbox
- **THEN** all features work fully without attempting any outbound connection

### Requirement: Quick-action toolbar
The system SHALL provide a toolbar below the menu bar with clearly labeled buttons for `Add Child`, `Add Sibling`, `Edit Node`, and `Delete Node`, each displaying a distinct vector icon alongside its text label (icons are painted as shapes, not font glyphs, so they render identically across platforms). Button enablement SHALL mirror the corresponding menu commands: Add/Edit/Sibling are disabled while a text edit session is active; Delete Node is disabled when the root is selected (or while editing); all toolbar buttons are disabled behind modal dialogs. Clicking a button SHALL perform the same action as its menu/shortcut equivalent and SHALL NOT retain keyboard focus on the button, so subsequent canvas shortcuts continue to work normally.

#### Scenario: Toolbar creates child and sibling nodes
- **WHEN** the user clicks `Add Child`, types a label, commits with Enter, then clicks `Add Sibling`, types a label, and commits
- **THEN** the first node is added as a child of the previous selection and the second as its following sibling, matching the Tab/Enter commands

#### Scenario: Toolbar edits selected node
- **WHEN** a node is selected and the user clicks `Edit Node`
- **THEN** in-place editing starts with existing text selected, matching F2

#### Scenario: Toolbar deletes node and root protection
- **WHEN** a non-root node is selected and the user clicks `Delete Node`
- **THEN** the node and its subtree are removed and its parent is selected; when the root is selected the `Delete Node` button is disabled

#### Scenario: Toolbar buttons disabled during editing
- **WHEN** a node text editor is active
- **THEN** `Add Child`, `Add Sibling`, and `Edit Node` are disabled and cannot start conflicting actions

#### Scenario: Toolbar click does not trap keyboard focus
- **WHEN** the user clicks a toolbar button, commits any resulting edit, and then presses Space or an arrow key
- **THEN** the canvas shortcut executes normally and no toolbar button is activated a second time
