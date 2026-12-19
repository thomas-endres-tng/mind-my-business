# Third-Party Notices

mind-my-business is distributed under the GNU General Public License, version 3 or later
(`GPL-3.0-or-later`); see `LICENSE`. It depends on the following direct third-party crates
(transitive dependencies are resolved by Cargo.lock and use licenses compatible with
GPL-3.0-or-later; run `cargo tree` / `cargo about` for a complete inventory):

| Crate | Purpose | License |
|---|---|---|
| `eframe` / `egui` / `epaint` 0.38.1 | Desktop windowing, UI, painting, text layout | MIT OR Apache-2.0 |
| `egui_kittest` 0.38.1 (dev) | Headless UI test harness | MIT OR Apache-2.0 |
| `rfd` 0.18 | Native file dialogs | MIT |
| `quick-xml` 0.42 | Streaming XML parsing | MIT |
| `serde` / `serde_json` 1.x | Settings and dump serialization | MIT OR Apache-2.0 |
| `tempfile` 3.x (dev) | Temporary directories in tests | MIT OR Apache-2.0 |
| `proptest` 1.x (dev) | Property-based testing | MIT OR Apache-2.0 |

The optional, gitignored `reference/` directory is used only by validation tests that read
existing `.mm` files if present.
