// Built-in handover action, human in the loop: human
// triggers/approves, codemode runs subagent B with the
// brief, B's result handovers back to the human
// (notify + brief) and the human decides next — never
// fully auto. The user prepares NO JS.
//
// Friendly = explicit control transfer + brief +
// notify + resume. Subagent runs in its own
// own terminal (not a worktree unless the agent
// argv itself uses one) with the structured brief; result
// brief back to human.
//   agent working -> waiting-human (blocked / needs you,
//     notify) -> human driving (human decides/directs)
//     -> resumed. Human -> subagent -> human.
// Config only ([agents.<name>] argv, [handover] from/to/
// model in ~/.config/herdr-cm/config.toml); this shipped
// script is what the panel "Run handover" button runs.
// scripts/handover.js is the same flow as a readable
// example with harmless stand-in agents.

export const DEFAULT_AGENTS = {
  a: { argv: ["sh", "-c",
    "echo 'done: wrote the parser'; " +
    "echo 'todo: add tests for empty input'; " +
    "echo 'risk: none known'"] },
  b: { argv: ["sh", "-c",
    "echo 'agent B received brief:'; " +
    "printf '%s\\n' \"$HERDR_CM_BRIEF\""] },
};

export function handoverPlan(config) {
  const c = config || {};
  const configured = c.agents || {};
  const h = c.handover || {};
  const hasConfig = Object.keys(configured).length > 0 ||
    ["from", "to", "model"].some((k) => h[k]);
  const from = h.from || "a";
  const to = h.to || "b";
  // Config present = strict: named agents must be the
  // configured ones. A typo'd from/to rejects pre-spawn
  // instead of silently running stand-ins. Stand-ins are
  // only for no agents/handover config at all, and the
  // panel labels them as stand-ins.
  const agents = hasConfig ? configured : DEFAULT_AGENTS;
  for (const name of [from, to]) {
    const argv = agents[name] && agents[name].argv;
    if (!Array.isArray(argv) || !argv.length ||
        argv.some((x) => typeof x !== "string" || !x))
      throw new Error("handover: [agents." + name +
        "] argv must be a non-empty array of strings " +
        "in the herdr-cm config (from=" + from +
        ", to=" + to + "; configured agents: " +
        (Object.keys(configured).join(", ") || "none") + ")");
  }
  return {
    from, to,
    fromArgv: agents[from].argv,
    toArgv: agents[to].argv,
    standIns: !hasConfig,
    model: typeof h.model === "string" && h.model
      ? h.model : null,
  };
}

// Preflight before spawning A: an LLM provider/model must
// be configured (same config file the host llmComplete
// reads), else reject without running any agent. The API
// key itself stays host-side; only its env reference is
// checked for presence here (keyless providers omit it).
export function llmPreflight(config) {
  const c = config || {};
  const model = (c.handover && c.handover.model) ||
    (c.models && c.models.fast) || "";
  if (!model)
    throw new Error("handover: no LLM model configured " +
      "(set [models] fast or [handover] model + a " +
      "[providers.*] entry in the herdr-cm config); " +
      "nothing spawned");
  const provider = String(model).split("/")[0];
  const entry = (c.providers || {})[provider];
  if (!entry)
    throw new Error("handover: provider '" + provider +
      "' for model '" + model + "' is not configured " +
      "([providers." + provider + "] missing); " +
      "nothing spawned");
  if (!["openai", "anthropic", "mock"].includes(entry.kind))
    throw new Error("handover: [providers." + provider +
      "] kind must be openai|anthropic|mock; " +
      "nothing spawned");
  return { model, provider, kind: entry.kind };
}

// The shipped JS. Config values are JSON-embedded as data
// (argv arrays / model name), never string-interpolated
// into a shell line; the brief rides HERDR_CM_BRIEF env.
export function handoverScript(config) {
  const p = handoverPlan(config);
  return [
    "const fromArgv = " + JSON.stringify(p.fromArgv) + ";",
    "const toArgv = " + JSON.stringify(p.toArgv) + ";",
    "const model = " + JSON.stringify(p.model) + ";",
    "const a = await tools.herdr.spawn({ argv: fromArgv });",
    "const terminalA = a.terminal || a.address;",
    "const waitedA = await tools.herdr.wait({ terminal: terminalA });",
    "const seenA = await tools.herdr.inspect({ terminal: terminalA, lines: 20 });",
    "const rawA = JSON.stringify({ exitCode: waitedA.exit_code ?? null,",
    "  status: seenA.status, output: seenA.read });",
    "const stateA = rawA.length > 4000",
    "  ? rawA.slice(0, 4000) + '…[truncated]' : rawA;",
    "const briefResult = await tools.llm.summarize({",
    "  input: stateA,",
    "  prompt: 'Write a handover brief for the next agent ' +",
    "    'from the previous agent state below. Only use facts in it.',",
    "  ...(model ? { model } : {}),",
    "  schema: { type: 'object', properties: {",
    "    done: { type: 'array', items: { type: 'string' } },",
    "    todo: { type: 'array', items: { type: 'string' } },",
    "    risks: { type: 'array', items: { type: 'string' } },",
    "    next: { type: 'string' } },",
    "    required: ['done', 'todo', 'risks', 'next'] },",
    "});",
    "const brief = briefResult.value || { next: briefResult.text };",
    "const b = await tools.herdr.spawn({ argv: toArgv,",
    "  env: { HERDR_CM_BRIEF: JSON.stringify(brief) } });",
    "const terminalB = b.terminal || b.address;",
    "const waitedB = await tools.herdr.wait({ terminal: terminalB });",
    "const seenB = await tools.herdr.inspect({ terminal: terminalB, lines: 20 });",
    "// Hand back to the human: notify + brief, human decides next.",
    "// Nothing auto-continues after B.",
    "await tools.herdr.notify({",
    "  title: " + JSON.stringify(
      "herdr-cm handover " + p.from + " -> " + p.to + " -> you") + ",",
    "  body: ('B done. Next: ' +",
    "    String(brief.next || 'review the brief') +" ,
    "    ' — your call').slice(0, 120) });",
    "return { brief, humanDecidesNext: true,",
    "  state: 'waiting-human',",
    "  states: ['agent working', 'waiting-human',",
    "    'human driving', 'resumed'],",
    "  a: { exitCode: waitedA.exit_code ?? null },",
    "  b: { exitCode: waitedB.exit_code ?? null,",
    "    output: (() => { const o = JSON.stringify(seenB.read);",
    "      return o.length > 2000 ? o.slice(0, 2000) +",
    "        '…[truncated]' : o; })() },",
    "  model: briefResult.model, usage: briefResult.usage,",
    "  costUsd: briefResult.costUsd ?? null };",
  ].join("\n");
}
