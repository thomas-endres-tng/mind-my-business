#!/usr/bin/env python3
"""Regenerate THIRD_PARTY_NOTICES.md from Cargo metadata and license texts.

Usage (from anywhere): python3 scripts/update-third-party-notices.py
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD_PARTY_NOTICES.md"
LICENSE_DIR = ROOT / "third-party-licenses"

STANDARD_LICENSES = [
    ("0BSD", "0BSD.txt", "BSD Zero Clause License"),
    ("Apache-2.0", "Apache-2.0.txt", "Apache License 2.0"),
    ("BSD-2-Clause", "BSD-2-Clause.txt", "BSD 2-Clause License"),
    ("BSD-3-Clause", "BSD-3-Clause.txt", "BSD 3-Clause License"),
    ("BSL-1.0", "BSL-1.0.txt", "Boost Software License 1.0"),
    ("ISC", "ISC.txt", "ISC License"),
    ("MIT", "MIT.txt", "MIT License"),
    ("OFL-1.1", "OFL-1.1.txt", "SIL Open Font License 1.1"),
    ("Ubuntu-font-1.0", "Ubuntu-font-1.0.txt", "Ubuntu Font Licence 1.0"),
    ("Unicode-3.0", "Unicode-3.0.txt", "Unicode License 3.0"),
    ("Unlicense", "Unlicense.txt", "The Unlicense"),
    ("Zlib", "Zlib.txt", "zlib License"),
]

FONT_NOTICES = [
    ("Hack-Regular.txt", "Hack font and Bitstream Vera notices"),
    ("OFL.txt", "SIL Open Font License 1.1 (bundled font copy)"),
    ("UFL.txt", "Ubuntu Font Licence 1.0 (bundled font copy)"),
    ("emoji-icon-font-mit-license.txt", "Emoji icon font MIT license"),
]


def cargo_metadata() -> dict:
    raw = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=ROOT,
    )
    return json.loads(raw)


def fence_for(text: str) -> str:
    """Return a code fence that cannot collide with the supplied text."""
    fence = "~~~~"
    while fence in text:
        fence += "~"
    return fence


def fenced(text: str) -> str:
    text = text.rstrip("\n")
    fence = fence_for(text)
    return f"{fence}text\n{text}\n{fence}\n"


def main() -> int:
    meta = cargo_metadata()
    workspace = set(meta["workspace_members"])
    third_party = [p for p in meta["packages"] if p["id"] not in workspace]
    third_party.sort(key=lambda p: (p["name"].lower(), p["name"], p["version"]))

    missing = [
        f"{p['name']} {p['version']}"
        for p in third_party
        if not p.get("license") or not p.get("repository")
    ]
    if missing:
        print(
            "error: missing license or repository metadata: " + ", ".join(missing),
            file=sys.stderr,
        )
        return 1

    lines: list[str] = []
    add = lines.append

    add("# Third-Party Notices")
    add("")
    add("mind-my-business is free software distributed under the GNU General Public")
    add("License, version 3 or later (`GPL-3.0-or-later`); see `LICENSE`.")
    add("")
    add("This file is generated from `cargo metadata --format-version 1 --locked` and")
    add("inventories every third-party Rust crate in the resolved dependency graph,")
    add(f"including normal, build, and development dependencies ({len(third_party)} crates).")
    add("Each entry shows the crate's SPDX license expression and upstream repository.")
    add("")
    add("All third-party crates are used under license terms compatible with")
    add("`GPL-3.0-or-later`. Where a crate is offered under a choice of licenses (`OR`),")
    add("this project relies on a compatible permissive option (for example MIT or")
    add("Apache-2.0). Optional alternatives that are not relied upon (such as")
    add("`LGPL-2.1-or-later`, `GPL-2.0-only`, or the LLVM exception alternative) are")
    add("listed only as part of the crate's SPDX expression.")
    add("")
    add("Regenerate this file after dependency changes with:")
    add("")
    add("```sh")
    add("python3 scripts/update-third-party-notices.py")
    add("```")
    add("")
    add("## License texts and notices")
    add("")
    add("The standard third-party license texts are reproduced at the end of this file")
    add("and kept as source files in `third-party-licenses/`. The bundled font notices")
    add("from `epaint_default_fonts` are also reproduced below and kept in")
    add("`third-party-licenses/fonts/`. The project's own GPL-3.0-or-later license text")
    add("is in `LICENSE`.")
    add("")
    add("## Third-party crate inventory")
    add("")
    add("| Crate | Version | License | Repository |")
    add("|---|---|---|---|")
    for p in third_party:
        name = p["name"]
        version = p["version"]
        license_expr = p["license"].replace("|", "\\|")
        repo = p["repository"].replace("|", "\\|")
        add(f"| `{name}` | {version} | {license_expr} | {repo} |")
    add("")
    add("## Third-party license texts")
    add("")
    for spdx, filename, title in STANDARD_LICENSES:
        text = (LICENSE_DIR / filename).read_text(encoding="utf-8")
        add(f"### {title} (`{spdx}`)")
        add("")
        add(f"Source: `third-party-licenses/{filename}`")
        add("")
        lines.append(fenced(text))
        add("")
    add("### Bundled font notices (`epaint_default_fonts`)")
    add("")
    add("The `epaint_default_fonts` crate embeds fonts under the SIL Open Font")
    add("License 1.1, Ubuntu Font Licence 1.0, MIT, and Bitstream Vera terms. The")
    add("notice files distributed with that crate are reproduced below and kept in")
    add("`third-party-licenses/fonts/`.")
    add("")
    for filename, title in FONT_NOTICES:
        text = (LICENSE_DIR / "fonts" / filename).read_text(encoding="utf-8")
        add(f"#### {title} (`{filename}`)")
        add("")
        add(f"Source: `third-party-licenses/fonts/{filename}`")
        add("")
        lines.append(fenced(text))
        add("")

    OUT.write_text("\n".join(lines).rstrip() + "\n", encoding="utf-8")
    print(f"Wrote {OUT.relative_to(ROOT)} with {len(third_party)} third-party crates.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
