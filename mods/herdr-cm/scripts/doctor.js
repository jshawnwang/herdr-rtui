// doctor.js — the easy magic example, and why codemode. One script, many tools — code does
// the loop/parallel/branch work, the LLM only where judgment
// is needed, and the result is structured + capped instead of
// a screen dump. Fans out 3 worker terminals in parallel
// (real hc), collects capped output, asks the configured
// LLM for a structured triage verdict, notifies, returns
// {workers, verdict, model, usage}. Needs live hc + a
// configured provider (Groq free tier or Kilo zero-signup in
// the README); demo / no config / no key rejects clearly.
// Same source is the panel "Run example script" (mod.js
// EXAMPLE — keep in sync).
const checks = [
  { name: "disk", argv: ["sh", "-c", "df -h . | tail -1"] },
  { name: "memory", argv: ["sh", "-c",
    "free -m 2>/dev/null | head -2 || vm_stat | head -3"] },
  { name: "uptime", argv: ["sh", "-c", "uptime"] },
];

// 1) Fan out: one worker terminal per check, in parallel.
const workers = await Promise.all(checks.map(async (c) => {
  // spawn({argv}) -> {terminal, ...}
  const spawned = await tools.herdr.spawn({ argv: c.argv });
  const terminal = spawned.terminal || spawned.address;
  // wait({terminal}) -> {exit_code, ...} (real completion)
  const waited = await tools.herdr.wait({ terminal });
  // inspect({terminal, lines}) -> {status, text, ...} capped
  const seen = await tools.herdr.inspect({ terminal, lines: 20 });
  const raw = seen.text || seen.tail || seen.output ||
    JSON.stringify(seen);
  return {
    name: c.name,
    exitCode: waited.exit_code ?? null,
    output: String(raw).slice(0, 1000),
  };
}));

// Branch in code: only spend an LLM call on the evidence.
const failed = workers.filter((w) => w.exitCode !== 0);
const evidence = workers.map((w) =>
  "## " + w.name + " (exit " + w.exitCode + ")\n" + w.output
).join("\n");

// 2) Judge: triage({input, prompt}) -> {text, value:
//    {category, priority, summary, nextAction}, model, usage}
const judged = await tools.llm.triage({
  input: evidence,
  prompt: "Triage these machine checks. Is anything " +
    "unhealthy (disk nearly full, memory pressure, failed " +
    "check)? Answer with the structured verdict.",
});
const verdict = judged.value || { summary: judged.text };

// 3) Notify only when it matters: notify({title, body}).
if (verdict.priority === "high" || failed.length) {
  await tools.herdr.notify({
    title: "herdr-cm doctor: " + (verdict.priority || "failed"),
    body: verdict.summary || judged.text,
  });
}
// 4) Return structured + capped, not a screen dump.
return {
  workers: workers.map((w) => ({
    name: w.name, exitCode: w.exitCode })),
  failed: failed.length,
  verdict,
  model: judged.model,
  usage: judged.usage,
  costUsd: judged.costUsd,
};
