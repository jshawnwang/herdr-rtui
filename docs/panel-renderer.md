# Universal mod renderer + panel.html (refs #692 slice 5)

One declarative renderer for every WebView surface, plus the
opt-in `panel.html` escape hatch. Vocabulary: slice 2
(15 UiNode kinds → 9 wire rows); verdict: slice 3 trace.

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

The host/SDK above are implemented; auto-serving `panel.html`
from a mod package (loader wiring) is not yet wired, so a
shipped `panel.html` is not picked up automatically today.

## Multi-client rule

Single-writer + read-only others (owner may change): the
first frontend to open a panel holds its writer lease;
`panel-action`/`panel-input` from other frontends get a
named read-only refusal naming the writer. Replies carry
`writer` / `writer_owner`. The lease releases on disconnect.
All frontends still receive `panel.changed` broadcasts.

UNVERIFIED: upstream mod.json parser strictness, real browser / VS Code GUI rendering, Android WebView, panel.html auto-serving/loader wiring, live multi-client session, run/exec partial policy, live hc, gesture/action/input paths, upstream shipped corpus, canvas live frame under load, live pty input/stream (read-only snapshot only).
