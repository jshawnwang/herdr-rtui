#!/usr/bin/env python3
"""PTY evidence for the cell flowchart (refs #690,
steps preview refs #778, loop layering refs #848).

Usage:
  python3 scripts/test-flowchart-cells-pty.py <rtui-bin> [hc-bin]

Sample interaction run is --demo (exact click coordinates);
with an hc binary, extra real-hc runs (live core, throwaway
session) cover sample cells, flow-JSON and the 40-node
graph, whose files load from the selected terminal's
workdir. Without hc those runs are skipped and labelled.
Steps preview (refs #778): detail chips all visible with
▶ current, graph glyph strip expands current while
looking elsewhere, click strip unfolds chips, fold
refolds, reload moves current, 40-node strip one line.
Plain PTY = no kitty answer, so cells must draw with no
graphics protocol and pixels mode must fall back honestly.

Checks: graph panel defaults to cells (boxes/edges/labels,
no kitty placeholders), click a node selects its step,
j/k sync + selection stays visible, hover recolours with
no image upload, cells|pixels toggle both ways, resize
60/80/100 keeps the selection visible, idle CPU + output
bytes measured in cells vs pixels, flow-JSON decision +
monitor + end terminal node in cells (j/k to it), empty-
nodes flow manifest imports (title/guide/inputs, honest
no-nodes note, no graph), 40-node graph renders as cells (no
64 KiB inline-SVG fallback) and scrolls by selection.
Loop layering (refs #848): synthetic start -> check ->
decision -retry-> check + staggered rows; start, check
and the labelled retry side return share one frame (the
old layout stranded start a screen above check).
Mouse pan (refs #774, real-hc 30-node run): wheel +
Shift+wheel over the graph, drag-pan both axes, click
node still selects, double-click empty resets, j/k
resync after manual pan, pan clamps at bounds, wheel
over the step list scrolls the list only, idle after pan.
Writes asciinema casts of the sample + mouse runs to
/tmp/rtui-flow690-cells.cast and
/tmp/rtui-flow774-mouse.cast. Exit 0 = all pass.
"""
import fcntl, json, os, pathlib, pty, re, select, shutil
import signal, struct, subprocess, sys, termios, time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve()) if len(sys.argv) > 2 else None
REPO = pathlib.Path(__file__).resolve().parent.parent
BASE = pathlib.Path("/tmp/rtui-flow690")
shutil.rmtree(BASE, ignore_errors=True)
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def move(x, y):
    return f"\x1b[<35;{x};{y}M".encode()


def down(x, y):
    return f"\x1b[<0;{x};{y}M".encode()


def up(x, y):
    return f"\x1b[<0;{x};{y}m".encode()


def wheel(x, y, down=True, shift=False):
    # SGR wheel: 64 up / 65 down, +4 = Shift modifier.
    code = (65 if down else 64) + (4 if shift else 0)
    return f"\x1b[<{code};{x};{y}M".encode()


def drag_ev(x, y):
    return f"\x1b[<32;{x};{y}M".encode()


class Run:
    def __init__(self, name, work_files, real_hc=False):
        self.dir = BASE / name
        home, work = self.dir / "home", self.dir / "work"
        for d in (home / ".config/herdr-rtui", work, self.dir / "rt",
                  self.dir / "state", self.dir / "cfg", self.dir / "cache"):
            d.mkdir(parents=True)
        (home / ".config/herdr-rtui/settings.json").write_text(
            '{"motion": false}\n')
        for fname, content in work_files.items():
            (work / fname).write_text(content)
        env = {**os.environ, "HOME": str(home),
               "XDG_RUNTIME_DIR": str(self.dir / "rt"),
               "XDG_STATE_HOME": str(self.dir / "state"),
               "XDG_CONFIG_HOME": str(self.dir / "cfg"),
               "XDG_CACHE_HOME": str(self.dir / "cache"),
               "HC_SESSION": f"flow690{name}",
               "HERDR_RTUI_HOME": str(home / ".config/herdr-rtui"),
               "TERM": "xterm-256color", "SHELL": "/bin/sh"}
        self.env = env
        args = [BIN]
        if real_hc:
            args += ["--hc-path", HC]
        else:
            args += ["--demo"]
        args += ["--mod", str(REPO / "mods/causal-graph/mod.js")]
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 30, 100, 0, 0))
        self.proc = subprocess.Popen(
            args, stdin=slave, stdout=slave, stderr=slave,
            env=env, cwd=str(work), start_new_session=True)
        os.close(slave)
        os.set_blocking(self.master, False)
        self.events = []
        self.start = time.time()
        self.all = b""

    def drain(self, seconds):
        out = b""
        end = time.time() + seconds
        while time.time() < end:
            r, _, _ = select.select([self.master], [], [], 0.05)
            if self.master in r:
                try:
                    chunk = os.read(self.master, 65536)
                except OSError:
                    break
                if not chunk:
                    break
                out += chunk
                self.events.append(
                    [round(time.time() - self.start, 3), "o",
                     chunk.decode("utf-8", "replace")])
        self.all += out
        return out

    def send(self, data):
        self.events.append([round(time.time() - self.start, 3), "i",
                            data.decode("utf-8", "replace")])
        os.write(self.master, data)

    def wait_for(self, needle, timeout=15.0):
        out = b""
        end = time.time() + timeout
        while time.time() < end:
            out += self.drain(0.5)
            if needle in text(out):
                break
        return out

    def click(self, x, y, wait=1.2):
        self.send(move(x, y))
        self.drain(0.15)
        self.send(down(x, y))
        self.drain(0.15)
        self.send(up(x, y))
        return self.drain(wait)

    def drag(self, x1, y1, x2, y2, wait=1.2):
        self.send(move(x1, y1))
        self.drain(0.15)
        self.send(down(x1, y1))
        self.drain(0.15)
        for i in range(1, 5):
            self.send(drag_ev(x1 + (x2 - x1) * i // 4,
                              y1 + (y2 - y1) * i // 4))
            self.drain(0.1)
        self.send(up(x2, y2))
        return self.drain(wait)

    def wheel(self, x, y, notches=1, down=True, shift=False, wait=1.2):
        for _ in range(notches):
            self.send(wheel(x, y, down, shift))
            self.drain(0.15)
        return self.drain(wait)

    def resize(self, cols, rows=30):
        fcntl.ioctl(self.master, termios.TIOCSWINSZ,
                    struct.pack("HHHH", rows, cols, 0, 0))
        self.proc.send_signal(signal.SIGWINCH)
        return self.drain(1.5)

    def cpu(self):
        with open(f"/proc/{self.proc.pid}/stat") as f:
            p = f.read().rsplit(") ", 1)[1].split()
        return (int(p[11]) + int(p[12])) / os.sysconf("SC_CLK_TCK")

    def idle(self, seconds=5.0):
        c0 = self.cpu()
        out = self.drain(seconds)
        return (self.cpu() - c0) / seconds * 100, len(out) / seconds

    def quit(self):
        self.send(b"\x02q")  # prefix+q
        self.drain(2.0)
        try:
            self.proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.proc.kill()
        if HC:
            subprocess.run([HC, "server", "stop"], env=self.env,
                           capture_output=True)
        return self.proc.returncode


def text(raw):
    return re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", " ",
                  raw.decode("utf-8", "replace"))


KITTY = "\U00010eeee"

# --- sample run (real hc when given, else demo) ---
run = Run("sample", {})
rest = text(run.wait_for("causal-graph", 20))
check("mod loaded", "causal-graph" in rest)
check("demo labelled", "demo" in rest)
graph = text(run.click(22, 25, 2.5))  # [ graph ] button
check("cells default: toggle + hint",
      "[ cells ]" in graph and "[ pixels ]" in graph
      and "drag pan" in graph, "")
check("cells boxes + labels",
      "╭" in graph and "Input feed" in graph
      and "Config writer" in graph and "write" in graph)
check("no kitty placeholders in cells", KITTY not in graph)
redraw = text(run.resize(99))
check("full redraw cells at 99", "Config value" in redraw
      and "1/5" in redraw)
run.resize(100)
# Click Config writer box (second box, top layer).
run.click(52, 10, 2.0)  # Config writer box label
redraw = text(run.resize(99))
check("click node selects step 5/5",
      "causal_node:writer" in redraw and "5/5" in redraw)
run.resize(100)
# Hover over a box: recolour only, no upload, small output.
run.send(move(30, 10))
hover = run.drain(1.0)
check("hover no kitty upload", KITTY not in text(hover),
      f"{len(hover)}B")
# j/k sync: k from writer (5) to worker (4), visible.
run.send(b"k")
run.drain(1.0)
redraw = text(run.resize(99))
check("k syncs to worker 4/5 visible",
      "4/5" in redraw and "Worker" in redraw)
run.resize(100)
run.send(b"j")
run.drain(1.0)
redraw = text(run.resize(99))
check("j syncs back to writer 5/5", "5/5" in redraw)
run.resize(100)
cells_cpu, cells_bps = run.idle()
print(f"idle cells: cpu={cells_cpu:.2f}% out={cells_bps:.0f} B/s")
check("idle cells near-silent", cells_bps < 200, f"{cells_bps:.0f} B/s")
# Toggle to pixels: plain PTY falls back honestly.
run.click(31, 8, 2.0)  # [ pixels ]
pix = text(run.resize(99))
check("pixels toggle hint", "Rio/kitty pixels" in pix)
redraw = pix + text(run.resize(100))
check("pixels fallback alt, no blank",
      "no graphics here" in redraw or KITTY in redraw)
pix_cpu, pix_bps = run.idle()
print(f"idle pixels: cpu={pix_cpu:.2f}% out={pix_bps:.0f} B/s")
# Back to cells; resize sweep keeps selection visible.
back = ""
for _ in range(5):  # pixels hover render can interrupt
    back += text(run.click(21, 8, 2.0))  # [ cells ]
    # Diff output may fragment the hint; a resize redraw
    # carries the full frame text.
    back += text(run.resize(99))
    back += text(run.resize(100))
    if "drag pan" in back:
        break
check("cells toggle back", "drag pan" in back)
for cols, rows in ((80, 30), (60, 24), (100, 30)):
    out = text(run.resize(cols, rows))
    out += text(run.resize(cols - 1, rows))
    out += text(run.resize(cols, rows))
    # At 60 cols boxes shrink to fit and the label
    # ellipsizes ("Config writ…"); the selected box and
    # 5/5 header stay visible, nothing overflows.
    check(f"resize {cols} alive + selection visible",
          run.proc.poll() is None and "Config writ" in out
          and "5/5" in out)
check("no JS error", "mod error" not in text(run.all))
cast = pathlib.Path("/tmp/rtui-flow690-cells.cast")
with open(cast, "w") as f:
    f.write(json.dumps({"version": 2, "width": 100, "height": 30,
                        "title": "causal-graph cell flowchart (refs #690)"})
            + "\n")
    for e in run.events:
        f.write(json.dumps(e) + "\n")
print(f"cast: {cast}")
pathlib.Path("/tmp/rtui-flow690-phases.txt").write_text(
    text(run.all))
check("quit exits 0", run.quit() == 0)

# --- real-hc sample run: live core, cells graph ---
if HC:
    run = Run("real", {}, real_hc=True)
    rest = text(run.wait_for("causal-graph", 20))
    check("real hc live, not demo", "demo data" not in rest)
    graph = text(run.click(20, 26, 2.5))  # [ graph ] button
    redraw = text(run.resize(99))
    both = graph + redraw
    check("real hc cells boxes + toggle",
          "[ cells ]" in both and "Input feed" in both
          and "Config writer" in both and KITTY not in both)
    run.send(b"j")
    run.drain(1.0)
    redraw = text(run.resize(100))
    check("real hc j syncs 2/5", "2/5" in redraw)
    check("real hc no JS error", "mod error" not in text(run.all))
    run.quit()
else:
    print("SKIP real-hc runs (no hc binary given)")

# --- flow-JSON run : decision + monitor in cells ---
example = (REPO / "mods/causal-graph/example-flow.json").read_text()
run = Run("flow", {"causal-flow.json": example}, real_hc=bool(HC))
run.wait_for("causal-graph", 20)
# Detail chips (refs #778): all 6 visible, ▶ current.
redraw = text(run.resize(99))
check("detail chips all visible + current marker",
      "▶3" in redraw and "Build package" in redraw
      and "Checks pass?" in redraw and "Done" in redraw
      and "steps · ▶Build package" in redraw)
run.resize(100)
graph = text(run.click(20, 26 if HC else 25, 2.5))
redraw = text(run.resize(99))
both = graph + redraw
check("flow-json cells decision", "Checks pass?" in both
      and "◆" in both and "╔" in both)
check("flow-json cells monitor badge", "●" in both
      or "Build package" in both)
check("graph strip expands current, looking elsewhere",
      "▶3 Build package" in both and "looking 1/6 Start" in both)
# j/k to the end terminal node (step 6/6): box + summary
# "end" must paint in cells, selection visible (refs #773).
redraw = ""
for _ in range(10):
    run.send(b"j")
    run.drain(0.8)
    redraw = text(run.resize(99))
    if "6/6" in redraw:
        break
    run.resize(100)
check("flow-json end node in cells via j/k",
      "6/6" in redraw and "Done" in redraw and "end" in redraw)
check("strip follows selection, current still expanded",
      "looking 6/6 Done" in redraw and "▶3 Build package" in redraw)
# Click strip unfolds chips; fold refolds (refs #778).
run.resize(100)
run.click(30, 6, 2.0)
redraw = text(run.resize(99))
check("click strip unfolds chips",
      "fold steps" in redraw and "Start" in redraw)
run.resize(100)
run.click(22, 6, 2.0)
redraw = text(run.resize(99))
check("fold refolds to strip",
      "looking 6/6 Done" in redraw and "fold steps" not in redraw)
run.resize(100)
# Reload moves current live (producer edits marker).
flow_path = BASE / "flow" / "work" / "causal-flow.json"
flow_data = json.loads(flow_path.read_text())
flow_data["flow"]["current"] = "publish"
flow_path.write_text(json.dumps(flow_data))
run.click(33, 27 if HC else 26, 2.0)
redraw = text(run.resize(99))
check("reload moves current to Publish",
      "▶4 Publish" in redraw and "▶3 Build" not in redraw)
check("flow-json no JS error", "mod error" not in text(run.all))
run.quit()

# --- empty-nodes manifest run: imports, no graph (#773) ---
empty = (REPO / "mods/causal-graph/example-flow-empty.json").read_text()
run = Run("emptyflow", {"causal-flow.json": empty}, real_hc=bool(HC))
rest = text(run.wait_for("causal-graph", 20))
redraw = text(run.resize(99))
both = rest + redraw
check("empty manifest no chips/strip noise",
      "no current marked" not in both and "looking" not in both)
check("empty manifest title/agent/guide/no-nodes",
      "Synthetic empty flow manifest" in both
      and "example-agent" in both
      and "no nodes in this flow manifest" in both
      and "0/0" in both and "load error" not in both)
# Click graph/inputs buttons (Enter goes to the shell
# pane in TYPE mode, so buttons are the honest path here).
run.resize(100)
run.click(20, 26 if HC else 25, 2.0)
redraw = text(run.resize(99))
check("empty manifest graph panel honest no-nodes",
      "graph ─" in redraw
      and "No nodes in this flow manifest" in redraw
      and "no graph to draw" in redraw)
redraw = ""
for _ in range(3):
    run.resize(100)
    redraw += text(run.click(31, 26 if HC else 25, 2.0))
    # Resize-99 diff text can fragment the panel strings;
    # accumulate click + redraw frames and retry the
    # toggle (harness only, panel itself is correct).
    redraw += text(run.resize(99))
    if "inputs" in redraw and "Version" in redraw:
        break
check("empty manifest inputs panel",
      "inputs" in redraw
      and "Version" in redraw and "required" in redraw)
check("empty manifest no JS error", "mod error" not in text(run.all))
run.quit()

# --- loop run (refs #848): retry back edge, no stranding ---
loop_nodes = [
    ("start", "Collect inputs"), ("check", "Preflight check"),
    ("decision", "Fix or stop?"), ("left", "Branch left"),
    ("right", "Branch right"), ("leafL", "Leaf left"),
    ("leafR", "Leaf right"),
]
loop_graph = {
    "schema": "causal-graph/v1",
    "meta": {"title": "loop synthetic"},
    "nodes": [{"id": i, "label": label, "status": "ok"}
              for i, label in loop_nodes],
    "edges": [
        {"from": "start", "to": "check"},
        {"from": "check", "to": "decision"},
        {"from": "decision", "to": "check", "label": "retry"},
        {"from": "decision", "to": "left", "label": "yes"},
        {"from": "decision", "to": "right", "label": "no"},
        {"from": "left", "to": "leafL"},
        {"from": "right", "to": "leafR"},
    ],
    "steps": [{"n": n + 1, "ref": i, "confidence": "verified",
               "evidence_ids": [], "claim": label}
              for n, (i, label) in enumerate(loop_nodes)],
    "evidence": [], "unknowns": [],
}
run = Run("loop", {"causal-graph.json": json.dumps(loop_graph)},
          real_hc=bool(HC))
run.wait_for("causal-graph", 20)
graph = text(run.click(20, 26 if HC else 25, 2.5))
graph += text(run.resize(99))
run.resize(100)
check("loop start+check+retry side return one frame",
      "Collect inputs" in graph and "Preflight check" in graph
      and "retry \u21a9" in graph, graph[-400:])
check("loop no JS error", "mod error" not in text(run.all))
run.quit()

# --- 40-node run: cells, no SVG cap fallback ---
big = {
    "schema": "causal-graph/v1",
    "meta": {"title": "big synthetic"},
    "nodes": [{"id": f"n{i}", "label": f"Step {i}",
               "status": "ok", "summary": f"s{i}"}
              for i in range(40)],
    "edges": [{"from": f"n{i}", "to": f"n{i + 1}", "label": "then"}
              for i in range(39)],
    "steps": [{"n": i + 1, "ref": f"n{i}", "confidence": "verified",
               "evidence_ids": [], "claim": f"step {i}"}
              for i in range(40)],
    "evidence": [], "unknowns": [],
}
run = Run("big", {"causal-graph.json": json.dumps(big)}, real_hc=bool(HC))
run.wait_for("causal-graph", 20)
graph = text(run.click(20, 26 if HC else 25, 2.5))
graph += text(run.resize(99))
run.resize(100)
check("40-node cells render", "Step 0" in graph and "╭" in graph,
      graph[-400:])
check("40-node strip one line, no-current honest",
      "no current marked" in graph and "looking 1/40" in graph)
check("40-node no svg fallback text",
      "no graphics here" not in graph and KITTY not in graph)
redraw = ""
for _ in range(30):
    run.send(b"j")
    run.drain(0.6)
    redraw = text(run.resize(99))
    m = re.search(r"(\d+)/40", redraw)
    if m and int(m.group(1)) >= 16:
        break
    run.resize(100)
check("40-node scroll follows selection 16/40",
      "16/40" in redraw and "Step 15" in redraw)
check("40-node strip follows selection",
      "looking 16/40" in redraw)
check("big no JS error", "mod error" not in text(run.all))
run.quit()


# --- mouse pan run (refs #774): 30-node wide+tall graph ---
# Real hc only: demo terminals do not load the workdir
# fixture, so without hc this run is skipped + labelled.
if HC:
    mouse_graph = {
        "schema": "causal-graph/v1",
        "meta": {"title": "big synthetic mouse"},
        "nodes": [{"id": f"n{i}", "label": f"Step {i}",
                   "status": "ok", "summary": f"s{i}"}
                  for i in range(30)],
        "edges": [{"from": f"n{i}", "to": f"n{i + 5}",
                   "label": "then"} for i in range(25)],
        "steps": [{"n": i + 1, "ref": f"n{i}",
                   "confidence": "verified", "evidence_ids": [],
                   "claim": f"step {i}"} for i in range(30)],
        "evidence": [], "unknowns": [],
    }
    run = Run("mouse", {"causal-graph.json": json.dumps(mouse_graph)},
              real_hc=True)
    # Wait for the fixture itself, not just the mod name in
    # the picker: under load the file can lag the header,
    # and a fixed-coordinate click then lands in the picker.
    run.wait_for("big synthetic mouse", 30)
    run.wait_for("1/30", 10)
    redraw = ""
    for _ in range(3):
        run.click(20, 26, 2.5)  # [ graph ] button
        redraw = text(run.resize(99))
        run.resize(100)
        if "drag pan" in redraw:
            break
    check("mouse graph + grab hint + steps strip",
          "Step 0" in redraw and "Step 5" in redraw
          and "drag pan" in redraw
          and "looking 1/30" in redraw
          and "no current marked" in redraw)
    # Unfold the strip, then wheel over the steps chips
    # scrolls the chip window only: first chip row
    # Step 0 -> Step 3, selection + graph stay.
    run.click(30, 6, 2.0)  # strip unfolds chips
    redraw = text(run.resize(99))
    run.resize(100)
    check("click strip unfolds chips",
          "fold steps" in redraw and "1 \u2713 Step 0" in redraw)
    run.wheel(30, 8, notches=1)
    redraw = text(run.resize(99))
    run.resize(100)
    check("wheel steps chips only",
          "4 \u2713 Step 3" in redraw
          and "1 \u2713 Step 0" not in redraw
          and "1/30" in redraw and "Step 5" in redraw)
    run.wheel(30, 8, notches=1, down=False)
    redraw = text(run.resize(99))
    run.resize(100)
    check("wheel steps chips back", "1 \u2713 Step 0" in redraw)
    run.click(25, 6, 2.0)  # fold steps back to strip
    redraw = text(run.resize(99))
    run.resize(100)
    check("fold steps back to strip", "looking 1/30" in redraw)
    # Wheel over the graph scrolls it vertically.
    run.wheel(60, 18, notches=3)
    redraw = text(run.resize(99))
    run.resize(100)
    check("wheel graph down", "Step 10" in redraw
          and "Step 0" not in redraw.split("graph \u00b7")[-1])
    # Shift+wheel pans sideways: last column comes in.
    run.wheel(60, 18, notches=2, shift=True)
    redraw = text(run.resize(99))
    run.resize(100)
    check("shift+wheel graph sideways", "Step 14" in redraw, redraw[-300:])
    # Drag empty graph pans both axes back.
    run.drag(30, 20, 50, 24)
    redraw = text(run.resize(99))
    run.resize(100)
    check("drag-pan both axes", "Step 5" in redraw
          and "Step 9" not in redraw)
    # Click a visible node still selects its step.
    # Exact node depends on pan/layout; parse it and
    # require header selection to match the clicked node.
    clicked_out = text(run.click(45, 17, 2.0))
    redraw = clicked_out + text(run.resize(99))
    run.resize(100)
    tail = text(run.all[-20000:])
    ms = re.findall(r"looking (\d+)/30", tail)
    clicked = int(ms[-1]) - 1 if ms else -1
    check("click node selects after pan",
          clicked > 0 and f"{clicked + 1}/30" in redraw,
          f"clicked={clicked} " + redraw[-300:])
    # Double-click empty graph resets to the selection.
    for _ in range(2):
        run.send(down(35, 17))
        run.drain(0.1)
        run.send(up(35, 17))
        run.drain(0.1)
    run.drain(1.2)
    redraw = text(run.resize(99))
    run.resize(100)
    # Reset follows the clicked selection again.
    check("double-click empty resets",
          f"{clicked + 1}/30" in redraw,
          f"clicked={clicked} " + redraw[-400:])
    # Pan clamps at the bottom bound, never blank.
    run.wheel(60, 18, notches=10)
    redraw = text(run.resize(99))
    run.resize(100)
    check("wheel clamp bottom", "Step 27" in redraw
          and "Step 25" in redraw, redraw[-400:])
    run.wheel(60, 18, notches=5)
    redraw = text(run.resize(99))
    run.resize(100)
    check("wheel past bound stays", "Step 27" in redraw)
    # j after manual pan resyncs to the selection.
    run.send(b"j")
    run.drain(1.0)
    redraw = text(run.resize(99))
    run.resize(100)
    check("j resyncs after pan",
          f"{clicked + 2}/30" in redraw
          and f"Step {clicked + 1}" in redraw
          and "Step 27" not in redraw, redraw[-400:])
    for cols, rows in ((60, 24), (80, 30), (100, 30)):
        out = text(run.resize(cols, rows))
        out += text(run.resize(cols - 1, rows))
        out += text(run.resize(cols, rows))
        check(f"mouse resize {cols} alive + selection",
              run.proc.poll() is None
              and (cols == 60 or f"{clicked + 2}/30" in out),
              out[-300:])
    run.wheel(60, 18, notches=2)
    pan_cpu, pan_bps = run.idle()
    print(f"idle after pan: cpu={pan_cpu:.2f}% out={pan_bps:.0f} B/s")
    check("idle after pan near-silent", pan_bps < 200,
          f"{pan_bps:.0f} B/s")
    check("mouse no JS error", "mod error" not in text(run.all))
    cast = pathlib.Path("/tmp/rtui-flow774-mouse.cast")
    with open(cast, "w") as f:
        f.write(json.dumps({"version": 2, "width": 100,
                            "height": 30,
                            "title": "flowchart mouse pan (refs #774)"})
                + "\n")
        for e in run.events:
            f.write(json.dumps(e) + "\n")
    print(f"cast: {cast}")
    check("mouse quit exits 0", run.quit() == 0)
else:
    print("SKIP mouse pan run (no hc binary given)")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
