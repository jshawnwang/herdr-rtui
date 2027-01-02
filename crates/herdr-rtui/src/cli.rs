//! CLI surface: version/skill constants, usage,
//! argument parsing, headless mod commands,
//! check/debug/report entries and the plain-text
//! snapshot entry.
//!
//! Principle: Honesty.
//! Class: generic-adoptable.
//! Boundary: headless entries (--check/--snapshot/--install-mod/report); demo is labelled demo and install review precedes execution.
//! Stock upstream: works — no live claim is made from demo data.

use crate::{config, hc, App};
use std::io::Write;
use crate::{BadgeOwner, HerdrData, HostRequestJob, LayoutState, ModWatcher, PathBuf, RequestTarget, Terminal, apply_set_badge, draw, enrich_agent_detection, events_label, execute_host_request, herdr_data, llm_config_path, machine_nodes, mod_graphics, mod_short_name, overlay, pretty_mod_hotkey, refresh_output, set_motion_phase, spaces_of, terminal_space_id, worktree_root, xwindow};

/// Build version: dev musl builds stamp
/// `<next-patch>-pr<PR>-<MMDDHHMM>` (e.g. last release
/// 0.2.9 -> 0.2.10-pr111-12122229, issue #94) via
/// HERDR_RTUI_BUILD_VERSION; normal builds report the
/// workspace (last released) version.
pub(crate) const BASE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const VERSION: &str = match option_env!("HERDR_RTUI_BUILD_VERSION") {
    Some(v) => v,
    None => BASE_VERSION,
};

/// Agent skill text, embedded so `--skill` works from a release
/// tarball with no repo checkout. Source of truth is the file.
pub(crate) const SKILL: &str = include_str!("../../../skills/herdr-rtui/SKILL.md");

/// Embedded example mod (issue #62): last-resort default when no
/// `mods/example/` is found next to the binary (never cwd, #120)
/// (npm/archive layout), one level up, or in a config home — a
/// bare binary copied somewhere alone still starts. QuickJS
/// builds embed the shipped example mod itself; compiler-free
/// builds embed its JSON-tree equivalent (imports need QuickJS).
#[cfg(feature = "quickjs")]
pub(crate) const EMBEDDED_EXAMPLE_MOD: &str = include_str!("../../../mods/herdr/mod.js");
#[cfg(not(feature = "quickjs"))]
pub(crate) const EMBEDDED_EXAMPLE_MOD: &str = r#"export default {
  "type": "v_flex",
  "gap": 1,
  "children": [
    { "type": "text", "text": "herdr — default dashboard (embedded)" },
    { "type": "paragraph", "text": "No mods/herdr/ found next to the binary or in a config home; showing the embedded default. prefix+Tab focus, Enter terminal, prefix+Esc back, prefix+m mods." },
    { "type": "paragraph", "text": "The terminal pane is where you type: click a terminal (left) or that pane, type, Enter sends." }
  ]
};"#;

pub(crate) fn usage() -> &'static str {
    r#"herdr-rtui — Ratatui client for herdr-core (hc)
Character cells only: no GPU, works over SSH. Connects to an
hc socket; if none answers at TUI startup it auto-launches hc
once (hc server start, then the first shell asynchronously
behind a starting-shell pane — slow shell startup is OK). If no
live hc is reachable it notifies with the reason + remedy
and asks before demo preview (#123); --demo is explicit
preview. --demo/--check/--snapshot never
launch; --debug reproduces auto-launch with captured
output. User guide: docs/user-guide.md

USAGE:
  herdr-rtui [OPTIONS]              run the TUI
  herdr-rtui --check [OPTIONS]      diagnose, no TTY, exit
  herdr-rtui --debug [OPTIONS]      hc discovery/auto-launch
                                    trace, no TTY, exit
  herdr-rtui --snapshot [OPTIONS]   one 100x30 frame as text, exit
  herdr-rtui --headless [OPTIONS]   headless protocol server
                                    (refs #617, #626): 0600 Unix
                                    socket, JSON-lines
                                    hello/snapshot + invalidated/
                                    notify events + focus/space/
                                    ask/send/handover/open-terminal
                                    commands; never auto-launches hc
  herdr-rtui --install-mod <path|name> [--force] [--dry-run]
                                    install a mod, exit
  herdr-rtui --list-mods            list bundled + installed mods, exit
  herdr-rtui --codemode-proof       Pi built-in slice 1 proof
                                    (refs #821, rtui extension):
                                    vendored pi-codemode subset
                                    in a fresh daemon QuickJS
                                    context, fake tools/provider,
                                    watchdog + caps; exit
  herdr-rtui --durable-proof <dir> <start|resume|open|export-package>
                                    [--brain-package <dir>]
                                    Pi durable slice 2 proof
                                    (refs #846, rtui extension):
                                    vendored pi-durable subset in
                                    daemon QuickJS over host JSONL
                                    storage, fake provider/tools;
                                    start blocks until killed,
                                    resume proves kill/resume; exit
  herdr-rtui --run-mod <path> -- <args>
                                    headless QuickJS CLI entry, exit
  herdr-rtui reach read <pane>      read another pane (◎), exit
  herdr-rtui reach send <pane> <text...>
                                    send + wait turn + read back (◉)
  herdr-rtui reach keys <pane> <key...>
                                    press keys + read back
  herdr-rtui publish-card [file|-] [--wait] [--timeout <s>]
                                    publish a dashboard card
                                    (JSON; refs #782); --wait
                                    blocks for a declared
                                    approve/decline/choose
                                    action, then acks it
  herdr-rtui publish-plan [file|-] [--ttl <s>]
                                    publish plan items (JSON
                                    {items:[...]} or bare
                                    array) to the web Plan
                                    page /plan (refs #794)
  herdr-rtui publish-report <file|-> [--id <id>] [--title <t>] [--pane <pane>]
                                    publish a markdown report
                                    (<=256KiB, sandboxed)
  herdr-rtui publish-html <file> [--id <id>] [--title <t>] [--pane <pane>]
                                    publish single-file HTML
                                    (<=1MiB, sandboxed opaque
                                    origin, no external fetch)
  herdr-rtui wait-action <card-id> [--timeout <s>] [--no-ack]
                                    wait for a card action + ack
  herdr-rtui ack-action <card-id>   ack a delivered card action
  herdr-rtui agent-register --id <id> --name <name>
                    [--topic <t>] [--status working|needs-you|done]
                    [--space <slug>] [--ttl <s>]
                                    register a non-pane (sidechat)
                                    agent's presence on the web
                                    dashboard (refs #789); repeat
                                    to update, last-seen is
                                    brain-stamped, stale after TTL
  herdr-rtui agent-heartbeat --id <id> [--status <s>] [--topic <t>]
                                    heartbeat a registered agent
  herdr-rtui agent-answer <question-id> --text "<answer>"
                                    answer a question asked from
                                    a space web page (refs #789);
                                    lands in the page Q&A thread
                                    + dashboard card
  herdr-rtui web-info               daemon + web dashboard info
                                    (actual URL + token link)
  herdr-rtui web-rotate             rotate web token (old
                                    links/sessions die at once)
  herdr-rtui daemon-stop            stop the headless daemon
                                    brain (panes keep running)
  herdr-rtui uniview [--json] [--live] [--ascii]
                    [--width <cols>]
                                    review the locked UniView v1
                                    component support matrix
                                    (components x TUI/Web/HUD/
                                    Android/VS Code/Guest;
                                    native/reduced/named-
                                    unavailable + detail link;
                                    Android target unverified,
                                    refs #840/#853); --json for
                                    agents/scripts (schema
                                    herdr-rtui/uniview-matrix v1);
                                    --live asks the daemon
                                    (never spawns one; no daemon
                                    or no face declarations yet
                                    named, static table shown,
                                    exit 0)

RUN:
  --mod <path|name> mod.js to render, or a bundled/installed mod
                    name (default: config mod, else first
                    discovered mod, else mods/example/mod.js
                    next to the binary / rtui home (never
                    cwd), else the embedded example mod)
  --demo            force demo data (ignore any hc socket,
                    never auto-launch)
  --auto-launch     auto-launch hc at TUI startup if no socket
                    answers (default; or "auto_launch_hc": true
                    in settings.json)
  --no-auto-launch  never auto-launch hc; notify + ask before
                    demo if no socket answers (or
                    "auto_launch_hc": false)
  --hc-path <path>  hc binary for auto-launch (rtui extension;
                    else $HC_BIN, settings "core" key,
                    herdr-core/hc on PATH + usual install
                    dirs, bundled beside the binary,
                    login-shell PATH — upstream order)
  --x-window <xid>  show X11 window <xid> (decimal or 0x hex)
                    live over the selected pane, view-only;
                    needs Rio capture support (probed at
                    startup; Rio confirms before first
                    capture). Test trigger, no picker
  --session <name>  hc session name (else $HC_SESSION, else default)
  --socket <path>   hc socket path (else $HC_SOCKET, else search)
  --headless        serve the headless protocol v1
                    (refs #617, commands refs #626) for
                    frontends: hello + full snapshot
                    (machines/spaces/panes) +
                    snapshot.invalidated / notify events
                    + focus/space/ask/send/handover/
                    open-terminal commands over
                    JSON-lines. Not read-only: ask/send
                    deliver to panes, handover is the
                    one-writer typing ownership. Unknown
                    verbs error. Same-machine only;
                    Windows named pipe later (UNVERIFIED)
  --desktop         with --headless: explicitly show the
                    rtui phase (COMMAND/HANDOVER/BLOCKED)
                    on the desktop HUD via the vendored
                    DeskDive crate (refs #811/#839, rtui
                    extension). This is already the
                    default in glibc desktop builds
                    (plain --headless tries the HUD);
                    explicit --desktop on a build
                    without the desktop feature is a
                    named hard error; daemon keeps
                    serving if no display is reachable.
                    HUD Stop switches the desktop
                    runtime off (real release, refs
                    #849; way back via TUI menu / web
                    card, remembered off); the pencil
                    asks the focused space master
  --no-desktop      with --headless: never show the
                    desktop HUD (opt out of the
                    auto-on default, refs #839);
                    wins for the whole run (switch
                    disabled, named); herdr.desktop.*
                    names it off
  --headless-socket <path>
                    headless socket path (default
                    $XDG_RUNTIME_DIR/herdr-rtui/<session>.sock,
                    else ${XDG_STATE_HOME:-~/.local/state}/
                    herdr-rtui/<session>.sock; 0600)
  (settings) "web": internal web dashboard (refs #782,
                    rtui extension): the headless daemon
                    brain serves a browser face on
                    127.0.0.1:47890 + token by default
                    (next-free port fallback, actual URL
                    in the TUI menu: open / copy link /
                    rotate / stop daemon; token link
                    fragment -> HttpOnly cookie, Host/
                    Origin checked, never LAN/public).
                    "web": false opts out;
                    "web": {"port": 47890,
                    "static_dir": "~/site"} overrides
                    (static_dir served token-required
                    under /static/, no symlink escape,
                    no listing). Dashboard: Needs you /
                    Now / Spaces+machines / Reports /
                    System, live over WebSocket; v1
                    read + focus + ack + declared
                    approve/choose only (no config
                    forms, free-text send, terminal-in-
                    browser, or generic exec)
  --tab-share-daemon
                    serve layout tab sharing (refs #735):
                    owner + guest sockets beside the
                    headless socket, pane text from hc
                    terminal.read. Viewer guests only;
                    local endpoint (LAN/tailnet invite
                    later, never public by default)
  --join-tab <token>
                    join a shared layout tab as Viewer
                    with a guest token and print its
                    snapshot (local guest socket);
                    add --watch for the live guest view
                    (q quits, mouse points, typing is
                    never sent to host panes)
  --tab-share-listen <addr>
                    with --tab-share-daemon: also serve
                    LAN/tailnet guests over TLS on this
                    private address (never public)
  --join-tab-file <path>
                    join from an invite/token file
                    (token off argv; preferred)
  --join-tab-env <var>
                    join from an invite/token env var

MODS:
  --install-mod <path|name>
                    install a mod directory (main.js or
                    mod.js; main.js wins if both), a single
                    .js file, or a bundled mod name into
                    ~/.config/herdr-rtui/mods/<name>/
                    ($HERDR_RTUI_HOME/mods/<name>/ if set).
                    Prints a static review (files, API tokens)
                    before validating the mod loads; refuses
                    to overwrite unless --force. Then run
                    herdr-rtui --mod <name>, or set
                    "mod": "<name>" in settings.json
  --force           with --install-mod: replace an existing
                    install of the same name
  --dry-run         with --install-mod: print the static
                    review and exit; no validation (the entry
                    never runs) and nothing is copied.
                    Dry-run untrusted mods first
  --run-mod <path>  headless CLI mod (refs #537, rtui extension):
                    no TTY, no hc, no demo. Loads the ES module
                    (relative imports work), calls
                    globalThis.herdrCliMain(args) with the args
                    after --, pumps herdr.bundle + herdr.exec
                    host ops live (herdr.hc/worktree/llmComplete
                    reject named headless), prints the returned
                    {code, output} / string / number output and
                    exits with its code (throw = 1, missing
                    herdrCliMain = 2, 30 min cap). For bundle
                    lifecycle CLIs with no external runtime
  --pinned-mod <name|path>
                    pin a mod button in the status bar, left
                    of the ≡ menu (refs #557; repeatable, cap
                    4 shown, overflow named in the menu).
                    Icon/ascii/label from mod.json; click or
                    prefix+m toggles the dock (one dock mod
                    runs at a time; hidden keeps running so
                    its badge stays live). Or settings
                    "pinned_mods": ["clock", {"mod":"files",
                    "icon":"F","ascii":"fil","label":"Files"}]
                    Settings "dir_mods": [{"dir":"~/work/app",
                    "mod":"files"}] shows one badge (longest
                    dir wins, others in the ≡ menu) when the
                    focused local pane cd's into that dir or
                    a subdir — badge only, never auto-open,
                    no mod code until click or prefix+d
                    (claimed only when dir_mods configured;
                    bindable dir_mod). cd out removes the
                    badge, never closes an open dock; a
                    missing mod badges with ! and --check
                    reports it (refs #576). Project mods
                    (refs #582): <project>/.herdr-mods/<name>/
                    mod.json+mod.js badges when the focused
                    local pane cd's into the project/subdir
                    (nearest .herdr-mods/ wins, walk stops at
                    $HOME; "primary": true in mod.json
                    chooses the badge, else first by name,
                    refs #598) — badge only, no code runs
                    on cd/badge/hover/--check; first
                    click or prefix+d asks trust (mods
                    are not
                    sandboxed), allow remembers project dir +
                    content hash in the rtui home, any file
                    change asks again, deny is remembered and
                    quiet, revoke in the ≡ menu; settings
                    dir_mods wins the badge, name collisions
                    label (project), symlink escapes refused,
                    "project_mods": false disables discovery
  --list-mods       list bundled mods (next to the binary)
                    + installed mods (rtui home; app home
                    import-only), grouped, with entry, exit

CONFIG:
  --config <path>   settings.json override file (above rtui home)
  --app-home <path> herdr-app home, import source only (default
                    $HERDR_APP_HOME or ~/.config/herdr-app;
                    never layered/read automatically;
                    copy into rtui home ~/.config/herdr-rtui
                    to use)
  --theme <name>    theme preset (graphite/ink/moss/paper) or
                    themes/<name>.json in rtui home
  --border-style <s> pane borders, Zellij-style:
                    rounded (default)|plain|heavy|double|none;
                    or "border_style" in settings.json.
                    Focused pane border is accent+bold
                    (colors.border_focus), unfocused dim
                    (colors.border)
  --padding <0|1|2> horizontal cells inside pane borders
                    (default 0, tight Zellij-style; 0 vertical,
                    0 outer margin); or "padding" in settings.json
  --icons <set>     chrome status symbols: unicode (default,
                    ● ○ ! × ?) or ascii (* o ! x ?) for
                    fonts without the shapes; or "icons"
                    in settings.json
  --click-bar <m>   mouse-clickable chrome symbols: full
                    (default), compact (refresh/zoom move
                    into the ≡ menu; also automatic under
                    80 cols), or off (keyboard only); or
                    "click_bar" in settings.json
  --space-color <m> per-space identity color: auto (default,
                    deterministic hue per space name) or off;
                    or "space_color" / "space_colors"
                    per-name hex overrides in settings.json
  --no-tab-bar      hide the Zellij-style top tab bar
                    (or "show_tab_bar": false in settings.json)
  --no-status-bar   hide the bottom mode/help status bar
                    (or "show_status_bar": false in settings.json)
  --no-sidebar      hide the left spaces/machines sidebar
                    (or "show_sidebar": false in settings.json;
                    Ctrl+B b toggles it at runtime)
  --show-sidebar    show the left sidebar (wins over settings)
  --no-config       ignore config files

DIAGNOSTICS:
  --debug           no TTY: full hc discovery trace — env,
                    config homes, every socket candidate
                    (stat + validation/connect/RPC stage),
                    other herdr-core session sockets on
                    disk (report-only), every hc binary
                    location checked, and auto-launch
                    reproduced with captured stdout/stderr
                    + re-probe (skipped by --demo /
                    --no-auto-launch); exit 0 when hc ends
                    up live, 1 when not. Paste the output
                    into a bug report (review paths first)
  (in TUI)          prefix+Shift+d (or the menu) toggles a
                    temporary DBG overlay: hc/events state,
                    socket (~ masked), last event/action,
                    reloads/timers, measured draws/s +
                    frame ms, version, term/pane size.
                    Session-only; "debug_overlay": true in
                    settings starts it on. Esc/click-outside
                    closes. Separate from --debug above
  --check           no TTY: config report (applied/recognized/
                    unknown keys, bindings, mods), hc connected
                    vs demo + reason, terminals/machines, mod
                    tree; exit 0 ok, 1 error
  --snapshot        no TTY: render one 100x30 frame as plain text
  --join <invite>   start in guest view of a shared pane
                    (hc-share://… LAN or hc-share-local://…;
                    in-app: ≡ menu → join shared pane)
  --report-issue    print markdown diagnostics + a prefilled
                    GitHub issue URL and exit (no terminal
                    contents/secrets; in-app guide:
                    --mod mods/report-issue/mod.js)
  --changelog       print the embedded changelog and exit
                    (in-app viewer: --mod mods/changelog/mod.js)
  --skill           print the agent skill text and exit
  -h, --help        this help
  -V, --version     version

KEYS: modal TYPE/COMMAND (refs #525 slice 1): start
COMMAND (pill: COMMAND · i or click pane to type;
"start_mode": "type" is the escape hatch). i/Enter or
click inside a pane -> TYPE: plain typing reaches the
program unchanged (Tab is the program's; Smart Esc shell prompt COMMAND, else program). Click
outside a pane or press the prefix -> COMMAND: plain
keys drive rtui (j/k select, Tab cycles focus, r refresh),
an unknown key hints and never leaks to the pane.
Sidebar/picker/help/menu are COMMAND; the pill always
shows mode + focused thing. Navigation/close land
COMMAND, spawn/picker landing for typing lands TYPE,
rename returns to the previous mode. In COMMAND, ?
asks an agent (@ picks files/agents/spaces/panes/
machines, Up/Down/Tab/Enter chips, Esc cancels; : is
free) and / opens the agent-action commands picker
(Agent handover first, rtui split/name/help/config; Up/Down
wrap, Tab completes, Enter/click runs, Esc cancels).
Help: /help, prefix+?, menu. /config opens the
Settings|Keys hub (Tab pages, type filters, Left/Right
changes a scalar live + saves settings.json, Keys page
read-only effective bindings; /config <key> <value> sets
directly, /config <key> opens at that row; complex keys
edit settings.json, --no-config read-only). No underline
on ?// lines.
mode_type /
mode_command are bindable in keys.json. Ctrl+g locked
toggle, prefix+q quits, prefix+Shift+d DBG overlay;
plain q does not. Prefix (default Ctrl+B, must be a
ctrl/alt/cmd chord) is configurable; essential prefix
keys always work (hotkeys/remap cannot trap you);
keys.json scopes global/terminal/mod:/layout:/prefix are
real, unknown sections ignored+reported; hr ships no
chord defaults. --check prints the effective key table.
Spaces (refs #497): a space is machine + exact root dir,
derived — cd at the prompt moves the pane to its space, a
foreground child's cd does not; sidebar label is fish-style
(~/p/h/src), hover shows the full path, recent-first per
machine (focus reorders, status never does), folds are
remembered per machine+dir. prefix+n names the focused
thing (space row -> space label, pane -> pane name;
display only, empty clears); prefix+Shift+N opens the
name picker (space/pane/tab); prefix+Shift+B bookmarks
the space dir (empty bookmark click/Enter spawns there,
remove never kills); prefix+, renames the current space.
Flag/pin (refs #631): prefix+Shift+P on a multi-pane tab
flags the layout — name prompt first (prefilled, Enter
flags, Esc/empty flags nothing), copy of tree + stack +
selected pane into a named numbered tab on the left,
switches to it, persists; same layout again switches
there, unflag on it removes the tab (panes keep running,
land on main). Single pane pins the pane as a tab.
The ⚑ beside the active tab label and the ≡ menu row
name the target honestly (flag layout (4 panes) /
pin pane as tab). Clicking the active tab, or its
Alt+number, restores its layout when selection sits
outside the tree (refs #639); inside the tree it is a
no-op, and main follows selection unchanged.
Save/load keep layout tabs in-tree (stranded persisted
selection repaired on load), main exempt. Many tabs
window around the active tab with a +N overflow marker
(refs #646): clicking +N opens the ≡ menu, which lists
every tab as a switch row (full name, active marked,
dead tabs unavailable), so tabs past 9 stay reachable;
every visible tab hovers its full name with an honest
hint (Alt+1..9 only), close × only sits in a cell the
label reserved (folded/main/capped labels get none),
the merged-row suffix reserves its cells, and ⚑ works
with click chrome off, narrow, or Shift+clicked. Selecting
another pane on a pin tab lands on that pane's owning
layout/flagged tab (layout shown, pane selected) or
main when unowned (refs #642) — never the first
non-pin tab, no other saved selection rewritten.
Closing an inactive tab keeps your place (active tab,
selection, focus unchanged); move-pane/drag targets
exclude pin tabs, moving a pinned pane out leaves the
pin enterable, move-to-new-tab lands on the new tab,
and moving the last pane out leaves no empty tab
(refs #643).
Space stack (refs #556): click a space name, or ~ in
COMMAND, to stack that space's live panes as titles with
one expanded (view-only, nothing persisted; ~ again exits
restoring tab+pane; TYPE ~ is the program's). Any tab
press, Alt/prefix+number, Alt+Left/Right, menu/mod
new/close and pin/flag toggle leave it the same way
(refs #644); a failed cycle keeps it. Only the
▾/▸ icon folds. Alt+Up/Down + prefix+j/k cycle, title
click expands, prefix+c spawns in the space dir.
Stack + split (refs #723): a stack is a node in the
tab's layout tree — partial and multi-stack layouts
(Stack[agents] | Stack[logs]) are normal. prefix+c adds
a stacked pane focused-based (joins the focused stack,
or turns a plain pane into a stack; never a new tab —
menu + does that); prefix+v/- splits beside the focused
node/stack; prefix+Shift+s / the stack icon toggles
Stack all / Unstack and never spawns (unstack restores
the previous tree exactly); prefix+j/k cycles only the
focused stack; drag the divider beside a stack to
resize. Icon filled/half/outline = all/partial/split.
Right-click opens a context menu for the pane/tab/space/mod
under the pointer (empty/status: general menu minus quit;
program keeps right-click in TYPE body when it asked for
mouse reporting — pane menu via header/sidebar row, or body
in COMMAND; Esc cancels, nothing changes). Mouse click
inside a pane types there; click outside
(sidebar/chrome/empty) is COMMAND and selects/acts; coloured chrome symbols are clickable (tab + / ×,
merged-row/pane-header stack, | split beside, - split below,
maximize, × close,
status ≡ menu / ? help / r refresh / mod / sidebar, CM menu;
hover names the action + shortcut, --click-bar compact|off);
left-drag selects text in the starting pane
and copies on release (OSC 52), Ctrl+C/y re-copy a selection,
Esc clears it. Shift+drag selects across split panes (where
the terminal delivers Shift mouse events; otherwise its own
native selection happens). Drag a pane separator to resize (sidebar /
mod dock, saved to settings.json); [ ] and { } resize from
the keyboard. No mod pane by default: prefix+m opens a mod
docked by its manifest place/size (right split by default),
None or re-selecting it closes it. With pinned mods
(--pinned-mod / settings "pinned_mods") prefix+m toggles
the first pinned dock instead and the picker lives in the
≡ menu; pinned buttons sit left of ≡ with icon+badge. Dir mods
(settings "dir_mods") and project mods (.herdr-mods/ in the
project, trust prompt before first run) badge the focused
pane's directory, click or prefix+d opens. Mod hot-reloads
on save.

EXAMPLES:
  herdr-rtui --demo
  herdr-rtui --check
  herdr-rtui --debug                       # why is hc not found/live?
  herdr-rtui --snapshot --demo
  herdr-rtui --headless             # headless protocol server
  herdr-rtui --mod mods/braille-clock/mod.js
  herdr-rtui --mod mods/legacy-hotkeys/mod.js   # ctrl+b prefix keys
  herdr-rtui --changelog                        # what's new, embedded
  herdr-rtui --report-issue                     # bug-report diagnostics + URL
  herdr-rtui --mod mods/changelog/mod.js        # changelog viewer mod
  herdr-rtui --mod mods/files-diff/mod.js       # files + git diff of workdir
  herdr-rtui --install-mod ./my-mod            # install, then --mod my-mod
  herdr-rtui --list-mods                       # what is installed
  herdr-rtui uniview                           # UniView v1 matrix
  herdr-rtui uniview --json                    # matrix for agents
  herdr-rtui uniview --live                    # + daemon declarations
  herdr-rtui --run-mod ./cli.js -- doctor      # headless CLI mod
  herdr-rtui --theme ink --session work
  convert-mod herdr-app-mod.js -o converted.js  # audit + convert

hc socket search (upstream chosen first, then fallbacks):
--socket, $HC_SOCKET, socket in herdr-core config.toml,
$XDG_RUNTIME_DIR/herdr-core/<session>.sock else
/run/user/<uid>/herdr-core/<session>.sock (if it exists) else
${XDG_STATE_HOME:-~/.local/state}/herdr-core/<session>/<session>.sock,
then other runtime/state locations + $TMPDIR/... (Termux)"#
}

/// Print and exit-path output: ignore BrokenPipe (`--help | head`)
/// instead of panicking like println! does.
pub(crate) fn print_text(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    if !text.ends_with('\n') {
        let _ = out.write_all(b"\n");
    }
}

#[derive(Default)]
pub(crate) struct Args {
    pub(crate) mod_path: Option<PathBuf>,
    /// `--pinned-mod` references (refs #557), merged into
    /// cfg.pinned_mods after config load.
    pub(crate) pinned_cli: Vec<String>,
    pub(crate) demo: bool,
    pub(crate) check: bool,
    pub(crate) debug: bool,
    pub(crate) snapshot: bool,
    /// --headless: protocol server (refs #617, #626).
    pub(crate) headless: bool,
    /// --headless-socket `<path>`: headless socket override.
    pub(crate) headless_socket: Option<PathBuf>,
    /// --desktop / --no-desktop: daemon HUD phase face
    /// (refs #811, auto-on default refs #839).
    pub(crate) desktop: crate::desktop::DesktopMode,
    /// --tab-share-daemon (refs #735).
    pub(crate) tab_share_daemon: bool,
    pub(crate) tab_share_listen: Option<std::net::SocketAddr>,
    /// --join-tab `<token>` (refs #735).
    pub(crate) join_tab: Option<String>,
    pub(crate) join_tab_watch: bool,
    pub(crate) report_issue: bool,
    /// --join `<invite>`: start in guest view (refs #472).
    pub(crate) join_invite: Option<String>,
    pub(crate) install_mod: Option<PathBuf>,
    pub(crate) list_mods: bool,
    /// --codemode-proof: Pi built-in slice 1 proof (refs
    /// #821), explicit run only, exit. Demo/snapshot/check
    /// never run codemode scripts.
    pub(crate) codemode_proof: bool,
    /// --durable-proof `<dir> <phase>`: Pi durable slice 2
    /// proof (refs #846), explicit run only, exit.
    /// Demo/snapshot/check never run the durable agent.
    pub(crate) durable_proof: Option<(PathBuf, String)>,
    /// --brain-package `<dir>`: load the Pi brain package
    /// from an installed directory instead of embedded
    /// (refs #846 plugin-able boundary).
    pub(crate) brain_package: Option<PathBuf>,
    pub(crate) durable_ask: Option<(PathBuf, String, String)>,
    pub(crate) setup_pi: Option<String>,
    /// --run-mod `<path>` -- `<args>`: headless QuickJS CLI entry
    /// (refs #537), no TTY/hc/demo.
    pub(crate) run_mod: Option<PathBuf>,
    pub(crate) run_args: Vec<String>,
    pub(crate) x_window: Option<u32>,
    pub(crate) force: bool,
    pub(crate) dry_run: bool,
    pub(crate) overrides: config::Overrides,
    /// Resolved after config load.
    pub(crate) cfg: config::Config,
}

/// Where the mod to render comes from (issue #62).
pub(crate) enum ModSource {
    File(PathBuf),
    /// No mod file found anywhere; embedded example source.
    Embedded,
}

impl Args {
    /// Resolve the mod to render. Explicit `--mod <path>` is used
    /// as-is (a missing explicit path still errors, so typos are
    /// visible); `--mod <name>` and the config/discovered default
    /// resolve through `<exe_dir>/mods/` (npm/archive
    /// layout), `<exe_dir>/../mods/`, then the rtui home only (#132).
    /// Never the cwd (#120): a checkout mod needs an explicit path.
    /// The plain default is the example mod through the same
    /// search, and if nothing exists anywhere the embedded
    /// example mod is used instead of crashing on a missing
    /// `mods/example/mod.js` (the npm-install-from-any-cwd case).
    /// Pinned mod active at startup (refs #557): the
    /// remembered active one, else (first run) the first
    /// with `show` true, else the first. None when no
    /// pinned mods, remembered off, or the remembered
    /// name is no longer pinned. Explicit `--mod` wins
    /// over pinned at startup (see initial_layout).
    fn pinned_initial(&self) -> Option<&config::PinnedMod> {
        if self.cfg.pinned_mods.is_empty() {
            return None;
        }
        match &self.cfg.pinned_state {
            Some(state) => state
                .active
                .as_ref()
                .and_then(|name| self.cfg.pinned_mods.iter().find(|p| &p.name == name)),
            None => self
                .cfg
                .pinned_mods
                .iter()
                .find(|p| p.show)
                .or_else(|| self.cfg.pinned_mods.first()),
        }
    }

    /// Whether the startup pinned dock is visible: the
    /// remembered visibility, else the entry's `show`.
    fn pinned_initial_visible(&self) -> bool {
        match &self.cfg.pinned_state {
            Some(state) => state.visible,
            None => self.pinned_initial().map_or(false, |p| p.show),
        }
    }

    fn mod_source(&self) -> ModSource {
        let exe = config::exe_dir();
        let named = |name: &str| {
            config::resolve_named_mod(name, exe.as_deref(), &self.cfg.rtui_home)
        };
        if let Some(p) = &self.mod_path {
            // Bare name (no path separator, no extension): a
            // bundled/installed mod name, e.g. --mod report-issue.
            let bare = p.components().count() == 1 && p.extension().is_none();
            if bare {
                if let Some(found) = p.to_str().and_then(named) {
                    return ModSource::File(found);
                }
            }
            return ModSource::File(p.clone());
        }
        // Pinned startup (refs #557): the active pinned
        // mod is the dock watcher, shown or hidden-running.
        // A missing pinned file falls through to the
        // default/embedded watcher; the button warns.
        if let Some(pinned) = self.pinned_initial() {
            if let Some(path) = &pinned.path {
                if path.exists() {
                    return ModSource::File(path.clone());
                }
            }
        }
        if let Some(p) = &self.cfg.default_mod {
            if p.exists() {
                return ModSource::File(p.clone());
            }
            // Config named a mod that is not installed anywhere
            // we can see: try the example search, then embedded,
            // rather than exiting on a missing file.
        }
        // #112: default is the functional herdr dashboard,
        // not the example tour (which read as demo even live).
        match named("herdr").or_else(|| named("example")) {
            Some(found) => ModSource::File(found),
            None => ModSource::Embedded,
        }
    }

    /// Display label for the resolved mod (check/report/title).
    fn mod_path(&self) -> PathBuf {
        match self.mod_source() {
            ModSource::File(p) => p,
            ModSource::Embedded => {
                PathBuf::from("mods/herdr/mod.js (embedded)")
            }
        }
    }

    /// Initial dock layout (#195): no mod pane by default.
    /// An explicit `--mod` or a settings `"mod"` default is
    /// the user enabling a mod, so it docks by its manifest
    /// place/size (saved `mod_sizes` wins). A merely
    /// discovered installed mod stays closed until picked.
    pub(crate) fn initial_layout(&self) -> LayoutState {
        // Pinned startup (refs #557) decides the dock
        // unless an explicit --mod was given: remembered
        // active+visible docks, remembered hidden stays
        // hidden-running (badge live), remembered off
        // stays off even with a settings default mod.
        if self.mod_path.is_none() && !self.cfg.pinned_mods.is_empty() {
            return match self.pinned_initial() {
                Some(pinned) if self.pinned_initial_visible() => match &pinned.path {
                    Some(path) if path.exists() => {
                        let manifest = config::manifest_for_entry(path);
                        if manifest.overlay.is_some() {
                            LayoutState::from_cfg(&self.cfg)
                        } else {
                            LayoutState::docked(&self.cfg, &pinned.name, &manifest)
                        }
                    }
                    _ => LayoutState::from_cfg(&self.cfg),
                },
                Some(pinned) => LayoutState {
                    mod_name: Some(pinned.name.clone()),
                    ..LayoutState::from_cfg(&self.cfg)
                },
                None => LayoutState::from_cfg(&self.cfg),
            };
        }
        let enabled = self.mod_path.is_some() || self.cfg.default_mod_explicit;
        if !enabled {
            return LayoutState::from_cfg(&self.cfg);
        }
        let (name, manifest) = match self.mod_source() {
            ModSource::File(path) => {
                let m = config::manifest_for_entry(&path);
                (mod_short_name(&path), m)
            }
            // Embedded dashboard: same dock as mods/herdr.
            // If the user named a different mod that did not
            // resolve (e.g. settings "mod" in a bare checkout),
            // keep their name + default dock instead of
            // silently relabelling it herdr.
            ModSource::Embedded => {
                let named = self
                    .mod_path
                    .as_ref()
                    .or(self.cfg.default_mod.as_ref())
                    .map(|p| mod_short_name(p))
                    .filter(|n| n != "herdr" && n != "mod");
                match named {
                    Some(name) => (name, config::ModInfo::default()),
                    None => (
                        "herdr".to_string(),
                        config::ModInfo {
                            place: Some("right".into()),
                            size: Some(52.0),
                            focusable: true,
                            ..Default::default()
                        },
                    ),
                }
            }
        };
        // #192: an overlay-declaring mod floats; it never
        // docks, even when explicitly enabled.
        if manifest.overlay.is_some() {
            return LayoutState::from_cfg(&self.cfg);
        }
        LayoutState::docked(&self.cfg, &name, &manifest)
    }

    /// `host_requests`: true in the TUI (dispatcher drains
    /// `herdr.hc`) and in --check (upstream check loads the
    /// mod for real; `hc(args)` runs, see drain_check_hc);
    /// --snapshot passes false so bindings reject clearly.
    pub(crate) fn watcher(
        &self,
        data: HerdrData,
        host_requests: bool,
    ) -> Result<ModWatcher, String> {
        match self.mod_source() {
            ModSource::File(p) => match if host_requests {
                ModWatcher::new_with_host_requests(p, data.clone())
            } else {
                ModWatcher::new_with(p, data.clone())
            } {
                Ok(w) => Ok(w),
                // No-QuickJS build + default (not explicitly
                // requested) import-syntax mod found on disk —
                // e.g. running --check from a repo checkout, or
                // the prebuilt Termux archive next to shipped
                // mods/. The embedded JSON-tree example keeps
                // the binary usable instead of exiting; an
                // explicit --mod still errors clearly.
                Err(e)
                    if cfg!(not(feature = "quickjs"))
                        && self.mod_path.is_none()
                        && e.contains("import syntax needs the quickjs feature") =>
                {
                    if host_requests {
                        ModWatcher::new_embedded_host_requests(
                            PathBuf::from("mods/herdr/mod.js (embedded)"),
                            EMBEDDED_EXAMPLE_MOD,
                            data,
                        )
                    } else {
                        ModWatcher::new_embedded(
                            PathBuf::from("mods/herdr/mod.js (embedded)"),
                            EMBEDDED_EXAMPLE_MOD,
                            data,
                        )
                    }
                }
                Err(e) => Err(e),
            },
            ModSource::Embedded => {
                if host_requests {
                    ModWatcher::new_embedded_host_requests(
                        PathBuf::from("mods/herdr/mod.js (embedded)"),
                        EMBEDDED_EXAMPLE_MOD,
                        data,
                    )
                } else {
                    ModWatcher::new_embedded(
                        PathBuf::from("mods/herdr/mod.js (embedded)"),
                        EMBEDDED_EXAMPLE_MOD,
                        data,
                    )
                }
            }
        }
    }
    /// Explicit `--mod` naming a mod whose manifest declares
    /// `overlay:{...}` (#192): it opens as an overlay over
    /// the default frame instead of docking.
    /// Returns the discovered entry for the resolved path.
    pub(crate) fn explicit_overlay(&self) -> Option<config::ModInfo> {
        self.mod_path.as_ref()?;
        let path = match self.mod_source() {
            ModSource::File(p) => p,
            ModSource::Embedded => return None,
        };
        let dir = path.parent()?.to_path_buf();
        let text = std::fs::read_to_string(dir.join("mod.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let overlay = config::OverlaySpec::parse(v.get("overlay")?).ok()?;
        Some(config::ModInfo {
            name: dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "mod".into()),
            source: config::ModSourceKind::Bundled,
            dir,
            main: Some(path),
            place: v.get("place").and_then(|x| x.as_str()).map(str::to_string),
            size: v.get("size").and_then(|x| x.as_f64()),
            focusable: v
                .get("focusable")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            title: v.get("title").and_then(|x| x.as_str()).map(str::to_string),
            icon: v.get("icon").and_then(|x| x.as_str()).map(str::to_string),
            ascii: v.get("ascii").and_then(|x| x.as_str()).map(str::to_string),
            label: v.get("label").and_then(|x| x.as_str()).map(str::to_string),
            // Explicit overlay mod, not a project mod:
            // "primary" (#598) does not apply here.
            primary: false,
            overlay: Some(overlay),
            manifest_error: None,
        })
    }

    /// The default underlying mod (herdr dashboard, else example,
    /// else embedded) — what runs underneath an explicit
    /// overlay mod (#192).
    pub(crate) fn default_watcher(
        &self,
        data: HerdrData,
        host_requests: bool,
    ) -> Result<ModWatcher, String> {
        let exe = config::exe_dir();
        let named = |name: &str| {
            config::resolve_named_mod(name, exe.as_deref(), &self.cfg.rtui_home)
        };
        match named("herdr").or_else(|| named("example")) {
            Some(found) if host_requests => {
                ModWatcher::new_with_host_requests(found, data)
            }
            Some(found) => ModWatcher::new_with(found, data),
            None if host_requests => ModWatcher::new_embedded_host_requests(
                PathBuf::from("mods/herdr/mod.js (embedded)"),
                EMBEDDED_EXAMPLE_MOD,
                data,
            ),
            None => ModWatcher::new_embedded(
                PathBuf::from("mods/herdr/mod.js (embedded)"),
                EMBEDDED_EXAMPLE_MOD,
                data,
            ),
        }
    }

    /// Plain probe: --check / --snapshot. Never launches hc.
    fn snapshot(&self) -> hc::Snapshot {
        let mut snap = hc::snapshot_with(
            self.demo,
            self.cfg.socket.as_deref(),
            self.cfg.session.as_deref(),
        );
        enrich_agent_detection(&mut snap, &self.cfg.known_agents);
        snap
    }
    /// TUI snapshot: auto-launches hc once per process when no
    /// socket answers (issue #33, refs #478: server start
    /// first, first shell async behind a placeholder).
    /// `attempted` is owned by run_tui so refresh/reconnect
    /// cannot spawn repeatedly.
    pub(crate) fn snapshot_auto(&self, attempted: &mut bool) -> (hc::Snapshot, Option<hc::FirstShell>) {
        let (mut snap, first) = hc::snapshot_with_auto_launch(
            self.demo,
            self.cfg.socket.as_deref(),
            self.cfg.session.as_deref(),
            &hc::AutoLaunch {
                enabled: self.cfg.auto_launch_hc,
                hc_path: self.cfg.hc_path.clone(),
                core: self.cfg.core.clone(),
                core_source: self.cfg.core_source.clone(),
            },
            attempted,
        );
        enrich_agent_detection(&mut snap, &self.cfg.known_agents);
        (snap, first)
    }
}

pub(crate) fn parse_args() -> Result<Option<Args>, String> {
    let mut a = Args {
        mod_path: None,
        pinned_cli: Vec::new(),
        demo: false,
        check: false,
        debug: false,
        snapshot: false,
        headless: false,
        headless_socket: None,
        desktop: crate::desktop::DesktopMode::Auto,
        tab_share_daemon: false,
        tab_share_listen: None,
        join_tab: None,
        join_tab_watch: false,
        report_issue: false,
        join_invite: None,
        install_mod: None,
        list_mods: false,
        codemode_proof: false,
        durable_proof: None,
        durable_ask: None,
        setup_pi: None,
        brain_package: None,
        run_mod: None,
        run_args: Vec::new(),
        x_window: None,
        force: false,
        dry_run: false,
        overrides: config::Overrides::default(),
        cfg: config::Config::default(),
    };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw
        .first()
        .is_some_and(|v| crate::web::CLI_VERBS.contains(&v.as_str()))
    {
        match crate::web::cli_command(&raw, VERSION) {
            Ok(text) => {
                print_text(&text);
                return Ok(None);
            }
            Err(e) => return Err(e),
        }
    }
    if raw.first().map(String::as_str) == Some("uniview") {
        match crate::uniview::cli_command(&raw) {
            Ok(text) => {
                print_text(&text);
                return Ok(None);
            }
            Err(e) => return Err(e),
        }
    }
    if raw.first().map(String::as_str) == Some("reach") {
        match hc::reach_verb(&raw[1..]) {
            Ok(text) => {
                print_text(&text);
                return Ok(None);
            }
            Err(e) => return Err(e),
        }
    }
    let mut it = raw.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_text(usage());
                return Ok(None);
            }
            "-V" | "--version" => {
                print_text(&format!("herdr-rtui {VERSION}"));
                return Ok(None);
            }
            "--skill" => {
                print_text(SKILL);
                return Ok(None);
            }
            "--changelog" => {
                print_text(ratatui_shell::changelog::CHANGELOG_MD);
                return Ok(None);
            }
            "--check" => a.check = true,
            "--debug" => a.debug = true,
            "--snapshot" => a.snapshot = true,
            "--headless" => a.headless = true,
            "--desktop" => {
                a.desktop = crate::desktop::DesktopMode::On
            }
            "--no-desktop" => {
                a.desktop = crate::desktop::DesktopMode::Off
            }
            "--headless-socket" => {
                a.headless_socket = Some(PathBuf::from(
                    it.next().ok_or("--headless-socket needs a path")?,
                ));
            }
            "--report-issue" => a.report_issue = true,
            "--install-mod" => {
                a.install_mod = Some(PathBuf::from(
                    it.next().ok_or("--install-mod needs a path or mod name")?,
                ));
            }
            "--list-mods" => a.list_mods = true,
            "--codemode-proof" => a.codemode_proof = true,
            "--durable-proof" => {
                let dir = PathBuf::from(
                    it.next().ok_or("--durable-proof needs a directory")?,
                );
                let phase = it
                    .next()
                    .ok_or("--durable-proof needs a phase: start|resume|open")?
                    .to_string();
                a.durable_proof = Some((dir, phase));
            }
            "--durable-ask" => {
                let dir = PathBuf::from(it.next().ok_or("--durable-ask needs a directory")?);
                let role = it.next().ok_or("--durable-ask needs a role")?.to_string();
                let prompt = it.next().ok_or("--durable-ask needs a prompt")?.to_string();
                a.durable_ask = Some((dir, role, prompt));
            }
            "--setup-pi" => {
                a.setup_pi = Some(it.next().ok_or("--setup-pi needs a mode: check|init|plan|apply|token|verify")?.to_string());
            }
            "--brain-package" => {
                a.brain_package = Some(PathBuf::from(
                    it.next().ok_or("--brain-package needs a directory")?,
                ));
            }
            "--run-mod" => {
                a.run_mod = Some(PathBuf::from(
                    it.next().ok_or("--run-mod needs a mod path")?,
                ));
            }
            "--" => {
                if a.run_mod.is_none() {
                    return Err(
                        "-- <args> only applies after --run-mod <path>"
                            .into(),
                    );
                }
                a.run_args.extend(it.by_ref());
            }
            "--force" => a.force = true,
            "--dry-run" => a.dry_run = true,
            "--demo" => a.demo = true,
            "--tab-share-daemon" => a.tab_share_daemon = true,
            "--tab-share-listen" => {
                let addr = it.next().ok_or("--tab-share-listen needs host:port")?;
                a.tab_share_listen = Some(
                    addr.parse()
                        .map_err(|_| format!("--tab-share-listen {addr}: not host:port"))?,
                );
            }
            "--join-tab" => {
                a.join_tab = Some(
                    it.next()
                        .ok_or("--join-tab needs a guest token")?
                        .to_string(),
                );
            }
            "--watch" => a.join_tab_watch = true,
            "--join-tab-file" => {
                let path = it.next().ok_or("--join-tab-file needs a path")?;
                a.join_tab = Some(
                    std::fs::read_to_string(&path)
                        .map_err(|e| format!("--join-tab-file {path}: {e}"))?
                        .trim()
                        .to_string(),
                );
            }
            "--join-tab-env" => {
                let var = it.next().ok_or("--join-tab-env needs a variable name")?;
                a.join_tab = Some(
                    std::env::var(&var)
                        .map_err(|_| format!("--join-tab-env {var}: not set"))?
                        .trim()
                        .to_string(),
                );
            }
            "--join" => {
                a.join_invite = Some(it.next().ok_or("--join needs a share invite")?);
            }
            "--x-window" => {
                let raw = it.next().ok_or("--x-window needs a window id")?;
                a.x_window = Some(xwindow::parse_xid(&raw).ok_or_else(|| {
                    format!("--x-window: {raw:?} is not a nonzero X window id (decimal or 0x hex)")
                })?);
            }
            "--mod" => {
                a.mod_path = Some(PathBuf::from(it.next().ok_or("--mod needs a path")?));
            }
            "--pinned-mod" => {
                a.pinned_cli
                    .push(it.next().ok_or("--pinned-mod needs a mod name or path")?);
            }
            "--config" => {
                a.overrides.config_file =
                    Some(PathBuf::from(it.next().ok_or("--config needs a path")?));
            }
            "--app-home" => {
                a.overrides.app_home =
                    Some(PathBuf::from(it.next().ok_or("--app-home needs a path")?));
            }
            "--theme" => {
                a.overrides.theme = Some(it.next().ok_or("--theme needs a name")?);
            }
            "--border-style" => {
                a.overrides.border_style =
                    Some(it.next().ok_or("--border-style needs a style")?);
            }
            "--padding" => {
                a.overrides.padding =
                    Some(it.next().ok_or("--padding needs 0, 1 or 2")?);
            }
            "--icons" => {
                a.overrides.icons =
                    Some(it.next().ok_or("--icons needs unicode or ascii")?);
            }
            "--click-bar" => {
                a.overrides.click_bar = Some(
                    it.next().ok_or("--click-bar needs full, compact or off")?,
                );
            }
            "--space-color" => {
                a.overrides.space_color =
                    Some(it.next().ok_or("--space-color needs auto or off")?);
            }
            "--session" => {
                a.overrides.session = Some(it.next().ok_or("--session needs a name")?);
            }
            "--socket" => {
                a.overrides.socket =
                    Some(PathBuf::from(it.next().ok_or("--socket needs a path")?));
            }
            "--auto-launch" => a.overrides.auto_launch_hc = Some(true),
            "--no-auto-launch" => a.overrides.auto_launch_hc = Some(false),
            "--hc-path" => {
                a.overrides.hc_path =
                    Some(PathBuf::from(it.next().ok_or("--hc-path needs a path")?));
            }
            "--no-tab-bar" => a.overrides.show_tab_bar = Some(false),
            "--no-status-bar" => a.overrides.show_status_bar = Some(false),
            "--no-sidebar" => a.overrides.show_sidebar = Some(false),
            "--show-sidebar" => a.overrides.show_sidebar = Some(true),
            "--no-config" => a.overrides.no_config = true,
            other => return Err(format!("unknown argument: {other}\n\n{}", usage())),
        }
    }
    a.cfg = config::Config::load(&a.overrides);
    for spec in a.pinned_cli.clone() {
        a.cfg.add_pinned_mod(&spec, None, None, None, true);
    }
    Ok(Some(a))
}

/// `--run-mod <path> -- <args>` (refs #537): headless QuickJS
/// CLI entry. Explicit live mode for bundle/exec only — no
/// TTY, no hc socket, no demo data. hc/worktree/llmComplete
/// reject named; demo/check/snapshot gates unchanged.

/// --codemode-proof (refs #821 slice 1): explicit proof
/// surface only. Runs the deterministic proof script, an
/// infinite loop (watchdog must interrupt it), then the
/// proof again (next run must be healthy), printing one
/// JSON outcome per run. No Node, no external Pi binary,
/// no provider key. Demo/snapshot/check never call this.
pub(crate) fn codemode_proof_cmd() -> Result<(), String> {
    use ratatui_shell::codemode::{
        run_codemode_proof, CodemodeLimits, CAP_WATCHDOG, PROOF_SOURCE,
    };
    let limits = CodemodeLimits::default();
    let proof = run_codemode_proof(PROOF_SOURCE, &limits);
    let loop_out = run_codemode_proof("while (true) {}", &limits);
    let next = run_codemode_proof(PROOF_SOURCE, &limits);
    for (label, out) in [
        ("proof", &proof),
        ("watchdog", &loop_out),
        ("next-run", &next),
    ] {
        let json = serde_json::to_string(out)
            .map_err(|e| format!("codemode-proof: {e}"))?;
        print_text(&format!("codemode-proof {label}: {json}"));
    }
    if proof.ok
        && !loop_out.ok
        && loop_out.error_kind.as_deref() == Some(CAP_WATCHDOG)
        && next.ok
    {
        print_text(
            "codemode-proof: PASS (fresh context, fake tools/provider, watchdog, next run healthy)",
        );
        Ok(())
    } else {
        Err("codemode-proof: FAIL (see outcomes above)".to_string())
    }
}

/// `--durable-proof <dir> <start|resume|open>` (refs #846
/// slice 2): explicit proof surface only. `start` submits
/// with the fake provider/tools and blocks until killed;
/// `resume` reopens the same storage and must show the
/// finished call not rerun, the replay-safe call rerun, the
/// unsafe call interrupted (never replayed), and the parked
/// approve/ask signal delivered after the restart. No Node,
/// no provider key, no spawn. Demo/snapshot/check never
/// call this.
pub(crate) fn durable_proof_cmd(
    dir: &std::path::Path,
    phase: &str,
    brain_package: Option<&std::path::Path>,
) -> Result<(), String> {
    let out =
        ratatui_shell::durable::run_durable_proof_with_package(dir, phase, brain_package);
    let json = serde_json::to_string(&out).map_err(|e| format!("durable-proof: {e}"))?;
    print_text(&format!("durable-proof {phase}: {json}"));
    if phase == "resume" {
        let c = &out.counters;
        let before = &out.counters_before_signal;
        let pass = out.ok
            && c.get("finished_read") == Some(&1)
            && c.get("safe_read") == Some(&2)
            && c.get("unsafe_act") == Some(&1)
            && c.get("ask_approve") == Some(&2)
            && before.get("ask_approve") == Some(&1)
            && out.signal.as_deref() == Some("delivered")
            && out
                .answer
                .as_deref()
                .map(|a| {
                    a.contains("finished-ok")
                        && a.contains("safe-ok")
                        && a.contains("interrupted")
                        && a.contains("approved:yes")
                })
                .unwrap_or(false);
        if pass {
            print_text(
                "durable-proof: PASS (kill/resume: finished not rerun, replay-safe rerun, unsafe interrupted never replayed, parked ask signalled after restart; fake provider/tools)",
            );
            return Ok(());
        }
        return Err("durable-proof: FAIL (see outcome above)".to_string());
    }
    if out.ok {
        Ok(())
    } else {
        Err(format!(
            "durable-proof: FAIL ({})",
            out.error.as_deref().unwrap_or("unknown")
        ))
    }
}

pub(crate) fn run_mod_cmd(args: &Args, path: &std::path::Path) -> Result<(), String> {
    if args.demo || args.check || args.snapshot {
        return Err(
            "--run-mod cannot combine with --demo/--check/--snapshot"
                .into(),
        );
    }
    let data = HerdrData {
        source: "headless --run-mod (no hc)".into(),
        live: true,
        workdir: std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().into_owned()),
        workdir_source: "process cwd (headless --run-mod)".into(),
        home: config::user_home().to_string_lossy().into_owned(),
        username: config::username(),
        exe_dir: config::exe_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        ..HerdrData::default()
    };
    let mut watcher =
        ModWatcher::new_with_host_requests(path.to_path_buf(), data)
            .map_err(|e| format!("--run-mod {}: {e}", path.display()))?;
    watcher
        .start_cli(&args.run_args)
        .map_err(|e| format!("--run-mod {}: {e}", path.display()))?;
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
    loop {
        // Child sessions (refs #812): deliver streamed
        // lines/exit; stale-generation owners swept.
        ratatui_shell::child::retain_owners(
            "dock:",
            &[format!("dock:{}", watcher.generation())],
        );
        for event in ratatui_shell::child::drain_events("dock:", 256) {
            if event.owner
                == format!("dock:{}", watcher.generation())
            {
                watcher.deliver_child(
                    event.child_id,
                    &event.kind,
                    &event.payload,
                );
            }
        }
        for req in watcher.take_requests() {
            let result = if matches!(
                req.op.as_str(),
                "bundle" | "exec" | "childSpawn" | "childWrite"
                    | "childClose" | "childKill"
            ) {
                execute_host_request(&HostRequestJob {
                    target: RequestTarget::Dock {
                        generation: watcher.generation(),
                    },
                    request: req.clone(),
                    socket: None,
                    live: true,
                    workdir: std::env::current_dir().ok(),
                    worktree_root: worktree_root(&args.cfg),
                    llm_config_path: llm_config_path(),
                    hc_binary: None,
                    checking: false,
                    web: None,
                })
            } else {
                Err(format!(
                    "headless --run-mod: herdr.{} unavailable                      (only herdr.bundle + herdr.exec + herdr.child are live headless)",
                    req.op
                ))
            };
            watcher.deliver(req.id, result);
        }
        watcher.tick();
        match watcher.cli_result()? {
            Some(Ok((code, output))) => {
                if !output.is_empty() {
                    print_text(&output);
                }
                // No child outlives --run-mod (refs #812).
                ratatui_shell::child::kill_owner(&format!(
                    "dock:{}",
                    watcher.generation()
                ));
                if code != 0 {
                    std::process::exit(code);
                }
                return Ok(());
            }
            Some(Err(e)) => {
                if let Some(msg) = e.strip_prefix("missing:") {
                    eprintln!("herdr-rtui: --run-mod {}: {msg}", path.display());
                    std::process::exit(2);
                }
                let msg = e.strip_prefix("throw:").unwrap_or(&e);
                return Err(format!("--run-mod {}: {msg}", path.display()));
            }
            None => {}
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "--run-mod {}: timed out after 30 min waiting for                  herdrCliMain to settle",
                path.display()
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// `--install-mod <path|name>` (#75): print the static
/// review (#122), validate the mod loads, copy it into the
/// rtui home, and say how to run it. With `--dry-run`,
/// return after the review: no validation, no copy.
pub(crate) fn install_mod_cmd(args: &Args, src: &std::path::Path) -> Result<(), String> {
    let installed = config::install_mod(
        &args.cfg,
        src,
        args.force,
        args.dry_run,
        // The static review prints before validation loads
        // (executes) the candidate entry (#122).
        &|report| print_text(report),
        &|entry| {
            ModWatcher::new_with(entry.to_path_buf(), HerdrData::default()).map(|_| ())
        },
    )?;
    if args.dry_run {
        print_text("dry run: reviewed only; nothing validated or installed");
        return Ok(());
    }
    print_text(&format!(
        "installed mod {:?} -> {}\nrun it: herdr-rtui --mod {}\nmake it the default: \"mod\": {:?} in {}/settings.json\nlist installed: herdr-rtui --list-mods",
        installed.name,
        installed.entry.display(),
        installed.name,
        installed.name,
        args.cfg.rtui_home.display(),
    ));
    Ok(())
}

/// `--list-mods` (#132/#175): bundled mods next to the
/// binary + installed mods in the rtui home, grouped — the
/// same discovery the TUI picker offers. The herdr-app home
/// is import-only and never listed as runnable.
pub(crate) fn list_mods_cmd(args: &Args) -> Result<(), String> {
    let mods = config::picker_mods(config::exe_dir().as_deref(), &args.cfg.rtui_home);
    let mut out = format!(
        "mods discovered ({}): bundled next to the binary + installed in rtui home {} (herdr-app home {} is import-only; installed shadows bundled by name)\n",
        mods.len(),
        args.cfg.rtui_home.display(),
        args.cfg.app_home.display(),
    );
    if mods.is_empty() {
        out.push_str(&format!(
            "  (none — install one: herdr-rtui --install-mod <path|name>, into {}/mods/<name>/)\n",
            args.cfg.rtui_home.display()
        ));
    }
    for source in [config::ModSourceKind::Bundled, config::ModSourceKind::Installed] {
        let group: Vec<&config::ModInfo> =
            mods.iter().filter(|m| m.source == source).collect();
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "{} ({}):\n",
            match source {
                config::ModSourceKind::Bundled => "bundled",
                config::ModSourceKind::Installed => "installed",
                config::ModSourceKind::Project => "project",
            },
            group.len()
        ));
        for m in group {
            // Static universal verdict (refs #772) on
            // the line; reasons ride --check / install
            // review / headless, not every list row.
            let verdict =
                crate::verdict::static_verdict_for_dir(&m.dir);
            out.push_str(&format!(
                "  {} {} entry={} dir={}{}{}{}\n",
                m.name,
                verdict.compact(),
                m.main
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "- (no mod.js/main.js)".into()),
                m.dir.display(),
                m.place
                    .as_deref()
                    .map(|p| format!(" place={p}"))
                    .unwrap_or_default(),
                m.overlay
                    .as_ref()
                    .map(|o| format!(" {}", o.describe()))
                    .unwrap_or_default(),
                m.manifest_error
                    .as_ref()
                    .map(|e| format!(" error: {e}"))
                    .unwrap_or_default(),
            ));
        }
    }
    print_text(out.trim_end());
    Ok(())
}

/// `--debug`: full hc discovery / auto-launch trace, no TTY.
/// Unlike `--check`/`--report-issue` (probe only, never
/// launch), this reproduces the TUI startup path — probe,
/// other-session scan, binary search, auto-launch with
/// captured stdout/stderr, re-probe — so "existing core not
/// found / auto-launch failed" can be debugged from one
/// paste-able output. Exit 0 when hc ends up live, 1 when
/// not (including forced `--demo`). Paths/env are shown
/// as-is: review before pasting publicly.
pub(crate) fn debug_cmd(args: &Args) -> Result<(), String> {
    use std::fmt::Write as _;
    let cfg = &args.cfg;
    let over = &args.overrides;
    let mut out = String::new();
    let _ = writeln!(out, "herdr-rtui {VERSION} --debug");
    let _ = writeln!(
        out,
        "platform: {} / {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    match std::env::current_exe() {
        Ok(exe) => {
            let _ = writeln!(out, "exe: {}", exe.display());
        }
        Err(e) => {
            let _ = writeln!(out, "exe: unknown ({e})");
        }
    }
    // Setting values + where each came from. Settings vs
    // built-in default cannot always be told apart after
    // config load, and the trace says so instead of guessing.
    let session_source = if over.session.is_some() {
        "--session flag"
    } else if cfg.session.is_some() {
        "settings.json"
    } else if std::env::var_os("HC_SESSION").is_some_and(|v| !v.is_empty()) {
        "$HC_SESSION"
    } else {
        "default"
    };
    let _ = writeln!(
        out,
        "session setting: {} (source: {session_source})",
        cfg.session.as_deref().unwrap_or("(unset)")
    );
    let socket_source = if over.socket.is_some() {
        "--socket flag"
    } else if cfg.socket.is_some() {
        "settings.json"
    } else if std::env::var_os("HC_SOCKET").is_some_and(|v| !v.is_empty()) {
        "$HC_SOCKET"
    } else {
        "search (candidates below)"
    };
    let _ = writeln!(
        out,
        "socket setting: {} (source: {socket_source})",
        cfg.socket
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(unset)".into())
    );
    let hc_path_source = if over.hc_path.is_some() {
        "--hc-path flag"
    } else if cfg.hc_path.is_some() {
        "settings.json"
    } else if std::env::var_os("HC_BIN").is_some_and(|v| !v.is_empty()) {
        "$HC_BIN (see binary search)"
    } else {
        "search (binary search below)"
    };
    let _ = writeln!(
        out,
        "hc_path setting: {} (source: {hc_path_source})",
        cfg.hc_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(unset)".into())
    );
    let _ = writeln!(
        out,
        "core setting: {} (source: {})",
        cfg.core.as_deref().unwrap_or("(unset)"),
        cfg.core_source.as_deref().unwrap_or("not set")
    );
    let auto_source = if over.auto_launch_hc.is_some() {
        "--auto-launch/--no-auto-launch flag"
    } else {
        "settings.json or default (on)"
    };
    let _ = writeln!(
        out,
        "auto-launch: {} (source: {auto_source}{})",
        if cfg.auto_launch_hc { "enabled" } else { "disabled" },
        if args.demo { "; --demo also skips it" } else { "" }
    );
    let _ = writeln!(
        out,
        "config homes: rtui {} · herdr-app {} (import-only; only its `core` key is read for discovery)",
        cfg.rtui_home.display(),
        cfg.app_home.display()
    );
    if !cfg.report.errors.is_empty() {
        let _ = writeln!(
            out,
            "config errors: {} (see --check for detail)",
            cfg.report.errors.len()
        );
    }
    let _ = writeln!(out, "environment:");
    for var in [
        "HOME",
        "USERPROFILE",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "TMPDIR",
        "PREFIX",
        "HC_SOCKET",
        "HC_SESSION",
        "HC_BIN",
        "SHELL",
        "HERDR_RTUI_HOME",
        "HERDR_APP_HOME",
    ] {
        match std::env::var(&var) {
            Ok(v) if !v.is_empty() => {
                let _ = writeln!(out, "  {var}={v}");
            }
            _ => {
                let _ = writeln!(out, "  {var}=(unset)");
            }
        }
    }
    #[cfg(unix)]
    {
        // SAFETY: getuid/geteuid have no preconditions.
        let (uid, euid) = unsafe { (libc::getuid(), libc::geteuid()) };
        let _ = writeln!(out, "  uid={uid} euid={euid}");
    }
    let debug = hc::debug_hc(
        args.demo,
        cfg.socket.as_deref(),
        cfg.session.as_deref(),
        &hc::AutoLaunch {
            enabled: cfg.auto_launch_hc,
            hc_path: cfg.hc_path.clone(),
            core: cfg.core.clone(),
            core_source: cfg.core_source.clone(),
        },
    );
    for line in &debug.lines {
        let _ = writeln!(out, "{line}");
    }
    print_text(out.trim_end());
    if debug.snapshot.live {
        Ok(())
    } else {
        Err(
            "debug: hc is not live (see verdict/next step above)"
                .to_string(),
        )
    }
}

/// --check host requests (refs #417): upstream check
/// loads the mod for real, so queued `hc(args)` calls
/// execute the discovered hc binary here and settle,
/// bounded (64 calls; each already 30 s-capped) so a
/// mod cannot loop check forever. Other ops keep their
/// check rejection (typed hc / exec / worktree /
/// llmComplete stay side-effect free in rtui check —
/// exec running real in check is a known remaining
/// divergence). Returns how many hc(args) ran.
pub(crate) fn drain_check_hc(
    watcher: &mut ModWatcher,
    args: &Args,
    snap: &hc::Snapshot,
) -> usize {
    let hc_binary =
        hc::find_hc_binary(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref());
    let mut ran = 0usize;
    for _ in 0..64 {
        let reqs = watcher.take_requests();
        if reqs.is_empty() {
            break;
        }
        for req in reqs {
            let is_argv = req.op == "hc"
                && serde_json::from_str::<serde_json::Value>(&req.params)
                    .ok()
                    .is_some_and(|v| v.get("argv").is_some());
            let result = if is_argv {
                ran += 1;
                execute_host_request(&HostRequestJob {
                    target: RequestTarget::Dock { generation: 1 },
                    request: req.clone(),
                    socket: snap.socket.clone(),
                    live: snap.live,
                    workdir: None,
                    worktree_root: worktree_root(&args.cfg),
                    llm_config_path: llm_config_path(),
                    hc_binary: hc_binary.clone(),
                    checking: true,
                    web: None,
                })
            } else {
                Err(format!(
                    "herdr.{} is not available in demo/snapshot/check (no host request dispatcher); run the TUI with live hc",
                    req.op
                ))
            };
            watcher.deliver(req.id, result);
        }
        watcher.tick_after(std::time::Duration::from_millis(1));
    }
    ran
}

pub(crate) fn check(args: &Args) -> Result<(), String> {
    let mut snap = args.snapshot();
    let mut app = App::default();
    app.restore_layout_tabs(&args.cfg);
    // Same auto-prune as TUI startup (refs #754);
    // --check names it, persists nothing.
    let pruned = app.prune_dead_slots(&mut snap);
    if !pruned.is_empty() {
        app.restore_notices.push(format!(
            "pruned {} unavailable (main/ordinary; flagged/pin kept)",
            pruned.len()
        ));
    }
    app.sync_unavailable_slots(&mut snap);
    app.load_tab(&snap);
    app.apply_space_fold_cfg(&args.cfg, &snap);
    app.apply_stack_cfg(&args.cfg);
    refresh_output(&mut snap, app.selected);
    let mod_path = args.mod_path();
    let mut watcher = args.watcher(herdr_data(&snap, &app, &args), true)?;
    let check_hc_ran = drain_check_hc(&mut watcher, args, &snap);
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "herdr-rtui {VERSION} --check");
    out.push_str(&args.cfg.report_text());
    for notice in &app.restore_notices {
        let _ = writeln!(out, "{notice}");
    }
    // Project mods (refs #582): discovery from the
    // directory --check runs in, trust state named, no
    // project code runs here.
    if let Ok(cwd) = std::env::current_dir() {
        out.push_str(&args.cfg.project_mods_report(&cwd));
        // Per-space config (refs #787): discovered file,
        // safe keys set there, named warnings for ignored
        // keys — same honesty as the dashboard.
        let installed: Vec<String> =
            args.cfg.mods.iter().map(|m| m.name.clone()).collect();
        out.push_str(&crate::space_config::report_for_dir(
            &cwd, &installed,
        ));
    }
    let (hotkeys, notes) = args.cfg.resolve_mod_hotkeys(&watcher.hotkeys);
    out.push_str(&args.cfg.effective_key_table(&hotkeys, &notes));
    let _ = writeln!(out, "hc: {}", snap.source);
    if check_hc_ran > 0 {
        let _ = writeln!(
            out,
            "mod hc(args) in --check: {check_hc_ran} ran for real (upstream check semantics; herdr.checking() was true)"
        );
    }
    // #192: overlay declaration of the resolved mod + kept
    // windows are reported, never silently ignored.
    match args.explicit_overlay() {
        Some(entry) => {
            let _ = writeln!(
                out,
                "overlay: {} {} (explicit --mod opens as overlay over the default frame)",
                entry.name,
                entry.overlay.as_ref().map(|o| o.describe()).unwrap_or_default()
            );
        }
        None => {
            let _ = writeln!(out, "overlay: none declared by the resolved mod");
        }
    }
    for kept in &args.cfg.overlay_windows {
        let _ = writeln!(
            out,
            "overlay: kept window {} key={} at {},{} (reopens at TUI startup)",
            kept.mod_name, kept.key, kept.x, kept.y
        );
    }
    // --check reports auto-launch, it never launches.
    let _ = writeln!(out,
        "auto-launch: {} (TUI startup only; --check/--snapshot/--demo never launch)",
        if args.cfg.auto_launch_hc { "enabled" } else { "disabled" }
    );
    // #90: report the hc binary even when auto-launch is off
    // — "no shell / can't type" is usually exactly this.
    let hc_binary = hc::find_hc_binary(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref());
    match &hc_binary {
        Some(bin) => {
            let _ = writeln!(out, "hc binary: {}", bin.display());
        }
        None => {
            let _ = writeln!(
                out,
                "hc binary: not found (checked hc_path, $HC_BIN, core setting, PATH + usual install dirs, beside herdr-rtui, login-shell PATH) — download hc (herdr-core) from https://herdr.dev/, or set \"core\"/\"hc_path\" in settings.json / $HC_BIN; herdr-rtui --debug shows the trace"
            );
        }
    }
    let _ = writeln!(
        out,
        "shell: {}",
        if snap.live {
            "real terminal via hc — typing + Enter runs commands"
        } else {
            "none (demo data) — typing in the TUI only echoes, no command runs"
        }
    );
    let _ = writeln!(out, "hc socket candidates tried:");
    for d in &snap.diagnostic {
        let _ = writeln!(out, "  - {d}");
    }
    if !snap.live {
        let _ = writeln!(out, "next steps for a real terminal (not demo):");
        let mut step = 1;
        if args.demo {
            let _ = writeln!(
                out,
                "  {step}. You passed --demo; re-run without it: herdr-rtui --check"
            );
            step += 1;
        }
        if hc_binary.is_none() {
            // #90: running the TUI again cannot fix a missing
            // hc binary — say that first, not last.
            let _ = writeln!(
                out,
                "  {step}. Download hc (herdr-core): {}",
                hc::HC_DOWNLOAD_URL
            );
            let _ = writeln!(out, "     (release manifest: {})", hc::HC_MANIFEST_URL);
            let _ = writeln!(
                out,
                "     Put `hc` on PATH, beside herdr-rtui, or in ~/.local/bin,"
            );
            let _ = writeln!(
                out,
                "     or set \"hc_path\": \"/path/to/hc\" in settings.json"
            );
            let _ = writeln!(
                out,
                "     (or $HC_BIN, or --hc-path <path>). Without hc there"
            );
            let _ = writeln!(
                out,
                "     is no real shell: the TUI can only show demo data."
            );
            step += 1;
        }
        let _ = writeln!(out, "  {step}. Just run the TUI: herdr-rtui");
        if args.cfg.auto_launch_hc {
            let _ = writeln!(
                out,
                "     Auto-launch runs 'hc server start' once if no socket"
            );
            let _ = writeln!(
                out,
                "     answers, then creates the first shell asynchronously"
            );
            let _ = writeln!(out, "     (starting-shell pane; slow shell startup is OK).");
        } else {
            let _ = writeln!(
                out,
                "     Auto-launch is disabled (auto_launch_hc/--no-auto-launch);"
            );
            let _ = writeln!(out, "     remove that, or start hc yourself (next step).");
        }
        step += 1;
        let _ = writeln!(out, "  {step}. Check/start the core manually:");
        let _ = writeln!(out, "       hc server status");
        let _ = writeln!(out, "       hc server start");
        let _ = writeln!(out, "       hc run --bg --name shell sh");
        let _ = writeln!(out, "       hc ls");
        step += 1;
        let _ = writeln!(out, "  {step}. Socket elsewhere? Point rtui at it:");
        let _ = writeln!(
            out,
            "       HC_SOCKET=/path/to/herdr-core/default.sock herdr-rtui --check"
        );
        let _ = writeln!(
            out,
            "     (or --socket <path>, or --session <name> if the session differs)"
        );
        step += 1;
        let _ = writeln!(
            out,
            "  {step}. When --check says 'hc connected', run: herdr-rtui"
        );
        let _ = writeln!(
            out,
            "     Start in Pane; prefix+Tab/hjkl focus, prefix+Esc back, prefix+q quits."
        );
    }
    {
        let data = herdr_data(&snap, &app, &args);
        let _ = writeln!(
            out,
            "workdir: {} ({})",
            data.workdir.as_deref().unwrap_or("demo-workspace"),
            data.workdir_source
        );
    }
    let _ = writeln!(
        out,
        "events: {}",
        if snap.live {
            "events.subscribe held by the TUI (not in --check)"
        } else {
            "demo (no subscription; TUI subscribes when live)"
        }
    );
    // Hierarchy (refs #349): machines -> spaces -> panes,
    // same grouping the sidebar shows; local synthesized
    // when machine.list is empty, labelled as such.
    let nodes = machine_nodes(&snap);
    let spaces = spaces_of(&snap);
    let _ = writeln!(out, "machines ({}):", nodes.len());
    for node in &nodes {
        let _ = writeln!(
            out,
            "  {} — {} terminal(s){}{}",
            node.label,
            node.terminals,
            node.status
                .as_deref()
                .map(|st| format!(" [{st}]"))
                .unwrap_or_default(),
            if node.entry.is_none() {
                " (not in machine.list)"
            } else {
                ""
            }
        );
        for sp in spaces.iter().filter(|sp| sp.id.machine == node.id) {
            let _ = writeln!(
                out,
                "    {} — {} terminal(s){}",
                sp.name,
                sp.terminals,
                sp.status
                    .as_deref()
                    .map(|st| format!(" [{st}]"))
                    .unwrap_or_default()
            );
            for t in snap
                .terminals
                .iter()
                .filter(|t| terminal_space_id(&snap, t) == sp.id)
            {
                let _ = writeln!(
                    out,
                    "      {} — {} ({} output lines)",
                    t.label,
                    t.detail,
                    t.output.len()
                );
            }
        }
    }
    let _ = writeln!(out, "terminals ({}):", snap.terminals.len());
    {
        let layout = args.initial_layout();
        let _ = writeln!(
            out,
            "mod dock: {} (#195: no mod pane by default; --mod / settings \"mod\" / picker docks by place/size)",
            layout.dock_label()
        );
    }
    let _ = writeln!(out,
        "mod: {} ({} nodes, root={}, kind={:?}, timers={})",
        mod_path.display(),
        watcher.node.count(),
        watcher.node.kind,
        watcher.kind(),
        watcher.timer_count()
    );
    if watcher.timer_count() > 0 {
        let _ = writeln!(out, "mod timers: not waited on in --check (first render only)");
    }
    // Static universal verdict of the resolved mod
    // (refs #772): source scan only, reasons named.
    // The embedded default verdicts from its embedded
    // source text, labelled by the mod: line above.
    let verdict = match args.mod_source() {
        ModSource::File(path) => {
            crate::verdict::static_verdict_for_entry(&path)
        }
        ModSource::Embedded => {
            crate::verdict::static_verdict_for_source(EMBEDDED_EXAMPLE_MOD)
        }
    };
    for line in verdict.report_lines() {
        let _ = writeln!(out, "mod {line}");
    }
    let _ = writeln!(out,
        "{}",
        serde_json::to_string_pretty(&watcher.node).map_err(|e| e.to_string())?
    );
    // Config errors fail --check (#36): scripts/CI must be able
    // to detect a broken config from the exit code alone. The
    // TUI itself stays lenient (falls back, never crashes).
    // An explicitly named hc socket (--socket, config socket,
    // $HC_SOCKET) that does not answer also fails --check:
    // the caller asked for that real core, so demo data must
    // never pass as success (verify-real gate). Without an
    // #123: any non-live --check without --demo fails, so
    // demo data never passes as a real terminal.
    let errors = &args.cfg.report.errors;
    let explicit_missing = if args.demo || snap.live {
        None
    } else {
        args.cfg
            .socket
            .clone()
            .or_else(|| {
                std::env::var_os("HC_SOCKET")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            })
    };
    let not_live = !args.demo && !snap.live;
    if errors.is_empty() && explicit_missing.is_none() && !not_live {
        let _ = writeln!(out, "check: ok");
        print_text(&out);
        Ok(())
    } else {
        let mut reasons = Vec::new();
        if !errors.is_empty() {
            reasons.push(format!("{} config error(s)", errors.len()));
        }
        if not_live && explicit_missing.is_none() {
            reasons.push(
                "no live hc (demo data is not a pass; install/start hc, or pass --demo for preview)"
                    .to_string(),
            );
        }
        if let Some(sock) = &explicit_missing {
            reasons.push(format!(
                "explicit hc socket {} not answering (demo data is not a pass)",
                sock.display()
            ));
        }
        let _ = writeln!(out, "check: failed ({})", reasons.join("; "));
        print_text(&out);
        Err(format!("{}; see lines above", reasons.join("; ")))
    }
}

/// New-issue page the report points at (issue #38).
pub(crate) const ISSUES_NEW_URL: &str = "https://github.com/jshawnwang/herdr-rtui/issues/new";

/// Redact the home directory prefix to `~` so a pasted report
/// does not carry a username. Pure: home is passed in.
pub(crate) fn redact_home(text: &str, home: Option<&str>) -> String {
    match home.filter(|h| h.len() > 1) {
        Some(h) => text.replace(h, "~"),
        None => text.to_string(),
    }
}

/// RFC 3986 percent-encoding for query values (unreserved set
/// kept verbatim, everything else %XX over UTF-8 bytes).
pub(crate) fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Markdown diagnostics body for `--report-issue`. Deliberately
/// excludes terminal contents, environment variables and config
/// file contents/paths: version, OS/arch, hc state, socket
/// candidates, config summary, mod, counts only.
pub(crate) fn report_markdown(args: &Args, snap: &hc::Snapshot, home: Option<&str>) -> String {
    let cfg = &args.cfg;
    let hc_state = if snap.live {
        format!("connected — {}", redact_home(&snap.source, home))
    } else if args.demo {
        "demo (--demo passed; hc not probed for a real terminal)".to_string()
    } else {
        format!("demo — {}", redact_home(&snap.source, home))
    };
    let mut md = String::new();
    md.push_str("## What happened\n\n<!-- what you did, expected, and saw -->\n\n");
    md.push_str("## Diagnostics (`herdr-rtui --report-issue`)\n\n");
    md.push_str(&format!("- herdr-rtui: {VERSION}\n"));
    md.push_str(&format!(
        "- platform: {} / {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    md.push_str(&format!("- hc: {hc_state}\n"));
    md.push_str(&format!(
        "- auto-launch hc: {} (TUI startup only)\n",
        if cfg.auto_launch_hc { "enabled" } else { "disabled" }
    ));
    md.push_str("- socket candidates tried:\n");
    if snap.diagnostic.is_empty() {
        md.push_str("  - (none recorded)\n");
    }
    for d in &snap.diagnostic {
        md.push_str(&format!("  - {}\n", redact_home(d, home)));
    }
    md.push_str(&format!(
        "- config: theme {} border_style {} padding {} tab_bar {} status_bar {} sidebar {} sidebar_width {} main_split_legacy {}\n",
        cfg.palette.name,
        cfg.border_style.name(),
        cfg.padding,
        cfg.show_tab_bar,
        cfg.show_status_bar,
        cfg.sidebar_visible,
        cfg.sidebar_width,
        cfg.main_split
    ));
    md.push_str(&format!(
        "- config keys: {} applied, {} recognized, {} unknown, {} errors\n",
        cfg.report.applied.len(),
        cfg.report.recognized.len(),
        cfg.report.unknown.len(),
        cfg.report.errors.len()
    ));
    md.push_str(&format!(
        "- mod: {}\n",
        redact_home(&args.mod_path().display().to_string(), home)
    ));
    md.push_str(&format!(
        "- terminals: {} · machines: {}\n",
        snap.terminals.len(),
        snap.machines.len()
    ));
    md
}

/// Prefilled new-issue URL. Body is truncated so the URL stays
/// usable; the full markdown is printed above it for pasting.
pub(crate) fn report_issue_url(markdown: &str) -> String {
    const MAX_BODY_CHARS: usize = 4000;
    let body: String = if markdown.chars().count() > MAX_BODY_CHARS {
        let cut: String = markdown.chars().take(MAX_BODY_CHARS).collect();
        format!("{cut}\n\n<!-- truncated; paste the full --report-issue output -->\n")
    } else {
        markdown.to_string()
    };
    format!(
        "{ISSUES_NEW_URL}?title={}&body={}",
        url_encode(&format!("[bug] herdr-rtui {VERSION}: ")),
        url_encode(&body)
    )
}

/// `--report-issue`: plain probe (never launches hc, like
/// --check), print markdown + prefilled URL, exit 0. Output
/// goes through print_text so `| head` cannot panic.
pub(crate) fn report_issue(args: &Args) -> Result<(), String> {
    let snap = args.snapshot();
    let home = std::env::var("HOME").ok();
    let markdown = report_markdown(args, &snap, home.as_deref());
    let mut out = String::new();
    out.push_str("Paste this into a new issue (review it first — ");
    out.push_str("no terminal contents, env vars or secrets included):\n\n");
    out.push_str(&markdown);
    out.push_str(&format!(
        "\nPrefilled issue URL (open in a browser):\n{}\n",
        report_issue_url(&markdown)
    ));
    out.push_str(&format!("New issue page: {ISSUES_NEW_URL}\n"));
    print_text(&out);
    Ok(())
}

/// Render one frame to a plain-text snapshot (no TTY needed).
/// Used by CI (GitHub Actions + asciinema) to prove the TUI draws,
/// and to attach a readable snapshot artifact to the workflow run.
pub(crate) fn snapshot(args: &Args) -> Result<(), String> {
    let mut snap = args.snapshot();
    let mut app = App::default();
    app.restore_layout_tabs(&args.cfg);
    app.prune_dead_slots(&mut snap);
    app.sync_unavailable_slots(&mut snap);
    app.load_tab(&snap);
    app.apply_space_fold_cfg(&args.cfg, &snap);
    app.apply_stack_cfg(&args.cfg);
    app.debug.open = args.cfg.debug_overlay;
    app.seed_pinned(&args.cfg, args.mod_path.is_some());
    let layout = args.initial_layout();
    app.start_focus_pref(args.cfg.sidebar_visible, snap.terminals.len(), args.cfg.start_focus, args.cfg.start_locked, layout.mod_shown(), args.cfg.start_mode, snap.terminals.get(app.selected).map(|t| t.address.clone()));
    refresh_output(&mut snap, app.selected);
    // #192: an explicit overlay mod snapshots floating over
    // the default frame (#195: no mod strip); the dock layout
    // stays Hidden for it (initial_layout overlay-wins).
    let explicit_overlay = args.explicit_overlay();
    let data = herdr_data(&snap, &app, &args);
    let mut watcher = if explicit_overlay.is_some() {
        args.default_watcher(data.clone(), false)?
    } else {
        args.watcher(data.clone(), false)?
    };
    let mut overlays = overlay::OverlayStack::default();
    if let Some(entry) = &explicit_overlay {
        overlays.open_entry(
            entry,
            config::OverlaySpec::default(),
            serde_json::json!({}),
            &data,
            &args.cfg,
        )?;
    }
    // Badge (refs #355): drain queued setBadge effects so
    // the snapshot frame shows the mod's status-bar icon.
    // Other effects are dropped, never executed here
    // (snapshot copies/opens/notifies nothing).
    {
        let mut badge_effects: Vec<(
            Option<String>,
            ratatui_shell::HostEffect,
        )> = watcher
            .take_effects()
            .into_iter()
            .map(|e| (None, e))
            .collect();
        badge_effects.extend(
            overlays
                .take_effects()
                .into_iter()
                .map(|(id, e)| (Some(id), e)),
        );
        for (source, effect) in badge_effects {
            if let ratatui_shell::HostEffect::SetBadge(text) = effect {

                        let (owner, mod_name, hotkeys) = match &source {
                            Some(id) => (
                                BadgeOwner::Overlay(id.clone()),
                                overlays
                                    .overlays
                                    .iter()
                                    .find(|o| &o.id == id)
                                    .map(|o| o.name.clone())
                                    .unwrap_or_else(|| "mod".into()),
                                overlays
                                    .watcher_mut(id)
                                    .map(|w| w.hotkeys.clone())
                                    .unwrap_or_default(),
                            ),
                            None => (
                                BadgeOwner::Dock,
                                layout.mod_name.clone().unwrap_or_else(
                                    || mod_short_name(&watcher.path),
                                ),
                                watcher.hotkeys.clone(),
                            ),
                        };
                apply_set_badge(
                    &mut app,
                    &args.cfg,
                            owner,
                            mod_name, hotkeys.first().map(|(key, _)|
                                pretty_mod_hotkey(key, &args.cfg)),
                    text.as_deref(),);
            }
        }
    }
    // COLUMNS/LINES override the 100x30 snapshot frame (#195:
    // docked wide mods need a wider frame to prove markers).
    let env_dim = |name: &str, default: u16, lo: u16, hi: u16| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .map(|v| v.clamp(lo, hi))
            .unwrap_or(default)
    };
    let backend = ratatui::backend::TestBackend::new(
        env_dim("COLUMNS", 100, 40, 300),
        env_dim("LINES", 30, 10, 100),
    );
    let mut terminal = Terminal::new(backend).map_err(|e| e.to_string())?;
    // Deterministic snapshot (#450): resting motion frame.
    set_motion_phase(0);
    watcher.refresh_asset_states();
    let mut hitboxes = Vec::new();
    terminal
        .draw(|f| { let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, events_label(&snap, None), &args.cfg, None, &layout, &mut overlays, None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX); })
        .map_err(|e| e.to_string())?;
    let buffer = terminal.backend().buffer().clone();
    let mut out = String::new();
    for y in 0..buffer.area.height {
        let mut line = String::new();
        for x in 0..buffer.area.width {
            line.push_str(buffer[(x, y)].symbol());
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    print_text(&out);
    Ok(())
}

/// `setup pi` for other agents (refs #846 slice 3):
/// check/init/plan/apply/token/verify against the local
/// private routing config. Secrets never in argv/logs:
/// token mode reads a masked prompt (stdin line when not a
/// TTY is refused by caller guidance) into a 0600 file.
pub(crate) fn setup_pi_cmd(mode: &str) -> Result<(), String> {
    let cfg_path = llm_config_path();
    let template = "# Local private routing config (generic placeholders).\n\
[models]\nfast = \"custom/fast-model\"\nbrain = \"custom/brain-model\"\n\
expert = \"custom/expert-model\"\nvision = \"custom/vision-model\"\n\n\
[providers.custom]\nkind = \"openai\"\nbase_url = \"https://example.invalid/v1\"\n\
# Choose ONE: api_key_env = \"CUSTOM_API_KEY\"  OR  token_file = \"~/.config/herdr-cm/token\"\n\
token_file = \"~/.config/herdr-cm/token\"\nmax_classification = \"internal\"\n\n\
[budgets]\nmax_llm_calls_per_job = 50\n";
    match mode {
        "check" => {
            let exists = cfg_path.exists();
            let text = std::fs::read_to_string(&cfg_path).unwrap_or_default();
            let missing: Vec<&str> = ["models", "brain", "providers"]
                .into_iter()
                .filter(|k| !text.contains(k))
                .collect();
            let token_present = cfg_path.parent().map(|d| d.join("token").exists()).unwrap_or(false);
            let token_present = cfg_path.parent().map(|d| d.join("token").exists()).unwrap_or(false);
            print_text(&serde_json::json!({
                "config": cfg_path.display().to_string(),
                "exists": exists,
                "missing": missing,
                "token": if token_present { "present" } else { "absent" },
                "next": if exists && missing.is_empty() { "verify" } else { "init" },
            }).to_string());
            Ok(())
        }
        "init" | "plan" => {
            print_text(&format!("--- {} (plan, no write) ---\n{template}", cfg_path.display()));
            Ok(())
        }
        "apply" => {
            if cfg_path.exists() {
                let existing = std::fs::read_to_string(&cfg_path).unwrap_or_default();
                if !existing.contains("example.invalid") {
                    return Err("setup pi apply: existing config with real values refused (idempotent no-op; edit manually or remove first)".into());
                }
                print_text("setup pi: template already applied (no-op)");
                return Ok(());
            }
            if let Some(parent) = cfg_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("setup pi apply: {e}"))?;
            }
            if cfg_path.exists() {
                let backup = cfg_path.with_extension("toml.bak");
                std::fs::copy(&cfg_path, &backup).map_err(|e| format!("setup pi apply backup: {e}"))?;
                print_text(&format!("setup pi: backup {}", backup.display()));
            }
            std::fs::write(&cfg_path, template).map_err(|e| format!("setup pi apply: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&cfg_path, std::fs::Permissions::from_mode(0o600));
            }
            print_text("setup pi: applied template (placeholders; HANDOVER: human fills endpoint/token, then verify)");
            Ok(())
        }
        "token" => {
            // Real echo-off on Unix via termios; restore on
            // every path. Non-Unix: refuse rather than echo.
            #[cfg(not(unix))]
            {
                return Err("setup pi token: masked prompt UNVERIFIED on this platform; refusing to echo secret — use api_key_env instead".into());
            }
            #[cfg(unix)]
            {
                let line = {
                    use std::os::unix::io::AsRawFd;
                    let fd = std::io::stdin().as_raw_fd();
                    unsafe {
                        let mut orig: libc::termios = std::mem::zeroed();
                        if libc::tcgetattr(fd, &mut orig) != 0 {
                            return Err("setup pi token: stdin is not a TTY; refusing piped secret".into());
                        }
                        let mut noecho = orig;
                        noecho.c_lflag &= !libc::ECHO;
                        libc::tcsetattr(fd, libc::TCSANOW, &noecho);
                        eprint!("Paste token (echo off): ");
                        let mut buf = String::new();
                        let r = std::io::stdin().read_line(&mut buf);
                        libc::tcsetattr(fd, libc::TCSANOW, &orig);
                        eprintln!();
                        r.map_err(|e| format!("setup pi token: {e}"))?;
                        buf
                    }
                };
                let token = line.trim();
                if token.is_empty() {
                    return Err("setup pi token: empty token refused".into());
                }
                let dir = cfg_path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                std::fs::create_dir_all(&dir).map_err(|e| format!("setup pi token: {e}"))?;
                let path = dir.join("token");
                {
                    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
                    let mut f = std::fs::OpenOptions::new()
                        .write(true).create(true).truncate(true).mode(0o600)
                        .open(&path).map_err(|e| format!("setup pi token: {e}"))?;
                    use std::io::Write as _;
                    f.write_all(token.as_bytes()).map_err(|e| format!("setup pi token: {e}"))?;
                }
                print_text("setup pi: token present (0600 file, value not shown)");
                Ok(())
            }
        }
        "verify" => {
            let started = std::time::Instant::now();
            let params = serde_json::json!({"params": {
                "role": "brain", "prompt": "Reply with: ok",
            }}).to_string();
            match ratatui_shell::llm::execute(&params, &ratatui_shell::llm::LlmContext {
                config_path: cfg_path, live: true,
            }) {
                Ok(v) => {
                    print_text(&serde_json::json!({
                        "ok": true,
                        "role": v.get("role"),
                        "provider": v.get("provider"),
                        "model": v.get("model"),
                        "fallbackFrom": v.get("fallbackFrom"),
                        "latencyMs": started.elapsed().as_millis() as u64,
                        "endpoint": "redacted",
                    }).to_string());
                    Ok(())
                }
                Err(e) => Err(format!("setup pi verify: {e}")),
            }
        }
        other => Err(format!("setup pi: unknown mode {other:?} (check|init|plan|apply|token|verify)")),
    }
}
