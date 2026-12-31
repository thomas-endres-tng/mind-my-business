# Manual QA Checklist

Run the automated suite first (`cargo test --workspace`). Then execute the platform-specific
checks below on a normal desktop session with a GPU/display. Record OS, window server (X11/Wayland
or macOS/Windows version), and results per release.

## Common checks (all platforms)

- [ ] Launch with no arguments: untitled map opens with "New Mindmap" root centered at 100%.
- [ ] Launch with an existing `.mm` path: map opens fitted/centered; `.mm.bak` not created on load.
- [ ] Launch with a missing path and with malformed `.mm`: stderr error, exit code 1, no window.
- [ ] Open a real `.mm` map with notes/icons/styles; edit and save; reopen it and confirm
      unsupported content is still present in the file.
- [ ] Create child (Tab), sibling (Enter), previous sibling (Shift+Enter); cancel with Esc. On the
      root Enter, Shift+Enter and Tab all add a last branch on the right (no `POSITION` written).
- [ ] Open a map whose root branches have no `POSITION`: all root branches appear on the right.
      On a root branch Enter adds a sibling after and Shift+Enter one before on the same side; a
      branch without a side gets a sibling without a side (no `POSITION`).
- [ ] Right-click the root: `Add Child` (Tab), `Add Branch Right` (Enter) and
      `Add Branch Left` (no shortcut) appear. `Add Branch Right` adds a side-less last branch on
      the right (no `POSITION` written), same as Enter/Shift+Enter/Tab on the root.
      `Add Branch Left` adds a last branch on the left and writes `POSITION="top_or_left"`; no
      keyboard shortcut adds a left branch.
- [ ] Edit text with F2, double-click, or by typing (typing replaces the label, Esc or Undo
      restores it); Shift+Enter newline; IME composition text; Enter commits
      and does not commit while IME candidate window is open; Tab commits; click elsewhere commits
      and then selects the clicked node. Whitespace and Cmd/Ctrl/Alt combinations do not start
      editing; a character typed in the same frame as an arrow key only navigates.
- [ ] Known input limit: text input methods (IME) and AltGr combinations do not start editing by
      typing; use F2 or double-click instead. Not verified with a real IME.
- [ ] Undo/redo all operations; undo back to save point clears dirty `*` marker.
- [ ] Move up/down, promote/demote; verify disabled where inapplicable; selection stays on moved
      node. On a root branch Move Up/Down moves one slot within its own side group (explicit left
      branches together, right and side-less branches together, each in child order), wraps first
      <-> last inside that group, never changes the branch's side, and Undo restores the previous
      order. When the group has a single branch, Move Up/Down are disabled and do nothing (no
      undo entry, document not marked dirty); a single left branch among right branches cannot be
      moved and creates no undo entry. Holding Primary+Up/Down (key repeat) does not repeat a
      move. On the root Move Up/Down does nothing.
- [ ] Delete a non-root node: its parent is selected.
- [ ] Color dialog: palette, None (Reset), valid/invalid hex, Enter apply, Esc cancel, preview.
- [ ] Fold with Space, Shift+Space, fold indicator click; Space+drag pans without folding.
- [ ] Arrow-key navigation on both left and right branches; folded node expands before entering.
- [ ] Zoom shortcuts, status 100% button reset, Primary+wheel/pinch zoom anchored at pointer,
      wheel/Shift+wheel/trackpad two-finger pan, middle-drag pan, drag empty canvas pan.
- [ ] Fit to Window on large/small/folded maps; status zoom updates.
- [ ] Save and Save As; `.mm` appended when omitted; overwrite creates `.bak`; file permissions
      preserved; read-only file shows read-only status and Save suggests Save As; Save As succeeds.
- [ ] Delete current file on disk then Save: file recreated without conflict.
- [ ] Modify file externally while app is unfocused; on focus a notice appears; Save shows
      conflict dialog; Cancel preserves disk; Overwrite writes.
- [ ] Dirty document close/quit/New/Open/drop: Save / Don't Save / Cancel; failed Save aborts the
      pending action; active in-progress text edit is committed before these actions.
- [ ] Crash recovery: kill the app after ≥60 s of dirty edits, relaunch/open: Recover/Discard works;
      corrupt autosave shows error and original remains usable.
- [ ] Open Recent lists newest first, deduplicates, handles missing file with message; Clear Recent.
- [ ] Drag and drop one file (and multiple files: first opens, message shown).
- [ ] Window sizes persist across restart; invalid/negative stored geometry falls back to
      1024×768; corrupt settings file is renamed `settings.json.invalid`.
- [ ] Status bar transient messages clear; idle app does not continuously spin CPU/GPU.
- [ ] Help → Keyboard Shortcuts and About render correctly; all commands keyboard-operable; visible
      focus ring.
- [ ] No network connections or telemetry during start/edit/save (`lsof`/firewall check).
- [ ] `MIND_MY_BUSINESS_LOG=debug` logs file operations without node text contents.

## macOS

- [ ] Cmd shortcuts (not Ctrl); Cmd+Q quit; Delete key deletes selected node when not editing.
- [ ] Native open/save dialogs filter `.mm`, remember last directories; Cancel works.
- [ ] Trackpad pinch zoom and two-finger scroll pan.
- [ ] Retina/1x external monitor move keeps layout logical size and hit testing aligned.
- [ ] Double-click in a title bar / window close intercepts dirty prompt correctly.
- [ ] File drag-and-drop onto window works; file association / `open -a` launches with file.

## Windows

- [ ] Ctrl shortcuts; Alt+F4 close invokes dirty prompt; Ctrl+Y redo works.
- [ ] Native file dialogs and overwrite confirmation.
- [ ] DPI scaling 100%, 150%, 200% and moving between monitors keeps hit testing aligned.
- [ ] Backspace/Delete delete node; file drag-and-drop works.
- [ ] Read-only attribute and permission errors show friendly dialog; temp files cleaned.

## Linux (X11 and Wayland)

- [ ] Both X11 and Wayland sessions launch and accept keyboard/pointer input.
- [ ] xdg-desktop-portal file dialogs open; if portal/bus is unavailable the built-in path-entry
      fallback dialog appears with an explanation instead of failing silently.
- [ ] XDG_CONFIG_HOME override and `MIND_MY_BUSINESS_CONFIG_DIR` work.
- [ ] System font fallback renders CJK/Greek/Cyrillic/emoji where fonts are installed; missing
      glyphs show replacement boxes without corrupting data.
- [ ] Middle-button drag panning works as on other platforms.
