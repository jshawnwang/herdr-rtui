#!/usr/bin/env python3
"""Module principle header gate (refs #672).

Every module in crates/herdr-rtui/src carries a docstring
header naming its Principle, Class, Boundary and
stock-upstream behaviour, so principles are maintained in
code and the rustdoc book cannot drift from it. This gate
fails on a missing header, an unknown principle/class, a
principle name that no longer exists as a heading in
docs/principles.md, or stale split-history header text.

Usage:
    python3 scripts/check-module-principles.py
    python3 scripts/check-module-principles.py --print-map
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "crates" / "herdr-rtui" / "src"
PRINCIPLES_MD = ROOT / "docs" / "principles.md"

# Principle vocabulary -> heading prefix in docs/principles.md.
# When principles move fully into docstring chapters, this
# map retargets there; until then the md headings are the
# check that a renamed principle breaks module headers.
PRINCIPLES = {
    "Layout": "## Layout",
    "Input": "## Input",
    "Agent communication": "## Agent communication",
    "UI": "## UI",
    "Fish shell style": "## Fish shell style",
    "Don't limit the user": "## Don't limit the user",
    "Mods fit the layout": "## Mods fit the layout",
    "Honesty": "## Honesty",
    "none": None,
}
CLASSES = {"identity", "generic-adoptable", "just-us",
           "give-upstream", "glue"}
FIELDS = ("Principle", "Class", "Boundary", "Stock upstream")
STALE = re.compile(
    r"moved verbatim|visibility widened|split slice|"
    r"\(split, refs|append in the next commit|"
    r"append in following slices|stays in main for a later slice")


def header_block(text):
    lines = []
    for line in text.splitlines():
        if line.startswith("//!"):
            lines.append(line[3:].strip())
        elif lines:
            break
        elif line.strip():
            break
    return lines


def field_value(lines, field):
    prefix = field + ":"
    for line in lines:
        if line.startswith(prefix):
            return line[len(prefix):].strip().rstrip(".")
    return None


def main():
    print_map = "--print-map" in sys.argv[1:]
    headings = PRINCIPLES_MD.read_text() if PRINCIPLES_MD.exists() else ""
    errors = []
    rows = []
    extra = [ROOT / "crates" / "convert-mod" / "src" / "main.rs",
             ROOT / "crates" / "herdr-shell-headless" / "src" / "main.rs",
             ROOT / "crates" / "ratatui-shell" / "src" / "lib.rs"]
    for path in sorted(SRC.glob("*.rs")) + extra:
        lines = header_block(path.read_text())
        joined = "\n".join(lines)
        values = {}
        for field in FIELDS:
            values[field] = field_value(lines, field)
            if not values[field]:
                errors.append(f"{path.relative_to(ROOT)}: missing '{field}:' header")
        if STALE.search(joined):
            errors.append(f"{path.relative_to(ROOT)}: stale split-history header text")
        principle = values.get("Principle") or ""
        named = [name for name in PRINCIPLES if name in principle]
        if principle and not named:
            errors.append(
                f"{path.relative_to(ROOT)}: unknown principle in {principle!r}")
        for name in named:
            heading = PRINCIPLES[name]
            if heading and heading not in headings:
                errors.append(
                    f"{path.relative_to(ROOT)}: principle {name!r} has no "
                    f"{heading!r} heading in docs/principles.md")
        cls = values.get("Class") or ""
        if cls and cls not in CLASSES:
            errors.append(f"{path.relative_to(ROOT)}: unknown class {cls!r}")
        rows.append((str(path.relative_to(ROOT)), principle, cls))
    if print_map:
        print("| Module | Principle | Class |")
        print("| --- | --- | --- |")
        for name, principle, cls in rows:
            print(f"| `{name}` | {principle} | {cls} |")
    if errors:
        for error in errors:
            print(f"FAIL module-principles: {error}")
        return 1
    print(f"PASS module-principles ({len(rows)} modules, "
          "principle/class vocabulary + principles.md headings)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
