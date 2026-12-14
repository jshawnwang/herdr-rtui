// Real end-to-end example: spawn a worker terminal, collect
// its capped output, summarize it with the configured LLM
// (Groq free tier in the README config), notify, and return
// a structured result. Needs live hc + a configured provider
// (see README "Groq (free tier)"); in demo, or with no
// config/key, spawn or the llm call rejects clearly instead
// of faking a result. The same source is the panel's
// "Run example script" (mod.js EXAMPLE — keep in sync).
// Scripts see tools, ALL_TOOLS, text/console/exit,
// store/load, sleep.
const spawned = await tools.herdr.spawn({
  argv: ["sh", "-c", "date; uname -a; echo groq-ask-ok"],
});
const terminal = spawned.terminal || spawned.address;
const waited = await tools.herdr.wait({ terminal });
const seen = await tools.herdr.inspect({ terminal, lines: 40 });
const raw = seen.text || seen.tail || seen.output ||
  JSON.stringify(seen);
const output = String(raw).slice(0, 4000);

const summary = await tools.llm.summarize({
  input: output,
  prompt: "Summarize this command output in one line. " +
    "Say whether it ended with groq-ask-ok.",
  maxWords: 30,
});

await tools.herdr.notify({
  title: "herdr-cm groq-ask",
  body: summary.text,
});
return {
  exitCode: waited.exit_code ?? null,
  summary: summary.text,
  model: summary.model,
  usage: summary.usage,
  costUsd: summary.costUsd,
};
