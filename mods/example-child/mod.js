// Child-session example (refs #812): herdr.child() spawns a
// long-lived argv-only child and streams LF-framed lines —
// the shape a background agent/adapter speaking JSONL over
// stdin/stdout needs. Here the child is `cat` (echo), so
// Ping writes one JSON line and the reply comes back on
// onLine. Swap command/args for a real agent process.
//
// Demo/--check/--snapshot never spawn: child() throws a
// named error there and this mod renders the idle state.
//
// Run it with:
//   herdr-rtui --mod mods/example-child/mod.js
import { child, live, action } from "herdr";
import { v_flex, text, paragraph, list, button, h_flex } from "ratatui-shell";

let state = "idle";
let seq = 0;
const log = [];
let session = null;

function start() {
  if (session) return;
  try {
    session = child({
      command: "cat",
      args: [],
      onLine: (line) => {
        log.push("line: " + line);
        if (log.length > 8) log.shift();
      },
      onStderr: (line) => {
        log.push("stderr: " + line);
        if (log.length > 8) log.shift();
      },
      onExit: (exit) => {
        state = "exited code=" + exit.code
          + (exit.error ? " error=" + exit.error : "");
        session = null;
      },
    });
    state = "running (cat echo)";
  } catch (e) {
    state = "unavailable: " + e.message;
    session = null;
  }
}

action("ping", () => {
  if (!session) start();
  if (session) {
    seq++;
    session.write(JSON.stringify({ ping: seq }));
  }
});
action("stop", () => {
  if (session) session.close();
});

if (live()) start();
else state = "demo: child sessions never spawn here";

export default function render() {
  return v_flex(
    [
      text("herdr-rtui child session — herdr.child()"),
      paragraph("state: " + state),
      list(log.length ? log : ["(no lines yet — Ping writes one)"],
        { title: " lines " }),
      h_flex([button("Ping", "ping"), button("Close stdin", "stop")],
        { gap: 2 }),
    ],
    { gap: 1 }
  );
}
