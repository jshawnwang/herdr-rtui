// Example herdr-cm script: fan out two workers, wait for
// real completion, collect capped structured results.
// Needs live hc (typed hc binding); in demo spawn rejects
// clearly instead of faking a run. Scripts see tools,
// ALL_TOOLS, text/console/exit, store/load, sleep.
const workers = [
  { name: "tests", argv: ["sh", "-c", "echo tests-ok"] },
  { name: "lint", argv: ["sh", "-c", "echo lint-ok"] },
];
const results = await Promise.all(workers.map(async (w) => {
  const spawned = await tools.herdr.spawn({ argv: w.argv });
  const terminal = spawned.terminal || spawned.address;
  const waited = await tools.herdr.wait({ terminal });
  const seen = await tools.herdr.inspect({ terminal, lines: 20 });
  return {
    name: w.name,
    terminal,
    exitCode: waited.exit_code ?? null,
    status: seen.status,
  };
}));
const passed = results.filter((r) => r.exitCode === 0).length;
await tools.herdr.notify({
  title: "herdr-cm fan-out",
  body: passed + "/" + results.length + " workers passed",
});
return { passed, failed: results.length - passed, results };
