#!/usr/bin/env python3
"""Render gallery preview PNGs from real --snapshot output.

Every mod under mods/ gets a snapshot: mods/*/mod.js plus the
converter fixture mods/example-convert/input.js. Each mod is run as

    herdr-rtui --snapshot --demo --no-config --mod <path>

and the 100x30 text frame is drawn to assets/gallery/<name>.png
with Pillow (pip install pillow). Re-run after changing a mod so
the gallery previews stay honest.

Exception: gameboy (#292) boots in slow-motion, so its first
snapshot frame is a blank boot screen. Its preview is a real
PTY capture at 100x30 after attract reaches gameplay, parsed
with pyte (pip install pyte); the gallery card labels it as
such. Without pyte it falls back to the snapshot frame.

Usage: python3 scripts/gallery-previews.py [path-to-herdr-rtui]
Default binary: target/debug/herdr-rtui
"""
import os
import subprocess
import sys
import time

from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
    ROOT, "target/debug/herdr-rtui")

FONT_CANDIDATES = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
]
# Braille (braille-clock face) is missing from the mono fonts
# above and renders as tofu; draw U+2800..U+28FF with a symbol
# font when one is present.
BRAILLE_FONT_CANDIDATES = [
    "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
]
SIZE = 14
BG = (14, 19, 31)
FG = (232, 236, 244)
MUT = (122, 138, 165)
GREEN = (57, 255, 20)
CYAN = (0, 212, 255)
RED = (255, 95, 86)
AMBER = (255, 196, 64)
BOX = set("┌┐└┘├┤┬┴┼─│╭╮╰╯═║┏┓┗┛┃━╔╗╚╝")
WORDS = [("working", GREEN), ("blocked", RED), ("idle", AMBER),
         ("DEMO", AMBER), ("demo", MUT), ("live", GREEN)]


def mod_paths():
    mods_dir = os.path.join(ROOT, "mods")
    out = []
    for name in sorted(os.listdir(mods_dir)):
        for fname in ("mod.js", "input.js"):
            rel = os.path.join("mods", name, fname)
            if os.path.isfile(os.path.join(ROOT, rel)):
                out.append((name, rel))
                break
    return out


def colorize(line, name=""):
    segs, i = [], 0
    while i < len(line):
        hit = next(((w, c) for w, c in WORDS
                    if line.startswith(w, i)), None)
        if hit:
            segs.append(hit)
            i += len(hit[0])
        elif name == "gameboy" and 0x2800 <= ord(line[i]) <= 0x28FF:
            # Text capture loses cell colors; draw the game
            # screen dots in bright DMG green so the title
            # reads in the preview PNG.
            j = i
            while j < len(line) and 0x2800 <= ord(line[j]) <= 0x28FF:
                j += 1
            segs.append((line[i:j], (224, 248, 208)))
            i = j
        elif line[i] in BOX:
            j = i
            while j < len(line) and line[j] in BOX:
                j += 1
            segs.append((line[i:j], MUT))
            i = j
        elif line[i] in ">_#[]":
            segs.append((line[i], GREEN if line[i] in ">#" else CYAN))
            i += 1
        else:
            j = i
            while (j < len(line) and line[j] not in BOX
                   and line[j] not in ">_#[]"
                   and not any(line.startswith(w, j) for w, _ in WORDS)):
                j += 1
            segs.append((line[i:j], FG))
            i = j
    return segs


def pty_capture_lines(binary, rel, cols=100, rows=30, wait_s=240.0):
    """Real PTY run, screen text after wait_s (gameboy preview).

    Returns list of lines, or None when pyte is unavailable.
    Demo data only, no config, prefix+q to quit.
    """
    try:
        import pyte
    except ImportError:
        return None
    import fcntl
    import pty
    import select
    import struct
    import termios
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ,
                struct.pack("HHHH", rows, cols, 0, 0))
    env = dict(os.environ, TERM="xterm-256color",
               COLUMNS=str(cols), LINES=str(rows))
    proc = subprocess.Popen(
        [binary, "--demo", "--no-config", "--mod", rel],
        cwd=ROOT, stdin=slave, stdout=slave, stderr=slave,
        env=env, close_fds=True)
    os.close(slave)
    screen = pyte.Screen(cols, rows)
    stream = pyte.ByteStream(screen)
    deadline = time.monotonic() + wait_s
    try:
        while time.monotonic() < deadline:
            # Stop once attract is past boot and the screen
            # has real braille content (slow-motion boot
            # time varies with host load).
            lines = screen.display
            header = next((l for l in lines if "gameboy demo" in l), "")
            braille = sum(1 for l in lines for c in l
                          if 0x2800 < ord(c) <= 0x28FF)
            distinct = len({c for l in lines for c in l
                            if 0x2800 < ord(c) <= 0x28FF})
            solid = sum(1 for l in lines for c in l if c == "⣿")
            if ("booting" not in header and braille > 100
                    and distinct > 20 and solid < braille // 2):
                break
            r, _, _ = select.select([master], [], [], 0.2)
            if master in r:
                try:
                    data = os.read(master, 65536)
                except OSError:
                    break
                if not data:
                    break
                stream.feed(data)
        os.write(master, b"\x02q")
        proc.wait(timeout=5)
    finally:
        if proc.poll() is None:
            proc.kill()
        os.close(master)
    return [line.rstrip() for line in screen.display]


def main():
    font_path = next((p for p in FONT_CANDIDATES if os.path.isfile(p)), None)
    if not font_path:
        sys.exit("no monospace font found; tried " + ", ".join(FONT_CANDIDATES))
    font = ImageFont.truetype(font_path, SIZE)
    braille_path = next((p for p in BRAILLE_FONT_CANDIDATES
                         if os.path.isfile(p)), None)
    braille_font = (ImageFont.truetype(braille_path, SIZE)
                    if braille_path else None)
    cw, ch = font.getlength("M"), SIZE + 5
    out_dir = os.path.join(ROOT, "assets/gallery")
    os.makedirs(out_dir, exist_ok=True)
    failed = []
    for name, rel in mod_paths():
        run = subprocess.run(
            [BIN, "--snapshot", "--demo", "--no-config", "--mod", rel],
            cwd=ROOT, capture_output=True, text=True, timeout=30)
        if run.returncode != 0:
            print(f"{name}: SNAPSHOT FAILED\n{run.stderr[:300]}")
            failed.append(name)
            continue
        lines = run.stdout.rstrip("\n").split("\n")
        if name == "gameboy":
            captured = pty_capture_lines(BIN, rel)
            if captured:
                lines = captured
                print("gameboy: PTY attract capture (not first-frame "
                      "snapshot; slow-motion boot, see gallery card)")
            else:
                print("gameboy: pyte missing, snapshot fallback "
                      "(blank boot screen)")
        cols = max(len(line) for line in lines)
        pad = 6  # tight frame, Zellij-like: minimal outer margin
        img = Image.new("RGB", (int(cols * cw) + pad * 2,
                                int(len(lines) * ch) + pad * 2), BG)
        draw = ImageDraw.Draw(img)
        draw.rounded_rectangle([1, 1, img.width - 2, img.height - 2],
                               radius=12, outline=(38, 50, 77), width=2)
        for row, line in enumerate(lines):
            x, y = pad, pad + row * ch
            for text, color in colorize(line, name):
                for glyph in text:
                    f = (braille_font if braille_font
                         and 0x2800 <= ord(glyph) <= 0x28FF else font)
                    draw.text((x, y), glyph, font=f, fill=color)
                    x += cw
        path = os.path.join(out_dir, name + ".png")
        img.save(path, optimize=True)
        print(f"{name}: {cols}x{len(lines)} -> assets/gallery/{name}.png "
              f"({os.path.getsize(path)} bytes)")
    if failed:
        sys.exit("failed: " + ", ".join(failed))


if __name__ == "__main__":
    main()
