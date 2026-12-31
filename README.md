# mind-my-business

mind-my-business is a simple mind-mapping tool: a small, fast, cross-platform desktop app written
in Rust. It reads and writes `.mm` mind map files and preserves unsupported content verbatim on
save.

The project was specified first as an OpenSpec change in
[`openspec/changes/build-mind-map-core-in-rust/`](openspec/changes/build-mind-map-core-in-rust/).

## Features

- Open, edit, and save `.mm` maps (UTF-8/UTF-16, any `version` attribute).
- Quick-action toolbar below the menu bar with vector icons and labels: **Add Child**, **Add Sibling**, **Edit Node**, **Delete Node**.
- Create child/sibling nodes, edit text in place (multi-line, IME, Unicode), delete subtrees
  (selecting the parent), reorder siblings, promote/demote, fold/unfold.
- Root branches without a stored side are drawn on the right, like Freeplane; explicit left/right
  sides (`POSITION`) are preserved. Root branches can be added on either side from the root's
  context menu, and any root branch can be moved up/down one slot within its own side group
  (explicit left branches together, right and side-less branches together), wrapping inside that
  group and never changing its side.
- Color node text, node background, and incoming edges; reset colors; 16-color palette plus
  `#rrggbb` hex input with validation and preview.
- Deterministic automatic two-sided tree layout with text wrapping, exact spacing, fold-aware
  hiding, and explicit side placement (`POSITION`); side-less root branches are always on the
  right.
- Keyboard and mouse navigation with strict indentation rules: Left/Right move exactly one
  indentation level (parent/direct child, preferred remembered child path), never skipping levels;
  Up/Down stay on the current indentation level (nearest visible node above/below at same depth
  and side) and change level only at the top/bottom boundary of that level; always strictly
  upward/downward on screen; bounded navigation memory remembers the last 50 arrow moves so
  reversing direction (e.g. Left-Left-Right-Right) returns to the exact prior position, with
  separate left/right side histories (50 positions each) so crossing over the root restores the
  last branch/nodes on each side one level at a time; with auto-reveal, fold controls, context
  menu, and fold indicator hit targets at least 16×16 logical pixels.
- Loading honors the `FOLDED` state per node (with case-insensitive/trimmed tolerance), so
  folded branches stay closed and expanded branches stay open on open and after save/reopen.
- Zoom 10%–800%, actual size, fit-to-window, pointer-anchored wheel/pinch zoom, panning.
- Undo/redo (100 steps) with selection restoration and save-point-aware dirty tracking.
- Safe persistence: atomic temp-file writes, single rotating `.bak` backup, periodic autosave
  with crash-recovery prompts, external-modification conflict detection, read-only handling.
- Preserves unsupported content: notes, style definitions, icons, attributes, and any other
  unknown attributes/elements and comments.
- Native file dialogs, drag-and-drop file opening, recent files, per-user JSON settings,
  high-DPI awareness, baseline keyboard accessibility, and no network/telemetry.

## Architecture

Cargo workspace with strict separation between headless logic and the egui desktop shell:

| Crate | Responsibility |
|---|---|
| `crates/mindmap-model` | Validated tree model, nodes, colors, IDs, folding, opaque unknown-XML types |
| `crates/mindmap-format` | Secure `.mm` XML reader/writer, canonical serializer, color/attribute parsing |
| `crates/mindmap-layout` | Text-measurement abstraction and deterministic tree layout |
| `crates/mindmap-editor` | Headless controller: commands, selection, undo/redo, viewport, navigation |
| `crates/mindmap-fs` | Atomic writes, backups, autosave, settings, recent files, conflict detection |
| `crates/mindmap-app` | Binary `mind-my-business`: eframe/egui UI, dialogs, file lifecycle, CLI |

Dependency direction is acyclic: model ← format/layout ← editor ← fs/app. Core logic is
headless-testable and uses injected timestamps for deterministic tests.

Tree structure and node identity are private to `mindmap-model`: every mutation goes through
`Document` methods, which record before-images of the touched nodes. Undo/redo stores only these
changes (memory proportional to what an edit touched, not to the map size), and the editor's
document, selection and edit session are only changed through editor commands.

## Build and Run

Prerequisites: Rust via rustup (the exact toolchain is pinned in `rust-toolchain.toml`; the minimum
supported version is 1.96, edition 2024), Cargo, and the platform C toolchain needed by
`eframe`/`glow`.

```sh
cargo build --release -p mindmap-app --bin mind-my-business
target/release/mind-my-business                    # new untitled map
target/release/mind-my-business path/to/map.mm     # open a map
```

Development checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --release --locked -p mindmap-app --example benchmark
cargo deny check                      # supply chain; needs `cargo install cargo-deny`
```

The benchmark generates a ~10k-node synthetic map and **fails** (exit 1) when a budget is exceeded:
open (parse + validate + layout) ≤ 1 s, layout ≤ 50 ms, and one edit/undo/redo step ≤ 1 ms. On the
development machine it measured about 23 ms, 3 ms and under 1 µs. `MMB_BENCH_BUDGET_FACTOR` scales
the budgets (CI uses 2 for noisy shared runners).

Pushing a Git tag builds release binaries for Linux x86_64, Windows x86_64, macOS Apple Silicon,
and macOS Intel, then publishes them with checksums via GitHub Actions or Forgejo Actions. See
[`docs/releasing.md`](docs/releasing.md).

## Command-Line Interface

```
mind-my-business [OPTIONS] [--] [FILE]
  FILE             open an existing .mm file (otherwise start a new map)
  -h, --help       print help and exit 0
  -V, --version    print version and exit 0
  --               treat the next argument as a file even if it starts with `-`
```

Exit codes: `0` success/normal quit, `1` file access/parse/runtime startup error, `2` usage error.
A nonexistent path, directory, unreadable file, or malformed `.mm` on startup prints to stderr
and exits 1 without opening a window.

## Keyboard Shortcuts

“Primary” is **Cmd** on macOS and **Ctrl** on Windows/Linux. The in-app **Help → Keyboard
Shortcuts** dialog lists all bindings.

| Action | Shortcut |
|---|---|
| New / Open | Primary+N / Primary+O |
| Save / Save As | Primary+S / Primary+Shift+S |
| Quit | Primary+Q (macOS menu/OS close on other platforms) |
| Undo / Redo | Primary+Z / Primary+Shift+Z (Primary+Y on Windows/Linux) |
| Add child | Tab (on the root: last branch on the right, without an explicit side) |
| Add sibling after / before | Enter / Shift+Enter (on the root: both add a last branch on the right; on a root branch: sibling after / before on the same side) |
| Add branch left / right on the root | Right-click the root → Add Branch Left (no shortcut; writes `POSITION="top_or_left"`) / Add Branch Right (Enter; same as Enter/Shift+Enter/Tab on the root, no `POSITION`) |
| Edit text | Start typing (replaces the label), F2 or double-click |
| Commit edit / newline / cancel | Enter / Shift+Enter / Esc |
| Delete subtree | Delete or Backspace (selects the parent) |
| Move up / down | Primary+Up / Primary+Down (a root branch moves one slot within its own side group: explicit left branches together, right and side-less branches together; wraps first <-> last inside that group, keeps its side, and is disabled when the group has only one branch; holding the key does not repeat the move) |
| Promote / demote | Primary+Left / Primary+Right |
| Toggle fold | Space |
| Unfold and select first child | Shift+Space |
| Select root | Esc |
| Directional navigation | Arrow keys |
| Zoom in / out | Primary+Plus or Primary+= / Primary+Minus |
| Actual size / Fit to window | Primary+0 / Primary+1 |
| Pan | Wheel, Shift+wheel, middle-drag, Space+drag, drag empty canvas |
| Zoom at pointer | Primary+wheel or trackpad pinch |
| Text editing | Primary+X/C/V/A/Z inside the node editor |

Clicking a node selects it; clicking empty canvas keeps the selection; dragging empty canvas pans.
Right-click opens the node context menu. Space+drag pans without toggling folding.

## `.mm` Compatibility and Preservation

- Loading accepts `<map>` documents with one root `<node>`, comments, CDATA, predefined
  and numeric entities, UTF-8 (with/without BOM) and BOM-marked UTF-16.
- DTDs/`<!DOCTYPE` and entity definitions are rejected; no external entities or network/file
  access occur during parsing. Limits: 256 MiB file, 1,000,000 nodes, tree depth 10,000, XML
  nesting depth 10,000.
- Supported attributes/elements: `TEXT`, `LOCALIZED_TEXT` (resolved `new_mindmap` → “New
  Mindmap”), `ID`, `CREATED`, `MODIFIED`, `FOLDED`, `POSITION` (legacy `left`/`right` and modern
  `top_or_left`/`bottom_or_right`), `COLOR`/`ALPHA`, `BACKGROUND_COLOR`/`BACKGROUND_ALPHA`,
  `<edge COLOR ALPHA ...>`; colors accept `#rrggbb`, `#rrggbbaa` (alpha last), `none`, and a
  separate alpha attribute (0–255).
- Missing or duplicate IDs are repaired on load with warnings; existing unique IDs are kept.
  New IDs use `ID_<decimal>` and never collide.
- Unsupported attributes and child elements are stored as inert raw XML attached to their map or
  node and re-emitted on save. Deleting a node removes its preserved content; editing an attribute
  supersedes only that attribute.
- Saving is deterministic and canonical (UTF-8 without BOM, LF, fixed attribute order, sorted
  unknown attributes, XML escaping, illegal XML 1.0 characters replaced with U+FFFD). Saving twice
  without edits is byte-identical. Invalid values of known attributes are preserved raw.
- Edits are written as standard `.mm` attributes; colors with alpha are preserved until edited, and editing sets
  alpha to 255.

### Rendering Limitations

- Single selection, single document per window, single light theme, rounded-rectangle nodes only.
- One layout (two-sided horizontal); other layout attributes, style definitions and style
  references are preserved but not evaluated for rendering.
- Node text/background/edge colors are explicit per-node properties; style definitions are
  not applied.
- Zoom/pan are session-only and never written to `.mm`.

## File Safety and Locations

- **Save**: serialize in memory → temp file in the same directory, created with the target's
  permissions → flush/sync → copy existing target to `<file>.bak` → atomic rename → directory sync.
  Symbolic links are followed: the linked file is updated and the link is kept.
  Failures remove temp files, leave the target untouched, keep the document dirty, and show an
  error dialog.
- **Backup**: single rotating `<file>.bak` before overwriting an existing file; backup failure is
  a non-fatal warning.
- **Autosave**: every 60 s while dirty and changed; path-backed maps use
  `<dir>/.<filename>.autosave`; untitled maps use `<config>/recovery/untitled.mm`. Autosaves,
  `settings.json` and newly created config/recovery directories are owner-only (0600/0700 on Unix),
  so unsaved content is never readable by other users. Successful
  manual saves and “Don’t Save” remove the relevant autosave. Recovery is offered on open/startup
  with Recover/Discard.
- **External change**: baseline mtime/size/content hash; before save and on window focus, a
  change triggers a conflict dialog (Overwrite / Save As… / Cancel) or notice. A deleted file may
  simply be recreated by saving.
- **Read-only**: indicated in title and status bar; Save explains and suggests Save As.
- **Settings** (`settings.json`, atomic JSON):
  - macOS: `~/Library/Application Support/mind-my-business/settings.json`
  - Windows: `%APPDATA%\mind-my-business\settings.json`
  - Linux: `$XDG_CONFIG_HOME/mind-my-business/settings.json` or `~/.config/mind-my-business/settings.json`
  - Override config root with `MIND_MY_BUSINESS_CONFIG_DIR`. Corrupt files are moved to
    `settings.json.invalid` and defaults are used.
  - If no per-user config directory can be determined, a fresh private directory with an
    unpredictable name is created in the system temp directory for that session only (with a
    warning); a shared, predictable temp path is never used.
- **Logging**: `MIND_MY_BUSINESS_LOG=debug` enables stderr diagnostics; node text content is never
  logged.
- **No network, telemetry, or shell execution.**

## Testing and Validation

- Unit tests in every crate (model invariants and change recording, parser/writer, colors, layout
  geometry, navigation scoring, undo/redo selection, viewport math, atomic writes/backups/
  permissions/symlinks/autosave/settings).
- Property tests (`proptest`):
  - `.mm` format: arbitrary document round-trip; arbitrary bytes and mutated real-world maps never
    panic, and anything accepted re-serializes identically.
  - Layout: random-tree non-overlap, exact gaps, determinism, fold round-trip.
  - Editor: random command sequences (create, edit, cancel, delete, move, promote/demote, fold,
    colors, navigation, undo/redo) keep the tree valid and the selection visible; undoing
    everything restores the original document exactly, and redo restores the final one.

  Set `PROPTEST_CASES` for deeper runs (CI runs 20,000 cases weekly).
- Fixture maps in `fixtures/maps/` (written for this project, covering older and current format
  features: style definitions, rich-text notes, attributes, icons, links, CDATA, entities,
  invalid values, duplicate/missing IDs, CRLF and BOM).
  They are checked in UTF-8 and both UTF-16 byte orders for parsing, validation,
  byte-identical re-saves and preservation of unknown content, and they drive the acceptance
  journey. The fixtures are always present, so these tests always run in CI.
- Component/integration tests: file lifecycle, conflict detection, recovery, CLI launch, corrupt
  autosave, active-edit commit on close/save, read-only files, full app lifecycle.
- Headless UI tests with `egui_kittest`: menus, keyboard create/edit/delete/undo/redo, F2 and
  double-click editing, colors (palette + typed hex validation), fold, zoom/status controls,
  unsaved prompt (Cancel/Don’t Save/Save), error/shortcuts/about/recovery/conflict dialogs,
  right-click context menu, canvas click/fold indicator, high-DPI hit testing.
- Injected failures for each atomic-save step; Unix permission preservation; size limits.
- Parser fuzzing with libFuzzer (`fuzz/`, weekly in CI; see `fuzz/README.md`).
- CI also enforces benchmark budgets, the minimum supported Rust version, `cargo deny`
  (advisories, licenses, sources) and a line-coverage floor (`cargo llvm-cov`).
- Reviews: [`docs/architecture-review.md`](docs/architecture-review.md),
  [`docs/clean-code-review.md`](docs/clean-code-review.md),
  [`docs/ux-review.md`](docs/ux-review.md), [`docs/uat.md`](docs/uat.md).
- Manual QA checklist: [`docs/manual-qa.md`](docs/manual-qa.md).

## License

mind-my-business is free software licensed under the
[GNU General Public License v3.0 or later](LICENSE) (SPDX: `GPL-3.0-or-later`). You may redistribute
it and/or modify it under the terms of the GNU General Public License as published by the Free
Software Foundation, either version 3 of the License, or (at your option) any later version.

Third-party dependencies use GPLv3-compatible licenses; the complete third-party crate inventory and
license texts are in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) (regenerate with
`python3 scripts/update-third-party-notices.py`).
