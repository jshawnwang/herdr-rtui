# gitea — GitHub + self-hosted Gitea issue board (read-only)

Polls configured forges and publishes open issues/PRs as
plan items to the web Plan page (refs #794/#795). The dock
shows the same board compactly, needs-you first. Zero
writes to either gitea: fetching is GET-only
(`herdr.httpGet`), declared actions are open (link) and
refresh (local re-poll).

## Config (local only)

Create `~/.config/herdr-rtui/gitea.json`:

```json
{
  "poll_secs": 120,
  "columns": {
    "needs-you": ["ready-to-review"],
    "doing": ["in-progress"],
    "blocked": ["blocked"]
  },
  "spaces": [
    {
      "space": "my-project",
      "providers": [
        { "kind": "github", "repo": "owner/name", "token_env": "GITHUB_TOKEN" },
        { "kind": "gitea", "repo": "owner/name",
          "base_url": "https://git.example.com", "token_env": "GITEA_TOKEN" }
      ]
    }
  ]
}
```

- `space` is the label shown on the Plan page (filter by
  it); a space can point at either forge, or both.
- Tokens are **env-var names only** (`token_env`). Export
  the token in the environment rtui starts from; the host
  reads it and sets the Authorization header itself. The
  token value never enters mod JS, config, argv, or logs.
  A literal `token` field is refused. `token_env` may be
  omitted for public GitHub repos (rate limits apply).
  Use a read-only token scope where the forge offers one.
- A self-hosted `base_url` lives only in this local file.
  https anywhere; http is loopback only (host limit).
- Column mapping is label-based local config. Defaults:
  `ready-to-review` → Needs you, `in-progress` → Doing,
  `blocked` → Blocked, no status label → Next,
  conflicting status labels → Unsorted (named), and
  Needs-you wins over everything. Per-provider `columns`
  overrides the top-level mapping — internal label names
  stay in local config, never in this repo.
- `poll_secs` is 30..3600 (default 120). Manual refresh:
  `r` in the dock, the Refresh button, or the web Plan
  page refresh action.

## Honesty

- Polling runs while gitea is the active pinned dock in a
  live TUI. When it stops, items go stale by ttl and the
  Plan page names them stale with a next action.
- A failing provider (bad token, unreachable, rate limit)
  is named per provider in the dock and the publish note;
  its last good items stay (stale by ttl if it stays
  down) and the other provider keeps working.
- Closed issues are hidden (the API is queried
  `state=open`); PRs are included and labelled `pr`.
