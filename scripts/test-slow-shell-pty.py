#!/usr/bin/env python3
"""Real-hc PTY evidence for slow shell startup (refs #478).

A shell whose startup takes longer than the old 5s
auto-launch wait must not kill hc or block the TUI:
  auto-launch  no core alive: TUI opens promptly with a
               `starting shell…` pane, the shell appears
               and takes focus when ready, typing works
  restart      live terminals already exist: attach, no
               duplicate first shell is created
  prefix+c     same async spawn under the slow shell:
               placeholder pane first, shell when ready
  fast shell   unchanged: prompt promptly, no stuck
               placeholder
  failure      terminal creation fails: failed pane
               names the reason, never fake success

The slow step is simulated at the exact boundary rtui
sees: a `slow-hc` wrapper delays only `run` (terminal
creation) by 8s while `server start` passes through at
full speed, and $SHELL itself sleeps 6s before exec'ing
the real shell (heavy shell rc). On the reporting
machine `herdr-core server start` measured ~0.06s while
terminal creation exceeded rtui's old 5s wait; with the
hc in this environment `run --bg` returns in ~0.1s even
for a sleeping shell, so the wrapper reproduces the
command-timing shape, labelled as such.

Usage: python3 scripts/test-slow-shell-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. UNVERIFIED: other outer terminals,
Android, remote-machine panes, a shell rc that is slow
in ways other than delaying terminal creation.
"""
import fcntl
import json
import os
import pathlib
import pty
import re
import select
import shutil
import struct
import subprocess
import sys
import termios
import time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-slow-shell")
shutil.rmtree(BASE, ignore_errors=True)
for d in ("home", "rt", "state", "cfg", "cache", "bin"):
    (BASE / d).mkdir(parents=True)

SLOW_SHELL = BASE / "bin" / "slow-shell"
SLOW_SHELL.write_text(
    "#!/bin/sh\nsleep 6\nPS1='SLOWPROMPT$ ' exec /bin/sh \"$@\"\n")
SLOW_SHELL.chmod(0o755)
SLOW_HC = BASE / "bin" / "slow-hc"
SLOW_HC.write_text(
    "#!/bin/sh\n"
    "if [ \"$1\" = run ]; then sleep 8; fi\n"
    f"exec {HC} \"$@\"\n"
)
SLOW_HC.chmod(0o755)

ENV = {
    **os.environ,
    "HOME": str(BASE / "home"),
    "XDG_RUNTIME_DIR": str(BASE / "rt"),
    "XDG_STATE_HOME": str(BASE / "state"),
    "XDG_CONFIG_HOME": str(BASE / "cfg"),
    "XDG_CACHE_HOME": str(BASE / "cache"),
    "HC_SESSION": "slowshell1",
    "TERM": "xterm-256color",
    "SHELL": str(SLOW_SHELL),
    "PS1": "SLOWPROMPT$ ",
}
FAIL = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f" {detail}" if detail else ""))
    if not ok:
        FAIL.append(name)


def hc(*args, env=None):
    return subprocess.run([HC, *args], env=env or ENV,
                          capture_output=True, text=True)


def terminals():
    try:
        return json.loads(hc("ls", "--json").stdout).get("terminals", [])
    except Exception:
        return []


def strip(b):
    return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]", b" ", b).decode(errors="replace")


class Tui:
    def __init__(self, hc_path, env):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ,
                    struct.pack("HHHH", 30, 100, 0, 0))
        self.started = time.time()
        self.proc = subprocess.Popen(
            [BIN, "--hc-path", str(hc_path)],
            stdin=slave, stdout=slave, stderr=slave,
            env=env, cwd=str(BASE), close_fds=True)
        os.close(slave)
        self.out = b""

    def drain(self, sec):
        end = time.time() + sec
        while time.time() < end:
            ready, _, _ = select.select([self.master], [], [], 0.05)
            if ready:
                try:
                    chunk = os.read(self.master, 65536)
                except OSError:
                    break
                if not chunk:
                    break
                self.out += chunk

    def wait_for(self, text, timeout):
        """Seconds from start until `text` seen, or None."""
        deadline = time.time() + timeout
        while time.time() < deadline:
            if text in strip(self.out):
                return time.time() - self.started
            self.drain(0.1)
        return (time.time() - self.started
                if text in strip(self.out) else None)

    def send(self, data):
        os.write(self.master, data)

    def quit(self):
        try:
            self.send(b"\x02q")
            self.proc.wait(timeout=3)
        except Exception:
            self.proc.kill()
        os.close(self.master)


# --- phase 1: auto-launch from no core, slow shell ---
hc("server", "stop")
time.sleep(0.5)
tui = Tui(SLOW_HC, ENV)
t_placeholder = tui.wait_for("starting shell", 4)
check("auto-launch: TUI opens promptly with starting-shell pane",
      t_placeholder is not None and t_placeholder < 4,
      f"t={t_placeholder}")
t_prompt = tui.wait_for("SLOWPROMPT", 25)
check("auto-launch: no 5s kill / demo fallback",
      "did not exit" not in strip(tui.out)
      and "demo$" not in strip(tui.out))
check("auto-launch: slow shell appears", t_prompt is not None,
      f"t={t_prompt}")
tui.out = b""
tui.send(b"echo READY-$((40+2))\r")
t_echo = tui.wait_for("READY-42", 5)
check("auto-launch: typing works in the arrived shell",
      t_echo is not None)
check("auto-launch: exactly one terminal", len(terminals()) == 1,
      f"terminals={len(terminals())}")
tui.quit()

# --- phase 2: restart attaches, no duplicate shell;
#     prefix+c async under the same slow shell ---
tui = Tui(SLOW_HC, ENV)
t_prompt = tui.wait_for("SLOWPROMPT", 10)
check("restart: existing shell attaches promptly",
      t_prompt is not None and t_prompt < 5, f"t={t_prompt}")
time.sleep(1)
check("restart: no duplicate first shell",
      len(terminals()) == 1, f"terminals={len(terminals())}")
tui.out = b""
tui.started = time.time()
tui.send(b"\x02c")
t_placeholder = tui.wait_for("starting shell", 4)
check("prefix+c: placeholder pane first, UI not blocked",
      t_placeholder is not None and t_placeholder < 4,
      f"t={t_placeholder}")
t_prompt = tui.wait_for("SLOWPROMPT", 25)
check("prefix+c: slow shell arrives in the pane",
      t_prompt is not None, f"t={t_prompt}")
tui.out = b""
tui.send(b"echo PANE2-$((40+3))\r")
check("prefix+c: typing works in the new pane",
      tui.wait_for("PANE2-43", 5) is not None)
check("prefix+c: two terminals", len(terminals()) == 2,
      f"terminals={len(terminals())}")
tui.quit()

# --- phase 3: fast shell unchanged ---
hc("server", "stop")
time.sleep(0.5)
fast_shell = BASE / "bin" / "fast-shell"
fast_shell.write_text("#!/bin/sh\nPS1='FASTPROMPT$ ' exec /bin/sh \"$@\"\n")
fast_shell.chmod(0o755)
fast_env = {**ENV, "SHELL": str(fast_shell)}
tui = Tui(HC, fast_env)
t_prompt = tui.wait_for("FASTPROMPT", 8)
check("fast shell: prompt promptly",
      t_prompt is not None and t_prompt < 5, f"t={t_prompt}")
tui.out = b""
tui.send(b"echo FAST-$((40+4))\r")
check("fast shell: typing works",
      tui.wait_for("FAST-44", 5) is not None)
tui.quit()
hc("server", "stop")
time.sleep(0.5)

# --- phase 4: spawn failure shows reason in pane ---
fail_hc = BASE / "bin" / "fail-hc"
fail_hc.write_text(
    "#!/bin/sh\n"
    "if [ \"$1\" = run ]; then echo 'boom: cannot create terminal' >&2; exit 3; fi\n"
    f"exec {HC} \"$@\"\n"
)
fail_hc.chmod(0o755)
tui = Tui(fail_hc, fast_env)
t_failed = tui.wait_for("starting shell failed", 8)
check("failure: failed pane names the reason",
      t_failed is not None and "boom" in strip(tui.out),
      f"t={t_failed}")
check("failure: no terminal created", len(terminals()) == 0,
      f"terminals={len(terminals())}")
tui.quit()
hc("server", "stop")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
