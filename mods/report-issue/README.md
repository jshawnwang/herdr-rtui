# report-issue mod

In-app guide for filing a bug report: shows the running
version, live/demo status, terminal count, and the steps.

```sh
herdr-rtui --mod mods/report-issue/mod.js
```

1. Press **[ Report issue ]** — it copies the prefilled issue
   URL (diagnostics included) and opens it in your browser.
   Or **[ Copy diagnostics ]** for just the markdown.
2. Add what you did, what you expected, and what happened.
   A `--snapshot` frame helps for layout bugs.
3. Review and submit. Layout preset:
   `layouts/report-issue.json` / `mods/layout-report-issue`.
   CLI equivalent: `herdr-rtui --report-issue`.

Privacy: diagnostics contain no terminal contents, no
environment variables, and no secrets. Nothing is sent
automatically — you review and submit the report yourself.
