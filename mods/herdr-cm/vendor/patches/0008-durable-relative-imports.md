# 0008 — pi-durable closure: bare specifiers to relative (local-only)

Why: the pi-durable import closure (pi-durable root +
`storage/jsonl` + `env`, refs #846 slice 2) imports its
sibling packages by bare specifier
(`@earendil-works/chord/context`,
`@earendil-works/pi-schema`, `@earendil-works/pi-telemetry`,
`@earendil-works/pi-ai/utils/...`,
`@earendil-works/pi-codemode/names`). The daemon QuickJS
module loader resolves relative paths between vendored
files only and refuses every bare specifier by name, so
the shipped subset must contain 0 bare imports and 0 Node
specifiers — the same rule patches 0003-0007 established
for pi-ai.

Change: mechanical rewrite of each bare specifier to the
relative path of the vendored file it names, per importing
file (55 unique file/specifier pairs). No other diff to
vendored files: no code, no semantics, no dropped exports.
The four pi-ai utils the closure needs that were not yet
vendored (`utils/{overflow,retry,uuid,validation}.js`)
are copied pristine from the same pi-ai 1.10.0 tarball;
`validation.js`'s pi-schema imports get the same rewrite.

Local-only: upstream resolves these through package
`exports`; a relative-path subset is a vendoring artifact,
not an upstreamable change. On sync, re-copy the closure
from the new tarballs and re-apply the rewrite (mapping in
`vendor/UPSTREAM.md`, pi-durable section).
