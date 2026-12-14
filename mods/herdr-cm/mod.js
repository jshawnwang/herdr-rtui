// herdr-cm — codemode-style orchestration as a mod.
//
// Built-in in herdr-rtui; the same package installs in
// herdr-app (copy this directory to
// ~/.config/herdr-app/mods/herdr-cm/, rename mod.js to
// main.js, keep mod.json). No CLI: panel + scripts only.
//
// First slice: job panel, plain live/demo + config status,
// run the bundled example script through the restricted
// tools object, audit log. spawn/wait/llm need the host
// binding slice and say so plainly instead of faking it.
// See docs/herdr-cm.md.
import { View, div } from "gpui-kit";
import { v_flex, h_flex, Button } from "gpui-base";
import {
  terminals, agents, theme, platform, live, source,
} from "herdr";
import { runScript } from "./lib/core.js";
import { loadConfig } from "./lib/config.js";

const EXAMPLE = [
  "// list terminals through the restricted tools object",
  "const rows = await tools.herdr.list();",
  "await tools.herdr.notify({ title: \"herdr-cm\",",
  "  body: rows.length + \" terminal(s)\" });",
  "return rows.map((r) => r.title + \" [\" + r.status + \"]\");",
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
    loadConfig(hostFn("readTextFile"), hostFn("home")?.())
      .then((s) => {
        this.configStatus = "config: " + s.state + " — " + s.detail +
          (s.unknown.length
            ? " (unknown keys: " + s.unknown.join(", ") + ")" : "");
        cx.notify();
      })
      .catch(() => { this.configStatus = "config: unreadable"; });
  }

  platformAdapter() {
    const notify = hostFn("notify");
    return {
      listTerminals: async () =>
        terminals().map((t) => ({
          title: t.title || t.name || t.address || "(terminal)",
          status: t.status || "unknown",
        })),
      notify: async (opts) => {
        if (!notify) {
          return { delivered: false,
            reason: "notify binding not available in this client yet" };
        }
        try {
          await notify({ title: opts.title, body: opts.body });
          return { delivered: true };
        } catch (e) {
          return { delivered: false, reason: String(e.message || e) };
        }
      },
    };
  }

  async runExample(cx) {
    if (this.running) return;
    this.running = true;
    this.job = { cancelled: false };
    cx.notify();
    this.result = await runScript(
      EXAMPLE, this.platformAdapter(), this.job);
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
      kids.push(line("example: list terminals + notify", t.muted));
    }
    kids.push(line(
      "spawn/wait/llm: host binding slice, not faked here", t.muted));
    return v_flex().p(16).gap(8).bg(t.background).children(kids);
  }
}
