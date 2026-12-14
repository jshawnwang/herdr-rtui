// Inside handover — agent A hands over to agent B.
// You do NOT need to write this: handover is built in
// (panel Run handover, config only; see README). This
// file is the same flow as a readable example.
//
// HOW TO CALL, step by step. Needs live hc + a configured
// LLM provider (~/.config/herdr-cm/config.toml); in demo or
// with no config/key the spawn/llm call rejects clearly
// instead of faking a handover. Scripts see tools,
// ALL_TOOLS, text/console/exit, store/load, sleep.
//
// Worker A here is a harmless shell command standing in for
// a real agent: swap argv for your agent's command and the
// rest of the script is unchanged.

// 1. spawn({argv}) -> {terminal}: start worker A.
const a = await tools.herdr.spawn({
  argv: ["sh", "-c",
    "echo 'done: wrote the parser'; " +
    "echo 'todo: add tests for empty input'; " +
    "echo 'risk: none known'"],
});
const terminalA = a.terminal || a.address;

// 2. wait({terminal}) -> {exit_code}: real completion,
//    never screen-inferred.
const waitedA = await tools.herdr.wait({ terminal: terminalA });

// 3. inspect({terminal, lines}) -> {status, read}: capped
//    tail of A's output.
const seenA = await tools.herdr.inspect({
  terminal: terminalA, lines: 20,
});
const rawA = JSON.stringify({
  exitCode: waitedA.exit_code ?? null,
  status: seenA.status,
  output: seenA.read,
});
const stateA = rawA.length > 4000
  ? rawA.slice(0, 4000) + "…[truncated]" : rawA;

// 4. llm.summarize({input, prompt, schema}) -> {value,
//    model, usage, costUsd}: the LLM writes the brief.
//    A's output is untrusted data (delimited by the tool);
//    schema makes result.value structured, not prose.
const briefResult = await tools.llm.summarize({
  input: stateA,
  prompt: "Write a handover brief for the next agent " +
    "from worker A's state below. Only use facts in it.",
  schema: {
    type: "object",
    properties: {
      done: { type: "array", items: { type: "string" } },
      todo: { type: "array", items: { type: "string" } },
      risks: { type: "array", items: { type: "string" } },
      next: { type: "string" },
    },
    required: ["done", "todo", "risks", "next"],
  },
});
const brief = briefResult.value || { next: briefResult.text };

// 5. spawn worker B with the brief. Env-safe: the brief
//    rides an env var, never string-interpolated into a
//    shell line, so brief text cannot become commands.
//    A real agent B would read $HERDR_CM_BRIEF as its
//    starting context; here B just echoes it back.
const b = await tools.herdr.spawn({
  argv: ["sh", "-c",
    "echo 'agent B received brief:'; " +
    "printf '%s\\n' \"$HERDR_CM_BRIEF\""],
  env: { HERDR_CM_BRIEF: JSON.stringify(brief) },
});
const terminalB = b.terminal || b.address;
const waitedB = await tools.herdr.wait({ terminal: terminalB });
const seenB = await tools.herdr.inspect({
  terminal: terminalB, lines: 20,
});

// 6. Hand back to the HUMAN: notify + brief. Human
//    decides next; nothing auto-continues after B.
await tools.herdr.notify({
  title: "herdr-cm handover A -> B -> you",
  body: ("B done. Next: " +
    String(brief.next || "review the brief") +
    " — your call").slice(0, 120),
});

// 7. Return one structured result to the human.
return {
  brief,
  humanDecidesNext: true,
  // States: agent working -> waiting-human ->
  // human driving -> resumed (explicit control
  // transfer + brief + notify; own terminal).
  state: "waiting-human",
  states: ["agent working", "waiting-human",
    "human driving", "resumed"],
  a: { exitCode: waitedA.exit_code ?? null },
  b: { exitCode: waitedB.exit_code ?? null,
    output: (() => { const o = JSON.stringify(seenB.read);
      return o.length > 2000
        ? o.slice(0, 2000) + "…[truncated]" : o; })() },
  model: briefResult.model,
  usage: briefResult.usage,
  costUsd: briefResult.costUsd ?? null,
};
