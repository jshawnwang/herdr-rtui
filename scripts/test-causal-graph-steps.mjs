#!/usr/bin/env node
// Steps-preview tests for mods/causal-graph/steps.js
// (refs #778): chips in detail, glyph strip in graph,
// current (doing) distinct from selected (looking).
// Run: node scripts/test-causal-graph-steps.mjs
import { cellWidth, chipLabel, chipRows, stripLabel, windowRows }
  from "../mods/causal-graph/steps.js";

let pass = 0, fail = 0;
const check = (name, ok, extra = "") => {
  console.log((ok ? "PASS " : "FAIL ") + name + (ok ? "" : " " + extra));
  ok ? pass++ : fail++;
};

const items = [
  { n: 1, ref: "start", label: "Start", status: "ok", kind: "step" },
  { n: 2, ref: "checks", label: "Checks pass?", status: "unknown",
    kind: "decision" },
  { n: 3, ref: "build", label: "Build", status: "unknown",
    kind: "job", current: true },
  { n: 4, ref: "publish", label: "Publish", status: "ok", kind: "job" },
  { n: 5, ref: "stop", label: "Stop", status: "bad", kind: "end" },
  { n: 6, ref: "done", label: "Done", status: "ok", kind: "end" },
];

// Chips: selected > marker, current ▶ + label, bad glyph.
check("chip current marker + label",
  chipLabel(items[2], {}) === " ▶3 ? Build", chipLabel(items[2], {}));
check("chip selected distinct from current",
  chipLabel(items[5], { selected: true }) === ">6 ● Done");
check("chip selected+current both markers",
  chipLabel(items[2], { selected: true }) === ">▶3 ? Build");
check("chip bad glyph wins over end shape",
  chipLabel(items[4], {}).includes("✗"));
check("chip ascii markers",
  chipLabel(items[2], { ascii: true, selected: true }) === "> >>3 ? Build" &&
  chipLabel(items[0], { ascii: true }) === " 1 + Start");
const rows = chipRows(items, { selected: 0 });
check("chips wrap to rows within budget",
  rows.length >= 2 && rows.flat().length === 6 &&
  rows.every((r) => r.reduce((a, i) =>
    a + cellWidth(chipLabel(items[i], { selected: i === 0 })) + 5, 0) <= 54),
  JSON.stringify(rows));

// Strip: current expanded while selected elsewhere.
const strip = stripLabel(items, { selected: 5 });
check("strip expands current, looking elsewhere",
  strip.includes("▶3 Build") && strip.includes("looking 6/6 Done · end"),
  strip);
check("strip one line within budget",
  !strip.includes("\n") && cellWidth(strip) <= 54, strip);
check("strip selected glyph bracketed",
  strip.includes("[●]"), strip);
const stripSelCur = stripLabel(items, { selected: 2 });
check("strip selected=current, no duplicate looking",
  stripSelCur.includes("▶3 Build") && !stripSelCur.includes("looking"),
  stripSelCur);

// No current marked: honest, never guessed.
const noCur = items.map(({ current, ...rest }) => rest);
const stripNone = stripLabel(noCur, { selected: 1 });
check("strip no-current honest label",
  stripNone.includes("no current marked") &&
  stripNone.includes("looking 2/6") && !stripNone.includes("▶"),
  stripNone);
// Current filtered out: named, not "no current marked".
const stripOut = stripLabel(noCur, { selected: 0, currentOutside: "Build" });
check("strip current filtered out named",
  stripOut.includes("▶Build (filtered out)") &&
  !stripOut.includes("no current marked"), stripOut);
// Ascii strip: no unicode glyphs.
const stripAscii = stripLabel(items, { selected: 5, ascii: true });
check("strip ascii",
  stripAscii.includes(">>3 Build") && !/[○◆●▶─]/.test(stripAscii),
  stripAscii);

// 40 steps: strip stays one budgeted line, current +
// looking both visible, chips window follows selection.
const big = Array.from({ length: 40 }, (_, i) => ({
  n: i + 1, ref: "n" + i, label: "Step " + i,
  status: i === 7 ? "bad" : "ok", kind: "step",
  current: i === 20,
}));
const bigStrip = stripLabel(big, { selected: 39 });
check("40-node strip one line, current+looking visible",
  cellWidth(bigStrip) <= 54 && bigStrip.includes("▶21 Step 20") &&
  bigStrip.includes("looking 40/40"), bigStrip);
const bigRows = chipRows(big, { selected: 39 });
const win = windowRows(bigRows, 39, 6);
check("40-node chips window follows selection",
  win.rows.flat().includes(39) && win.rows.length <= 6 &&
  win.total > 6, JSON.stringify(win));
const win0 = windowRows(bigRows, 0, 6);
check("chips window at start", win0.start === 0 &&
  win0.rows.flat().includes(0));

// Long labels truncate, never overflow.
const long = [{ n: 1, ref: "a", label: "A very long step label here",
  status: "ok", kind: "step", current: true },
  { n: 2, ref: "b", label: "Another quite long label",
    status: "bad", kind: "step" }];
check("long labels truncated in chip+strip",
  cellWidth(chipLabel(long[0], {})) <= 24 &&
  cellWidth(stripLabel(long, { selected: 1 })) <= 54,
  stripLabel(long, { selected: 1 }));

console.log(pass + " pass, " + fail + " fail");
process.exit(fail ? 1 : 0);
