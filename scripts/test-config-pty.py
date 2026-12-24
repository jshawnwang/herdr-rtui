#!/usr/bin/env python3
"""Real-hc PTY evidence for /config hub (#636, D+K1).

Usage: python3 scripts/test-config-pty.py <rtui-bin> <hc-bin>
Exit 0 = all pass. Isolated HOME/session; real hc + sh.
Covers: picker /config, panel both pages at 60/80/100,
filter, theme+icons+boolean live change, direct set +
invalid, Esc restores COMMAND, TYPE / untouched,
settings.json unknown key preserved, --no-config
read-only, invalid settings.json not clobbered, Keys page
user + disabled rows, CLI source row.
"""
import fcntl, json, os, pathlib, pty, re, select, shutil, signal, struct, subprocess, sys, termios, time

BIN = str(pathlib.Path(sys.argv[1]).resolve())
HC = str(pathlib.Path(sys.argv[2]).resolve())
BASE = pathlib.Path("/tmp/rtui-config636")
shutil.rmtree(BASE, ignore_errors=True)
HOME, WORK = BASE / "home", BASE / "work"
for d in (HOME, WORK, BASE/"rt", BASE/"state", BASE/"cfg", BASE/"cache"):
    d.mkdir(parents=True)
RTUI = BASE/"cfg"/"herdr-rtui"; RTUI.mkdir(parents=True)
SETTINGS = RTUI/"settings.json"; KEYS = RTUI/"keys.json"
SETTINGS.write_text(json.dumps({"theme":"ink","unknown_keep":123}))
KEYS.write_text(json.dumps({"global":{"ctrl-alt-c":"help","ctrl-alt-d":""}}))
ENV = {**os.environ, "HOME":str(HOME), "XDG_RUNTIME_DIR":str(BASE/"rt"),
 "XDG_STATE_HOME":str(BASE/"state"), "XDG_CONFIG_HOME":str(BASE/"cfg"),
 "XDG_CACHE_HOME":str(BASE/"cache"), "HC_SESSION":"config636",
 "TERM":"xterm-256color", "SHELL":"/bin/sh"}
FAIL=[]
def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ")+name+(f" {detail}" if detail and not ok else ""))
    if not ok: FAIL.append(name)
def hc(*args): return subprocess.run([HC,*args],env=ENV,capture_output=True,text=True)
def strip(b): return re.sub(rb"\x1b\[[0-9;?]*[A-Za-z]",b" ",b).decode(errors="replace")

def run_tui(sends, cols=100, rows=30, settle=0.9, extra=()):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH",rows,cols,0,0))
    proc = subprocess.Popen([BIN,"--hc-path",HC,*extra],stdin=slave,stdout=slave,
        stderr=slave,env=ENV,cwd=str(WORK),close_fds=True)
    os.close(slave); out=b""
    def drain(sec):
        nonlocal out
        end=time.time()+sec
        while time.time()<end:
            r,_,_=select.select([master],[],[],0.05)
            if r:
                try: chunk=os.read(master,65536)
                except OSError: break
                if not chunk: break
                out+=chunk
    deadline=time.time()+20
    while b"COMMAND" not in out and time.time()<deadline: drain(0.2)
    drain(1.2)
    for w in (cols-2,cols):
        fcntl.ioctl(master,termios.TIOCSWINSZ,struct.pack("HHHH",rows,w,0,0))
        os.kill(proc.pid,signal.SIGWINCH); drain(0.6)
    frames=[strip(out)]; out=b""
    for data in sends:
        if isinstance(data,tuple) and data[0]=="resize":
            fcntl.ioctl(master,termios.TIOCSWINSZ,struct.pack("HHHH",rows,data[1],0,0))
            os.kill(proc.pid,signal.SIGWINCH); drain(settle)
        elif isinstance(data,(int,float)): drain(data)
        else: os.write(master,data); drain(settle)
        frames.append(strip(out)); out=b""
    if proc.poll() is None:
        os.write(master,b"\x1b\x02q"); drain(0.6)
    try: proc.wait(timeout=3)
    except subprocess.TimeoutExpired: proc.kill()
    os.close(master)
    return frames

r=hc("run","--bg","--name","shell1","--cwd",str(WORK),"/bin/sh")
check("seed shell", r.returncode==0, r.stderr.strip())
time.sleep(2)

# Run 1 (100 cols): picker, panel, filter theme, cycle theme,
# filter icons cycle, filter motion toggle, Keys page, Esc.
frames=run_tui([
 b"/",1.0,                       # picker
 b"config",1.0,
 b"\r",1.2,                      # panel Settings
 b"theme",0.8,                   # filter (t,h,e,m,e typed)
 b"\x1b[C",1.5,                  # Right: ink -> moss
 b"\x7f\x7f\x7f\x7f\x7f",0.6,    # clear filter
 b"icons",0.8,
 b"\x1b[C",1.5,                  # unicode -> ascii
 b"\x7f\x7f\x7f\x7f\x7f",0.6,
 b"motion",0.8,
 b"\r",1.5,                      # Enter: true -> false
 b"\x7f\x7f\x7f\x7f\x7f\x7f",0.6,
 b"\t",1.0,                      # Keys page
 ("resize",98),("resize",100),  # full redraw frame
 b"ctrl-alt",0.8,                # filter keys
 b"\x1b",1.0,                    # Esc close
 ("resize",98),("resize",100),
])
j="".join(frames)
check("picker lists /config", "/config" in j, j[-800:])
check("panel Settings title+path", "[Settings] Keys" in j and "settings.json" in j, j[-800:])
check("theme row ink settings source", "theme" in j and "ink" in j, j[-800:])
check("theme cycled saved toast", "theme=moss" in j and "saved" in j, j[-800:])
check("icons cycled live (ascii chrome)", "CMo" in j or "icons=ascii" in j, j[-800:])
check("motion toggled saved toast", "motion=false" in j, j[-800:])
check("Keys page title/footer", "Settings [Keys]" in j and "keys.json" in j, j[-800:])
check("Keys user row", "ctrl-alt-c" in j, j[-800:])
check("Keys disabled row honest", "ctrl-alt-d" in j and "disabled" in j, j[-800:])
check("Esc closed panel", "/config closed" in j, j[-800:])
data=json.loads(SETTINGS.read_text())
check("settings.json values+unknown preserved",
  data.get("theme")=="moss" and data.get("icons")=="ascii"
  and data.get("motion")==False and data.get("unknown_keep")==123, str(data))

# Run 2 (80 cols): direct set, invalid, unknown, at-row, TYPE /.
frames=run_tui([
 b"/config theme paper\r",1.8,
 b"/config theme bogus\r",1.2,
 b"\x1b",0.6,
 b"/config them paper\r",1.2,
 b"\x1b",0.6,
 b"/config icons\r",1.2,         # panel at icons row
 b"\x1b",0.8,
 b"i",0.8,                       # TYPE
 b"echo type-slash-ok\r",1.5,
 b"/",0.8,                       # TYPE / is program's
 b"\r",1.0,
], cols=80)
j="".join(frames)
check("direct /config theme paper saved", "theme=paper" in j and "saved" in j, j[-800:])
check("invalid value hint allowed", "allowed:" in j, j[-800:])
check("unknown key closest hint", "closest: theme" in j, j[-800:])
check("at-row panel filter icons", "filter: icons" in j, j[-800:])
check("TYPE echo ran", "type-slash-ok" in j, j[-800:])
data=json.loads(SETTINGS.read_text())
check("direct saved, invalid saved nothing",
  data.get("theme")=="paper" and data.get("unknown_keep")==123, str(data))

# Run 3 (60 cols): panel fits, CLI source row.
frames=run_tui([b"/config\r",1.2,b"\x1b",0.8], cols=60, extra=("--theme","ink"))
j="".join(frames)
check("60col panel + CLI source", "[Settings] Keys" in j and "CLI" in j, j[-800:])

# Run 4: --no-config read-only.
frames=run_tui([b"/config\r",1.2,b"\x1b[C",1.0,b"\x1b",0.8],
               cols=80, extra=("--no-config",))
j="".join(frames)
check("--no-config read-only reason", "read-only" in j and "--no-config" in j, j[-800:])

# Run 5: invalid settings.json shown, not clobbered.
SETTINGS.write_text("not json {")
frames=run_tui([b"/config\r",1.2,b"\x1b[C",1.0,b"\x1b",0.8], cols=80)
j="".join(frames)
check("invalid settings shown read-only", "not a JSON object" in j, j[-800:])
check("invalid settings not clobbered", SETTINGS.read_text()=="not json {")

print("FAILURES:", FAIL if FAIL else "none")
sys.exit(1 if FAIL else 0)
