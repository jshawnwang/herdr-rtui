#!/usr/bin/env python3
"""Sync gameboy/ gallery entry from mods/gameboy (#326).

Gallery layout: gameboy/{RECIPE.md,preview.png,mods/gameboy/}
with entry renamed mod.js -> main.js. RECIPE/preview are
hand-kept in gameboy/; mods copy is generated. --check
fails on drift (self-review).
"""
import filecmp
import os
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "mods", "gameboy")
DST = os.path.join(ROOT, "gameboy", "mods", "gameboy")


def pairs():
    for base, _dirs, files in os.walk(SRC):
        for name in files:
            src = os.path.join(base, name)
            rel = os.path.relpath(src, SRC)
            if rel == "mod.js":
                rel = "main.js"
            yield src, os.path.join(DST, rel)


def main():
    check = "--check" in sys.argv
    drift = []
    for src, dst in pairs():
        if check:
            if not os.path.isfile(dst) or not filecmp.cmp(src, dst, shallow=False):
                drift.append(os.path.relpath(dst, ROOT))
        else:
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            shutil.copyfile(src, dst)
    if check and drift:
        print("gameboy gallery drift:", ", ".join(sorted(drift)))
        print("run: python3 scripts/sync-gameboy-gallery.py")
        return 1
    print("gameboy gallery in sync" if check else "gameboy gallery synced")
    return 0


if __name__ == "__main__":
    sys.exit(main())
