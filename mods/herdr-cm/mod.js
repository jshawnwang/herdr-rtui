// herdr-cm — codemode-style orchestration as a mod.
//
// Built-in in herdr-rtui; the same package installs in
// herdr-app (copy this directory to
// ~/.config/herdr-app/mods/herdr-cm/, rename mod.js to
// main.js, keep mod.json). No CLI: panel + scripts only.
//
// Job panel, plain live/demo + config status, run the
// bundled example script through the restricted tools
// object, audit log. spawn/wait/inspect ride the typed hc
// binding (terminal.run/wait/read/list) when the client
// provides it with live hc; demo / a client without it
// degrades with a clear error. Worktrees ride the typed
// herdr.worktree binding (create/list/remove/collect,
// host-derived repo) the same way. tools.llm.* ride the
// typed herdr.llmComplete binding (tool-less, untrusted
// input delimited, per-job call budget from config);
// demo / no provider or API key reject host-side, keys
// never enter mod JS. The vendored pi-ai subset
// (vendor/pi-ai) lazy-loads on first LLM use to price
// null-cost host results; see docs/herdr-cm.md.
import { View, div } from "gpui-kit";
import { v_flex, h_flex, Button } from "gpui-base";
import {
  terminals, agents, theme, platform, live, source,
} from "herdr";
import { runScript } from "./lib/core.js";
import { loadConfig } from "./lib/config.js";
import { handoverScript, handoverPlan, llmPreflight } from "./lib/handover.js";

// Panel example = scripts/doctor.js body (keep in sync;
// conformance checks the script file with a mock provider).
const EXAMPLE = [
  "const checks = [",
  "  { name: \"disk\", argv: [\"sh\", \"-c\", \"df -h . | tail -1\"] },",
  "  { name: \"memory\", argv: [\"sh\", \"-c\",",
  "    \"free -m 2>/dev/null | head -2 || vm_stat | head -3\"] },",
  "  { name: \"uptime\", argv: [\"sh\", \"-c\", \"uptime\"] },",
  "];",
  "// 1) Fan out: one worker terminal per check, in parallel.",
  "const workers = await Promise.all(checks.map(async (c) => {",
  "  // spawn({argv}) -> {terminal, ...}",
  "  const spawned = await tools.herdr.spawn({ argv: c.argv });",
  "  const terminal = spawned.terminal || spawned.address;",
  "  // wait({terminal}) -> {exit_code, ...} (real completion)",
  "  const waited = await tools.herdr.wait({ terminal });",
  "  // inspect({terminal, lines}) -> {status, text, ...} capped",
  "  const seen = await tools.herdr.inspect({ terminal, lines: 20 });",
  "  const raw = seen.text || seen.tail || seen.output ||",
  "    JSON.stringify(seen);",
  "  return {",
  "    name: c.name,",
  "    exitCode: waited.exit_code ?? null,",
  "    output: String(raw).slice(0, 1000),",
  "  };",
  "}));",
  "",
  "// Branch in code: only spend an LLM call on the evidence.",
  "const failed = workers.filter((w) => w.exitCode !== 0);",
  "const evidence = workers.map((w) =>",
  "  \"## \" + w.name + \" (exit \" + w.exitCode + \")\\n\" + w.output",
  ").join(\"\\n\");",
  "",
  "// 2) Judge: triage({input, prompt}) -> {text, value:",
  "//    {category, priority, summary, nextAction}, model, usage}",
  "const judged = await tools.llm.triage({",
  "  input: evidence,",
  "  prompt: \"Triage these machine checks. Is anything \" +",
  "    \"unhealthy (disk nearly full, memory pressure, failed \" +",
  "    \"check)? Answer with the structured verdict.\",",
  "});",
  "const verdict = judged.value || { summary: judged.text };",
  "",
  "// 3) Notify only when it matters: notify({title, body}).",
  "if (verdict.priority === \"high\" || failed.length) {",
  "  await tools.herdr.notify({",
  "    title: \"herdr-cm doctor: \" + (verdict.priority || \"failed\"),",
  "    body: verdict.summary || judged.text,",
  "  });",
  "}",
  "// 4) Return structured + capped, not a screen dump.",
  "return {",
  "  workers: workers.map((w) => ({",
  "    name: w.name, exitCode: w.exitCode })),",
  "  failed: failed.length,",
  "  verdict,",
  "  model: judged.model,",
  "  usage: judged.usage,",
  "  costUsd: judged.costUsd,",
  "};",
].join("\n");

function hostFn(name) {
  try {
    const h = globalThis.herdr;
    return h && typeof h[name] === "function" ? h[name] : null;
  } catch (_e) { return null; }
}

export default class HerdrCm extends View {
  init(props, cx) {
    this.result = null;
    this.running = false;
    this.job = { cancelled: false };
    this.configStatus = "config: checking…";
    this.config = null;
    this.handoverLabel = "";
    this.refreshConfig().then(() => cx.notify());
  }

  // Host-resolved config path (rtui herdrCmConfig: same
  // file host llmComplete reads) wins; home fallback only
  // for clients without it (herdr-app, GUI unverified).
  async refreshConfig() {
    const path = hostFn("herdrCmConfig")?.() ||
      hostFn("home")?.();
    const s = await loadConfig(hostFn("readTextFile"), path);
    this.config = s.config;
    let label = "";
    try {
      const plan = handoverPlan(s.config);
      label = "handover " + plan.from + "→" + plan.to +
        (plan.standIns ? " (stand-ins)" : "");
    } catch (e) {
      label = "handover config error: " +
        String((e && e.message) || e);
    }
    this.handoverLabel = label;
    this.configStatus = "config: " + s.state + " " + s.path +
      (s.unknown.length
        ? " (unknown: " + s.unknown.join(", ") + ")" : "");
    return s;
  }

  failResult(e) {
    return { ok: false, ms: 0, audit: [], truncated: false,
      text: String((e && e.message) || e) };
  }

  setHandover(state) {
    try { hostFn("handoverState")?.(state); } catch (_e) {}
  }

  platformAdapter() {
    const notify = hostFn("notify");
    const hc = hostFn("hc");
    const worktree = hostFn("worktree");
    const llmComplete = hostFn("llmComplete");
    // Typed hc call. herdr-rtui: herdr.hc(method, params,
    // {timeoutMs}) with an allowlist + caps, rejecting in
    // demo/snapshot. herdr-app: uses its hc()/notify where
    // present — same call shape assumed, GUI parity
    // UNVERIFIED; any throw/reject propagates as the tool
    // error instead of a faked result.
    const callHc = async (method, params, timeoutMs) => {
      if (!hc) {
        throw new Error("herdr.hc binding not available " +
          "in this client (spawn/wait/inspect need live hc)");
      }
      return hc(method, params,
        timeoutMs ? { timeoutMs } : undefined);
    };
    const terminalOf = (opts) =>
      opts.terminal || opts.address || opts.id || null;
    return {
      listTerminals: async () =>
        terminals().map((t) => ({
          title: t.title || t.name || t.address || "(terminal)",
          status: t.status || "unknown",
        })),
      notify: async (opts) => {
        if (!notify) {
          return { delivered: false,
            reason: "notify binding not available in this client" };
        }
        try {
          const queued = await notify(
            { title: opts.title, body: opts.body });
          // rtui returns false when its queue is full (host
          // rate-limit coalescing still counts as delivered).
          return queued === false
            ? { delivered: false, reason: "notify queue full (dropped)" }
            : { delivered: true };
        } catch (e) {
          return { delivered: false, reason: String(e.message || e) };
        }
      },
      // spawn({argv|cwd|env|labels|parent|timeoutMs}) or
      // spawn({line, ...}) -> terminal.run result.
      spawn: async (opts) => {
        const params = {};
        for (const k of ["argv", "line", "cwd", "env", "labels", "parent"])
          if (opts[k] !== undefined) params[k] = opts[k];
        return callHc("terminal.run", params, opts.timeoutMs);
      },
      // wait({terminal, timeoutMs}) -> terminal.wait result
      // (exit_code/signal from hc, never screen-inferred).
      wait: async (opts) => {
        const terminal = terminalOf(opts);
        if (!terminal)
          throw new Error("herdr.wait: opts.terminal is required");
        return callHc("terminal.wait", { terminal }, opts.timeoutMs);
      },
      // inspect({terminal, lines}) -> snapshot status +
      // terminal.read; inspect({}) -> terminal.list.
      inspect: async (opts) => {
        const terminal = terminalOf(opts);
        if (!terminal) return callHc("terminal.list", {});
        const read = await callHc("terminal.read",
          { terminal, lines: opts.lines ?? 0 }, opts.timeoutMs);
        const row = terminals().find(
          (t) => t.address === terminal || t.label === terminal);
        return {
          terminal,
          status: row ? row.status : null,
          title: row ? row.title : null,
          read,
        };
      },
      // worktree(action, params, {timeoutMs}) -> typed
      // herdr.worktree host op. herdr-rtui provides it with
      // live hc; a client without it (herdr-app today, demo)
      // throws clearly — parity UNVERIFIED, never faked.
      worktree: async (action, params, opts) => {
        if (!worktree) {
          throw new Error("herdr.worktree binding not available " +
            "in this client (worktrees need the typed host " +
            "binding with live hc)");
        }
        return worktree(action, params, opts);
      },
      // llmComplete(params) -> typed herdr.llmComplete host
      // op: herdr.llmComplete(params, {timeoutMs}), so
      // timeoutMs moves to the options argument. Provider,
      // model default, and API key are host-side (config
      // providers.*/api_key_env); demo / no key reject
      // host-side and propagate. A client without the
      // binding (herdr-app today) throws clearly — parity
      // UNVERIFIED, never faked.
      llmComplete: async (params) => {
        if (!llmComplete) {
          throw new Error("herdr.llmComplete binding not " +
            "available in this client (tools.llm.* need the " +
            "typed host binding with a configured " +
            "provider/API key)");
        }
        const { timeoutMs, ...rest } = params || {};
        return llmComplete(rest,
          timeoutMs ? { timeoutMs } : undefined);
      },
    };
  }

  async runExample(cx) {
    if (this.running) return;
    this.setHandover("idle"); // human action acks CM⇅
    this.running = true;
    this.job = { cancelled: false };
    cx.notify();
    try {
      await this.refreshConfig();
      this.result = await runScript(
        EXAMPLE, this.platformAdapter(), this.job,
        { config: this.config || undefined });
    } catch (e) {
      this.result = this.failResult(e);
    }
    this.running = false;
    cx.notify();
  }

  // Built-in handover: config only, no user JS. Agents
  // from [agents.*] + [handover] in config.toml (defaults:
  // harmless stand-ins); shipped script in lib/handover.js.
  async runHandover(cx) {
    if (this.running) return;
    this.running = true;
    this.job = { cancelled: false };
    cx.notify();
    try {
      // Fresh config + preflight BEFORE spawning A:
      // live hc, llm binding, configured agents (strict),
      // configured LLM provider/model. Any failure spawns
      // nothing and shows red CM×.
      await this.refreshConfig();
      const isLive = (() => { try { return live(); }
        catch (_e) { return false; } })();
      if (!isLive)
        throw new Error("handover: demo/no live hc — " +
          "nothing spawned");
      if (!hostFn("llmComplete"))
        throw new Error("handover: llmComplete binding " +
          "not available in this client — nothing spawned");
      handoverPlan(this.config || undefined);
      llmPreflight(this.config || undefined);
      const source = handoverScript(this.config || undefined);
      this.setHandover("running"); // green CM●
      cx.notify();
      this.result = await runScript(
        source, this.platformAdapter(), this.job,
        { config: this.config || undefined });
    } catch (e) {
      this.result = this.failResult(e);
    }
    this.running = false;
    // Yellow CM⇅ waiting human; error red CM×; cancel idle.
    this.setHandover(this.result && this.result.ok
      ? "waiting"
      : this.job.cancelled ? "idle" : "error");
    cx.notify();
  }

  render(cx) {
    const t = theme();
    const isLive = (() => { try { return live(); } catch (_e) {
      return false; } })();
    const src = (() => { try { return source(); } catch (_e) {
      return ""; } })();
    const rows = (() => { try { return agents(); } catch (_e) {
      return []; } })();
    const line = (s, color) => div().text_size(12)
      .text_color(color || t.foreground).child(s);
    const btn = (id, label, fn) =>
      Button.new(id).px(6).py(2).rounded(6)
        .bg(t.raised).cursor_pointer()
        .on_click(fn).child(label);
    // Compact: buttons in 2 short rows near the top so
    // Run handover + Cancel stay visible at 60/80 cols
    // (stacked tall buttons overflowed below the fold).
    const kids = [
      line("herdr-cm · codemode mod · " + platform() +
        " · " + (isLive ? "hc: live" : "hc: demo — " + src),
        isLive ? t.foreground : t.blocked),
      line(this.configStatus, t.muted),
      line((this.handoverLabel || "handover …") + " · " +
        rows.length + " agent(s) visible", t.muted),
      h_flex().gap(4)
        .child(btn("herdr-cm-handover",
          this.running ? "Running…" : "Run handover",
          (_e, c) => this.runHandover(c)))
        .child(btn("herdr-cm-cancel", "Cancel", (_e, c) => {
          this.job.cancelled = true;
          if (!this.running) this.setHandover("idle");
          c.notify();
        })),
      h_flex().gap(4)
        .child(btn("herdr-cm-run",
          this.running ? "Running…" : "Run example script",
          (_e, c) => this.runExample(c))),
    ];
    if (this.result) {
      const audit = this.result.audit || [];
      kids.push(line(
        (this.result.ok ? "ok" : "error") + " · " +
        (this.result.ms ?? 0) + " ms · tools: " +
        (audit.join(", ") || "none"),
        this.result.ok ? t.foreground : t.blocked));
      const lines = String(this.result.text || "").split("\n");
      for (const l of lines.slice(0, 8)) {
        kids.push(line(l, t.muted));
      }
      if (this.result.truncated || lines.length > 8) {
        kids.push(line("…[truncated]", t.muted));
      }
    } else {
      kids.push(line(
        "example: doctor (disk/memory/uptime + verdict)",
        t.muted));
    }
    kids.push(line(isLive
      ? "spawn/wait/inspect + worktree + llm: typed " +
        "host bindings (live; key host-side)"
      : "spawn/wait/inspect + llm: need live hc + " +
        "configured provider/key (demo rejects)", t.muted));
    kids.push(line(
      "runner: vendored pi-codemode (same-realm, not a sandbox)",
      t.muted));
    return v_flex().p(8).gap(4).bg(t.background).children(kids);
  }
}
