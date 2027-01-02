#!/usr/bin/env python3
"""Self-review: real-run herdr-rtui and flag nonsense a human would spot.

Demo-good is not good. This runs the actual binary (CLI, --check,
--snapshot, every mod), then checks the output and the docs for the
class of defect that kept shipping: demo passed off as real, blank mod
strip, text truncated mid-word against a border, stale version/count
claims, broken local links, gallery drift.

Usage:
  python3 scripts/self-review.py [--build] [--json] [--out DIR]
                                 [--bin PATH] [--skip-mods]

Exit 0 = no FAIL, 1 = FAIL found, 2 = could not run.
WARNs are nonsense a human should judge; FAILs block a PR/release.
Snapshots are written to --out (default: a temp dir, printed).
See docs/self-review.md for the flow around this script.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
results = []  # (level, check, detail)  level: PASS | WARN | FAIL


def report(level, check, detail=""):
    results.append((level, check, detail))


def run(cmd, timeout=60, env=None):
    try:
        p = subprocess.run(cmd, cwd=ROOT, capture_output=True,
                           text=True, timeout=timeout, env=env)
        return p.returncode, p.stdout, p.stderr
    except (OSError, subprocess.TimeoutExpired) as e:
        return -1, "", str(e)


def isolated_env(home):
    """Temp HOME/config + no hc on PATH (#75/#90 checks)."""
    env = dict(os.environ)
    env.update({
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(home / ".config"),
        "XDG_RUNTIME_DIR": str(home),
        "HERDR_RTUI_HOME": str(home / "rtui"),
        "HERDR_APP_HOME": str(home / "app"),
        "PATH": "/nonexistent",
        "SHELL": "/bin/sh",
    })
    for var in ("HC_BIN", "HC_SOCKET", "HC_SESSION"):
        env.pop(var, None)
    return env


def read(rel):
    p = ROOT / rel
    return p.read_text(encoding="utf-8", errors="replace") if p.exists() else ""


# ---------------------------------------------------------------- checks

def check_cli(binary):
    rc, out, _ = run([binary, "--version"])
    cargo = re.search(r'^version\s*=\s*"([^"]+)"', read("Cargo.toml"), re.M)
    version = cargo.group(1) if cargo else "?"
    if rc == 0 and version in out:
        report("PASS", "cli/version", out.strip())
    else:
        report("FAIL", "cli/version",
               f"--version rc={rc} {out.strip()!r}, Cargo.toml says {version}")

    rc, out, _ = run([binary, "--help"])
    missing = [f for f in ("--demo", "--check", "--snapshot", "--mod",
                           "--install-mod", "--list-mods")
               if f not in out]
    report("PASS" if rc == 0 and not missing else "FAIL", "cli/help",
           f"rc={rc}" + (f" missing {missing}" if missing else ""))

    rc, _, _ = run([binary, "--definitely-not-a-flag"])
    report("PASS" if rc != 0 else "FAIL", "cli/unknown-flag",
           f"unknown flag exit {rc} (must be nonzero)")
    return version


def check_demo_labelled(binary, outdir):
    rc, snap, _ = run([binary, "--snapshot", "--demo", "--no-config"])
    (outdir / "snapshot-demo.txt").write_text(snap)
    if rc != 0 or not snap.strip():
        report("FAIL", "demo/snapshot", f"rc={rc}, empty={not snap.strip()}")
        return ""
    labelled = "demo" in snap.lower()
    report("PASS" if labelled else "FAIL", "demo/labelled",
           "demo snapshot says demo" if labelled
           else "demo snapshot never says demo — fake data unlabelled")

    # try.html: a --demo spawn must not be sold as real, and a REAL
    # claim must not spawn --demo. (The unkernel incident.)
    try_html = read("docs/try.html")
    spawns_demo = "--demo" in try_html
    claims_real = bool(re.search(r"REAL (hc|shell|binary)", try_html))
    if spawns_demo and claims_real:
        report("FAIL", "demo/try-page",
               "try.html claims REAL but spawns --demo")
    elif spawns_demo:
        report("WARN", "demo/try-page",
               "try.html real-binary path still runs --demo data")
    else:
        report("PASS", "demo/try-page", "no --demo spawn on try page")

    # Mod picker (#175): try page must hint prefix+m so unkernel
    # users can choose an example mod without shell typing.
    report("PASS" if "Ctrl+B m" in try_html and "mod picker" in try_html
           else "FAIL", "demo/try-picker-hint",
           "try.html hints Ctrl+B m mod picker"
           if "Ctrl+B m" in try_html else "try.html lacks mod picker hint")

    # Homepage promotion (#183): both index pages lead with the
    # unkernel try path + clock showcase, EN/zh-TW parity.
    home_missing = []
    for rel in ("docs/index.html", "docs/index.zh-TW.html"):
        text = read(rel)
        for needle in ('href="try.html"',
                       "assets/gallery/braille-clock.png", "Ctrl+B m"):
            if needle not in text:
                home_missing.append(f"{rel}: no {needle}")
    report("PASS" if not home_missing else "FAIL", "demo/homepage-try",
           "both homepages link try + clock image + Ctrl+B m"
           if not home_missing else "; ".join(home_missing))

    # Try page must track the dev build, not formal latest,
    # and show which version it bundled. (Human asked why the
    # browser try still had the old placeholder: it fetched
    # releases/latest while fixes were only in dev.)
    pages_yml = read(".github/workflows/pages.yml")
    dev_asset = "releases/download/dev/herdr-rtui-dev-aarch64" in pages_yml
    version_shown = "try/version.txt" in pages_yml and "try-version" in try_html
    if dev_asset and version_shown:
        report("PASS", "demo/try-dev", "try page fetches dev aarch64 + shows version")
    else:
        report("FAIL", "demo/try-dev",
               "try page not on dev build / version not shown "
               f"(dev_asset={dev_asset} version_shown={version_shown})")

    # Linux bundle must be the fork hc (sharing/Tailscale are
    # fork features), pinned immutable per-commit, never the
    # rolling `dev` release: commit, dev-<short12> tag in both
    # Linux URLs, and both sha256 present and consistent.
    bundle = read("scripts/bundle-hc.sh")
    fork_commit = re.search(r'HC_FORK_COMMIT="([0-9a-f]{40})"', bundle)
    bundle_bad = []
    if not fork_commit:
        bundle_bad.append("no HC_FORK_COMMIT")
    else:
        tag = "dev-" + fork_commit.group(1)[:12]
        if bundle.count(f"herdr-core/releases/download/{tag}/") != 2:
            bundle_bad.append(f"Linux URLs not both pinned {tag}")
    if "herdr-core/releases/download/dev/" in bundle:
        bundle_bad.append("rolling dev pin")
    if "releases.herdr.dev/core" in bundle.split("aarch64-apple-darwin")[0]:
        bundle_bad.append("Linux still official core")
    report("PASS" if not bundle_bad else "FAIL", "bundle/fork-hc-pin",
           "Linux bundles fork hc, immutable per-commit pin"
           if not bundle_bad else "; ".join(bundle_bad))

    # Distro picker (#205): BusyBox default + Alpine/Debian choices
    # must stay wired end to end — radio values, same-origin erofs
    # URLs passed as createKernel distro, honest sizes, no-network
    # honesty, and Pages fetching both images verified against
    # distros.json for the exact SDK version try.html pins. A picker
    # whose images 404 (or drift from the SDK) is a broken promise.
    sdk = re.search(r"unkernel@([0-9A-Za-z.-]+)/dist/web\.mjs", try_html)
    picker_missing = [n for n in (
        'name="distro" value="busybox" checked',
        'name="distro" value="alpine"',
        'name="distro" value="debian"',
        "try/alpine.erofs", "try/debian.erofs",
        "distro:distro.url", "3.86 MiB", "74.2 MiB",
        "Networking is off",
    ) if n not in try_html]
    pages_missing = [n for n in (
        "distros.json", '"alpine", "debian"', "sha256",
    ) if n not in pages_yml]
    if not sdk or sdk.group(1) not in pages_yml:
        pages_missing.append("pinned SDK version")
    report("PASS" if not picker_missing and not pages_missing
           else "FAIL", "demo/try-distro-picker",
           "try page BusyBox/Alpine/Debian picker wired + Pages "
           "fetches SHA-verified images for the pinned SDK"
           if not picker_missing and not pages_missing else
           f"picker missing {picker_missing}, pages missing {pages_missing}")

    # Tailscale spike (#338): opt-in only, ephemeral, keys memory-only.
    # Default launch must pass no net; joining must be an explicit
    # checkbox, state must never touch localStorage/IndexedDB, and
    # disconnect must logout + drop state. Failure stays visible.
    ts_missing = [n for n in (
        'id="ts-join"', "ephemeral:true", "onTailscale:tsOnEvent",
        "tsVm?.tailscale?.logout()", "tsState=null",
        "wisp.invalid", "login needed", "failed ·",
        "UNVERIFIED until tested", 'id="ts-auth-url"',
        "could not reach the Tailscale control plane",
        "approval seen, waiting for live node",
        "TS_WHOIS_PORT=7421", "allow_devices works", "shell ready \\u00b7 unkernel",
    ) if n not in try_html]
    if "localStorage.setItem('kw.tailscale'" in try_html or \
            "indexedDB" in try_html.split("ts-join")[1].split("</fieldset>")[0].replace(
                "never localStorage/IndexedDB", ""):
        ts_missing.append("tailscale state persisted")
    if 'id="ts-join" checked' in try_html:
        ts_missing.append("tailscale on by default")
    report("PASS" if not ts_missing else "FAIL", "demo/try-tailscale",
           "try tailscale opt-in ephemeral, memory-only keys, "
           "logout cleanup, failure visible"
           if not ts_missing else f"tailscale missing {ts_missing}")
    # Status honesty (#229): try page must not claim REAL hc before
    # the boot check passes — neutral "waiting for boot check" first,
    # REAL status only after the shell reports "Shell ready (", an
    # explicit failure status on "HC FAILED", and the bounded visible
    # setup retry for transient first-boot I/O errors.
    real_at = try_html.find("status.textContent='REAL hc")
    ready_at = try_html.find("tail.includes('Shell ready (')")
    honesty_missing = [n for n in (
        "waiting for boot check", "HC FAILED", "setup attempt",
        "bootState==='booting'",
    ) if n not in try_html]
    if not (0 <= ready_at < real_at):
        honesty_missing.append("REAL status gated on Shell ready")
    report("PASS" if not honesty_missing else "FAIL",
           "demo/try-status-honesty",
           "try status claims REAL hc only after Shell ready; "
           "HC FAILED shows failure; setup retry bounded+visible"
           if not honesty_missing else
           f"status honesty missing {honesty_missing}")

    # BusyBox permission + clock (owner report 2026-12-14): the
    # mounted /work/herdr-rtui arrives 0644, so ./herdr-rtui was
    # Permission denied while the PATH wrapper worked, and the
    # mod picker was empty because bundled discovery looks next
    # to the real binary (/tmp/bin/mods), never the cwd. Boot
    # must chmod the /work copies, copy the one clock mod next
    # to the binary, and prove both in the boot output.
    clock_missing = [n for n in (
        "chmod +x /tmp/bin/herdr-rtui-real /tmp/bin/hc "
        "/work/herdr-rtui /work/hc",
        "cp -r /work/mods/braille-clock /work/mods/paint-clock "
        "/work/mods/gameboy "
        "/tmp/bin/mods/",
        "[ -x /work/herdr-rtui ]",
        "mods/braille-clock",
        "herdr-rtui --list-mods",
        "./herdr-rtui --version",
        "two clock examples side by side: "
        "braille-clock + paint-clock, plus the gameboy "
        "killer demo",
        "mods.gameboy=gameboy",
        "o+345",
        "LongLink",
    ) if n not in try_html]
    # Two clock examples sit side by side in gallery + mods
    # README (owner: keep both clocks, put them closer).
    for rel in ("docs/gallery.html", "mods/README.md"):
        text = read(rel)
        b_at, p_at = text.find("braille-clock"), text.find("paint-clock")
        between = text[b_at:p_at] if 0 <= b_at < p_at else "?"
        if between.count("\n") != 1:
            clock_missing.append(f"{rel}: clocks not adjacent")
    report("PASS" if not clock_missing else "FAIL",
           "demo/try-clock-permission",
           "try boot chmods /work binaries, copies both clock "
           "examples next to the real binary, proves "
           "./herdr-rtui + --list-mods in boot output"
           if not clock_missing else
           f"try clock/permission missing {clock_missing}")

    # Report issue button beside Launch (owner 2026-12-14): try
    # users report what was not expected via a prefilled GitHub
    # new-issue form in a new tab (shell not lost), page-visible
    # context only (distro, try version, status).
    report_missing = [n for n in (
        'id="launch"', 'id="report-issue"', ">Report issue<",
        "github.com/jshawnwang/herdr-rtui/issues/new?title=",
        "[try] unexpected: ", "What I expected",
        "window.open(url,'_blank','noopener')",
    ) if n not in try_html]
    if not (0 <= try_html.find('id="launch"')
            < try_html.find('id="report-issue"')):
        report_missing.append("report button not beside launch")
    report("PASS" if not report_missing else "FAIL",
           "demo/try-report-issue",
           "try page Report issue button beside Launch opens "
           "prefilled new-issue form in a new tab"
           if not report_missing else
           f"try report-issue missing {report_missing}")
    # Dev version must name its PR and be a prerelease of the
    # NEXT patch (<next-patch>-pr<PR>-<MMDDHHMM>, e.g. last
    # release 0.2.9 -> 0.2.10-pr111-12122229): semver sorts
    # 0.2.9-pr... BEFORE released 0.2.9, so stamping the
    # released base is wrong. PR resolved from the HEAD commit
    # via the API (refs #751), g<shortsha> for a direct commit,
    # never pr0 and never the issue number as the PR.
    release_yml = read(".github/workflows/release.yml")
    stamp_rc, stamp_out, stamp_err = run(
        ["sh", "scripts/test-dev-stamp.sh"])
    if 'patch=$((10#$patch + 1))' in release_yml \
            and "commits/${HEAD_SHA}/pulls" in release_yml \
            and "pull-requests: read" in release_yml \
            and "scripts/dev-stamp.sh" in release_yml \
            and 'pr="${pr:-0}"' not in release_yml \
            and stamp_rc == 0:
        report("PASS", "dev/version-pr",
               "dev version = next-patch prerelease, PR from commit "
               "lookup, g<shortsha> direct, never pr0 "
               f"({stamp_out.strip().splitlines()[-1] if stamp_out.strip() else 'stamp cases pass'})")
    else:
        report("FAIL", "dev/version-pr",
               "release.yml/dev-stamp.sh lost next-patch pr<PR>/"
               f"g<shortsha> stamp (test rc={stamp_rc} {stamp_err.strip()})")

    # No dev Android (refs #415): APK builds only on v* tags +
    # manual dispatch; dev musl (x86_64 + aarch64) unchanged.
    android_yml = read(".github/workflows/android.yml")
    android_triggers = "pull_request" not in android_yml \
        and "branches: [main]" not in android_yml \
        and 'tags: ["v*"]' in android_yml \
        and "workflow_dispatch" in android_yml
    if android_triggers:
        report("PASS", "dev/no-dev-android",
               "Android on v* + manual dispatch only, no dev/PR APK")
    else:
        report("FAIL", "dev/no-dev-android",
               "android.yml triggers regressed to dev/PR builds")

    # Dev glibc desktop default (refs #839): rolling dev
    # x86_64 is the AlmaLinux 8 glibc desktop build (HUD
    # auto-on), aarch64 musl + windows ride along, Android
    # stays musl/no dev APK, publish script stub-verified
    # (gnu default uploaded, stale x86 musl deleted).
    publish_rc, publish_out, publish_err = run(
        ["sh", "scripts/test-publish-dev-release.sh"])
    desktop_yml = read(".github/workflows/desktop-daemon.yml")
    dev_glibc_ok = (
        '"target":"x86_64-unknown-linux-gnu","archive":"tar.gz","desktop":true,"container":"almalinux:8"'
        in release_yml
        and '"target":"aarch64-unknown-linux-musl"' in release_yml
        and "herdr-rtui-dev-x86_64-unknown-linux-gnu.tar.gz" in release_yml
        and "herdr-rtui-dev-x86_64-unknown-linux-musl" not in release_yml
        and "--features herdr-rtui/desktop" in release_yml
        and "GLIBC_2.28" in release_yml
        and "--no-desktop" in desktop_yml
        and publish_rc == 0)
    report("PASS" if dev_glibc_ok else "FAIL",
           "dev/glibc-desktop-default",
           "dev x86_64 = AlmaLinux 8 glibc desktop (HUD auto-on), "
           "aarch64 musl + windows kept, publish stub PASS"
           if dev_glibc_ok else
           f"dev glibc desktop wiring regressed (publish rc={publish_rc} "
           f"{publish_err.strip()})")

    # Sidebar hide/show (Ctrl+B b / show_sidebar): the
    # --no-sidebar frame must have no spaces/machines column
    # and still show the terminal pane full width. (A human
    # asked how to hide it; the toggle only existed in the
    # legacy-hotkeys mod, so the default mod could not.)
    rc, hidden, _ = run([binary, "--snapshot", "--demo",
                         "--no-config", "--no-sidebar"])
    (outdir / "snapshot-no-sidebar.txt").write_text(hidden)
    if rc == 0 and "spaces" not in hidden and "machines" not in hidden \
            and "claude" in hidden and "t1" in hidden:
        report("PASS", "frame/sidebar-hidden",
               "--no-sidebar frame has no sidebar, terminal full width")
    else:
        report("FAIL", "frame/sidebar-hidden",
               f"--no-sidebar rc={rc}, sidebar still drawn or terminal missing")
    rc, out, _ = run([binary, "--help"])
    if "Ctrl+B b" in out and "--no-sidebar" in out:
        report("PASS", "cli/sidebar-toggle-help",
               "help documents Ctrl+B b + --no-sidebar")
    else:
        report("FAIL", "cli/sidebar-toggle-help",
               "help does not document the sidebar toggle")
    return snap


def check_frame_nonsense(snap, label):
    lines = snap.splitlines()
    # Truncation: text jammed against a border with no space/ellipsis
    # means a word was cut mid-way, e.g. "working (│", "blocked (d│".
    cut = []
    # Last line is the status bar: \u2502 is its segment
    # separator (pill/hints/count/detail), not a border cut.
    for i, line in enumerate(lines[:-1]):
        for m in re.finditer(r"[A-Za-z0-9(][│┤╮╯]", line):
            cut.append(f"L{i + 1}: ...{line[max(0, m.start() - 18):m.end()]}")
    if cut:
        report("WARN", f"frame/truncation[{label}]",
               f"{len(cut)} line(s) cut against border, no ellipsis: "
               + "; ".join(cut[:3]))
    else:
        report("PASS", f"frame/truncation[{label}]", "no mid-word cuts")

    # PS1, not placeholder (#96): a normal shell shows
    # "$ " / "# " / "user@host:~$ " and typed text after it.
    # "type command, Enter send" is nonsense a human spotted.
    if "type command" in snap or "type command" in read("docs/try.html"):
        report("FAIL", f"frame/ps1-prompt[{label}]",
               "'type command, Enter send' placeholder instead of PS1")
    elif any(re.search(r"[#$%]\s*(│\s*)?$", l) for l in lines):
        report("PASS", f"frame/ps1-prompt[{label}]",
               "shell PS1 prompt, no placeholder")
    else:
        report("WARN", f"frame/ps1-prompt[{label}]",
               "no PS1 prompt line ($/#) found in frame")

    # Real tabs, not labels (#97): a switchable tab in
    # the bar, and the old fake terminals/mods/layouts
    # labels must be gone. (herdr-app has tabs; we must too.)
    bar = lines[0] if lines else ""
    # Variant 2 (#409): main unnumbered anchored right
    # beside the marker, pins numbered left, + after brand (#487).
    # Main reads full t-id·host·pane identity (#627) and
    # carries no close × (#646); a caps tab is the other
    # real-tab shape. Either proves tabs, not labels.
    real_tab = (
        re.search(r"╭ (?:\d+ )?\S+ ?╮", bar)
        or re.search(r"⚑ t\d+·\S+·\S+", bar)
    )
    if real_tab and bar.startswith(">_ +") and "layouts" not in bar:
        report("PASS", f"frame/real-tabs[{label}]",
               "switchable tab/main identity in bar, no label tabs")
    else:
        report("FAIL", f"frame/real-tabs[{label}]",
               f"tab bar is labels, not real tabs: {bar.strip()[:70]}")

    # Agent marker + hierarchy (refs #349/#551/#768): agent
    # panes show ◆ in the sidebar icon cell (colour =
    # status), the plain idle shell collapses into the
    # ○ count on its space row, names not
    # ellipsized away, one icon per line: machine/space
    # lines carry only the fold marker (no @, no
    # aggregate status symbol).
    if "◆ claude" in snap and "◆ codex" in snap \
            and "\u25be scratch ○" in snap and "○ shell" not in snap \
            and "\u25be local" in snap and "local (3)" not in snap \
            and "○ shell idle" not in snap \
            and "@ local" not in snap and "@ this machine" not in snap \
            and "[working]" not in snap:
        report("PASS", f"frame/status-machines[{label}]",
               "agent ◆ + shell symbol + machine hierarchy row visible, names fit")
    else:
        report("FAIL", f"frame/status-machines[{label}]",
               "status badge or machine hierarchy row missing from frame")

    # Sidebar hierarchy machine -> spaces -> panes
    # (refs #349): machine row before its spaces, spaces
    # before their panes, no separate machines section
    # below and no terminals section.
    order = [snap.find(x) for x in
             ("\u25be local", "\u25be herdr-rtui",
              "◆ claude", "◆ codex", "\u25be scratch ○")]
    if (all(i >= 0 for i in order) and order == sorted(order)
            and "machines —" not in snap
            and "— terminals" not in snap):
        report("PASS", f"frame/spaces-machines[{label}]",
               "machine > spaces > panes hierarchy, no flat sections")
    else:
        report("FAIL", f"frame/spaces-machines[{label}]",
               "sidebar hierarchy order wrong or flat section back")

    # Sidebar fold markers (refs #311/#349): expanded
    # machine and space rows show \u25be as their one icon.
    if "\u25be local" in snap and "  \u25be herdr-rtui" in snap and "herdr-rtui (2)" not in snap:
        report("PASS", f"frame/space-fold-marker[{label}]",
               "expanded machine/space show fold marker, no count")
    else:
        report("FAIL", f"frame/space-fold-marker[{label}]",
               "machine/space fold marker missing from sidebar")

    # #314/#351: far-left/far-right/bottom outer edges
    # borderless in the pane frame (rows between tab bar
    # and status bar) — the bottom row is reclaimed
    # interior, not a border line above the status bar;
    # internal divider still present.
    frame = lines[1:-1]
    width = max((len(l) for l in lines), default=0)
    edge_bad = [l for l in frame
                if l[:1] in "│┃╭╰├"
                or l.ljust(width)[-1:] in "│┃╮╯┤"]
    bottom = frame[-1] if frame else ""
    bottom_bad = "───" in bottom or "╰" in bottom or "╯" in bottom
    # Internal divider glows heavy ┃ (#398); │ also ok.
    if frame and not edge_bad and not bottom_bad and any("┃" in l or "│" in l for l in frame):
        report("PASS", f"frame/outer-edges[{label}]",
               "outer edges borderless incl. bottom row reclaimed, internal divider intact")
    else:
        report("FAIL", f"frame/outer-edges[{label}]",
               f"border glyph on outer edge: {edge_bad[:2]}")
    # M1 clickable chrome (refs #301/#487): merged top
    # row — pane icons in the tab row, + after brand,
    # no machines header, tree/content from row 1;
    # status only menu/sidebar touch targets before CM
    # (refs #446), no bracket buttons.
    bar_row = lines[0] if lines else ""
    first_row = lines[1] if len(lines) > 1 else ""
    status_row = lines[-1] if lines else ""
    chrome_ok = (
        re.search(r"t\d+·\S+·\S+ [\u25a6\u25a4\u25a1] \| - \u2197 \u00d7", bar_row)
        and "\u2691" in bar_row
        and bar_row.startswith(">_ +")
        and "machines" not in snap
        and "\u25be local" in first_row
        and " \u2261   \u25c0  CM" in status_row
        and "[ Report" not in snap and "[report]" not in snap
    )
    if chrome_ok:
        report("PASS", f"frame/click-bar[{label}]",
               "merged row icons, tab +/x, status icons, no brackets")
    else:
        report("FAIL", f"frame/click-bar[{label}]",
               f"chrome symbols missing: bar={bar_row[:60]!r} status={status_row[-24:]!r}")
    interior = frame
    blank = [l for l in interior
             if re.fullmatch(r"[│\s┬┴├┤─╭╮╰╯]*", l)]
    if interior and len(blank) / len(interior) > 0.5:
        report("WARN", f"frame/blank-pane[{label}]",
               f"{len(blank)}/{len(interior)} interior rows blank — "
               "pane mostly empty at default size")
    else:
        report("PASS", f"frame/blank-pane[{label}]",
               f"{len(blank)}/{len(interior)} blank rows")


def check_no_mod_default(snap, label):
    """#195 default frame: no mod strip/pane; terminal
    content starts on row 1 (merged header, #487)."""
    lines = snap.splitlines()
    top = lines[1] if len(lines) > 1 else ""
    if "mod:" not in snap and "(demo output" in top:
        report("PASS", f"frame/no-mod-default[{label}]",
               "sidebar + terminal full height, no mod pane")
    else:
        report("FAIL", f"frame/no-mod-default[{label}]",
               f"mod pane in default frame or terminal not on top: {top[:60]}")


def check_check_output(binary, outdir):
    rc, out, _ = run([binary, "--check", "--demo", "--no-config"])
    (outdir / "check-demo.txt").write_text(out)
    report("PASS" if rc == 0 else "FAIL", "check/exit", f"--check rc={rc}")
    nums = [int(n) for n in re.findall(r"^  (\d+)\. ", out, re.M)]
    if nums and nums != list(range(1, len(nums) + 1)):
        report("WARN", "check/numbering",
               f"next-steps numbering is {nums}, not 1..{len(nums)}")
    else:
        report("PASS", "check/numbering", f"steps {nums}")
    # Bad config color (#84): must be a --check error with
    # nonzero exit, and --snapshot must render, not panic.
    bad = outdir / "bad-color.json"
    bad.write_text('{"colors":{"accent":"#12345é"}}', encoding="utf-8")
    rc, out, _ = run([binary, "--check", "--demo", "--config", str(bad)])
    rc2, snap, _ = run([binary, "--snapshot", "--demo", "--config", str(bad)])
    ok = rc != 0 and "colors.accent" in out and rc2 == 0 and snap.strip()
    report("PASS" if ok else "FAIL", "check/bad-color",
           f"--check rc={rc} reports colors.accent, --snapshot rc={rc2}")


def check_install_and_no_hc(binary, outdir):
    """#75 install roundtrip + #90 no-hc diagnosis, real binary
    with a temp HOME and no hc on PATH."""
    home = outdir / "fake-home"
    env = isolated_env(home)
    src = outdir / "hello-mod"
    src.mkdir(parents=True, exist_ok=True)
    # mod.js-only mod (the #75 silently-ignored shape), JSON
    # tree so it loads in no-QuickJS builds too.
    (src / "mod.js").write_text(
        'export default {"type":"text","text":"hello installed mod"};\n')
    rc, out, err = run([binary, "--install-mod", str(src)], env=env)
    installed = home / "rtui" / "mods" / "hello-mod" / "mod.js"
    ok = rc == 0 and installed.exists() and "hello-mod" in out
    report("PASS" if ok else "FAIL", "mods/install",
           f"--install-mod rc={rc} -> {installed.exists()} {err.strip()[:60]}")
    rc, _, _ = run([binary, "--install-mod", str(src)], env=env)
    report("PASS" if rc != 0 else "FAIL", "mods/install-no-overwrite",
           f"reinstall without --force rc={rc} (must be nonzero)")
    rc, _, _ = run([binary, "--install-mod", str(src), "--force"], env=env)
    report("PASS" if rc == 0 else "FAIL", "mods/install-force",
           f"reinstall with --force rc={rc}")
    rc, out, _ = run([binary, "--list-mods"], env=env)
    ok = rc == 0 and "hello-mod" in out and "entry=mod.js" in out
    report("PASS" if ok else "FAIL", "mods/list",
           "--list-mods shows hello-mod entry=mod.js" if ok
           else f"--list-mods rc={rc}: {out.strip()[:80]}")
    # #195: an installed mod does NOT auto-show; the default
    # frame is sidebar + terminal. Explicit --mod docks it
    # with the short title, not the full path.
    rc, snap, _ = run([binary, "--snapshot", "--demo"], env=env)
    (outdir / "snapshot-installed-mod.txt").write_text(snap)
    ok = rc == 0 and "hello installed mod" not in snap and "mod:" not in snap
    rc2, snap2, _ = run([binary, "--snapshot", "--demo",
                         "--mod", "hello-mod"], env=env)
    ok = (ok and rc2 == 0 and "hello installed mod" in snap2
          and "mod: hello-mod" in snap2 and str(home) not in snap2)
    report("PASS" if ok else "FAIL", "mods/installed-opt-in",
           "installed mod hidden by default, --mod docks it, short title" if ok
           else f"snapshot rc={rc}/{rc2}, opt-in dock not proven")
    # #90: no hc anywhere -> snapshot pane + --check must say
    # no shell, install hc / set hc_path, demo typing echoes.
    rc, snap, _ = run([binary, "--snapshot"], env=env)
    (outdir / "snapshot-no-hc.txt").write_text(snap)
    ok = (rc == 0 and "no real shell" in snap and "download hc" in snap
          and "https://herdr.dev/" in snap
          and "hc_path" in snap and "demo$" in snap)
    report("PASS" if ok else "FAIL", "hc/no-shell-snapshot",
           "no-hc snapshot: no shell + download hc URL/hc_path + demo$"
           if ok else f"snapshot rc={rc} lacks no-shell remedy")
    rc, out, _ = run([binary, "--check"], env=env)
    (outdir / "check-no-hc.txt").write_text(out)
    ok = (rc != 0 and "hc binary: not found" in out and "Download hc" in out
          and "https://herdr.dev/" in out
          and "shell: none (demo" in out)
    report("PASS" if ok else "FAIL", "hc/no-shell-check",
           "--check: hc binary not found + download URL + shell none"
           if ok else f"--check rc={rc} lacks no-hc diagnosis")


# What each mod's description promises, as snapshot markers.
# Human found example mods "not looking like description":
# explicit --mod rendered as a 1-line strip and equal flex
# shares squeezed tables/clocks/theme rows out. Every mod is
# now checked expanded, marker by marker.
MOD_MARKERS = {
    "herdr": ["demo —", "terminal", "Ctrl+B then: c", "[ Report issue ]"],
    # First frame is the newest section (Unreleased while a
    # release is pending; its long Changed entry now fills
    # the first frame, pushing Added below the fold).
    # An Unreleased section may sit above (and be selected
    # before) the current release, so the current button is
    # not necessarily the `>` one. Update markers at each
    # release prep.
    # == Fixed == sits below the long Added entry, off the
    # first frame on current main too; Added is the visible
    # section marker (stale-marker fix, refs #314 gate run).
    "changelog": ["[ > Unreleased ]", "[ 0.2.9 (current) ]", "[ 0.2.8 ]", "== Added =="],  # first Unreleased section in snapshot viewport
    "example": ["character cells", "[ Refresh (r) ]", "test against a real hc"],
    "example-agents": ["3 agent(s)", "t1 claude", "working", "space"],
    "example-async": ["clock:", "ticks:", "t3 shell"],
    # Overlay window (#192): host frame title + x over the
    # pane, face + digital inside; no strip expansion.
    "braille-clock": ["Clock", "×", "local time"],
    "example-canvas": ["canvas scene", "line/circle/rect/points", "ticks"],
    # Killer demo (#292): first frame is the emulated title
    # screen (pre-run at load), attract on, joypad visible.
    "gameboy": ["gameboy demo", "Libbet", "attract", "[ Start ]", "booting"],
    "example-paint": ["paint scene", "PathBuilder + paint_path", "ticks", "[ Close ]"],
    "herdr-cm": ["herdr-cm", "codemode mod", "Run example script"],
    "paint-clock": ["paint clock", "kitty/braille auto", "ticks", "[ Close ]"],
    "example-compat": ["herdr-app style", "3 agent(s)", "[ Count (click me) ]"],
    "example-counter": ["counter", "0 click(s)", "[ reset ]"],
    "example-button": ["button", "clicked 0 time(s)", "[ Click me ]"],
    "example-input": ["input", "click field", "filter\u2026", "message\u2026", "[ Focus filter ]"],
    "example-toggle": ["toggle", "state: OFF", "[ ] notifications"],
    # Badge slot in the status bar, left of the ≡ cluster
    # (refs #355): "○  ≡   ◀  CM" proves icon + position.
    "example-badge": ["badge — status-bar icon", "badge: ○", "[ Cycle badge ]", "○  ≡   ◀  CM"],
    "example-panel": ["panel — one tree, every frontend", "count: 0", "[ Increment ]", "[ Reset ]"],
    "example-progress": ["progress", "0%", "[ Pause ]", "[ Reset ]"],
    "example-flowchart": ["[ Prompt", "Blocked?", "release pipeline"],
    "example-help": ["Mode / move (COMMAND)", "Prefix: Ctrl+B COMMAND, then", "this help (toggle)"],
    "example-imports": ["helper.js", "t3 shell"],
    "example-json": ["JSON mod", "t1 working", "t2 blocked"],
    "example-layout": ["left (w1)", "middle (w3)", "right (w1)"],
    "example-monitor": ["monitor", "selected: t1", "pty: t1"],
    "example-stdlib": ["standard modules", "sha256(herdr)", "aGVyZHItcnR1aQ==", "gzip roundtrip"],
    "example-theme": ["theme tokens", "background", "accent", "idle"],
    "causal-graph": ["causal-graph", "Synthetic sample trace", "unknown", "bad >"],
    "files-diff": ["demo-workspace", "diff --git", "[diff] preview"],
    "layout-1998": ["1998", "my agents", "[ Start ]"],
    "layout-board": ["working (1)", "blocked (1)", "done (0)"],
    "layout-code": ["EXPLORER", "recent output", "pty: t1"],
    "layout-herdr": ["agents + selected", "pty: t1"],
    "layout-pasture": ["count your sheep", "(o o)", "fence"],
    "layout-report-issue": ["[ Report issue ]", "[ Copy diagnostics ]"],
    "layout-terminals": ["all of them", "selected terminal"],
    "legacy-hotkeys": ["prefix+q", "prefix+n", "no rtui equivalent"],
    "report-issue": ["[ Report issue ]", "CLI: herdr-rtui --report-issue"],
}


def check_mods(binary, outdir):
    mods = sorted(p for p in (ROOT / "mods").iterdir()
                  if p.is_dir() and (p / "mod.js").exists())
    bad = []
    for mod in mods:
        # Docked mods (#195) prove markers at a wide frame;
        # the 100-col default shrinks wide docks.
        env = dict(os.environ, COLUMNS="160", LINES="40")
        rc, snap, err = run([binary, "--snapshot", "--demo", "--no-config",
                             "--mod", f"mods/{mod.name}/mod.js"], env=env)
        (outdir / f"mod-{mod.name}.txt").write_text(snap)
        if rc != 0 or not snap.strip():
            bad.append(f"{mod.name} rc={rc} {err.strip()[:60]}")
            continue
        # Overlay mods (#192) float over the default frame
        # mod, which legitimately stays a 1-line strip.
        manifest = mod / "mod.json"
        is_overlay = manifest.exists() and '"overlay"' in manifest.read_text()
        if "(} expand)" in snap and not is_overlay:
            bad.append(f"{mod.name} explicit --mod still 1-line strip")
        for marker in MOD_MARKERS.get(mod.name, []):
            if marker not in snap:
                bad.append(f"{mod.name} missing {marker!r}")
        if mod.name in ("braille-clock", "paint-clock") and not re.search(
                r"\b\d{2}:\d{2}:\d{2}\b", snap):
            bad.append(f"{mod.name} no HH:MM:SS visible")
    report("PASS" if not bad else "FAIL", "mods/snapshot",
           f"{len(mods)} mods snapshot docked, description markers ok"
           + (f"; bad: {bad}" if bad else ""))
    return mods


def check_docs(version, mod_count):
    npm = re.search(r'"version":\s*"([^"]+)"', read("npm/package.json"))
    if npm and npm.group(1) != version:
        report("FAIL", "docs/version-sync",
               f"Cargo {version} != npm {npm.group(1)}")
    else:
        report("PASS", "docs/version-sync", f"Cargo = npm = {version}")

    for rel, pat in [("README.md", r"Status: \*\*v([0-9]+(?:\.[0-9]+)+)"),
                     ("README.zh-TW.md", r"狀態：\*\*v([0-9]+(?:\.[0-9]+)+)"),
                     ("docs/user-guide.md", r"Current release: \*\*v([0-9]+(?:\.[0-9]+)+)")]:
        m = re.search(pat, read(rel))
        if not m:
            report("WARN", f"docs/status[{rel}]", "no status version found")
        elif m.group(1) != version:
            report("FAIL", f"docs/status[{rel}]",
                   f"says v{m.group(1)}, current is v{version} (stale)")
        else:
            report("PASS", f"docs/status[{rel}]", f"v{version}")

    stale = []
    for rel in ("README.md", "README.zh-TW.md", "docs/user-guide.md",
                "docs/index.html", "docs/index.zh-TW.html"):
        text = read(rel)
        for phrase in ("coming soon", "not yet published", "will not work",
                       "尚未發布", "即將推出",
                       # #151: Esc/plain-q quit claims are stale.
                       "q/Esc quit", "Esc/`q` quits", "q quits in the",
                       "側邊欄中 q 離開"):
            if phrase in text:
                stale.append(f"{rel}: {phrase!r}")
        m = re.search(r"grew to v([0-9.]+)", text)
        if m and m.group(1) != version:
            stale.append(f"{rel}: 'grew to v{m.group(1)}' (now v{version})")
        for n in re.findall(r"(\d+) mods ship\b", text):
            if int(n) != mod_count:
                stale.append(f"{rel}: '{n} mods ship', actual {mod_count}")
    report("PASS" if not stale else "WARN", "docs/stale-claims",
           "; ".join(stale) if stale else "no stale claims found")

    # #112: first-run docs must lead with real hc, not --demo.
    demo_first = []
    for rel in ("README.md", "README.zh-TW.md", "docs/user-guide.md",
                "docs/index.html", "docs/index.zh-TW.html", "npm/README.md"):
        text = read(rel)
        if "https://herdr.dev/" not in text:
            demo_first.append(f"{rel}: no hc download URL")
        # The install quick-start must not present --demo as
        # the run command right after installing.
        if re.search(r"npm install -g herdr-rtui[^\n]*\nherdr-rtui --demo", text):
            demo_first.append(f"{rel}: install then --demo")
    report("PASS" if not demo_first else "FAIL", "docs/real-first",
           "; ".join(demo_first) if demo_first
           else "install docs lead with hc download + real run")


def check_skill_index(version):
    """Anti-drift gate (refs #591): --skill must index rtui's own
    features. Every `(rtui extension)` settings key in the user
    guide's settings table and every mod in mods/README.md must
    appear as an exact token in skills/herdr-rtui/SKILL.md, and
    the skill's release/mod-count claims must match reality.
    Each slice used to update README/guide only, so agents
    reading --skill said rtui lacked shipped features."""
    guide = read("docs/user-guide.md")
    skill = read("skills/herdr-rtui/SKILL.md")
    section = guide.split("### settings.json keys", 1)[-1].split(
        "#### Config style audit", 1)[0]
    keys = []
    for line in section.splitlines():
        if not line.startswith("| `"):
            continue
        first = line.split("|")[1]
        if "(rtui extension)" in first:
            keys += re.findall(r"`([A-Za-z][A-Za-z0-9_]*)`", first)
    mods = re.findall(r"^\| \[([a-z0-9-]+)\]\([^)]+\) \|",
                      read("mods/README.md"), re.M)

    def present(name):
        return re.search(r"(?<![A-Za-z0-9_-])" + re.escape(name)
                         + r"(?![A-Za-z0-9_-])", skill) is not None

    problems = []
    if not keys:
        problems.append("no rtui-extension keys parsed from guide")
    if not mods:
        problems.append("no mods parsed from mods/README.md")
    missing_keys = [k for k in keys if not present(k)]
    missing_mods = [m for m in mods if not present(m)]
    if missing_keys:
        problems.append(f"settings keys missing from SKILL.md: {missing_keys}")
    if missing_mods:
        problems.append(f"mods missing from SKILL.md: {missing_mods}")
    m = re.search(r"Current release: v([0-9]+(?:\.[0-9]+)+)", skill)
    if not m:
        problems.append("SKILL.md has no 'Current release: vX' line")
    elif version and m.group(1) != version:
        problems.append(
            f"SKILL.md says current release v{m.group(1)}, Cargo is v{version}")
    m = re.search(r"indexes (\d+) mods", skill)
    if not m:
        problems.append("SKILL.md has no 'indexes N mods' claim")
    elif int(m.group(1)) != len(mods):
        problems.append(
            f"SKILL.md says indexes {m.group(1)} mods, mods/README has {len(mods)}")
    if "No raw keystrokes" in skill:
        problems.append("SKILL.md still claims 'No raw keystrokes'")
    report("FAIL" if problems else "PASS", "docs/skill-index",
           "; ".join(problems) if problems else
           f"{len(keys)} rtui-extension keys + {len(mods)} mods indexed in SKILL.md")

def check_links():
    broken = []
    # Principles pages are generated at deploy time from Markdown
    # (pages.yml + scripts/build-principles.py, refs #502); the
    # HTML is never committed, so a principles.html link resolves
    # iff its .md source exists. Without this the checker reported
    # the live site's working nav links as broken (refs #594).
    generated = {"principles.html": "docs/principles.md",
                 "principles.zh-TW.html": "docs/principles.zh-TW.md"}
    for rel in ("README.md", "README.zh-TW.md", "docs/user-guide.md",
                "docs/index.html", "docs/index.zh-TW.html",
                "docs/architecture.html", "docs/architecture.zh-TW.html",
                "docs/gallery.html", "docs/try.html", "AGENTS.md"):
        text = read(rel)
        targets = re.findall(r"\]\(([^)#\s]+)(?:#[^)]*)?\)", text)
        targets += re.findall(r'href="([^"#]+)"', text)
        for t in targets:
            if t.startswith(("http://", "https://", "mailto:", "data:")):
                continue
            # Query strings (try.html?distro=alpine) name the same
            # local file; the distro value must be one try.html
            # actually preselects.
            path, _, query = t.partition("?")
            if query.startswith("distro=") and \
                    query.removeprefix("distro=") not in \
                    ("busybox", "alpine", "debian"):
                broken.append(f"{rel} -> {t} (unknown distro)")
                continue
            # docs/*.html are copied to the Pages site root, so
            # assets/... resolves against the repo root there.
            if path in generated:
                if not (ROOT / generated[path]).exists():
                    broken.append(f"{rel} -> {t} "
                                  f"(missing {generated[path]})")
            elif not ((ROOT / rel).parent / path).exists() \
                    and not (ROOT / path).exists():
                broken.append(f"{rel} -> {t}")
    report("PASS" if not broken else "FAIL", "docs/local-links",
           "; ".join(sorted(set(broken))[:8]) if broken
           else "all local links resolve")

    # Account renamed shawn111 -> jshawnwang (2026-12-14): GitHub
    # Pages URLs do not redirect after a username change, and the
    # old repo redirect dies if the old name is claimed, so live
    # docs must not carry the old owner name. Historical review
    # records are deliberately not scanned.
    stale_owner = [rel for rel in (
        "README.md", "README.zh-TW.md", "docs/user-guide.md",
        "docs/index.html", "docs/index.zh-TW.html",
        "docs/gallery.html", "docs/try.html", "AGENTS.md",
        "npm/README.md", "npm/package.json")
        if "shawn111" in read(rel)]
    report("PASS" if not stale_owner else "FAIL", "docs/owner-links",
           f"old owner name in {stale_owner}" if stale_owner
           else "live docs use jshawnwang, no shawn111")


def check_gallery(mods):
    previews = {p.stem for p in (ROOT / "assets/gallery").glob("*.png")}
    names = {m.name for m in mods}
    missing = sorted(names - previews)
    extra = sorted(previews - names)
    if missing or extra:
        report("WARN", "gallery/previews",
               f"missing previews {missing}, orphan previews {extra}")
    else:
        report("PASS", "gallery/previews",
               f"{len(previews)} previews = {len(names)} mods")
    # herdr-app labels (#231): mods/README table and gallery
    # cards must cover every mod dir with the same label, so
    # the two surfaces cannot drift (gallery once said 25
    # mods and missed example-stdlib entirely).
    readme = dict(re.findall(
        r"^\| \[([a-z0-9-]+)\]\([^)]+\) \|.*\| (yes\\\*|partial|no \(rtui-only\)) \|",
        read("mods/README.md"), re.M))
    gallery = dict(re.findall(
        r'\["([a-z0-9-]+)", "[^"]*", "(yes|partial|no)"\]',
        read("docs/gallery.html")))
    readme = {k: ("yes" if v.startswith("yes")
                    else "partial" if v == "partial" else "no")
              for k, v in readme.items()}
    problems = []
    if set(readme) != names:
        problems.append(
            f"mods/README rows {sorted(names ^ set(readme))} != mod dirs")
    if set(gallery) != names:
        problems.append(
            f"gallery cards {sorted(names ^ set(gallery))} != mod dirs")
    drift = sorted(k for k in names
                   if readme.get(k) != gallery.get(k))
    if drift:
        problems.append(f"label drift README vs gallery: {drift}")
    report("FAIL" if problems else "PASS", "gallery/herdr-app-labels",
           "; ".join(problems) if problems else
           f"{len(names)} mods labelled in README + gallery, "
           f"{sum(1 for v in readme.values() if v == 'yes')} herdr-app yes, "
           f"{sum(1 for v in readme.values() if v == 'partial')} partial, "
           f"{sum(1 for v in readme.values() if v == 'no')} rtui-only")



def _mask_js(src):
    """Blank strings/comments (length-preserving) so chain
    scanning sees only code structure."""
    out = list(src)
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if c in "'\"`":
            j = i + 1
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if src[j] == c:
                    break
                j += 1
            for k in range(i, min(j + 1, n)):
                if out[k] != "\n":
                    out[k] = " "
            i = j + 1
        elif src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            for k in range(i, j):
                out[k] = " "
            i = j
        elif src.startswith("/*", i):
            j = src.find("*/", i + 2)
            j = n if j < 0 else j + 2
            for k in range(i, j):
                if out[k] != "\n":
                    out[k] = " "
            i = j
        else:
            i += 1
    return "".join(out)


def _skip_call(src, i):
    """src[i] == '(' -> index just past the matching ')'."""
    depth = 0
    while i < len(src):
        if src[i] == "(":
            depth += 1
        elif src[i] == ")":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return i


def check_dead_buttons(mods):
    # A bundled Button.new(...) chain with no .on_click in the
    # chain renders as a clickable-looking dead button
    # (paint-clock/example-paint Quit shipped that way).
    # Bundled mods all chain inline; a button stored in a
    # variable and wired later would need this check taught.
    dead = []
    total = 0
    for mod in mods:
        src = _mask_js(read(f"mods/{mod.name}/mod.js"))
        for m in re.finditer(r"Button\.new\s*\(", src):
            total += 1
            i = _skip_call(src, m.end() - 1)
            methods = []
            while True:
                j = i
                while j < len(src) and src[j] in " \t\r\n":
                    j += 1
                mm = re.match(r"\.([A-Za-z_$][\w$]*)\s*\(", src[j:])
                if not mm:
                    break
                methods.append(mm.group(1))
                i = _skip_call(src, j + mm.end() - 1)
            if "on_click" not in methods:
                line = src.count("\n", 0, m.start()) + 1
                dead.append(f"{mod.name}/mod.js:{line}")
    report("FAIL" if dead else "PASS", "mods/dead-buttons",
           f"Button.new chain(s) with no on_click: {dead}" if dead
           else f"{total} bundled Button.new chains all carry on_click")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--build", action="store_true",
                    help="cargo build first (default: use existing binary)")
    ap.add_argument("--bin", help="herdr-rtui binary path")
    ap.add_argument("--out", help="snapshot output dir")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--skip-mods", action="store_true")
    args = ap.parse_args()

    if args.build:
        rc, _, err = run(["cargo", "build", "--workspace"], timeout=900)
        if rc != 0:
            print(f"self-review: build failed\n{err[-2000:]}")
            return 2
    binary = args.bin or str(ROOT / "target/debug/herdr-rtui")
    if not Path(binary).exists():
        print(f"self-review: no binary at {binary}; run with --build")
        return 2
    outdir = Path(args.out) if args.out else Path(
        tempfile.mkdtemp(prefix="herdr-rtui-self-review-"))
    outdir.mkdir(parents=True, exist_ok=True)

    version = check_cli(binary)
    snap = check_demo_labelled(binary, outdir)
    if snap:
        check_frame_nonsense(snap, "demo")
        check_no_mod_default(snap, "demo")
    check_check_output(binary, outdir)
    check_install_and_no_hc(binary, outdir)
    mods = [] if args.skip_mods else check_mods(binary, outdir)
    all_mod_dirs = [p for p in (ROOT / "mods").iterdir() if p.is_dir()]
    check_docs(version, len(all_mod_dirs))
    check_skill_index(version)
    check_links()
    check_dead_buttons(all_mod_dirs)
    if mods:
        check_gallery(all_mod_dirs)
    rc, out, _ = run(["python3", "scripts/sync-gameboy-gallery.py",
                      "--check"])
    report("PASS" if rc == 0 else "FAIL", "gameboy/gallery-sync",
           out.strip().splitlines()[-1] if out.strip() else "")

    fails = [r for r in results if r[0] == "FAIL"]
    warns = [r for r in results if r[0] == "WARN"]
    if args.json:
        print(json.dumps({"version": version, "snapshots": str(outdir),
                          "results": [{"level": l, "check": c, "detail": d}
                                      for l, c, d in results]}, indent=2))
    else:
        for level, check, detail in results:
            print(f"{level:4} {check:28} {detail}")
        print(f"\nself-review: {len(results) - len(fails) - len(warns)} pass, "
              f"{len(warns)} warn, {len(fails)} fail · snapshots: {outdir}")
        if warns or fails:
            print("Nonsense to fix or explicitly accept in the PR "
                  "(docs/self-review.md):")
            for level, check, detail in warns + fails:
                print(f"  {level} {check}: {detail}")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
