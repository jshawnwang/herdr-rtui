# herdr-rtui — VS Code extension (sidebar + commands + mods)

[繁體中文](README.zh-TW.md)

A VS Code-family frontend for herdr-rtui. It talks to
`herdr-rtui --headless` over its owner-only Unix socket (JSON-lines
protocol v1, refs #617) — never directly to herdr-core — and shows
your spaces and panes in the activity bar, with commands to act on
them (refs #620/#626).

Plain JavaScript, zero runtime dependencies, no build step.

## What it does

- **Spaces tree**: spaces as roots (machine, pane count, blocked
  count), panes below them (label + address, status, agent kind and
  reach when known, cwd on hover). Status icons: blocked = warning,
  working = sync, idle/done = pass, anything else = plain circle.
- **Live updates**: `snapshot.invalidated` events re-fetch the
  snapshot (debounced); a pane entering `blocked` raises a warning
  notification. Reconnects with backoff if the headless server goes
  away.
- **Click a pane to focus it** (per-frontend focus; the tree marks
  the focused pane and the current space).
- **Ask**: `herdr-rtui: Ask` — pick a pane (agents first) or let
  the server resolve the space's master agent, type the question;
  it arrives framed `[ask · vscode · <space> · human] ...`. No
  known agent is an honest error, never a guessed shell.
- **Send**: `Send Text`, `Send Selection` (editor context menu;
  path + line range + selected text), `Send File` (Explorer/editor
  context; path reference only, contents are never read).
- **Switch Space**: per-frontend current space (other frontends
  keep theirs).
- **Handover**: request/release the one-writer hold on a pane.
  While another frontend holds it, Send to that pane errors
  naming the owner; Ask is never blocked. The tree and status
  bar show the owner; disconnecting releases automatically.
- **Open Terminal**: spawn a real terminal through hc (cwd = first
  workspace folder, else the server's focused-pane/space
  fallback). **Open TUI in Terminal** stays the full-TUI escape
  hatch.
- **Mods view** (universal mods, refs #673): every
  backend mod with badge/state from snapshot `mods[]`
  (pinned first; `"!"` = broken/missing, live `setBadge`
  once its panel runs). Click a mod (or `Open Mod Panel`)
  to open its declarative panel: a webview rendering the
  same render tree the TUI dock paints as cells, served
  by one backend instance shared by every frontend;
  buttons click and inputs submit (Enter or Submit)
  through the protocol, images/groups render, canvas
  shapes render as inline SVG (paint-clock ticks,
  example-canvas/gameboy draw; validated shapes only,
  no mod JS), pty panes show as read-only text
  snapshots (open the terminal to type), and
  `panel.changed` re-renders (identical ticker trees are
  skipped, so input focus survives; panel mods run on
  live hc data with a background ticker, and async
  `herdr.hc`/`exec`/`llmComplete` run backend-side
  on the same executors/caps as the TUI dock,
  refs #686).
  Project mods (refs #686) appear with trust state +
  project dir; only trusted ones are clickable —
  untrusted/changed/denied rows name the TUI trust step.
  `Open Mod` still opens it in a new hc pane.
  No mod logic (and no mod JS) in this client.
- **Status bar**: connection, pane count, blocked count, focused
  pane, handover owner. Click to refresh.
- No default keybindings (typing is never stolen); commands live
  in the palette, view title, tree context menus, and
  editor/Explorer context menus. Server errors are shown verbatim.

There is no marketplace release: the `.vsix` ships with the
herdr-rtui release/dev assets at the matching version
(`herdr-rtui-<version>.vsix` on the same GitHub release,
covered by its `SHA256SUMS.txt`).

## Use

1. Start the backend against a running herdr-core:

   ```sh
   herdr-rtui --headless
   ```

   It never auto-launches herdr-core and never serves demo data;
   until hc appears the sidebar says so honestly (`live:false`).

2. Download `herdr-rtui-0.2.14.vsix` from the same release/dev
   assets as your rtui binary, then install it:

   ```sh
   code --install-extension herdr-rtui-0.2.14.vsix
   ```

   The extension version matches the herdr-rtui release line
   (0.2.14 pairs with rtui 0.2.14 dev/stable), not its own
   numbering.

   In a browser-hosted VS Code-family editor (for example Cloud
   Shell Editor), use its "Install from VSIX" upload if it offers
   one — UNVERIFIED there so far.

3. Open the herdr-rtui activity-bar icon. It connects on activation
   (`herdrRtui.autoConnect`, default on).

## Settings

| Setting | Default | Meaning |
|---|---|---|
| `herdrRtui.socketPath` | `""` | Headless socket path. Empty derives it from the session, same as the server: `$XDG_RUNTIME_DIR/herdr-rtui/<session>.sock`, else `${XDG_STATE_HOME:-~/.local/state}/herdr-rtui/<session>.sock`. |
| `herdrRtui.session` | `"default"` | Session name for the derived socket path; also passed to the TUI. |
| `herdrRtui.binaryPath` | `"herdr-rtui"` | Binary used by Open TUI in Terminal. |
| `herdrRtui.autoConnect` | `true` | Connect when the extension activates. |

## Develop

```sh
cd vscode
node --test 'test/*.test.js'   # client unit tests, fake socket server
python3 ../scripts/package-vsix.py --expect-version 0.2.14 # build the .vsix (stdlib only)
```

The client half (`HeadlessClient` in `extension.js`) loads under
plain Node without VS Code, which is how the tests and the real-hc
evidence harness drive it.

## Limits

- Same machine only: the headless socket is a local Unix socket and
  is never exposed to the network. Remote frontends come through a
  separately authenticated bridge later.
- UNVERIFIED: VS Code GUI run, Cloud Shell Editor / Workstations,
  Windows (named pipe later), remote/SSH windows, marketplace.
