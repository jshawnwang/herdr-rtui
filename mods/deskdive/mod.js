// deskdive — applet mod for a separate DeskDive process
// (refs #796, slice 1 observe-only). DeskDive is never
// embedded: a small helper (helper.py beside this file)
// owns the MCP stdio session to the pinned DeskDive
// binary; this mod is the remote control + status dot.
//
// Pin it: settings "pinned_mods": ["deskdive"] — the badge
// rides the pinned button and stays live while hidden.
// Discovery: applet config -> PATH -> beside herdr-rtui.
// Absent binary = named unavailable state, never a bare
// command-not-found. No actuation in slice 1: Observe /
// Health / Start / Stop only; the overlay pointing channel
// is X11 first, Wayland later (not claimed here).
// Run: cargo run -p herdr-rtui -- --mod mods/deskdive/mod.js
import {
  action, exec, exeDir, home, live, readFile, setBadge, source,
} from "herdr";
import { v_flex, h_flex, text, paragraph, button }
  from "ratatui-shell";

const COLOURS = {
  dim: "#6b7280", green: "#39ff14", amber: "#ffb000",
  red: "#ff4444",
};
const DOTS = {
  idle: ["○", "dim"], watching: ["●", "green"],
  acting: ["●", "green"], blocked: ["!", "amber"],
  handover: ["⇅", "amber"], error: ["×", "red"],
  unavailable: ["!", "amber"],
};

let view = {
  state: "unavailable", label: "not checked yet",
  workspace: "", target: "", bin: "", binSource: "",
  version: "", health: "", error: "", next: "",
  lastObserve: null, card: "", busy: "",
};
let helper = "";
let badgeShown = "";

function rtuiHome() {
  return home() + "/.config/herdr-rtui";
}
function configPath() {
  return rtuiHome() + "/mods/deskdive/config.json";
}
function statePath() {
  return rtuiHome() + "/mods/deskdive/state.json";
}
function helperCandidates() {
  const out = [];
  if (exeDir()) out.push(exeDir() + "/mods/deskdive/helper.py");
  out.push(rtuiHome() + "/mods/deskdive/helper.py");
  return out;
}

function publishBadge() {
  const dot = (DOTS[view.state] || DOTS.idle)[0];
  if (dot !== badgeShown) {
    badgeShown = dot;
    setBadge(dot);
  }
}

function readStateFile() {
  try {
    const f = readFile(statePath());
    const s = JSON.parse(f.text || "{}");
    if (s.state) view.state = s.state;
    if (s.label) view.label = s.label;
    if (s.workspace) view.workspace = s.workspace;
    if (s.target) view.target = s.target;
    if (s.last_observe) view.lastObserve = s.last_observe;
    if (s.error) view.error = s.error;
    publishBadge();
  } catch (e) { /* no state yet: keep current view */ }
}

async function runHelper(args) {
  const candidates = helper ? [helper] : helperCandidates();
  let lastErr = null;
  for (const cand of candidates) {
    try {
      const r = await exec("python3", [cand, ...args],
        { timeout: 30000 });
      helper = cand;
      const line = (r.stdout || "").trim().split("\n").pop();
      return JSON.parse(line || "{}");
    } catch (e) {
      lastErr = e;
    }
  }
  throw new Error(
    "deskdive helper unavailable (tried " +
    candidates.join(", ") + "): " +
    (lastErr && lastErr.message ? lastErr.message : lastErr) +
    " — install the deskdive mod folder or python3");
}

async function publishCard() {
  // Dashboard card via the existing web bridge
  // (publish-card); failure is a named gap, never silent.
  try {
    const cardFile = rtuiHome() + "/mods/deskdive/card.json";
    await runHelper(["card", "--state", statePath(),
      "--out", cardFile]);
    const rtui = exeDir() ? exeDir() + "/herdr-rtui" : "herdr-rtui";
    const r = await exec(rtui, ["publish-card", cardFile],
      { timeout: 10000 });
    view.card = r.code === 0
      ? "dashboard card: published"
      : "dashboard card: gap — publish-card exit " + r.code +
        " (daemon/web off?)";
  } catch (e) {
    view.card = "dashboard card: gap — " +
      (e && e.message ? e.message : e);
  }
}

async function discover() {
  view.busy = "discovering…";
  try {
    const d = await runHelper(["discover",
      "--config", configPath(), "--exe-dir", exeDir() || ""]);
    const cfg = d.config || {};
    view.workspace = cfg.workspace || view.workspace;
    view.target = cfg.target || view.target;
    if (d.found) {
      view.bin = d.path;
      view.binSource = d.source;
      view.error = "";
      view.next = "";
      if (view.state === "unavailable") {
        view.state = "idle";
        view.label = "idle";
      }
    } else {
      view.state = "unavailable";
      view.label = "unavailable";
      view.error = d.error || "deskdive binary not found";
      view.next = d.next || "";
    }
  } catch (e) {
    view.state = "error";
    view.label = "error";
    view.error = e && e.message ? e.message : String(e);
  }
  view.busy = "";
  publishBadge();
}

async function withBusy(label, fn) {
  view.busy = label;
  try {
    await fn();
  } catch (e) {
    view.state = "error";
    view.label = "error";
    view.error = e && e.message ? e.message : String(e);
  }
  view.busy = "";
  readStateFile();
  publishBadge();
  publishCard();
}

action("deskdive_discover", () => { discover(); });
action("deskdive_health", () => withBusy("health…", async () => {
  if (!view.bin) await discover();
  if (!view.bin) return;
  const h = await runHelper(["health", "--bin", view.bin]);
  view.version = h.version || "";
  view.health = h.ok
    ? "health ok" + (h.doctor_code === 0 ? " · doctor ok"
      : " · doctor exit " + h.doctor_code)
    : "health failed: " + (h.version_error || h.version || "?");
  if (!h.ok) {
    view.state = "error";
    view.label = "error";
    view.error = view.health;
  }
}));
action("deskdive_start", () => withBusy("starting…", async () => {
  if (!view.bin) await discover();
  if (!view.bin) return;
  await runHelper(["start", "--bin", view.bin,
    "--state", statePath(),
    "--workspace", view.workspace, "--target", view.target]);
  view.state = "watching";
  view.label = "watching";
}));
action("deskdive_stop", () => withBusy("stopping…", async () => {
  await runHelper(["stop", "--state", statePath()]);
  view.state = "idle";
  view.label = "idle";
}));
action("deskdive_observe", () => withBusy("observing…", async () => {
  if (!view.bin) await discover();
  if (!view.bin) return;
  const o = await runHelper(["observe", "--bin", view.bin,
    "--state", statePath()]);
  if (o.error) throw new Error(o.error);
  view.lastObserve = o;
  view.state = "watching";
  view.label = "watching";
}));

// Poll the helper state file; badge/dot follow colour-wins
// state the helper mapped (error > blocked > handover >
// acting > watching > idle).
setInterval(() => { if (live()) readStateFile(); }, 2000);
if (live()) {
  discover();
} else {
  view.label = "unavailable in " + source();
  view.error = "deskdive applet needs a live session; " +
    "demo/check/snapshot never spawn DeskDive";
  view.next = "open rtui live and pin \"deskdive\"";
  publishBadge();
}

export default function render() {
  const [dot, colour] = DOTS[view.state] || DOTS.idle;
  const last = view.lastObserve;
  const rows = [
    text(dot + " DeskDive · " + view.label,
      { bold: true, fg: COLOURS[colour] }),
    paragraph("workspace: " + (view.workspace || "(unset)") +
      " · target: " + (view.target || "(unset)")),
    paragraph(view.bin
      ? "binary: " + view.bin + " (" + view.binSource + ")" +
        (view.version ? " · " + view.version : "")
      : "binary: not found"),
  ];
  if (view.health) rows.push(paragraph(view.health));
  if (last) {
    rows.push(paragraph("last observe: " +
      (last.summary || "-") + " · " +
      (last.unchanged
        ? "ROI unchanged — no image"
        : "ROI changed — crop " + (last.image_bytes || 0) + " B")));
  } else {
    rows.push(paragraph("last observe: none yet"));
  }
  if (view.error) {
    rows.push(text("error: " + view.error,
      { fg: COLOURS.red }));
  }
  if (view.next) rows.push(paragraph("next: " + view.next));
  if (view.card) rows.push(paragraph(view.card));
  if (view.busy) rows.push(paragraph(view.busy));
  rows.push(paragraph(
    "Observe-only slice: no click/type/act. Overlay " +
    "pointing is X11 first, Wayland later."));
  rows.push(h_flex([
    button("Observe", "deskdive_observe"),
    button("Health", "deskdive_health"),
  ], { gap: 1 }));
  rows.push(h_flex([
    button("Start", "deskdive_start"),
    button("Stop", "deskdive_stop"),
    button("Close", "close"),
  ], { gap: 1 }));
  return v_flex(rows, { gap: 1 });
}
