#!/usr/bin/env python3
"""Count rustdoc coverage per crate: public items, items with `///`,
items whose doc carries an example (a ``` fence).

Heuristic, not rustdoc: it reads `crates/*/src/**/*.rs`, counts every
line that declares a `pub` item (`pub fn`, `pub struct`, `pub enum`,
`pub trait`, `pub type`, `pub const`, `pub static`, `pub mod`,
`pub use`, `pub union`, `pub macro`, also behind `async`/`unsafe`/
`const`/`extern`), skips `pub(crate)`/`pub(super)`/`pub(in …)`, and
skips `#[cfg(test)]` modules and `tests/` folders. An item's doc is the
run of `///` lines above it (attributes and blank `#[…]` lines in
between are allowed). `#[doc(hidden)]` items are not counted.

    python3 scripts/doc-coverage.py            # every crate
    python3 scripts/doc-coverage.py rustx rustx-os
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CRATES = ROOT / "crates"

ITEM = re.compile(
    r"^\s*pub\s+(?:(?:async|unsafe|const|extern(?:\s+\"[^\"]*\")?)\s+)*"
    r"(fn|struct|enum|trait|type|const|static|mod|use|union|macro)\b"
)
TEST_MOD = re.compile(r"^\s*#\[cfg\(test\)\]")


def items(path):
    """(documented, has_example) per public item in one file."""
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    found = []
    skip_depth = None  # brace depth at which a #[cfg(test)] module ends
    depth = 0
    pending_test = False
    for index, line in enumerate(lines):
        stripped = line.strip()
        if skip_depth is None:
            if TEST_MOD.match(line):
                pending_test = True
            elif pending_test and re.match(r"(pub(\([^)]*\))?\s+)?mod\s", stripped):
                skip_depth = depth
                pending_test = False
            elif pending_test and not stripped.startswith("#"):
                pending_test = False
        if skip_depth is None and ITEM.match(line):
            doc, example, hidden = [], False, False
            back = index - 1
            while back >= 0:
                above = lines[back].strip()
                if above.startswith("///"):
                    doc.append(above)
                elif above.startswith("#["):
                    if "doc(hidden)" in above:
                        hidden = True
                elif above.startswith("//") or above == "":
                    if doc or above == "":
                        break
                else:
                    break
                back -= 1
            if not hidden:
                example = any(d.lstrip("/ ").startswith("```") for d in doc)
                found.append((bool(doc), example))
        # brace tracking, ignoring braces in strings/comments loosely
        code = line.split("//", 1)[0]
        depth += code.count("{") - code.count("}")
        if skip_depth is not None and depth <= skip_depth and "}" in code:
            skip_depth = None
    return found


def crate_rows(names):
    rows = []
    for crate in sorted(CRATES.iterdir()):
        if not (crate / "src").is_dir() or (names and crate.name not in names):
            continue
        total = documented = examples = 0
        for path in sorted((crate / "src").rglob("*.rs")):
            if "tests" in path.relative_to(crate / "src").parts:
                continue
            for has_doc, has_example in items(path):
                total += 1
                documented += has_doc
                examples += has_example
        rows.append((crate.name, total, documented, examples))
    return rows


def main():
    rows = crate_rows(set(sys.argv[1:]))
    print("| crate | pub items | with `///` | with an example |")
    print("|---|---|---|---|")
    for name, total, documented, examples in rows:
        share = f" ({documented * 100 // total}%)" if total else ""
        print(f"| {name} | {total} | {documented}{share} | {examples} |")


if __name__ == "__main__":
    main()
