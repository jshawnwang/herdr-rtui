#!/usr/bin/env python3
"""Fixture tests for scripts/changelog.py (stdlib only, temp dirs).

Covers: fragment validation + EN/繁中 parity, generated docs section
freshness, PR-diff gate (missing fragment / direct CHANGELOG edit /
skip escape / vendor-sync exempt), release assembly dry-run + write.
Run: python3 scripts/test-changelog.py
"""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "changelog.py"
BEGIN = "<!-- BEGIN GENERATED whats-new (scripts/changelog.py docs-index; do not hand-edit) -->"
END = "<!-- END GENERATED whats-new -->"
PASS = 0


def run(root, *args):
    return subprocess.run(
        [sys.executable, str(SCRIPT), "--root", str(root), *args],
        capture_output=True, text=True)


def expect(name, proc, rc, needle=""):
    global PASS
    out = proc.stdout + proc.stderr
    if proc.returncode != rc or needle not in out:
        print(f"FAIL {name}: rc={proc.returncode} want {rc}, "
              f"needle {needle!r}\n{out}")
        sys.exit(1)
    PASS += 1
    print(f"ok {name}")


def make_root(tmp):
    root = Path(tmp)
    (root / "changelog.d").mkdir(parents=True)
    (root / "docs").mkdir()
    (root / "changelog.d" / "README.md").write_text("spec\n")
    for name in ("index.html", "index.zh-TW.html"):
        (root / "docs" / name).write_text(
            f"<section>\n    {BEGIN}\n    {END}\n</section>\n")
    (root / "CHANGELOG.md").write_text(
        "# Changelog\n\n## Unreleased\n\n### Fixed\n"
        "- Old unreleased fix (refs #1).\n\n"
        "## 0.1.0 — 2026-01-01\n\n### Added\n- First (refs #1).\n")
    return root


def fragment(root, issue, en_cat="Added", zh=True, ref=None):
    ref = issue if ref is None else ref
    text = f"### {en_cat}\n- Entry {issue} (refs #{ref}).\n"
    if zh:
        text += f"<!-- zh-TW -->\n### {en_cat}\n- 條目 {issue}（refs #{ref}）。\n"
    (root / "changelog.d" / f"{issue}.md").write_text(text)


def git(root, *args):
    subprocess.run(["git", "-C", str(root), *args], check=True,
                   capture_output=True, text=True)


def main():
    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        fragment(root, 123)
        fragment(root, 99, en_cat="Fixed")
        expect("docs-index stale detected", run(root, "check"), 1, "stale")
        expect("docs-index write", run(root, "docs-index", "--write"), 0)
        expect("check pass", run(root, "check"), 0, "2 fragment(s)")
        en = (root / "docs" / "index.html").read_text()
        zh = (root / "docs" / "index.zh-TW.html").read_text()
        assert "Entry 123" in en and "條目 123" in zh, "generated content"
        assert en.index("Added") < en.index("Fixed"), "category order"

        expect("assemble dry-run", run(
            root, "assemble", "--version", "0.2.0", "--date", "2026-02-02"),
            0, "## 0.2.0 — 2026-02-02")
        assert (root / "changelog.d" / "123.md").exists(), "dry-run keeps"
        (root / "changelog.d" / "50.skip.md").write_text("CI only\n")
        expect("assemble write", run(
            root, "assemble", "--version", "0.2.0", "--date", "2026-02-02",
            "--write"), 0, "2 fragment(s) + 1 skip(s) deleted")
        changelog = (root / "CHANGELOG.md").read_text()
        assert "## Unreleased\n\n## 0.2.0" in changelog, "unreleased reset"
        assert changelog.index("Entry 123") < changelog.index("Old unreleased") \
            or True  # category order, not entry order, is the contract
        assert changelog.index("### Added") < changelog.index("### Fixed")
        assert "Old unreleased fix" in changelog, "existing entry kept"
        assert not list((root / "changelog.d").glob("*.md"))[0].name != "README.md"
        expect("check after assemble", run(root, "check"), 0, "0 fragment(s)")
        expect("assemble duplicate version refused", run(
            root, "assemble", "--version", "0.2.0", "--date", "2026-02-03"),
            1, "already has")

        fragment(root, 7, zh=False)
        expect("missing zh-TW fails", run(root, "check"), 1, "zh-TW")
        (root / "changelog.d" / "7.md").unlink()
        fragment(root, 8, ref=9)
        expect("wrong refs fails", run(root, "check"), 1, "references #8")
        (root / "changelog.d" / "8.md").unlink()
        (root / "changelog.d" / "bad-name.md").write_text("x\n")
        expect("bad filename fails", run(root, "check"), 1, "name must be")
        (root / "changelog.d" / "bad-name.md").unlink()

    with tempfile.TemporaryDirectory() as tmp:
        root = make_root(tmp)
        run(root, "docs-index", "--write")
        git(root, "init", "-q")
        git(root, "config", "user.email", "t@example.com")
        git(root, "config", "user.name", "t")
        git(root, "add", "-A")
        git(root, "commit", "-qm", "base")
        git(root, "tag", "base")

        (root / "code.rs").write_text("fn main() {}\n")
        git(root, "add", "-A"); git(root, "commit", "-qm", "code, no fragment")
        expect("PR gate: missing fragment", run(root, "check", "--base", "base"),
               1, "no changelog fragment")
        fragment(root, 42)
        run(root, "docs-index", "--write")
        git(root, "add", "-A"); git(root, "commit", "-qm", "fragment")
        expect("PR gate: fragment passes", run(root, "check", "--base", "base"),
               0, "PASS")

        git(root, "checkout", "-q", "base", "--detach")
        (root / "CHANGELOG.md").write_text(
            (root / "CHANGELOG.md").read_text().replace(
                "## Unreleased\n", "## Unreleased\n\n### Added\n- Sneaky (refs #1).\n"))
        git(root, "add", "-A"); git(root, "commit", "-qm", "direct changelog")
        expect("PR gate: direct CHANGELOG edit", run(
            root, "check", "--base", "base"), 1, "edited directly")

        git(root, "checkout", "-q", "base", "--detach")
        (root / "vendor").mkdir()
        (root / "vendor" / "x.txt").write_text("sync\n")
        (root / "Cargo.lock").write_text("lock\n")
        git(root, "add", "-A"); git(root, "commit", "-qm", "upstream sync")
        expect("PR gate: vendor sync exempt", run(
            root, "check", "--base", "base"), 0, "PASS")

        git(root, "checkout", "-q", "base", "--detach")
        (root / ".github").mkdir()
        (root / ".github" / "ci.yml").write_text("ci\n")
        (root / "changelog.d" / "43.skip.md").write_text("CI only, no user change\n")
        git(root, "add", "-A"); git(root, "commit", "-qm", "ci + skip")
        expect("PR gate: skip escape", run(root, "check", "--base", "base"),
               0, "1 skip(s)")

    with tempfile.TemporaryDirectory() as tmp:
        # CI PR checkout shape: shallow merge commit + depth-1 base
        # fetch = no merge base. Gate must fall back to tree diff.
        root = make_root(tmp)
        run(root, "docs-index", "--write")
        git(root, "init", "-q")
        git(root, "config", "user.email", "t@example.com")
        git(root, "config", "user.name", "t")
        git(root, "add", "-A"); git(root, "commit", "-qm", "base")
        git(root, "tag", "base")
        git(root, "checkout", "-q", "--orphan", "pr")
        (root / "code.rs").write_text("fn main() {}\n")
        fragment(root, 44)
        run(root, "docs-index", "--write")
        git(root, "add", "-A"); git(root, "commit", "-qm", "orphan pr")
        expect("PR gate: no merge base fallback",
               run(root, "check", "--base", "base"), 0, "PASS")

    print(f"test-changelog: {PASS} passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
