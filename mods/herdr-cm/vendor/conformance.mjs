// herdr-cm vendor conformance checks (node-runnable):
//   node mods/herdr-cm/vendor/conformance.mjs
// Adapted from upstream pi-codemode test shapes
// (source/declarations/sandbox, MIT) against the vendored
// subset + same-realm launcher. Worker/isolation/
// deterministic cases are dropped: same-realm cannot
// claim them (see patches/0001). Exits nonzero on failure.
import assert from "node:assert";
import { parseCodemodeSource } from
  "./pi-codemode/dist/source.js";
import { renderDeclarations } from
  "./pi-codemode/dist/declarations.js";
import { runScript } from "../lib/core.js";

let n = 0;
const ok = (name) => { n++; console.log("ok -", name); };

// source: plain, options line, malformed options
assert.equal(parseCodemodeSource("return 1").code, "return 1");
const parsed = parseCodemodeSource(
  '// @options: {"timeout_ms": 5000}\nreturn 1');
assert.equal(parsed.options.timeoutMs, 5000);
assert.throws(() => parseCodemodeSource(
  '// @options: {"nope": 1}\nreturn 1'));
assert.throws(() => parseCodemodeSource("  "));
ok("source @options parsing");

// declarations: tool signature rendering is pure
const decl = renderDeclarations({ tools: [{
  name: "herdr__spawn",
  description: "spawn a worker",
  inputSchema: { type: "object",
    properties: { argv: { type: "array",
      items: { type: "string" } } } },
}] });
assert.ok(JSON.stringify(decl).includes("spawn"), decl);
ok("declarations rendering");

const platform = {
  listTerminals: async () => [{ title: "a", status: "idle" }],
  notify: async () => ({ delivered: true }),
  spawn: async (o) => ({ terminal: "t-" + o.argv[1] }),
  wait: async (o) => ({ exit_code: 0, terminal: o.terminal }),
  inspect: async (o) => ({ terminal: o.terminal, status: "done" }),
  worktree: async (action, params) => action === "create"
    ? { path: "/wt/" + params.job + "/" + params.worker,
        branch: "herdr-cm/" + params.job + "/" + params.worker,
        baseSha: "abc" }
    : { action, params },
};
const job = () => ({ cancelled: false });

// tools namespace + store/load + text/console output
let r = await runScript(
  'const rows = await tools.herdr.list();' +
  'text("hi"); console.log("c"); store("k", {v: 1});' +
  'return {n: rows.length, k: load("k"), all: ALL_TOOLS.length};',
  platform, job());
assert.equal(r.ok, true, r.text);
assert.deepEqual(r.output, ["hi", "c"]);
assert.ok(r.text.includes('"all": 12'), r.text);
ok("tools/store/output through prelude");

// fan-out: parallel spawn+wait, structured collect
r = await runScript(
  'return await Promise.all(["a","b"].map(async (name) => {' +
  'const s = await tools.herdr.spawn({argv: ["sh", name]});' +
  'const w = await tools.herdr.wait({terminal: s.terminal});' +
  'return {name, code: w.exit_code};}));',
  platform, job());
assert.equal(r.ok, true, r.text);
assert.equal(r.calls.filter((c) => c.status === "ok").length, 4);
ok("fan-out spawn/wait");

// second run same realm; host console untouched
const hostLog = console.log;
r = await runScript("return 2;", platform, job());
assert.equal(r.ok, true, r.text);
assert.equal(console.log, hostLog);
ok("second run, realm globals untouched");

// unknown tool: prelude suggestion error, not a crash
r = await runScript("await tools.herdr.nope();", platform, job());
assert.equal(r.ok, false);
assert.ok(r.text.includes("does not exist"), r.text);
ok("unknown tool error");

// script error + syntax error settle as script errors
r = await runScript('throw new Error("boom")', platform, job());
assert.equal(r.text, "boom");
r = await runScript("return (", platform, job());
assert.equal(r.ok, false);
ok("script/syntax errors");

// @options timeout_ms shortens the budget
r = await runScript(
  '// @options: {"timeout_ms": 50}\nawait sleep(5000); return 1;',
  platform, job());
assert.equal(r.ok, false);
assert.ok(r.text.includes("budget exceeded"), r.text);
ok("@options timeout");

// worktree tools + spawn({worktree}) + collect compose
r = await runScript(
  'const s = await tools.herdr.spawn({argv: ["sh", "x"],' +
  ' worktree: {job: "j1", worker: "w1"}});' +
  'const c = await tools.herdr.collect(' +
  '{terminal: s.terminal, job: "j1", worker: "w1"});' +
  'const l = await tools.herdr.worktree.list({});' +
  'return {path: s.worktree.path, branch: s.worktree.branch,' +
  ' collectAction: c.worktree.action, listAction: l.action};',
  platform, job());
assert.equal(r.ok, true, r.text);
assert.ok(r.text.includes("/wt/j1/w1"), r.text);
ok("worktree spawn/collect/list tools");

// cancel between awaits discards in-flight result
const j = job();
const p = runScript(
  "await sleep(100); await tools.herdr.list(); return 1;",
  platform, j);
setTimeout(() => { j.cancelled = true; }, 20);
r = await p;
assert.equal(r.ok, false);
assert.ok(r.text.includes("cancelled"), r.text);
ok("cooperative cancel");

console.log("conformance: " + n + " checks passed");
