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
    loadConfig(hostFn("readTextFile"), hostFn("home")?.())
      .then((s) => {
        // Kept for runScript: budgets.max_llm_calls_per_job
        // / max_concurrent_llm / max_output_tokens and
        // models.allow bound tools.llm.* per job.
        this.config = s.config;
        this.configStatus = "config: " + s.state + " — " + s.detail +
          (s.unknown.length
            ? " (unknown keys: " + s.unknown.join(", ") + ")" : "");
        cx.notify();
      })
      .catch(() => { this.configStatus = "config: unreadable"; });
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
    this.running = true;
    this.job = { cancelled: false };
    cx.notify();
    this.result = await runScript(
      EXAMPLE, this.platformAdapter(), this.job,
      { config: this.config || undefined });
    this.running = false;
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
    const kids = [
      div().font_semibold().text_size(16).text_color(t.foreground)
        .child("herdr-cm"),
      line("codemode mod · " + platform(), t.muted),
      line(isLive ? "hc: live" : "hc: demo — " + src,
        isLive ? t.foreground : t.blocked),
      line(this.configStatus, t.muted),
      line(rows.length + " agent(s) visible", t.muted),
      h_flex().gap(8)
        .child(Button.new("herdr-cm-run").px(12).py(6).rounded(6)
          .bg(t.raised).cursor_pointer()
          .on_click((_e, c) => this.runExample(c))
          .child(this.running ? "Running…" : "Run example script"))
        .child(Button.new("herdr-cm-cancel").px(12).py(6).rounded(6)
          .bg(t.raised).cursor_pointer()
          .on_click((_e, c) => {
            this.job.cancelled = true; c.notify();
          })
          .child("Cancel")),
    ];
    if (this.result) {
      kids.push(line(
        (this.result.ok ? "ok" : "error") + " · " +
        this.result.ms + " ms · tools: " +
        (this.result.audit.join(", ") || "none"),
        this.result.ok ? t.foreground : t.blocked));
      for (const l of this.result.text.split("\n").slice(0, 12)) {
        kids.push(line(l, t.muted));
      }
      if (this.result.truncated) {
        kids.push(line("(result truncated)", t.muted));
      }
    } else {
      kids.push(line("example: doctor (disk/memory/uptime + verdict)", t.muted));
    }
    kids.push(line(isLive
      ? "spawn/wait/inspect: typed hc binding (live)"
      : "spawn/wait/inspect: need live hc (demo rejects)", t.muted));
    kids.push(line("runner: vendored pi-codemode (same-realm, not a sandbox)", t.muted));
    kids.push(line(isLive && hostFn("worktree")
      ? "worktrees: typed herdr.worktree binding (live)"
      : "worktrees: need live hc + host binding (demo rejects)",
      t.muted));
    kids.push(line(isLive && hostFn("llmComplete")
      ? "llm: typed herdr.llmComplete binding (live; " +
        "provider/key host-side, pi-ai vendored lazy)"
      : "llm: need live host binding + configured " +
        "provider/key (demo/no-key rejects)", t.muted));
    return v_flex().p(16).gap(8).bg(t.background).children(kids);
  }
}
