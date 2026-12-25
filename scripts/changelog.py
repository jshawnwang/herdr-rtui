#!/usr/bin/env python3
"""Changelog fragments: one file per PR, assembled at release.

Why: every PR used to hand-edit the same CHANGELOG.md Unreleased top
and the same docs index sections, so parallel merges conflicted
guaranteed (refs #674/#698). Now each PR adds changelog.d/<issue>.md
(disjoint file, zero conflict), the docs "What's new" section is
generated from fragments, and only the release assembly touches
CHANGELOG.md.

Fragment format (changelog.d/README.md):
    ### Added
    - English entry (refs #123). UNVERIFIED: ...
    <!-- zh-TW -->
    ### Added
    - 繁中條目（refs #123）。UNVERIFIED: ...

No-entry escape: changelog.d/<issue>.skip.md with a reason line
(CI-only, sync, typo). Assembly deletes skip files too.

Commands:
    check [--base REF]   validate fragments + generated docs section;
                         with --base, also gate the PR diff (fragment
                         required, no direct CHANGELOG.md edit)
    docs-index [--write] regenerate What's new in docs/index*.html
                         (default: check freshness, exit 1 if stale)
    assemble --version V --date YYYY-MM-DD [--write]
                         merge Unreleased + fragments into a dated
                         release section (default: dry-run print)

Stdlib only. Exit 0 ok, 1 gate failure, 2 usage error.
"""

import argparse
import html
import re
import subprocess
import sys
from pathlib import Path

CATEGORIES = ["Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"]
ZH_CATEGORY = {
    "Added": "新增",
    "Changed": "變更",
    "Deprecated": "已棄用",
    "Removed": "已移除",
    "Fixed": "修正",
    "Security": "安全性",
}
BEGIN = "<!-- BEGIN GENERATED whats-new (scripts/changelog.py docs-index; do not hand-edit) -->"
END = "<!-- END GENERATED whats-new -->"
FRAGMENT_RE = re.compile(r"^(\d+)(\.skip)?\.md$")
# Paths that never need a fragment of their own: the fragments dir
# itself, and the vendored upstream-sync allowlist (bot PRs).
EXEMPT_PREFIXES = ("changelog.d/", "vendor/")
EXEMPT_FILES = {"Cargo.lock"}


class Fail(Exception):
    pass


def parse_entries(text, where):
    """Parse '### Category' + '- bullet' blocks -> [(cat, [bullets])]."""
    sections = []
    current = None
    for raw in text.splitlines():
        line = raw.rstrip()
        if not line.strip():
            continue
        m = re.match(r"^###\s+(\S+)\s*$", line)
        if m:
            cat = m.group(1)
            if cat not in CATEGORIES:
                raise Fail(f"{where}: unknown category {cat!r} "
                           f"(use one of {', '.join(CATEGORIES)})")
            current = (cat, [])
            sections.append(current)
            continue
        if line.startswith("#"):
            raise Fail(f"{where}: unexpected heading {line!r} "
                       "(only '### Category' allowed)")
        if line.startswith("- "):
            if current is None:
                raise Fail(f"{where}: bullet before any '### Category'")
            current[1].append(line[2:].strip())
            continue
        if line.startswith("  ") and current and current[1]:
            current[1][-1] += " " + line.strip()
            continue
        raise Fail(f"{where}: unrecognized line {line!r} "
                   "(bullets start '- ', wrap with two-space indent)")
    for cat, bullets in sections:
        if not bullets:
            raise Fail(f"{where}: '### {cat}' has no bullets")
    if not sections:
        raise Fail(f"{where}: no '### Category' section")
    return sections


def load_fragments(root):
    """Return (entries, skips): entries = [(issue, en, zh)], skips = [path]."""
    frag_dir = root / "changelog.d"
    entries, skips = [], []
    if not frag_dir.is_dir():
        raise Fail("changelog.d/ missing")
    for path in sorted(frag_dir.iterdir()):
        if path.name == "README.md":
            continue
        m = FRAGMENT_RE.match(path.name)
        if not m or not path.is_file():
            raise Fail(f"changelog.d/{path.name}: name must be "
                       "<issue>.md or <issue>.skip.md")
        issue = int(m.group(1))
        text = path.read_text(encoding="utf-8")
        if m.group(2):
            if not text.strip():
                raise Fail(f"changelog.d/{path.name}: skip file needs "
                           "a reason line")
            skips.append(path)
            continue
        parts = text.split("<!-- zh-TW -->")
        if len(parts) != 2:
            raise Fail(f"changelog.d/{path.name}: need exactly one "
                       "<!-- zh-TW --> separator (EN first, 繁中 after)")
        en = parse_entries(parts[0], f"changelog.d/{path.name} (EN)")
        zh = parse_entries(parts[1], f"changelog.d/{path.name} (zh-TW)")
        if [(c, len(b)) for c, b in en] != [(c, len(b)) for c, b in zh]:
            raise Fail(f"changelog.d/{path.name}: EN/繁中 parity — same "
                       "categories in same order, same bullet counts")
        if not any(f"#{issue}" in b for _, bullets in en for b in bullets):
            raise Fail(f"changelog.d/{path.name}: no bullet references "
                       f"#{issue} (write '(refs #{issue})')")
        entries.append((issue, en, zh))
    entries.sort(key=lambda e: e[0])
    return entries, skips


def merged(entries, lang_index):
    """Merge [(issue, en, zh)] into {category: [bullets]} in order."""
    out = {cat: [] for cat in CATEGORIES}
    for entry in entries:
        for cat, bullets in entry[lang_index]:
            for bullet in bullets:
                if bullet not in out[cat]:
                    out[cat].append(bullet)
    return {cat: b for cat, b in out.items() if b}


def md_inline(text):
    """Minimal markdown -> HTML: escape, `code`, **bold**, [t](https://…)."""
    text = html.escape(text)
    text = re.sub(r"`([^`]+)`", r"<code>\1</code>", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"\[([^\]]+)\]\((https://[^)\s]+)\)",
                  r'<a href="\2">\1</a>', text)
    return text


def generated_section(entries, lang):
    if lang == "en":
        note = ("Generated from <code>changelog.d/</code> fragments by "
                "<code>scripts/changelog.py docs-index</code> — do not "
                "hand-edit; add a fragment in your PR instead.")
        empty = "No unreleased entries yet."
        headings = {cat: cat for cat in CATEGORIES}
        grouped = merged(entries, 1)
    else:
        note = ("由 <code>scripts/changelog.py docs-index</code> 從 "
                "<code>changelog.d/</code> fragments 產生 — 請勿手改；"
                "在 PR 裡加 fragment 即可。")
        empty = "尚無未發布條目。"
        headings = ZH_CATEGORY
        grouped = merged(entries, 2)
    lines = [BEGIN, f'    <p class="muted">{note}</p>']
    if not grouped:
        lines.append(f"    <p>{empty}</p>")
    for cat, bullets in grouped.items():
        lines.append(f"    <h3>{headings[cat]}</h3>")
        lines.append("    <ul>")
        for bullet in bullets:
            lines.append(f"      <li>{md_inline(bullet)}</li>")
        lines.append("    </ul>")
    lines.append(f"    {END}")
    return "\n".join(lines)


def docs_files(root):
    return [(root / "docs" / "index.html", "en"),
            (root / "docs" / "index.zh-TW.html", "zh")]


def splice(path, section):
    text = path.read_text(encoding="utf-8")
    start = text.find(BEGIN)
    end = text.find(END)
    if start < 0 or end < 0 or end < start:
        raise Fail(f"{path.name}: generated whats-new markers missing "
                   f"(need {BEGIN!r} … {END!r})")
    # Keep the indentation of the BEGIN line's line start.
    line_start = text.rfind("\n", 0, start) + 1
    indent = text[line_start:start]
    return text[:line_start] + indent + section + text[end + len(END):]


def cmd_docs_index(root, write):
    entries, _ = load_fragments(root)
    stale = []
    for path, lang in docs_files(root):
        want = splice(path, generated_section(entries, lang))
        if path.read_text(encoding="utf-8") != want:
            stale.append(path.name)
            if write:
                path.write_text(want, encoding="utf-8")
    if stale and not write:
        raise Fail("generated What's new section stale in "
                   + ", ".join(stale)
                   + " — run: python3 scripts/changelog.py docs-index --write")
    print("docs-index: " + (f"regenerated {', '.join(stale)}" if stale
                            else "fresh"))
    return 0


def git_diff(root, base):
    """[(status, path)] for base...HEAD plus uncommitted worktree."""
    seen = {}
    # Three-dot needs a merge base; CI PR checkouts are shallow
    # merge commits with a depth-1 base fetch, so no merge base
    # exists there. Fall back to the two-dot tree diff, which on
    # a PR merge commit is exactly the PR's changes.
    proc = subprocess.run(
        ["git", "-C", str(root), "diff", "--name-status",
         f"{base}...HEAD"], capture_output=True, text=True)
    if proc.returncode != 0 and "no merge" in proc.stderr:
        proc = subprocess.run(
            ["git", "-C", str(root), "diff", "--name-status",
             base, "HEAD"], capture_output=True, text=True)
    if proc.returncode != 0:
        raise Fail(f"git diff {base}...HEAD failed: "
                   f"{proc.stderr.strip()}")
    for args in (None, ["diff", "--name-status", "HEAD"]):
        if args is not None:
            proc = subprocess.run(["git", "-C", str(root), *args],
                                  capture_output=True, text=True)
            if proc.returncode != 0:
                raise Fail(f"git {' '.join(args)} failed: "
                           f"{proc.stderr.strip()}")
        for line in proc.stdout.splitlines():
            parts = line.split("\t")
            if len(parts) >= 2:
                seen[parts[-1]] = parts[0]
    return sorted((status, path) for path, status in seen.items())


def cmd_check(root, base):
    entries, skips = load_fragments(root)
    cmd_docs_index(root, write=False)
    if base:
        changed = git_diff(root, base)
        paths = [p for _, p in changed]
        frag_touched = any(
            p.startswith("changelog.d/") and p != "changelog.d/README.md"
            and status != "D" for status, p in changed)
        frag_deleted = any(
            p.startswith("changelog.d/") and p != "changelog.d/README.md"
            and status == "D" for status, p in changed)
        if "CHANGELOG.md" in paths and not frag_deleted:
            raise Fail(
                "CHANGELOG.md edited directly — PRs add "
                "changelog.d/<issue>.md instead; only release assembly "
                "(scripts/changelog.py assemble --write, which deletes "
                "the fragments) touches CHANGELOG.md")
        nonexempt = [p for p in paths
                     if p != "CHANGELOG.md"
                     and p not in EXEMPT_FILES
                     and not p.startswith(EXEMPT_PREFIXES)]
        if nonexempt and not frag_touched and not frag_deleted:
            raise Fail(
                "no changelog fragment in this PR — add "
                "changelog.d/<issue>.md (EN + <!-- zh-TW -->), or "
                "changelog.d/<issue>.skip.md with a reason. "
                f"Changed: {', '.join(nonexempt[:8])}"
                + (" …" if len(nonexempt) > 8 else ""))
    print(f"changelog check: PASS ({len(entries)} fragment(s), "
          f"{len(skips)} skip(s)"
          + (f", base {base}" if base else "") + ")")
    return 0


def parse_unreleased(text):
    """Split CHANGELOG into (head, unreleased_entries, rest)."""
    m = re.search(r"^## Unreleased\s*$", text, re.M)
    if not m:
        raise Fail("CHANGELOG.md: no '## Unreleased' section")
    rest_start = re.search(r"^## ", text[m.end():], re.M)
    if rest_start:
        body = text[m.end():m.end() + rest_start.start()]
        rest = text[m.end() + rest_start.start():]
    else:
        body, rest = text[m.end():], ""
    entries = []
    if body.strip():
        # Existing Unreleased may repeat categories; merge them.
        grouped = {}
        for cat, bullets in parse_entries(body, "CHANGELOG Unreleased"):
            grouped.setdefault(cat, []).extend(bullets)
        entries = [(0, [(c, b) for c, b in grouped.items()], [])]
    return text[:m.start()], entries, rest


def cmd_assemble(root, version, date, write):
    if not re.fullmatch(r"\d+\.\d+\.\d+([-.+][0-9A-Za-z.-]+)?", version):
        raise Fail(f"bad version {version!r}")
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", date):
        raise Fail(f"bad date {date!r} (want YYYY-MM-DD)")
    changelog = root / "CHANGELOG.md"
    text = changelog.read_text(encoding="utf-8")
    if re.search(rf"^## {re.escape(version)}(\s|—|-)", text, re.M):
        raise Fail(f"CHANGELOG.md already has a {version} section")
    head, existing, rest = parse_unreleased(text)
    entries, skips = load_fragments(root)
    grouped = merged(existing + entries, 1)
    if not grouped:
        raise Fail("nothing to assemble: Unreleased empty and no fragments")
    section = [f"## {version} — {date}", ""]
    for cat, bullets in grouped.items():
        section.append(f"### {cat}")
        section.extend(f"- {b}" for b in bullets)
        section.append("")
    new_text = (head + "## Unreleased\n\n" + "\n".join(section)
                + ("\n" + rest if rest and not rest.startswith("\n")
                   else rest))
    if not write:
        print("\n".join(section))
        print(f"(dry-run: {len(entries)} fragment(s) + "
              f"{len(skips)} skip(s) would be deleted; "
              "re-run with --write)")
        return 0
    changelog.write_text(new_text, encoding="utf-8")
    for issue, _, _ in entries:
        (root / "changelog.d" / f"{issue}.md").unlink()
    for path in skips:
        path.unlink()
    cmd_docs_index(root, write=True)
    print(f"assemble: CHANGELOG.md {version} — {date} written, "
          f"{len(entries)} fragment(s) + {len(skips)} skip(s) deleted, "
          "Unreleased reset, docs What's new regenerated")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path,
                        default=Path(__file__).resolve().parent.parent)
    sub = parser.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("check")
    p.add_argument("--base", help="git ref for the PR-diff gate")
    p = sub.add_parser("docs-index")
    p.add_argument("--write", action="store_true")
    p = sub.add_parser("assemble")
    p.add_argument("--version", required=True)
    p.add_argument("--date", required=True)
    p.add_argument("--write", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.cmd == "check":
            return cmd_check(args.root, args.base)
        if args.cmd == "docs-index":
            return cmd_docs_index(args.root, args.write)
        return cmd_assemble(args.root, args.version, args.date, args.write)
    except Fail as exc:
        print(f"changelog: FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
