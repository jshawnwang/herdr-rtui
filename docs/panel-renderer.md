# Universal mod renderer + panel.html (refs #692 slice 5)

One declarative renderer for every WebView surface, plus the
opt-in `panel.html` escape hatch. Vocabulary: slice 2
(15 UiNode kinds → 9 wire rows); verdict: slice 3 trace +
static verdict shown in picker/`--list-mods`/install
review/`--check`/headless `mods[]`/VS Code tree
(refs #772: source scan only, no mod code runs,
labelled static, capped Compatible, reasons named).

## Shared renderer

`vscode/renderer.js` renders all 9 wire rows (group, text,
button, input, image, canvas, flowchart, pty, unsupported) from a headless
panel snapshot. The VS Code webview and the standalone
browser client (`vscode/web/index.html`) use the same code;
a future Android WebView reuses it unchanged. All mod text
is escaped, image `src` is data-URI only, CSP is nonce-inline
with `img-src data:`. Button/input dispatch posts
`panel-action` / `panel-input`, validated against the
dispatchable ids in the tree, and the host forwards through
the existing headless verbs. Flowchart rows paint nodes/edges as
escaped inline SVG (deterministic layered layout, labels
capped/escaped, unknown/self edges dropped, no mod JS);
over the 64-node/128-edge caps, or with no usable nodes,
an honest text fallback instead of a partial painting.
Canvas rows render
their shapes as SVG (over the shape/point caps, an honest note
instead of a partial drawing); pty rows render a read-only
terminal snapshot (escaped plain text, no input — typing stays
with the real terminal).

A browser cannot open the headless Unix socket directly: the
standalone client renders a snapshot a host hands it and
shows the exact dispatch verb; transport stays with the host
(VS Code, desktop shell, future bridge).

## panel.html escape hatch

A mod may ship `panel.html` beside its declarative `render()`
tree (example: `vscode/examples/example-panel-html/`). The
author maintains `panel.html`; hr maintains the host
(`vscode/panel-host.js`) and SDK (`vscode/panel-sdk.js`):

- sandboxed iframe (`allow-scripts`, never
  `allow-same-origin`), CSP `default-src 'none'`;
- no remote code: external script/style/media, `@import`,
  remote `url()`, `javascript:` hrefs and network APIs are
  refused by name;
- no token, socket or host object in panel JS — the SDK
  (`herdrPanel.action/input/onSnapshot`) is the only surface;
- actions are gesture-bound and allowlisted to ids the
  declarative tree declares, forwarded via existing dispatch;
- with a declarative fallback the mod keeps its Compatible
  path; without one it is labelled
  **Partial (webview-only, no declarative fallback)**, never
  universal Full.

Auto-serving (refs #770): the headless backend resolves the
declaration beside the mod entry — sidecar
`herdr.universal.json` wins, then a mod.json `universal`
object, then the legacy mod.json `"panel": "panel.html"`
string — and carries it once on the `mod panel` reply as
`panel_html: {html, label, hash}` (sha256 hex), or
`panel_html: null` plus a named `panel_html_refusal`
(missing / oversize / escape / invalid declaration) so the
frontend falls back to the declarative tree with the
refusal shown, never blank. The path must stay inside the
mod dir (canonicalize + prefix check; a symlink escape
refuses), html is capped at 256 KiB with FIFO-safe capped
reads, and project mods serve nothing until trusted.
`panel.changed` stays snapshot-only: the extension pushes
snapshots into the iframe via webview `postMessage`
without rebuilding the host html (rebuild only when the
html hash or dispatchable-id set changes), so panel
state/focus survive ticks. A Partial (webview-only) label
is shown in the panel when there is no declarative
fallback.

## Multi-client rule

Single-writer + read-only others (owner may change): the
first frontend to open a panel holds its writer lease;
`panel-action`/`panel-input` from other frontends get a
named read-only refusal naming the writer. Replies carry
`writer` / `writer_owner`. The lease releases on disconnect.
All frontends still receive `panel.changed` broadcasts.

UNVERIFIED: upstream mod.json parser strictness, real browser / VS Code GUI rendering, Android WebView, herdr-app GUI panel.html, live multi-client session, run/exec partial policy, live hc, gesture/action/input paths, upstream shipped corpus, canvas live frame under load, live pty input/stream (read-only snapshot only).
