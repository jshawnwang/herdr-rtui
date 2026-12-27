---
title: herdr-rtui design principles
description: GUI is nice. But we're CLI people. Terminal-first, mod-powered. Layout, keyboard, agent communication (WIP), UI, fish-style and honesty principles, labelled shipped, picked, or UNVERIFIED.
---
<!--
  Human-editable source of the principles page. Edit this file (and
  principles.zh-TW.md, same claims), not generated HTML — there is none
  in the repo. pages.yml builds _site/principles.html from this file.

  Local preview:
      python3 scripts/build-principles.py _site
      cp -r assets _site/   # logo
      # open _site/principles.html

  Conventions:
    # Title                 positioning line
    *sub slogan*            italic-only paragraph = sub-slogan
    [shipped] [picked] [picked · in implementation] [UNVERIFIED]
                            badge tokens; a paragraph of only badges = legend
    > text                  muted tag paragraph
    ## Section [badge]
    ::: cards ... ### Card title + paragraph ... :::   card grid
    <!-- footer -->         before the last paragraph
-->

# GUI is nice. But we're CLI people.

*Terminal-first, mod-powered.*

These are the design principles behind herdr-rtui. Match upstream at the boundary — config, mod API, herdr-core — and diverge in the model: what *space* and *tab* mean. A lot different from herdr-app, but our way.

[shipped] [picked · in implementation] [UNVERIFIED]

> Every claim below carries one of these labels. Picked means decided and being built, not shipped. Nothing here is claimed shipped until it is merged and verified in a real run.

## Layout [shipped]

The layout model ([refs #497](https://github.com/jshawnwang/herdr-rtui/issues/497)) lands in small slices. Slices 1–2 are shipped: space identity, cd-follow, fish labels, fold, stable alphabetical order, naming, bookmark dirs. The rest below is labelled [picked · in implementation] until it ships.

```
Pane  = the real thing. One terminal, one machine,
        root-process cwd.
Space = machine + repo (exact dir outside git).
        Derived, not a container; worktrees are
        `↳ branch` groups inside the repo space.
Tab   = a view. 1 pane = pin, many panes = layout,
        stack = a node in the layout tree (partial/multi-stack; toggle Stack all / Unstack, never spawns, refs #723).
Main  = single-pane layout, follows sidebar selection,
        anchored right beside the green ball.
```

![Real herdr-rtui frame: sidebar fish-label spaces ~/p/alpha with bookmark star, ~/p/beta, ~/p/a/src, panes, main tab beside the green ball](assets/layout-spaces-live.png)

> Real frame, dev 0.2.11-pr510-12190838 + real herdr-core, status bar cropped. Not demo data.

![Kitty picture painted inside a pane: colour bar chart with sun, sidebar space ~/p/alpha](assets/example-kitty-pane.png)

> Kitty picture in a pane, same dev build in the Rio fork, real herdr-core. Status bar cropped.

- **Space identity is machine + repo.** [picked · in implementation, refs #553] Inside a git repository the space is the repo (git common dir): every worktree and subdir is one space, worktrees are `↳ branch` groups inside it (ascii `>`), panes shifted one level under their group. A second clone is a different space, a submodule is its own, and outside git the space stays machine + exact dir (refs #497). Not merged across machines; remote or unknown git state falls back to exact dir, never guessed. One master per repo space, helpers per worktree; creator decides lifetime — human-made worktrees stay, agent-made are helper sandboxes (collect, remove if clean, keep + warn if dirty/unpushed), unknown provenance is treated human-made and never auto-deleted.
- **cd moves the pane** to the new space. The cwd that counts is the root process that owns the pane; a foreground child's internal `cd` does not move it. No shell config is needed. [shipped] [UNVERIFIED] on every shell and remote machine until verified there.
- **Spaces fold.** [shipped] Fold is remembered per machine + dir; a folded row still shows its count and worst status. [shipped] Empty spaces are bookmark dirs: add or remove freely, removing a bookmark never kills a pane, and opening an empty bookmark spawns a pane there.
- **Only the icon folds; the name stacks.** [this slice, refs #556] Clicking a space name (or `~` in COMMAND; TYPE `~` is the program's) enters a view-only stack of that space's live panes — title rows, one expanded, nothing persisted, exit restores the exact tab + pane. `cd`/spawn in joins, `cd` out/close leaves; a repo space stacks its worktree panes together. Explicit split while stacked is refused (view-only; `~` exits, then split in the tab) — never a silent layout mutation.
- **Space labels stay short** [shipped] — fish-style `~/p/h/src`, parents abbreviated, last dir full, hover shows the full path. Sidebar order inside a machine is stable alphabetical by dir, never reordering on focus or status change.
- **One pane may show in two layouts** [picked · in implementation], but once per layout. Panes in a layout may mix machines. All tabs and layouts persist; a gone pane leaves an honest unavailable slot — remove only, never silently replaced, no auto-respawn.
- **Build a layout by picker + drag.** [picked · in implementation] Dragging a pane in: edge = split, centre = swap, tab = move, with a ghost preview before you release. Esc cancels. Move-to-other-tab moves only; a second reference comes from pinning or adding an existing pane.
- **Close semantics** [picked · in implementation]: closing a tab kills its unshared panes, a pane shared with another layout survives. A pane's × kills it everywhere; remove-from-layout is a separate menu action. Mouse close warns only for a multi-pane or busy kill; hotkey close is direct. Mouse guards, hotkey trusts.

## Input: Keyboard + Mode + Mouse [shipped slice 1]

- **Mode is a kind of focus.** [shipped slice 1, refs #525] Focus says where; mode says how keys are read there. Start in **COMMAND** (pill: `COMMAND · i or click pane to type`); `i` / Enter or click inside a pane enters **TYPE**, where plain typing reaches the program unchanged. The prefix or click outside returns to COMMAND. Sidebar, picker, help and menu are COMMAND; each pane remembers its mode across focus changes, navigation and close land COMMAND, spawn/picker landing in a pane lands TYPE, and rename returns to the previous mode. An unknown COMMAND key hints and never leaks to the pane. The pill always reads `TYPE · <thing>` or `COMMAND · <thing>`. Smart Esc [this slice, refs #525]: TYPE at a shell prompt Esc=COMMAND, TYPE in vim/less/full-screen/unknown/ssh/nested/agent Esc to program, pill shows `TYPE · shell · Esc=COMMAND` vs `TYPE · vim · Esc=vim` before pressing; detection is foreground process + alternate screen + prompt, unsure passes Esc, limits: tcsh vi-mode, ssh remote shell and agent TUIs can fool it. HANDOVER [this slice, refs #525]: `prefix+o` toggles agent writer, pill `HANDOVER · <agent>`, one writer per pane remembered, human typing/paste/program-mouse held never injected, click watch-only, hand-back TYPE; ask is not takeover. Deferred: agent request/consent, secret auto hand-back, summary capture, cross-machine hc enforcement. Ctrl+G lock variant is a later slice.
- **Fast path + discoverable path.** Every naming-like action gets both: a fast key for the focused thing, and a picker that shows the choices. The naming pair: `prefix+n` names the focused thing (space or pane — display label only, identity unchanged, empty clears), `prefix+Shift+N` opens the name picker (space / pane / tab). [shipped] Tab rename is session-only until persistence lands [picked · in implementation]; the main tab stays anchored and says so honestly. [UNVERIFIED] Shift chord delivery in every real terminal.
- **`?ask · /commands`.** [this slice, refs #526] In COMMAND, `?` asks an agent (answer only, never takeover; `:` is free and hints `?ask`), `/` opens the agent-action commands picker — Agent group first (`handover`, real), rtui second (`split`/`name`/`help`/`config`, #636 Settings|Keys hub), no `/space`, delegate/review omitted until real, never faked. Help home is `/help` + `prefix+?` + menu; plain `?` is ask, not help. Picker: fuzzy filter, Up/Down selection (wrap), Tab completes/chips, Enter runs selected (`/`) or chips (`@`), click row, wheel, Esc cancels (picker first), max 8 rows, no underline on the `?`/`/` lines (colour/cursor only). `@` is general addressing — files, agents, spaces, panes, machines — chips showing type + identity before Enter, unknown/ambiguous `@` errors and sends nothing. Routing: space master by default (selected agent, else first agent in the space; no registry yet), `?@agent` direct. Agent detection [refs #533]: known names in title/foreground or behind a wrapper in the local process subtree (descendant + cmdline), plus `knownAgents`; plain shell/unknown never guessed, remote not scanned. File chips are path references only; content upload, delegation, master registry, lock is a later slice. Agent identity [refs #551]: `◆` = agent pane in the sidebar/stack title icon cell (ascii `@`, colour = status, working keeps `◆`, folded rows `◆n` when > 0, pane header/status bar unchanged); the `?ask` overlay shows source → target before Enter, delivery carries the origin only (name + short pane id; the receiving agent is the dest), and the toast names both panes.
- **Plain typing is never stolen in TYPE.** [shipped] If you are typing into a pane, your keys go to the program; in COMMAND they drive rtui and never leak to the pane.
- **Every action is keyboard- and mouse-reachable.** Keyboard first, mouse friendly — neither is a second-class path. [shipped] for today's chrome; each new layout action must keep both paths.
- **Discoverable without chrome tax:** hover shows icon + label · shortcut, which-key shows the prefix map, help lives in place. [shipped]

## Agent communication (WIP) [picked · in implementation]

Layout says where work lives; keyboard says how you reach it. The third principle is how humans and agents talk about the work while it happens — in the same pane, not in a side channel about the pane.

- **Same pane, same work.** [picked · in implementation] A human and an agent look at one real terminal together; either can point at what they mean instead of describing it from memory.
- **Presence is visible.** [picked · in implementation] Who is here, who is active, and who is blocked shows from real events — never guessed from the screen.
- **Point and claim.** [picked · in implementation] Pointing says "this one"; claiming says "I am taking this" — so two people, or a person and an agent, do not silently work the same thing twice.
- **Snapshot evidence.** [picked · in implementation] Discussion grounds in a captured view of the current state, so "it works" and "it is broken" point at the same frame.
- **Realtime, honestly labelled.** [UNVERIFIED] Multi human + agent interaction in one pane is the direction; until it is merged and verified in a real run, it stays WIP here — picked, not shipped.

## UI: space is expensive [shipped]

::: cards
### Every cell earns its place
Borderless outer edges, no duplicated titles, merged top row. If a row or word does not help, it goes.

### One place, one job
Sidebar = inventory, where things live. Tabs = composition, how you arrange them now.

### State at a glance
One icon per line, colour does the rest. Vivid = active or needs you, dim = idle, status colour wins. Unknown, dead, and busy are honest states with a next action.

### Stable under hand and eye
No overflow or truncation at 60/80/100 columns. Hover targets forgive a one-cell drift; a tooltip does not vanish because your hand moved slightly.

### Colour marks clickable
No `[]` brackets around buttons. Colour and hover say what can be clicked, and hover names the action and its shortcut.

### No icon font required
Plain Unicode by default, with an `icons: unicode|ascii` escape hatch for terminals and fonts that need it.
:::

## Fish shell style [picked]

Not replacing your shell — borrowing the attitude:

- **Friendly by default;** config only to change your mind. Bookmarks, folds, and layouts are remembered automatically.
- **Ghost preview before commit:** drag ghost, split preview, picker suggestion — see it before it happens.
- **Live colour feedback:** valid target vivid, invalid dim.
- **Forgiving:** Esc cancels, warnings only where a kill is dangerous, hotkeys trusted.

## Don't limit the user

- **Any split.** We should not limit how you split a tab. [shipped]
- **Mix machines** in one layout, when the layout model lands. [picked · in implementation]
- **Configurable, good default first.** Features are user-configurable where possible; the default should already be the friendly one. [shipped]

## Mods fit the layout [shipped]

- Mods **dock or overlay** — they fit the layout instead of replacing it.
- **List-first, short labels:** a mod pane earns its columns the same way chrome does.
- **Text-first evidence:** what a mod shows should be readable as text, not only as pixels.

![paint-clock mod docked: smooth analog clock with per-hand colours, digital time, kitty/braille auto](assets/example-paint-clock-kitty.png)

> paint-clock, real Rio run, dev 0.2.11-pr521-12191202: kitty true pixels when the terminal answers the kitty probe, braille fallback at the same cells otherwise.

## Honesty

- **Shipped, picked, and UNVERIFIED are labelled plainly** — on this page and everywhere else. A design direction is never written as if it already works.
- **Match upstream at the boundary, diverge in the model.** Config, mod API, and herdr-core stay compatible so mods and habits carry over; what space and tab mean is our way. Where a model cannot map upstream, it degrades honestly instead of faking it.
- **The stack is public and labelled.** Rio fork, herdr-core fork, and herdr-rtui — what each layer does, and what is shipped versus planning: [tech architecture](architecture.html#stack).
- **Real over demo.** Claims are verified in a real run against real herdr-core; demo data is labelled demo and never upgrades a claim.

<!-- footer -->
herdr-rtui · [home](index.html) · [architecture](architecture.html) · [⭐ star on GitHub](https://github.com/jshawnwang/herdr-rtui)
