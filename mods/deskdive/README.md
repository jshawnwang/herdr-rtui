# deskdive applet mod (refs #796)

Observe-only remote control for a separate, pinned
[DeskDive](https://github.com/lymvista/DeskDive) process.
DeskDive is never embedded in herdr-rtui: `helper.py` owns
the MCP stdio session (`deskdive mcp`), this mod shows the
status dot + panel and sends Observe / Health / Start /
Stop. Slice 1 has **no actuation** — no click, type, or
act tool is ever called (the helper refuses tools outside
`desktop_observe` / `session_status` / `session_stop`).

## Pin it

```json
{ "pinned_mods": ["deskdive"] }
```

The badge rides the pinned button and stays live while the
dock is hidden. Status dot, colour-wins (a worse state
always beats a calmer one): ○ idle dim · ● watching ·
● acting + step (display only in slice 1) · ! blocked
amber · ⇅ handover · × error red, named in the panel.

## Discovery

Config → PATH → beside herdr-rtui. Optional applet config
at `~/.config/herdr-rtui/mods/deskdive/config.json`:

```json
{ "deskdive": "/path/to/deskdive", "workspace": "4",
  "target": "the pinned agent workspace" }
```

Absent binary is a named unavailable state with the next
action, never a bare command-not-found. The helper needs
`python3` on PATH; a missing helper is named the same way.

## Observe

Semantic-first: the first `desktop_observe` asks for
semantics only (`include_image: false`,
`since_observation_id` when known). An unchanged ROI
transfers no image; only a changed ROI fetches the crop.
The panel shows workspace, target, and the last observe
result. The same status is published as a dashboard card
through the existing web bridge (`publish-card`); if the
daemon/web face is off, the panel names that gap.

The DeskDive overlay is the human–agent pointing channel:
X11 first, Wayland later — Wayland is not claimed here.

UNVERIFIED: real DeskDive binary on a live desktop,
Windows/macOS/Android, Wayland overlay.
