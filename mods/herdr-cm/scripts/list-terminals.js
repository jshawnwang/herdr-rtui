// Example herdr-cm script: list terminals, notify, return rows.
// Scripts see only `tools`, `store`, `load`.
const rows = await tools.herdr.list();
await tools.herdr.notify({
  title: "herdr-cm",
  body: rows.length + " terminal(s)",
});
return rows.map((r) => r.title + " [" + r.status + "]");
