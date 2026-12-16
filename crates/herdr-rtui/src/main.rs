//! herdr-rtui: a Ratatui client for herdr-core, for machines where
//! herdr-app (GPUI/wgpu) is too slow on headless / no-GPU machines.
//!
//! Keys (#163): Focus (Pane/Sidebar/Mod/Overlay) +
//! prefix_pending + locked. Start in Pane; Pane Tab/Esc
//! belong to the program, plain Tab cycles in Sidebar/Mod
//! only, prefix+Tab/hjkl/Esc/Enter move focus, Ctrl+g
//! toggles locked, prefix+q quits. Up/Down or j/k select
//! a terminal in Sidebar, Enter focuses Pane, r refresh.
//! Mouse click focuses the clicked pane (sidebar click selects).
//! While focused, typing edits a line buffer and Enter submits it
//! with `terminal.send` (paste + Enter — hc has no raw-keystroke
//! plain-mode RPC; see hc.rs). Mouse: click mod buttons
//! ("refresh" / "quit" actions); left-drag selects text over
//! the rendered frame and copies it on release via OSC 52
//! (Ctrl+C / y re-copy a selection, Esc clears it). Dragging a
//! pane separator resizes instead (sidebar width / mod dock,
//! persisted to settings.json; [ ] and { } are the keyboard
//! fallback). Mod file
//! hot-reloads; mods read
//! the current snapshot via the `herdr` global / "herdr" module.
//! Async mods (render-function export + setTimeout/setInterval)
//! are ticked every loop iteration; the event-poll timeout
//! shrinks to the next timer deadline so they fire on time
//! without blocking input. Live updates: when hc answers, a
//! Auto-launch (issue #33): on TUI startup, if no hc socket
//! answers, rtui runs `hc run --bg --name shell $SHELL` once
//! (config `auto_launch_hc`, default on; `--no-auto-launch`
//! disables) and retries the socket. `--demo`, `--check`, and
//! `--snapshot` never launch; `--debug` traces discovery and
//! reproduces auto-launch with captured output, no TTY;
//! refresh/reconnect never
//! re-launches. Background thread holds `events.subscribe` on a dedicated
//! plain-mode connection (see hc.rs) and relevant fact changes
//! refresh the snapshot + mods automatically, with reconnect
//! backoff; demo mode has no subscription and says so.

mod attach;
mod config;
mod hc;
mod overlay;

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::layout::Margin;
use ratatui::widgets::{Block, Borders, Clear, List, Paragraph};
use ratatui::{Frame, Terminal};
use ratatui_shell::{HelpSection, HerdrData, HerdrEntry, Hitbox, ModWatcher, PaneStyle};
use std::io::{Stdout, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Build version: dev musl builds stamp
/// `<next-patch>-pr<PR>-<MMDDHHMM>` (e.g. last release
/// 0.2.9 -> 0.2.10-pr111-12122229, issue #94) via
/// HERDR_RTUI_BUILD_VERSION; normal builds report the
/// workspace (last released) version.
const BASE_VERSION: &str = env!("CARGO_PKG_VERSION");
const VERSION: &str = match option_env!("HERDR_RTUI_BUILD_VERSION") {
    Some(v) => v,
    None => BASE_VERSION,
};

/// Agent skill text, embedded so `--skill` works from a release
/// tarball with no repo checkout. Source of truth is the file.
const SKILL: &str = include_str!("../../../skills/herdr-rtui/SKILL.md");

/// Embedded example mod (issue #62): last-resort default when no
/// `mods/example/` is found next to the binary (never cwd, #120)
/// (npm/archive layout), one level up, or in a config home — a
/// bare binary copied somewhere alone still starts. QuickJS
/// builds embed the shipped example mod itself; compiler-free
/// builds embed its JSON-tree equivalent (imports need QuickJS).
#[cfg(feature = "quickjs")]
const EMBEDDED_EXAMPLE_MOD: &str = include_str!("../../../mods/herdr/mod.js");
#[cfg(not(feature = "quickjs"))]
const EMBEDDED_EXAMPLE_MOD: &str = r#"export default {
  "type": "v_flex",
  "gap": 1,
  "children": [
    { "type": "text", "text": "herdr — default dashboard (embedded)" },
    { "type": "paragraph", "text": "No mods/herdr/ found next to the binary or in a config home; showing the embedded default. prefix+Tab focus, Enter terminal, prefix+Esc back, prefix+m mods." },
    { "type": "paragraph", "text": "The terminal pane is where you type: click a terminal (left) or that pane, type, Enter sends." }
  ]
};"#;

fn usage() -> &'static str {
    r#"herdr-rtui — Ratatui client for herdr-core (hc)
Character cells only: no GPU, works over SSH. Connects to an
hc socket; if none answers at TUI startup it auto-launches hc
once (hc run --bg --name shell $SHELL) and retries. If no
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
  herdr-rtui --install-mod <path|name> [--force] [--dry-run]
                                    install a mod, exit
  herdr-rtui --list-mods            list bundled + installed mods, exit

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
  --session <name>  hc session name (else $HC_SESSION, else default)
  --socket <path>   hc socket path (else $HC_SOCKET, else search)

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
  --check           no TTY: config report (applied/recognized/
                    unknown keys, bindings, mods), hc connected
                    vs demo + reason, terminals/machines, mod
                    tree; exit 0 ok, 1 error
  --snapshot        no TTY: render one 100x30 frame as plain text
  --report-issue    print markdown diagnostics + a prefilled
                    GitHub issue URL and exit (no terminal
                    contents/secrets; in-app guide:
                    --mod mods/report-issue/mod.js)
  --changelog       print the embedded changelog and exit
                    (in-app viewer: --mod mods/changelog/mod.js)
  --skill           print the agent skill text and exit
  -h, --help        this help
  -V, --version     version

KEYS: (#163) start in Pane; Pane Tab/Esc belong to the
program, plain Tab cycles in Sidebar/Mod only, prefix+Tab/
hjkl/Esc/Enter move focus, Ctrl+g locked toggle, j/k select
in Sidebar, typing + Enter submits a line, prefix+q quits;
plain q does not. Prefix (default Ctrl+B, must be a
ctrl/alt/cmd chord) is configurable; essential prefix
keys always work (hotkeys/remap cannot trap you);
keys.json scopes global/terminal/mod:/layout:/prefix are
real, unknown sections ignored+reported; hr ships no
chord defaults. --check prints the effective key table.
Mouse click focuses a pane / selects a terminal / clicks mod
buttons; coloured chrome symbols are clickable (tab + / ×,
pane-header stack, | split beside, - split below, maximize, × close,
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
None or re-selecting it closes it. Mod hot-reloads on save.

EXAMPLES:
  herdr-rtui --demo
  herdr-rtui --check
  herdr-rtui --debug                       # why is hc not found/live?
  herdr-rtui --snapshot --demo
  herdr-rtui --mod mods/braille-clock/mod.js
  herdr-rtui --mod mods/legacy-hotkeys/mod.js   # ctrl+b prefix keys
  herdr-rtui --changelog                        # what's new, embedded
  herdr-rtui --report-issue                     # bug-report diagnostics + URL
  herdr-rtui --mod mods/changelog/mod.js        # changelog viewer mod
  herdr-rtui --mod mods/files-diff/mod.js       # files + git diff of workdir
  herdr-rtui --install-mod ./my-mod            # install, then --mod my-mod
  herdr-rtui --list-mods                       # what is installed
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
fn print_text(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    if !text.ends_with('\n') {
        let _ = out.write_all(b"\n");
    }
}

#[derive(Default)]
struct Args {
    mod_path: Option<PathBuf>,
    demo: bool,
    check: bool,
    debug: bool,
    snapshot: bool,
    report_issue: bool,
    install_mod: Option<PathBuf>,
    list_mods: bool,
    force: bool,
    dry_run: bool,
    overrides: config::Overrides,
    /// Resolved after config load.
    cfg: config::Config,
}

/// Where the mod to render comes from (issue #62).
enum ModSource {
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
    fn initial_layout(&self) -> LayoutState {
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
    fn watcher(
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
    fn explicit_overlay(&self) -> Option<config::ModInfo> {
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
            overlay: Some(overlay),
            manifest_error: None,
        })
    }

    /// The default underlying mod (herdr dashboard, else example,
    /// else embedded) — what runs underneath an explicit
    /// overlay mod (#192).
    fn default_watcher(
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
        hc::snapshot_with(
            self.demo,
            self.cfg.socket.as_deref(),
            self.cfg.session.as_deref(),
        )
    }
    /// TUI snapshot: auto-launches hc once per process when no
    /// socket answers (issue #33). `attempted` is owned by
    /// run_tui so refresh/reconnect cannot spawn repeatedly.
    fn snapshot_auto(&self, attempted: &mut bool) -> hc::Snapshot {
        hc::snapshot_with_auto_launch(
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
        )
    }
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut a = Args {
        mod_path: None,
        demo: false,
        check: false,
        debug: false,
        snapshot: false,
        report_issue: false,
        install_mod: None,
        list_mods: false,
        force: false,
        dry_run: false,
        overrides: config::Overrides::default(),
        cfg: config::Config::default(),
    };
    let mut it = std::env::args().skip(1);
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
            "--report-issue" => a.report_issue = true,
            "--install-mod" => {
                a.install_mod = Some(PathBuf::from(
                    it.next().ok_or("--install-mod needs a path or mod name")?,
                ));
            }
            "--list-mods" => a.list_mods = true,
            "--force" => a.force = true,
            "--dry-run" => a.dry_run = true,
            "--demo" => a.demo = true,
            "--mod" => {
                a.mod_path = Some(PathBuf::from(it.next().ok_or("--mod needs a path")?));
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
    Ok(Some(a))
}

fn herdr_data(snap: &hc::Snapshot, app: &App, args: &Args) -> HerdrData {
    let cfg = &args.cfg;
    // Mod-facing terminals carry the resolved machine id
    // (`local` included) + space name, so mod `spaces()`
    // groups machine+space exactly like the sidebar
    // (refs #349).
    let terminals: Vec<HerdrEntry> = snap
        .terminals
        .iter()
        .map(|e| {
            let mut entry = HerdrEntry::new(e.label.clone(), e.detail.clone());
            entry.address = e.address.clone();
            entry.output = e.output.clone();
            entry.cwd = e.cwd.clone();
            entry.status = e.status.clone();
            entry.machine = Some(terminal_machine_id(snap, e));
            entry.space = Some(terminal_space(e));
            entry
        })
        .collect();
    // Mod-facing machines are the hierarchy nodes (local
    // synthesized when hc lists none), not the raw
    // `machine.list` — mods see what the sidebar shows.
    let machines: Vec<HerdrEntry> = machine_nodes(snap)
        .iter()
        .map(|node| {
            let detail = match node.state {
                MachineState::Connected => "connected",
                MachineState::Unreachable => "unreachable",
                MachineState::Local => "local",
                MachineState::Unknown => "unknown",
            };
            let mut entry = HerdrEntry::new(node.label.clone(), detail);
            entry.address = if node.local {
                String::new()
            } else {
                node.id.clone()
            };
            entry.machine = Some(node.id.clone());
            entry
        })
        .collect();
    // File/git bindings follow the selected terminal's working
    // directory when its hc record carries one; otherwise the
    // process cwd, labelled honestly. Demo uses a fixture.
    let (workdir, workdir_source) = if !snap.live {
        (None, "demo fixture".to_string())
    } else {
        match snap
            .terminals
            .get(app.selected)
            .and_then(|t| t.cwd.clone())
            .filter(|c| std::path::Path::new(c).is_dir())
        {
            Some(cwd) => (Some(cwd), "selected terminal cwd".to_string()),
            None => (
                std::env::current_dir()
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned()),
                "process cwd (terminal record has no cwd)".to_string(),
            ),
        }
    };
    HerdrData {
        source: snap.source.clone(),
        live: snap.live,
        terminals,
        machines,
        selected: app.selected_address(snap),
        selected_machine: app.selected_machine_key(snap),
        active_space: app.active_space.as_ref().map(|id| id.key()),
        focused: app.focused(),
        workdir,
        workdir_source,
        report_markdown: {
            let home = std::env::var("HOME").ok();
            report_markdown(args, snap, home.as_deref())
        },
        report_url: {
            let home = std::env::var("HOME").ok();
            report_issue_url(&report_markdown(args, snap, home.as_deref()))
        },
        config_roots: [
            cfg.rtui_home.clone(),
            // herdr-cm config dir: panel readTextFile of the
            // host-resolved config.toml must pass the guard.
            llm_config_path()
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_default(),
        ]
        .into_iter()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
        .collect(),
        herdr_cm_config: llm_config_path()
            .to_string_lossy()
            .into_owned(),
        home: config::user_home().to_string_lossy().into_owned(),
        checking: args.check,
        demo: args.demo,
        // #152: configured prefix + host help sections, so mods
        // (example-help) render the same truth as the overlay
        // instead of hard-coding Ctrl+B / a key list. Bindings
        // here are keys.json's; the overlay additionally chains
        // the loaded mod's own hotkeys at open time.
        prefix: prefix_spec(&cfg.prefix),
        prefix_label: prefix_label(&cfg.prefix),
        help_sections: help_sections(cfg, &std::collections::BTreeMap::new()),
        props: serde_json::Value::Null,
    }
}

/// Sidebar selection + PTY-pane focus/input state. Pure transitions
/// (no TTY, no socket) so they are unit-testable; the TUI loop
/// performs the actual hc calls the transitions ask for.
/// Focus (#163, upstream naming): which region owns plain
/// keys. Pane = program owns Tab/Esc/Ctrl+C; Sidebar/Mod =
/// hr/mod plain keys (plain Tab cycles there only); Overlay
/// (help) is app.help, drawn over every focus. Two flags
/// complete dispatch: prefix_pending and locked (on App).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FocusPane {
    #[default]
    Sidebar,
    Mod,
    Pane,
}

impl FocusPane {
    fn label(self) -> &'static str {
        match self {
            FocusPane::Sidebar => "Sidebar",
            FocusPane::Mod => "Mod",
            FocusPane::Pane => "Pane",
        }
    }
}

/// Spatial focus direction (#163 prefix+h/j/k/l).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusDir { Left, Down, Up, Right }

/// Split direction (#78 prefix+v / -).
/// Vertical = side by side (a row), Horizontal = stacked
/// (a column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SplitDir {
    Vertical,
    Horizontal,
}

/// Split tree for one tab (#293), mirroring herdr-app
/// `src/layout.rs` (ref 3b155aa): a leaf is a terminal
/// address; Row/Column children carry weight shares of
/// their parent. `split(target, dir, new)` reuses a
/// same-axis parent (insert after target, new pane takes
/// half the target's share) and wraps the target in a new
/// container otherwise; `remove` returns the share to the
/// previous neighbor (else next) and collapses a
/// single-child container. No pane-count limit. Adapted
/// to cells: weights become rects in `rects`; the per-tab
/// root may collapse to a leaf (upstream keeps stack/root
/// identity; rtui has no Stack node). `App.split` is
/// `None` for a single pane, `Some(tree)` for 2+ panes.
/// The target-addressed `split` is the click-ready API a
/// later mouse-chrome slice uses for per-pane split
/// buttons on ANY pane, not only the focused one.
#[derive(Debug, Clone, PartialEq)]
enum PaneTree {
    Leaf(String),
    Row(Vec<(f32, PaneTree)>),
    Column(Vec<(f32, PaneTree)>),
}

impl PaneTree {
    fn leaf(address: &str) -> Self {
        PaneTree::Leaf(address.to_string())
    }
    /// Two-pane tree: target first, new pane beside/below.
    fn pair(target: &str, dir: SplitDir, new: &str) -> Self {
        let children = vec![
            (0.5, PaneTree::leaf(target)),
            (0.5, PaneTree::leaf(new)),
        ];
        match dir {
            SplitDir::Vertical => PaneTree::Row(children),
            SplitDir::Horizontal => PaneTree::Column(children),
        }
    }
    fn terminals(&self) -> Vec<String> {
        match self {
            PaneTree::Leaf(a) => vec![a.clone()],
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().flat_map(|(_, c)| c.terminals()).collect()
            }
        }
    }
    fn pane_count(&self) -> usize {
        match self {
            PaneTree::Leaf(_) => 1,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().map(|(_, c)| c.pane_count()).sum()
            }
        }
    }
    fn contains(&self, address: &str) -> bool {
        match self {
            PaneTree::Leaf(a) => a == address,
            PaneTree::Row(children) | PaneTree::Column(children) => {
                children.iter().any(|(_, c)| c.contains(address))
            }
        }
    }
    /// Split `target` beside/below with `new` (upstream
    /// semantics, see type docs). False when target is not
    /// in this tree or `new` already is — never evicts.
    fn split(&mut self, target: &str, dir: SplitDir, new: &str) -> bool {
        if target == new || self.contains(new) || !self.contains(target) {
            return false;
        }
        let same_axis = matches!(
            (&*self, dir),
            (PaneTree::Row(_), SplitDir::Vertical)
                | (PaneTree::Column(_), SplitDir::Horizontal)
        );
        match self {
            PaneTree::Leaf(_) => {
                *self = PaneTree::pair(target, dir, new);
                true
            }
            PaneTree::Row(children) | PaneTree::Column(children) => {
                if let Some(pos) = children.iter().position(
                    |(_, c)| matches!(c, PaneTree::Leaf(a) if a == target),
                ) {
                    if same_axis {
                        // Reuse this parent: new pane takes
                        // half of the target's share.
                        let half = children[pos].0 / 2.0;
                        children[pos].0 = half;
                        children.insert(pos + 1, (half, PaneTree::leaf(new)));
                    } else {
                        // Wrap the target in a container
                        // along the new axis, share kept.
                        let (_, old) = children[pos].clone();
                        children[pos].1 = match dir {
                            SplitDir::Vertical => PaneTree::Row(vec![
                                (0.5, old),
                                (0.5, PaneTree::leaf(new)),
                            ]),
                            SplitDir::Horizontal => PaneTree::Column(vec![
                                (0.5, old),
                                (0.5, PaneTree::leaf(new)),
                            ]),
                        };
                    }
                    return true;
                }
                children
                    .iter_mut()
                    .any(|(_, c)| c.contains(target) && c.split(target, dir, new))
            }
        }
    }
    /// Remove `target`; returns the neighbor address focus
    /// should land on (the sibling that received the share:
    /// previous, else next; closest leaf of that sibling).
    /// A container left with one child collapses to it.
    /// None when target is absent or is the only pane.
    fn remove(&mut self, target: &str) -> Option<String> {
        let mut collapse = false;
        let focus = {
            let children = match self {
                PaneTree::Leaf(_) => return None,
                PaneTree::Row(children) | PaneTree::Column(children) => children,
            };
            if let Some(pos) = children
                .iter()
                .position(|(_, c)| matches!(c, PaneTree::Leaf(a) if a == target))
            {
                if children.len() < 2 {
                    return None;
                }
                let (share, _) = children.remove(pos);
                let neighbor = if pos > 0 { pos - 1 } else { 0 };
                children[neighbor].0 += share;
                let terms = children[neighbor].1.terminals();
                collapse = children.len() == 1;
                if pos > 0 {
                    terms.last().cloned()
                } else {
                    terms.first().cloned()
                }
            } else {
                let mut found = None;
                for (_, child) in children.iter_mut() {
                    if child.contains(target) {
                        found = child.remove(target);
                        break;
                    }
                }
                found
            }
        };
        if collapse {
            if let PaneTree::Row(children) | PaneTree::Column(children) = self {
                if children.len() == 1 {
                    let (_, only) = children.remove(0);
                    *self = only;
                }
            }
        }
        focus
    }
    /// Cell rects per leaf, in `terminals()` order.
    /// Sibling panes share the border line when bordered.
    fn rects(
        &self,
        area: ratatui::layout::Rect,
        bordered: bool,
    ) -> Vec<(String, ratatui::layout::Rect)> {
        match self {
            PaneTree::Leaf(a) => vec![(a.clone(), area)],
            PaneTree::Row(children) => {
                let widths = allocate(
                    area.width,
                    &children.iter().map(|(w, _)| *w).collect::<Vec<_>>(),
                    bordered,
                );
                let overlap = if bordered { 1 } else { 0 };
                let mut x = area.x;
                let mut out = Vec::new();
                for ((_, child), w) in children.iter().zip(widths) {
                    let rect = ratatui::layout::Rect { x, width: w, ..area };
                    out.extend(child.rects(rect, bordered));
                    x = x.saturating_add(w.saturating_sub(overlap));
                }
                out
            }
            PaneTree::Column(children) => {
                let heights = allocate(
                    area.height,
                    &children.iter().map(|(w, _)| *w).collect::<Vec<_>>(),
                    bordered,
                );
                let overlap = if bordered { 1 } else { 0 };
                let mut y = area.y;
                let mut out = Vec::new();
                for ((_, child), h) in children.iter().zip(heights) {
                    let rect = ratatui::layout::Rect { y, height: h, ..area };
                    out.extend(child.rects(rect, bordered));
                    y = y.saturating_add(h.saturating_sub(overlap));
                }
                out
            }
        }
    }
}

/// Split `span` cells among weighted siblings sharing a
/// border line (bordered): pane sizes sum to
/// `span + (n-1)`, proportional to weights, each at least
/// 3 when the span can afford it, exact total always.
fn allocate(span: u16, weights: &[f32], bordered: bool) -> Vec<u16> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let total = span as i32 + if bordered { n as i32 - 1 } else { 0 };
    let min = if total >= 3 * n as i32 { 3 } else { 1 };
    let wsum: f32 = weights.iter().sum::<f32>().max(f32::EPSILON);
    let mut sizes: Vec<i32> = weights
        .iter()
        .map(|w| ((total as f32 * w / wsum).floor() as i32).max(min))
        .collect();
    // Fix rounding drift on the largest panes first.
    loop {
        let diff = total - sizes.iter().sum::<i32>();
        if diff == 0 {
            break;
        }
        let step = diff.signum();
        // Largest pane absorbs drift; ties go to the
        // earliest pane (first pane gets the odd cell).
        let idx = (0..n)
            .filter(|&i| step > 0 || sizes[i] > min)
            .fold(None, |best: Option<usize>, i| match best {
                Some(b) if sizes[b] >= sizes[i] => Some(b),
                _ => Some(i),
            });
        match idx {
            Some(i) => sizes[i] += step,
            None => break,
        }
    }
    sizes.iter().map(|&v| v.max(0) as u16).collect()
}

/// One switchable tab (#97): its own selected terminal,
/// input line, split and focus. The terminal itself lives
/// in hc (or demo list); closing a tab never kills it.
#[derive(Debug, Clone)]
struct TabState {
    name: String,
    selected_address: Option<String>,
    /// Per-terminal input drafts for this tab (#104): terminal address
    /// -> (draft, cursor). Stashed when selection moves to another
    /// terminal so a draft can never be submitted to the wrong one.
    input_drafts: std::collections::BTreeMap<String, (String, usize)>,
    /// Terminal address that owns the live `input` buffer (#104).
    input_owner: Option<String>,
    input: String,
    input_cursor: usize,
    split: Option<PaneTree>,
    /// Stack view on for this tab (refs #351): view state
    /// only, session-only, follows the tab's split tree.
    stack: bool,
    focus_pane: FocusPane,
    /// Pinned-tab identity (slice 2, tab = pin):
    /// Some = this tab IS the pin for that pane. Closing
    /// the tab unpins; the terminal keeps running.
    pin: Option<config::PinnedTab>,
}

impl TabState {
    fn new(name: &str) -> Self {
        TabState {
            name: name.to_string(),
            selected_address: None,
            input_drafts: Default::default(),
            input_owner: None,
            input: String::new(),
            input_cursor: 0,
            split: None,
            stack: false,
            focus_pane: FocusPane::Sidebar,
            pin: None,
        }
    }
    /// A pinned tab for `pin` (slice 2): full label
    /// `machine·name` while focused, short initials
    /// while not (refs #402); selected = the pane.
    fn pinned(pin: config::PinnedTab) -> Self {
        let mut tab = TabState::new(&pin_label(&pin));
        tab.selected_address = Some(pin.address.clone());
        tab.pin = Some(pin);
        tab
    }
}

/// Pinned tabs are always on (slice 2, tab = pin):
/// restore, pin key/menu, identity tab labels. No config
/// gate — an empty `pinned_tabs` is the off state, and
/// unpinning every pin returns to the plain tab bar.

/// `machine·name` — the focused pinned tab label. No
/// flag glyph (refs #402): the tab's own location +
/// identity fill already say pin; space is expensive.
fn pin_label(pin: &config::PinnedTab) -> String {
    format!("{}\u{b7}{}", pin.machine, pin.name)
}

/// Folded tab initials: host 1 + pane 1 (`lc`),
/// no spaces, no close x (refs #409 variant 2).
/// The tab number is prepended by `tab_labels_snap`
/// (`1lc`); main has no number (`lc`).
fn pin_folded_label(pin: &config::PinnedTab) -> String {
    let m = pin.machine.chars().next().unwrap_or('?');
    let n = pin.name.chars().next().unwrap_or('?');
    format!("{m}{n}")
}

/// Main tab: anchored most right beside the live/demo
/// marker, host\u{b7}pane label, no `main`, no number.
fn is_main_tab(app: &App, i: usize) -> bool {
    app.tabs.get(i).is_some_and(|t| t.pin.is_none() && t.name == "main")
}

/// Displayed tab number (1-based): pins/other tabs in
/// visual order; main is unnumbered (None).
fn tab_number(app: &App, i: usize) -> Option<usize> {
    if is_main_tab(app, i) {
        return None;
    }
    Some(
        (0..=i)
            .filter(|&j| !is_main_tab(app, j))
            .count(),
    )
}

/// Tab index for a displayed number (0-based digit):
/// Alt+1 = first pin/tab; main has no digit.
fn tab_index_for_number(app: &App, digit: usize) -> Option<usize> {
    (0..app.tabs.len()).find(|&i| tab_number(app, i) == Some(digit + 1))
}

/// Identity + display name for pinning terminal `t`.
fn pin_of(snap: &hc::Snapshot, t: &hc::Entry) -> config::PinnedTab {
    let id = terminal_space_id(snap, t);
    config::PinnedTab {
        machine: id.machine,
        space: id.name,
        address: t.address.clone(),
        name: terminal_row_text(t, 24)
            .split_whitespace()
            .next()
            .unwrap_or("pane")
            .to_string(),
    }
}


/// One row in the mod picker overlay (#175): a group header
/// or an entry (index into `ModPicker::filtered`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerRow {
    /// "(none — turn off mods)" row (#195), always first.
    NoneEntry,
    Header(config::ModSourceKind),
    Entry(usize),
    Empty,
}

/// TUI mod picker state (#175): modal overlay listing
/// bundled + installed mods, type-to-filter, Enter switches
/// without restart. Pure state transitions (no TTY) so
/// filter/navigation are unit-testable; the TUI loop owns
/// the actual watcher swap.
#[derive(Debug, Clone)]
struct ModPicker {
    entries: Vec<config::ModInfo>,
    filter: String,
    /// Choice index: 0 is the None/close row when it is
    /// visible (filter empty or matching "none"), then the
    /// `filtered()` entries in order.
    selected: usize,
    /// Whether a mod is currently enabled (docked or
    /// place=none); drives the current marker and the
    /// preselected row.
    mod_enabled: bool,
    /// First visible row index into `rows()` (scroll window).
    scroll: usize,
    /// Last switch/set-default error, shown in the overlay;
    /// the old mod keeps running on a failed switch.
    error: Option<String>,
    /// Transient confirmation (e.g. default saved).
    notice: Option<String>,
}

impl ModPicker {
    fn new(entries: Vec<config::ModInfo>, current_name: &str, mod_enabled: bool) -> Self {
        let mut picker = ModPicker {
            entries,
            filter: String::new(),
            selected: 0,
            mod_enabled,
            scroll: 0,
            error: None,
            notice: None,
        };
        // Start on the enabled mod so Enter toggles it off
        // (#195) and the current marker is in view; with no
        // mod enabled, start on the None row.
        if mod_enabled {
            if let Some(i) = picker
                .filtered()
                .iter()
                .position(|&ei| picker.entries[ei].name == current_name)
            {
                picker.selected = i + 1;
            }
        }
        picker
    }

    /// The None/close row shows while the filter is empty or
    /// matches "none"/"close", so filtering to a mod name
    /// does not leave a stray close row in the way.
    fn none_visible(&self) -> bool {
        let f = self.filter.to_lowercase();
        f.is_empty() || "none".contains(&f) || "close".contains(&f)
    }

    fn choice_count(&self) -> usize {
        self.filtered().len() + usize::from(self.none_visible())
    }

    fn selected_is_none(&self) -> bool {
        self.none_visible() && self.selected == 0
    }

    /// Entry indices matching the filter (case-insensitive
    /// substring on the mod name), group order preserved.
    fn filtered(&self) -> Vec<usize> {
        let needle = self.filter.to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                needle.is_empty()
                    || config::mod_name_matches_filter(&m.name, &needle)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Display rows: None/close first (#195), then Bundled
    /// header + entries, then Installed header + entries
    /// (empty groups omitted; one Empty row when nothing
    /// matches and the None row is filtered out).
    fn rows(&self) -> Vec<PickerRow> {
        let filtered = self.filtered();
        if filtered.is_empty() && !self.none_visible() {
            return vec![PickerRow::Empty];
        }
        let mut rows = Vec::new();
        if self.none_visible() {
            rows.push(PickerRow::NoneEntry);
        }
        for source in [config::ModSourceKind::Bundled, config::ModSourceKind::Installed] {
            let group: Vec<usize> = filtered
                .iter()
                .enumerate()
                .filter(|(_, &ei)| self.entries[ei].source == source)
                .map(|(fi, _)| fi)
                .collect();
            if !group.is_empty() {
                rows.push(PickerRow::Header(source));
                rows.extend(group.into_iter().map(PickerRow::Entry));
            }
        }
        rows
    }

    fn selected_entry(&self) -> Option<&config::ModInfo> {
        if self.selected_is_none() {
            return None;
        }
        let idx = self.selected - usize::from(self.none_visible());
        self.filtered().get(idx).map(|&ei| &self.entries[ei])
    }

    fn move_sel(&mut self, delta: i32) {
        let count = self.choice_count();
        if count == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as i32 + delta).clamp(0, count as i32 - 1) as usize;
    }

    fn push_filter(&mut self, c: char) {
        self.filter.push(c);
        self.selected = 0;
        self.scroll = 0;
        self.error = None;
    }

    fn pop_filter(&mut self) {
        self.filter.pop();
        self.selected = 0;
        self.scroll = 0;
        self.error = None;
    }

    /// Keep the selected row inside a `visible`-row window.
    fn ensure_visible(&mut self, visible: usize) {
        if visible == 0 {
            return;
        }
        let rows = self.rows();
        let want = if self.selected_is_none() {
            PickerRow::NoneEntry
        } else {
            PickerRow::Entry(self.selected - usize::from(self.none_visible()))
        };
        let sel_row = rows.iter().position(|r| *r == want).unwrap_or(0);
        if sel_row < visible {
            self.scroll = 0;
        } else if sel_row < self.scroll {
            self.scroll = sel_row;
        } else if sel_row >= self.scroll + visible {
            self.scroll = sel_row + 1 - visible;
        }
        self.scroll = self.scroll.min(rows.len().saturating_sub(visible));
    }
}

/// Overlay rect for the picker: centered, wide enough for
/// mod names + place, tall enough for the list up to the
/// frame. Shared by draw and mouse hit-testing.
fn picker_rect(area: ratatui::layout::Rect, row_count: usize) -> ratatui::layout::Rect {
    let width = 68.min(area.width.saturating_sub(4)).max(10);
    // border(2) + filter(1) + rows + footer(2)
    let height = ((row_count + 5) as u16)
        .min(area.height.saturating_sub(2))
        .max(7)
        .min(area.height.max(1));
    ratatui::layout::Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

/// List rows visible inside a picker of `row_count` rows on
/// a frame `frame_height` tall.
fn picker_visible_rows(frame_height: u16, row_count: usize) -> usize {
    let rect = picker_rect(
        ratatui::layout::Rect::new(0, 0, 100, frame_height),
        row_count,
    );
    rect.height.saturating_sub(5) as usize
}

/// Centered mod picker overlay (#175), drawn last like the
/// help overlay. Click a row to switch to it; Esc cancels.
fn draw_picker(
    f: &mut Frame,
    cfg: &config::Config,
    picker: &ModPicker,
    current_name: &str,
    overlay_names: &[String],
) {
    let mod_enabled = picker.mod_enabled;
    let area = f.area();
    if area.width < 10 || area.height < 5 {
        return;
    }
    let rows = picker.rows();
    let rect = picker_rect(area, rows.len());
    let visible = rect.height.saturating_sub(5) as usize;
    let scroll = picker.scroll.min(rows.len().saturating_sub(visible));
    let accent = Style::default().fg(color(&cfg.palette.accent));
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let sel_style = Style::default()
        .fg(color(&cfg.palette.accent))
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("filter: ", dim),
        Span::styled(
            if picker.filter.is_empty() {
                "(type to filter)".to_string()
            } else {
                picker.filter.clone()
            },
            accent,
        ),
    ]));
    for row in rows.iter().skip(scroll).take(visible) {
        match row {
            PickerRow::Header(source) => lines.push(Line::from(Span::styled(
                match source {
                    config::ModSourceKind::Bundled => "Bundled",
                    config::ModSourceKind::Installed => "Installed",
                },
                accent.add_modifier(Modifier::BOLD),
            ))),
            PickerRow::Empty => lines.push(Line::from(Span::styled(
                "  (no mods match — Esc cancels)",
                dim,
            ))),
            PickerRow::NoneEntry => {
                let marker = if picker.selected_is_none() { "▸ " } else { "  " };
                let current = if mod_enabled { "" } else { " ●" };
                let text = format!("{marker}(none — turn off mods){current}");
                lines.push(Line::from(Span::styled(
                    text,
                    if picker.selected_is_none() {
                        sel_style
                    } else {
                        Style::default().fg(color(&cfg.palette.foreground))
                    },
                )));
            }
            PickerRow::Entry(fi) => {
                let entry = &picker.entries[picker.filtered()[*fi]];
                let chosen = !picker.selected_is_none()
                    && *fi == picker.selected - usize::from(picker.none_visible());
                let marker = if chosen { "▸ " } else { "  " };
                // ● = enabled dock mod (#195) or a mod open
                // as overlay (#192).
                let current = if (mod_enabled && entry.name == current_name)
                    || overlay_names.iter().any(|n| n == &entry.name)
                {
                    " ●"
                } else {
                    ""
                };
                let place = match &entry.overlay {
                    // #192: overlay mods float; label the kind.
                    Some(o) => format!("  [overlay:{}]", o.kind_or_default().label()),
                    None => entry
                        .place
                        .as_deref()
                        .map(|p| format!("  [{p}]"))
                        .unwrap_or_default(),
                };
                let broken = if entry.main.is_none() {
                    "  (no entry file)"
                } else if entry.manifest_error.is_some() {
                    "  (mod.json error)"
                } else {
                    ""
                };
                let text = format!("{marker}{}{current}{place}{broken}", entry.name);
                lines.push(Line::from(Span::styled(
                    text,
                    if chosen {
                        sel_style
                    } else {
                        Style::default().fg(color(&cfg.palette.foreground))
                    },
                )));
            }
        }
    }
    // Pad to the footer so it sits at the overlay bottom.
    while lines.len() < visible + 1 {
        lines.push(Line::from(""));
    }
    if let Some(error) = &picker.error {
        lines.push(Line::from(Span::styled(
            format!("error: {error}"),
            Style::default().fg(color("#ff5555")),
        )));
    } else if let Some(notice) = &picker.notice {
        lines.push(Line::from(Span::styled(notice.clone(), accent)));
    } else {
        lines.push(Line::from(Span::styled(
            "● = current · Enter opens, re-select closes",
            dim,
        )));
    }
    lines.push(Line::from(Span::styled(
        "j/k move · Enter open/close · Shift+S default · Esc cancel",
        dim,
    )));
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" mods — Enter open/close, none turns all off ")
        .border_style(accent)
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.background)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Switch the running mod to a picker entry (#175): build
/// the new watcher first; only replace the old one on
/// success, so a broken mod never blanks the pane. Returns
/// the switched-to mod name.
fn switch_mod(
    watcher: &mut ModWatcher,
    entry: &config::ModInfo,
    data: HerdrData,
) -> Result<String, String> {
    let path = entry
        .main
        .clone()
        .ok_or_else(|| format!("{} has no main.js/mod.js entry", entry.name))?;
    let new_watcher = ModWatcher::new_with_host_requests(path, data)
        .map_err(|e| format!("{} failed to load: {e}", entry.name))?;
    *watcher = new_watcher;
    Ok(entry.name.clone())
}

/// M1 mouse-clickable chrome target (refs #301). One kind
/// per visible symbol; pane kinds carry the terminal index
/// of the pane they sit on, so split/zoom/close act on the
/// clicked pane, never only the focused one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChromeKind {
    NewTab,
    /// Menu-only: new pane in stack on this pane (#427).
    NewStackPane(usize),
    CloseTab(usize),
    SplitBeside(usize),
    SplitBelow(usize),
    ZoomPane(usize),
    /// Stack view toggle on this pane (refs #351).
    StackPane(usize),
    /// Pin/unpin this pane as a pinned tab (menu row).
    PinPane(usize),
    /// Inactive pinned tab (refs #402): hover names the
    /// full `machine·name`, click switches to it.
    PinTab(usize),
    ClosePane(usize),
    ToggleSidebar,
    ModPicker,
    CloseMod,
    Menu,
    Help,
    Refresh,
    Cm,
    /// Mod status-bar badge (refs #355): click opens /
    /// focuses the owning mod.
    ModBadge,
    ReportIssue,
    /// Menu-only (refs #301: quit is never a bar symbol).
    Quit,
}

/// Which mod session owns the status-bar badge (#355).
#[derive(Debug, Clone, PartialEq, Eq)]
enum BadgeOwner {
    /// The docked mod (its name is in `ModBadge::mod_name`;
    /// a switch to another dock mod invalidates it).
    Dock,
    /// An overlay mod, by overlay id.
    Overlay(String),
}

/// One mod's status-bar badge: sanitized text (<= 4
/// cells), owner for lifecycle + click-to-open, and the
/// owner's first registered hotkey for the hover hint.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModBadge {
    text: String,
    owner: BadgeOwner,
    mod_name: String,
    hotkey: Option<String>,
}

#[derive(Debug)]
struct App {
    /// Real tabs (#97), default one `main` tab. The fields
    /// below are the active tab's live state; switching
    /// saves/loads them through `tabs[active_tab]`.
    tabs: Vec<TabState>,
    active_tab: usize,
    selected: usize,
    /// Sidebar-selected machine (#71), index into
    /// `machine_nodes(snap)` (local first, then listed,
    /// then terminal-derived). None = terminal selection
    /// mode. `m` cycles machines (then back to None),
    /// clicking a machine row selects it, j/k then move
    /// the machine, h/l fold/unfold it.
    selected_machine: Option<usize>,
    /// Machine focus (`f`, refs #349): every other
    /// machine is folded so the selected machine's spaces
    /// get the sidebar. Replaces the old terminal filter
    /// — the hierarchy already lists every pane, so focus
    /// folds rows instead of hiding terminals from j/k
    /// behind a filter header. `f` again / Esc unfolds.
    machine_focus: bool,
    /// Folded sidebar machines by machine id (refs #349):
    /// space/pane rows hidden, count stays on the machine
    /// row. Session-only, like space folds.
    folded_machines: std::collections::BTreeSet<String>,
    /// Active space (#110), machine-qualified (refs
    /// #349): the same space name on two machines is two
    /// spaces. None = no explicit switch yet (the shown
    /// space is the selected terminal's).
    active_space: Option<SpaceId>,
    /// Last selected terminal address seen by
    /// `sync_active_space` (refs #402): a selection
    /// change moves the shown space with it.
    seen_selected: Option<String>,
    /// Folded sidebar spaces by machine+space (refs
    /// #311/#349): terminal rows hidden, count stays on
    /// the space row. Session-only, never persisted —
    /// spaces are a derived grouping, so a saved fold
    /// could hide terminals under a name that later means
    /// another cwd.
    folded_spaces: std::collections::BTreeSet<SpaceId>,
    /// Sidebar fold mode from settings `space_fold`
    /// (manual default, or accordion). Set from cfg where
    /// the live/snapshot App is created and on config
    /// reload.
    space_fold: config::SpaceFold,
    /// Manual sidebar scroll offset from the mouse wheel
    /// (refs #311/#104): Some(start row) overrides the
    /// auto-window around the selection; any selection
    /// change clears it so the selected row shows again.
    sidebar_scroll: Option<usize>,
    /// Per-terminal input drafts for the current tab (#104): terminal
    /// address -> (draft, cursor); see `sync_input_draft`.
    input_drafts: std::collections::BTreeMap<String, (String, usize)>,
    /// Terminal address that owns the live `input` buffer (#104).
    input_owner: Option<String>,
    focus_pane: FocusPane,
    split: Option<PaneTree>,
    /// Line being typed while the PTY pane is focused.
    input: String,
    /// Cursor position in `input`, in chars (0..=char count).
    input_cursor: usize,
    /// Keyboard-shortcut help overlay (#152): the lines to
    /// show while open (built at open time so the configured
    /// prefix + the user's own bindings are named), and how
    /// far it is scrolled. None = closed.
    help: Option<Vec<String>>,
    help_scroll: u16,
    /// Mod picker overlay (#175): Some while open (modal,
    /// like help). None = closed.
    picker: Option<ModPicker>,
    /// M1 chrome menu (refs #301): Some(selected row) while
    /// the ≡ menu is open (modal, like picker/help).
    menu: Option<usize>,
    /// Fallback selection address seen when the active
    /// pinned tab became unavailable (refs #402): the
    /// selection index points at some other terminal
    /// then, but that alone is not a switch away. Only
    /// a later selection change (or an explicit sidebar
    /// / needs-you pick of even that pane) leaves the
    /// unavailable pin tab.
    pin_fallback_address: Option<String>,
    /// Machine-switch mode: machine index whose
    /// panes j/k cycle (Alt+Shift+number / prefix+m).
    machine_switch: Option<usize>,
    /// Chrome symbol under the pointer (refs #301): hover
    /// highlight + status-bar hint. None = not hovering.
    hover_chrome: Option<ChromeKind>,
    /// Pointer cell for mod .hover()/.cursor_pointer().
    pointer: Option<(u16, u16)>,
    /// Chrome symbol pressed but not yet released: fires
    /// only on same-target release, brighter while held.
    pressed_chrome: Option<ChromeKind>,
    /// Mod status-bar badge (refs #355): the last
    /// `setBadge(text)` across mods, with its owner so
    /// closing/erroring the owner clears it. Session-only;
    /// never persisted, never outlives the app.
    badge: Option<ModBadge>,
    /// #163 flags: prefix one-shot pending, and locked
    /// (only Ctrl+g intercepted; every other key incl. the
    /// prefix is reserved for the program until raw attach).
    prefix_pending: bool,
    /// When prefix was pressed (which-key delay).
    prefix_since: Option<std::time::Instant>,
    /// Zoomed surface (view state, never persisted layout).
    zoom: Option<FocusPane>,
    /// Stack mode for the active tab (refs #351/#427):
    /// the tab's split tree shown as title rows + one
    /// expanded pane; with one pane it only decides what
    /// `prefix+c` does (pane here vs new tab) and draws no
    /// title row. View state only, session-only;
    /// saved/loaded with the tab like `split`.
    stack: bool,
    /// Config default for stack at launch / new tabs
    /// (settings `stack_default`, refs #427). Per-tab
    /// toggles never write back here; restart re-reads it.
    stack_default: bool,
    locked: bool,
}

impl Default for App {
    fn default() -> Self {
        App {
            tabs: vec![TabState::new("main")],
            input_drafts: Default::default(),
            input_owner: None,
            active_tab: 0,
            selected: 0,
            selected_machine: None,
            machine_focus: false,
            folded_machines: Default::default(),
            active_space: None,
            seen_selected: None,
            folded_spaces: Default::default(),
            space_fold: config::SpaceFold::Manual,
            sidebar_scroll: None,
            focus_pane: FocusPane::Sidebar,
            split: None,
            input: String::new(),
            input_cursor: 0,
            help: None,
            help_scroll: 0,
            picker: None,
            menu: None,
            pin_fallback_address: None,
            machine_switch: None,
            hover_chrome: None,
            pointer: None,
            pressed_chrome: None,
            badge: None,
            prefix_pending: false,
            prefix_since: None,
            zoom: None,
            stack: false,
            stack_default: true,
            locked: false,
        }
    }
}

impl App {
    fn clamp(&mut self, count: usize) {
        if count == 0 {
            self.selected = 0;
            if self.focus_pane == FocusPane::Pane {
                self.focus_pane = FocusPane::Sidebar;
            }
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }
    #[cfg(test)]
    fn select_next(&mut self, count: usize) {
        if count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
    }
    #[cfg(test)]
    fn select_prev(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }
    fn selected_address(&self, snap: &hc::Snapshot) -> Option<String> {
        // Pinned pane unavailable: no typing target.
        // Selection index may still point at another
        // terminal (sidebar), but attach/draft/keys must
        // never silently go to that fallback.
        if self.pin_unavailable(snap).is_some() {
            return None;
        }
        snap.terminals
            .get(self.selected)
            .map(|t| t.address.clone())
            .filter(|a| !a.is_empty())
    }
    /// Key identifying a listed machine for copy/spawn:
    /// its address, else its label's first word (#71).
    fn machine_key(m: &hc::Entry) -> String {
        if !m.address.is_empty() {
            m.address.clone()
        } else {
            m.label.split_whitespace().next().unwrap_or("").to_string()
        }
    }
    /// Machine nodes for the hierarchy (refs #349): local
    /// first (synthesized when `machine.list` is empty or
    /// has no local entry), then listed machines, then
    /// machines only terminals name.
    fn machines(&self, snap: &hc::Snapshot) -> Vec<MachineInfo> {
        machine_nodes(snap)
    }
    fn selected_machine_node(&self, snap: &hc::Snapshot) -> Option<MachineInfo> {
        self.selected_machine
            .and_then(|i| machine_nodes(snap).into_iter().nth(i))
    }
    /// Selected machine id (`local` for the local node).
    fn selected_machine_key(&self, snap: &hc::Snapshot) -> Option<String> {
        self.selected_machine_node(snap).map(|node| node.id)
    }
    fn is_machine_folded(&self, id: &str) -> bool {
        self.folded_machines.contains(id)
    }
    /// `m`: cycle machine selection None -> 0 -> 1 -> … -> None.
    fn cycle_machine(&mut self, snap: &hc::Snapshot) {
        let count = machine_nodes(snap).len();
        self.sidebar_scroll = None;
        self.selected_machine = match self.selected_machine {
            None if count > 0 => Some(0),
            Some(i) if i + 1 < count => Some(i + 1),
            _ => None,
        };
        if self.selected_machine.is_none() && self.machine_focus {
            // Leaving machine selection ends focus too, so
            // no machine stays folded behind a filter the
            // user can no longer see or toggle.
            self.machine_focus = false;
            self.folded_machines.clear();
        }
    }
    /// Switch to machine `idx` (sidebar order),
    /// select its first pane, sidebar focus; j/k then
    /// cycle only that machine's panes, Enter focuses.
    fn switch_machine(&mut self, snap: &hc::Snapshot, idx: usize) -> Option<String> {
        let node = machine_nodes(snap).into_iter().nth(idx)?;
        self.machine_switch = Some(idx);
        self.selected_machine = Some(idx);
        self.folded_machines.remove(&node.id);
        self.focus_pane = FocusPane::Sidebar;
        self.sidebar_scroll = None;
        if let Some(i) = self.machine_panes(snap, &node.id).first() {
            self.selected = *i;
        }
        Some(node.label)
    }
    fn machine_panes(&self, snap: &hc::Snapshot, machine: &str) -> Vec<usize> {
        self.visible_terminals_fold(snap, false)
            .into_iter()
            .filter(|&i| terminal_machine_id(snap, &snap.terminals[i]) == machine)
            .collect()
    }
    /// Switch mode: j/k/Up/Down cycle (wrap)
    /// only the switched machine's panes.
    fn cycle_machine_pane(&mut self, snap: &hc::Snapshot, forward: bool) -> bool {
        let Some(node) = self.machine_switch
            .and_then(|i| machine_nodes(snap).into_iter().nth(i))
        else { return false };
        let panes = self.machine_panes(snap, &node.id);
        if panes.is_empty() { return false; }
        let pos = panes.iter().position(|&i| i == self.selected);
        self.selected = match pos {
            Some(p) if forward => panes[(p + 1) % panes.len()],
            Some(p) => panes[(p + panes.len() - 1) % panes.len()],
            None => panes[0],
        };
        self.sidebar_scroll = None;
        true
    }
    fn move_machine(&mut self, snap: &hc::Snapshot, forward: bool) {
        let count = machine_nodes(snap).len();
        self.sidebar_scroll = None;
        if let Some(i) = self.selected_machine {
            self.selected_machine = Some(if forward {
                (i + 1).min(count.saturating_sub(1))
            } else {
                i.saturating_sub(1)
            });
        }
    }
    /// Toggle one machine's fold (marker click, refs
    /// #349): no selection change. Returns (terminal
    /// count, folded now).
    fn toggle_machine_fold(&mut self, snap: &hc::Snapshot, id: &str) -> Option<(usize, bool)> {
        let count = machine_nodes(snap)
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.terminals)?;
        let folded = if self.folded_machines.remove(id) {
            false
        } else {
            self.folded_machines.insert(id.to_string());
            true
        };
        if folded {
            self.pin_scroll_to_machine(snap, id);
        }
        Some((count, folded))
    }
    /// `h`/`l` with a machine selected: fold/unfold it.
    /// Returns (label, count, folded, changed).
    fn set_selected_machine_fold(
        &mut self,
        snap: &hc::Snapshot,
        fold: bool,
    ) -> Option<(String, usize, bool, bool)> {
        let node = self.selected_machine_node(snap)?;
        let changed = if fold {
            self.folded_machines.insert(node.id.clone())
        } else {
            self.folded_machines.remove(&node.id)
        };
        if fold && changed {
            self.pin_scroll_to_machine(snap, &node.id);
        }
        Some((node.label, node.terminals, fold, changed))
    }
    /// Machine-row name click (refs #349, parallel to
    /// space rows): clicking the selected, expanded
    /// machine folds it; clicking any other (or a folded)
    /// machine selects and unfolds it. Returns (count,
    /// folded now) — folded now means this click folded.
    fn click_machine_name(&mut self, snap: &hc::Snapshot, idx: usize) -> Option<(usize, bool)> {
        let node = machine_nodes(snap).into_iter().nth(idx)?;
        if self.selected_machine == Some(idx) && !self.is_machine_folded(&node.id) {
            self.folded_machines.insert(node.id.clone());
            self.sidebar_scroll = None;
            self.pin_scroll_to_machine(snap, &node.id);
            return Some((node.terminals, true));
        }
        self.selected_machine = Some(idx);
        self.folded_machines.remove(&node.id);
        self.sidebar_scroll = None;
        Some((node.terminals, false))
    }
    /// `f` with a machine selected (refs #349): focus it
    /// by folding every other machine; `f` again unfolds
    /// all. Returns focus-on now.
    fn toggle_machine_focus(&mut self, snap: &hc::Snapshot) -> Option<bool> {
        let node = self.selected_machine_node(snap)?;
        self.machine_focus = !self.machine_focus;
        if self.machine_focus {
            self.folded_machines = machine_nodes(snap)
                .into_iter()
                .map(|m| m.id)
                .filter(|id| *id != node.id)
                .collect();
        } else {
            self.folded_machines.clear();
        }
        self.sidebar_scroll = None;
        Some(self.machine_focus)
    }
    /// After folding the machine that holds the selected
    /// terminal, pin the manual scroll offset to that
    /// machine's row so the window does not jump.
    fn pin_scroll_to_machine(&mut self, snap: &hc::Snapshot, id: &str) {
        let selected_machine = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_machine_id(snap, t));
        if selected_machine.as_deref() != Some(id) {
            return;
        }
        let nodes = machine_nodes(snap);
        if let Some(idx) = nodes.iter().position(|m| m.id == id) {
            let rows = sidebar_rows(snap, self);
            if let Some(pos) = rows.iter().position(|r| *r == SidebarRow::Machine(idx)) {
                self.sidebar_scroll = Some(pos);
            }
        }
    }
    /// Spaces in hierarchy order (machine order, then
    /// first-seen within the machine) with terminal
    /// counts and aggregate status (#110, refs #349).
    fn spaces(&self, snap: &hc::Snapshot) -> Vec<SpaceInfo> {
        spaces_of(snap)
    }
    /// Space shown active: the explicit switch if set,
    /// else the selected terminal's space.
    fn shown_space(&self, snap: &hc::Snapshot) -> Option<SpaceId> {
        self.active_space.clone().or_else(|| {
            snap.terminals
                .get(self.selected)
                .map(|t| terminal_space_id(snap, t))
        })
    }
    /// Shown space follows the pane (refs #402):
    /// `active_space` is set by space switch/click and
    /// was never updated when the user then selected a
    /// pane in another space (sidebar j/k/click, Alt
    /// jump, tab switch), so tab fill, divider glow and
    /// the sidebar active row kept the old space's
    /// identity colour — read as the old pin staying
    /// highlighted after switching to a non-pin pane.
    /// A selection *change* moves active_space to the
    /// new pane's space; selecting an empty space does
    /// not change the selection, so it stays shown.
    /// Unavailable pin: selection is only the fallback
    /// index, shown space stays the pin's.
    fn sync_active_space(&mut self, snap: &hc::Snapshot) {
        let cur = snap
            .terminals
            .get(self.selected)
            .map(|t| t.address.clone());
        if cur == self.seen_selected {
            return;
        }
        if self.pin_unavailable(snap).is_some() {
            // Keep seen stale: when the pin returns,
            // the fallback selection is re-evaluated.
            return;
        }
        let first = self.seen_selected.is_none();
        self.seen_selected = cur;
        if first {
            return;
        }
        if let Some(t) = snap.terminals.get(self.selected) {
            let id = terminal_space_id(snap, t);
            if self.active_space.as_ref().is_some_and(|a| a != &id) {
                self.active_space = Some(id);
            }
        }
    }
    /// Is this sidebar space folded (terminal rows hidden)?
    fn is_folded(&self, id: &SpaceId) -> bool {
        self.folded_spaces.contains(id)
    }
    /// Accordion mode: fold every space except `keep`.
    /// No-op in manual mode.
    fn accordion_apply(&mut self, snap: &hc::Snapshot, keep: &SpaceId) {
        if self.space_fold != config::SpaceFold::Accordion {
            return;
        }
        self.folded_spaces = self
            .spaces(snap)
            .into_iter()
            .map(|sp| sp.id)
            .filter(|id| id != keep)
            .collect();
    }
    /// Take the fold mode from cfg (startup, snapshot,
    /// config reload). Accordion folds every space except
    /// the shown one right away; manual keeps whatever
    /// folds the session already has.
    fn apply_space_fold_cfg(
        &mut self,
        cfg: &config::Config,
        snap: &hc::Snapshot,
    ) {
        self.space_fold = cfg.space_fold;
        if let Some(keep) = self.shown_space(snap) {
            self.folded_spaces.remove(&keep);
            self.folded_machines.remove(&keep.machine);
            self.accordion_apply(snap, &keep);
        }
    }
    /// After folding the space that holds the selected
    /// terminal, pin the manual scroll offset to that
    /// space's row so the window does not jump to the top
    /// (the selected terminal row no longer exists).
    fn pin_scroll_to_space(&mut self, snap: &hc::Snapshot, id: &SpaceId) {
        let selected_space = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_space_id(snap, t));
        if selected_space.as_ref() != Some(id) {
            return;
        }
        let spaces = self.spaces(snap);
        if let Some(idx) = spaces.iter().position(|sp| &sp.id == id) {
            let rows = sidebar_rows(snap, self);
            if let Some(pos) = rows
                .iter()
                .position(|r| *r == SidebarRow::Space(idx))
            {
                self.sidebar_scroll = Some(pos);
            }
        }
    }
    /// Toggle one space's fold (marker click, refs #311
    /// A): no space switch, no selection change. Returns
    /// (terminal count, folded now).
    fn toggle_space_fold(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> Option<(usize, bool)> {
        let count = self
            .spaces(snap)
            .iter()
            .find(|sp| &sp.id == id)
            .map(|sp| sp.terminals)?;
        let folded = if self.folded_spaces.remove(id) {
            false
        } else {
            self.folded_spaces.insert(id.clone());
            true
        };
        if folded {
            self.pin_scroll_to_space(snap, id);
        }
        Some((count, folded))
    }
    /// `h`/`l` in Sidebar focus: fold/unfold the selected
    /// terminal's space. Returns (id, count, folded,
    /// changed).
    fn set_selected_space_fold(
        &mut self,
        snap: &hc::Snapshot,
        fold: bool,
    ) -> Option<(SpaceId, usize, bool, bool)> {
        let id = snap
            .terminals
            .get(self.selected)
            .map(|t| terminal_space_id(snap, t))?;
        let count = self
            .spaces(snap)
            .iter()
            .find(|sp| sp.id == id)
            .map(|sp| sp.terminals)?;
        let changed = if fold {
            self.folded_spaces.insert(id.clone())
        } else {
            self.folded_spaces.remove(&id)
        };
        if fold && changed {
            self.pin_scroll_to_space(snap, &id);
        }
        Some((id, count, fold, changed))
    }
    /// Switch to a space: select its first terminal and
    /// unfold it and its machine (selection is never
    /// hidden after a switch); accordion mode folds the
    /// other spaces. Returns the space id.
    fn select_space(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> Option<SpaceId> {
        if !self.spaces(snap).iter().any(|sp| &sp.id == id) {
            return None;
        }
        self.active_space = Some(id.clone());
        self.selected_machine = None;
        self.folded_spaces.remove(id);
        self.folded_machines.remove(&id.machine);
        self.accordion_apply(snap, id);
        self.sidebar_scroll = None;
        if let Some(i) = snap
            .terminals
            .iter()
            .position(|t| &terminal_space_id(snap, t) == id)
        {
            self.selected = i;
        }
        Some(id.clone())
    }
    /// Space-row name click (refs #311 B): clicking the
    /// shown/active space while expanded folds it;
    /// clicking a folded or inactive space switches to it
    /// and unfolds it. Returns (count, folded now) —
    /// folded now means this click folded, not switched.
    fn click_space_name(&mut self, snap: &hc::Snapshot, id: &SpaceId) -> Option<(usize, bool)> {
        let count = self
            .spaces(snap)
            .iter()
            .find(|sp| &sp.id == id)
            .map(|sp| sp.terminals)?;
        if self.shown_space(snap).as_ref() == Some(id) && !self.is_folded(id) {
            self.folded_spaces.insert(id.clone());
            self.sidebar_scroll = None;
            self.pin_scroll_to_space(snap, id);
            return Some((count, true));
        }
        self.select_space(snap, id)?;
        Some((count, false))
    }
    /// `s` / space.next|prev: cycle spaces in hierarchy
    /// order (wraps across machines).
    fn cycle_space(&mut self, snap: &hc::Snapshot, forward: bool) -> Option<SpaceId> {
        let spaces = self.spaces(snap);
        if spaces.is_empty() {
            return None;
        }
        let cur = self
            .shown_space(snap)
            .and_then(|id| spaces.iter().position(|sp| sp.id == id));
        let idx = match (cur, forward) {
            (Some(i), true) => (i + 1) % spaces.len(),
            (Some(i), false) => (i + spaces.len() - 1) % spaces.len(),
            (None, _) => 0,
        };
        let id = spaces[idx].id.clone();
        self.select_space(snap, &id)
    }
    /// Esc in the sidebar (#151): clear machine focus
    /// (unfold all machines) and the active space, never
    /// quit. Returns true if either was set.
    fn clear_sidebar_filter(&mut self) -> bool {
        let had_filter = self.machine_focus || self.active_space.is_some();
        if self.machine_focus {
            self.folded_machines.clear();
        }
        self.machine_focus = false;
        self.active_space = None;
        had_filter
    }
    /// Terminal indices shown in the sidebar, in
    /// hierarchy order (machine -> space -> pane, refs
    /// #349; folded machines/spaces contribute none).
    fn visible_terminals(&self, snap: &hc::Snapshot) -> Vec<usize> {
        self.visible_terminals_fold(snap, true)
    }
    /// As `visible_terminals`; `respect_fold` false lists
    /// folded machines'/spaces' terminals too (accordion
    /// j/k crosses into a folded space and unfolds it,
    /// refs #311 C; nearest-neighbour stepping).
    fn visible_terminals_fold(&self, snap: &hc::Snapshot, respect_fold: bool) -> Vec<usize> {
        let mut out = Vec::new();
        for sp in self.spaces(snap) {
            if respect_fold && (self.is_machine_folded(&sp.id.machine) || self.is_folded(&sp.id)) {
                continue;
            }
            out.extend(
                snap.terminals
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| terminal_space_id(snap, t) == sp.id)
                    .map(|(i, _)| i),
            );
        }
        out
    }
    /// j/k over the visible terminal list: folded
    /// machines/spaces are skipped in manual mode; in
    /// accordion mode selection may cross into a folded
    /// space, which then unfolds while the others fold
    /// (refs #311). A selection inside a folded
    /// machine/space moves to the nearest visible
    /// neighbour in hierarchy order, never jumps to top.
    fn select_visible(&mut self, snap: &hc::Snapshot, forward: bool) {
        self.sidebar_scroll = None;
        let accordion = self.space_fold == config::SpaceFold::Accordion;
        let visible = self.visible_terminals_fold(snap, !accordion);
        if visible.is_empty() {
            return;
        }
        let pos = visible.iter().position(|&i| i == self.selected);
        self.selected = match (pos, forward) {
            (Some(p), true) => visible[(p + 1).min(visible.len() - 1)],
            (Some(p), false) => visible[p.saturating_sub(1)],
            (None, _) => {
                let full = self.visible_terminals_fold(snap, false);
                match full.iter().position(|&i| i == self.selected) {
                    Some(here) => {
                        let pick = if forward {
                            full[here..]
                                .iter()
                                .find(|i| visible.contains(i))
                        } else {
                            full[..=here]
                                .iter()
                                .rev()
                                .find(|i| visible.contains(i))
                        };
                        pick.copied().unwrap_or(self.selected)
                    }
                    None => visible[0],
                }
            }
        };
        if accordion {
            if let Some(id) = snap
                .terminals
                .get(self.selected)
                .map(|t| terminal_space_id(snap, t))
            {
                self.folded_spaces.remove(&id);
                self.folded_machines.remove(&id.machine);
                self.accordion_apply(snap, &id);
            }
        }
    }
    /// One-line machine detail for the sidebar/status
    /// (#71): state, how many terminals it owns, and
    /// honest provenance when hc did not list it.
    fn machine_detail(&self, snap: &hc::Snapshot) -> Option<String> {
        let node = self.selected_machine_node(snap)?;
        let state = match node.state {
            MachineState::Connected => "connected",
            MachineState::Unreachable => "unreachable",
            MachineState::Local => "local",
            MachineState::Unknown => "unknown",
        };
        let provenance = if node.entry.is_none() && node.local {
            " \u{00b7} not in machine.list"
        } else if node.entry.is_none() {
            " \u{00b7} from terminals, not in machine.list"
        } else {
            ""
        };
        Some(format!(
            "{state} \u{00b7} {} terminal{}{provenance}",
            node.terminals,
            if node.terminals == 1 { "" } else { "s" }
        ))
    }
    /// #104: keep the live input buffer owned by the selected terminal.
    /// Called at the top of every event-loop iteration (and again before
    /// drawing, after a snapshot refresh may have moved the selection),
    /// so every selection path -- keyboard, mouse click, refresh,
    /// new/split terminal, tab switch -- is covered: when the selected
    /// terminal changed, stash the current draft under its owner and load
    /// the newly selected terminal's draft (empty if none). A draft typed
    /// for one terminal can therefore never be shown for, or submitted
    /// to, another; switching back restores it with its cursor.
    fn sync_input_draft(&mut self, snap: &hc::Snapshot) {
        let current = self.selected_address(snap);
        if current == self.input_owner {
            return;
        }
        if let Some(owner) = self.input_owner.take() {
            let draft = std::mem::take(&mut self.input);
            self.input_drafts.insert(owner, (draft, self.input_cursor));
        }
        match current
            .as_ref()
            .and_then(|address| self.input_drafts.remove(address))
        {
            Some((draft, cursor)) => {
                self.input = draft;
                self.input_cursor = cursor;
            }
            None => {
                self.input.clear();
                self.input_cursor = 0;
            }
        }
        self.clamp_cursor();
        self.input_owner = current;
    }

    /// Take the stack default from cfg at startup
    /// (refs #427): every restored tab starts at the
    /// default; later per-tab toggles are session-only.
    /// Config reload updates only the default for new
    /// tabs (see ReloadConfig), never a live tab's flag.
    fn apply_stack_cfg(&mut self, cfg: &config::Config) {
        self.stack_default = cfg.stack_default;
        self.stack = cfg.stack_default;
        for tab in &mut self.tabs {
            tab.stack = cfg.stack_default;
        }
    }
    fn save_tab(&mut self, snap: &hc::Snapshot) {
        let addr = self.selected_address(snap);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            // A pinned tab keeps its pane address even
            // while unavailable (selected_address is None
            // then — no typing target, not no identity).
            tab.selected_address = match &tab.pin {
                Some(pin) => Some(pin.address.clone()),
                None => addr,
            };
            tab.input = self.input.clone();
            tab.input_cursor = self.input_cursor;
        tab.input_drafts = self.input_drafts.clone();
        tab.input_owner = self.input_owner.clone();
            tab.split = self.split.clone();
            tab.stack = self.stack;
            tab.focus_pane = self.focus_pane;
        }
    }
    fn load_tab(&mut self, snap: &hc::Snapshot) {
        let tab = self.tabs[self.active_tab].clone();
        self.input = tab.input;
        self.input_cursor = tab.input_cursor;
        self.input_drafts = tab.input_drafts;
        self.input_owner = tab.input_owner;
        self.split = tab.split;
        self.stack = tab.stack;
        self.focus_pane = tab.focus_pane;
        if let Some(addr) = &tab.selected_address {
            if let Some(i) = snap.terminals.iter().position(|t| &t.address == addr) {
                self.selected = i;
            }
        }
        self.clamp(snap.terminals.len());
        self.pin_fallback_address = if self.pin_unavailable(snap).is_some() {
            snap.terminals.get(self.selected).map(|t| t.address.clone())
        } else {
            None
        };
    }
    /// Switch to tab `idx` (click / prefix+1..9). False if
    /// out of range or already active.
    fn switch_tab(&mut self, idx: usize, snap: &hc::Snapshot) -> bool {
        if idx >= self.tabs.len() || idx == self.active_tab {
            return false;
        }
        self.save_tab(snap);
        self.active_tab = idx;
        self.load_tab(snap);
        self.sidebar_scroll = None;
        true
    }
    fn cycle_tab(&mut self, forward: bool, snap: &hc::Snapshot) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        let n = self.tabs.len();
        let idx = if forward {
            (self.active_tab + 1) % n
        } else {
            (self.active_tab + n - 1) % n
        };
        self.switch_tab(idx, snap)
    }
    /// Open a new tab (menu/mod `tab.new`, or prefix+c
    /// with stack off, after its terminal spawned) and
    /// make it active with a clean input/split. The new
    /// tab starts at the stack default (refs #427).
    fn new_tab(&mut self, name: &str, snap: &hc::Snapshot) {
        self.save_tab(snap);
        let mut tab = TabState::new(name);
        tab.stack = self.stack_default;
        self.tabs.push(tab);
        // A fresh tab starts with no drafts (#104); the previous tab's
        // drafts were stashed by `save_tab` above.
        self.input_drafts.clear();
        self.input_owner = None;
        self.active_tab = self.tabs.len() - 1;
        self.input.clear();
        self.input_cursor = 0;
        self.split = None;
        self.stack = self.stack_default;
        self.focus_pane = FocusPane::Pane;
        self.reorder_tabs();
    }
    /// Close the active tab (prefix+x with no split). The
    /// last tab stays: returns false so the caller can say so.
    fn close_tab(&mut self, snap: &hc::Snapshot) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        self.tabs.remove(self.active_tab);
        self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        self.reorder_tabs();
        self.load_tab(snap);
        true
    }
    /// All pinned tabs, in tab order (for persistence).
    fn pinned_tabs(&self) -> Vec<config::PinnedTab> {
        self.tabs.iter().filter_map(|t| t.pin.clone()).collect()
    }
    /// Stable tab order: pins left, then other tabs,
    /// main rightmost; active identity preserved.
    /// Numbers are positions, so prefix/Alt+digit
    /// follows display (pins first, main last).
    fn reorder_tabs(&mut self) {
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        order.sort_by_key(|&i| {
            let t = &self.tabs[i];
            if t.pin.is_some() {
                0
            } else if t.name == "main" {
                2
            } else {
                1
            }
        });
        let new_active = order.iter().position(|&i| i == self.active_tab).unwrap_or(0);
        let old = std::mem::take(&mut self.tabs);
        self.tabs = order.into_iter().map(|i| old[i].clone()).collect();
        self.active_tab = new_active;
    }
    /// Machine-qualified pin match: same
    /// address on two machines must not cross-match.
    fn pin_matches(&self, snap: &hc::Snapshot, pin: &config::PinnedTab, t: &hc::Entry) -> bool {
        t.address == pin.address
            && terminal_space_id(snap, t).machine == pin.machine
    }
    /// Restore persisted pins as tabs before `main`
    /// (slice 2). Active tab stays main; a pin
    /// whose pane is gone still gets its tab
    /// (unavailable state), never silently dropped.
    fn restore_pins(&mut self, cfg: &config::Config) {
        for pin in &cfg.pinned_tabs {
            if !self.tabs.iter().any(|t| {
                t.pin.as_ref().is_some_and(|p| {
                    p.address == pin.address
                        && p.machine == pin.machine
                })
            }) {
                self.tabs.push(TabState::pinned(pin.clone()));
            }
        }
        self.reorder_tabs();
    }
    /// Active tab's pin when its pane is absent from the
    /// snapshot (machine offline / pane gone): the tab
    /// stays, honestly unavailable, and reconnects by
    /// address when the pane returns.
    fn pin_unavailable(&self, snap: &hc::Snapshot) -> Option<config::PinnedTab> {
        let pin = self.tabs.get(self.active_tab)?.pin.clone()?;
        (!snap.terminals.iter().any(|t| self.pin_matches(snap, &pin, t))).then_some(pin)
    }
    /// Leaving a pinned tab by selecting another pane
    /// (sidebar j/k/click, space switch, Alt jump,
    /// needs-you click) moves to the first non-pin tab
    /// with that pane selected, so the tab highlight
    /// follows the pane instead of staying on the old
    /// pin (refs #402). An unavailable pin stays while
    /// merely viewed (selection is only the fallback
    /// index), but selecting another pane leaves it.
    fn sync_pin_tab_selection(&mut self, snap: &hc::Snapshot) -> bool {
        self.leave_pin_tab(snap, false)
    }
    /// Explicit pick (sidebar terminal/space click,
    /// needs-you jump): leave the pinned tab for the
    /// picked pane even when it is the fallback
    /// selection an unavailable pin was showing.
    fn force_leave_pin_tab(&mut self, snap: &hc::Snapshot) -> bool {
        self.leave_pin_tab(snap, true)
    }
    fn leave_pin_tab(&mut self, snap: &hc::Snapshot, force: bool) -> bool {
        let Some(pin) = self.tabs.get(self.active_tab).and_then(|t| t.pin.clone())
        else {
            return false;
        };
        let Some(sel) = snap.terminals.get(self.selected) else {
            return false;
        };
        let addr = sel.address.clone();
        if self.pin_matches(snap, &pin, sel) {
            self.pin_fallback_address = None;
            return false;
        }
        if self.pin_unavailable(snap).is_some() && !force {
            // Opening/viewing an unavailable pin: the
            // selection index is only a fallback. Stay
            // until the selection actually changes from
            // the baseline seen on landing here; a
            // refresh reordering terminals must not
            // bounce the user off the pin (refresh keeps
            // the fallback address, see refresh_all).
            match &self.pin_fallback_address {
                None => {
                    self.pin_fallback_address = Some(addr);
                    return false;
                }
                Some(base) if *base == addr => return false,
                Some(_) => {}
            }
        }
        let focus = self.focus_pane;
        self.save_tab(snap);
        let target = match self.tabs.iter().position(|t| t.pin.is_none()) {
            Some(i) => i,
            None => {
                // Main is leftmost.
                self.tabs.insert(0, TabState::new("main"));
                0
            }
        };
        self.active_tab = target;
        self.load_tab(snap);
        if let Some(i) = snap.terminals.iter().position(|t| t.address == addr) {
            self.selected = i;
        }
        self.focus_pane = focus;
        self.sidebar_scroll = None;
        self.pin_fallback_address = None;
        true
    }
    /// Pin/unpin toggle (prefix+Shift+p / menu).
    /// On a pinned tab: unpin = close the tab (terminal
    /// keeps running; last tab converts back to main).
    /// Else pin the selected pane into a new tab and
    /// switch to it; already-pinned switches to its tab.
    fn toggle_pin(&mut self, snap: &hc::Snapshot) -> String {
        if self.tabs[self.active_tab].pin.is_some() {
            let label = self.tabs[self.active_tab].name.clone();
            if self.tabs.len() > 1 {
                self.close_tab(snap);
            } else {
                self.tabs[0].pin = None;
                self.tabs[0].name = "main".into();
            }
            return format!("unpinned {label} (terminal still running)");
        }
        let Some(t) = snap.terminals.get(self.selected) else {
            return "pin: no pane selected".into();
        };
        if t.address.is_empty() {
            return "pin: pane has no address".into();
        }
        if let Some(i) = self.tabs.iter().position(|tab| {
            tab.pin
                .as_ref()
                .is_some_and(|p| self.pin_matches(snap, p, t))
        }) {
            self.switch_tab(i, snap);
            return format!("already pinned \u{2014} {}", self.tabs[i].name);
        }
        let pin = pin_of(snap, t);
        let label = pin_label(&pin);
        self.save_tab(snap);
        self.tabs.push(TabState::pinned(pin));
        self.active_tab = self.tabs.len() - 1;
        self.reorder_tabs();
        self.load_tab(snap);
        self.focus_pane = FocusPane::Pane;
        format!("pinned {label}")
    }
    fn tab_label(&self) -> String {
        // Follows the panes: a split tab names its pane
        // count wherever tabs are named (`main · 4 panes`).
        let count = self.split.as_ref().map_or(1, |t| t.pane_count());
        let panes = if count > 1 {
            format!(" \u{b7} {count} panes")
        } else {
            String::new()
        };
        format!(
            "tab {}/{} {}{}",
            self.active_tab + 1,
            self.tabs.len(),
            self.tabs[self.active_tab].name,
            panes
        )
    }
    /// PTY pane has keyboard focus (typing goes there).
    fn focused(&self) -> bool {
        self.focus_pane == FocusPane::Pane
    }
    /// Zoom shows exactly one surface; focus must never sit
    /// on an invisible one. Tab/Esc focus moves off the
    /// zoomed surface exit zoom instead of focusing a hidden
    /// Sidebar/Mod/Pane. (prefix+hjkl switches the zoomed
    /// split pane in place and never reaches here.)
    fn reconcile_zoom(&mut self) {
        if self.zoom.is_some_and(|z| z != self.focus_pane) {
            self.zoom = None;
        }
    }
    /// Enter: jump straight to the selected terminal's pane.
    fn focus(&mut self, count: usize) -> bool {
        if count == 0 || self.focused() {
            return false;
        }
        self.focus_pane = FocusPane::Pane;
        self.reconcile_zoom();
        true
    }
    /// Esc: back to the sidebar (or the mod pane when the
    /// sidebar is hidden - focus must never sit on an
    /// invisible pane). True if focus changed.
    #[cfg(test)]
    fn unfocus(&mut self) -> bool {
        self.unfocus_to(true, true)
    }
    /// #163: start Focus = Pane when a terminal exists,
    /// Sidebar when none (first run / machine selection).
    #[cfg(test)]
    fn start_focus(&mut self, sidebar_visible: bool, count: usize) {
        self.start_focus_pref(sidebar_visible, count, config::StartFocus::Pane, false, true);
    }
    /// #163 PR2 settings start_focus/start_locked: Sidebar
    /// start is allowed; locked only ever with Pane focus
    /// (pill shows the unlock sequence).
    fn start_focus_pref(
        &mut self,
        sidebar_visible: bool,
        count: usize,
        pref: config::StartFocus,
        start_locked: bool,
        mod_shown: bool,
    ) {
        if count > 0 && pref == config::StartFocus::Pane {
            self.focus_pane = FocusPane::Pane;
        } else if sidebar_visible {
            self.focus_pane = FocusPane::Sidebar;
        } else if count > 0 {
            self.focus_pane = FocusPane::Pane;
        } else if mod_shown {
            self.focus_pane = FocusPane::Mod;
        } else {
            // Nothing else visible: the (empty) terminal pane.
            self.focus_pane = FocusPane::Pane;
        }
        self.locked = start_locked && self.focus_pane == FocusPane::Pane;
    }
    /// #163 spatial focus, dock-aware (#195): h/l across
    /// Sidebar <-> Pane <-> right dock (mirrored for a left
    /// dock), j/k across Pane <-> bottom/top dock. A hidden
    /// or place=none mod is skipped entirely; no region in
    /// that direction = false. `dock` is the effective dock
    /// (narrow fallback already applied by geometry).
    fn focus_spatial(
        &mut self,
        dir: FocusDir,
        sidebar_visible: bool,
        count: usize,
        dock: ModDock,
    ) -> bool {
        use FocusDir::*;
        use FocusPane::*;
        let pane = count > 0;
        let next = match (dock, self.focus_pane, dir) {
            // Right dock: Sidebar | Pane | Mod.
            (ModDock::Right, Pane, Right) => Mod,
            (ModDock::Right, Mod, Left) if pane => Pane,
            (ModDock::Right, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Right, Sidebar, Right) if pane => Pane,
            (ModDock::Right, Sidebar, Right) => Mod,
            (ModDock::Right, Mod, Left) if sidebar_visible => Sidebar,
            // Left dock: Sidebar | Mod | Pane.
            (ModDock::Left, Sidebar, Right) => Mod,
            (ModDock::Left, Mod, Right) if pane => Pane,
            (ModDock::Left, Pane, Left) => Mod,
            (ModDock::Left, Mod, Left) if sidebar_visible => Sidebar,
            // Bottom dock: Pane over Mod; sidebar spans both.
            (ModDock::Bottom, Pane, Down) => Mod,
            (ModDock::Bottom, Mod, Up) if pane => Pane,
            (ModDock::Bottom, Sidebar, Right) if pane => Pane,
            (ModDock::Bottom, Sidebar, Right) => Mod,
            (ModDock::Bottom, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Bottom, Mod, Left) if sidebar_visible => Sidebar,
            // Top dock: Mod over Pane.
            (ModDock::Top, Pane, Up) => Mod,
            (ModDock::Top, Mod, Down) if pane => Pane,
            (ModDock::Top, Sidebar, Right) if pane => Pane,
            (ModDock::Top, Sidebar, Right) => Mod,
            (ModDock::Top, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Top, Mod, Left) if sidebar_visible => Sidebar,
            // Main-place mod fills the main area (layout
            // preset; its pty_pane is the Pane).
            (ModDock::Main, Pane, Left) => Mod,
            (ModDock::Main, Mod, Right) if pane => Pane,
            (ModDock::Main, Sidebar, Right) => Mod,
            (ModDock::Main, Mod, Left) if sidebar_visible => Sidebar,
            // No mod pane: Sidebar <-> Pane only.
            (ModDock::Hidden | ModDock::None, Pane, Left) if sidebar_visible => Sidebar,
            (ModDock::Hidden | ModDock::None, Sidebar, Right) if pane => Pane,
            (cur_dock, cur, _) => {
                let _ = cur_dock;
                cur
            }
        };
        let changed = next != self.focus_pane;
        self.focus_pane = next;
        self.reconcile_zoom();
        changed
    }
    fn unfocus_to(&mut self, sidebar_visible: bool, mod_shown: bool) -> bool {
        let target = if sidebar_visible {
            FocusPane::Sidebar
        } else if mod_shown {
            FocusPane::Mod
        } else {
            FocusPane::Pane
        };
        let was = self.focus_pane != target;
        self.focus_pane = target;
        self.reconcile_zoom();
        was
    }
    /// Tab / Shift-Tab: cycle the visible regions in order
    /// Sidebar -> Mod (only when docked) -> Pane. With no
    /// terminals the Pane is skipped; with the sidebar
    /// hidden it is skipped too (#163: plain Tab cycles in
    /// Sidebar/Mod only; prefix+Tab uses the same cycle).
    #[cfg(test)]
    fn cycle_focus(&mut self, forward: bool, count: usize) {
        self.cycle_focus_sidebar(forward, count, true, true)
    }
    fn cycle_focus_sidebar(
        &mut self,
        forward: bool,
        count: usize,
        sidebar_visible: bool,
        mod_shown: bool,
    ) {
        use FocusPane::*;
        let mut regions: Vec<FocusPane> = Vec::new();
        if sidebar_visible {
            regions.push(Sidebar);
        }
        if mod_shown {
            regions.push(Mod);
        }
        if count > 0 {
            regions.push(Pane);
        }
        if regions.is_empty() {
            return;
        }
        let pos = regions.iter().position(|r| *r == self.focus_pane);
        let next = match pos {
            Some(i) if forward => regions[(i + 1) % regions.len()],
            Some(i) => regions[(i + regions.len() - 1) % regions.len()],
            // Focus sat on a now-hidden region: land on the
            // first visible one instead of staying invisible.
            None => regions[0],
        };
        self.focus_pane = next;
        self.reconcile_zoom();
    }
    fn cursor_byte(&self) -> usize {
        self.input
            .char_indices()
            .nth(self.input_cursor)
            .map(|(i, _)| i)
            .unwrap_or(self.input.len())
    }
    fn clamp_cursor(&mut self) {
        self.input_cursor = self.input_cursor.min(self.input.chars().count());
    }
    fn type_char(&mut self, c: char) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            self.input.insert(at, c);
            self.input_cursor += 1;
        }
    }
    /// Bracketed paste (#84): insert pasted text into the
    /// line buffer as text, never as keys — newlines/tabs
    /// become spaces (no submit, no focus steal), other
    /// control chars are dropped. Only while the pane is
    /// focused; elsewhere the paste is refused so text
    /// cannot land in the wrong context. Returns
    /// (chars inserted, truncated) — capped so a paste
    /// bomb cannot grow the buffer without bound.
    fn paste(&mut self, text: &str) -> (usize, bool) {
        const MAX_PASTE_CHARS: usize = 16_384;
        if !self.focused() {
            return (0, false);
        }
        let mut clean = String::new();
        let mut count = 0usize;
        let mut truncated = false;
        for c in text.chars() {
            let c = match c {
                '\n' | '\r' | '\t' => ' ',
                c if c.is_control() => continue,
                c => c,
            };
            if count >= MAX_PASTE_CHARS {
                truncated = true;
                break;
            }
            clean.push(c);
            count += 1;
        }
        // Collapse the \r\n pair's double space is harmless;
        // keep the text otherwise verbatim.
        let n = count;
        self.clamp_cursor();
        let at = self.cursor_byte();
        self.input.insert_str(at, &clean);
        self.input_cursor += n;
        (n, truncated)
    }
    fn backspace(&mut self) {
        if self.focused() && self.input_cursor > 0 {
            self.clamp_cursor();
            self.input_cursor -= 1;
            let at = self.cursor_byte();
            self.input.remove(at);
        }
    }
    fn delete(&mut self) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            if at < self.input.len() {
                self.input.remove(at);
            }
        }
    }
    fn move_cursor(&mut self, delta: i32) {
        if self.focused() {
            self.clamp_cursor();
            self.input_cursor =
                (self.input_cursor as i32 + delta).clamp(0, self.input.chars().count() as i32)
                    as usize;
        }
    }
    fn cursor_home(&mut self) {
        if self.focused() {
            self.input_cursor = 0;
        }
    }
    fn cursor_end(&mut self) {
        if self.focused() {
            self.input_cursor = self.input.chars().count();
        }
    }
    /// Ctrl+U: clear the line. Ctrl+K: kill to end.
    /// Ctrl+W: delete the word before the cursor.
    fn kill_line(&mut self) {
        if self.focused() {
            self.input.clear();
            self.input_cursor = 0;
        }
    }
    fn kill_to_end(&mut self) {
        if self.focused() {
            self.clamp_cursor();
            let at = self.cursor_byte();
            self.input.truncate(at);
        }
    }
    fn delete_word_before(&mut self) {
        if !self.focused() || self.input_cursor == 0 {
            return;
        }
        self.clamp_cursor();
        let chars: Vec<char> = self.input.chars().collect();
        let mut start = self.input_cursor;
        while start > 0 && chars[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        self.input = chars[..start]
            .iter()
            .chain(chars[self.input_cursor..].iter())
            .collect();
        self.input_cursor = start;
    }
    /// send:alt-b / alt-f word motion in the draft.
    fn move_word(&mut self, forward: bool) {
        if !self.focused() {
            return;
        }
        self.clamp_cursor();
        let chars: Vec<char> = self.input.chars().collect();
        let mut i = self.input_cursor;
        if forward {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
        } else {
            while i > 0 && chars[i - 1].is_whitespace() {
                i -= 1;
            }
            while i > 0 && !chars[i - 1].is_whitespace() {
                i -= 1;
            }
        }
        self.input_cursor = i;
    }
    /// send:alt-d: delete the word after the cursor.
    fn delete_word_after(&mut self) {
        if !self.focused() {
            return;
        }
        self.clamp_cursor();
        let chars: Vec<char> = self.input.chars().collect();
        let mut end = self.input_cursor;
        while end < chars.len() && chars[end].is_whitespace() {
            end += 1;
        }
        while end < chars.len() && !chars[end].is_whitespace() {
            end += 1;
        }
        self.input = chars[..self.input_cursor]
            .iter()
            .chain(chars[end..].iter())
            .collect();
    }
    /// Enter while focused: take the buffered line (possibly
    /// empty). The caller sends it live, or echoes it in demo.
    fn submit(&mut self) -> Option<String> {
        if !self.focused() {
            return None;
        }
        self.input_cursor = 0;
        Some(std::mem::take(&mut self.input))
    }
}

/// Mouse text selection over the rendered frame. `anchor` is
/// where the left button went down, `head` where it is now (or
/// was released). A press+release on the same cell is a click
/// (button dispatch, as before); any movement is a drag-select
/// and must not trigger the button under the press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Selection {
    anchor: (u16, u16),
    head: (u16, u16),
    /// Interior of the pane the drag started in (#60):
    /// highlight/copy never cross its border. None = whole
    /// frame (unit tests / legacy paths).
    bounds: Option<ratatui::layout::Rect>,
    /// Press started in the terminal output area: copy may
    /// use the full-width-row wrap heuristic there (never
    /// in sidebar/mod/chrome, where a full row is a label).
    terminal: bool,
    /// Shift held at press inside the output area: bounds
    /// span all split panes (#350). Plain press stays in
    /// the starting pane (#304); mode latches at press.
    cross_pane: bool,
}

impl Selection {
    fn is_drag(&self) -> bool {
        // A real mouse often drifts a cell between press and
        // release; that is still a click, not a text drag.
        // Only movement beyond one cell selects text (#59).
        self.anchor.0.abs_diff(self.head.0) > 1
            || self.anchor.1.abs_diff(self.head.1) > 1
    }
    fn clamp_point(&self, pt: (u16, u16)) -> (u16, u16) {
        match self.bounds {
            Some(b) if b.width > 0 && b.height > 0 => (
                pt.0.clamp(b.x, b.x + b.width - 1),
                pt.1.clamp(b.y, b.y + b.height - 1),
            ),
            _ => pt,
        }
    }
    /// (start, end) in reading order, so dragging up/left
    /// works; both ends clamped to the starting pane (#60).
    fn ordered(&self) -> ((u16, u16), (u16, u16)) {
        let anchor = self.clamp_point(self.anchor);
        let head = self.clamp_point(self.head);
        if (anchor.1, anchor.0) <= (head.1, head.0) {
            (anchor, head)
        } else {
            (head, anchor)
        }
    }
    /// Inclusive x-range selected on row `y` of a `width`-wide
    /// frame, or None if the row is outside the selection.
    /// First/last rows are partial; middle rows are full width.
    fn row_range(&self, y: u16, width: u16) -> Option<(u16, u16)> {
        if width == 0 {
            return None;
        }
        let ((sx, sy), (ex, ey)) = self.ordered();
        if y < sy || y > ey {
            return None;
        }
        // Middle rows span the starting pane's interior,
        // not the whole frame (#60).
        let (lo, hi) = match self.bounds {
            Some(b) if b.width > 0 => (b.x, (b.x + b.width - 1).min(width - 1)),
            _ => (0, width - 1),
        };
        Some(match (y == sy, y == ey) {
            (true, true) => (sx.clamp(lo, hi), ex.clamp(lo, hi)),
            (true, false) => (sx.clamp(lo, hi), hi),
            (false, true) => (lo, ex.clamp(lo, hi)),
            (false, false) => (lo, hi),
        })
    }
}

/// Soft-wrap map for the attached pane interior, captured
/// in draw() from the same frame copy extracts from: which
/// visual rows continue onto the next row with no hard line
/// break between them. The frame buffer alone cannot tell a
/// wrapped logical line from separate lines, so without this
/// a wrapped line copies with inserted newlines that were
/// not in the original content.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SelectionWrap {
    area: ratatui::layout::Rect,
    /// One flag per row of `area`, top to bottom.
    wrapped: Vec<bool>,
}

impl SelectionWrap {
    /// Row `y` (selected through `x1`, next row selected from
    /// `next_x0`) continues onto the next row: the grid says
    /// it wraps, and the selection covers the seam. One cell
    /// of tolerance each side: selection bounds inset every
    /// border, while draw drops borderless outer edges, so
    /// bounds and grid area can differ by a column at the
    /// screen edge (and in zoom) without any grid cell
    /// between the selected spans going unselected. A
    /// selection in another pane/dock is further away than
    /// that and never joins.
    fn continues(&self, y: u16, x1: u16, next_x0: u16) -> bool {
        self.area.width > 0
            && y >= self.area.y
            && y < self.area.y + self.area.height
            && self
                .wrapped
                .get((y - self.area.y) as usize)
                .copied()
                .unwrap_or(false)
            && x1 + 1 >= self.area.x + self.area.width - 1
            && next_x0 <= self.area.x + 1
    }
}

/// Extract the selected text from a rendered buffer: symbols in
/// reading order, trailing spaces trimmed per hard line, hard
/// lines joined with `\n`. Rows the attached grid marks as
/// soft-wrapped join with no newline and no trimming, so a
/// wrapped logical line copies as the original single line.
/// The grid only knows wraps it streamed itself — attach
/// repaint and split-resize reflow lose the flags — so in a
/// terminal pane a row filled to the pane's right edge with
/// non-space, followed by a row starting non-space at the
/// left edge, also joins (the usual terminal heuristic; a
/// hard line exactly filling the pane width joins too, the
/// documented tradeoff). Sidebar/mod/chrome keep one newline
/// per visual row. Wide-char continuation cells (skip)
/// contribute nothing, so no space is invented after a wide
/// glyph.
fn selection_text(
    buffer: &ratatui::buffer::Buffer,
    sel: &Selection,
    wrap: Option<&SelectionWrap>,
    interiors: Option<&[ratatui::layout::Rect]>,
) -> String {
    let area = buffer.area;
    let ((_, sy), (_, ey)) = sel.ordered();
    // (row, x0, x1, raw text) per selected visual row.
    let mut rows: Vec<(u16, u16, u16, String)> = Vec::new();
    for y in sy..=ey.min(area.height.saturating_sub(1)) {
        let Some((x0, x1)) = sel.row_range(y, area.width) else {
            continue;
        };
        let mut line = String::new();
        if sel.cross_pane {
            // Cross-pane (#350): only pane-interior cells
            // copy — internal border columns and pane title
            // rows are not clipboard noise. Segments on one
            // visual row join with a single space; a row
            // with no selected interior cells adds nothing.
            let Some(interiors) = interiors else {
                continue;
            };
            let mut segment = String::new();
            let mut prev_x: Option<u16> = None;
            for x in x0..=x1 {
                let inside = interiors.iter().any(|r| {
                    x >= r.x && x < r.x + r.width
                        && y >= r.y && y < r.y + r.height
                });
                if !inside {
                    continue;
                }
                if prev_x.is_some_and(|px| x > px + 1) {
                    let seg = segment.trim_end();
                    if !seg.is_empty() {
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(seg);
                    }
                    segment.clear();
                }
                let cell = &buffer[(area.x + x, area.y + y)];
                if !cell.skip {
                    segment.push_str(cell.symbol());
                }
                prev_x = Some(x);
            }
            if prev_x.is_none() {
                continue;
            }
            let seg = segment.trim_end();
            if !seg.is_empty() {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(seg);
            }
        } else {
            for x in x0..=x1 {
                let cell = &buffer[(area.x + x, area.y + y)];
                if !cell.skip {
                    line.push_str(cell.symbol());
                }
            }
        }
        rows.push((y, x0, x1, line));
    }
    // Trailing blank rows are frame padding, not content;
    // a blank row in the middle is an original empty line.
    while rows
        .last()
        .is_some_and(|(_, _, _, l)| l.trim_end().is_empty())
    {
        rows.pop();
    }
    let mut text = String::new();
    for (i, (y, x0, x1, line)) in rows.iter().enumerate() {
        let next = rows.get(i + 1);
        let continues = next.is_some_and(|(ny, nx0, nx1, nline)| {
            *ny == y + 1
                && ((wrap.is_some_and(|w| w.continues(*y, *x1, *nx0))
                        && (!sel.cross_pane
                            || wrap.is_some_and(|w| {
                                *x0 >= w.area.x
                                    && *x1 < w.area.x + w.area.width
                                    && *nx0 >= w.area.x
                                    && *nx1 < w.area.x + w.area.width
                            })))
                    || (!sel.cross_pane
                        && sel.terminal
                        && sel.bounds.is_some_and(|b| {
                            b.width > 0
                                && *x1 == b.x + b.width - 1
                                && *nx0 == b.x
                        })
                        && line.chars().last().is_some_and(|c| c != ' ')
                        && nline.chars().next().is_some_and(|c| c != ' ')))
        });
        if continues {
            // Wrapped row: keep every cell exactly as drawn,
            // join straight onto the next row.
            text.push_str(line);
        } else {
            text.push_str(line.trim_end());
            if next.is_some() {
                text.push('\n');
            }
        }
    }
    text
}

/// Highlight the selection in-place (reversed video) after the
/// frame is drawn; symbols are untouched, so extraction from
/// the same buffer still yields the plain text.
fn highlight_selection(buffer: &mut ratatui::buffer::Buffer, sel: &Selection) {
    let area = buffer.area;
    let ((_, sy), (_, ey)) = sel.ordered();
    for y in sy..=ey.min(area.height.saturating_sub(1)) {
        let Some((x0, x1)) = sel.row_range(y, area.width) else {
            continue;
        };
        for x in x0..=x1 {
            buffer[(area.x + x, area.y + y)].modifier.insert(Modifier::REVERSED);
        }
    }
}

/// Minimal base64 (RFC 4648, padded) — no new dependency for
/// one OSC 52 payload.
fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

/// OSC 52 clipboard-set escape. Terminal support varies (some
/// terminals disable it, tmux needs `set-clipboard on`); the
/// status bar reports the copy, Shift+drag is the fallback.
fn osc52_copy(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64_encode(text.as_bytes()))
}

/// Copy the selection from the last rendered frame to the
/// clipboard via OSC 52. Returns the status-bar message.
/// Takes the frame buffer captured inside the draw closure:
/// after `Terminal::draw` returns, ratatui has swapped buffers
/// and `current_buffer_mut()` is the reset next frame, not the
/// one on screen.
fn copy_selection(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<Stdout>>,
    frame: Option<&ratatui::buffer::Buffer>,
    wrap: Option<&SelectionWrap>,
    interiors: Option<&[ratatui::layout::Rect]>,
    sel: &Selection,
) -> String {
    let text = frame
        .map(|b| selection_text(b, sel, wrap, interiors))
        .unwrap_or_default();
    let chars = text.chars().count();
    let backend = terminal.backend_mut();
    let _ = backend.write_all(osc52_copy(&text).as_bytes());
    let _ = backend.flush();
    format!("copied {chars} chars (OSC 52)")
}

/// Open an https URL in the default browser (validated by
/// ratatui-shell). `$HERDR_RTUI_OPEN_CMD` overrides the opener
/// (tests / headless); never goes through a shell — Windows
/// uses rundll32/FileProtocolHandler, not `cmd /C start`
/// (#87, see ratatui_shell::open_url_command).
fn open_url(url: &str) -> Result<(), String> {
    ratatui_shell::validate_open_url(url)?;
    let override_cmd = std::env::var("HERDR_RTUI_OPEN_CMD").ok();
    let (prog, args) = ratatui_shell::open_url_command(
        std::env::consts::OS,
        url,
        override_cmd.as_deref(),
    );
    let mut cmd = std::process::Command::new(prog);
    cmd.args(args);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("open browser failed: {e}"))
}

/// Copy + open the prefilled report-issue URL for this
/// session (diagnostics included, home redacted). Shared by
/// the ≡ menu item and any mod button with action
/// `report_issue` (tab-bar button removed, refs #398).
fn report_issue_effects(
    args: &Args,
    snap: &hc::Snapshot,
) -> Vec<ratatui_shell::HostEffect> {
    let home = std::env::var("HOME").ok();
    let url = report_issue_url(&report_markdown(args, snap, home.as_deref()));
    vec![
        ratatui_shell::HostEffect::CopyText(url.clone()),
        ratatui_shell::HostEffect::OpenUrl(url),
    ]
}

/// Rate limit + coalescing for `herdr.notify`: at most one
/// shown notification per window; extras are counted and
/// reported on the next admitted one, never queued to spam
/// later. Pure (clock injected) for tests.
#[derive(Default)]
struct NotifyLimiter {
    last_shown: Option<std::time::Instant>,
    coalesced: u32,
}

const NOTIFY_WINDOW: std::time::Duration = std::time::Duration::from_secs(2);

impl NotifyLimiter {
    /// Some(status) if this notification is shown now.
    fn admit(
        &mut self,
        title: &str,
        body: &str,
        now: std::time::Instant,
    ) -> Option<String> {
        if let Some(last) = self.last_shown {
            if now.duration_since(last) < NOTIFY_WINDOW {
                self.coalesced = self.coalesced.saturating_add(1);
                return None;
            }
        }
        self.last_shown = Some(now);
        let text = match (title.is_empty(), body.is_empty()) {
            (false, false) => format!("{title} — {body}"),
            (false, true) => title.to_string(),
            _ => body.to_string(),
        };
        let extra = if self.coalesced > 0 {
            format!(" (+{} coalesced)", self.coalesced)
        } else {
            String::new()
        };
        self.coalesced = 0;
        Some(format!("notify: {text}{extra}"))
    }
}

/// Bell + OSC 9 desktop notification. Mod text is stripped
/// of control characters so it cannot inject escapes.
fn osc9_notify(title: &str, body: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_string()
    };
    let (title, body) = (clean(title), clean(body));
    let text = match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}: {body}"),
        (false, true) => title,
        _ => body,
    };
    format!("\x07\x1b]9;{text}\x07")
}

/// Execute host effects queued by a mod: copy via OSC 52,
/// open https URLs, notify via status + bell/OSC 9
/// (rate-limited). Returns (status message, quit requested):
/// a mod `cx.quit()` must reach the loop at every call site,
/// never be swallowed as a status line.
fn execute_effects(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<Stdout>>,
    effects: Vec<ratatui_shell::HostEffect>,
    notify_limiter: &mut NotifyLimiter,
) -> (Option<String>, bool) {
    let mut msgs = Vec::new();
    let mut quit = false;
    for effect in effects {
        match effect {
            ratatui_shell::HostEffect::CopyText(text) => {
                let chars = text.chars().count();
                let backend = terminal.backend_mut();
                let _ = backend.write_all(osc52_copy(&text).as_bytes());
                let _ = backend.flush();
                msgs.push(format!("copied {chars} chars (OSC 52)"));
            }
            ratatui_shell::HostEffect::OpenUrl(url) => match open_url(&url) {
                Ok(()) => msgs.push("opened issue page in browser".into()),
                Err(e) => msgs.push(e),
            },
            ratatui_shell::HostEffect::Notify { title, body } => {
                if let Some(msg) = notify_limiter.admit(
                    &title,
                    &body,
                    std::time::Instant::now(),
                ) {
                    let backend = terminal.backend_mut();
                    let _ = backend
                        .write_all(osc9_notify(&title, &body).as_bytes());
                    let _ = backend.flush();
                    msgs.push(msg);
                }
            }
            // Overlay effects (#192) need the stack + mod data;
            // the TUI loop intercepts them before this runs.
            ratatui_shell::HostEffect::OpenOverlay { .. }
            | ratatui_shell::HostEffect::CloseOverlay(_) => {
                msgs.push("overlay effect outside TUI loop (dropped)".into());
            }
            ratatui_shell::HostEffect::HandoverState(state) => {
                CM_HANDOVER.store(
                    match state.as_str() {
                        "running" => 1,
                        "waiting" => 2,
                        "error" => 3,
                        _ => 0,
                    },
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
            ratatui_shell::HostEffect::Quit => quit = true,
            // CloseSelf needs the issuing session (dock vs
            // overlay id); the TUI loop intercepts it.
            ratatui_shell::HostEffect::CloseSelf => {
                msgs.push("close effect outside TUI loop (dropped)".into());
            }
            // SetBadge needs the issuing session as owner
            // (#355); the TUI loop intercepts it.
            ratatui_shell::HostEffect::SetBadge(_) => {
                msgs.push("badge effect outside TUI loop (dropped)".into());
            }
            ratatui_shell::HostEffect::RunCommand { name, .. } => {
                msgs.push(format!("{name} failed: run outside TUI loop (dropped)"));
            }
        }
    }
    (
        if msgs.is_empty() { None } else { Some(msgs.join("; ")) },
        quit,
    )
}


/// Which mod session issued a host request. Deliveries are
/// dropped when the generation no longer matches (hot
/// reload / mod switch) or the overlay closed — settling a
/// fresh session's promise with an old session's result
/// would be wrong, and the dead session's promise simply
/// never settles.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RequestTarget {
    Dock { generation: u64 },
    Overlay { id: String, generation: u64 },
}

#[derive(Clone)]
struct HostRequestJob {
    target: RequestTarget,
    request: ratatui_shell::HostRequest,
    socket: Option<PathBuf>,
    live: bool,
    /// Workdir captured at submit (selected terminal cwd,
    /// else process cwd): `herdr.worktree` derives its repo
    /// from this, never from mod-supplied params.
    workdir: Option<PathBuf>,
    /// Host worktree root (settings `worktrees.directory`,
    /// else `<rtui_home>/worktrees`; empty = unconfigured).
    worktree_root: PathBuf,
    /// herdr-cm config path (host-derived): llmComplete
    /// reads providers/budgets + api_key_env refs from it.
    llm_config_path: PathBuf,
    /// Discovered hc binary for the upstream argv form
    /// `hc(args[])` (pure B, refs #417): the same binary
    /// rtui discovery resolved, never mod-supplied.
    hc_binary: Option<PathBuf>,
    /// True for `--check` jobs: upstream check loads the
    /// mod for real, `hc(args)` included.
    checking: bool,
}

/// Worktree root for `herdr.worktree`: settings
/// `worktrees.directory` wins, else `<rtui_home>/worktrees`
/// (empty when there is no rtui home — the op then errors
/// clearly instead of writing somewhere cwd-relative).
fn worktree_root(cfg: &config::Config) -> PathBuf {
    if let Some(dir) = &cfg.worktrees_directory {
        return dir.clone();
    }
    if cfg.rtui_home.as_os_str().is_empty() {
        PathBuf::new()
    } else {
        cfg.rtui_home.join("worktrees")
    }
}

/// herdr-cm config path: $HERDR_CM_HOME, else
/// $XDG_CONFIG_HOME/herdr-cm, else ~/.config/herdr-cm.
fn llm_config_path() -> PathBuf {
    if let Some(home) = std::env::var_os("HERDR_CM_HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join("config.toml");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("herdr-cm/config.toml");
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(home).join(".config/herdr-cm/config.toml")
}

struct HostRequestDone {
    target: RequestTarget,
    id: u64,
    result: Result<String, String>,
}

/// Bounded worker pool for async host requests
/// (`herdr.hc` / `herdr.worktree` / `herdr.llmComplete` /
/// `herdr.exec`):
/// 8 workers, at most 64 submitted-not-done; excess is
/// rejected immediately (delivered as an error), never
/// queued without bound. Results return on mpsc and are
/// delivered on the TUI thread (JS is single-threaded).
struct HostRequestDispatcher {
    job_tx: std::sync::mpsc::Sender<HostRequestJob>,
    done_rx: std::sync::mpsc::Receiver<HostRequestDone>,
    outstanding: usize,
}

const HOST_REQUEST_WORKERS: usize = 8;
const HOST_REQUEST_MAX_OUTSTANDING: usize = 64;
/// Serialized hc result cap before delivery to JS.
const HC_RESULT_CAP: usize = 256 * 1024;

impl HostRequestDispatcher {
    fn new() -> Self {
        let (job_tx, job_rx) =
            std::sync::mpsc::channel::<HostRequestJob>();
        let (done_tx, done_rx) =
            std::sync::mpsc::channel::<HostRequestDone>();
        let job_rx = std::sync::Arc::new(std::sync::Mutex::new(job_rx));
        for _ in 0..HOST_REQUEST_WORKERS {
            let job_rx = job_rx.clone();
            let done_tx = done_tx.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let rx = match job_rx.lock() {
                        Ok(rx) => rx,
                        Err(_) => return,
                    };
                    match rx.recv() {
                        Ok(job) => job,
                        Err(_) => return,
                    }
                };
                let result = execute_host_request(&job);
                let _ = done_tx.send(HostRequestDone {
                    target: job.target,
                    id: job.request.id,
                    result,
                });
            });
        }
        HostRequestDispatcher {
            job_tx,
            done_rx,
            outstanding: 0,
        }
    }

    /// Queue one request. Err(done) = rejected immediately
    /// (over cap); the caller delivers it right away.
    fn submit(
        &mut self,
        target: RequestTarget,
        request: ratatui_shell::HostRequest,
        snap: &hc::Snapshot,
        workdir: Option<PathBuf>,
        worktree_root: PathBuf,
        llm_config_path: PathBuf,
        hc_binary: Option<PathBuf>,
    ) -> Result<(), HostRequestDone> {
        if self.outstanding >= HOST_REQUEST_MAX_OUTSTANDING {
            return Err(HostRequestDone {
                target,
                id: request.id,
                result: Err(format!(
                    "herdr.{}: too many host requests outstanding (max {HOST_REQUEST_MAX_OUTSTANDING})",
                    request.op
                )),
            });
        }
        let job = HostRequestJob {
            target: target.clone(),
            request,
            socket: snap.socket.clone(),
            live: snap.live,
            workdir,
            worktree_root,
            llm_config_path,
            hc_binary,
            checking: false,
        };
        let id = job.request.id;
        match self.job_tx.send(job) {
            Ok(()) => {
                self.outstanding += 1;
                Ok(())
            }
            Err(_) => Err(HostRequestDone {
                target,
                id,
                result: Err("herdr.hc: host request dispatcher stopped".into()),
            }),
        }
    }

    fn drain_done(&mut self) -> Vec<HostRequestDone> {
        let mut out = Vec::new();
        while let Ok(done) = self.done_rx.try_recv() {
            self.outstanding = self.outstanding.saturating_sub(1);
            out.push(done);
        }
        out
    }
}

/// Per-method timeout caps (ms): (default, max). A mod may
/// ask for less via opts.timeoutMs; asking for more is
/// clamped to the cap, never honoured past it.
fn hc_timeout_cap(method: &str) -> Option<(u64, u64)> {
    match method {
        "terminal.list" => Some((5_000, 5_000)),
        "terminal.read" => Some((2_000, 5_000)),
        "terminal.run" => Some((15_000, 15_000)),
        // Wait is the long pole (worker completion); the cap
        // matches herdr-cm's default total script budget.
        "terminal.wait" => Some((60_000, 300_000)),
        _ => None,
    }
}

/// Validate a typed hc request: allowlisted method only,
/// per-method param shape, unknown fields rejected (never
/// forwarded on a guess). Generic exec/run and unverified
/// methods (#71 machine.exec, network.invite.*,
/// terminal.run --on/machine) stay rejected.
fn validate_hc_request(
    params_json: &str,
) -> Result<(String, serde_json::Value, u64), String> {
    let v: serde_json::Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.hc: bad request params: {e}"))?;
    let method = v
        .get("method")
        .and_then(|m| m.as_str())
        .ok_or("herdr.hc: method is required")?
        .to_string();
    let (default_timeout, max_timeout) = hc_timeout_cap(&method)
        .ok_or_else(|| {
            format!(
                "herdr.hc({method:?}) is not allowed in herdr-rtui: typed allowlist is terminal.run, terminal.wait, terminal.read, terminal.list (unverified methods are not sent, #71)"
            )
        })?;
    let timeout_ms = v
        .get("timeout_ms")
        .and_then(|t| t.as_u64())
        .map(|t| t.clamp(1, max_timeout))
        .unwrap_or(default_timeout);
    let params = v
        .get("params")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let obj = params
        .as_object()
        .ok_or("herdr.hc: params must be an object")?;
    let reject_unknown = |allowed: &[&str]| -> Result<(), String> {
        for key in obj.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(format!(
                    "herdr.hc({method}): unknown param {key:?} rejected (allowed: {})",
                    allowed.join(", ")
                ));
            }
        }
        Ok(())
    };
    let terminal = |obj: &serde_json::Map<String, serde_json::Value>| {
        obj.get("terminal")
            .and_then(|t| t.as_str())
            .filter(|t| !t.is_empty() && t.len() <= 256)
            .map(str::to_string)
            .ok_or_else(|| {
                format!("herdr.hc({method}): params.terminal (non-empty string) is required")
            })
    };
    let string_map = |name: &str,
                      value: &serde_json::Value|
     -> Result<(), String> {
        let map = value.as_object().ok_or_else(|| {
            format!("herdr.hc({method}): params.{name} must be an object of strings")
        })?;
        if map.len() > 64 {
            return Err(format!(
                "herdr.hc({method}): params.{name} over 64 entries"
            ));
        }
        for (k, val) in map {
            if k.is_empty()
                || k.len() > 128
                || val.as_str().is_none_or(|s| s.len() > 4096)
            {
                return Err(format!(
                    "herdr.hc({method}): params.{name} entries must be short strings"
                ));
            }
        }
        Ok(())
    };
    match method.as_str() {
        "terminal.list" => reject_unknown(&[])?,
        "terminal.read" => {
            reject_unknown(&["terminal", "lines"])?;
            terminal(obj)?;
            if let Some(lines) = obj.get("lines") {
                if lines.as_u64().is_none_or(|n| n > 1000) {
                    return Err(
                        "herdr.hc(terminal.read): params.lines must be an integer 0..=1000"
                            .into(),
                    );
                }
            }
        }
        "terminal.wait" => {
            reject_unknown(&["terminal"])?;
            terminal(obj)?;
        }
        "terminal.run" => {
            // Verified shape: argv xor line, cwd/env/labels/
            // parent. `machine` (--on) is unverified (#71)
            // and rejected like any unknown field.
            reject_unknown(&["argv", "line", "cwd", "env", "labels", "parent"])?;
            match (obj.get("argv"), obj.get("line")) {
                (Some(argv), None) => {
                    let argv = argv.as_array().ok_or(
                        "herdr.hc(terminal.run): params.argv must be an array of strings",
                    )?;
                    if argv.is_empty() || argv.len() > 64 {
                        return Err(
                            "herdr.hc(terminal.run): params.argv must have 1..=64 entries"
                                .into(),
                        );
                    }
                    for arg in argv {
                        if arg.as_str().is_none_or(|s| s.len() > 4096) {
                            return Err(
                                "herdr.hc(terminal.run): params.argv entries must be strings up to 4096 chars"
                                    .into(),
                            );
                        }
                    }
                }
                (None, Some(line)) => {
                    if line.as_str().is_none_or(|s| s.is_empty() || s.len() > 8192) {
                        return Err(
                            "herdr.hc(terminal.run): params.line must be a non-empty string up to 8192 chars"
                                .into(),
                        );
                    }
                }
                _ => {
                    return Err(
                        "herdr.hc(terminal.run): exactly one of params.argv / params.line is required"
                            .into(),
                    );
                }
            }
            if let Some(cwd) = obj.get("cwd") {
                if cwd.as_str().is_none_or(|s| s.is_empty() || s.len() > 4096) {
                    return Err(
                        "herdr.hc(terminal.run): params.cwd must be a non-empty string"
                            .into(),
                    );
                }
            }
            if let Some(env) = obj.get("env") {
                string_map("env", env)?;
            }
            if let Some(labels) = obj.get("labels") {
                string_map("labels", labels)?;
            }
            if let Some(parent) = obj.get("parent") {
                if parent.as_str().is_none_or(|s| s.is_empty() || s.len() > 256) {
                    return Err(
                        "herdr.hc(terminal.run): params.parent must be a non-empty string"
                            .into(),
                    );
                }
            }
        }
        _ => unreachable!("allowlist checked above"),
    }
    Ok((method, params, timeout_ms))
}

/// Cap a serialized host-request result before delivery to
/// JS (256 KiB, hc and worktree alike). Oversize rejects,
/// never silently truncates.
fn cap_host_result(
    op: &str,
    value: &serde_json::Value,
) -> Result<String, String> {
    let json = value.to_string();
    if json.len() > HC_RESULT_CAP {
        return Err(format!(
            "herdr.{op}: result over {} KiB cap ({} bytes) — narrow the request (e.g. fewer read lines)",
            HC_RESULT_CAP / 1024,
            json.len()
        ));
    }
    Ok(json)
}

fn cap_hc_result(value: &serde_json::Value) -> Result<String, String> {
    cap_host_result("hc", value)
}

/// Execute one host request on a worker thread. Demo / no
/// socket rejects clearly; nothing is faked.
fn execute_host_request(job: &HostRequestJob) -> Result<String, String> {
    if job.request.op == "exec" {
        // Same demo/live gate as hc (also enforced in JS
        // and in exec::execute): demo never spawns. The
        // result is not put through the 256 KiB hc cap —
        // exec has its own upstream 8 MiB/stream cap.
        if !job.live {
            return Err(
                "herdr.exec is not available in demo (no live hc)"
                    .into(),
            );
        }
        let workdir = job
            .workdir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let ctx = ratatui_shell::exec::ExecContext {
            workdir,
            live: job.live,
        };
        let result =
            ratatui_shell::exec::execute(&job.request.params, &ctx)?;
        return Ok(result.to_string());
    }
    if job.request.op == "worktree" {
        // Same demo/live gate as hc (also enforced in JS and
        // in worktree::execute): demo never touches git.
        if !job.live {
            return Err(
                "herdr.worktree is not available in demo (no live hc)"
                    .into(),
            );
        }
        let workdir = job
            .workdir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let ctx = ratatui_shell::worktree::WorktreeContext {
            workdir,
            root: job.worktree_root.clone(),
            live: job.live,
        };
        let result = ratatui_shell::worktree::execute(
            &job.request.params,
            &ctx,
        )?;
        return cap_host_result("worktree", &result);
    }
    if job.request.op == "llmComplete" {
        if !job.live {
            return Err(
                "herdr.llmComplete is not available in demo (no live hc)"
                    .into(),
            );
        }
        let ctx = ratatui_shell::llm::LlmContext {
            config_path: job.llm_config_path.clone(),
            live: job.live,
        };
        let result =
            ratatui_shell::llm::execute(&job.request.params, &ctx)?;
        return cap_host_result("llmComplete", &result);
    }
    if job.request.op != "hc" {
        return Err(format!(
            "herdr.{}: unknown host request op",
            job.request.op
        ));
    }
    // Upstream argv form (pure B, refs #417): exec the
    // discovered hc binary like herdr-app; every
    // command/flag passes through. Live TUI or --check
    // (upstream check runs real); demo/snapshot never
    // reach here (JS gate + no dispatcher there).
    let argv_form = serde_json::from_str::<serde_json::Value>(
        &job.request.params,
    )
    .ok()
    .and_then(|v| v.get("argv").cloned());
    if let Some(argv) = argv_form {
        if !job.live && !job.checking {
            return Err(
                "herdr.hc is not available in demo (no live hc)".into(),
            );
        }
        let items = argv.as_array().ok_or(
            "herdr.hc(args): args must be an array of strings",
        )?;
        if items.len() > 256 {
            return Err(
                "herdr.hc(args): args over 256 entries".into(),
            );
        }
        let mut args = Vec::new();
        for item in items {
            // Upstream strings() drops non-strings; the JS
            // binding already did, host repeats it.
            if let Some(s) = item.as_str() {
                if s.len() > 16_384 || s.contains('\0') {
                    return Err(
                        "herdr.hc(args): arg over 16384 chars or contains NUL"
                            .into(),
                    );
                }
                args.push(s.to_string());
            }
        }
        let program = job.hc_binary.as_ref().ok_or(
            "cannot run hc: no hc binary found (checked hc_path, $HC_BIN, core setting, PATH + usual install dirs, beside herdr-rtui, login-shell PATH) — install hc or set hc_path/core; herdr-rtui --debug shows the trace",
        )?;
        let result = ratatui_shell::exec::execute_hc(
            program,
            &args,
            &config::user_home(),
            job.socket.as_deref(),
        )?;
        // No 256 KiB typed cap: upstream 8 MiB/stream
        // already bounded it inside execute_hc.
        return Ok(result.to_string());
    }
    let (method, params, timeout_ms) =
        validate_hc_request(&job.request.params)?;
    if !job.live {
        return Err("herdr.hc is not available in demo (no live hc)".into());
    }
    let socket = job
        .socket
        .as_ref()
        .ok_or("herdr.hc: no hc socket (demo)")?;
    #[cfg(unix)]
    {
        let result = hc::rpc_call(socket, &method, params, timeout_ms)?;
        cap_hc_result(&result)
    }
    #[cfg(not(unix))]
    {
        let _ = (method, params, timeout_ms, socket);
        Err("herdr.hc: hc Unix-socket transport not available on this platform".into())
    }
}

/// Demo-mode submit: echo the line into the terminal's simulated
/// output so interaction is visible without a live hc.
fn demo_echo(snap: &mut hc::Snapshot, selected: usize, line: &str) {
    if let Some(term) = snap.terminals.get_mut(selected) {
        term.output.push(format!("{}{line}", shell_prompt(&term.output).0));
        term.output
            .push("(demo: line not sent — no live hc)".into());
    }
}

/// Unique shell name for a new terminal (#78): shell2,
/// shell3, … skipping names/addresses already listed.
fn unique_terminal_name(snap: &hc::Snapshot) -> String {
    let taken = |name: &str| {
        snap.terminals
            .iter()
            .any(|t| t.address == name || t.label.split_whitespace().any(|w| w == name))
    };
    let mut n = snap.terminals.len() + 1;
    loop {
        let name = format!("shell{n}");
        if !taken(&name) {
            return name;
        }
        n += 1;
    }
}

/// Demo-mode new pane (#78): append a clearly-labelled demo
/// terminal and return its index. Never sent anywhere.
fn demo_new_terminal(snap: &mut hc::Snapshot) -> usize {
    let name = unique_terminal_name(snap);
    let address = format!("demo-{name}");
    snap.terminals.push(hc::Entry {
        label: format!("{name} (demo)"),
        detail: "idle (demo, new pane)".into(),
        address,
        output: vec![
            "(demo output — no live hc)".into(),
            "(new demo pane — prefix+c/v/- in demo mode)".into(),
            "$ ".into(),
        ],
        cwd: None,
        status: Some("idle".into()),
        machine: None,
        space: None,
        read_error: None,
    });
    snap.terminals.len() - 1
}

/// Split panes actually on screen, as (terminal index,
/// rect) in tree order. Invariant: the typing target
/// (selected terminal) is always visible. If selection
/// moved outside the tree (sidebar select, tab switch),
/// the selected terminal takes the whole output area and
/// the tree is kept for when selection returns to a tree
/// member — typing must never go to an invisible
/// terminal. Zooming the Pane likewise shows only the
/// focused (selected) terminal. A frame too small to give
/// every pane a bordered rect falls back to the selected
/// pane alone; the tab label still reads `main·Np`, so
/// the hidden panes are signalled, never silent, and
/// widening restores the tree. (Creating a split that
/// cannot render is refused up front: `split_refusal`.)
fn visible_panes(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
) -> Option<Vec<(usize, ratatui::layout::Rect)>> {
    if app.zoom == Some(FocusPane::Pane) {
        return None;
    }
    // Stack view (refs #351): only the expanded pane is a
    // pane rect; collapsed panes are title rows (drawn by
    // draw(), clicked via split_click_index), never resized
    // to one row in hc. selected_pane_inner therefore
    // claims exactly the expanded interior.
    if let Some(stack) = stack_layout(app, snap, output) {
        return Some(vec![stack.expanded]);
    }
    pane_rects(app, snap, output, bordered)
}

/// Tree pane rects ignoring zoom (spatial focus switches
/// the zoomed pane in place, so it needs the conceptual
/// layout). None when there is no tree, a leaf no longer
/// resolves, selection is outside the tree, or a pane
/// rect would be smaller than a bordered 3x3.
fn pane_rects(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
) -> Option<Vec<(usize, ratatui::layout::Rect)>> {
    let tree = app.split.as_ref()?;
    let selected = snap.terminals.get(app.selected)?;
    if !tree.contains(&selected.address) {
        return None;
    }
    let mut out = Vec::new();
    for (address, rect) in tree.rects(output, bordered) {
        if rect.width < 3
            || rect.height < 3
            || rect.x + rect.width > output.x + output.width
            || rect.y + rect.height > output.y + output.height
        {
            return None;
        }
        let idx = snap.terminals.iter().position(|t| t.address == address)?;
        if out.iter().any(|(i, _)| *i == idx) {
            return None;
        }
        out.push((idx, rect));
    }
    (out.len() >= 2).then_some(out)
}

/// Terminal indices of the active tab's split tree, in
/// tree order, when the selected terminal is one of them.
/// None: no tree, a leaf no longer resolves, or selection
/// is outside the tree (shown alone; typing target first).
fn stack_indices(app: &App, snap: &hc::Snapshot) -> Option<Vec<usize>> {
    let tree = app.split.as_ref()?;
    let selected = snap.terminals.get(app.selected)?;
    if !tree.contains(&selected.address) {
        return None;
    }
    let mut out = Vec::new();
    for address in tree.terminals() {
        let idx = snap.terminals.iter().position(|t| t.address == address)?;
        if out.contains(&idx) {
            return None;
        }
        out.push(idx);
    }
    (out.len() >= 2).then_some(out)
}

/// Stack view actually on screen (refs #351): toggled on
/// for this tab, selection inside its tree, not zoomed.
/// The flag alone is not enough — selection outside the
/// tree shows that terminal alone and the pill must not
/// claim Stack for it.
fn stack_active(app: &App, snap: &hc::Snapshot) -> bool {
    app.stack && app.zoom.is_none() && stack_indices(app, snap).is_some()
}

/// Stack geometry (refs #351): one-line title rows for
/// the collapsed panes on top in tree order, the selected
/// pane expanded below at full width / remaining height —
/// its top border is its title row, named once. The title block is capped at
/// half the output height; past that it windows around the
/// selected pane and the last block row is an honest
/// "+N more" row, so the expanded pane always keeps at
/// least half the height. Pure view geometry: the split
/// tree and its weights are never touched, so toggling off
/// restores the exact split.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StackLayout {
    /// Visible title rows: (terminal index, row rect).
    titles: Vec<(usize, ratatui::layout::Rect)>,
    /// "+N more" row: (row rect, hidden title count).
    more: Option<(ratatui::layout::Rect, usize)>,
    /// Expanded pane: (terminal index, rect).
    expanded: (usize, ratatui::layout::Rect),
}

fn stack_layout(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
) -> Option<StackLayout> {
    if !app.stack || app.zoom.is_some() {
        return None;
    }
    if output.width < 8 || output.height < 5 {
        return None;
    }
    let indices = stack_indices(app, snap)?;
    // Collapsed panes only: the expanded pane's own top
    // border is its title row (marker + status + name +
    // header icons) — named once, no wasted row (#351).
    let collapsed: Vec<usize> = indices
        .iter()
        .copied()
        .filter(|i| *i != app.selected)
        .collect();
    let n = collapsed.len();
    let sel_pos = indices
        .iter()
        .position(|i| *i == app.selected)?
        .min(n.saturating_sub(1));
    // Title block cap: half the pane height; expanded
    // keeps the rest (its header row included).
    let cap = ((output.height / 2) as usize).max(1).min(n);
    let (visible, more_count) = if n <= cap {
        (n, 0)
    } else {
        // One block row is the "+N more" row itself.
        (cap - 1, n - (cap - 1))
    };
    let start = sel_pos.saturating_sub(visible / 2).min(n - visible);
    let row = |dy: u16| ratatui::layout::Rect {
        x: output.x,
        y: output.y + dy,
        width: output.width,
        height: 1,
    };
    let titles = collapsed[start..start + visible]
        .iter()
        .enumerate()
        .map(|(i, idx)| (*idx, row(i as u16)))
        .collect();
    let block = visible + usize::from(more_count > 0);
    let more = (more_count > 0).then(|| (row(visible as u16), more_count));
    let expanded = (
        app.selected,
        ratatui::layout::Rect {
            x: output.x,
            y: output.y + block as u16,
            width: output.width,
            height: output.height - block as u16,
        },
    );
    Some(StackLayout {
        titles,
        more,
        expanded,
    })
}

/// Toggle stack mode for this tab (refs #351/#427),
/// returning status feedback. Defined edges: while
/// zoomed, the toggle lands in stack (zoom off, stack
/// on); a single pane flips the flag only (no title row
/// either way — it decides what `prefix+c` does next);
/// selection outside a 2+ tree names the route back
/// instead of stacking a tree the typing target is not in.
fn toggle_stack(app: &mut App, snap: &hc::Snapshot, prefix: &str) -> String {
    let count = app.split.as_ref().map_or(1, |t| t.pane_count());
    if count >= 2 && stack_indices(app, snap).is_none() {
        return format!(
            "stack: select a split pane first (click / {prefix} hjkl) \u{2014} selection is outside this tab's {count}-pane tree"
        );
    }
    if app.zoom.is_some() {
        // Zoomed (any surface): land in stack.
        app.zoom = None;
        app.stack = true;
        app.focus_pane = FocusPane::Pane;
        return format!("stack view \u{2014} {prefix} j/k cycle, {prefix} Shift+s split view");
    }
    app.stack = !app.stack;
    app.focus_pane = FocusPane::Pane;
    match (app.stack, count >= 2) {
        (true, true) => format!(
            "stack view \u{2014} {prefix} j/k cycle, click a title, {prefix} Shift+s split view"
        ),
        (true, false) => format!(
            "stack on \u{2014} {prefix} c adds a pane here, {prefix} Shift+s off"
        ),
        (false, true) => "split view \u{2014} exact split restored".into(),
        (false, false) => format!(
            "stack off \u{2014} {prefix} c new tab, {prefix} Shift+s on"
        ),
    }
}

/// Spawn routing for the new-tab/new-pane actions
/// (refs #427): `(stack_pane, is_new_tab)`. Only the
/// `prefix+c` key (`NewTabOrStackPane`) is context-
/// dependent; menu/mod `NewTab` is always a real tab and
/// `NewStackPane` is always a pane in the same tab.
fn stack_pane_route(action: &config::Action, stack_on: bool) -> (bool, bool) {
    let stack_pane = *action == config::Action::NewStackPane
        || (*action == config::Action::NewTabOrStackPane && stack_on);
    let is_new_tab = !stack_pane
        && matches!(
            action,
            config::Action::NewTab | config::Action::NewTabOrStackPane
        );
    (stack_pane, is_new_tab)
}

/// herdr.run spawn family (refs #424 + #427): does this
/// command open a real new tab? `tab.new`/`space.new` and
/// `terminal.open` without a split place always do — even
/// while the current tab is stacked; only the `prefix+c`
/// key is context-dependent. `pane.split` and split-placed
/// `terminal.open` stay in the current tab's split tree
/// (rendered as stack rows while stacked).
fn run_spawn_opens_new_tab(cmd: &str, split: bool) -> bool {
    matches!(cmd, "tab.new" | "space.new") || (cmd == "terminal.open" && !split)
}

/// Cycle the expanded pane within the stack (refs #351),
/// wrapping in tree order. Feedback names the new typing
/// target; None when stack is not active.
fn cycle_stack(app: &mut App, snap: &hc::Snapshot, forward: bool) -> Option<String> {
    if !stack_active(app, snap) {
        return None;
    }
    let indices = stack_indices(app, snap)?;
    let pos = indices.iter().position(|i| *i == app.selected)?;
    let n = indices.len();
    let next = if forward {
        (pos + 1) % n
    } else {
        (pos + n - 1) % n
    };
    app.selected = indices[next];
    app.sidebar_scroll = None;
    app.focus_pane = FocusPane::Pane;
    let address = snap
        .terminals
        .get(app.selected)
        .map(|t| t.address.clone())
        .unwrap_or_default();
    Some(format!(
        "stack {}/{} \u{2014} {address} (typing here)",
        next + 1,
        n
    ))
}

/// Spatial neighbor pane in the tree (#293): the pane
/// whose rect lies in `dir` from the selected pane,
/// nearest first, preferring perpendicular overlap.
/// None at the tree edge — caller falls through to
/// Sidebar/Mod spatial focus.
fn pane_neighbor(
    app: &App,
    snap: &hc::Snapshot,
    output: ratatui::layout::Rect,
    bordered: bool,
    dir: FocusDir,
) -> Option<usize> {
    let panes = pane_rects(app, snap, output, bordered)?;
    let cur = panes.iter().find(|(i, _)| *i == app.selected)?.1;
    let center = |r: ratatui::layout::Rect| {
        (
            r.x as i32 * 2 + r.width as i32,
            r.y as i32 * 2 + r.height as i32,
        )
    };
    let (cx, cy) = center(cur);
    let mut best: Option<(i32, i32, usize)> = None;
    for (idx, r) in panes {
        if idx == app.selected {
            continue;
        }
        let (rx, ry) = center(r);
        // Directional gap past the shared border, and
        // perpendicular center distance (doubled cells).
        let (gap, perp, overlap) = match dir {
            FocusDir::Right if r.x > cur.x && r.x >= cur.x + cur.width - 1 => (
                (r.x - (cur.x + cur.width - 1)) as i32,
                (ry - cy).abs(),
                r.y < cur.y + cur.height && cur.y < r.y + r.height,
            ),
            FocusDir::Left if r.x < cur.x && r.x + r.width - 1 <= cur.x => (
                (cur.x - (r.x + r.width - 1)) as i32,
                (ry - cy).abs(),
                r.y < cur.y + cur.height && cur.y < r.y + r.height,
            ),
            FocusDir::Down if r.y > cur.y && r.y >= cur.y + cur.height - 1 => (
                (r.y - (cur.y + cur.height - 1)) as i32,
                (rx - cx).abs(),
                r.x < cur.x + cur.width && cur.x < r.x + r.width,
            ),
            FocusDir::Up if r.y < cur.y && r.y + r.height - 1 <= cur.y => (
                (cur.y - (r.y + r.height - 1)) as i32,
                (rx - cx).abs(),
                r.x < cur.x + cur.width && cur.x < r.x + r.width,
            ),
            _ => continue,
        };
        let score = (if overlap { gap } else { gap + 1000 }, perp, idx);
        if best.is_none_or(|b| score < b) {
            best = Some(score);
        }
    }
    best.map(|(_, _, idx)| idx)
}

/// Which split sub-pane terminal (index) is at (x, y), if
/// any. Later panes win shared border lines.
fn split_click_index(
    geo: &Geometry,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    x: u16,
    y: u16,
) -> Option<usize> {
    let output = geo.output?;
    // Stack title rows (refs #351): clicking a title
    // expands + focuses that pane (the Down handler
    // selects it; the expanded pane below is the usual
    // visible_panes hit).
    if let Some(stack) = stack_layout(app, snap, output) {
        if let Some((idx, _)) = stack
            .titles
            .iter()
            .find(|(_, r)| x >= r.x && x < r.x + r.width && y == r.y)
        {
            return Some(*idx);
        }
    }
    let bordered = cfg.border_style.border_type().is_some();
    let panes = visible_panes(app, snap, output, bordered)?;
    panes
        .iter()
        .rev()
        .find(|(_, r)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
        .map(|(i, _)| *i)
}

/// Interior rect of the selected terminal's pane, matching
/// draw() exactly (zoom, dock, split, border). Attach claims
/// this size in hc, so it must be the drawn interior — a
/// mismatch makes vim/less geometry wrong by the border.
/// None when there is no output pane (main-place mod layout):
/// attach stays off there and polling + draft remains.
fn selected_pane_inner(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
    app: &App,
    snap: &hc::Snapshot,
) -> Option<ratatui::layout::Rect> {
    let strip_rows = strip_lines(snap, app, cfg).len() as u16;
    let geo = match app.zoom {
        Some(z) => zoomed_geometry_strips(frame, cfg, layout, z, strip_rows),
        None => pane_geometry_strips(frame, cfg, layout, strip_rows),
    };
    let output = geo.output?;
    let bordered = cfg.border_style.border_type().is_some();
    // Tree panes (#293) exactly as draw() lays them out:
    // the selected leaf's rect, or the whole output area
    // when zoomed / selection outside the tree / no tree /
    // frame too small (draw's selected-alone fallback).
    let area = visible_panes(app, snap, output, bordered)
        .and_then(|panes| {
            panes
                .into_iter()
                .find(|(idx, _)| *idx == app.selected)
                .map(|(_, rect)| rect)
        })
        .unwrap_or(output);
    let inner = pane_inner(area, geo.pane_area, bordered);
    (inner.width >= 10 && inner.height >= 3).then_some(inner)
}

/// Mouse bytes for the attached program when the event is
/// inside the selected pane interior and the program asked
/// for mouse reporting (#287). Shift is the local-selection
/// escape hatch (documented), never forwarded. None keeps
/// the local click/selection handling.
fn attach_mouse_bytes(
    grid: &attach::VtGrid,
    inner: ratatui::layout::Rect,
    mouse: &crossterm::event::MouseEvent,
) -> Option<Vec<u8>> {
    if mouse.modifiers.contains(KeyModifiers::SHIFT) {
        return None;
    }
    if mouse.column < inner.x
        || mouse.column >= inner.x + inner.width
        || mouse.row < inner.y
        || mouse.row >= inner.y + inner.height
    {
        return None;
    }
    attach::mouse_to_bytes(
        mouse.kind,
        mouse.modifiers,
        mouse.column - inner.x + 1,
        mouse.row - inner.y + 1,
        grid.mouse_mode(),
        grid.mouse_encoding(),
    )
}

/// Handle a mouse event for the attached pane (#287):
/// forward to the program when it enabled mouse reporting,
/// wheel scrolls VT scrollback when it did not. Returns
/// true when consumed; false keeps local click/selection
/// (incl. Shift+drag local selection, sidebar/mod clicks —
/// the visible focus route out of a full-screen program).
#[allow(clippy::too_many_arguments)]
fn attach_mouse_forward(
    state: &mut Option<(attach::AttachHandle, attach::VtGrid)>,
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
    app: &App,
    snap: &hc::Snapshot,
    mouse: &crossterm::event::MouseEvent,
) -> bool {
    if !app.focused() || state.is_none() {
        return false;
    }
    let Some(inner) = selected_pane_inner(frame, cfg, layout, app, snap) else {
        return false;
    };
    let inside = mouse.column >= inner.x
        && mouse.column < inner.x + inner.width
        && mouse.row >= inner.y
        && mouse.row < inner.y + inner.height;
    if !inside {
        return false;
    }
    let (handle, grid) = state.as_mut().unwrap();
    if let Some(bytes) = attach_mouse_bytes(grid, inner, mouse) {
        handle.send(bytes);
        return true;
    }
    match mouse.kind {
        MouseEventKind::ScrollUp => {
            grid.scroll(3);
            true
        }
        MouseEventKind::ScrollDown => {
            grid.scroll(-3);
            true
        }
        _ => false,
    }
}

/// Refresh every non-selected tree pane's output too.
fn refresh_split_output(snap: &mut hc::Snapshot, app: &App) {
    if let Some(tree) = &app.split {
        for address in tree.terminals() {
            if let Some(i) = snap.terminals.iter().position(|t| t.address == address) {
                if i != app.selected {
                    refresh_output(snap, i);
                }
            }
        }
    }
}

/// True when `output` is a real screen worth keeping, not
/// one of our own placeholder lines (#74).
fn has_last_good(output: &[String]) -> bool {
    output.iter().any(|l| {
        !l.trim().is_empty() && !l.starts_with("(terminal.read")
    })
}

/// Apply one `terminal.read` result (#74): a good read
/// replaces the screen and clears the error; an empty
/// (alt-screen) or failed read keeps the last good screen
/// and records `read_error` for the pane title — never
/// blank, never freeze. Only with no last good does the
/// placeholder line show. Returns true if anything changed.
fn apply_read_result(
    term: &mut hc::Entry,
    result: Result<Vec<String>, String>,
) -> bool {
    let before = (term.output.clone(), term.read_error.clone());
    match result {
        Ok(lines) if !lines.is_empty() => {
            term.output = lines;
            term.read_error = None;
        }
        Ok(_) => {
            term.read_error =
                Some("empty screen (alt-screen?)".into());
            if !has_last_good(&term.output) {
                term.output = vec![
                    "(terminal.read: empty screen — agent TUI may be on the alt-screen; status is in the sidebar)".into(),
                ];
            }
        }
        Err(e) => {
            if !has_last_good(&term.output) {
                term.output = vec![format!("(terminal.read failed: {e})")];
            }
            term.read_error = Some(e);
        }
    }
    (term.output.clone(), term.read_error.clone()) != before
}

/// Poll delay after `failures` consecutive read failures
/// (#74): 1 s normally, doubling to an 8 s cap, so a hung
/// agent TUI is not hammered and the UI stays responsive.
fn read_poll_delay(failures: u32) -> Duration {
    if failures == 0 {
        Duration::from_secs(1)
    } else {
        Duration::from_secs((1u64 << failures.min(3)).min(8))
    }
}

/// Fetch one terminal's output into the snapshot (sync;
/// one-shot paths: snapshot/check/selection change).
/// Live polling in the TUI loop is off-thread (#74).
/// Returns true if the output changed.
fn refresh_output(snap: &mut hc::Snapshot, selected: usize) -> bool {
    if !snap.live {
        return false;
    }
    let Some(term) = snap.terminals.get(selected) else {
        return false;
    };
    if term.address.is_empty() {
        return false;
    }
    let address = term.address.clone();
    let result = hc::read_terminal(snap, &address);
    apply_read_result(&mut snap.terminals[selected], result)
}

/// Status-bar label for the live-updates feed.
fn events_label<'a>(snap: &hc::Snapshot, feed_state: Option<&'a str>) -> &'a str {
    if !snap.live {
        "events: demo"
    } else {
        feed_state.unwrap_or("events: connecting…")
    }
}

/// `--install-mod <path|name>` (#75): print the static
/// review (#122), validate the mod loads, copy it into the
/// rtui home, and say how to run it. With `--dry-run`,
/// return after the review: no validation, no copy.
fn install_mod_cmd(args: &Args, src: &std::path::Path) -> Result<(), String> {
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
fn list_mods_cmd(args: &Args) -> Result<(), String> {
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
            },
            group.len()
        ));
        for m in group {
            out.push_str(&format!(
                "  {} entry={} dir={}{}{}{}\n",
                m.name,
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
fn debug_cmd(args: &Args) -> Result<(), String> {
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
        match std::env::var(var) {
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
fn drain_check_hc(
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

fn check(args: &Args) -> Result<(), String> {
    let mut snap = args.snapshot();
    let mut app = App::default();
    app.restore_pins(&args.cfg);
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
            let _ = writeln!(out, "  {step}. You passed --demo; re-run without it: herdr-rtui --check");
            step += 1;
        }
        if hc_binary.is_none() {
            // #90: running the TUI again cannot fix a missing
            // hc binary — say that first, not last.
            let _ = writeln!(out, "  {step}. Download hc (herdr-core): {}", hc::HC_DOWNLOAD_URL);
            let _ = writeln!(out, "     (release manifest: {})", hc::HC_MANIFEST_URL);
            let _ = writeln!(out, "     Put `hc` on PATH, beside herdr-rtui, or in ~/.local/bin,");
            let _ = writeln!(out, "     or set \"hc_path\": \"/path/to/hc\" in settings.json");
            let _ = writeln!(out, "     (or $HC_BIN, or --hc-path <path>). Without hc there");
            let _ = writeln!(out, "     is no real shell: the TUI can only show demo data.");
            step += 1;
        }
        let _ = writeln!(out, "  {step}. Just run the TUI: herdr-rtui");
        if args.cfg.auto_launch_hc {
            let _ = writeln!(out, "     Auto-launch runs 'hc run --bg --name shell $SHELL' once");
            let _ = writeln!(out, "     if no socket answers, then connects to the real terminal.");
        } else {
            let _ = writeln!(out, "     Auto-launch is disabled (auto_launch_hc/--no-auto-launch);");
            let _ = writeln!(out, "     remove that, or start hc yourself (next step).");
        }
        step += 1;
        let _ = writeln!(out, "  {step}. Check/start the core manually:");
        let _ = writeln!(out, "       hc server status");
        let _ = writeln!(out, "       hc run --bg --name shell sh");
        let _ = writeln!(out, "       hc ls");
        step += 1;
        let _ = writeln!(out, "  {step}. Socket elsewhere? Point rtui at it:");
        let _ = writeln!(out, "       HC_SOCKET=/path/to/herdr-core/default.sock herdr-rtui --check");
        let _ = writeln!(out, "     (or --socket <path>, or --session <name> if the session differs)");
        step += 1;
        let _ = writeln!(out, "  {step}. When --check says 'hc connected', run: herdr-rtui");
        let _ = writeln!(out, "     Start in Pane; prefix+Tab/hjkl focus, prefix+Esc back, prefix+q quits.");
    }
    {
        let data = herdr_data(&snap, &app, &args);
        let _ = writeln!(out, 
            "workdir: {} ({})",
            data.workdir.as_deref().unwrap_or("demo-workspace"),
            data.workdir_source
        );
    }
    let _ = writeln!(out, 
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
const ISSUES_NEW_URL: &str = "https://github.com/jshawnwang/herdr-rtui/issues/new";

/// Redact the home directory prefix to `~` so a pasted report
/// does not carry a username. Pure: home is passed in.
fn redact_home(text: &str, home: Option<&str>) -> String {
    match home.filter(|h| h.len() > 1) {
        Some(h) => text.replace(h, "~"),
        None => text.to_string(),
    }
}

/// RFC 3986 percent-encoding for query values (unreserved set
/// kept verbatim, everything else %XX over UTF-8 bytes).
fn url_encode(text: &str) -> String {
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
fn report_markdown(args: &Args, snap: &hc::Snapshot, home: Option<&str>) -> String {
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
fn report_issue_url(markdown: &str) -> String {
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
fn report_issue(args: &Args) -> Result<(), String> {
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

fn color(hex: &str) -> Color {
    // Config colors are validated at load (#84); this stays
    // panic-free for any string anyway (no byte slicing on
    // possibly-multibyte input).
    if config::valid_hex_color(hex) {
        if let Ok(v) = u32::from_str_radix(&hex[1..], 16) {
            return Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    Color::Reset
}

/// Where the enabled mod lives (#195), from its manifest
/// `place` (upstream herdr-app vocabulary). `Hidden` = no
/// mod enabled (the default frame: sidebar + terminal only).
/// `None` = mod enabled with place=none (hotkeys/overlay
/// style; no pane). `Main` = layout preset replacing the
/// main area. Left/Top dock on that side of the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModDock {
    Hidden,
    Right,
    Bottom,
    Left,
    Top,
    Main,
    None,
}

impl ModDock {
    /// Manifest place -> dock. Missing/unknown place docks
    /// right (terminal stays visible; the picker shows the
    /// declared place so an unknown value is not silent).
    fn from_place(place: Option<&str>) -> ModDock {
        match place {
            Some("bottom") => ModDock::Bottom,
            Some("left") => ModDock::Left,
            Some("top") => ModDock::Top,
            Some("main") => ModDock::Main,
            Some("none") => ModDock::None,
            _ => ModDock::Right,
        }
    }
    fn label(self) -> &'static str {
        match self {
            ModDock::Hidden => "hidden (no mod enabled)",
            ModDock::Right => "right",
            ModDock::Bottom => "bottom",
            ModDock::Left => "left",
            ModDock::Top => "top",
            ModDock::Main => "main",
            ModDock::None => "none (enabled, no pane)",
        }
    }
    /// A visible mod pane exists (Focus=Mod is reachable).
    fn shown(self) -> bool {
        matches!(
            self,
            ModDock::Right | ModDock::Bottom | ModDock::Left | ModDock::Top | ModDock::Main
        )
    }
    fn vertical(self) -> bool {
        matches!(self, ModDock::Right | ModDock::Left)
    }
}

/// Terminal minimum width: a right/left dock that would
/// leave the terminal narrower than this falls back to a
/// bottom split instead (#195 narrow fallback).
const MIN_TERMINAL_WIDTH: u16 = 40;
/// Smallest side dock worth showing; below this a side dock
/// falls back to the bottom instead of shrinking further.
const MIN_DOCK_WIDTH: u16 = 24;
/// Terminal minimum height above a bottom/top dock.
const MIN_TERMINAL_HEIGHT: u16 = 8;
/// Fallback bottom-dock height when a side dock does not fit.
const NARROW_FALLBACK_HEIGHT: u16 = 12;

/// Manifest `size` in cells. Bundled hr mods declare cells
/// (clock 32, monitor 14); upstream herdr-app declares
/// pixels (320). Values over 100 are read as pixels at
/// ~10px per cell so an upstream mod docks at a sane width
/// instead of swallowing the frame.
fn dock_size_cells(size: Option<f64>, dock: ModDock) -> u16 {
    let default = if dock.vertical() { 36 } else { 12 };
    let raw = size.filter(|v| v.is_finite() && *v > 0.0);
    let cells = match raw {
        Some(v) if v > 100.0 => (v / 10.0).round() as u16,
        Some(v) => v.round() as u16,
        None => default,
    };
    clamp_dock_size(cells, dock)
}

fn clamp_dock_size(size: u16, dock: ModDock) -> u16 {
    if dock.vertical() {
        size.clamp(16, 80)
    } else {
        size.clamp(5, 30)
    }
}

/// `{` / `}` step (#195): shrink/grow the dock by 2 columns
/// (side dock) or 1 row (bottom/top), clamped. Hidden,
/// none and main docks have no separator to resize.
fn step_dock_size(current: u16, grow: bool, dock: ModDock) -> u16 {
    let step: i32 = if dock.vertical() { 2 } else { 1 };
    let next = current as i32 + if grow { step } else { -step };
    clamp_dock_size(next.max(0) as u16, dock)
}

/// Live pane layout the user can resize with the mouse or
/// `[` `]` / `{` `}`. Seeded from config + manifest;
/// changes persist back to settings.json
/// (see Config::persist_layout).
#[derive(Debug, Clone, PartialEq, Eq)]
struct LayoutState {
    sidebar_width: u16,
    /// Enabled mod's dock (#195); Hidden = default frame.
    mod_dock: ModDock,
    /// Dock size in cells: columns for Right/Left, rows for
    /// Bottom/Top. Unused for Hidden/None/Main.
    mod_size: u16,
    /// Enabled mod's short name, for per-mod size persistence.
    mod_name: Option<String>,
}

impl LayoutState {
    /// Default frame (#195): sidebar + terminal, no mod pane.
    fn from_cfg(cfg: &config::Config) -> Self {
        LayoutState {
            sidebar_width: cfg.sidebar_width.clamp(16, 60),
            mod_dock: ModDock::Hidden,
            mod_size: 0,
            mod_name: None,
        }
    }

    /// Dock an enabled mod by manifest place/size; a saved
    /// per-mod size (`mod_sizes`) wins over the manifest.
    fn docked(cfg: &config::Config, name: &str, manifest: &config::ModInfo) -> Self {
        let dock = ModDock::from_place(manifest.place.as_deref());
        let size = cfg
            .mod_sizes
            .get(name)
            .map(|saved| clamp_dock_size(*saved, dock))
            .unwrap_or_else(|| dock_size_cells(manifest.size, dock));
        LayoutState {
            sidebar_width: cfg.sidebar_width.clamp(16, 60),
            mod_dock: dock,
            mod_size: size,
            mod_name: Some(name.to_string()),
        }
    }

    /// Close the mod pane (picker None / re-select toggle):
    /// back to the full-width terminal. The watcher stays
    /// loaded so re-opening the same mod is instant, but it
    /// is no longer enabled (no pane, no mod hotkeys).
    fn close_mod(&mut self) {
        self.mod_dock = ModDock::Hidden;
        self.mod_size = 0;
        self.mod_name = None;
    }

    fn mod_shown(&self) -> bool {
        self.mod_dock.shown()
    }

    fn dock_label(&self) -> String {
        match self.mod_dock {
            ModDock::Hidden | ModDock::None | ModDock::Main => {
                format!("{} {}", self.mod_name.as_deref().unwrap_or("-"), self.mod_dock.label())
            }
            dock => format!(
                "{} {} {} {}",
                self.mod_name.as_deref().unwrap_or("-"),
                dock.label(),
                self.mod_size,
                if dock.vertical() { "cols" } else { "rows" }
            ),
        }
    }

    /// Bring the stored size in line with what is actually
    /// drawn on this frame (geometry clamps for display).
    fn normalize(&mut self, frame_width: u16) {
        self.sidebar_width = clamp_sidebar_width(self.sidebar_width, frame_width);
    }
}

/// Sidebar drag clamp: at least 16 cells, at most 60% of the
/// frame width (tiny frames keep the 16-cell floor).
fn clamp_sidebar_width(width: u16, frame_width: u16) -> u16 {
    // At most half the frame, and leave the main pane at
    // least 24 cells when the frame can afford it, so the
    // sidebar never swallows a narrow terminal.
    let half = frame_width / 2;
    let leave_main = frame_width.saturating_sub(20);
    let max = half.min(leave_main).max(16).min(frame_width.max(16));
    width.clamp(16, max.max(16))
}

/// Keyboard sidebar step from the *effective* (drawn) width,
/// so `[` and `]` both move visibly even when the stored
/// width was clamped by a narrower frame.
fn step_sidebar_width(current: u16, delta: i32, frame_width: u16) -> u16 {
    let effective = clamp_sidebar_width(current, frame_width) as i32;
    clamp_sidebar_width((effective + delta).max(0) as u16, frame_width)
}

/// Status-bar label for the dock size.
fn dock_label(layout: &LayoutState) -> String {
    format!("mod {}", layout.dock_label())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResizeKind {
    Sidebar,
    Split,
}

/// An in-progress separator drag. `offset` is how far from
/// the separator line the pointer grabbed it (the hit area
/// has +-1 tolerance); preserving it stops the pane jumping
/// a cell on grab and makes small drags move both ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ResizeDrag {
    kind: ResizeKind,
    offset: i32,
}

fn start_resize_drag(geo: &Geometry, kind: ResizeKind, x: u16, y: u16) -> ResizeDrag {
    let (sep, pointer) = match kind {
        ResizeKind::Sidebar => (
            geo.sidebar.x + geo.sidebar.width.saturating_sub(1),
            x,
        ),
        ResizeKind::Split => match geo.dock {
            ModDock::Right => (geo.main.x, x),
            ModDock::Left => (geo.main.x + geo.main.width.saturating_sub(1), x),
            ModDock::Bottom => (geo.main.y, y),
            ModDock::Top => (geo.main.y + geo.main.height.saturating_sub(1), y),
            _ => (geo.main.y, y),
        },
    };
    ResizeDrag { kind, offset: pointer as i32 - sep as i32 }
}

/// Pane rectangles for one frame, shared by draw() and the
/// mouse hit-test so they can never disagree.
#[derive(Debug, Clone, Copy)]
struct Geometry {
    tab_bar: ratatui::layout::Rect,
    status_bar: ratatui::layout::Rect,
    /// Reserved needs-you / next-action strip rows (#398):
    /// height 0 when calm+normal, else 1-2 rows directly
    /// above the status bar; pane_area shrinks to fit.
    strips: ratatui::layout::Rect,
    pane_area: ratatui::layout::Rect,
    sidebar: ratatui::layout::Rect,
    /// Mod pane rect; zero-size when no mod pane is shown.
    main: ratatui::layout::Rect,
    /// Terminal-output pane; None only for a main-place mod
    /// (layout preset fills the main area, pty_pane inside).
    output: Option<ratatui::layout::Rect>,
    /// Effective dock after the narrow fallback, so focus,
    /// resize and hit-testing agree with what is drawn.
    dock: ModDock,
}

fn pane_geometry(
    area: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
) -> Geometry {
    pane_geometry_strips(area, cfg, layout, 0)
}

/// Geometry with `strip_rows` reserved above the status
/// bar (#398). Strips never overlay the pane: pane_area
/// (and every rect derived from it) shrinks by that many
/// rows, and only while a strip is actually showing.
fn pane_geometry_strips(
    area: ratatui::layout::Rect,
    cfg: &config::Config,
    layout: &LayoutState,
    strip_rows: u16,
) -> Geometry {
    // Keep at least a few pane rows on tiny frames.
    let strip_rows = strip_rows.min(area.height.saturating_sub(6));
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(if cfg.show_tab_bar { 1 } else { 0 }),
            Constraint::Min(1),
            Constraint::Length(strip_rows),
            Constraint::Length(if cfg.show_status_bar { 1 } else { 0 }),
        ])
        .split(area);
    let pane_area = rows[1];
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(if cfg.sidebar_visible {
            [
                Constraint::Length(clamp_sidebar_width(layout.sidebar_width, area.width)),
                Constraint::Min(1),
            ]
        } else {
            [Constraint::Length(0), Constraint::Min(1)]
        })
        .split(pane_area);
    // Connected frame: the main area overlaps the sidebar's
    // right border by one column, sharing that line.
    let bordered = cfg.border_style.border_type().is_some();
    let main_full = if bordered && cfg.sidebar_visible && cols[1].x > pane_area.x {
        ratatui::layout::Rect { x: cols[1].x - 1, width: cols[1].width + 1, ..cols[1] }
    } else {
        cols[1]
    };
    let overlap = if bordered { 1 } else { 0 };
    let zero = ratatui::layout::Rect { width: 0, height: 0, ..main_full };
    // Narrow handling (#195): a side dock first shrinks so
    // the terminal keeps MIN_TERMINAL_WIDTH; only when even
    // MIN_DOCK_WIDTH would squeeze the terminal does it fall
    // back to a bottom split. The saved size is untouched,
    // so widening the frame restores the declared split.
    let mut dock = layout.mod_dock;
    let mut size = layout.mod_size;
    if dock.vertical() {
        let fits = main_full
            .width
            .saturating_sub(MIN_TERMINAL_WIDTH)
            .saturating_add(overlap);
        if clamp_dock_size(size, dock) > fits {
            if fits >= MIN_DOCK_WIDTH {
                size = fits;
            } else if main_full.height >= MIN_TERMINAL_HEIGHT + 4 {
                dock = ModDock::Bottom;
                size = NARROW_FALLBACK_HEIGHT;
            }
        }
    }
    let (main, output) = match dock {
        ModDock::Hidden | ModDock::None => (zero, Some(main_full)),
        ModDock::Main => (main_full, None),
        ModDock::Right => {
            let w = clamp_dock_size(size, dock)
                .min(main_full.width.saturating_sub(10).max(3));
            let main = ratatui::layout::Rect {
                x: main_full.x + main_full.width - w,
                width: w,
                ..main_full
            };
            let output = ratatui::layout::Rect {
                width: main_full.width - w + overlap,
                ..main_full
            };
            (main, Some(output))
        }
        ModDock::Left => {
            let w = clamp_dock_size(size, dock)
                .min(main_full.width.saturating_sub(10).max(3));
            let main = ratatui::layout::Rect { width: w, ..main_full };
            let output = ratatui::layout::Rect {
                x: main_full.x + w - overlap,
                width: main_full.width - w + overlap,
                ..main_full
            };
            (main, Some(output))
        }
        ModDock::Bottom => {
            let h = clamp_dock_size(size, dock)
                .min(main_full.height.saturating_sub(MIN_TERMINAL_HEIGHT).max(3));
            let main = ratatui::layout::Rect {
                y: main_full.y + main_full.height - h,
                height: h,
                ..main_full
            };
            let output = ratatui::layout::Rect {
                height: main_full.height - h + overlap,
                ..main_full
            };
            (main, Some(output))
        }
        ModDock::Top => {
            let h = clamp_dock_size(size, dock)
                .min(main_full.height.saturating_sub(MIN_TERMINAL_HEIGHT).max(3));
            let main = ratatui::layout::Rect { height: h, ..main_full };
            let output = ratatui::layout::Rect {
                y: main_full.y + h - overlap,
                height: main_full.height - h + overlap,
                ..main_full
            };
            (main, Some(output))
        }
    };
    Geometry {
        tab_bar: rows[0],
        status_bar: rows[3],
        strips: rows[2],
        pane_area,
        sidebar: cols[0],
        main,
        output,
        dock,
    }
}

/// Which separator (if any) is under (x, y)? The shared
/// border line plus one cell of tolerance on the outside
/// (terminal side) only — never into the dock/sidebar
/// interior, where mod content sits flush to the border.
/// Zoom geometry: focused surface fills frame, tab bar hidden,
/// one status line kept. Pure view state — layout untouched,
/// restore is exact by construction.
fn zoomed_geometry(area: ratatui::layout::Rect, cfg: &config::Config,
                   layout: &LayoutState, zoom: FocusPane) -> Geometry {
    zoomed_geometry_strips(area, cfg, layout, zoom, 0)
}

fn zoomed_geometry_strips(area: ratatui::layout::Rect, cfg: &config::Config,
                   layout: &LayoutState, zoom: FocusPane,
                   strip_rows: u16) -> Geometry {
    let mut zcfg = cfg.clone();
    zcfg.show_tab_bar = false;
    zcfg.show_status_bar = true;
    zcfg.sidebar_visible = zoom == FocusPane::Sidebar;
    let mut zlayout = layout.clone();
    zlayout.mod_dock = if zoom == FocusPane::Mod { ModDock::Main } else { ModDock::Hidden };
    let mut geo = pane_geometry_strips(area, &zcfg, &zlayout, strip_rows);
    if zoom == FocusPane::Sidebar {
        geo.sidebar = geo.pane_area;
        geo.main = ratatui::layout::Rect { width: 0, height: 0, ..geo.pane_area };
        geo.output = None;
    }
    geo
}

fn resize_hit(geo: &Geometry, cfg: &config::Config, x: u16, y: u16) -> Option<ResizeKind> {
    // Tolerance extends only OUTSIDE the dock/sidebar
    // interior: the first inner column/row holds mod
    // content (a docked Button label starts there), and a
    // symmetric +-1 grab ate those clicks as resize drags.
    let in_pane_y = y >= geo.pane_area.y && y < geo.pane_area.y + geo.pane_area.height;
    let in_main_x = x >= geo.main.x && x < geo.main.x + geo.main.width;
    match geo.dock {
        ModDock::Right
            if (x == geo.main.x || x + 1 == geo.main.x) && in_pane_y =>
        {
            return Some(ResizeKind::Split);
        }
        ModDock::Left
            if (x == geo.main.x + geo.main.width.saturating_sub(1)
                || x == geo.main.x + geo.main.width)
                && in_pane_y =>
        {
            return Some(ResizeKind::Split);
        }
        ModDock::Bottom
            if (y == geo.main.y || y + 1 == geo.main.y) && in_main_x =>
        {
            return Some(ResizeKind::Split);
        }
        ModDock::Top
            if (y == geo.main.y + geo.main.height.saturating_sub(1)
                || y == geo.main.y + geo.main.height)
                && in_main_x =>
        {
            return Some(ResizeKind::Split);
        }
        _ => {}
    }
    if cfg.sidebar_visible && geo.sidebar.width > 0 {
        let sep = geo.sidebar.x + geo.sidebar.width - 1;
        if (x == sep || x == sep + 1) && in_pane_y {
            return Some(ResizeKind::Sidebar);
        }
    }
    None
}

/// Space a terminal belongs to (#110): its record space,
/// else its cwd folder name, else `main`. hc has no spaces
/// RPC (spaces are a herdr-app grouping), so this grouping
/// is derived honestly from what the record carries.
fn terminal_space(t: &hc::Entry) -> String {
    if let Some(sp) = &t.space {
        if !sp.trim().is_empty() {
            return sp.clone();
        }
    }
    if let Some(cwd) = &t.cwd {
        if let Some(base) = std::path::Path::new(cwd)
            .file_name()
            .map(|b| b.to_string_lossy().into_owned())
            .filter(|b| !b.is_empty())
        {
            return base;
        }
    }
    "main".to_string()
}

/// Machine-qualified space identity (refs #349): the same
/// space name on two machines is two spaces, so fold /
/// active / accordion / color keys carry both halves.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct SpaceId {
    machine: String,
    name: String,
}

impl SpaceId {
    fn new(machine: &str, name: &str) -> Self {
        SpaceId {
            machine: machine.to_string(),
            name: name.to_string(),
        }
    }
    /// `machine/name` — the mod-facing `active_space` and
    /// the `space_colors` override key form.
    fn key(&self) -> String {
        format!("{}/{}", self.machine, self.name)
    }
    /// Human label: bare name on the local machine,
    /// `machine·name` elsewhere so a status message never
    /// hides which machine a space lives on.
    fn label(&self) -> String {
        if self.machine == "local" {
            self.name.clone()
        } else {
            format!("{}\u{00b7}{}", self.machine, self.name)
        }
    }
}

/// One machine node in the sidebar hierarchy (refs #349).
#[derive(Debug, Clone, PartialEq, Eq)]
struct MachineInfo {
    /// Canonical id: `local`, else the listed machine's
    /// key (address / first label word), else the name
    /// terminals carry.
    id: String,
    label: String,
    /// Index into `snap.machines` when hc listed it;
    /// None = synthesized local / terminal-derived.
    entry: Option<usize>,
    terminals: usize,
    /// Aggregate: blocked > working > idle (None if empty).
    status: Option<String>,
    state: MachineState,
    local: bool,
}

/// Raw machine name a terminal record carries: its
/// `machine` field, else the `machine/` address prefix.
/// None = local/unknown (refs #349).
fn terminal_machine_raw(t: &hc::Entry) -> Option<String> {
    if let Some(m) = &t.machine {
        if !m.trim().is_empty() {
            return Some(m.trim().to_string());
        }
    }
    let (prefix, rest) = t.address.split_once('/')?;
    if prefix.is_empty() || rest.is_empty() {
        None
    } else {
        Some(prefix.to_string())
    }
}

fn is_local_machine_name(raw: &str) -> bool {
    matches!(raw, "local" | "this machine" | "this")
}

/// Resolve a terminal's machine to a node id: local when
/// the record names none (or a local alias), the listed
/// machine it matches (id / label / first label word),
/// else the raw name (a terminal-derived node).
fn terminal_machine_id(snap: &hc::Snapshot, t: &hc::Entry) -> String {
    let Some(raw) = terminal_machine_raw(t) else {
        return "local".to_string();
    };
    if is_local_machine_name(&raw) {
        return "local".to_string();
    }
    for m in &snap.machines {
        if machine_state(m) == MachineState::Local {
            continue;
        }
        let key = App::machine_key(m);
        if raw == key || raw == m.label || Some(raw.as_str()) == m.label.split_whitespace().next() {
            return if key.is_empty() { m.label.clone() } else { key };
        }
    }
    raw
}

fn terminal_space_id(snap: &hc::Snapshot, t: &hc::Entry) -> SpaceId {
    SpaceId {
        machine: terminal_machine_id(snap, t),
        name: terminal_space(t),
    }
}

fn status_rank(status: Option<&str>) -> u8 {
    match status {
        Some("blocked") => 3,
        Some("working" | "running") => 2,
        Some(_) => 1,
        None => 0,
    }
}

/// Machine nodes in sidebar order (refs #349): local
/// first — synthesized and labelled `local` when
/// `machine.list` is empty or lists no local machine, so
/// local panes never float without a parent — then listed
/// machines in list order (empty ones included, count 0),
/// then machines only terminals name, first-seen.
fn machine_nodes(snap: &hc::Snapshot) -> Vec<MachineInfo> {
    let local_entry = snap
        .machines
        .iter()
        .position(|m| machine_state(m) == MachineState::Local);
    let local_label = match local_entry {
        Some(i) if snap.machines[i].label != "this machine" => snap.machines[i].label.clone(),
        _ => "local".to_string(),
    };
    let mut nodes = vec![MachineInfo {
        id: "local".to_string(),
        label: local_label,
        entry: local_entry,
        terminals: 0,
        status: None,
        state: MachineState::Local,
        local: true,
    }];
    for (i, m) in snap.machines.iter().enumerate() {
        if Some(i) == local_entry {
            continue;
        }
        let key = App::machine_key(m);
        let id = if key.is_empty() { m.label.clone() } else { key };
        if nodes.iter().any(|n| n.id == id) {
            continue;
        }
        nodes.push(MachineInfo {
            id,
            label: m.label.clone(),
            entry: Some(i),
            terminals: 0,
            status: None,
            state: machine_state(m),
            local: false,
        });
    }
    for t in &snap.terminals {
        let id = terminal_machine_id(snap, t);
        if !nodes.iter().any(|n| n.id == id) {
            nodes.push(MachineInfo {
                label: id.clone(),
                id,
                entry: None,
                terminals: 0,
                status: None,
                state: MachineState::Unknown,
                local: false,
            });
        }
    }
    for t in &snap.terminals {
        let id = terminal_machine_id(snap, t);
        if let Some(node) = nodes.iter_mut().find(|n| n.id == id) {
            node.terminals += 1;
            if status_rank(t.status.as_deref()) > status_rank(node.status.as_deref()) {
                node.status = t.status.clone();
            }
        }
    }
    nodes
}

/// One space row in the left sidebar (#110, refs #349).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SpaceInfo {
    id: SpaceId,
    name: String,
    terminals: usize,
    /// Aggregate: blocked > working > idle (None if empty).
    status: Option<String>,
}

/// Spaces in hierarchy order: machine order first, then
/// first-seen within each machine. No terminals at all
/// still yields one `main` space under local, so the
/// empty frame says where a first terminal would land.
fn spaces_of(snap: &hc::Snapshot) -> Vec<SpaceInfo> {
    let mut out: Vec<SpaceInfo> = Vec::new();
    for node in machine_nodes(snap) {
        for t in &snap.terminals {
            let id = terminal_space_id(snap, t);
            if id.machine != node.id {
                continue;
            }
            let pos = match out.iter().position(|sp| sp.id == id) {
                Some(i) => i,
                None => {
                    out.push(SpaceInfo {
                        name: id.name.clone(),
                        id,
                        terminals: 0,
                        status: None,
                    });
                    out.len() - 1
                }
            };
            out[pos].terminals += 1;
            if status_rank(t.status.as_deref()) > status_rank(out[pos].status.as_deref()) {
                out[pos].status = t.status.clone();
            }
        }
    }
    if out.is_empty() {
        out.push(SpaceInfo {
            id: SpaceId::new("local", "main"),
            name: "main".into(),
            terminals: 0,
            status: None,
        });
    }
    out
}

/// One sidebar row (refs #349): machine -> spaces -> all
/// panes, one icon per line (fold marker on machine/space
/// lines, status icon on pane lines). Draw and click
/// hit-testing share this list so rows never drift apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarRow {
    Machine(usize),
    MachineDetail,
    Space(usize),
    Terminal(usize),
    /// `(no terminals)` at the given indent (2 = empty
    /// machine, 4 = empty space).
    Empty(usize),
}

fn sidebar_rows(snap: &hc::Snapshot, app: &App) -> Vec<SidebarRow> {
    let mut rows = Vec::new();
    let spaces = app.spaces(snap);
    for (mi, node) in machine_nodes(snap).iter().enumerate() {
        rows.push(SidebarRow::Machine(mi));
        if app.is_machine_folded(&node.id) {
            // Folded: count stays on the machine row;
            // spaces/panes (and detail) hidden.
            continue;
        }
        if app.selected_machine == Some(mi) {
            rows.push(SidebarRow::MachineDetail);
        }
        let machine_spaces: Vec<usize> = spaces
            .iter()
            .enumerate()
            .filter(|(_, sp)| sp.id.machine == node.id)
            .map(|(i, _)| i)
            .collect();
        if machine_spaces.is_empty() {
            rows.push(SidebarRow::Empty(2));
            continue;
        }
        for si in machine_spaces {
            let sp = &spaces[si];
            rows.push(SidebarRow::Space(si));
            if app.is_folded(&sp.id) {
                continue;
            }
            let nested: Vec<usize> = snap
                .terminals
                .iter()
                .enumerate()
                .filter(|(_, t)| terminal_space_id(snap, t) == sp.id)
                .map(|(i, _)| i)
                .collect();
            if nested.is_empty() {
                rows.push(SidebarRow::Empty(4));
            }
            rows.extend(nested.into_iter().map(SidebarRow::Terminal));
        }
    }
    rows
}

/// First row of the sidebar window: the manual wheel
/// offset when set (clamped), else windowed so the
/// selected row stays visible when there are more rows
/// than the sidebar is tall (#108, refs #311).
fn sidebar_window_start(rows: &[SidebarRow], app: &App, height: usize) -> usize {
    if height == 0 || rows.len() <= height {
        return 0;
    }
    if let Some(offset) = app.sidebar_scroll {
        return offset.min(rows.len() - height);
    }
    let selected = app
        .selected_machine
        .and_then(|m| {
            rows.iter()
                .position(|r| matches!(r, SidebarRow::Machine(i) if *i == m))
        })
        .or_else(|| {
            rows.iter()
                .position(|r| matches!(r, SidebarRow::Terminal(i) if *i == app.selected))
        })
        .unwrap_or(0);
    selected
        .saturating_sub(height / 2)
        .min(rows.len() - height)
}

fn sidebar_window<'a>(rows: &'a [SidebarRow], app: &App, height: usize) -> &'a [SidebarRow] {
    if height == 0 {
        return &[];
    }
    let start = sidebar_window_start(rows, app, height);
    &rows[start..(start + height).min(rows.len())]
}

/// Mouse wheel over the sidebar (refs #311/#104): scroll
/// the row window by `delta` rows (3 per notch at the
/// call site), clamped, without touching selection or
/// focus. Starts from the current window (auto or
/// manual) so the first notch never jumps. Returns true
/// when the offset actually changed.
fn sidebar_scroll_by(
    app: &mut App,
    snap: &hc::Snapshot,
    height: usize,
    delta: i32,
) -> bool {
    let rows = sidebar_rows(snap, app);
    if height == 0 || rows.len() <= height {
        return false;
    }
    let max_start = rows.len() - height;
    let start = sidebar_window_start(&rows, app, height);
    let next = (start as i64 + delta as i64).clamp(0, max_start as i64) as usize;
    app.sidebar_scroll = Some(next);
    next != start
}

/// Wheel event at (x, y): true when it landed on the
/// visible sidebar and scrolled it. Pane wheel
/// (scrollback / program forwarding) is handled earlier
/// and never reaches here for pane coordinates.
fn sidebar_wheel(
    app: &mut App,
    snap: &hc::Snapshot,
    geo: &Geometry,
    cfg: &config::Config,
    x: u16,
    y: u16,
    delta: i32,
) -> bool {
    if !cfg.sidebar_visible || geo.sidebar.width == 0 {
        return false;
    }
    let inside = x >= geo.sidebar.x
        && x < geo.sidebar.x + geo.sidebar.width
        && y >= geo.sidebar.y
        && y < geo.sidebar.y + geo.sidebar.height;
    inside
        && sidebar_scroll_by(app, snap, sidebar_inner_height(geo, cfg), delta)
}

fn windowed_sidebar_rows(snap: &hc::Snapshot, app: &App, height: usize) -> Vec<SidebarRow> {
    sidebar_window(&sidebar_rows(snap, app), app, height).to_vec()
}

/// Sidebar rows that fit: title row on top only; the
/// bottom row is reclaimed interior (#351), vertical
/// padding is zero (#108).
fn sidebar_inner_height(geo: &Geometry, _cfg: &config::Config) -> usize {
    geo.sidebar.height.saturating_sub(1) as usize
}

/// What a sidebar click selected (#71).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarHit {
    /// Space-row name: switch, or fold when already the
    /// shown space (refs #311 B).
    Space(usize),
    /// Space-row fold marker (`▾`/`▸` zone): toggle fold
    /// only, no switch (refs #311 A).
    SpaceMarker(usize),
    Terminal(usize),
    /// Machine-row name: select, or fold when already
    /// selected and expanded (refs #349).
    Machine(usize),
    /// Machine-row fold marker zone: toggle fold only.
    MachineMarker(usize),
}

/// Which pane a click focuses, and (sidebar only) which
/// row it selects. Output pane -> PTY focus, mod area ->
/// mod focus, sidebar terminal row -> select + PTY focus,
/// machine row -> select machine + sidebar focus (#71).
fn pane_at(
    geo: &Geometry,
    cfg: &config::Config,
    x: u16,
    y: u16,
    rows: &[SidebarRow],
) -> Option<(FocusPane, Option<SidebarHit>)> {
    let inside = |r: ratatui::layout::Rect| {
        x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
    };
    if let Some(output) = geo.output {
        if inside(output) {
            return Some((FocusPane::Pane, None));
        }
    }
    if geo.main.width > 0 && geo.main.height > 0 && inside(geo.main) {
        // Shared border lines count as the mod side (output
        // handled above, so the terminal keeps its border).
        return Some((FocusPane::Mod, None));
    }
    if cfg.sidebar_visible && geo.sidebar.width > 0 && inside(geo.sidebar) {
        // Sidebar title/border click = Sidebar focus, no
        // selection change (#287 focus route out of a
        // full-screen program when the prefix is eaten by an
        // outer multiplexer; terminal rows still select +
        // focus Pane per #68).
        if y == geo.sidebar.y {
            return Some((FocusPane::Sidebar, None));
        }
        // First sidebar row sits below the top border.
        // Padding shifts rows in draw; clicks use the same
        // inner offset (border + vertical padding is 0).
        let row = y.saturating_sub(geo.sidebar.y + 1) as usize;
        // Clicking a terminal row selects it AND focuses its
        // terminal pane, so typing works immediately (#68).
        // Clicking a machine row selects the machine (#71).
        // Clicking elsewhere keeps sidebar focus.
        // Fold-marker zones (refs #311 A/#349): machine
        // marker = first two inner cells, space marker =
        // the two cells after its 2-cell indent, where
        // draw puts `▾ `/`▸ ` — inner offset is left
        // border (only
        // when the sidebar is not flush to the screen
        // edge, refs #314) + horizontal padding, exactly
        // as `inner_area` in draw.
        let inner_x = geo.sidebar.x
            + if cfg.border_style.border_type().is_some()
                && outer_borders(geo.sidebar, geo.pane_area)
                    .contains(Borders::LEFT)
            {
                1
            } else {
                0
            }
            + cfg.padding.min(2);
        return Some(match rows.get(row) {
            Some(SidebarRow::Space(i)) if x >= inner_x + 2 && x < inner_x + 4 => {
                (FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(*i)))
            }
            Some(SidebarRow::Space(i)) => (FocusPane::Sidebar, Some(SidebarHit::Space(*i))),
            Some(SidebarRow::Terminal(i)) => (FocusPane::Pane, Some(SidebarHit::Terminal(*i))),
            Some(SidebarRow::Machine(i)) if x >= inner_x && x < inner_x + 2 => {
                (FocusPane::Sidebar, Some(SidebarHit::MachineMarker(*i)))
            }
            Some(SidebarRow::Machine(i)) => (FocusPane::Sidebar, Some(SidebarHit::Machine(*i))),
            _ => (FocusPane::Sidebar, None),
        });
    }
    None
}


/// Apply one sidebar click hit (refs #311): marker
/// toggles fold only, name switches or folds the shown
/// space, terminal/machine select. Returns (status
/// message, refresh selected output). Space hits are
/// applied on mouse Down only — the same-cell Up repeat
/// must not toggle a fold back or re-hit-test shifted
/// rows, so the Up site skips sidebar anchors entirely
/// (press already handled that cell, #59).
fn sidebar_click(
    app: &mut App,
    snap: &hc::Snapshot,
    cfg: &config::Config,
    hit: SidebarHit,
) -> (Option<String>, bool) {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let unfold_marker = match cfg.icons {
        config::IconSet::Unicode => "\u{25b8}",
        config::IconSet::Ascii => ">",
    };
    match hit {
        SidebarHit::SpaceMarker(i) => {
            let Some(sp) = app.spaces(snap).get(i).cloned() else {
                return (None, false);
            };
            match app.toggle_space_fold(snap, &sp.id) {
                Some((count, true)) => (
                    Some(format!(
                        "space {} folded ({count} terminal{} hidden \u{2014} click {unfold_marker} or l to unfold)",
                        sp.id.label(),
                        plural(count)
                    )),
                    false,
                ),
                Some((count, false)) => (
                    Some(format!(
                        "space {} unfolded ({count} terminal{})",
                        sp.id.label(),
                        plural(count)
                    )),
                    false,
                ),
                None => (None, false),
            }
        }
        SidebarHit::Space(i) => {
            let Some(sp) = app.spaces(snap).get(i).cloned() else {
                return (None, false);
            };
            match app.click_space_name(snap, &sp.id) {
                Some((count, true)) => (
                    Some(format!(
                        "space {} folded ({count} terminal{} hidden \u{2014} click {unfold_marker} or l to unfold)",
                        sp.id.label(),
                        plural(count)
                    )),
                    false,
                ),
                Some((count, false)) => (
                    Some(format!(
                        "space {} ({count} terminal{})",
                        sp.id.label(),
                        plural(count)
                    )),
                    true,
                ),
                None => (None, false),
            }
        }
        SidebarHit::Terminal(i) => {
            app.selected = i;
            // Selection mode follows the clicked row kind:
            // j/k move terminals again, not machines.
            app.selected_machine = None;
            app.sidebar_scroll = None;
            (None, true)
        }
        SidebarHit::MachineMarker(i) => {
            let Some(node) = app.machines(snap).get(i).cloned() else {
                return (None, false);
            };
            match app.toggle_machine_fold(snap, &node.id) {
                Some((count, true)) => (
                    Some(format!(
                        "machine {} folded ({count} terminal{} hidden \u{2014} click {unfold_marker} or l to unfold)",
                        node.label,
                        plural(count)
                    )),
                    false,
                ),
                Some((count, false)) => (
                    Some(format!(
                        "machine {} unfolded ({count} terminal{})",
                        node.label,
                        plural(count)
                    )),
                    false,
                ),
                None => (None, false),
            }
        }
        SidebarHit::Machine(i) => {
            let Some(node) = app.machines(snap).get(i).cloned() else {
                return (None, false);
            };
            match app.click_machine_name(snap, i) {
                Some((count, true)) => (
                    Some(format!(
                        "machine {} folded ({count} terminal{} hidden \u{2014} click {unfold_marker} or l to unfold)",
                        node.label,
                        plural(count)
                    )),
                    false,
                ),
                Some((_, false)) => (app.machine_detail(snap), false),
                None => (None, false),
            }
        }
    }
}

/// Interior rect of the pane containing (x, y), for clamping
/// a mouse selection to its starting pane (#60). Borders are
/// excluded; tab/status bars clamp to their own row. Inside
/// the terminal output area the starting pane is the split
/// sub-pane under the press (#304), resolved with the same
/// rects click-to-focus uses — later panes win shared border
/// lines, so a border press selects the pane a click focuses.
/// (bounds, cross_pane). Plain press clamps to the starting
/// split pane (#304); Shift at press inside the output area
/// spans all split panes (#350) — sidebar/mod/tab/status
/// stay excluded either way.
fn selection_bounds(
    geo: &Geometry,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    x: u16,
    y: u16,
    shift: bool,
) -> (ratatui::layout::Rect, bool) {
    let inside = |r: ratatui::layout::Rect| {
        x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height
    };
    // Stack title / "+N more" rows (refs #351): a
    // selection starting there clamps to that row — even
    // Shift+drag never leaks into collapsed panes.
    if geo.output.is_some_and(inside) {
        let output = geo.output.unwrap();
        if let Some(stack) = stack_layout(app, snap, output) {
            let title_row = stack
                .titles
                .iter()
                .map(|(_, r)| *r)
                .chain(stack.more.map(|(r, _)| r))
                .find(|r| inside(*r));
            if let Some(r) = title_row {
                return (r, false);
            }
        }
    }
    let cross_pane = shift && geo.output.is_some_and(inside);
    let pane = if cross_pane {
        geo.output.unwrap()
    } else if geo.output.is_some_and(inside) {
        let output = geo.output.unwrap();
        let bordered = cfg.border_style.border_type().is_some();
        visible_panes(app, snap, output, bordered)
            .and_then(|panes| {
                panes
                    .iter()
                    .rev()
                    .find(|(_, r)| inside(*r))
                    .map(|(_, r)| *r)
            })
            .unwrap_or(output)
    } else if geo.main.width > 0 && inside(geo.main) {
        geo.main
    } else if cfg.sidebar_visible && inside(geo.sidebar) {
        geo.sidebar
    } else if inside(geo.tab_bar) {
        return (geo.tab_bar, false);
    } else if inside(geo.status_bar) {
        return (geo.status_bar, false);
    } else {
        return (geo.pane_area, false);
    };
    (
        pane_inner(
            pane,
            geo.pane_area,
            cfg.border_style.border_type().is_some(),
        ),
        cross_pane,
    )
}

/// Pane interiors for cross-pane copy extraction (#350):
/// visible split panes inset by their borders, or the
/// whole output interior when there is no split tree.
fn cross_pane_interiors(
    geo: &Geometry,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) -> Vec<ratatui::layout::Rect> {
    let Some(output) = geo.output else {
        return Vec::new();
    };
    let bordered = cfg.border_style.border_type().is_some();
    match visible_panes(app, snap, output, bordered) {
        Some(panes) => panes
            .iter()
            .map(|(_, r)| pane_inner(*r, geo.pane_area, bordered))
            .collect(),
        None => vec![pane_inner(output, geo.pane_area, bordered)],
    }
}

/// Apply a resize drag position to the layout (live).
fn apply_resize_drag(
    layout: &mut LayoutState,
    drag: ResizeDrag,
    geo: &Geometry,
    frame: ratatui::layout::Rect,
    x: u16,
    y: u16,
) {
    // Undo the grab offset: the separator follows the
    // pointer's movement, not its absolute cell.
    let ex = (x as i32 - drag.offset).max(0) as u16;
    let ey = (y as i32 - drag.offset).max(0) as u16;
    match drag.kind {
        ResizeKind::Sidebar => {
            layout.sidebar_width =
                clamp_sidebar_width(ex.saturating_sub(geo.pane_area.x) + 1, frame.width);
        }
        ResizeKind::Split => {
            // Dock size follows the separator; the effective
            // dock (incl. narrow fallback) decides the axis.
            // Resizing a fallback bottom dock saves that
            // height for the mod (documented in user guide).
            let size = match geo.dock {
                ModDock::Right => {
                    (geo.main.x + geo.main.width).saturating_sub(ex)
                }
                ModDock::Left => ex.saturating_sub(geo.main.x) + 1,
                ModDock::Bottom => {
                    (geo.main.y + geo.main.height).saturating_sub(ey)
                }
                ModDock::Top => ey.saturating_sub(geo.main.y) + 1,
                _ => layout.mod_size,
            };
            layout.mod_size = clamp_dock_size(size, geo.dock);
            if geo.dock == ModDock::Bottom && layout.mod_dock.vertical() {
                // Narrow fallback resize: remember it as a
                // bottom height only via mod_size; widening
                // re-clamps into the side range.
                layout.mod_size = layout.mod_size.clamp(5, 30);
            }
        }
    }
}


/// One chrome status state. Normal state (live/working) is a
/// single vivid symbol; abnormal state (demo/blocked/error)
/// stays explicit. Shape always differs per state — color is
/// energy/contrast, never the only signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Live,
    Working,
    Blocked,
    Idle,
    Done,
    Demo,
    Error,
    Unknown,
}

fn status_kind(status: Option<&str>) -> Option<StatusKind> {
    match status {
        None => None,
        // Only states core actually reports (#314): blocked
        // is needs-you (amber), never folded into error.
        Some("working" | "running") => Some(StatusKind::Working),
        Some("blocked") => Some(StatusKind::Blocked),
        Some("idle") => Some(StatusKind::Idle),
        Some("done") => Some(StatusKind::Done),
        Some("live") => Some(StatusKind::Live),
        Some("error" | "failed") => Some(StatusKind::Error),
        Some(_) => Some(StatusKind::Unknown),
    }
}

fn status_symbol(kind: StatusKind, icons: config::IconSet) -> &'static str {
    use config::IconSet::{Ascii, Unicode};
    match (kind, icons) {
        (StatusKind::Live | StatusKind::Working, Unicode) => "\u{25cf}",
        (StatusKind::Live | StatusKind::Working, Ascii) => "*",
        (StatusKind::Idle | StatusKind::Demo, Unicode) => "\u{25cb}",
        (StatusKind::Idle | StatusKind::Demo, Ascii) => "o",
        (StatusKind::Done, Unicode) => "\u{2713}",
        (StatusKind::Done, Ascii) => "+",
        (StatusKind::Blocked, _) => "!",
        (StatusKind::Error, Unicode) => "\u{00d7}",
        (StatusKind::Error, Ascii) => "x",
        (StatusKind::Unknown, _) => "?",
    }
}

/// Vivid semantic symbol colors (dark/light variants): the
/// bundled accents are muted blue-grey, so live/working use a
/// success green to read alive against dim idle/demo. None =
/// palette dim. Contrast vs every bundled theme is asserted
/// in tests; whole theme palettes are untouched.
fn status_color_hex(kind: StatusKind, light: bool) -> Option<&'static str> {
    match (kind, light) {
        (StatusKind::Live | StatusKind::Working, false) => Some("#3ddc84"),
        (StatusKind::Live | StatusKind::Working, true) => Some("#0a7d33"),
        (StatusKind::Blocked, false) => Some("#ffb020"),
        (StatusKind::Blocked, true) => Some("#9a6200"),
        (StatusKind::Error, false) => Some("#ff5c5c"),
        (StatusKind::Error, true) => Some("#c81e1e"),
        (StatusKind::Done, false) => Some("#2ea36b"),
        (StatusKind::Done, true) => Some("#0a7d33"),
        (StatusKind::Idle | StatusKind::Demo | StatusKind::Unknown, _) => None,
    }
}

fn palette_is_light(cfg: &config::Config) -> bool {
    // Relative luminance of the theme background.
    let bg = &cfg.palette.background;
    if !config::valid_hex_color(bg) {
        return false;
    }
    let v = u32::from_str_radix(&bg[1..], 16).unwrap_or(0);
    let lin = |c: u32| {
        let c = c as f32 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255) > 0.5
}

fn status_style(kind: StatusKind, cfg: &config::Config) -> Style {
    match status_color_hex(kind, palette_is_light(cfg)) {
        Some(hex) => Style::default().fg(color(hex)).add_modifier(Modifier::BOLD),
        None => Style::default().fg(color(&cfg.palette.dim)),
    }
}

fn status_span(kind: StatusKind, cfg: &config::Config) -> Span<'static> {
    Span::styled(status_symbol(kind, cfg.icons), status_style(kind, cfg))
}

/// Plain status word paired with the icon+color wherever
/// there is room (#314); tight slots keep icon+color only.
/// Same word in sidebar, pane title, and status bar.
fn status_word(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Live => "live",
        StatusKind::Working => "working",
        StatusKind::Blocked => "blocked",
        StatusKind::Idle => "idle",
        StatusKind::Done => "done",
        StatusKind::Demo => "demo",
        StatusKind::Error => "error",
        StatusKind::Unknown => "unknown",
    }
}

/// Sidebar word policy (space audit 5): only working /
/// blocked (needs-you) keep their word in the sidebar;
/// live/idle/done/error/unknown/demo are icon+color only
/// there. Pane title and status bar keep the word.
fn sidebar_word_allowed(kind: StatusKind) -> bool {
    matches!(kind, StatusKind::Working | StatusKind::Blocked)
}

/// Machine/space count label (space audit 6): `(n)` only
/// when folded — expanded rows already list their panes,
/// so the count is redundant; folded rows keep it because
/// the panes are hidden.
fn count_label(name: &str, count: usize, folded: bool) -> String {
    if folded {
        format!("{name} ({count})")
    } else {
        name.to_string()
    }
}

/// herdr-cm (CodeMode) bottom-status indicator: a fixed
/// 3-cell slot (`CM` + one status symbol) at the right edge
/// of the status bar, always reserved so on/off never shifts
/// the rest of the bar. TUI space is expensive — no words,
/// color + shape carry the state. Job counts are not
/// host-visible, so none are shown (never faked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CmState {
    /// herdr-cm mod not enabled: dim `CM○` (`CMo` ascii).
    Off,
    /// Enabled, hc live, idle: foreground `CM○` (`CMo`
    /// ascii) — brighter than Off's dim, so idle-on and
    /// off are distinguishable.
    On,
    /// Enabled but hc not live (demo/no hc — jobs cannot
    /// run): yellow `CM!`.
    Blocked,
    /// Enabled and the mod session last errored: red `CM×`
    /// (`CMx` ascii).
    Error,
    /// Handover subagent running: green `CM●`
    /// (`CM*` ascii).
    HandoverRunning,
    /// Handed back, waiting human input: yellow `CM⇅`
    /// (`CMv` ascii; `CM^v` would break the 3-cell slot).
    HandoverWaiting,
}

/// Host-visible handover hint set by the mod through
/// `herdr.handoverState(...)`: 0 idle, 1 running,
/// 2 waiting human. Display only, never faked: only the
/// mod's explicit call moves it.
static CM_HANDOVER: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0);

fn cm_state(active: bool, mod_error: bool, hc_live: bool) -> CmState {
    cm_state_handover(
        active,
        mod_error,
        hc_live,
        CM_HANDOVER.load(std::sync::atomic::Ordering::Relaxed),
    )
}

fn cm_state_handover(
    active: bool,
    mod_error: bool,
    hc_live: bool,
    handover: u8,
) -> CmState {
    match (active, mod_error, hc_live, handover) {
        (false, _, _, _) => CmState::Off,
        (true, true, _, _) | (true, _, _, 3) => CmState::Error,
        (true, false, false, _) => CmState::Blocked,
        (true, false, true, 1) => CmState::HandoverRunning,
        (true, false, true, 2) => CmState::HandoverWaiting,
        (true, false, true, _) => CmState::On,
    }
}

/// Whether herdr-cm is the enabled mod: docked (any place,
/// incl. place=none and the persisted default, which docks
/// at startup) under its own name, or open as an overlay.
/// A merely loaded watcher (picker None / re-select off)
/// does not count.
/// Human input acknowledges a waiting handover: yellow
/// `CM⇅` clears to idle. Running/error are untouched.
fn cm_acknowledge() {
    let _ = CM_HANDOVER.compare_exchange(
        2,
        0,
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
    );
}

fn cm_active(
    dock_hidden: bool,
    layout_mod_name: Option<&str>,
    watcher_name: &str,
    overlay_names: &[String],
) -> bool {
    let is_cm = |name: &str| {
        config::mod_name_is(name.strip_suffix(" (embedded)").unwrap_or(name), "herdr-cm")
    };
    let docked_cm = !dock_hidden
        && (layout_mod_name.is_some_and(is_cm) || is_cm(watcher_name));
    docked_cm || overlay_names.iter().any(|n| is_cm(n))
}

/// The 3-cell indicator text for a state + icon set.
fn cm_indicator(state: CmState, icons: config::IconSet) -> String {
    // Hint semantics: green CM● running, yellow CM⇅
    // waiting human input, dim CM○ off/idle, red CM×
    // error (CM! blocked/no-hc kept). Same 3-cell slot;
    // ascii CM* / CMv / CMo / CMx.
    match (state, icons) {
        (CmState::HandoverWaiting, config::IconSet::Unicode) =>
            "CM⇅".into(),
        (CmState::HandoverWaiting, config::IconSet::Ascii) =>
            "CMv".into(),
        _ => {
            let kind = match state {
                CmState::Off | CmState::On => StatusKind::Idle,
                CmState::HandoverRunning => StatusKind::Live,
                CmState::Blocked => StatusKind::Blocked,
                CmState::Error => StatusKind::Error,
                CmState::HandoverWaiting => StatusKind::Blocked,
            };
            format!("CM{}", status_symbol(kind, icons))
        }
    }
}

fn cm_style(state: CmState, cfg: &config::Config) -> Style {
    if state == CmState::On {
        // Idle-on: foreground, not dim (dim = off).
        return Style::default()
            .fg(color(&cfg.palette.foreground))
            .add_modifier(Modifier::BOLD);
    }
    let kind = match state {
        CmState::Off | CmState::On => StatusKind::Idle,
        CmState::HandoverRunning => StatusKind::Live,
        CmState::Blocked | CmState::HandoverWaiting => StatusKind::Blocked,
        CmState::Error => StatusKind::Error,
    };
    status_style(kind, cfg)
}

/// Mod status-bar badge (refs #355): `setBadge(text)` from
/// a mod, shown left of the chrome icons so the icons and
/// the CM slot never shift — the badge eats detail text
/// (lowest priority) instead. Width cap in cells; wider
/// text truncates (documented, no ellipsis: it is an icon,
/// not a sentence).
const BADGE_MAX_CELLS: usize = 4;

/// Sanitize badge text: control chars (incl. newlines)
/// stripped, ends trimmed, capped at `BADGE_MAX_CELLS`
/// display cells (width-aware: CJK/emoji count 2, a char
/// that would overflow the cap is dropped). Empty after
/// cleaning = clear (`None`). Never panics on bad input.
fn sanitize_badge(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut used = 0usize;
    for c in text.chars() {
        if c.is_control() {
            continue;
        }
        let w = char_width(c);
        if used + w > BADGE_MAX_CELLS {
            continue;
        }
        used += w;
        out.push(c);
    }
    let out = out.trim().to_string();
    (!out.is_empty()).then_some(out)
}

/// Badge text as displayed under the icon set: ascii mode
/// maps known semantic glyphs to their ascii equivalents
/// (same table as `status_symbol` / chrome glyphs);
/// arbitrary mod text passes through as-is — the mod's
/// responsibility, documented in the user guide.
fn badge_display(text: &str, icons: config::IconSet) -> String {
    if icons == config::IconSet::Unicode {
        return text.to_string();
    }
    text.chars()
        .map(|c| match c {
            '\u{25cf}' => '*',
            '\u{25cb}' => 'o',
            '\u{2713}' => '+',
            '\u{00d7}' => 'x',
            '\u{21c5}' => 'v',
            '\u{25c6}' => 'M',
            '\u{25c0}' => '<',
            '\u{25b6}' => '>',
            '\u{2261}' => '=',
            '\u{2197}' => '^',
            other => other,
        })
        .collect()
}

/// Semantic kind for a whole-badge glyph: `!` amber
/// (blocked/needs-you), `×` red, `●`/`✓` green,
/// `○` dim, `⇅` amber. Anything else (a count, a
/// letter, arbitrary text) gets badge styling instead.
fn badge_kind(text: &str) -> Option<StatusKind> {
    match text {
        "!" | "\u{21c5}" => Some(StatusKind::Blocked),
        "\u{00d7}" => Some(StatusKind::Error),
        "\u{25cf}" => Some(StatusKind::Live),
        "\u{2713}" => Some(StatusKind::Done),
        "\u{25cb}" => Some(StatusKind::Idle),
        _ => None,
    }
}

/// Resting badge style on the chrome background: semantic
/// color for known glyphs, accent pill otherwise.
fn badge_style(text: &str, cfg: &config::Config) -> Style {
    match badge_kind(text) {
        Some(kind) => status_style(kind, cfg),
        None => {
            let accent = color(&cfg.palette.accent);
            Style::default()
                .fg(fg_on(accent))
                .bg(accent)
                .add_modifier(Modifier::BOLD)
        }
    }
}

/// Badge slot geometry for a status bar of `width` cells:
/// `(x_offset_from_bar_left, cells, display_text)`. The
/// badge sits one space left of the chrome icon cluster
/// (or of the CM slot when the cluster is off/narrow), so
/// essential chrome never moves. `None` when there is no
/// badge or the bar is too narrow to keep the mode pill
/// readable (the ≡ menu row still names it then).
fn badge_layout(
    cfg: &config::Config,
    app: &App,
    width: u16,
) -> Option<(usize, usize, String)> {
    let badge = app.badge.as_ref()?;
    if width < 20 {
        return None;
    }
    let display = badge_display(&badge.text, cfg.icons);
    let cells = display_width(&display);
    let icons = status_icon_span(cfg, width);
    // CM slot (3) + icon cluster + badge + one gap space.
    let x = (width as usize).checked_sub(3 + icons + cells + 1)?;
    if x < 12 {
        return None;
    }
    Some((x, cells, display))
}

/// Whether the badge owner is still alive: dock owner =
/// dock shown under the same mod name with no mod error;
/// overlay owner = that overlay still open, no error.
/// Closing/switching/erroring the owner clears the badge;
/// another mod closing never touches it (refs #355).
fn badge_owner_alive(
    badge: &ModBadge,
    dock_hidden: bool,
    dock_mod_name: Option<&str>,
    dock_error: bool,
    overlays: &[(String, bool)],
) -> bool {
    match &badge.owner {
        BadgeOwner::Dock => {
            !dock_hidden
                && !dock_error
                && dock_mod_name
                    .map_or(true, |name| name == badge.mod_name)
        }
        BadgeOwner::Overlay(id) => overlays
            .iter()
            .any(|(oid, error)| oid == id && !error),
    }
}

/// What clicking the badge does, decided purely so the
/// mouse/menu dispatch stays a thin shell (refs #355).
#[derive(Debug, PartialEq, Eq)]
enum BadgeClick {
    /// Focus the docked mod pane.
    FocusDock,
    /// Raise this overlay to the top.
    RaiseOverlay(String),
    /// Owner has no pane to focus (place=none) or is gone;
    /// the string is the honest status feedback.
    Feedback(String),
}

fn badge_click(
    badge: &ModBadge,
    dock_hidden: bool,
    dock_shown: bool,
    overlay_open: bool,
    prefix: &str,
) -> BadgeClick {
    match &badge.owner {
        BadgeOwner::Dock if dock_shown => BadgeClick::FocusDock,
        BadgeOwner::Dock if !dock_hidden => BadgeClick::Feedback(
            format!(
                "{} badge: mod has no pane (place none) \u{2014} {prefix} m picker",
                badge.mod_name
            ),
        ),
        BadgeOwner::Overlay(id) if overlay_open => {
            BadgeClick::RaiseOverlay(id.clone())
        }
        _ => BadgeClick::Feedback(format!(
            "{} badge: mod closed \u{2014} {prefix} m picker",
            badge.mod_name
        )),
    }
}

/// Hover/menu hint for the badge: names the mod, the
/// badge, and the owner's registered hotkey if it has one.
fn badge_hint(badge: &ModBadge, cfg: &config::Config) -> String {
    let display = badge_display(&badge.text, cfg.icons);
    match &badge.hotkey {
        Some(hotkey) => format!(
            "{} badge {display} \u{00b7} click opens \u{00b7} {hotkey}",
            badge.mod_name
        ),
        None => format!(
            "{} badge {display} \u{00b7} click opens",
            badge.mod_name
        ),
    }
}

/// Registered hotkey spec as the user presses it:
/// `prefix+.` -> `Ctrl+B .` (configured prefix named).
fn pretty_mod_hotkey(spec: &str, cfg: &config::Config) -> String {
    match spec.strip_prefix("prefix+") {
        Some(rest) => format!("{} {rest}", prefix_label(&cfg.prefix)),
        None => spec.to_string(),
    }
}

/// hc `terminal.keys` name for a key event, when one exists.
/// Recovery keys (enter/esc/tab/arrows/ctrl+c) and, in locked
/// mode, plain chars go to the program through this — a
/// paste-guard TUI that swallows the Enter after a
/// `terminal.send` paste can still be submitted/interrupted.
fn hc_key_name(key: &crossterm::event::KeyEvent) -> Option<String> {
    use crossterm::event::{KeyCode, KeyModifiers};
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    Some(match key.code {
        KeyCode::Enter => "enter".into(),
        KeyCode::Esc => "esc".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::BackTab => "shift+tab".into(),
        KeyCode::Backspace => "backspace".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pageup".into(),
        KeyCode::PageDown => "pagedown".into(),
        KeyCode::Char(' ') if !ctrl => "space".into(),
        KeyCode::Char(c) if ctrl => format!("ctrl+{}", c.to_ascii_lowercase()),
        KeyCode::Char(c) => c.to_string(),
        _ => return None,
    })
}

/// Send named keys to the selected terminal off-thread;
/// returns the status-bar feedback. Demo/no-socket is honest:
/// keys are not delivered and the feedback says so.
fn dispatch_program_keys(
    snap: &hc::Snapshot,
    app: &App,
    keys: Vec<String>,
    tx: &std::sync::mpsc::Sender<String>,
) -> String {
    if let Some(pin) = app.pin_unavailable(snap) {
        return format!(
            "{}\u{b7}{} unavailable \u{2014} {} not delivered",
            pin.machine,
            pin.name,
            keys.join("+")
        );
    }
    if !snap.live {
        return format!("{} not delivered (demo)", keys.join("+"));
    }
    let (Some(socket), Some(address)) = (snap.socket.clone(), app.selected_address(snap))
    else {
        return format!("{} not delivered (no hc socket)", keys.join("+"));
    };
    let label = keys.join("+");
    let sent_label = label.clone();
    let tx = tx.clone();
    std::thread::spawn(move || {
        let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        let msg = match hc::send_keys(&socket, &address, &refs) {
            Ok(()) => format!("sent {sent_label} to {address}"),
            Err(e) => format!("keys failed: {e}"),
        };
        let _ = tx.send(msg);
    });
    format!("sending {label}…")
}

/// Sidebar terminal row text, name-first: the address
/// prefix and detail never eat the name. Detail appears
/// only when it fits whole; a hash-like name token is
/// shortened to 8 chars + …. No `@machine` suffix — the
/// hierarchy line above already names the machine
/// (refs #349, one icon per line).
fn terminal_row_text(t: &hc::Entry, budget: usize) -> String {
    let name = t
        .label
        .strip_prefix(&format!("{} ", t.address))
        .unwrap_or(&t.label);
    let name = name
        .split_whitespace()
        .map(|w| {
            if w.len() >= 16 && w.chars().all(|c| c.is_ascii_hexdigit()) {
                format!("{}…", &w[..8])
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let detail_restates = t.status.as_deref().is_some_and(|st| {
        t.detail == st
            || t.detail.starts_with(&format!("{st} "))
            || t.detail.starts_with(&format!("{st}("))
    });
    let mut text = name;
    if !t.detail.is_empty()
        && !detail_restates
        && t.machine.as_deref() != Some(t.detail.as_str())
        && display_width(&text) + 1 + display_width(&t.detail) <= budget
    {
        text = format!("{text} {}", t.detail);
    }
    text
}

/// Sidebar row with a colored status symbol: prefix + symbol
/// + ellipsized rest, total never over `width` cells, so a
/// long label can hide neither the symbol nor the border.
fn sidebar_status_line(
    prefix: &str,
    kind: Option<StatusKind>,
    rest: &str,
    width: usize,
    style: Style,
    cfg: &config::Config,
) -> Line<'static> {
    let Some(kind) = kind else {
        let text = ellipsize(&format!("{prefix}{rest}"), width);
        // Selected row: highlight fills the full inner width
        // (no > marker; fill + bold is the cue).
        let text = if style.bg.is_some() {
            format!("{text:<width$}", width = width)
        } else {
            text
        };
        return Line::from(Span::styled(text, style));
    };
    let budget = width.saturating_sub(display_width(prefix) + 2);
    let mut sym = status_span(kind, cfg);
    if let Some(bg) = style.bg {
        sym.style = sym.style.bg(bg);
    }
    // Icon+color+word where the word fits whole (#314)
    // and the kind earns a sidebar word (working/blocked
    // only); otherwise icon+color only, name ellipsized.
    let word = status_word(kind);
    let show_word = sidebar_word_allowed(kind)
        && display_width(rest) + 1 + display_width(word) <= budget;
    let mut spans = vec![
        Span::styled(prefix.to_string(), style),
        sym,
        Span::styled(format!(" {}", ellipsize(rest, budget)), style),
    ];
    if show_word {
        let mut w = Span::styled(format!(" {word}"), status_style(kind, cfg));
        if let Some(bg) = style.bg {
            w.style = w.style.bg(bg);
        }
        spans.push(w);
    }
    if let Some(bg) = style.bg {
        let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
        if used < width {
            spans.push(Span::styled(
                " ".repeat(width - used),
                Style::default().bg(bg),
            ));
        }
    }
    Line::from(spans)
}

/// Machine reachability for the hierarchy row (refs
/// #349): identity color normally, dim/red when
/// unreachable — state overrides identity honestly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MachineState {
    Connected,
    Unreachable,
    Unknown,
    Local,
}

fn machine_state(m: &hc::Entry) -> MachineState {
    let text = format!(
        "{} {}",
        m.status.as_deref().unwrap_or_default(),
        m.detail
    )
    .to_ascii_lowercase();
    if m.label == "this machine"
        || m.label == "local"
        || text.split_whitespace().any(|w| w == "local")
    {
        MachineState::Local
    } else if text.contains("unreachable")
        || text.contains("offline")
        || text.contains("disconnected")
        || text.contains("unconnected")
        || text.contains("not connected")
    {
        MachineState::Unreachable
    } else if text.contains("connected")
        || text.contains("online")
        || text.contains("reachable")
        || text.contains("live")
    {
        MachineState::Connected
    } else {
        MachineState::Unknown
    }
}

/// Fold marker, the one icon on a machine/space line
/// (refs #349): `▾` expanded, `▸` folded; ascii `v`/`>`.
fn fold_marker(folded: bool, cfg: &config::Config) -> &'static str {
    match (cfg.icons, folded) {
        (config::IconSet::Unicode, false) => "\u{25be} ",
        (config::IconSet::Unicode, true) => "\u{25b8} ",
        (config::IconSet::Ascii, false) => "v ",
        (config::IconSet::Ascii, true) => "> ",
    }
}

/// `▾ label` / folded `▸ label (count)` — one icon (the fold marker), color
/// does the rest (refs #349): marker + name in the
/// machine's deterministic identity color; unreachable
/// goes dim with a red marker honestly; a needs-you pane
/// inside turns the marker amber (status wins over
/// identity, folded rows still signal). Selected row
/// keeps the full-width fill + bold.
fn machine_row_line(
    node: &MachineInfo,
    folded: bool,
    width: usize,
    style: Style,
    cfg: &config::Config,
) -> Line<'static> {
    let identity = machine_color_hex(&node.id, cfg)
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.foreground));
    let needs_you = node.status.as_deref() == Some("blocked");
    let marker_style =
        if style.bg.is_some() && !needs_you && node.state != MachineState::Unreachable {
            style
        } else if node.state == MachineState::Unreachable {
            status_style(StatusKind::Error, cfg)
        } else if needs_you {
            status_style(StatusKind::Blocked, cfg)
        } else {
            Style::default().fg(identity).add_modifier(Modifier::BOLD)
        };
    let mut marker_style = marker_style;
    if let Some(bg) = style.bg {
        marker_style = marker_style.bg(bg);
    }
    let name_style = if style.bg.is_some() {
        style
    } else if node.state == MachineState::Unreachable {
        Style::default().fg(color(&cfg.palette.dim))
    } else {
        Style::default().fg(identity).add_modifier(Modifier::BOLD)
    };
    let budget = width.saturating_sub(2);
    let mut spans = vec![
        Span::styled(fold_marker(folded, cfg), marker_style),
        Span::styled(
            ellipsize(&count_label(&node.label, node.terminals, folded), budget),
            name_style,
        ),
    ];
    if let Some(bg) = style.bg {
        let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
        if used < width {
            spans.push(Span::styled(
                " ".repeat(width - used),
                Style::default().bg(bg),
            ));
        }
    }
    Line::from(spans)
}

/// `  ▾ name` / folded `  ▸ name (count)` — one icon (the fold marker),
/// indented under its machine (refs #349). Name in the
/// space's identity color (machine+space keyed), active
/// bold; marker takes the aggregate status color when
/// something inside is blocked/working, else identity.
fn space_row_line(
    sp: &SpaceInfo,
    folded: bool,
    active: bool,
    width: usize,
    cfg: &config::Config,
) -> Line<'static> {
    let identity = space_color_hex_id(&sp.id, cfg)
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.accent));
    let name_style = if active {
        Style::default().fg(identity).add_modifier(Modifier::BOLD)
    } else if cfg.space_color {
        Style::default().fg(identity)
    } else {
        Style::default().fg(color(&cfg.palette.foreground))
    };
    let marker_style = match status_kind(sp.status.as_deref()) {
        Some(kind @ (StatusKind::Blocked | StatusKind::Working)) => status_style(kind, cfg),
        _ => name_style,
    };
    let budget = width.saturating_sub(4);
    Line::from(vec![
        Span::styled("  ", name_style),
        Span::styled(fold_marker(folded, cfg), marker_style),
        Span::styled(
            ellipsize(&count_label(&sp.name, sp.terminals, folded), budget),
            name_style,
        ),
    ])
}

/// Curated per-space identity hues (dark/light variants),
/// contrast-checked against bundled themes in tests. Identity
/// color only: state symbols keep their state color+shape.
const SPACE_HUES_DARK: [&str; 8] = [
    "#2dd4bf", "#60a5fa", "#a78bfa", "#f472b6",
    "#fb923c", "#facc15", "#a3e635", "#22d3ee",
];
const SPACE_HUES_LIGHT: [&str; 8] = [
    "#0f766e", "#2563eb", "#7c3aed", "#db2777",
    "#ea580c", "#a16207", "#4d7c0f", "#0891b2",
];

/// Stable FNV-1a hash: same space name, same hue, every
/// session and machine. No randomness, no animation.
fn space_hue_index(name: &str) -> usize {
    let mut hash: u32 = 0x811c_9dc5;
    for b in name.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    // Splitmix-style finalizer: plain FNV low bits collide
    // for similar names (herdr-rtui vs scratch both yellow).
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x7feb_352d);
    hash ^= hash >> 15;
    (hash % 8) as usize
}

fn space_color_hex(name: &str, cfg: &config::Config) -> Option<String> {
    if !cfg.space_color {
        return None;
    }
    if let Some(hex) = cfg.space_colors.get(name) {
        return Some(hex.clone());
    }
    let hues = if palette_is_light(cfg) {
        SPACE_HUES_LIGHT
    } else {
        SPACE_HUES_DARK
    };
    Some(hues[space_hue_index(name)].to_string())
}

/// Space identity color keyed machine+space (refs
/// #349): `space_colors` overrides match `machine/name`
/// first, then the bare name (existing settings keep
/// working); the hash seed is the qualified key, so the
/// same space name on two machines differs.
fn space_color_hex_id(id: &SpaceId, cfg: &config::Config) -> Option<String> {
    if !cfg.space_color {
        return None;
    }
    if let Some(hex) = cfg
        .space_colors
        .get(&id.key())
        .or_else(|| cfg.space_colors.get(&id.name))
    {
        return Some(hex.clone());
    }
    let hues = if palette_is_light(cfg) {
        SPACE_HUES_LIGHT
    } else {
        SPACE_HUES_DARK
    };
    Some(hues[space_hue_index(&id.key())].to_string())
}

/// Machine identity color (refs #349): same curated
/// palette and `space_color` on/off switch as spaces,
/// seeded `machine:<id>` so a machine and a same-named
/// space do not collide. Same machine, same color,
/// every session; theme-aware dark/light variants.
fn machine_color_hex(id: &str, cfg: &config::Config) -> Option<String> {
    if !cfg.space_color {
        return None;
    }
    let hues = if palette_is_light(cfg) {
        SPACE_HUES_LIGHT
    } else {
        SPACE_HUES_DARK
    };
    Some(hues[space_hue_index(&format!("machine:{id}"))].to_string())
}

/// Identity color of the shown space, or the theme accent
/// when space colors are off / no space is shown. Hue only —
/// geometry never depends on this.
fn current_space_color(app: &App, snap: &hc::Snapshot, cfg: &config::Config) -> Color {
    app.shown_space(snap)
        .and_then(|id| space_color_hex_id(&id, cfg))
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.accent))
}

/// Readable text color on a filled identity surface, by
/// luminance of the fill.
fn fg_on(fill: Color) -> Color {
    match fill {
        Color::Rgb(r, g, b) => {
            let lum = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
            if lum > 140.0 {
                Color::Rgb(0x17, 0x19, 0x1d)
            } else {
                Color::Rgb(0xff, 0xff, 0xff)
            }
        }
        _ => Color::Reset,
    }
}

/// Tab labels (#97): `╭ 1 main ╮` active, `  2 shell4  `
/// inactive — same width either way so click regions are
/// stable. Names ellipsized; numbering matches prefix+1..9.
/// A tab showing a split tree carries a `·Np` suffix
/// (N panes, e.g. `main·4p`) that follows the panes:
/// present while split, gone after `prefix+x` closes the
/// last split pane. The active tab's tree lives in
/// `app.split`; inactive tabs keep theirs in `TabState`.
/// Full pin label/fill only when pin
/// tab active AND its pane selected AND focus Pane.
/// Sidebar/mod focus = folded, no fill (#406).
fn pin_focused_full(app: &App, i: usize, snap: Option<&hc::Snapshot>) -> bool {
    i == app.active_tab
        && app.focus_pane == FocusPane::Pane
        && snap.is_some_and(|snap| {
            app.tabs[i].pin.as_ref().is_some_and(|pin| {
                snap.terminals.get(app.selected)
                    .is_some_and(|t| app.pin_matches(snap, pin, t))
            })
        })
}

/// Tab identity label source: a pin, main (anchored
/// right, no "main" label), or another tab — all read
/// host\u{b7}pane (refs #409 variant 2). A non-pin tab's
/// pane is its selected terminal (live selection while
/// active, saved address while inactive).
fn tab_identity(app: &App, i: usize, snap: Option<&hc::Snapshot>) -> Option<config::PinnedTab> {
    let t = &app.tabs[i];
    if let Some(pin) = &t.pin {
        return Some(pin.clone());
    }
    let snap = snap?;
    let term = if i == app.active_tab {
        snap.terminals.get(app.selected)
    } else {
        t.selected_address.as_ref().and_then(|a| {
            snap.terminals.iter().find(|x| &x.address == a)
        })
    }?;
    Some(pin_of(snap, term))
}

/// Full identity label/fill only while focused:
/// pin as above; main active + Pane focus.
fn tab_focused_full(app: &App, i: usize, snap: Option<&hc::Snapshot>) -> bool {
    if app.tabs[i].pin.is_some() {
        pin_focused_full(app, i, snap)
    } else {
        i == app.active_tab
            && app.focus_pane == FocusPane::Pane
            && tab_identity(app, i, snap).is_some()
    }
}

fn tab_labels(app: &App) -> Vec<String> {
    tab_labels_snap(app, None)
}

fn tab_labels_snap(app: &App, snap: Option<&hc::Snapshot>) -> Vec<String> {
    app.tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let count = if i == app.active_tab {
                app.split.as_ref().map_or(1, |tree| tree.pane_count())
            } else {
                t.split.as_ref().map_or(1, |tree| tree.pane_count())
            };
            let suffix = if count > 1 {
                format!("\u{b7}{count}p")
            } else {
                String::new()
            };
            let identity = tab_identity(app, i, snap);
            let focused = tab_focused_full(app, i, snap);
            let folded = identity.is_some() && !focused;
            let number = tab_number(app, i);
            if folded {
                // `1lc`: number+host1+pane1, no spaces,
                // no x. Main folds to `lc` (no number).
                let id = identity.as_ref().unwrap();
                return match number {
                    Some(n) => format!("{n}{}{suffix}", pin_folded_label(id)),
                    None => format!("{}{suffix}", pin_folded_label(id)),
                };
            }
            let base = match &identity {
                Some(id) => pin_label(id),
                None => t.name.clone(),
            };
            let name = format!("{}{}", ellipsize(&base, 14), suffix);
            // Focused full: `╭ 1 local·claude ╮` (x is
            // chrome-stamped over the trailing space);
            // main focused: `╭ local·t3 ╮`, no number.
            // Active-but-unfocused identity tabs already
            // returned folded above; a non-identity active
            // tab keeps the caps.
            if i == app.active_tab {
                match number {
                    Some(n) => format!("\u{256d} {n} {name} \u{256e}"),
                    None => format!("\u{256d} {name} \u{256e}"),
                }
            } else {
                match number {
                    Some(n) => format!("  {n} {name}  "),
                    None => format!("  {name}  "),
                }
            }
        })
        .collect()
}

/// Brand in the tab bar: glyph-only `>_ ` (3 cells) while
/// tabs exist — space is expensive, the wordmark earns its
/// cells only in the no-tab state, where nothing else
/// claims the row. Draw and tab click regions share this.
fn brand_text(has_tabs: bool) -> &'static str {
    if has_tabs { ">_ " } else { ">_ herdr-rtui " }
}

fn brand_width(has_tabs: bool) -> usize {
    display_width(brand_text(has_tabs))
}

/// Click regions (x_start, x_end_exclusive, tab index) for
/// the tab bar, shared by draw and mouse hit-test. Tabs
/// that would run into the right live/demo marker are
/// windowed around active.
fn tab_regions(width: u16, app: &App, right_len: usize) -> Vec<(u16, u16, usize)> {
    tab_regions_snap(width, app, right_len, None)
}

fn tab_regions_snap(width: u16, app: &App, right_len: usize, snap: Option<&hc::Snapshot>) -> Vec<(u16, u16, usize)> {
    let labels = tab_labels_snap(app, snap);
    let brand = brand_width(!app.tabs.is_empty());
    // Main anchors most right, just left beside the
    // live/demo marker (one gap cell), whatever the
    // left tabs do (refs #409 variant 2).
    let main_idx = (0..app.tabs.len()).rev().find(|&i| is_main_tab(app, i));
    let main_region = main_idx.map(|i| {
        let w = display_width(&labels[i]);
        let x1 = (width as usize).saturating_sub(right_len + 1);
        let x0 = x1.saturating_sub(w).max(brand);
        (x0 as u16, x1 as u16, i)
    });
    let left_end = main_region
        .map(|(x0, _, _)| (x0 as usize).saturating_sub(2))
        .unwrap_or_else(|| (width as usize).saturating_sub(right_len + 1));
    let left: Vec<usize> = (0..app.tabs.len())
        .filter(|&i| Some(i) != main_idx)
        .collect();
    let total_from = |from: usize| -> usize {
        brand + left[from..]
            .iter()
            .map(|&i| display_width(&labels[i]) + 1)
            .sum::<usize>()
    };
    let mut start = 0usize;
    while start < left.len()
        && left[start] != app.active_tab
        && total_from(start) > left_end
    {
        start += 1;
    }
    let mut regions = Vec::new();
    let mut x = brand;
    for &i in &left[start..] {
        let w = display_width(&labels[i]);
        if x + w > left_end && i != app.active_tab {
            break;
        }
        regions.push((x as u16, (x + w) as u16, i));
        x += w + 1;
    }
    if let Some(region) = main_region {
        regions.push(region);
    }
    regions
}

fn tab_at(width: u16, app: &App, right_len: usize, x: u16) -> Option<usize> {
    tab_at_snap(width, app, right_len, x, None)
}

fn tab_at_snap(width: u16, app: &App, right_len: usize, x: u16, snap: Option<&hc::Snapshot>) -> Option<usize> {
    tab_regions_snap(width, app, right_len, snap)
        .into_iter()
        .find(|(a, b, _)| x >= *a && x < *b)
        .map(|(_, _, i)| i)
}

/// Needs-you inbox + next-action strips (refs #398,
/// space audit 7+9): rows reserved above the status bar
/// only while someone is blocked or the state is
/// abnormal/empty; calm+normal earns no cells.

/// Indices of blocked (needs-you) terminals.
fn blocked_indices(snap: &hc::Snapshot) -> Vec<usize> {
    snap.terminals
        .iter()
        .enumerate()
        .filter(|(_, t)| t.status.as_deref() == Some("blocked"))
        .map(|(i, _)| i)
        .collect()
}

/// Needs-you strip text: only built when someone is blocked.
fn needs_you_strip(snap: &hc::Snapshot, cfg: &config::Config) -> Option<String> {
    let blocked = blocked_indices(snap);
    if blocked.is_empty() {
        return None;
    }
    let names: Vec<String> = blocked
        .iter()
        .map(|&i| {
            let t = &snap.terminals[i];
            let name = t
                .label
                .strip_prefix(&format!("{} ", t.address))
                .unwrap_or(&t.label);
            match &t.machine {
                Some(m) => format!("{m}\u{b7}{name}"),
                None => name.to_string(),
            }
        })
        .collect();
    // `!` matches the sidebar blocked icon in both icon
    // sets (one icon, no new glyph to learn).
    let _ = cfg;
    Some(format!(
        "! {} need{} you: {} \u{2014} Alt+\u{2193} next \u{b7} Alt+\u{2191} prev \u{b7} click next",
        blocked.len(),
        if blocked.len() == 1 { "s" } else { "" },
        names.join(", ")
    ))
}

/// One next-action line for abnormal/empty state,
/// None when everything is normal (earns no cells).
fn next_action_line(snap: &hc::Snapshot, app: &App, cfg: &config::Config) -> Option<String> {
    let ascii = cfg.icons == config::IconSet::Ascii;
    if snap.hc_missing {
        return Some(format!(
            "{} no hc \u{2014} install hc or set hc_path, r refresh, --check diagnoses",
            if ascii { "x" } else { "\u{d7}" }
        ));
    }
    if let Some(node) = app
        .machines(snap)
        .into_iter()
        .find(|n| n.state == MachineState::Unreachable)
    {
        return Some(format!(
            "{} {} unreachable \u{2014} check hc/network there, r refresh",
            if ascii { "x" } else { "\u{d7}" },
            node.label
        ));
    }
    if snap.live && snap.terminals.is_empty() {
        return Some(format!(
            "{} no panes \u{2014} Enter in sidebar spawns a shell",
            if ascii { "o" } else { "\u{25cb}" }
        ));
    }
    if let Some(sp) = app.spaces(snap).into_iter().find(|sp| sp.terminals == 0) {
        return Some(format!(
            "{} {}\u{b7}{} empty \u{2014} Enter on the space spawns a shell there",
            if ascii { "o" } else { "\u{25cb}" },
            sp.id.machine,
            sp.id.name
        ));
    }
    None
}

/// Strip rows for this frame: (text, is_needs_you).
/// Needs-you first, next-action second; empty when calm.
fn strip_lines(
    snap: &hc::Snapshot,
    app: &App,
    cfg: &config::Config,
) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    if let Some(text) = needs_you_strip(snap, cfg) {
        out.push((text, true));
    }
    if let Some(text) = next_action_line(snap, app, cfg) {
        out.push((text, false));
    }
    out
}

/// True when (x, y) is on the needs-you strip row: click
/// jumps to the next blocked pane (mouse parity for
/// Alt+Down). Independent of click_bar: the strip is
/// content, not chrome symbols.
fn needs_you_strip_at(geo: &Geometry, snap: &hc::Snapshot, x: u16, y: u16) -> bool {
    geo.strips.height > 0
        && y == geo.strips.y
        && x >= geo.strips.x
        && x < geo.strips.x + geo.strips.width
        && !blocked_indices(snap).is_empty()
}

/// Jump: next/prev blocked index from `selected`,
/// wrapping; None when nobody is blocked.
/// Alt+Shift+1..9 digit: terminals send shifted symbol
/// (!@#...) or digit+SHIFT; accept both.
/// Alt+1..9 (no shift): switch tab by displayed
/// number; pins left, other tabs, main unnumbered
/// anchored right beside the live/demo marker.
fn alt_digit(key: &crossterm::event::KeyEvent) -> Option<usize> {
    if !key.modifiers.contains(KeyModifiers::ALT)
        || key.modifiers.contains(KeyModifiers::SHIFT) {
        return None;
    }
    let crossterm::event::KeyCode::Char(c) = key.code else { return None };
    ('1'..='9').contains(&c).then(|| c as usize - '1' as usize)
}

fn alt_shift_digit(key: &crossterm::event::KeyEvent) -> Option<usize> {
    if !key.modifiers.contains(KeyModifiers::ALT) {
        return None;
    }
    let crossterm::event::KeyCode::Char(c) = key.code else { return None };
    if let Some(i) = "!@#$%^&*(".find(c) {
        return Some(i);
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) && ('1'..='9').contains(&c) {
        return Some(c as usize - '1' as usize);
    }
    None
}

fn blocked_jump(snap: &hc::Snapshot, selected: usize, dir: i32) -> Option<usize> {
    let blocked = blocked_indices(snap);
    if blocked.is_empty() {
        return None;
    }
    if dir > 0 {
        Some(
            *blocked
                .iter()
                .find(|&&i| i > selected)
                .unwrap_or(&blocked[0]),
        )
    } else {
        Some(
            *blocked
                .iter()
                .rev()
                .find(|&&i| i < selected)
                .unwrap_or(blocked.last().unwrap()),
        )
    }
}

/// Right-end state marker: live is the expected default, so a
/// single vivid symbol; demo / no-hc are abnormal and keep
/// their word so demo never looks real.
fn tab_bar_right(snap: &hc::Snapshot, cfg: &config::Config) -> String {
    if snap.live && snap.stale {
        format!("{} stale ", status_symbol(StatusKind::Demo, cfg.icons))
    } else if snap.live {
        format!("{} ", status_symbol(StatusKind::Live, cfg.icons))
    } else if snap.hc_missing {
        format!("{} no hc ", status_symbol(StatusKind::Demo, cfg.icons))
    } else {
        format!("{} demo ", status_symbol(StatusKind::Demo, cfg.icons))
    }
}

/// Cells reserved at the tab bar's right end: the
/// live/demo marker only. The Report issue tab button was
/// removed (refs #398, space audit 4: 13 cells @100);
/// report stays in the ≡ menu, `--report-issue`, and
/// the report-issue mod.
fn tab_bar_right_len(snap: &hc::Snapshot, cfg: &config::Config) -> usize {
    display_width(&tab_bar_right(snap, cfg))
}

/// Zellij-style top tab bar (#97 real tabs): brand, rounded
/// accent active tab, dim inactive tabs — click a tab or
/// prefix+n/p/1..9 to switch, `+` new tab, prefix+x
/// close. Live/demo marker at the right.
/// Blend a colour toward another (host fill muted for
/// folded tabs so focused full fill still wins).
fn blend_color(a: Color, b: Color, keep_a: f32) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let mix = |x: u8, y: u8| {
                (x as f32 * keep_a + y as f32 * (1.0 - keep_a)).round() as u8
            };
            Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
        }
        _ => a,
    }
}

fn draw_tab_bar(
    f: &mut Frame,
    area: ratatui::layout::Rect,
    snap: &hc::Snapshot,
    cfg: &config::Config,
    app: &App,
    layout: &LayoutState,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let chrome = color(&cfg.palette.chrome);
    let space = current_space_color(app, snap, cfg);
    let dim = Style::default().fg(color(&cfg.palette.dim)).bg(chrome);
    let right = tab_bar_right(snap, cfg);
    let right_len = tab_bar_right_len(snap, cfg);
    let labels = tab_labels_snap(app, Some(snap));
    let regions = tab_regions_snap(area.width, app, right_len, Some(snap));
    let brand = brand_text(!app.tabs.is_empty());
    let mut spans = vec![Span::styled(
        brand,
        Style::default().fg(space).bg(chrome).add_modifier(Modifier::BOLD),
    )];
    let mut used = brand_width(!app.tabs.is_empty());
    for (x0, _x1, i) in &regions {
        let gap = (*x0 as usize).saturating_sub(used);
        if gap > 0 {
            spans.push(Span::styled(" ".repeat(gap), Style::default().bg(chrome)));
            used += gap;
        }
        let label = &labels[*i];
        // Host group colour fill per host (refs #409
        // variant 2): every identity tab fills in its
        // host colour — focused full + bold + caps,
        // folded `1lc` muted fill, active-folded full
        // fill bold. Status colour fg when the pane
        // needs you / is gone.
        let pin = tab_identity(app, *i, Some(snap));
        let host_tint = pin.as_ref().and_then(|p| {
            machine_color_hex(&p.machine, cfg).map(|hex| color(&hex))
        });
        let focused = tab_focused_full(app, *i, Some(snap));
        if pin.is_some() && !focused {
            let host = host_tint.unwrap_or(space);
            let active = *i == app.active_tab;
            let fill = if active {
                host
            } else {
                blend_color(host, chrome, 0.45)
            };
            let status_fg = pin.as_ref().and_then(|p| {
                match snap.terminals.iter().find(|t| app.pin_matches(snap, p, t)) {
                    None => status_style(StatusKind::Error, cfg).fg,
                    Some(t) => match status_kind(t.status.as_deref()) {
                        Some(k @ (StatusKind::Blocked | StatusKind::Error)) => {
                            status_style(k, cfg).fg
                        }
                        _ => None,
                    },
                }
            });
            let mut style = Style::default()
                .fg(status_fg.unwrap_or_else(|| fg_on(fill)))
                .bg(fill);
            if active || status_fg.is_some() {
                style = style.add_modifier(Modifier::BOLD);
            }
            spans.push(Span::styled(label.clone(), style));
        } else if *i == app.active_tab {
            // Rounded caps + fill in the host colour
            // (space colour for non-identity tabs).
            let inner: String = label.chars().skip(1).take(label.chars().count() - 2).collect();
            let fill = host_tint.unwrap_or(space);
            spans.push(Span::styled("\u{256d}", Style::default().fg(fill).bg(chrome)));
            spans.push(Span::styled(
                inner,
                Style::default()
                    .fg(fg_on(fill))
                    .bg(fill)
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled("\u{256e}", Style::default().fg(fill).bg(chrome)));
        } else {
            spans.push(Span::styled(label.clone(), dim));
        }
        used += display_width(label);
    }
    let pad = (area.width as usize).saturating_sub(used + right_len);
    spans.push(Span::styled(" ".repeat(pad), Style::default().bg(chrome)));
    let kind = if snap.live && !snap.stale { StatusKind::Live } else { StatusKind::Demo };
    let mut sym = status_span(kind, cfg);
    sym.style = sym.style.bg(chrome);
    spans.push(sym);
    spans.push(Span::styled(
        right.chars().skip(1).collect::<String>(),
        dim,
    ));
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(chrome)),
        area,
    );
    // M1 chrome (refs #301): tab close × and new tab +
    // hover/press styling, stamped over the
    // bar. Colour marks them clickable; no brackets.
    let targets: Vec<ChromeTarget> = chrome_targets(f.area(), cfg, app, snap, layout)
        .into_iter()
        .filter(|t| {
            t.y == area.y
                && matches!(
                    t.kind,
                    ChromeKind::NewTab | ChromeKind::CloseTab(_)
                )
        })
        .collect();
    stamp_chrome(f, &targets, app, cfg, chrome);
}

/// Row for the input line inside the output pane: directly
/// under the last output line, never separated by blank rows
/// (#58 follow-up). When output fills the pane, the last
/// interior row is reserved for input and output scrolls.
fn input_row_y(inner: ratatui::layout::Rect, output_len: usize) -> Option<u16> {
    if inner.height == 0 {
        return None;
    }
    let shown = output_len.min(inner.height.saturating_sub(1) as usize);
    Some(inner.y + shown as u16)
}


/// Longest prompt line we recognize (#284). hc screens are
/// 200 cells wide, so a prompt can legitimately run to that
/// (user@host plus a deep/versioned directory easily passes
/// the old 80-char cap, which left the real prompt in the
/// output and put a synthetic `$ ` row — and the cursor —
/// on a new line below it). The character/token guards below
/// still reject prices, history lines, and sentences.
const MAX_PROMPT_CHARS: usize = 200;

/// Parse a prompt-only last output line as PS1 (#96):
/// `$`, `#`, `~ #`, `user@host:~$`, `[user@host dir]$`,
/// `bash-5.2$`. Returns it with one trailing space. A normal
/// shell prompt is the input row — no placeholder text.
fn parse_shell_prompt(line: &str) -> Option<String> {
    let s = line.trim_end();
    let last = s.chars().last()?;
    if !matches!(last, '$' | '#' | '%') || s.chars().count() > MAX_PROMPT_CHARS {
        return None;
    }
    if s.len() == 1 {
        return Some(format!("{s} "));
    }
    // Prompt-ish characters only; reject sentences/prices.
    if !s.chars().all(|c| c.is_alphanumeric()
        || matches!(c, ' ' | '_' | '-' | '.' | '/' | '~' | ':' | '@' | '[' | ']' | '(' | ')' | '$' | '#' | '%'))
    {
        return None;
    }
    let body = s[..s.len() - last.len_utf8()].trim_end();
    if body.is_empty() || body.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let tokens: Vec<&str> = body.split_whitespace().collect();
    if tokens.last().is_some_and(|t| t.chars().all(|c| c.is_ascii_digit())) {
        return None; // "total 100$" is a price, not PS1
    }
    let promptish = body.contains('@') || body.contains('~')
        || body.contains('/') || body.contains(':')
        || body.starts_with('[') || tokens.len() <= 2;
    if !promptish || tokens.len() > 3 {
        return None;
    }
    Some(format!("{s} "))
}

/// Prompt for the selected terminal plus how many output
/// lines to display above it. When the terminal's last
/// non-blank line is its shell prompt (real hc shell:
/// `~ #`), that line *becomes* the input row instead of
/// being duplicated above it. Otherwise fall back to `$ `,
/// or `# ` when this process runs as root.
fn shell_prompt(output: &[String]) -> (String, usize) {
    if let Some(i) = output.iter().rposition(|l| !l.trim().is_empty()) {
        if let Some(prompt) = parse_shell_prompt(&output[i]) {
            return (prompt, i);
        }
    }
    let root = ["USER", "LOGNAME"].iter()
        .any(|k| std::env::var(k).is_ok_and(|v| v == "root"));
    (if root { "# ".into() } else { "$ ".into() }, output.len())
}

/// Cells the prompt may take in an input row of `width`
/// (#284): everything except a minimum typing room (typed
/// text scrolls horizontally past that, cursor always
/// visible), with a half-width floor so very narrow panes
/// still show the prompt tail beside some typing room.
/// The old half-pane cap truncated even prompts that fit
/// in full, leaving the cursor short of the prompt's end.
fn prompt_budget(width: u16) -> usize {
    const MIN_TYPING_CELLS: usize = 12;
    let width = width as usize;
    width
        .saturating_sub(MIN_TYPING_CELLS)
        .max(width / 2)
        .max(2)
}

/// The terminal input line, drawn *inside* the
/// terminal/output pane directly under the output (#58) —
/// PS1 prompt ($ / # / user@host:~$), typed text, cursor —
/// never in the bottom status bar.
/// Long lines scroll horizontally to keep the cursor visible.
/// Returns the cursor cell (for the real terminal cursor)
/// when the pane is focused.
fn draw_input_row(
    f: &mut Frame,
    area: ratatui::layout::Rect,
    app: &App,
    cfg: &config::Config,
    prompt: &str,
) -> Option<(u16, u16)> {
    if area.width < 3 || area.height == 0 {
        return None;
    }
    let focused = app.focused();
    let accent = color(&cfg.palette.accent);
    let fg = color(&cfg.palette.foreground);
    // Shell-like (#287): no whole-line highlight — a plain
    // shell paints prompt + typed text + cursor on the normal
    // background, and a full-width selection fill reads as
    // selected text (worst at wide browser-terminal sizes).
    // Focus shows as the accent prompt + reversed cursor cell
    // only; the fallback/demo row matches the live row.
    let bg = color(&cfg.palette.background);
    let prompt_style = if focused {
        Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(color(&cfg.palette.dim)).bg(bg)
    };
    let text_style = Style::default().fg(fg).bg(bg);
    let chars: Vec<char> = app.input.chars().collect();
    let cursor = app.input_cursor.min(chars.len());
    // PS1 prompt (#96, #284): show it in full, cursor at its
    // end, whenever it fits leaving typing room — like the
    // shell itself. Left-truncate (…@host:~$) only when the
    // prompt would crowd typing out on a narrow pane.
    let max_prompt = prompt_budget(area.width);
    let shown_prompt: String = if display_width(prompt) > max_prompt {
        // Tail kept within max_prompt cells (#108).
        truncate_left(prompt, max_prompt)
    } else {
        prompt.to_string()
    };
    let prompt_width = display_width(&shown_prompt);
    // Cells available for text+cursor after the prompt.
    let avail = (area.width as usize).saturating_sub(prompt_width).max(1);
    let mut start = cursor;
    let mut before_width = 0;
    while start > 0 {
        let w = char_width(chars[start - 1]);
        if before_width + w >= avail {
            break;
        }
        before_width += w;
        start -= 1;
    }
    let mut spans = vec![Span::styled(shown_prompt, prompt_style)];
    if chars.is_empty() {
        // Normal shell: prompt + cursor, no placeholder (#96).
        if focused {
            spans.push(Span::styled(
                " ",
                text_style.add_modifier(Modifier::REVERSED),
            ));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(bg)),
            area,
        );
        return focused.then_some((area.x + prompt_width as u16, area.y));
    }
    let before: String = chars[start..cursor].iter().collect();
    if !before.is_empty() {
        spans.push(Span::styled(before, text_style));
    }
    let cursor_char = chars.get(cursor).copied().unwrap_or(' ');
    spans.push(Span::styled(
        cursor_char.to_string(),
        if focused {
            text_style.add_modifier(Modifier::REVERSED)
        } else {
            Style::default().fg(color(&cfg.palette.dim)).bg(bg)
        },
    ));
    let mut after_end = (cursor + 1).min(chars.len());
    let mut used_width = before_width + char_width(cursor_char);
    while after_end < chars.len() {
        let w = char_width(chars[after_end]);
        if used_width + w > avail {
            break;
        }
        used_width += w;
        after_end += 1;
    }
    if cursor + 1 < after_end {
        let after: String = chars[cursor + 1..after_end].iter().collect();
        spans.push(Span::styled(after, text_style));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(bg)),
        area,
    );
    focused.then_some((area.x + prompt_width as u16 + before_width as u16, area.y))
}

/// Short mod name for pane titles (#75): the mod directory
/// name for `mods/<name>/mod.js|main.js`, else the file stem
/// — never the full path (the path is in `--check`).
fn mod_short_name(path: &std::path::Path) -> String {
    let embedded = path.to_string_lossy().contains("(embedded)");
    let name = path.parent()
        .and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty() && n != "mods" && n != "." && n != "..")
        .unwrap_or_else(|| path.file_stem()
            .map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "mod".into()));
    if embedded {
        format!("{name} (embedded)")
    } else {
        name
    }
}

/// Terminal cell width of one char (#108): CJK/fullwidth glyphs take
/// two cells, combining/zero-width marks and controls take none.
fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7f..0xa0).contains(&cp) {
        return 0;
    }
    if matches!(
        cp,
        0x0300..=0x036f
            | 0x0483..=0x0489
            | 0x0591..=0x05bd
            | 0x0610..=0x061a
            | 0x064b..=0x065f
            | 0x0670
            | 0x06d6..=0x06dc
            | 0x0e31
            | 0x0e34..=0x0e3a
            | 0x0e47..=0x0e4e
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x200b..=0x200f
            | 0x20d0..=0x20f0
            | 0xfe00..=0xfe0f
            | 0xfe20..=0xfe2f
            | 0xfeff
    ) {
        return 0;
    }
    if matches!(
        cp,
        0x1100..=0x115f
            | 0x2e80..=0x303e
            | 0x3041..=0x33ff
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xa000..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe10..=0xfe19
            | 0xfe30..=0xfe6f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300..=0x1f64f
            | 0x1f900..=0x1f9ff
            | 0x20000..=0x2fffd
            | 0x30000..=0x3fffd
    ) {
        return 2;
    }
    1
}

fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// Keep the tail of `text` within `width` cells, prefixing an ellipsis (#108).
fn truncate_left(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let w = char_width(c);
        if used + w > width - 1 {
            break;
        }
        kept.push(c);
        used += w;
    }
    kept.reverse();
    std::iter::once('…').chain(kept).collect()
}

/// Truncate to `width` cells with a trailing ellipsis, so text
/// never jams mid-word against a border (self-review nonsense).
fn ellipsize(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = char_width(c);
        if used + w > width - 1 {
            break;
        }
        out.push(c);
        used += w;
    }
    out + "…"
}

/// Display name for the configured prefix chord (#152):
/// ctrl-b -> Ctrl+B, ctrl-shift-p -> Ctrl+Shift+P. The prefix
/// is configurable (`"prefix"` in settings.json, default
/// ctrl+b), so hints/help must name the configured chord,
/// never a hard-coded Ctrl+B.
/// Config-form prefix spec (`ctrl+b`), as written in
/// settings.json — `describe()` spells it `ctrl-b`, which is
/// display text, not a settings value mods can compare.
fn prefix_spec(prefix: &config::Chord) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if prefix.ctrl {
        parts.push("ctrl");
    }
    if prefix.alt {
        parts.push("alt");
    }
    if prefix.shift {
        parts.push("shift");
    }
    if prefix.cmd {
        parts.push("cmd");
    }
    parts.push(&prefix.key);
    parts.join("+")
}

fn prefix_label(prefix: &config::Chord) -> String {
    prefix
        .describe()
        .split('-')
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Short prefix for space-expensive status/hover hints
/// (refs #398): plain Ctrl+<char> reads `^B` (so help is
/// `^B?`, 3 cells saved vs `Ctrl+B ?`); any other chord
/// keeps the full `prefix_label` so it stays honest.
/// Guide/menu/help-overlay notation stays `Ctrl+B`.
fn prefix_short_label(prefix: &config::Chord) -> String {
    let mut chars = prefix.key.chars();
    if prefix.ctrl && !prefix.alt && !prefix.shift && !prefix.cmd {
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return format!("^{}", c.to_uppercase());
        }
    }
    prefix_label(prefix)
}


/// Mod `input` key mapping (#413): one key -> one
/// `ModWatcher::input` op, matching the pane input line
/// (Ctrl+A/E/U/K/W). Esc (blur to pane) and Tab/Shift+Tab
/// (cycle fields) are host-handled, not ops. `None` =
/// swallow the key: while a field has keyboard, plain
/// typing is the field's, never sidebar/mod plain keys.
fn mod_input_op(
    key: &crossterm::event::KeyEvent,
    multiline: bool,
) -> Option<(&'static str, String)> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let op = |name: &'static str| Some((name, String::new()));
    match key.code {
        // Textarea: Enter is a newline; Ctrl+Enter submits,
        // Alt+Enter fallback (legacy terminals send Ctrl+J
        // for Ctrl+Enter, handled in the ctrl-char arm).
        KeyCode::Enter if multiline && (ctrl || alt) => op("submit"),
        KeyCode::Enter if multiline => op("newline"),
        KeyCode::Enter => op("submit"),
        KeyCode::Up if multiline => op("up"),
        KeyCode::Down if multiline => op("down"),
        KeyCode::Backspace => op("backspace"),
        KeyCode::Delete => op("delete"),
        KeyCode::Left => op("left"),
        KeyCode::Right => op("right"),
        KeyCode::Home => op("home"),
        KeyCode::End => op("end"),
        KeyCode::Char(c) if ctrl && !alt => match c.to_ascii_lowercase() {
            'a' => op("home"),
            'e' => op("end"),
            'u' => op("kill_line"),
            'k' => op("kill_to_end"),
            'w' => op("delete_word"),
            'j' if multiline => op("submit"),
            _ => None,
        },
        KeyCode::Char(c)
            if !key.modifiers.intersects(
                KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
            ) =>
        {
            Some(("insert", c.to_string()))
        }
        _ => None,
    }
}

/// Next/prev mod `input` field id in render order (#413),
/// wrapping. `None` when the mod renders no fields.
fn mod_input_cycle(
    node: &ratatui_shell::UiNode,
    current: &str,
    forward: bool,
) -> Option<String> {
    let ids = node.input_ids();
    if ids.is_empty() {
        return None;
    }
    let pos = ids.iter().position(|id| id == current).unwrap_or(0);
    let next = if forward {
        (pos + 1) % ids.len()
    } else {
        (pos + ids.len() - 1) % ids.len()
    };
    Some(ids[next].clone())
}

/// Status hint when `prefix+x`/`prefix+shift+x` can close
/// nothing (last tab, no split). Semantics are unchanged —
/// x closes the split pane, else the tab, never the mod
/// dock — so with a mod shown the hint must say that and
/// name the way to close the mod (picker None row), or the
/// key reads as dead. `prefix` is the configured chord's
/// display name (`Ctrl+B` by default), never hard-coded.
fn close_nothing_hint(mod_shown: bool, prefix: &str) -> String {
    if mod_shown {
        format!("last tab · x won't close mod — {prefix} m → None closes it")
    } else {
        format!("last tab — {prefix} c opens another")
    }
}

/// Refusal feedback for `prefix+v`/`prefix+-` when the
/// split cannot happen honestly (#293). There is no
/// pane-count limit and nothing is ever evicted; a split
/// is refused before anything spawns only when the
/// target pane is outside this tab's tree (splitting it
/// would strand the tree) or a resulting pane would be
/// smaller than 8x4 cells at the current size. `output`
/// is the current terminal-pane area (None when a mod
/// fills the main area); `prefix` is the configured
/// chord's display name, never hard-coded.
fn split_refusal(
    app: &App,
    target: &str,
    dir: SplitDir,
    output: Option<ratatui::layout::Rect>,
    bordered: bool,
    prefix: &str,
) -> Option<String> {
    let mut tree = match &app.split {
        Some(tree) => {
            if !tree.contains(target) {
                return Some(format!(
                    "split refused \u{2014} {target} is outside this tab's {}-pane tree; select a split pane first (click / {prefix} hjkl), nothing hidden",
                    tree.pane_count()
                ));
            }
            tree.clone()
        }
        None => PaneTree::leaf(target),
    };
    let output = match output {
        Some(output) => output,
        None => {
            return Some(
                "split refused \u{2014} no terminal pane area (mod fills main); close the mod first, nothing spawned"
                    .into(),
            )
        }
    };
    if !tree.split(target, dir, "\u{0}new-pane") {
        return Some("split refused \u{2014} target pane not in this tab".into());
    }
    // Stacked (refs #351): the new pane joins the tree
    // expanded+focused, still stacked — its rendered size
    // is the stack expanded rect (full width, height after
    // the capped title block), not its split-tree rect, so
    // the 8x4 tree check would refuse splits that render
    // fine. Refuse only when the expanded pane itself
    // would be unusable.
    if app.stack && app.zoom.is_none() {
        // Collapsed title rows only; expanded header is
        // its title row (#351).
        let n = tree.pane_count().saturating_sub(1);
        let cap = ((output.height / 2) as usize).max(1).min(n);
        let block = if n <= cap { n } else { cap };
        let expanded_h = output.height.saturating_sub(block as u16);
        if output.width < 8 || expanded_h < 4 {
            return Some(format!(
                "pane too small to split here \u{2014} stacked pane needs 8x4 cells; widen the terminal or close a pane ({prefix} x), nothing spawned"
            ));
        }
        return None;
    }
    if tree
        .rects(output, bordered)
        .iter()
        .any(|(_, r)| r.width < 8 || r.height < 4)
    {
        return Some(format!(
            "pane too small to split here \u{2014} each pane needs 8x4 cells; widen the terminal or close a pane ({prefix} x), nothing spawned"
        ));
    }
    None
}

/// One visible M1 chrome symbol (refs #301): a single
/// cell (report-issue text is wider), its label + shortcut
/// hint for hover, and whether it can act right now.
/// Computed once from the same geometry draw uses, shared
/// by draw and mouse hit-testing so they never disagree.
#[derive(Debug, Clone)]
struct ChromeTarget {
    kind: ChromeKind,
    x: u16,
    y: u16,
    w: u16,
    /// Display glyph(s): one cell for chrome symbols, up
    /// to 4 cells for the mod badge (dynamic text, #355).
    glyph: String,
    label: String,
    hint: String,
    enabled: bool,
}

/// Compact chrome: configured, or forced by a narrow frame
/// (refresh/zoom drop into the ≡ menu, refs #301).
fn chrome_compact(cfg: &config::Config, width: u16) -> bool {
    cfg.click_bar == config::ClickBar::Compact || width < 80
}

fn chrome_glyph(kind: ChromeKind, cfg: &config::Config, sidebar_visible: bool) -> &'static str {
    let ascii = cfg.icons == config::IconSet::Ascii;
    match kind {
        ChromeKind::NewTab => "+",
        ChromeKind::NewStackPane(_) => "+",
        ChromeKind::CloseTab(_)
        | ChromeKind::ClosePane(_)
        | ChromeKind::CloseMod => {
            if ascii { "x" } else { "\u{00d7}" }
        }
        ChromeKind::SplitBeside(_) => "|",
        ChromeKind::SplitBelow(_) => "-",
        ChromeKind::ZoomPane(_) => {
            if ascii { "^" } else { "\u{2197}" }
        }
        ChromeKind::StackPane(_) => {
            if ascii { "S" } else { "\u{25a4}" }
        }
        // Flag only on current/focused pane
        // header, click pin/unpin; pin tab hover glyph-free.
        ChromeKind::PinPane(_) => if ascii { "*" } else { "\u{2691}" },
        ChromeKind::PinTab(_) => "",
        ChromeKind::ToggleSidebar => match (ascii, sidebar_visible) {
            (true, true) => "<",
            (true, false) => ">",
            (false, true) => "\u{25c0}",
            (false, false) => "\u{25b6}",
        },
        ChromeKind::ModPicker => {
            if ascii { "M" } else { "\u{25c6}" }
        }
        ChromeKind::Menu => {
            if ascii { "=" } else { "\u{2261}" }
        }
        ChromeKind::Help => "?",
        // Coloured letter, not a rare glyph (refs #301).
        ChromeKind::Refresh => "r",
        ChromeKind::Cm
        | ChromeKind::ModBadge
        | ChromeKind::ReportIssue
        | ChromeKind::Quit => "",
    }
}

fn chrome_targets(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) -> Vec<ChromeTarget> {
    if cfg.click_bar == config::ClickBar::Off || frame.width < 40 || frame.height < 5 {
        return Vec::new();
    }
    let compact = chrome_compact(cfg, frame.width);
    // Hover hints render in the status bar: short prefix.
    let prefix = prefix_short_label(&cfg.prefix);
    let strip_rows = strip_lines(snap, app, cfg).len() as u16;
    let geo = match app.zoom {
        Some(z) => zoomed_geometry_strips(frame, cfg, layout, z, strip_rows),
        None => pane_geometry_strips(frame, cfg, layout, strip_rows),
    };
    let bordered = cfg.border_style.border_type().is_some();
    let mut out: Vec<ChromeTarget> = Vec::new();
    macro_rules! push {
        ($kind:expr, $x:expr, $y:expr, $label:expr, $hint:expr, $enabled:expr $(,)?) => {{
            let kind: ChromeKind = $kind;
            out.push(ChromeTarget {
                kind,
                x: $x,
                y: $y,
                w: 1,
                glyph: chrome_glyph(kind, cfg, cfg.sidebar_visible).to_string(),
                label: $label.to_string(),
                hint: $hint,
                enabled: $enabled,
            });
        }};
    }
    // Tab bar: tab close × inside each tab, + after the
    // last visible tab.
    if cfg.show_tab_bar && app.zoom.is_none() {
        let right_len = tab_bar_right_len(snap, cfg);
        let regions = tab_regions_snap(frame.width, app, right_len, Some(snap));
        for (x0, x1, i) in &regions {
            if *i != app.active_tab
                || !tab_focused_full(app, *i, Some(snap))
            {
                if let Some(pin) = &tab_identity(app, *i, Some(snap)) {
                    out.push(ChromeTarget {
                        kind: ChromeKind::PinTab(*i),
                        x: *x0,
                        y: geo.tab_bar.y,
                        w: x1.saturating_sub(*x0),
                        glyph: String::new(),
                        label: pin_label(pin),
                        hint: tab_number(app, *i).map_or_else(|| "main tab".into(), |n| format!("{prefix} {n}")),
                        enabled: true,
                    });
                }
            }
            let folded_pin = tab_identity(app, *i, Some(snap)).is_some()
                && !tab_focused_full(app, *i, Some(snap));
            if x1.saturating_sub(*x0) >= 6 && !folded_pin {
                push!(
                    ChromeKind::CloseTab(*i),
                    x1 - 2,
                    geo.tab_bar.y,
                    "close tab",
                    if app.tabs.len() > 1 {
                        format!("{prefix} x closes pane/tab")
                    } else {
                        "last tab \u{2014} cannot close".into()
                    },
                    app.tabs.len() > 1,
                );
            }
        }
        // `+` after the last left tab (main anchors
        // right; + never lands on it / the marker).
        let left_last = regions.iter().rev().find(|(_, _, i)| !is_main_tab(app, *i));
        let plus_x = left_last.map_or(brand_width(!app.tabs.is_empty()) as u16, |(_, x1, _)| x1 + 1);
        if let Some((mx0, _, _)) = regions.iter().find(|(_, _, i)| is_main_tab(app, *i)) {
            if plus_x + 1 < *mx0 {
                // #427: `+` is always a real tab; prefix+c
                // only means that while stack is off.
                let hint = if app.stack {
                    "menu: new tab".to_string()
                } else {
                    format!("{prefix} c")
                };
                push!(ChromeKind::NewTab, plus_x, geo.tab_bar.y, "new tab", hint, true);
            }
        } else if let Some((_, x1, _)) = regions.last() {
            let x = x1 + 1;
            if (x as usize) < frame.width.saturating_sub(right_len as u16) as usize {
                let hint = if app.stack {
                    "menu: new tab".to_string()
                } else {
                    format!("{prefix} c")
                };
                push!(
                    ChromeKind::NewTab,
                    x,
                    geo.tab_bar.y,
                    "new tab",
                    hint,
                    true,
                );
            }
        }
    }
    // Terminal pane headers, top-right, flush to the pane's
    // right edge (borderless outer edge, refs #314):
    // split beside |, split below -, maximize, close ×.
    // Both splits are direct buttons (refs #301), acting
    // on this pane; never dimmed for pane count, only for
    // an honest split refusal (size / outside tree).
    if let Some(output) = geo.output {
        let panes: Vec<(usize, ratatui::layout::Rect)> =
            match visible_panes(app, snap, output, bordered) {
                Some(p) => p,
                None => snap
                    .terminals
                    .get(app.selected)
                    .map(|_| vec![(app.selected, output)])
                    .unwrap_or_default(),
            };
        for (idx, area) in panes {
            if area.width < 12 || area.height < 3 {
                continue;
            }
            let right = area.x + area.width - 1;
            let y = area.y;
            let address = snap
                .terminals
                .get(idx)
                .map(|t| t.address.clone())
                .unwrap_or_default();
            let close_enabled = app
                .split
                .as_ref()
                .is_some_and(|t| t.contains(&address))
                || app.tabs.len() > 1;
            push!(
                ChromeKind::ClosePane(idx),
                right,
                y,
                "close pane",
                if close_enabled {
                    format!("{prefix} x (terminal keeps running)")
                } else {
                    "last pane of last tab \u{2014} cannot close".into()
                },
                close_enabled,
            );
            let mut x = right.saturating_sub(2);
            if !compact && area.width >= 18 {
                push!(
                    ChromeKind::ZoomPane(idx),
                    x,
                    y,
                    if app.zoom.is_some() { "unmaximize pane" } else { "maximize pane" },
                    format!("{prefix} z"),
                    true,
                );
                x = x.saturating_sub(2);
            }
            for (kind, dir, label, key) in [
                (ChromeKind::SplitBelow(idx), SplitDir::Horizontal, "split below", "-"),
                (ChromeKind::SplitBeside(idx), SplitDir::Vertical, "split beside", "v"),
            ] {
                let refusal = split_refusal(app, &address, dir, geo.output, bordered, &prefix);
                push!(
                    kind,
                    x,
                    y,
                    label,
                    refusal.clone().unwrap_or_else(|| format!("{prefix} {key}")),
                    refusal.is_none(),
                );
                x = x.saturating_sub(2);
            }
            // Stack toggle (refs #351/#427), left of the
            // splits: acts on this pane. Single pane flips
            // the flag (decides prefix+c, no title row);
            // dim only when this pane is outside the tab's
            // 2+ tree, with the honest reason.
            let outside_tree = app.split.as_ref().is_some_and(|t| {
                t.pane_count() >= 2 && !t.contains(&address)
            });
            push!(
                ChromeKind::StackPane(idx),
                x,
                y,
                if app.stack && app.zoom.is_none() {
                    "split view"
                } else {
                    "stack view"
                },
                if outside_tree {
                    "select a split pane first".into()
                } else {
                    format!("{prefix} Shift+s")
                },
                !outside_tree,
            );
            // Flag only current/focused pane.
            if idx == app.selected
                && app.focus_pane == FocusPane::Pane
                && app.pin_unavailable(snap).is_none()
            {
                let pinned_here = app.tabs[app.active_tab].pin.as_ref()
                    .is_some_and(|pin| snap.terminals.get(idx)
                        .is_some_and(|t| app.pin_matches(snap, pin, t)));
                push!(
                    ChromeKind::PinPane(idx),
                    x.saturating_sub(2),
                    y,
                    if pinned_here { "unpin pane" } else { "pin pane as tab" },
                    format!("{prefix} Shift+p"),
                    true,
                );
            }
        }
    }
    // Mod pane header top-right: picker + close mod.
    if geo.main.width >= 12 && geo.main.height >= 3 && layout.mod_shown() {
        let right = geo.main.x + geo.main.width - 1;
        push!(
            ChromeKind::CloseMod,
            right,
            geo.main.y,
            "close mod",
            format!("{prefix} m \u{2192} None"),
            true,
        );
        if !compact {
            push!(
                ChromeKind::ModPicker,
                right.saturating_sub(2),
                geo.main.y,
                "mod picker",
                format!("{prefix} m"),
                true,
            );
        }
    }
    // Status bar right: ≡? (compact) plus refresh, mod
    // picker, sidebar toggle in full; CM slot stays last.
    if cfg.show_status_bar && geo.status_bar.width >= 40 {
        let kinds: &[ChromeKind] = if compact {
            &[ChromeKind::Menu, ChromeKind::Help]
        } else {
            &[
                ChromeKind::Menu,
                ChromeKind::Help,
                ChromeKind::Refresh,
                ChromeKind::ModPicker,
                ChromeKind::ToggleSidebar,
            ]
        };
        let cm_x = geo.status_bar.x + geo.status_bar.width - 3;
        for (i, kind) in kinds.iter().enumerate() {
            // Adjacent icons, one gap before CM (compact
            // status bar: colour/hover separates them).
            let x = cm_x - 1 - (kinds.len() - i) as u16;
            let (label, hint) = match kind {
                ChromeKind::Menu => ("menu", format!("{prefix} =")),
                ChromeKind::Help => ("help", format!("{prefix}?")),
                ChromeKind::Refresh => ("refresh", format!("{prefix} r")),
                ChromeKind::ModPicker => ("mod picker", format!("{prefix} m")),
                ChromeKind::ToggleSidebar => (
                    if cfg.sidebar_visible { "hide sidebar" } else { "show sidebar" },
                    format!("{prefix} b"),
                ),
                _ => ("", String::new()),
            };
            push!(*kind, x, geo.status_bar.y, label, hint, true);
        }
        out.push(ChromeTarget {
            kind: ChromeKind::Cm,
            x: cm_x,
            y: geo.status_bar.y,
            w: 3,
            glyph: String::new(),
            label: "herdr-cm".into(),
            hint: "click opens menu".into(),
            enabled: true,
        });
        // Mod badge (refs #355): clickable slot left of
        // the icon cluster; click opens/focuses the owner.
        // Absent entirely when click_bar=off (the badge
        // still renders as status, just not clickable) —
        // chrome_targets already returned empty then.
        if let (Some(badge), Some((x, cells, display))) = (
            &app.badge,
            badge_layout(cfg, app, geo.status_bar.width),
        ) {
            out.push(ChromeTarget {
                kind: ChromeKind::ModBadge,
                x: geo.status_bar.x + x as u16,
                y: geo.status_bar.y,
                w: cells as u16,
                glyph: display.clone(),
                label: format!("{} badge {display}", badge.mod_name),
                hint: match &badge.hotkey {
                    Some(hotkey) => format!("click opens \u{00b7} {hotkey}"),
                    None => "click opens".into(),
                },
                enabled: true,
            });
        }
    }
    out
}

fn chrome_at(
    frame: ratatui::layout::Rect,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
    x: u16,
    y: u16,
) -> Option<ChromeTarget> {
    chrome_targets(frame, cfg, app, snap, layout)
        .into_iter()
        .rev()
        .find(|t| y == t.y && x >= t.x && x < t.x + t.w)
}

/// Status-bar icon cluster span: adjacent 1-cell icons +
/// one gap before the CM slot (6 full / 3 compact / 0
/// off-or-narrow). Chrome targets, segment reserve and
/// badge layout share this so nothing slides under.
fn status_icon_span(cfg: &config::Config, width: u16) -> usize {
    if cfg.click_bar == config::ClickBar::Off || width < 40 {
        0
    } else if chrome_compact(cfg, width) {
        3
    } else {
        6
    }
}

/// Cells the status-bar chrome icons + CM slot reserve, so
/// status segments never slide under them (refs #301).
/// The mod badge (#355) reserves its cells + one gap on
/// top, in every click_bar mode (visible as status even
/// when not clickable).
fn status_chrome_reserve(
    cfg: &config::Config,
    app: &App,
    width: u16,
) -> usize {
    let base = 4 + status_icon_span(cfg, width);
    base + badge_layout(cfg, app, width)
        .map(|(_, cells, _)| cells + 1)
        .unwrap_or(0)
}

/// ≡ menu rows (refs #301): less-used actions one click
/// away, refresh/zoom always here (they drop off the bar
/// when compact), quit menu-only. Disabled rows stay
/// visible and dim with the honest reason in the hint.
fn menu_items(
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) -> Vec<(String, String, ChromeKind, bool)> {
    let prefix = prefix_label(&cfg.prefix);
    let sel = app.selected;
    let address = app.selected_address(snap).unwrap_or_default();
    let bordered = cfg.border_style.border_type().is_some();
    let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
    let geo = pane_geometry(frame, cfg, layout);
    let split_hint = |dir: SplitDir, key: &str| {
        split_refusal(app, &address, dir, geo.output, bordered, &prefix)
            .map(|r| (r, false))
            .unwrap_or_else(|| (format!("{prefix} {key}"), true))
    };
    let (beside_hint, beside_ok) = split_hint(SplitDir::Vertical, "v");
    let (below_hint, below_ok) = split_hint(SplitDir::Horizontal, "-");
    let close_pane_ok = app.split.as_ref().is_some_and(|t| t.contains(&address))
        || app.tabs.len() > 1;
    // #427: new tab is always a real tab (hint names
    // prefix+c only while stack is off, when the key
    // means that); new pane in stack is the mouse path
    // for prefix+c while stacked.
    let in_tree_or_single = app
        .split
        .as_ref()
        .is_none_or(|t| t.contains(&address));
    let mut items = vec![
        (
            "new tab".into(),
            if app.stack {
                "menu".into()
            } else {
                format!("{prefix} c")
            },
            ChromeKind::NewTab,
            true,
        ),
        (
            "new pane in stack".into(),
            if !app.stack {
                format!("stack off \u{2014} {prefix} Shift+s")
            } else if !in_tree_or_single {
                "select a split pane first".into()
            } else {
                format!("{prefix} c")
            },
            ChromeKind::NewStackPane(sel),
            app.stack && in_tree_or_single,
        ),
        ("split beside".into(), beside_hint, ChromeKind::SplitBeside(sel), beside_ok),
        ("split below".into(), below_hint, ChromeKind::SplitBelow(sel), below_ok),
        (
            if app.zoom.is_some() { "unmaximize pane".into() } else { "maximize pane".into() },
            format!("{prefix} z"),
            ChromeKind::ZoomPane(sel),
            true,
        ),
        (
            if app.stack && app.zoom.is_none() {
                "split view".into()
            } else {
                "stack view".into()
            },
            if app.split.as_ref().is_some_and(|t| {
                t.pane_count() >= 2 && !t.contains(&address)
            }) {
                "select a split pane first".into()
            } else {
                format!("{prefix} Shift+s")
            },
            ChromeKind::StackPane(sel),
            !app.split.as_ref().is_some_and(|t| {
                t.pane_count() >= 2 && !t.contains(&address)
            }),
        ),
        (
            if app.tabs[app.active_tab].pin.is_some() {
                "unpin pane".into()
            } else {
                "pin pane as tab".into()
            },
            format!("{prefix} Shift+p"),
            ChromeKind::PinPane(sel),
            true,
        ),
        (
            "close pane".into(),
            if close_pane_ok {
                format!("{prefix} x")
            } else {
                "last pane of last tab".into()
            },
            ChromeKind::ClosePane(sel),
            close_pane_ok,
        ),
        (
            "close tab".into(),
            if app.tabs.len() > 1 {
                "tab \u{00d7}".into()
            } else {
                "last tab".into()
            },
            ChromeKind::CloseTab(app.active_tab),
            app.tabs.len() > 1,
        ),
        (
            if cfg.sidebar_visible { "hide sidebar".into() } else { "show sidebar".into() },
            format!("{prefix} b"),
            ChromeKind::ToggleSidebar,
            true,
        ),
        ("mod picker".into(), format!("{prefix} m"), ChromeKind::ModPicker, true),
        (
            "close mod".into(),
            if layout.mod_shown() {
                format!("{prefix} m \u{2192} None")
            } else {
                "no mod shown".into()
            },
            ChromeKind::CloseMod,
            layout.mod_shown(),
        ),
        ("refresh".into(), format!("{prefix} r"), ChromeKind::Refresh, true),
        ("help".into(), format!("{prefix} ?"), ChromeKind::Help, true),
        ("report issue".into(), "".into(), ChromeKind::ReportIssue, true),
        ("quit".into(), format!("{prefix} q"), ChromeKind::Quit, true),
    ];
    // Mod badge (refs #355): keyboard route to the badge
    // owner, and where the badge is named when the bar is
    // too narrow / click_bar=off for a clickable slot.
    if let Some(badge) = &app.badge {
        items.insert(
            9,
            (
                format!("open {} (badge {})", badge.mod_name,
                        badge_display(&badge.text, cfg.icons)),
                badge_hint(badge, cfg),
                ChromeKind::ModBadge,
                true,
            ),
        );
    }
    items
}

fn menu_rect(frame: ratatui::layout::Rect, row_count: usize) -> ratatui::layout::Rect {
    let width = 36.min(frame.width.saturating_sub(2)).max(16);
    let height = ((row_count + 2) as u16).min(frame.height.saturating_sub(1)).max(3);
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width + 1),
        y: frame.y + 1,
        width,
        height,
    }
}

/// Stamp chrome symbols into the frame buffer (refs
/// #301): vivid accent at rest, hover background, brighter
/// press, dim disabled, close × red on hover only. Called
/// after border-junction merging for pane headers so the
/// merge cannot rewrite the glyphs.
fn stamp_chrome(
    f: &mut Frame,
    targets: &[ChromeTarget],
    app: &App,
    cfg: &config::Config,
    bg: Color,
) {
    let accent = color(&cfg.palette.accent);
    for t in targets {
        if t.glyph.is_empty() {
            continue;
        }
        let hover = app.hover_chrome == Some(t.kind);
        let pressed = app.pressed_chrome == Some(t.kind);
        let is_close = matches!(
            t.kind,
            ChromeKind::CloseTab(_) | ChromeKind::ClosePane(_) | ChromeKind::CloseMod
        );
        let style = if !t.enabled {
            Style::default().fg(color(&cfg.palette.dim)).bg(bg)
        } else if pressed {
            Style::default()
                .fg(fg_on(accent))
                .bg(accent)
                .add_modifier(Modifier::BOLD)
        } else if hover {
            Style::default()
                .fg(if is_close {
                    status_style(StatusKind::Error, cfg).fg.unwrap_or(accent)
                } else {
                    accent
                })
                .bg(color(&cfg.palette.selection))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)
        };
        // Width-aware: the mod badge glyph can be up to 4
        // cells incl. double-width CJK/emoji (#355).
        if t.x < f.area().x + f.area().width
            && t.y < f.area().y + f.area().height
        {
            f.buffer_mut()
                .set_stringn(t.x, t.y, &t.glyph, t.w as usize, style);
        }
    }
}

/// ≡ menu overlay (refs #301), anchored top-right under
/// the tab bar. Rows: glyph, label, shortcut hint right;
/// disabled rows dim. Drawn above panes, below help/picker.
fn draw_menu(
    f: &mut Frame,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
    layout: &LayoutState,
) {
    let Some(sel) = app.menu else { return };
    let items = menu_items(cfg, app, snap, layout);
    let rect = menu_rect(f.area(), items.len());
    if rect.width < 16 || rect.height < 3 {
        return;
    }
    let accent = color(&cfg.palette.accent);
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let sel_style = Style::default()
        .fg(accent)
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let inner_w = rect.width.saturating_sub(2) as usize;
    let lines: Vec<Line> = items
        .iter()
        .enumerate()
        .map(|(i, (label, hint, kind, enabled))| {
            // Badge row glyph is the badge itself (#355).
            let glyph = if *kind == ChromeKind::ModBadge {
                app.badge
                    .as_ref()
                    .map(|b| badge_display(&b.text, cfg.icons))
                    .unwrap_or_default()
            } else {
                chrome_glyph(*kind, cfg, cfg.sidebar_visible).to_string()
            };
            let left = format!(" {glyph} {label}");
            let hint = ellipsize(hint, inner_w.saturating_sub(display_width(&left) + 2));
            let pad = inner_w
                .saturating_sub(display_width(&left) + display_width(&hint) + 1);
            let style = if !enabled {
                dim
            } else if i == sel {
                sel_style
            } else {
                Style::default().fg(color(&cfg.palette.foreground))
            };
            Line::from(vec![
                Span::styled(left, style),
                Span::styled(" ".repeat(pad), style),
                Span::styled(format!("{hint} "), if i == sel && *enabled { sel_style } else { dim }),
            ])
        })
        .collect();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(format!(
            " {} menu ",
            chrome_glyph(ChromeKind::Menu, cfg, cfg.sidebar_visible)
        ))
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Status-bar segments in draw order: (text, style kind)
/// with kind 0 = mode pill, 1 = normal, 2 = dim detail.
/// Idle order is mode · hints · count · detail. When there
/// is action feedback (`feedback_first`), detail — which
/// leads with the last action — moves right after the mode
/// pill, so a narrow bar truncates the static hints/count
/// instead of the feedback the user just asked for (at
/// 100 cols the old order cut `last tab …` to `last tab — pre…`).
/// Status pill: mode + selected terminal in every state
/// (Pane/Sidebar/Mod/Overlay/Locked/Prefix/Zoom), so the
/// typing/selection target is named persistently, not
/// only while typing. Compact: one short address token.
/// Pane-focus pill (refs #398): machine name only, in
/// machine identity colour — no `Pane` word, no pane
/// name (space is expensive; pane title/sidebar name the
/// pane). Sidebar keeps its focus word: selecting is not
/// typing. Unavailable pin pill reads `unavailable`.
fn pane_pill_label(snap: &hc::Snapshot, selected: usize, pin_down: bool) -> String {
    if pin_down {
        return "unavailable".to_string();
    }
    match snap.terminals.get(selected) {
        Some(t) => {
            let id = terminal_machine_id(snap, t);
            machine_nodes(snap)
                .into_iter()
                .find(|n| n.id == id)
                .map(|n| n.label)
                .unwrap_or(id)
        }
        None => "Pane".to_string(),
    }
}

fn mode_pill(label: &str, selected: Option<&str>) -> String {
    // No trailing pad: the pill background is the separator
    // (compact status bar, space is expensive).
    match selected {
        Some(addr) => format!("{label} {addr}"),
        None => label.to_string(),
    }
}

/// Reload count in the status detail: `↻0`, ascii
/// `reload:0` (no ascii glyph reads as reload).
fn reload_label(reloads: u64, icons: config::IconSet) -> String {
    match icons {
        config::IconSet::Unicode => format!("\u{21bb}{reloads}"),
        config::IconSet::Ascii => format!("reload:{reloads}"),
    }
}

/// Status detail segment. Normal earns no cells (space is
/// expensive): live hc connected + socket path, `events:
/// live`, and `↻0` are the expected state, so none of them
/// show. Only what needs attention stays — last-action
/// feedback, demo reason + remedy, mod error/warning,
/// events connecting/reconnecting, reloads once > 0, timers.
/// `--check` still prints the full source incl. socket.
#[allow(clippy::too_many_arguments)]
fn status_detail(
    live: bool,
    hc_missing: bool,
    source: &str,
    events_label: &str,
    reloads: u64,
    icons: config::IconSet,
    last_action: Option<&str>,
    mod_note: Option<String>,
    timers: usize,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    // Last action leads: feedback for the key just pressed,
    // ahead of standing explanations, so truncation eats
    // the explanation before the feedback.
    if let Some(action) = last_action {
        parts.push(action.to_string());
    }
    if hc_missing {
        parts.push("demo, no shell: install hc / set hc_path".into());
    }
    if let Some(note) = mod_note {
        parts.push(note);
    }
    // Demo source below already says demo + reason;
    // `events: demo` would restate it.
    if events_label != "events: live" && events_label != "events: demo" {
        parts.push(events_label.to_string());
    }
    if reloads > 0 {
        parts.push(reload_label(reloads, icons));
    }
    if !live {
        // Full demo source, incl. reason — never a bare
        // unexplained "demo data".
        parts.push(source.to_string());
    }
    if timers > 0 {
        parts.push(format!("timers {timers}"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("\u{2502}{}", parts.join("\u{00b7}"))
    }
}

/// Esc/unfocus feedback: name the zoom exit too, like Tab.
fn unfocus_feedback(was_zoomed: bool, zoom_off: bool) -> String {
    if was_zoomed && zoom_off {
        "unfocus \u{00b7} zoom off".into()
    } else {
        "unfocus".into()
    }
}

/// Segment style kinds: 0 mode pill, 1 normal, 2 dim,
/// 3..=6 status kinds (working/blocked/idle-ish/error) so
/// the status segment shares the sidebar icon/color mapping.
fn status_segment_kind(kind: StatusKind) -> u8 {
    match kind {
        StatusKind::Live | StatusKind::Working | StatusKind::Done => 3,
        StatusKind::Blocked => 4,
        StatusKind::Idle | StatusKind::Demo | StatusKind::Unknown => 5,
        StatusKind::Error => 6,
    }
}

fn status_line_segments(
    mode: String,
    hints: String,
    count: String,
    detail: String,
    status: Option<(String, u8)>,
    feedback_first: bool,
) -> Vec<(String, u8)> {
    // Status (#314) sits after count, before detail: wide
    // bars show icon+color+word, detail ellipsizes first.
    let mut segs = if feedback_first {
        vec![(mode, 0), (detail, 2), (count, 1), (hints, 1)]
    } else {
        vec![(mode, 0), (hints, 1), (count, 1), (detail, 2)]
    };
    if let Some(status) = status {
        let at = if feedback_first { 4 } else { 3 };
        segs.insert(at.min(segs.len()), status);
    }
    segs
}

/// Fit status segments into `width` cells in priority order:
/// whole segments while they fit, the next ellipsized with …
/// if at least 8 cells remain, the rest dropped. The bar
/// never truncates mid-chord against the edge.
fn fit_status_segments(
    segments: Vec<(String, u8)>,
    width: usize,
) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    let mut used = 0usize;
    for (text, kind) in segments {
        let w = display_width(&text);
        if used + w <= width {
            used += w;
            out.push((text, kind));
        } else if width.saturating_sub(used) >= 8 {
            out.push((ellipsize(&text, width - used), kind));
            break;
        } else {
            break;
        }
    }
    out
}

/// One built-in shortcut in the help table: chord spec (for
/// config lookup), display key, default description, and the
/// default action name ("" when no single action owns it).
struct HelpEntry {
    spec: &'static str,
    key: &'static str,
    what: &'static str,
    action: &'static str,
}

/// Effective description for a built-in shortcut under the
/// user's config: a keys.json/mod binding for the chord wins,
/// then settings remap/disable, then `hotkeys: false` for
/// prefix keys, else the default. The table must never claim
/// a key does what the user configured away.
fn effective_what(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
    e: &HelpEntry,
) -> String {
    if let Ok(chord) = config::parse_chord(e.spec) {
        // Essential prefix keys always work (#163 PR2):
        // config cannot disable/remap/override them.
        if config::essential_prefix_action(&chord).is_some() {
            return e.what.into();
        }
        if let Some(b) = cfg.lookup_binding_any(&chord) {
            if b.action == config::Action::Disabled {
                return "disabled (your binding)".into();
            }
            if b.action.name() == e.action {
                return e.what.into();
            }
            return format!("{} (your {} binding)", b.action.name(), b.scope.label());
        }
        if let Some(a) = mod_bindings.get(&chord) {
            if a.name() == e.action {
                return e.what.into();
            }
            return format!("{} (mod binding)", a.name());
        }
    }
    if e.spec.starts_with("prefix+") {
        let remapped = config::parse_chord(e.spec)
            .ok()
            .and_then(|c| config::remap_value(&cfg.hotkey_remap, &c).cloned());
        if let Some(v) = remapped.as_deref() {
            if v.is_empty() {
                return "disabled in settings".into();
            }
            if v == e.action {
                return e.what.into();
            }
            return format!("{v} (remapped in settings)");
        }
        if !cfg.hotkeys_enabled {
            return "disabled (hotkeys: false; essential keys still work)".into();
        }
    }
    e.what.into()
}

/// Rows for one group of related keys: one combined row while
/// every key still does its default, per-key rows once the
/// user configures any of them.
fn help_group(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
    combined_key: &str,
    combined_what: &str,
    entries: &[HelpEntry],
) -> Vec<[String; 2]> {
    let effective: Vec<String> =
        entries.iter().map(|e| effective_what(cfg, mod_bindings, e)).collect();
    if entries
        .iter()
        .zip(&effective)
        .all(|(e, w)| w == e.what)
    {
        return vec![[combined_key.into(), combined_what.into()]];
    }
    entries
        .iter()
        .zip(effective)
        .map(|(e, w)| [e.key.into(), w])
        .collect()
}

/// Keyboard-shortcut help sections (#152): the single source
/// for the built-in `prefix+?` overlay and for mods
/// (`herdr.helpSections()`), built from the configured prefix,
/// remap/disable, and the user's own bindings — a hard-coded
/// list in a mod would lie after a remap and drift from the
/// built-ins. `bindings` is the effective keys.json (+ mod,
/// where known) map; it also fills the last section.
fn help_sections(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<HelpSection> {
    let pretty = prefix_label(&cfg.prefix);
    let e = |spec, key, what, action| HelpEntry { spec, key, what, action };
    let section = |title: String, groups: Vec<Vec<[String; 2]>>| HelpSection {
        title,
        rows: groups.into_iter().flatten().collect(),
    };
    let g = |key: &str, what: &str, entries: &[HelpEntry]| {
        help_group(cfg, mod_bindings, key, what, entries)
    };
    vec![
        section(
            "Move / focus".into(),
            vec![
                g(
                    "Tab / Shift-Tab",
                    "cycle focus (Sidebar/Mod only; Pane Tab is the program's)",
                    &[
                        e("tab", "Tab", "cycle focus (Sidebar/Mod only)", ""),
                        e("shift+tab", "Shift-Tab", "cycle focus back (Sidebar/Mod only)", ""),
                    ],
                ),
                g(
                    "j/k or Down/Up",
                    "select terminal (sidebar)",
                    &[
                        e("j", "j", "select next terminal (sidebar)", "select_next"),
                        e("k", "k", "select previous terminal (sidebar)", "select_prev"),
                        e("down", "Down", "select next terminal (sidebar)", "select_next"),
                        e("up", "Up", "select previous terminal (sidebar)", "select_prev"),
                    ],
                ),
                g(
                    "h / l",
                    "fold / unfold space or selected machine (sidebar)",
                    &[
                        e("h", "h", "fold space/machine (sidebar)", ""),
                        e("l", "l", "unfold space/machine (sidebar)", ""),
                    ],
                ),
                g(
                    "s / m",
                    "switch space / select machine (f focuses it)",
                    &[
                        e("s", "s", "switch space", "space_next"),
                        e("m", "m", "select machine", ""),
                        e("f", "f", "focus selected machine (fold others)", ""),
                    ],
                ),
                g(
                    "Alt+Shift+1..9",
                    "switch machine, j/k its panes, Enter focus (terminal may eat it, fallback m)",
                    &[e(
                        "alt+shift+1",
                        "Alt+Shift+1..9",
                        "switch machine (fallback m)",
                        "",
                    )],
                ),
                g(
                    "Alt+1..9",
                    "switch tab by number (pins/tabs; main unnumbered right)",
                    &[e("alt+1", "Alt+1..9", "switch tab by number", "")],
                ),
                g(
                    "Enter",
                    "focus the selected terminal pane",
                    &[e(
                        "enter",
                        "Enter",
                        "focus the selected terminal pane",
                        "focus",
                    )],
                ),
                g(
                    "Esc",
                    "Sidebar: clear focus · Mod: back",
                    &[e(
                        "esc",
                        "Esc",
                        "Sidebar: clear focus · Mod: back",
                        "unfocus",
                    )],
                ),
                g("r", "refresh", &[e("r", "r", "refresh", "refresh")]),
            ],
        ),
        section(
            if cfg.hotkeys_enabled {
                format!("Prefix: {pretty}, then")
            } else {
                format!("Prefix: {pretty}, then (optional keys off; essential always work)")
            },
            vec![
                g("?", "this help (toggle)", &[
                    e("prefix+?", "?", "this help (toggle)", "help"),
                ]),
                g("q", "quit", &[e("prefix+q", "q", "quit", "quit")]),
                g("Ctrl+g", "locked toggle (keys reserved for program)", &[
                    e("ctrl+g", "Ctrl+g", "locked toggle (keys reserved for program)", "locked_toggle"),
                ]),
                g(
                    "Tab / Shift-Tab",
                    "cycle focus Sidebar / Mod / Pane",
                    &[
                        e("prefix+tab", "Tab", "cycle focus", "focus_next"),
                        e("prefix+shift+tab", "Shift-Tab", "cycle focus back", "focus_prev"),
                    ],
                ),
                g(
                    "h/j/k/l",
                    "spatial focus left/down/up/right",
                    &[
                        e("prefix+h", "h", "focus left", "focus_left"),
                        e("prefix+j", "j", "focus down", "focus_down"),
                        e("prefix+k", "k", "focus up", "focus_up"),
                        e("prefix+l", "l", "focus right", "focus_right"),
                    ],
                ),
                g(
                    "Esc / Enter",
                    "unfocus to Sidebar/Mod / focus Pane",
                    &[
                        e("prefix+esc", "Esc", "unfocus", "unfocus"),
                        e("prefix+enter", "Enter", "focus Pane", "focus"),
                    ],
                ),
                g("Shift+r", "reload config", &[
                    e("prefix+shift+r", "Shift+r", "reload config", "reload_config"),
                ]),
                g("=", "menu (same actions as clickable chrome)", &[
                    e("prefix+=", "=", "menu", "menu"),
                ]),
                g("b", "hide/show the sidebar", &[
                    e("prefix+b", "b", "hide/show the sidebar", "toggle_sidebar"),
                ]),
                g(
                    "c / x",
                    "stack: new pane here; off: new tab / close pane, else tab",
                    &[
                        e(
                            "prefix+c",
                            "c",
                            "new pane in stack / new tab (stack off)",
                            "new_tab_or_stack_pane",
                        ),
                        e("prefix+x", "x", "close split pane, else tab", "close_tab"),
                    ],
                ),
                g(
                    "n/p, 1..9",
                    "next/previous tab, select tab",
                    &[
                        e("prefix+n", "n", "next tab", "tab_next"),
                        e("prefix+p", "p", "previous tab", "tab_prev"),
                        e("prefix+1", "1..9", "select tab by index", ""),
                    ],
                ),
                g(
                    "v / -",
                    "split beside/below \u{b7} tree, no limit",
                    &[
                        e("prefix+v", "v", "split vertical (beside, tree)", "split_vertical"),
                        e("prefix+-", "-", "split horizontal (below, tree)", "split_horizontal"),
                    ],
                ),
                g("m", "mod picker (re-select or none turns mod off)", &[
                    e("prefix+m", "m", "mod picker (re-select or none turns mod off)", "mod_picker"),
                ]),
                g("z", "zoom focused surface (toggle)", &[
                    e("prefix+z", "z", "zoom focused surface (toggle)", "zoom_toggle"),
                ]),
                g(
                    "Shift+s",
                    "stack on/off (default on; j/k cycle, click title)",
                    &[e(
                        "prefix+shift+s",
                        "Shift+s",
                        "stack toggle",
                        "stack_toggle",
                    )],
                ),
                g(
                    "Shift+p",
                    "pin/unpin pane as tab (machine·name)",
                    &[e(
                        "prefix+shift+p",
                        "Shift+p",
                        "pin toggle",
                        "pin_toggle",
                    )],
                ),
                g("r / Ctrl+r", "refresh now / force redraw", &[
                    e("prefix+r", "r", "refresh now", "refresh"),
                    e("prefix+ctrl+r", "Ctrl+r", "force redraw", "redraw"),
                ]),
                g("Shift+l", "switch layout (next; session only)", &[
                    e("prefix+shift+l", "Shift+l", "switch layout (next; session only)", "layout_switch"),
                ]),
            ],
        ),
        section(
            "Pane focus (program keys)".into(),
            vec![
                g("typing", "raw keys to the program (live attach); draft line in demo/fallback", &[]),
                g("Ctrl+A/E/U/K/W", "line editing (also arrows, Home/End)", &[]),
                g("Tab / Shift-Tab / Esc", "to the program (raw attach; keys fallback)", &[]),
                g("Locked", "Ctrl+g: only Ctrl+g intercepted, all else reserved", &[]),
            ],
        ),
        section(
            "Resize / mouse".into(),
            vec![
                g("[ ] / { }", "sidebar width / mod dock size", &[]),
                g("drag separator", "resize pane (saved)", &[]),
                g(
                    "drag text",
                    "select + copy (OSC 52), this pane; Shift+drag cross-pane; Esc clears",
                    &[],
                ),
                g(
                    "click status bar",
                    "cycle focus (route out of full-screen programs)",
                    &[],
                ),
                g(
                    "wheel in pane",
                    "program mouse, else scrollback (attached)",
                    &[],
                ),
                g("wheel in sidebar", "scroll machine/space/pane list", &[]),
                g(
                    "click machine/space",
                    "select/switch; click again folds it; marker folds only",
                    &[],
                ),
            ],
        ),
        HelpSection {
            title: "Your bindings (keys.json / mod)".into(),
            rows: {
                let rows = binding_rows(cfg, mod_bindings);
                if rows.is_empty() {
                    vec![["(none)".into(), "built-ins above only".into()]]
                } else {
                    rows
                }
            },
        },
    ]
}

/// Sorted `[chord, action]` rows for the help sections, from
/// keys.json bindings chained with mod bindings where known.
fn binding_rows(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<[String; 2]> {
    let mut rows: Vec<[String; 2]> = cfg
        .key_bindings
        .iter()
        .map(|b| {
            [
                format!("{} {}", b.scope.label(), b.chord.describe()),
                b.action.name(),
            ]
        })
        .chain(
            mod_bindings
                .iter()
                .map(|(c, a)| [format!("mod {}", c.describe()), a.name()]),
        )
        .collect();
    rows.sort();
    rows.dedup();
    rows
}

/// Overlay text lines, derived from `help_sections` so the
/// overlay and mods can never disagree.
fn help_lines(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, s) in help_sections(cfg, mod_bindings).iter().enumerate() {
        if i > 0 {
            lines.push(String::new());
        }
        lines.push(s.title.clone());
        lines.extend(
            s.rows
                .iter()
                .map(|[key, what]| format!("  {key:<22}{what}")),
        );
    }
    lines
}

/// Centered keyboard-shortcut help overlay (#152), drawn last
/// so it sits over every pane. Esc/q/? or a click closes it;
/// j/k scrolls when the list is taller than the frame.
/// Which-key: visible only after the configured pause, so
/// fast typists never see it. Derived from help_sections
/// (effective bindings) — remapped/disabled keys are honest.
fn which_key_visible(app: &App, cfg: &config::Config, now: std::time::Instant) -> bool {
    cfg.which_key && app.prefix_pending && app.picker.is_none() && app.help.is_none()
        && app.prefix_since.is_some_and(|t| {
            now.duration_since(t) >= Duration::from_millis(cfg.which_key_delay_ms)
        })
}

/// Time until the which-key hint is due, for the event-loop
/// poll timeout (refs #382). `None` when no wake is needed:
/// hint disabled, no prefix pending, picker/help open, or the
/// hint is already visible (chaining 0 there would busy-loop
/// the redraw). The caller mins this with the other timers and
/// clamps to 5..=250 ms, so a long remaining time still wakes
/// periodically, and the final wake lands on the deadline
/// instead of up to ~250 ms after it.
fn which_key_wake_in(app: &App, cfg: &config::Config, now: std::time::Instant)
    -> Option<Duration>
{
    if !cfg.which_key || !app.prefix_pending
        || app.picker.is_some() || app.help.is_some()
    {
        return None;
    }
    let since = app.prefix_since?;
    let due = since + Duration::from_millis(cfg.which_key_delay_ms);
    due.checked_duration_since(now).filter(|d| !d.is_zero())
}

fn which_key_entries(
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
) -> Vec<[String; 2]> {
    help_sections(cfg, mod_bindings)
        .into_iter()
        .find(|sec| sec.title.starts_with("Prefix:"))
        .map(|sec| sec.rows.into_iter()
            .filter(|r| r[0] != "Ctrl+g") // lock is not a next-key
            .collect())
        .unwrap_or_default()
}

/// Multi-column rows fitting `width` exactly (ellipsize inside
/// each column budget; never overflow).
fn which_key_rows(entries: &[[String; 2]], width: usize, cfg: &config::Config) -> Vec<Line<'static>> {
    if width < 12 || entries.is_empty() { return Vec::new(); }
    let cell = entries.iter()
        .map(|r| display_width(&r[0]) + 1 + display_width(&r[1]))
        .max().unwrap_or(20).clamp(18, 34);
    let cols = (width / cell).max(1);
    let col_w = width / cols;
    let accent = space_color_hex("", cfg).map(|h| color(&h))
        .unwrap_or_else(|| color(&cfg.palette.accent));
    let key_style = Style::default().fg(accent).add_modifier(Modifier::BOLD);
    let what_style = Style::default().fg(color(&cfg.palette.foreground));
    entries.chunks(cols).map(|chunk| {
        let mut spans = Vec::new();
        for r in chunk {
            let key = ellipsize(&r[0], 8);
            let kw = display_width(&key);
            let what_budget = col_w.saturating_sub(kw + 2);
            let what = ellipsize(&r[1], what_budget);
            let used = kw + 1 + display_width(&what);
            spans.push(Span::styled(key, key_style));
            spans.push(Span::styled(format!(" {what}"), what_style));
            if used < col_w {
                spans.push(Span::raw(" ".repeat(col_w - used)));
            }
        }
        Line::from(spans)
    }).collect()
}

fn draw_which_key(f: &mut Frame, cfg: &config::Config, app: &App, snap: &hc::Snapshot,
                  watcher: &ModWatcher) {
    let area = f.area();
    if area.height < 6 || area.width < 20 { return; }
    let mod_bindings = cfg.resolve_mod_hotkeys(&watcher.hotkeys).0;
    let entries = which_key_entries(cfg, &mod_bindings);
    // #314: full-width strip, no far-left/far-right border.
    let inner_w = area.width as usize;
    let rows = which_key_rows(&entries, inner_w, cfg);
    if rows.is_empty() { return; }
    let h = (rows.len() as u16 + 2).min(area.height.saturating_sub(2));
    let rect = ratatui::layout::Rect {
        x: area.x, y: area.y + area.height.saturating_sub(h + 1),
        width: area.width, height: h,
    };
    let identity = app
        .shown_space(snap)
        .and_then(|id| space_color_hex_id(&id, cfg))
        .map(|hex| color(&hex))
        .unwrap_or_else(|| color(&cfg.palette.accent));
    let block = Block::default().borders(Borders::TOP | Borders::BOTTOM)
        .border_style(Style::default().fg(identity))
        .title(format!(" {} \u{2026} \u{00b7} Esc cancel ", prefix_label(&cfg.prefix)))
        .style(Style::default().bg(color(&cfg.palette.chrome)));
    f.render_widget(ratatui::widgets::Clear, rect);
    f.render_widget(Paragraph::new(rows).block(block), rect);
}

fn draw_help(f: &mut Frame, cfg: &config::Config, lines: &[String], scroll: u16) {
    let area = f.area();
    if area.width < 10 || area.height < 5 {
        return;
    }
    let width = 80.min(area.width.saturating_sub(4)).max(10);
    let height = ((lines.len() + 2) as u16)
        .min(area.height.saturating_sub(2))
        .max(5);
    let rect = ratatui::layout::Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let inner_h = height.saturating_sub(2) as usize;
    let max_scroll = lines.len().saturating_sub(inner_h) as u16;
    let text: Vec<Line> = lines
        .iter()
        .map(|l| {
            if l.is_empty() || l.starts_with("  ") {
                Line::from(l.clone())
            } else {
                Line::from(Span::styled(
                    l.clone(),
                    Style::default()
                        .fg(color(&cfg.palette.accent))
                        .add_modifier(Modifier::BOLD),
                ))
            }
        })
        .collect();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" keyboard shortcuts — Esc/q/? close, j/k scroll ")
        .border_style(Style::default().fg(color(&cfg.palette.accent)))
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.background)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(text).block(block).scroll((scroll.min(max_scroll), 0)),
        rect,
    );
}

/// Border sides for a pane rect inside `pane_area`
/// (#314/#351): a side flush with the far-left/far-right
/// screen edge gets no vertical border line, and a bottom
/// flush with the pane area's bottom gets no horizontal
/// line either — space is expensive, so the row above the
/// status bar (or the screen's bottom row) is usable
/// interior, not a separator; status separation is by
/// background/color/pill. Internal dividers keep theirs
/// (and stay the resize handle); the top title line stays.
fn outer_borders(
    rect: ratatui::layout::Rect,
    pane_area: ratatui::layout::Rect,
) -> Borders {
    let mut borders = Borders::ALL;
    if rect.x <= pane_area.x {
        borders -= Borders::LEFT;
    }
    if rect.x + rect.width >= pane_area.x + pane_area.width {
        borders -= Borders::RIGHT;
    }
    if rect.y + rect.height >= pane_area.y + pane_area.height {
        borders -= Borders::BOTTOM;
    }
    borders
}

/// Interior of a pane rect exactly as draw() renders it:
/// insets only where a border line is actually drawn
/// (outer_borders). Attach size, selection bounds, and
/// the drawn grid must agree cell-for-cell, including the
/// reclaimed bottom row (#351).
fn pane_inner(
    area: ratatui::layout::Rect,
    pane_area: ratatui::layout::Rect,
    bordered: bool,
) -> ratatui::layout::Rect {
    if !bordered || area.width == 0 || area.height == 0 {
        return area;
    }
    let borders = outer_borders(area, pane_area);
    let left = borders.contains(Borders::LEFT) as u16;
    let right = borders.contains(Borders::RIGHT) as u16;
    let top = borders.contains(Borders::TOP) as u16;
    let bottom = borders.contains(Borders::BOTTOM) as u16;
    ratatui::layout::Rect {
        x: area.x + left,
        y: area.y + top,
        width: area.width.saturating_sub(left + right),
        height: area.height.saturating_sub(top + bottom),
    }
}

fn draw(
    f: &mut Frame,
    snap: &hc::Snapshot,
    watcher: &ModWatcher,
    hitboxes: &mut Vec<Hitbox>,
    last_action: Option<&str>,
    app: &App,
    events_label: &str,
    cfg: &config::Config,
    selection: Option<&Selection>,
    layout: &LayoutState,
    overlays: &mut overlay::OverlayStack,
    attach_grid: Option<&attach::VtGrid>,
) -> Option<SelectionWrap> {
    // Set when the attached grid paints its pane: the wrap
    // map selection copy needs to tell soft-wrapped rows
    // from hard line breaks in this exact frame.
    let mut selection_wrap: Option<SelectionWrap> = None;
    hitboxes.clear();
    // Zellij-style chrome: tab bar (top), connected pane frame
    // (middle), mode/help status bar (bottom). Each bar is
    // user-configurable (show_tab_bar / show_status_bar).
    // Rectangles come from pane_geometry, shared with the
    // mouse-resize hit-test.
    let strips = strip_lines(snap, app, cfg);
    let geo = match app.zoom {
        Some(z) => zoomed_geometry_strips(f.area(), cfg, layout, z, strips.len() as u16),
        None => pane_geometry_strips(f.area(), cfg, layout, strips.len() as u16),
    };
    if cfg.show_tab_bar && app.zoom.is_none() {
        draw_tab_bar(f, geo.tab_bar, snap, cfg, app, layout);
    }
    let pane_area = geo.pane_area;
    // Mod Input (#413): a focused field in the shown dock
    // mod owns the cursor + status hint while region focus
    // is Mod (Esc/click-away/prefix+Tab hand it back).
    let mod_input_focused = layout.mod_shown()
        && app.focus_pane == FocusPane::Mod
        && watcher.node.focused_input_id().is_some();
    let cols = [geo.sidebar, geo.main];
    let bordered = cfg.border_style.border_type().is_some();
    let mod_area = geo.main;

    // #314: sidebar left edge is the screen edge (no border
    // column there); only an internal right divider eats a
    // cell (zoomed sidebar: neither side does).
    let sidebar_borders = outer_borders(cols[0], pane_area);
    let sidebar_border_cells = if bordered {
        sidebar_borders.contains(Borders::LEFT) as usize
            + sidebar_borders.contains(Borders::RIGHT) as usize
    } else {
        0
    };
    let sidebar_text_width = (cols[0].width as usize)
        .saturating_sub(sidebar_border_cells + 2 * cfg.padding.min(2) as usize);
    // Sidebar rows (refs #349): machine -> spaces ->
    // panes, one icon per line; color carries identity
    // and aggregate status, pane icon shape+color carry
    // pane status.
    let sel_style = Style::default()
        .fg(color(&cfg.palette.accent))
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let dim_style = Style::default().fg(color(&cfg.palette.dim));
    // Rows + window computed once: draw, the title scroll
    // indicator, and (via windowed_sidebar_rows, same
    // start logic) click hit-testing all agree.
    // Title row only: the bottom row is reclaimed
    // interior (#351), bordered or not.
    let sidebar_height = cols[0].height.saturating_sub(1) as usize;
    let all_sidebar_rows = sidebar_rows(snap, app);
    let sidebar_start =
        sidebar_window_start(&all_sidebar_rows, app, sidebar_height);
    let items: Vec<Line> = all_sidebar_rows
        [sidebar_start..(sidebar_start + sidebar_height).min(all_sidebar_rows.len())]
        .iter()
        .copied()
        .map(|row| match row {
            SidebarRow::Machine(i) => {
                let nodes = app.machines(snap);
                let node = &nodes[i];
                let style = if app.selected_machine == Some(i) {
                    sel_style
                } else {
                    Style::default().fg(color(&cfg.palette.foreground))
                };
                machine_row_line(
                    node,
                    app.is_machine_folded(&node.id),
                    sidebar_text_width,
                    style,
                    cfg,
                )
            }
            SidebarRow::MachineDetail => Line::from(Span::styled(
                ellipsize(
                    &format!("  {}", app.machine_detail(snap).unwrap_or_default()),
                    sidebar_text_width,
                ),
                dim_style,
            )),
            SidebarRow::Space(i) => {
                let spaces = app.spaces(snap);
                let sp = &spaces[i];
                let active = app.shown_space(snap).as_ref() == Some(&sp.id);
                space_row_line(sp, app.is_folded(&sp.id), active, sidebar_text_width, cfg)
            }
            SidebarRow::Empty(indent) => Line::from(Span::styled(
                ellipsize(
                    &format!("{}(no terminals)", " ".repeat(indent)),
                    sidebar_text_width,
                ),
                dim_style,
            )),
            SidebarRow::Terminal(i) => {
                let t = &snap.terminals[i];
                let style = if i == app.selected {
                    sel_style
                } else {
                    Style::default().fg(color(&cfg.palette.foreground))
                };
                // Name-first, indent 4 under its space:
                // status icon is the line's one icon,
                // detail never eats the name.
                let budget = sidebar_text_width.saturating_sub(6);
                sidebar_status_line(
                    "    ",
                    status_kind(t.status.as_deref()),
                    &terminal_row_text(t, budget),
                    sidebar_text_width,
                    style,
                    cfg,
                )
            }
        })
        .collect();
    // Zellij-style panes: title embedded in the top border,
    // focused pane accent+bold, unfocused dim. The sidebar is
    // the active pane until Enter focuses the mod/PTY pane.
    let pane = PaneStyle {
        border: cfg.border_style,
        accent: if cfg.space_color {
            current_space_color(app, snap, cfg)
        } else {
            color(&cfg.palette.focus)
        },
        unfocused: color(&cfg.palette.border),
        padding: cfg.padding,
        ascii: cfg.icons == config::IconSet::Ascii,
        pointer: app.pointer,
        hover_bg: color(&cfg.palette.selection),
    };
    // Scroll indicator (refs #311): only the direction(s)
    // the wheel can still move, e.g. `machines \u{2193}` at
    // the top of an overflowing list, `machines \u{2191}\u{2193}`
    // mid-list; ascii `^`/`v`. Short enough for the
    // 17-cell sidebar title.
    let scroll_hint = if all_sidebar_rows.len() > sidebar_height && sidebar_height > 0 {
        let up = sidebar_start > 0;
        let down = sidebar_start + sidebar_height < all_sidebar_rows.len();
        match (cfg.icons, up, down) {
            (config::IconSet::Unicode, true, true) => " \u{2191}\u{2193}",
            (config::IconSet::Unicode, true, false) => " \u{2191}",
            (config::IconSet::Unicode, false, true) => " \u{2193}",
            (config::IconSet::Ascii, true, true) => " ^v",
            (config::IconSet::Ascii, true, false) => " ^",
            (config::IconSet::Ascii, false, true) => " v",
            _ => "",
        }
    } else {
        ""
    };
    // At the 17-cell default the spaced demo title would
    // fill the top border and eat the tee junction; the
    // compact form keeps `─\u{252c}` visible.
    let sidebar_title = if snap.live {
        format!("machines{scroll_hint}")
    } else if cols[0].width >= 20 {
        format!("machines \u{00b7} demo{scroll_hint}")
    } else {
        format!("machines\u{00b7}demo{scroll_hint}")
    };
    let sidebar_block = pane
        .block_edges(
            // Focus is the status pill + border accent; the
            // title stays short enough for the 17-cell sidebar.
            &sidebar_title,
            app.focus_pane == FocusPane::Sidebar,
            sidebar_borders,
        )
        .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.chrome)));
    if cfg.sidebar_visible && cols[0].width > 0 {
        let sidebar_inner = pane.inner_area(&sidebar_block, cols[0]);
        f.render_widget(sidebar_block, cols[0]);
        let sidebar = List::new(items).style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
        f.render_widget(sidebar, sidebar_inner);
    }

    // The mod pane is a full frame sharing the sidebar border;
    // bordered mod panes flush to its edges share its lines too
    // (render_styled_in_frame), so the whole surface is one
    // connected frame with tee junctions, no double borders and
    // no wasted margin. Host padding > 0 is deliberate air and
    // breaks the flush connection on the padded sides.
    // #195: no mod pane in the default frame — the mod
    // block renders only when a mod is docked (zero-size
    // rect otherwise, terminal takes the full main area).
    let mut main_inner = ratatui::layout::Rect { width: 0, height: 0, ..mod_area };
    if mod_area.width > 0 && mod_area.height > 0 {
        let mod_borders = outer_borders(mod_area, pane_area);
        let main_block = pane
            .block_edges(
                &ellipsize(
                    &format!("mod: {}", mod_short_name(&watcher.path)),
                    (mod_area.width as usize).saturating_sub(4),
                ),
                app.focus_pane == FocusPane::Mod
                    || (app.focused() && geo.output.is_none()),
                mod_borders,
            )
            .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.background)));
        let inner = main_block.inner(mod_area);
        main_inner = inner;
        f.render_widget(main_block, mod_area);
        if bordered && cfg.padding == 0 {
            ratatui_shell::render_styled_in_frame_edges(f, inner, mod_area, &watcher.node, hitboxes, &pane, mod_borders);
        } else {
            let inner = inner.inner(Margin {
                horizontal: cfg.padding.min(2),
                vertical: 0,
            });
            ratatui_shell::render_styled(f, inner, &watcher.node, hitboxes, &pane);
        }
    }
    // Terminal-output pane: the full main area by default,
    // or the area left of/above the mod dock (#195),
    // sharing the dock's border line. Drag that line (or
    // `{` / `}`) to resize the dock.
    if let Some(output_area) = geo.output {
        // Stack title rows (refs #351): one line per pane
        // in tree order on top, expanded pane below (the
        // panes loop draws it via visible_panes). No extra
        // border lines; internal divider columns are kept
        // by insetting the text, outer edges stay flush.
        if let Some(stack) = stack_layout(app, snap, output_area) {
            let left_inset = if bordered && output_area.x > pane_area.x {
                1
            } else {
                0
            };
            let right_inset =
                if bordered && output_area.x + output_area.width < pane_area.x + pane_area.width {
                    1
                } else {
                    0
                };
            let text_rect = |r: ratatui::layout::Rect| ratatui::layout::Rect {
                x: r.x + left_inset,
                width: r.width.saturating_sub(left_inset + right_inset),
                ..r
            };
            for (idx, rect) in &stack.titles {
                let rect = text_rect(*rect);
                if rect.width < 4 {
                    continue;
                }
                let term = snap.terminals.get(*idx);
                let expanded = *idx == app.selected;
                let marker = match (cfg.icons, expanded) {
                    (config::IconSet::Unicode, true) => "\u{25be}",
                    (config::IconSet::Unicode, false) => "\u{25b8}",
                    (config::IconSet::Ascii, true) => "v",
                    (config::IconSet::Ascii, false) => ">",
                };
                let kind = term
                    .and_then(|t| status_kind(t.status.as_deref()))
                    .unwrap_or(StatusKind::Unknown);
                let base = if expanded {
                    Style::default()
                        .fg(color(&cfg.palette.accent))
                        .bg(color(&cfg.palette.selection))
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(color(&cfg.palette.foreground))
                        .bg(color(&cfg.palette.background))
                };
                // Icon+name first at any width: the name
                // budget is what remains after marker+icon;
                // status word and address join only whole.
                let width = rect.width as usize;
                let name_budget = width.saturating_sub(4);
                let name = term.map_or_else(
                    || "terminal".to_string(),
                    |t| terminal_row_text(t, name_budget),
                );
                let mut spans = vec![
                    Span::styled(format!("{marker} "), base),
                    {
                        let mut sym = status_span(kind, cfg);
                        sym.style = sym.style.bg(base.bg.unwrap());
                        sym
                    },
                    Span::styled(format!(" {}", ellipsize(&name, name_budget)), base),
                ];
                let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
                let word = status_word(kind);
                if used + 1 + display_width(word) <= width {
                    let mut w = Span::styled(format!(" {word}"), status_style(kind, cfg));
                    w.style = w.style.bg(base.bg.unwrap());
                    spans.push(w);
                }
                let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
                if let Some(t) = term {
                    let addr = format!(" \u{b7} {}", t.address);
                    if !name.contains(&t.address) && used + display_width(&addr) <= width {
                        spans.push(Span::styled(addr, base));
                    }
                }
                let used: usize = spans.iter().map(|sp| display_width(&sp.content)).sum();
                if used < width {
                    spans.push(Span::styled(
                        " ".repeat(width - used),
                        Style::default().bg(base.bg.unwrap()),
                    ));
                }
                f.render_widget(Paragraph::new(Line::from(spans)), rect);
            }
            if let Some((rect, hidden)) = stack.more {
                let rect = text_rect(rect);
                let text = format!(
                    "  +{hidden} more \u{00b7} {} j/k cycles",
                    prefix_label(&cfg.prefix)
                );
                f.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        ellipsize(&text, rect.width as usize),
                        Style::default()
                            .fg(color(&cfg.palette.dim))
                            .bg(color(&cfg.palette.background)),
                    ))),
                    rect,
                );
            }
        }
        // One terminal pane, or the tab's split tree
        // (#293): every leaf pane, input in the selected
        // one only. Typing target always visible (see
        // visible_panes): selection outside the tree, or
        // Pane zoom, shows the selected terminal alone.
        let panes: Vec<(ratatui::layout::Rect, Option<usize>)> =
            match visible_panes(app, snap, output_area, bordered) {
                Some(tree_panes) => tree_panes
                    .into_iter()
                    .map(|(idx, rect)| (rect, Some(idx)))
                    .collect(),
                // Unavailable pin: no fallback terminal
                // in the pane — title names the pin.
                None if app.pin_unavailable(snap).is_some() => {
                    vec![(output_area, None)]
                }
                None => vec![(
                    output_area,
                    snap.terminals.get(app.selected).map(|_| app.selected),
                )],
            };
        for (area, term_idx) in panes {
            let term = term_idx.and_then(|i| snap.terminals.get(i));
            let is_selected = term_idx == Some(app.selected);
            // Title: label + colored status symbol (+ demo
            // word when demo, #90; + compact read-failed
            // marker, #74). No prefix/hint phrases — focus is
            // the border accent + cursor + status pill. The
            // label ellipsizes to the pane budget so the title
            // never jams mid-phrase into the border.
            let kind = term.and_then(|t| status_kind(t.status.as_deref()));
            let read_failed = term.is_some_and(|t| t.read_error.is_some());
            let demo_suffix = if snap.live { "" } else { " \u{00b7} demo" };
            let read_suffix = if read_failed {
                format!(" {} read", status_symbol(StatusKind::Error, cfg.icons))
            } else {
                String::new()
            };
            // Scrollback view indicator (#287): title names
            // how far back the wheel scrolled; any key snaps
            // back to the live bottom.
            let scroll_suffix = if is_selected {
                attach_grid
                    .map(|g| g.scrolled())
                    .filter(|n| *n > 0)
                    .map(|n| format!(" \u{2191}{n}"))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let pin_down_label;
            let label = match (term, app.pin_unavailable(snap)) {
                (None, Some(pin)) => {
                    pin_down_label =
                        format!("{} \u{2014} unavailable", pin_label(&pin));
                    pin_down_label.as_str()
                }
                _ => term.map_or("terminal", |t| t.label.as_str()),
            };
            // Icon+color+word where label + word fit whole
            // (#314); tight split panes keep icon+color only.
            let word_w = kind.map_or(0, |k| 1 + display_width(status_word(k)));
            let suffix_w = kind.map_or(0, |_| 2)
                + display_width(demo_suffix)
                + display_width(&read_suffix)
                + display_width(&scroll_suffix);
            // Reserve the top-right chrome icons (refs
            // #301/#351: stack | - maximize ×, compact drops
            // maximize) so title/status never run under them.
            let chrome_w = if cfg.click_bar == config::ClickBar::Off || area.width < 12 {
                0
            } else if chrome_compact(cfg, f.area().width) || area.width < 18 {
                8
            } else {
                10
            };
            let show_word = kind.is_some()
                && display_width(label) + suffix_w + word_w + 4 + chrome_w
                    <= area.width as usize;
            let suffix_w = suffix_w + if show_word { word_w } else { 0 };
            let budget = (area.width as usize)
                .saturating_sub(4)
                .saturating_sub(chrome_w)
                .saturating_sub(suffix_w);
            // Stack view (#351): the expanded pane's top
            // border IS its title row — marker + status
            // icon/color/word + name/address, named once,
            // header icons on the same row. Don't show
            // useless duplicated information.
            let in_stack = is_selected && stack_active(app, snap);
            let mut title_spans = if in_stack {
                let marker = match cfg.icons {
                    config::IconSet::Unicode => "\u{25be} ",
                    config::IconSet::Ascii => "v ",
                };
                let name = term.map_or_else(
                    || "terminal".to_string(),
                    |t| terminal_row_text(t, budget),
                );
                let mut spans = vec![
                    Span::styled(
                        marker,
                        Style::default()
                            .fg(color(&cfg.palette.accent))
                            .add_modifier(Modifier::BOLD),
                    ),
                ];
                if let Some(k) = kind {
                    spans.push(status_span(k, cfg));
                    spans.push(Span::raw(" "));
                }
                spans.push(Span::styled(
                    ellipsize(&name, budget),
                    Style::default()
                        .fg(color(&cfg.palette.accent))
                        .add_modifier(Modifier::BOLD),
                ));
                if let Some(k) = kind {
                    spans.push(Span::styled(
                        format!(" {}", status_word(k)),
                        status_style(k, cfg),
                    ));
                }
                if let Some(t) = term {
                    if !name.contains(&t.address) {
                        spans.push(Span::raw(format!(" \u{b7} {}", t.address)));
                    }
                }
                spans
            } else {
                vec![Span::raw(ellipsize(label, budget))]
            };
            if let Some(kind) = kind.filter(|_| !in_stack) {
                title_spans.push(Span::raw(" "));
                title_spans.push(status_span(kind, cfg));
                if show_word {
                    title_spans.push(Span::styled(
                        format!(" {}", status_word(kind)),
                        status_style(kind, cfg),
                    ));
                }
            }
            if !demo_suffix.is_empty() {
                title_spans.push(Span::styled(
                    demo_suffix,
                    Style::default().fg(color(&cfg.palette.dim)),
                ));
            }
            if !read_suffix.is_empty() {
                title_spans.push(Span::styled(
                    read_suffix,
                    status_style(StatusKind::Error, cfg),
                ));
            }
            if !scroll_suffix.is_empty() {
                title_spans.push(Span::styled(
                    scroll_suffix,
                    Style::default().fg(color(&cfg.palette.accent)),
                ));
            }
            let block = pane.block_line_edges(
                Line::from(title_spans),
                is_selected && app.focused(),
                outer_borders(area, pane_area),
            )
                .style(Style::default().fg(color(&cfg.palette.foreground)).bg(color(&cfg.palette.background)));
            let inner = block.inner(area);
            f.render_widget(block, area);
            // Attached live terminal (#287, mode A): the VT
            // grid fills the pane interior and the cursor is
            // the program's own — no synthetic input row, no
            // draft. Polling + draft below is the fallback
            // (demo, attach unavailable, non-selected split).
            if is_selected && snap.live {
                if let Some(grid) = attach_grid {
                    // Grid-sized area: draw inner can be a
                    // column wider than the grid at a
                    // borderless screen edge; the extra
                    // column is blank, not wrapped content.
                    selection_wrap = Some(SelectionWrap {
                        area: ratatui::layout::Rect {
                            width: inner.width.min(grid.cols),
                            height: inner.height.min(grid.rows),
                            ..inner
                        },
                        wrapped: (0..inner.height.min(grid.rows))
                            .map(|row| grid.row_wrapped(row))
                            .collect(),
                    });
                    grid.render(
                        f.buffer_mut(),
                        inner,
                        color(&cfg.palette.foreground),
                        color(&cfg.palette.background),
                    );
                    if app.focused() && !mod_input_focused {
                        if let Some((cx, cy)) = grid.cursor(inner) {
                            f.set_cursor_position((cx, cy));
                        }
                    }
                    continue;
                }
            }
            // Input sits directly under the last output line
            // (#58 follow-up), selected pane only. A trailing
            // shell prompt in the output becomes the input
            // row's PS1 (#96), not a duplicated line above it.
            let (prompt, output_len) = match term {
                // #90: demo prompt is labelled, never a bare
                // PS1 that implies a real shell is listening.
                Some(t) if is_selected && !snap.live => {
                    ("demo$ ".to_string(), shell_prompt(&t.output).1)
                }
                Some(t) if is_selected => shell_prompt(&t.output),
                Some(t) => (String::new(), t.output.len()),
                None => (shell_prompt(&[]).0, 0),
            };
            let (output_rows, input_row) = if is_selected {
                match input_row_y(inner, output_len) {
                    Some(y) if inner.height >= 2 => (
                        ratatui::layout::Rect { height: y - inner.y, ..inner },
                        Some(ratatui::layout::Rect { y, height: 1, ..inner }),
                    ),
                    _ => (inner, None),
                }
            } else {
                (inner, None)
            };
            // Content-cropped window (#74): a 200x120 agent
            // screen centers its UI far from the tail, so the
            // plain tail window renders blank. pane_window
            // follows the tail for shells/streaming and crops
            // to the densest window for centered agent TUIs.
            let lines: Vec<Line> = term
                .map(|t| {
                    ratatui_shell::pane_window(
                        &t.output[..output_len],
                        output_rows.height as usize,
                        output_rows.width as usize,
                    )
                    .into_iter()
                    .map(Line::from)
                    .collect()
                })
                .unwrap_or_default();
            f.render_widget(Paragraph::new(lines), output_rows);
            if let Some(row) = input_row {
                if let Some((cx, cy)) = draw_input_row(f, row, app, cfg, &prompt) {
                    if !mod_input_focused {
                        f.set_cursor_position((cx, cy));
                    }
                }
            }
        }
        // Pinned tab, pane gone (slice 2): honest
        // unavailable state over the output area — never
        // another terminal's output, never dropped. It
        // reconnects by address when the pane returns;
        // unpin = close tab / prefix+Shift+p.
        if let Some(pin) = app.pin_unavailable(&snap) {
            let area = output_area;
            if area.width >= 20 && area.height >= 5 {
                let inner = ratatui::layout::Rect {
                    x: area.x + 2,
                    y: area.y + 2,
                    width: area.width.saturating_sub(4),
                    height: area.height.saturating_sub(3),
                };
                let lines = vec![
                    Line::from(Span::styled(
                        format!("{}\u{b7}{} \u{2014} unavailable", pin.machine, pin.name),
                        status_style(StatusKind::Error, cfg),
                    )),
                    Line::from(Span::styled(
                        ellipsize(
                            &format!("pane {} on {} not in snapshot (machine offline or pane gone)", pin.address, pin.machine),
                            inner.width as usize,
                        ),
                        dim_style,
                    )),
                    Line::from(Span::styled(
                        "pin kept \u{2014} reconnects when it returns; unpin: close tab / prefix+Shift+p",
                        dim_style,
                    )),
                ];
                f.render_widget(
                    ratatui::widgets::Clear,
                    ratatui::layout::Rect {
                        x: area.x + 1,
                        y: area.y + 1,
                        width: area.width.saturating_sub(1),
                        height: area.height.saturating_sub(1),
                    },
                );
                f.render_widget(
                    Paragraph::new(lines).style(
                        Style::default().bg(color(&cfg.palette.background)),
                    ),
                    inner,
                );
            }
        }
    } else if app.focused() {
        // No split output pane: input still lives inside the
        // main pane's last interior row, not the status bar.
        let inner = main_inner;
        if inner.height >= 1 && inner.width >= 3 {
            let row = ratatui::layout::Rect {
                y: inner.y + inner.height - 1,
                height: 1,
                ..inner
            };
            let prompt = if snap.live {
                snap.terminals.get(app.selected)
                    .map(|t| shell_prompt(&t.output).0)
                    .unwrap_or_else(|| shell_prompt(&[]).0)
            } else {
                "demo$ ".to_string()
            };
            if let Some((cx, cy)) = draw_input_row(f, row, app, cfg, &prompt) {
                if !mod_input_focused {
                    f.set_cursor_position((cx, cy));
                }
            }
        }
    }
    // Sidebar/mod shared column (and any other touching
    // borders) become proper ┬/┴/├/┤ junctions.
    ratatui_shell::merge_border_junctions(f.buffer_mut(), pane_area);
    // Focused divider glow (refs #398, audit 10): heavy
    // glyph + bold identity, zero geometry. Colour alone
    // was indistinguishable (divider already tinted).
    if bordered {
        let glow = current_space_color(app, snap, cfg);
        let mut cells: Vec<(u16, u16)> = Vec::new();
        if cfg.sidebar_visible && cols[0].width > 0 {
            let x = cols[0].x + cols[0].width - 1;
            if x > pane_area.x && x < pane_area.x + pane_area.width - 1 {
                for y in pane_area.y..pane_area.y + pane_area.height {
                    cells.push((x, y));
                }
            }
        }
        if let Some(output) = geo.output {
            if let Some(panes) = visible_panes(app, snap, output, bordered) {
                if panes.len() > 1 {
                    if let Some((_, area)) = panes.iter().find(|(i, _)| *i == app.selected) {
                        for x in area.x..area.x + area.width {
                            cells.push((x, area.y));
                            cells.push((x, area.y + area.height - 1));
                        }
                        for y in area.y..area.y + area.height {
                            cells.push((area.x, y));
                            cells.push((area.x + area.width - 1, y));
                        }
                    }
                }
            }
        }
        for (x, y) in cells {
            if x < f.area().width && y < f.area().height {
                let cell = &mut f.buffer_mut()[(x, y)];
                match cell.symbol() {
                    "\u{2502}" => { cell.set_symbol("\u{2503}"); }
                    "\u{2500}" => { cell.set_symbol("\u{2501}"); }
                    "\u{252c}" | "\u{2534}" | "\u{251c}" | "\u{2524}" | "\u{253c}" => {}
                    _ => continue,
                }
                cell.set_style(Style::default().fg(glow).add_modifier(Modifier::BOLD));
            }
        }
    }
    // Dock separator corners (#195): the shared border cell
    // is overwritten by the later-drawn pane corner and its
    // neighbour is a title space, so junction merging cannot
    // see the tee. Stamp it explicitly.
    if bordered && geo.main.width > 0 && geo.main.height > 0 {
        let top = pane_area.y;
        let bottom = pane_area.y + pane_area.height.saturating_sub(1);
        let stamps: &[(u16, u16, &str)] = match geo.dock {
            ModDock::Right => &[(geo.main.x, top, "┬"), (geo.main.x, bottom, "┴")],
            ModDock::Left => &[
                (geo.main.x + geo.main.width - 1, top, "┬"),
                (geo.main.x + geo.main.width - 1, bottom, "┴"),
            ],
            ModDock::Bottom => &[
                (geo.main.x, geo.main.y, "├"),
                (geo.main.x + geo.main.width - 1, geo.main.y, "┤"),
            ],
            ModDock::Top => &[
                (geo.main.x, geo.main.y + geo.main.height - 1, "├"),
                (
                    geo.main.x + geo.main.width - 1,
                    geo.main.y + geo.main.height - 1,
                    "┤",
                ),
            ],
            _ => &[],
        };
        for (x, y, glyph) in stamps {
            // #314: no tee glyph on a far-left/far-right
            // outer column (bottom/top dock divider ends
            // flush there); internal stamps unchanged.
            if *x > pane_area.x
                && *x < pane_area.x + pane_area.width.saturating_sub(1)
                && *y >= pane_area.y
                && *y < pane_area.y + pane_area.height
            {
                f.buffer_mut()[(*x, *y)].set_symbol(glyph);
            }
        }
    }

    // M1 pane/mod header icons (refs #301), stamped after
    // junction merging + dock tees so neither rewrites
    // them: split beside |, split below -, maximize,
    // close × at each pane's top-right, flush to the edge.
    {
        let targets: Vec<ChromeTarget> = chrome_targets(f.area(), cfg, app, snap, layout)
            .into_iter()
            .filter(|t| {
                matches!(
                    t.kind,
                    ChromeKind::SplitBeside(_)
                        | ChromeKind::SplitBelow(_)
                        | ChromeKind::ZoomPane(_)
                        | ChromeKind::StackPane(_)
                        | ChromeKind::PinPane(_)
                        | ChromeKind::ClosePane(_)
                        | ChromeKind::CloseMod
                        | ChromeKind::ModPicker
                )
            })
            .collect();
        stamp_chrome(f, &targets, app, cfg, color(&cfg.palette.background));
    }

    if cfg.show_status_bar {
        // Bottom status/help bar (#163): Focus pill first
        // (Pane/Sidebar/Mod/Overlay, upstream naming), or
        // Prefix…/Locked while those flags are set, then
        // hints naming the configured prefix — never a
        // hard-coded Ctrl+B, never vim mode labels.
        let chrome = color(&cfg.palette.chrome);
        let pretty = prefix_short_label(&cfg.prefix);
        // Short hint variants below 100 cols so hints + count
        // fit whole at 60/80 instead of truncating mid-chord.
        // M1 chrome icons (#301) take 6 more cells in full
        // mode, so short hints run to 110 there.
        let narrow = geo.status_bar.width
            < if cfg.click_bar == config::ClickBar::Full { 110 } else { 100 };
        // Typing target named persistently in the pill, not
        // only in transient "sent to …" feedback.
        // Unavailable pin: pill says unavailable, never
        // the fallback terminal selection points at.
        let pin_down = app.pin_unavailable(snap);
        let target_owned;
        let target = match &pin_down {
            Some(_) => {
                target_owned = "unavailable".to_string();
                Some(target_owned.as_str())
            }
            None => snap
                .terminals
                .get(app.selected)
                .map(|t| t.address.as_str()),
        };
        let pane_pill = pane_pill_label(snap, app.selected, pin_down.is_some());
        let (mode, hints): (String, String) = if overlays.top_input().is_some()
            && !app.locked
            && !app.prefix_pending
            && app.picker.is_none()
            && app.help.is_none()
            && app.menu.is_none()
        {
            (
                mode_pill("Overlay", target),
                if overlays
                    .top_input()
                    .is_some_and(|(_, _, k)| k == "textarea")
                {
                    " Esc blur\u{b7}^Enter submit".into()
                } else {
                    " Esc blur\u{b7}Enter submit".into()
                },
            )
        } else if mod_input_focused
            && !app.locked
            && !app.prefix_pending
            && app.picker.is_none()
            && app.help.is_none()
            && overlays.top_modal().is_none()
        {
            (
                mode_pill("Mod", target),
                if watcher.node.focused_input_kind() == Some("textarea") {
                    " Esc pane\u{b7}^Enter submit".into()
                } else {
                    " Esc pane\u{b7}Enter submit".into()
                },
            )
        } else if app.zoom.is_some() {
            (mode_pill("Zoom", target), format!(" {pretty} z back"))
        } else if stack_active(app, snap)
            && !app.locked
            && !app.prefix_pending
            && app.picker.is_none()
            && app.help.is_none()
        {
            // Stack pill (refs #351): mode + typing target,
            // cycle/split routes named.
            (
                mode_pill("Stack", target),
                if narrow {
                    format!(" {pretty} j/k\u{00b7}Shift+s split")
                } else {
                    format!(
                        " {pretty} j/k cycle\u{00b7}click title\u{00b7}{pretty} Shift+s split view"
                    )
                },
            )
        } else if app.locked && narrow {
            (mode_pill("Locked", target), " ^G unlock".into())
        } else if app.prefix_pending && narrow {
            (mode_pill("Prefix\u{2026}", target), " one key\u{00b7}Esc\u{00b7}?\u{00b7}q quit".into())
        } else if app.picker.is_some() && narrow {
            (mode_pill("Overlay", target), " j/k\u{00b7}Enter\u{00b7}Esc".into())
        } else if app.help.is_some() && narrow {
            (mode_pill("Overlay", target), " help\u{00b7}Esc close".into())
        } else if app.focused() && narrow {
            (
                pane_pill.clone(),
                if geo.status_bar.width < 70 {
                    // 60-col bar + chrome icons (#301):
                    // pill + short hints + count fit whole.
                    format!(" {pretty}? help")
                } else if snap.live {
                    format!(" raw keys\u{00b7}click bar focus\u{00b7}{pretty}?")
                } else {
                    format!(" Enter echo (demo)\u{00b7}{pretty}? help")
                },
            )
        } else if app.focus_pane == FocusPane::Mod && narrow && !app.locked && !app.prefix_pending {
            (mode_pill("Mod", target), format!(" Tab Pane\u{00b7}{pretty} hjkl\u{00b7}{pretty}?"))
        } else if narrow && !app.locked && !app.prefix_pending && app.picker.is_none()
            && overlays.top_modal().is_none() && app.help.is_none() && !app.focused()
        {
            (
                mode_pill("Sidebar", target),
                if app.selected_machine.is_some() {
                    " j/k\u{00b7}Enter new\u{00b7}y\u{00b7}f\u{00b7}m".to_string()
                } else if geo.status_bar.width < 70 {
                    // 60-col bar + fixed CM slot: drop Enter so
                    // pill + hints + count still fit whole.
                    format!(
                        " Tab {}\u{00b7}j/k\u{00b7}{pretty}?",
                        if layout.mod_shown() { "Mod" } else { "Pane" }
                    )
                } else {
                    format!(
                        " Tab {}\u{00b7}j/k\u{00b7}Enter\u{00b7}{pretty}?",
                        if layout.mod_shown() { "Mod" } else { "Pane" }
                    )
                },
            )
        } else if app.locked {
            (
                mode_pill("Locked", target),
                " keys reserved for program·^G unlock".into(),
            )
        } else if app.prefix_pending {
            (
                mode_pill("Prefix…", target),
                format!(" {pretty} then one key·Esc back·? help·q quit"),
            )
        } else if app.picker.is_some() {
            (mode_pill("Overlay", target), " mods·j/k move·Enter switch·Esc cancel".into())
        } else if overlays.top_modal().is_some() {
            (mode_pill("Overlay", target), " mod overlay·Esc close".into())
        } else if app.help.is_some() {
            (mode_pill("Overlay", target), " help·Esc/q/? close·j/k scroll".into())
        } else if app.focused() {
            (
                pane_pill.clone(),
                if snap.live {
                    format!(" raw keys·Tab/Esc program·{pretty} Tab focus·click status bar focus·{pretty}? help")
                } else {
                    format!(" Enter echo (demo only)·Tab/Esc program·{pretty} Tab focus·{pretty}? help")
                },
            )
        } else if app.focus_pane == FocusPane::Mod {
            (
                mode_pill("Mod", target),
                format!(" Tab Pane·Shift-Tab Sidebar·{pretty} hjkl focus·{pretty}? help"),
            )
        } else {
            (
                mode_pill("Sidebar", target),
                if app.selected_machine.is_some() {
                    " j/k machine·Enter new·y copy·f focus·h/l fold·m next ".to_string()
                } else {
                    format!(
                        " Tab {}·j/k select·Enter Pane·{pretty}? help·{pretty} q quit",
                        if layout.mod_shown() { "Mod" } else { "Pane" }
                    )
                },
            )
        };
        // Hover hint (refs #301): the chrome symbol under
        // the pointer names itself + its shortcut here.
        let hints = match app.hover_chrome.and_then(|kind| {
            chrome_targets(f.area(), cfg, app, snap, layout)
                .into_iter()
                .find(|t| t.kind == kind)
        }) {
            Some(t) => format!(" {}\u{00b7}{}", t.label, t.hint),
            None => hints,
        };
        // Compact detail: │ and · carry no padding spaces;
        // normal connected state earns no cells at all
        // (see status_detail).
        let detail = status_detail(
            snap.live,
            snap.hc_missing,
            &snap.source,
            events_label,
            watcher.reloads,
            cfg.icons,
            last_action,
            watcher
                .last_error
                .as_ref()
                .map(|e| format!("mod error: {e}"))
                .or_else(|| watcher.adapter_warnings.first().cloned()),
            if layout.mod_shown() {
                watcher.timer_count()
            } else {
                0
            },
        );
        let count = format!(
            "│{} term{}",
            snap.terminals.len(),
            if snap.terminals.len() == 1 { "" } else { "s" }
        );
        // herdr-cm indicator: fixed 3-cell slot at the right
        // edge, always reserved (segments fit into the rest),
        // so CM on/off never shifts the bar. Error only when
        // the docked watcher itself is herdr-cm — another
        // mod's error is never attributed to CM.
        let watcher_name = mod_short_name(&watcher.path);
        let cm = cm_state(
            cm_active(
                layout.mod_dock == ModDock::Hidden,
                layout.mod_name.as_deref(),
                &watcher_name,
                &overlays.names(),
            ),
            layout.mod_dock != ModDock::Hidden
                && cm_active(false, layout.mod_name.as_deref(), &watcher_name, &[])
                && watcher.last_error.is_some(),
            snap.live,
        );
        let cm_text = cm_indicator(cm, cfg.icons);
        // Selected-terminal status, icon+color+word, wide
        // bars only (#314: word where there is room; tight
        // bars keep sidebar/title icon+color + CM slot).
        // Demo/stale is labelled, never dressed as live.
        let status_seg = if geo.status_bar.width >= 110 {
            let (kind, word) = if !snap.live {
                (StatusKind::Demo, if snap.hc_missing { "no hc" } else { "demo" })
            } else if snap.stale {
                (StatusKind::Demo, "stale")
            } else {
                match snap
                    .terminals
                    .get(app.selected)
                    .and_then(|t| status_kind(t.status.as_deref()))
                {
                    Some(kind) => (kind, status_word(kind)),
                    None => (StatusKind::Unknown, status_word(StatusKind::Unknown)),
                }
            };
            Some((
                format!("│{} {}", status_symbol(kind, cfg.icons), word),
                status_segment_kind(kind),
            ))
        } else {
            None
        };
        // Pane pill: machine identity fill; other pills
        // keep the shown space identity.
        let pill_fill = if app.focused() && mode == pane_pill {
            machine_color_hex(
                &snap
                    .terminals
                    .get(app.selected)
                    .map(|t| terminal_machine_id(snap, t))
                    .unwrap_or_else(|| "local".into()),
                cfg,
            )
            .map(|hex| color(&hex))
            .unwrap_or_else(|| color(&cfg.palette.accent))
        } else {
            current_space_color(app, snap, cfg)
        };
        let line = Line::from(
            fit_status_segments(
                status_line_segments(mode, hints, count, detail, status_seg, last_action.is_some()),
                (geo.status_bar.width as usize)
                    .saturating_sub(status_chrome_reserve(cfg, app, geo.status_bar.width)),
            )
                .into_iter()
                .map(|(text, kind)| {
                    let style = match kind {
                        0 => {
                            let fill = pill_fill;
                            Style::default()
                                .fg(fg_on(fill))
                                .bg(fill)
                                .add_modifier(Modifier::BOLD)
                        }
                        2 => Style::default().fg(color(&cfg.palette.dim)).bg(chrome),
                        3 => status_style(StatusKind::Working, cfg).bg(chrome),
                        4 => status_style(StatusKind::Blocked, cfg).bg(chrome),
                        5 => status_style(StatusKind::Idle, cfg).bg(chrome),
                        6 => status_style(StatusKind::Error, cfg).bg(chrome),
                        _ => Style::default()
                            .fg(color(&cfg.palette.foreground))
                            .bg(chrome),
                    };
                    Span::styled(text, style)
                })
                .collect::<Vec<_>>(),
        );
        f.render_widget(
            Paragraph::new(line).style(Style::default().bg(chrome)),
            geo.status_bar,
        );
        if geo.status_bar.width >= 4 {
            let slot = ratatui::layout::Rect {
                x: geo.status_bar.x + geo.status_bar.width - 3,
                width: 3,
                ..geo.status_bar
            };
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    cm_text,
                    cm_style(cm, cfg).bg(chrome),
                )))
                .style(Style::default().bg(chrome)),
                slot,
            );
            // CM hover/press (refs #301): the slot itself
            // is a target (click opens the menu).
            if app.hover_chrome == Some(ChromeKind::Cm)
                || app.pressed_chrome == Some(ChromeKind::Cm)
            {
                let bg = if app.pressed_chrome == Some(ChromeKind::Cm) {
                    color(&cfg.palette.accent)
                } else {
                    color(&cfg.palette.selection)
                };
                for dx in 0..3 {
                    f.buffer_mut()[(slot.x + dx, slot.y)].set_bg(bg);
                }
            }
        }
        // Mod badge (refs #355): left of the icon cluster,
        // semantic color / accent pill; hover + press
        // backgrounds like CM. Rendered in every click_bar
        // mode — off only removes the click target.
        if let (Some(badge), Some((x, cells, display))) = (
            &app.badge,
            badge_layout(cfg, app, geo.status_bar.width),
        ) {
            let slot = ratatui::layout::Rect {
                x: geo.status_bar.x + x as u16,
                width: cells as u16,
                ..geo.status_bar
            };
            // Semantic glyphs sit on the chrome bg; the
            // accent pill keeps its own bg.
            let mut style = badge_style(&badge.text, cfg);
            if badge_kind(&badge.text).is_some() {
                style = style.bg(chrome);
            }
            if app.pressed_chrome == Some(ChromeKind::ModBadge) {
                let accent = color(&cfg.palette.accent);
                style = Style::default()
                    .fg(fg_on(accent))
                    .bg(accent)
                    .add_modifier(Modifier::BOLD);
            } else if app.hover_chrome == Some(ChromeKind::ModBadge) {
                style = style.bg(color(&cfg.palette.selection));
                if badge_kind(&badge.text).is_none() {
                    style = style.fg(color(&cfg.palette.accent));
                }
            }
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(display, style)))
                    .style(Style::default().bg(chrome)),
                slot,
            );
        }
        // Status-bar chrome icons (refs #301): ≡?r◆◀
        // left of the CM slot, colour = clickable.
        let targets: Vec<ChromeTarget> = chrome_targets(f.area(), cfg, app, snap, layout)
            .into_iter()
            .filter(|t| {
                t.y == geo.status_bar.y
                    && matches!(
                        t.kind,
                        ChromeKind::Menu
                            | ChromeKind::Help
                            | ChromeKind::Refresh
                            | ChromeKind::ModPicker
                            | ChromeKind::ToggleSidebar
                    )
            })
            .collect();
        stamp_chrome(f, &targets, app, cfg, chrome);
    }
    // Needs-you / next-action strips (#398): reserved
    // rows above the status bar (geometry already shrank
    // the pane); drawn only while showing.
    {
        let chrome = color(&cfg.palette.chrome);
        for (i, (text, needs_you)) in strips.iter().enumerate() {
            let y = geo.strips.y + i as u16;
            if y >= geo.strips.y + geo.strips.height {
                break;
            }
            let style = if *needs_you {
                status_style(StatusKind::Blocked, cfg)
                    .bg(chrome)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(color(&cfg.palette.foreground)).bg(chrome)
            };
            let area = ratatui::layout::Rect {
                x: geo.strips.x,
                y,
                width: geo.strips.width,
                height: 1,
            };
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    ellipsize(text, area.width as usize),
                    style,
                )))
                .style(Style::default().bg(chrome)),
                area,
            );
        }
    }
    // ≡ menu (refs #301) above panes/bars, below
    // help/picker (mutually exclusive in practice).
    draw_menu(f, cfg, app, snap, layout);
    if let Some(sel) = selection.filter(|s| s.is_drag()) {
        highlight_selection(f.buffer_mut(), sel);
    }
    // Mod overlays (#192) over the panes; built-in help /
    // picker still draw above them.
    overlays.draw(f, cfg);
    if which_key_visible(app, cfg, std::time::Instant::now()) {
        draw_which_key(f, cfg, app, snap, watcher);
    }
    // Help overlay last: over panes, bars and selection (#152).
    if let Some(lines) = &app.help {
        draw_help(f, cfg, lines, app.help_scroll);
    }
    // Mod picker overlay (#175): modal over everything.
    if let Some(picker) = &app.picker {
        draw_picker(
            f,
            cfg,
            picker,
            &mod_short_name(&watcher.path),
            &overlays.names(),
        );
    }
    selection_wrap
}

/// Render one frame to a plain-text snapshot (no TTY needed).
/// Used by CI (GitHub Actions + asciinema) to prove the TUI draws,
/// and to attach a readable snapshot artifact to the workflow run.
fn snapshot(args: &Args) -> Result<(), String> {
    let mut snap = args.snapshot();
    let mut app = App::default();
    app.restore_pins(&args.cfg);
    app.apply_space_fold_cfg(&args.cfg, &snap);
    app.apply_stack_cfg(&args.cfg);
    let layout = args.initial_layout();
    app.start_focus_pref(args.cfg.sidebar_visible, snap.terminals.len(), args.cfg.start_focus, args.cfg.start_locked, layout.mod_shown());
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
                app.badge = text
                    .as_deref()
                    .and_then(sanitize_badge)
                    .map(|clean| {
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
                        ModBadge {
                            text: clean,
                            owner,
                            mod_name,
                            hotkey: hotkeys.first().map(|(key, _)| {
                                pretty_mod_hotkey(key, &args.cfg)
                            }),
                        }
                    });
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
    let mut hitboxes = Vec::new();
    terminal
        .draw(|f| { let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, events_label(&snap, None), &args.cfg, None, &layout, &mut overlays, None); })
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

fn chord_for_key(key: &crossterm::event::KeyEvent) -> Option<config::Chord> {
    // Normalize like parse_chord (#83): uppercase implies
    // shift, a shifted glyph (`}`, `?`) is base+shift whether
    // or not the terminal reported SHIFT with it.
    let mut implied_shift = false;
    let name = match key.code {
        KeyCode::Char(c) => {
            if c.is_uppercase() {
                implied_shift = true;
                c.to_lowercase().collect()
            } else if let Some(base) = config::shifted_symbol_base(c) {
                implied_shift = true;
                base.to_string()
            } else {
                c.to_string()
            }
        }
        KeyCode::Esc => "esc".into(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::BackTab => "tab".into(),
        KeyCode::Backspace => "backspace".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pageup".into(),
        KeyCode::PageDown => "pagedown".into(),
        KeyCode::F(n) => format!("f{n}"),
        _ => return None,
    };
    Some(config::Chord {
        prefix: false,
        ctrl: key.modifiers.contains(KeyModifiers::CONTROL),
        alt: key.modifiers.contains(KeyModifiers::ALT),
        shift: implied_shift
            || key.modifiers.contains(KeyModifiers::SHIFT)
            || matches!(key.code, KeyCode::BackTab),
        cmd: key.modifiers.contains(KeyModifiers::SUPER)
            || key.modifiers.contains(KeyModifiers::META),
        key: name,
    })
}

/// What one keypress means (#83): a dispatched binding always
/// consumes the key — it must never also run the built-in
/// handler or the selection keys.
#[derive(Debug, PartialEq)]
enum KeyDispatch {
    /// Run this action; skip every other handler.
    Action(config::Action),
    /// The prefix key: wait for the next key, swallow this one.
    Prefix,
    /// Prefix sequence with no binding: swallow, report it.
    Consumed(config::Chord),
    /// Prefix pending + Esc with no unfocus binding: cancel.
    PrefixCancel,
    /// No binding claimed the key: selection keys, Ctrl+C and
    /// the built-in handler may run.
    Fallthrough,
}

fn resolve_key_dispatch(
    chord: &config::Chord,
    prefix_pending: bool,
    focused: bool,
    prefix_chord: &config::Chord,
    has_prefix_bindings: bool,
    lookup: impl Fn(&config::Chord) -> Option<config::Action>,
) -> KeyDispatch {
    if prefix_pending {
        // prefix+prefix: literal prefix for the Pane,
        // reserved until raw attach (honest status, the
        // action handler must not fake delivery). A user
        // binding for the sequence still wins.
        if chord == prefix_chord {
            let mut pc = chord.clone();
            pc.prefix = true;
            if let Some(action) = lookup(&pc) {
                return KeyDispatch::Action(action);
            }
            return KeyDispatch::Action(config::Action::SendPrefix);
        }
        let mut pc = chord.clone();
        pc.prefix = true;
        return match lookup(&pc) {
            Some(action) => KeyDispatch::Action(action),
            // Esc cancels a pending prefix when no unfocus
            // binding claims it (core prefix+Esc unfocuses;
            // in Sidebar that is effectively a cancel).
            None if chord.key == "esc" && !chord.ctrl && !chord.alt && !chord.cmd => {
                KeyDispatch::PrefixCancel
            }
            None => KeyDispatch::Consumed(pc),
        };
    }
    if has_prefix_bindings && chord == prefix_chord {
        // An explicit binding for the prefix chord itself wins
        // over entering prefix mode (keys.json/mod choice).
        return match lookup(chord) {
            Some(action) => KeyDispatch::Action(action),
            None => KeyDispatch::Prefix,
        };
    }
    // While the pane is focused, plain typing is never stolen:
    // only the prefix key (above) and ctrl/alt/cmd chords are
    // intercepted.
    if !focused || chord.ctrl || chord.alt || chord.cmd {
        if let Some(action) = lookup(chord) {
            return KeyDispatch::Action(action);
        }
    }
    KeyDispatch::Fallthrough
}

/// Terminal restore (#84): raw mode + alternate screen +
/// mouse capture + bracketed paste must come off on every
/// exit path — normal return, early `?` after partial
/// setup, and panic. A static flag makes restore
/// idempotent so the panic hook and the RAII guard can
/// both attempt it; only the first actually runs.
static TERMINAL_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn restore_terminal() {
    use std::sync::atomic::Ordering;
    if !TERMINAL_ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut out = std::io::stdout();
    out.execute(DisableBracketedPaste).ok();
    out.execute(DisableMouseCapture).ok();
    out.execute(LeaveAlternateScreen).ok();
    out.execute(crossterm::cursor::Show).ok();
    disable_raw_mode().ok();
}

/// RAII guard: restores the terminal on drop, including
/// unwind and partial-setup error returns. `restore` is
/// injectable for tests.
struct TerminalGuard {
    restore: fn(),
    armed: bool,
}

impl TerminalGuard {
    fn new() -> Self {
        TerminalGuard { restore: restore_terminal, armed: true }
    }
    fn restore_now(&mut self) {
        if self.armed {
            self.armed = false;
            (self.restore)();
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        self.restore_now();
    }
}

/// Panic hook: restore the terminal *before* the default
/// hook prints, so the panic message lands on the normal
/// screen instead of vanishing into the alternate one.
/// Installed once per process, TUI only.
fn install_panic_restore_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // Only the main (TUI) thread's panic unwinds
            // run_tui; a background thread panic must not
            // tear down a still-running TUI.
            if std::thread::current().name() == Some("main") {
                restore_terminal();
            }
            prev(info);
        }));
    });
}

/// #123: plain run that cannot reach a live hc must notify
/// with the reason + remedy instead of silently dropping
/// into demo. Demo is explicit: `--demo`, or choosing it
/// here. Pure text builder for tests.
fn no_hc_notice(snap: &hc::Snapshot, binary: Option<&Path>) -> String {
    let mut out = String::new();
    out.push_str("no live herdr-core (hc) — not starting in demo.\n");
    // snap.source is labelled for the demo UI ("demo data
    // (…)"); in the notice we are NOT in demo, so show the
    // bare reason (#123).
    let reason = snap
        .source
        .strip_prefix("demo data (")
        .and_then(|r| r.strip_suffix(')'))
        .unwrap_or(&snap.source);
    out.push_str(&format!("Reason: {reason}\n"));
    match binary {
        Some(b) => out.push_str(&format!(
            "hc binary found: {} (auto-launch/socket did not connect; \
             check `hc server status`, $HC_SOCKET, or hc_path)\n",
            b.display()
        )),
        None => out.push_str(
            "hc binary: not found (checked hc_path, $HC_BIN, core \
             setting, PATH + usual install dirs, beside herdr-rtui, \
             login-shell PATH).\n\
             Install herdr-core from https://herdr.dev/ (manifest: \
             https://releases.herdr.dev/core/latest.json), or set \
             \"core\" in settings.json to an existing herdr-core, \
             then re-run: herdr-rtui\n",
        ),
    }
    out.push_str("Diagnose: herdr-rtui --debug\n");
    out
}

/// Gate before the TUI: Ok(true) = continue (live or explicit
/// demo choice), Ok(false) = user quit at the notice.
fn confirm_demo_or_quit(args: &Args, snap: &hc::Snapshot) -> Result<bool, String> {
    if args.demo || snap.live {
        return Ok(true);
    }
    let binary = hc::find_hc_binary(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref());
    let notice = no_hc_notice(snap, binary.as_deref());
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(format!(
            "{notice}Re-run with --demo for the labelled demo preview."
        ));
    }
    eprint!("{notice}");
    eprint!("Press Enter to continue in demo preview, or q + Enter to quit: ");
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) => Ok(false),
        Ok(_) => Ok(!matches!(line.trim(), "q" | "Q" | "quit")),
        Err(e) => Err(e.to_string()),
    }
}

fn run_tui(mut args: Args) -> Result<(), String> {
    // Auto-launch hc at most once per process (issue #33).
    let mut auto_launch_attempted = false;
    let mut snap = args.snapshot_auto(&mut auto_launch_attempted);
    // #123: notify + explicit demo choice, never silent demo.
    if !confirm_demo_or_quit(&args, &snap)? {
        return Ok(());
    }
    let mut app = App::default();
    app.restore_pins(&args.cfg);
    app.clamp(snap.terminals.len());
    app.apply_space_fold_cfg(&args.cfg, &snap);
    app.apply_stack_cfg(&args.cfg);
    let mut layout = args.initial_layout();
    app.start_focus_pref(args.cfg.sidebar_visible, snap.terminals.len(), args.cfg.start_focus, args.cfg.start_locked, layout.mod_shown());
    refresh_output(&mut snap, app.selected);
    // #192: explicit --mod of an overlay-declaring mod opens
    // as an overlay over the default frame; kept windows
    // (keep:true) reopen where they were dropped.
    // Explicit --mod overlay, or the settings default mod
    // (picker Shift+S) declaring an overlay: both open
    // floating over the default frame (#192).
    let explicit_overlay = args.explicit_overlay().or_else(|| {
        if args.mod_path.is_some() {
            return None;
        }
        let name = args
            .cfg
            .default_mod
            .as_ref()?
            .parent()?
            .file_name()?
            .to_str()?
            .to_string();
        config::picker_mods(config::exe_dir().as_deref(), &args.cfg.rtui_home)
            .into_iter()
            .find(|m| m.name == name && m.overlay.is_some())
    });
    let mut overlays = overlay::OverlayStack::default();
    // TUI: overlay mods get the async host-request dispatcher
    // too (snapshot/check stacks keep it off).
    overlays.host_requests = true;
    overlays.seed_remembered(&args.cfg.overlay_windows);
    let init_data = herdr_data(&snap, &app, &args);
    let mut watcher = if explicit_overlay.is_some() {
        args.default_watcher(init_data.clone(), true)?
    } else {
        args.watcher(init_data.clone(), true)?
    };
    let mut overlay_notice: Option<String> = None;
    if let Some(entry) = &explicit_overlay {
        match overlays.open_entry(
            entry,
            config::OverlaySpec::default(),
            serde_json::json!({}),
            &init_data,
            &args.cfg,
        ) {
            Ok(msg) => overlay_notice = Some(msg),
            Err(e) => overlay_notice = Some(format!("overlay failed: {e}")),
        }
    }
    for kept in args.cfg.overlay_windows.clone() {
        if explicit_overlay
            .as_ref()
            .is_some_and(|e| e.name == kept.mod_name)
        {
            continue;
        }
        let entries = config::picker_mods(
            config::exe_dir().as_deref(),
            &args.cfg.rtui_home,
        );
        if let Some(entry) = entries
            .iter()
            .find(|m| config::mod_name_is(&m.name, &kept.mod_name))
        {
            let spec = config::OverlaySpec {
                kind: Some(config::OverlayKind::Window),
                key: Some(kept.key.clone()),
                keep: true,
                ..Default::default()
            };
            if let Err(e) = overlays.open_entry(
                entry,
                spec,
                serde_json::json!({}),
                &init_data,
                &args.cfg,
            ) {
                overlay_notice = Some(format!("kept overlay {} failed: {e}", kept.mod_name));
            }
        }
    }
    let mut hitboxes: Vec<Hitbox> = Vec::new();
    // Config errors (invalid prefix, trap attempts, bad
    // start_*) surface in the status bar at startup, not
    // only in --check (#163 PR2).
    let mut last_action: Option<String> = overlay_notice.or_else(|| {
        args.cfg
            .report
            .errors
            .first()
            .map(|e| format!("config error: {e}"))
    });
    // terminal.send results arrive here (sent off-thread: hc may
    // wait seconds for a draft/quiet period before delivering).
    let (send_tx, send_rx) = std::sync::mpsc::channel::<String>();
    // Raw attach (#287 mode A): selected live terminal is
    // always attached at pane-interior size; grid + real
    // cursor replace polling/draft for that pane. Failure
    // records (address, reason) and falls back honestly —
    // no retry storm for the same terminal until selection
    // or socket changes.
    let (attach_tx, attach_rx) = std::sync::mpsc::channel::<attach::AttachEvent>();
    let mut attach_state: Option<(attach::AttachHandle, attach::VtGrid)> = None;
    let mut attach_failed: Option<(String, String)> = None;
    // Async host requests (herdr.hc) + notify rate limiting.
    let mut host_requests = HostRequestDispatcher::new();
    // Discovered once: config is fixed for the process,
    // and discovery probes candidates with --version.
    let hc_binary =
        hc::find_hc_binary(args.cfg.hc_path.as_deref(), args.cfg.core.as_deref());
    let mut notify_limiter = NotifyLimiter::default();
    // terminal.read poll results (#74): reads run off-thread
    // (2 s deadline) so a busy agent TUI cannot freeze the
    // UI; failures back off via read_poll_delay.
    let (read_tx, read_rx) =
        std::sync::mpsc::channel::<(String, Result<Vec<String>, String>)>();
    let mut read_in_flight: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    let mut read_failures: u32 = 0;
    let mut next_read_poll = std::time::Instant::now();
    // Live updates: background events.subscribe thread (live
    // only; demo never subscribes). Feed is (re)spawned whenever
    // the snapshot's socket appears/changes, stopped on demo.
    #[cfg_attr(not(unix), allow(unused_variables))]
    let (events_tx, events_rx) = std::sync::mpsc::channel::<hc::LiveEvent>();
    let mut feed: Option<(
        PathBuf,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    )> = None;
    let mut feed_state: Option<String> = None;
    let mut tick: u64 = 0;
    // Mouse text selection (drag to select, copy on release).
    let mut selection: Option<Selection> = None;
    // Mouse/keyboard pane resize (issue #22): live layout
    // seeded above from config + manifest (#195), persisted
    // on release / keypress.
    let mut resize_drag: Option<ResizeDrag> = None;
    // M1 chrome clicks (refs #301) queue the same Action
    // the keyboard would dispatch; the loop feeds them
    // through the one dispatch match next iteration, so
    // mouse and keys can never drift apart.
    let mut pending_actions: std::collections::VecDeque<config::Action> =
        std::collections::VecDeque::new();
    // Last rendered frame + attached-pane wrap map, captured
    // in the draw closure, for selection text extraction
    // (see copy_selection).
    let mut last_wrap: Option<SelectionWrap> = None;
    // Pane interiors captured at a Shift press (#350), for
    // cross-pane copy extraction.
    let mut selection_interiors: Option<Vec<ratatui::layout::Rect>> = None;
    let mut last_frame: Option<ratatui::buffer::Buffer> = None;

    // Terminal setup (#84): guard armed before the first
    // mode change, so a failure after raw mode / alternate
    // screen / mouse / paste still restores on drop; the
    // panic hook restores before printing a panic.
    install_panic_restore_hook();
    let mut guard = TerminalGuard::new();
    enable_raw_mode().map_err(|e| e.to_string())?;
    TERMINAL_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut stdout: Stdout = std::io::stdout();
    stdout
        .execute(EnterAlternateScreen)
        .and_then(|s| s.execute(EnableMouseCapture))
        .and_then(|s| s.execute(EnableBracketedPaste))
        .map_err(|e| e.to_string())?;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(|e| e.to_string())?;

    let result = (|| -> Result<(), String> {
        // Refresh snapshot + selected output + mod data together.
        macro_rules! refresh_all {
            () => {{
                // Keep last-good output across a re-snapshot
                // (#74: live too — a fresh snapshot has empty
                // output, and a failed read must not blank).
                let kept_output: Vec<(String, Vec<String>, Option<String>)> =
                    snap.terminals
                        .iter()
                        .map(|t| {
                            (t.address.clone(), t.output.clone(), t.read_error.clone())
                        })
                        .collect();
                // Demo new panes (#78) exist only locally: keep
                // them across a refresh (demo snapshot regenerates
                // t1-t3 only).
                let demo_extra: Vec<hc::Entry> = if snap.live {
                    Vec::new()
                } else {
                    snap.terminals
                        .iter()
                        .filter(|t| t.address.starts_with("demo-"))
                        .cloned()
                        .collect()
                };
                // Preserve the selected terminal across the
                // re-snapshot even on an unavailable pin tab,
                // where selected_address() is None (no typing
                // target): the fallback index must not drift
                // to another pane on reorder (refs #402).
                let selected_address = app.selected_address(&snap).or_else(|| {
                    snap.terminals.get(app.selected).map(|t| t.address.clone())
                });
                snap = args.snapshot_auto(&mut auto_launch_attempted);
                if !snap.live {
                    for extra in demo_extra {
                        if !snap.terminals.iter().any(|t| t.address == extra.address) {
                            snap.terminals.push(extra);
                        }
                    }
                }
                if let Some(address) = selected_address {
                    if let Some(i) =
                        snap.terminals.iter().position(|t| t.address == address)
                    {
                        app.selected = i;
                    }
                }
                for (address, output, read_error) in kept_output {
                    if let Some(t) = snap
                        .terminals
                        .iter_mut()
                        .find(|t| t.address == address)
                    {
                        if t.output.is_empty() {
                            t.output = output;
                            t.read_error = read_error;
                        }
                    }
                }
                app.clamp(snap.terminals.len());
                if app
                    .selected_machine
                    .is_some_and(|i| i >= machine_nodes(&snap).len())
                {
                    app.selected_machine = None;
                    if app.machine_focus {
                        app.machine_focus = false;
                        app.folded_machines.clear();
                    }
                }
                refresh_output(&mut snap, app.selected);
                refresh_split_output(&mut snap, &app);
                watcher.set_data(herdr_data(&snap, &app, &args));
                ensure_feed!();
            }};
        }
        // Spawn/stop the events thread to match the snapshot.
        macro_rules! ensure_feed {
            () => {{
                let want = if snap.live { snap.socket.clone() } else { None };
                let have = feed.as_ref().map(|(s, _)| s.clone());
                if want != have {
                    if let Some((_, stop)) = feed.take() {
                        stop.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    feed_state = None;
                    if let Some(socket) = want {
                        let stop = std::sync::Arc::new(
                            std::sync::atomic::AtomicBool::new(false),
                        );
                        #[cfg(unix)]
                        hc::spawn_events(socket.clone(), events_tx.clone(), stop.clone());
                        feed = Some((socket, stop));
                    }
                }
            }};
        }
        // Persist a finished resize; status says where it
        // landed, or that it is session-only and why.
        macro_rules! persist_layout {
            ($what:expr) => {{
                last_action = Some(match args.cfg.persist_layout(
                    layout.sidebar_width,
                    layout.mod_name.as_deref(),
                    (layout.mod_shown() && layout.mod_dock != ModDock::Main)
                        .then_some(layout.mod_size),
                ) {
                    Ok(path) => format!("{} (saved to {})", $what, path.display()),
                    Err(e) => format!("{} (session only: {e})", $what),
                });
            }};
        }
        // Open the mod picker (#175) over the current mod.
        macro_rules! open_picker {
            () => {{
                app.help = None;
                app.menu = None;
                let entries = config::picker_mods(
                    config::exe_dir().as_deref(),
                    &args.cfg.rtui_home,
                );
                // Preselect the running mod so Enter toggles
                // it off: dock mod, else the top overlay.
                let current = if layout.mod_dock != ModDock::Hidden {
                    mod_short_name(&watcher.path)
                } else {
                    overlays
                        .names()
                        .last()
                        .cloned()
                        .unwrap_or_else(|| mod_short_name(&watcher.path))
                };
                app.picker = Some(ModPicker::new(
                    entries,
                    &current,
                    layout.mod_dock != ModDock::Hidden || !overlays.names().is_empty(),
                ));
                last_action = Some(
                    "mod picker: j/k move, type to filter, Enter open/close, Esc cancel"
                        .into(),
                );
            }};
        }
        // Persist kept overlay windows (#192) after open /
        // drag / close; session-only note when unwritable.
        // Deferred to after the next draw so a just-opened
        // window persists its real rect, not (0,0).
        let mut kept_dirty = false;
        macro_rules! persist_kept {
            () => {{
                kept_dirty = true;
            }};
        }
        // Host effects from any mod session (#121/#192):
        // copy/open execute; openOverlay/closeOverlay drive
        // the stack; cx.close() closes the issuing mod only
        // (source tag: None = dock, Some(id) = that overlay),
        // program keeps running. Returns (status message,
        // quit requested) — every caller must break on quit
        // (cx.quit()).
        macro_rules! handle_effects {
            ($effects:expr) => {{
                let mut msgs: Vec<String> = Vec::new();
                let mut plain: Vec<ratatui_shell::HostEffect> = Vec::new();
                for (source, effect) in $effects {
                    match effect {
                        ratatui_shell::HostEffect::OpenOverlay { id, spec } => {
                            match overlays.open_from_spec(
                                id,
                                &spec,
                                &herdr_data(&snap, &app, &args),
                                &args.cfg,
                            ) {
                                Ok(msg) => {
                                    persist_kept!();
                                    msgs.push(msg);
                                }
                                Err(e) => msgs.push(format!("openOverlay failed: {e}")),
                            }
                        }
                        ratatui_shell::HostEffect::CloseOverlay(id) => {
                            if let Some((name, _, keep)) = overlays.close(&id) {
                                if keep {
                                    persist_kept!();
                                }
                                msgs.push(format!("overlay closed: {name}"));
                            }
                        }
                        ratatui_shell::HostEffect::CloseSelf => {
                            // Clock Close semantics: quit the
                            // MOD, not the program.
                            match &source {
                                Some(id) => {
                                    if let Some((name, _, keep)) =
                                        overlays.close(id)
                                    {
                                        if keep {
                                            persist_kept!();
                                        }
                                        msgs.push(format!(
                                            "mod off: {name} (closed) \u{2014} {} m picker",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    }
                                }
                                None => {
                                    if layout.mod_dock
                                        != ModDock::Hidden
                                    {
                                        let name = layout
                                            .mod_name
                                            .clone()
                                            .unwrap_or_else(|| {
                                                mod_short_name(
                                                    &watcher.path,
                                                )
                                            });
                                        layout.close_mod();
                                        app.picker = None;
                                        if app.focus_pane
                                            == FocusPane::Mod
                                        {
                                            if !app.focus(
                                                snap.terminals.len(),
                                            ) {
                                                app.focus_pane =
                                                    FocusPane::Sidebar;
                                            }
                                        }
                                        let default_note = if args
                                            .cfg
                                            .default_mod_explicit
                                            && args
                                                .cfg
                                                .default_mod
                                                .as_deref()
                                                .is_some_and(|d| {
                                                    mod_short_name(d)
                                                        == name
                                                })
                                        {
                                            " \u{00b7} default mod: returns on restart (Shift+S on none clears)"
                                        } else {
                                            ""
                                        };
                                        msgs.push(format!(
                                            "mod off: {name} (closed){default_note} \u{2014} {} m picker",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                        watcher.set_data(herdr_data(
                                            &snap, &app, &args,
                                        ));
                                    }
                                }
                            }
                        }
                        ratatui_shell::HostEffect::SetBadge(text) => {
                            // Last call wins across mods
                            // (upstream); owner tracked so
                            // closing/erroring the owner
                            // clears it (#355). An explicit
                            // clear from any mod clears, also
                            // upstream. Sanitized + capped
                            // here; empty after cleaning is
                            // a clear, never a crash.
                            match text
                                .as_deref()
                                .and_then(sanitize_badge)
                            {
                                Some(clean) => {
                                    let (owner, mod_name, hotkeys) =
                                        match &source {
                                            Some(id) => (
                                                BadgeOwner::Overlay(
                                                    id.clone(),
                                                ),
                                                overlays
                                                    .overlays
                                                    .iter()
                                                    .find(|o| &o.id == id)
                                                    .map(|o| {
                                                        o.name.clone()
                                                    })
                                                    .unwrap_or_else(
                                                        || "mod".into(),
                                                    ),
                                                overlays
                                                    .watcher_mut(id)
                                                    .map(|w| {
                                                        w.hotkeys.clone()
                                                    })
                                                    .unwrap_or_default(),
                                            ),
                                            None => (
                                                BadgeOwner::Dock,
                                                layout
                                                    .mod_name
                                                    .clone()
                                                    .unwrap_or_else(|| {
                                                        mod_short_name(
                                                            &watcher.path,
                                                        )
                                                    }),
                                                watcher.hotkeys.clone(),
                                            ),
                                        };
                                    app.badge = Some(ModBadge {
                                        text: clean,
                                        owner,
                                        mod_name,
                                        hotkey: hotkeys
                                            .first()
                                            .map(|(key, _)| {
                                                pretty_mod_hotkey(
                                                    key, &args.cfg,
                                                )
                                            }),
                                    });
                                }
                                None => app.badge = None,
                            }
                        }
                        ratatui_shell::HostEffect::RunCommand { name, args } => {
                            pending_actions.push_back(
                                config::Action::RunCommand(name, args));
                        }
                        other => plain.push(other),
                    }
                }
                let (msg, quit) =
                    execute_effects(&mut terminal, plain, &mut notify_limiter);
                if let Some(msg) = msg {
                    msgs.push(msg);
                }
                (
                    if msgs.is_empty() {
                        None
                    } else {
                        Some(msgs.join("; "))
                    },
                    quit,
                )
            }};
        }
        // Turn the dock mod off (picker re-select): full-width
        // terminal again; focus never stays on the vanished
        // mod pane. If it is the persisted default, say it
        // returns on restart and name the clear route.
        macro_rules! close_mod {
            ($why:expr) => {{
                let name = layout
                    .mod_name
                    .clone()
                    .unwrap_or_else(|| mod_short_name(&watcher.path));
                layout.close_mod();
                app.picker = None;
                if app.focus_pane == FocusPane::Mod {
                    if !app.focus(snap.terminals.len()) {
                        app.focus_pane = FocusPane::Sidebar;
                    }
                }
                let default_note = if args.cfg.default_mod_explicit
                    && args
                        .cfg
                        .default_mod
                        .as_deref()
                        .is_some_and(|d| mod_short_name(d) == name)
                {
                    " \u{00b7} default mod: returns on restart (Shift+S on none clears)"
                } else {
                    ""
                };
                last_action = Some(format!(
                    "mod off: {name} ({}){default_note} \u{2014} {} m picker",
                    $why,
                    prefix_label(&args.cfg.prefix)
                ));
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Execute an M1 chrome click (refs #301): select
        // the clicked pane/tab first where the action is
        // pane-addressed (split beside/below act on THAT
        // pane), then queue the keyboard Action.
        macro_rules! chrome_execute {
            ($kind:expr) => {{
                let kind: ChromeKind = $kind;
                match kind {
                    ChromeKind::NewTab => {
                        pending_actions.push_back(config::Action::NewTab)
                    }
                    ChromeKind::NewStackPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.focus_pane = FocusPane::Pane;
                        pending_actions
                            .push_back(config::Action::NewStackPane);
                    }
                    ChromeKind::CloseTab(i) => {
                        if app.switch_tab(i, &snap) {
                            refresh_output(&mut snap, app.selected);
                            refresh_split_output(&mut snap, &app);
                        }
                        pending_actions
                            .push_back(config::Action::CloseTabOnly);
                    }
                    ChromeKind::SplitBeside(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.focus_pane = FocusPane::Pane;
                        pending_actions
                            .push_back(config::Action::SplitVertical);
                    }
                    ChromeKind::SplitBelow(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.focus_pane = FocusPane::Pane;
                        pending_actions
                            .push_back(config::Action::SplitHorizontal);
                    }
                    ChromeKind::ZoomPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.focus_pane = FocusPane::Pane;
                        pending_actions
                            .push_back(config::Action::ZoomToggle);
                    }
                    ChromeKind::StackPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.focus_pane = FocusPane::Pane;
                        pending_actions
                            .push_back(config::Action::StackToggle);
                    }
                    ChromeKind::PinPane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.focus_pane = FocusPane::Pane;
                        pending_actions
                            .push_back(config::Action::PinToggle);
                    }
                    ChromeKind::PinTab(i) => {
                        if app.switch_tab(i, &snap) {
                            app.focus_pane = FocusPane::Pane;
                            last_action = Some(app.tab_label());
                        }
                    }
                    ChromeKind::ClosePane(i) => {
                        app.selected = i;
                        app.sidebar_scroll = None;
                        app.focus_pane = FocusPane::Pane;
                        pending_actions
                            .push_back(config::Action::CloseTab);
                    }
                    ChromeKind::ToggleSidebar => pending_actions
                        .push_back(config::Action::ToggleSidebar),
                    ChromeKind::ModPicker => {
                        app.menu = None;
                        pending_actions
                            .push_back(config::Action::ModPicker);
                    }
                    ChromeKind::CloseMod => {
                        pending_actions
                            .push_back(config::Action::CloseMod)
                    }
                    ChromeKind::Menu | ChromeKind::Cm => {
                        app.help = None;
                        app.picker = None;
                        app.menu = if app.menu.is_some() {
                            None
                        } else {
                            Some(0)
                        };
                        last_action = Some(if app.menu.is_some() {
                            "menu: j/k move, Enter run, Esc close".into()
                        } else {
                            "menu closed".into()
                        });
                    }
                    ChromeKind::Help => {
                        app.menu = None;
                        pending_actions.push_back(config::Action::Help);
                    }
                    ChromeKind::Refresh => pending_actions
                        .push_back(config::Action::Refresh),
                    ChromeKind::ReportIssue => pending_actions
                        .push_back(config::Action::ReportIssue),
                    ChromeKind::Quit => {
                        pending_actions.push_back(config::Action::Quit)
                    }
                    ChromeKind::ModBadge => {
                        app.menu = None;
                        if let Some(badge) = app.badge.clone() {
                            let overlay_open = match &badge.owner {
                                BadgeOwner::Overlay(id) => overlays
                                    .overlays
                                    .iter()
                                    .any(|o| &o.id == id),
                                BadgeOwner::Dock => false,
                            };
                            match badge_click(
                                &badge,
                                layout.mod_dock == ModDock::Hidden,
                                layout.mod_shown(),
                                overlay_open,
                                &prefix_label(&args.cfg.prefix),
                            ) {
                                BadgeClick::FocusDock => {
                                    app.focus_pane = FocusPane::Mod;
                                    last_action = Some(format!(
                                        "mod: {} (badge)",
                                        badge.mod_name
                                    ));
                                }
                                BadgeClick::RaiseOverlay(id) => {
                                    overlays.raise(&id);
                                    last_action = Some(format!(
                                        "mod: {} (badge)",
                                        badge.mod_name
                                    ));
                                }
                                BadgeClick::Feedback(msg) => {
                                    last_action = Some(msg);
                                }
                            }
                        }
                    }
                }
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Picker none: turn off EVERYTHING — dock mod and all
        // open overlays — naming what turned off.
        macro_rules! turn_off_all {
            () => {{
                let mut off: Vec<String> = Vec::new();
                if layout.mod_dock != ModDock::Hidden {
                    off.push(
                        layout
                            .mod_name
                            .clone()
                            .unwrap_or_else(|| mod_short_name(&watcher.path)),
                    );
                    layout.close_mod();
                }
                off.extend(overlays.close_all());
                persist_kept!();
                app.picker = None;
                if app.focus_pane == FocusPane::Mod {
                    if !app.focus(snap.terminals.len()) {
                        app.focus_pane = FocusPane::Sidebar;
                    }
                }
                last_action = Some(if off.is_empty() {
                    format!(
                        "mods already off \u{2014} {} m picker",
                        prefix_label(&args.cfg.prefix)
                    )
                } else {
                    format!(
                        "mods off: {} \u{2014} {} m picker",
                        off.join(", "),
                        prefix_label(&args.cfg.prefix)
                    )
                });
                watcher.set_data(herdr_data(&snap, &app, &args));
            }};
        }
        // Open a picker entry (#175): overlay-declaring mods
        // float (#192, dock untouched); other mods dock by
        // place/size (#195), or toggle off when re-selected.
        // Failure keeps the old mod and reports in the
        // overlay; success closes the picker and focuses Mod
        // only when the mod is focusable and actually shows
        // a pane — a non-focusable mod never steals typing.
        // Session only: settings change only via Shift+S.
        macro_rules! picker_choose {
            ($entry:expr) => {{
                let entry: config::ModInfo = $entry;
                if entry.overlay.is_some()
                    && overlays.names().iter().any(|n| n == &entry.name)
                {
                    // Re-selecting the current overlay mod
                    // turns it OFF (footer promise, every kind).
                    let closed = overlays.close_by_name(&entry.name);
                    persist_kept!();
                    app.picker = None;
                    last_action = Some(format!(
                        "mod off: {} (overlay closed) \u{2014} {} m picker",
                        closed.join(", "),
                        prefix_label(&args.cfg.prefix)
                    ));
                } else if entry.overlay.is_some() {
                    match overlays.open_entry(
                        &entry,
                        config::OverlaySpec::default(),
                        serde_json::json!({}),
                        &herdr_data(&snap, &app, &args),
                        &args.cfg,
                    ) {
                        Ok(msg) => {
                            app.picker = None;
                            persist_kept!();
                            last_action = Some(msg);
                        }
                        Err(e) => {
                            if let Some(picker) = &mut app.picker {
                                picker.error = Some(e.clone());
                                picker.notice = None;
                            }
                            last_action = Some(format!("overlay failed: {e}"));
                        }
                    }
                } else if layout.mod_dock != ModDock::Hidden
                    && layout.mod_name.as_deref() == Some(entry.name.as_str())
                {
                    close_mod!("re-selected");
                } else {
                    match switch_mod(
                        &mut watcher,
                        &entry,
                        herdr_data(&snap, &app, &args),
                    ) {
                        Ok(name) => {
                            args.mod_path = entry.main.clone();
                            app.picker = None;
                            let sidebar_width = layout.sidebar_width;
                            layout = LayoutState::docked(&args.cfg, &name, &entry);
                            layout.sidebar_width = sidebar_width;
                            if entry.focusable && layout.mod_shown() {
                                app.focus_pane = FocusPane::Mod;
                            } else if app.focus_pane == FocusPane::Mod
                                && !layout.mod_shown()
                            {
                                if !app.focus(snap.terminals.len()) {
                                    app.focus_pane = FocusPane::Sidebar;
                                }
                            }
                            last_action = Some(format!(
                                "mod: {} ({}; {} m picker)",
                                layout.dock_label(),
                                entry.source.label(),
                                prefix_label(&args.cfg.prefix)
                            ));
                            watcher.set_data(herdr_data(&snap, &app, &args));
                        }
                        Err(e) => {
                            if let Some(picker) = &mut app.picker {
                                picker.error = Some(e.clone());
                                picker.notice = None;
                            }
                            last_action =
                                Some(format!("mod switch failed: {e}"));
                        }
                    }
                }
            }};
        }
        ensure_feed!();
        // Mod Input (#413): last focused field id, so an
        // opt-in autofocus / focus() transition moves region
        // focus to the mod once — and prefix+Tab away is not
        // immediately stolen back.
        let mut prev_mod_input: Option<String> = None;
        loop {
            // #104: at the loop top, make the live input draft belong to
        // the selected terminal before anything is drawn or handled.
        app.sync_pin_tab_selection(&snap);
        app.sync_active_space(&snap);
        app.sync_input_draft(&snap);
        // Turned-off mod is truly off: no timers/hot-reload
        // until re-opened (watcher stays loaded for instant
        // re-open, but does not run).
        if layout.mod_dock != ModDock::Hidden {
            watcher.poll();
        }
        {
            let cur = if layout.mod_shown() {
                watcher.node.focused_input_id()
            } else {
                None
            };
            if cur.is_some() && cur != prev_mod_input {
                app.focus_pane = FocusPane::Mod;
            }
            prev_mod_input = cur;
        }
            // Overlay sessions tick beside the dock mod
            // (#192); queued self-close/open effects drain
            // here (timer openOverlay is gesture-dropped in
            // JS, self-close is allowed).
            {
                let data = herdr_data(&snap, &app, &args);
                let mut effects: Vec<(
                    Option<String>,
                    ratatui_shell::HostEffect,
                )> = watcher
                    .take_effects()
                    .into_iter()
                    .map(|e| (None::<String>, e))
                    .collect();
                effects.extend(
                    overlays
                        .poll(&data)
                        .into_iter()
                        .map(|(id, e)| (Some(id), e)),
                );
                let (msg, quit) = handle_effects!(effects);
                if quit {
                    break;
                }
                if let Some(msg) = msg {
                    last_action = Some(msg);
                }
                // Async host requests: dispatch queued herdr.hc
                // calls (dock + overlays) to the bounded pool,
                // then deliver finished results. Stale-session
                // deliveries (generation moved on / overlay
                // closed) are dropped, never settled into a
                // fresh session.
                let dock_generation = watcher.generation();
                let mut rejected: Vec<HostRequestDone> = Vec::new();
                for req in watcher.take_requests() {
                    if let Err(done) = host_requests.submit(
                        RequestTarget::Dock {
                            generation: dock_generation,
                        },
                        req,
                        &snap,
                        data.workdir.clone().map(PathBuf::from),
                        worktree_root(&args.cfg),
                        llm_config_path(),
                        hc_binary.clone(),
                    ) {
                        rejected.push(done);
                    }
                }
                for (overlay_id, generation, req) in
                    overlays.take_requests()
                {
                    if let Err(done) = host_requests.submit(
                        RequestTarget::Overlay {
                            id: overlay_id,
                            generation,
                        },
                        req,
                        &snap,
                        data.workdir.clone().map(PathBuf::from),
                        worktree_root(&args.cfg),
                        llm_config_path(),
                        hc_binary.clone(),
                    ) {
                        rejected.push(done);
                    }
                }
                rejected.extend(host_requests.drain_done());
                for done in rejected {
                    match &done.target {
                        RequestTarget::Dock { generation }
                            if *generation == watcher.generation() =>
                        {
                            watcher.deliver(done.id, done.result);
                        }
                        RequestTarget::Overlay { id, generation } => {
                            overlays.deliver(
                                id,
                                *generation,
                                done.id,
                                done.result,
                            );
                        }
                        _ => {}
                    }
                }
                // Deliveries may have queued notify/copy/open
                // effects from async continuations.
                let mut effects: Vec<(
                    Option<String>,
                    ratatui_shell::HostEffect,
                )> = watcher
                    .take_effects()
                    .into_iter()
                    .map(|e| (None::<String>, e))
                    .collect();
                effects.extend(
                    overlays
                        .poll(&data)
                        .into_iter()
                        .map(|(id, e)| (Some(id), e)),
                );
                let (msg, quit) = handle_effects!(effects);
                if quit {
                    break;
                }
                if let Some(msg) = msg {
                    last_action = Some(msg);
                }
                // Badge owner lifecycle (#355): closing,
                // switching, or erroring the owning mod
                // clears the badge before the next draw;
                // another mod closing never touches it.
                if let Some(badge) = &app.badge {
                    let overlay_state: Vec<(String, bool)> = overlays
                        .overlays
                        .iter()
                        .map(|o| {
                            (o.id.clone(), o.watcher.last_error.is_some())
                        })
                        .collect();
                    if !badge_owner_alive(
                        badge,
                        layout.mod_dock == ModDock::Hidden,
                        layout.mod_name.as_deref(),
                        watcher.last_error.is_some(),
                        &overlay_state,
                    ) {
                        app.badge = None;
                    }
                }
            }
            tick += 1;
            let _ = tick;
            // Poll terminal output off-thread (#74): selected
            // + split panes, 1 s cadence, backoff on failure.
            // A slow/hung read never blocks input or drawing.
            {
                let mut changed = false;
                while let Ok((address, result)) = read_rx.try_recv() {
                    read_in_flight.remove(&address);
                    let ok = matches!(&result, Ok(lines) if !lines.is_empty());
                    if ok {
                        read_failures = 0;
                    } else {
                        read_failures = read_failures.saturating_add(1);
                    }
                    next_read_poll =
                        std::time::Instant::now() + read_poll_delay(read_failures);
                    if let Some(term) =
                        snap.terminals.iter_mut().find(|t| t.address == address)
                    {
                        changed |= apply_read_result(term, result);
                    }
                }
                if snap.live
                    && std::time::Instant::now() >= next_read_poll
                {
                    if let Some(socket) = snap.socket.clone() {
                        let mut want: Vec<String> = Vec::new();
                        if let Some(a) = app.selected_address(&snap) {
                            want.push(a);
                        }
                        if let Some(tree) = &app.split {
                            for a in tree.terminals() {
                                if !want.contains(&a) {
                                    want.push(a);
                                }
                            }
                        }
                        for address in want {
                            if read_in_flight.insert(address.clone()) {
                                let tx = read_tx.clone();
                                let socket = socket.clone();
                                std::thread::spawn(move || {
                                    let result =
                                        hc::read_terminal_socket(&socket, &address);
                                    let _ = tx.send((address, result));
                                });
                            }
                        }
                        // Next due time is set when a result
                        // lands; until then don't respawn.
                        next_read_poll = std::time::Instant::now()
                            + read_poll_delay(read_failures);
                    }
                }
                if changed {
                    watcher.set_data(herdr_data(&snap, &app, &args));
                }
            }
            // Drain live-update notifications; coalesce a burst
            // into one re-snapshot per loop tick (~4/s max).
            let mut events_changed = false;
            while let Ok(ev) = events_rx.try_recv() {
                match ev {
                    hc::LiveEvent::Subscribed => {
                        snap.stale = false;
                        feed_state = Some("events: live".into());
                    }
                    hc::LiveEvent::Changed(_) => events_changed = true,
                    hc::LiveEvent::Disconnected(e) => {
                        snap.stale = true;
                        feed_state =
                            Some(format!("events: reconnecting ({e})"));
                    }
                }
            }
            if events_changed {
                refresh_all!();
            }
            // #104: a refresh above may have moved the selection to
        // another terminal; re-sync so its draft is what is drawn
        // and what Enter would submit.
        app.sync_pin_tab_selection(&snap);
        app.sync_active_space(&snap);
        app.sync_input_draft(&snap);
        while let Ok(msg) = send_rx.try_recv() {
                last_action = Some(msg);
                if refresh_output(&mut snap, app.selected) {
                    watcher.set_data(herdr_data(&snap, &app, &args));
                }
            }
            // Attach lifecycle (#287): drain stream events,
            // then make the attachment match selection + pane
            // size. Detach on selection change/demo/no pane;
            // resize propagates to hc + grid together.
            while let Ok(ev) = attach_rx.try_recv() {
                match ev {
                    attach::AttachEvent::Data(address, bytes) => {
                        if let Some((handle, grid)) = &mut attach_state {
                            if handle.address == address {
                                grid.process(&bytes);
                            }
                        }
                    }
                    attach::AttachEvent::Closed(address, reason) => {
                        let current = attach_state
                            .as_ref()
                            .is_some_and(|(h, _)| h.address == address);
                        if current && reason != "detached" {
                            attach_state = None;
                            attach_failed = Some((address.clone(), reason.clone()));
                            last_action = Some(format!(
                                "attach unavailable for {address} ({reason}) \u{2014} polling + draft row"
                            ));
                        }
                    }
                }
            }
            {
                let frame_size = terminal.size().unwrap_or(ratatui::layout::Size {
                    width: 100,
                    height: 30,
                });
                let frame = ratatui::layout::Rect::new(0, 0, frame_size.width, frame_size.height);
                let inner = selected_pane_inner(frame, &args.cfg, &layout, &app, &snap);
                let want = if snap.live {
                    match (snap.socket.clone(), app.selected_address(&snap), inner) {
                        (Some(socket), Some(address), Some(inner)) => {
                            Some((socket, address, inner))
                        }
                        _ => None,
                    }
                } else {
                    None
                };
                match want {
                    None => {
                        attach_state = None;
                    }
                    Some((socket, address, inner)) => {
                        let stale = attach_state
                            .as_ref()
                            .is_some_and(|(h, _)| h.address != address);
                        if stale {
                            attach_state = None;
                        }
                        if attach_failed
                            .as_ref()
                            .is_some_and(|(a, _)| a != &address)
                        {
                            attach_failed = None;
                        }
                        match &mut attach_state {
                            Some((handle, grid)) => {
                                handle.resize(inner.width, inner.height);
                                grid.set_size(inner.width, inner.height);
                            }
                            None => {
                                if attach_failed.is_none() {
                                    let handle = attach::spawn(
                                        socket,
                                        address,
                                        inner.width,
                                        inner.height,
                                        attach_tx.clone(),
                                    );
                                    let grid =
                                        attach::VtGrid::new(inner.width, inner.height);
                                    attach_state = Some((handle, grid));
                                }
                            }
                        }
                    }
                }
            }
            terminal
                .draw(|f| {
                    last_wrap = draw(
                        f,
                        &snap,
                        &watcher,
                        &mut hitboxes,
                        last_action.as_deref(),
                        &app,
                        events_label(&snap, feed_state.as_deref()),
                        &args.cfg,
                        selection.as_ref(),
                        &layout,
                        &mut overlays,
                        attach_state.as_ref().map(|(_, g)| g),
                    );
                    last_frame = Some(f.buffer_mut().clone());
                })
                .map_err(|e| e.to_string())?;
            if kept_dirty {
                kept_dirty = false;
                let _ = args
                    .cfg
                    .persist_overlay_windows(&overlays.kept_windows());
            }
            // Wake for the next mod timer deadline (bounded, so
            // input/clicks/PTY polling are never starved).
            let poll_timeout = watcher
                .next_timer_in()
                .into_iter()
                .chain(overlays.next_timer_in())
                // Host-request deliveries land on mpsc; wake
                // sooner while any are outstanding.
                .chain(which_key_wake_in(
                    &app,
                    &args.cfg,
                    std::time::Instant::now(),
                ))
                .chain(
                    (host_requests.outstanding > 0)
                        .then_some(Duration::from_millis(25)),
                )
                // Attach stream bytes land on mpsc; wake at
                // ~30 fps while attached so vim/less echo and
                // cursor moves feel like a normal shell.
                .chain(
                    attach_state
                        .is_some()
                        .then_some(Duration::from_millis(33)),
                )
                .min()
                .map(|d| d.clamp(Duration::from_millis(5), Duration::from_millis(250)))
                .unwrap_or(Duration::from_millis(250));
            // Queued chrome actions (refs #301) run next
            // iteration through the same dispatch as keys,
            // via a synthetic F13 the key arm recognises.
            let synthetic = !pending_actions.is_empty();
            if synthetic
                || event::poll(poll_timeout).map_err(|e| e.to_string())?
            {
                let ev = if synthetic {
                    Event::Key(crossterm::event::KeyEvent::new(
                        KeyCode::F(13),
                        KeyModifiers::NONE,
                    ))
                } else {
                    event::read().map_err(|e| e.to_string())?
                };
                // Any human key / click acknowledges CM⇅.
                match &ev {
                    Event::Key(k)
                        if k.kind
                            != crossterm::event::KeyEventKind::Release =>
                    {
                        cm_acknowledge()
                    }
                    Event::Mouse(m)
                        if matches!(
                            m.kind,
                            crossterm::event::MouseEventKind::Down(_)
                        ) =>
                    {
                        cm_acknowledge()
                    }
                    _ => {}
                }
                match ev {
                    Event::Key(key)
                        if key.kind != crossterm::event::KeyEventKind::Release =>
                    {
                        // Locked gate: ONLY Ctrl+g is
                        // intercepted (unlocks). Every other
                        // key incl. the prefix goes to the
                        // program — raw bytes when attached
                        // (#287), terminal.keys in fallback,
                        // never typed into the draft.
                        if app.locked {
                            if chord_for_key(&key).as_ref().is_some_and(|c| {
                                config::essential_lock_action(c).is_some()
                            }) {
                                app.locked = false;
                                last_action = Some("unlocked".into());
                                watcher.set_data(herdr_data(&snap, &app, &args));
                            } else if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                if let Some(bytes) = attach::key_to_bytes(
                                    &key,
                                    grid.application_cursor(),
                                ) {
                                    handle.send(bytes);
                                }
                            } else if let Some(name) = hc_key_name(&key) {
                                // Locked keys really go to the
                                // program via terminal.keys —
                                // reserved-but-undelivered made
                                // a stuck TUI unrecoverable.
                                last_action = Some(dispatch_program_keys(
                                    &snap,
                                    &app,
                                    vec![name],
                                    &send_tx,
                                ));
                            }
                            continue;
                        }
                        // ≡ menu is modal (refs #301): j/k
                        // move, Enter runs the row's action
                        // (queued like a chrome click), Esc/q
                        // closes; nothing reaches the panes.
                        if app.menu.is_some() {
                            let items =
                                menu_items(&args.cfg, &app, &snap, &layout);
                            match key.code {
                                KeyCode::Esc | KeyCode::Char('q') => {
                                    app.menu = None;
                                    last_action =
                                        Some("menu closed".into());
                                }
                                KeyCode::Down | KeyCode::Char('j') => {
                                    if let Some(sel) = &mut app.menu {
                                        *sel = (*sel + 1)
                                            .min(items.len().saturating_sub(1));
                                    }
                                }
                                KeyCode::Up | KeyCode::Char('k') => {
                                    if let Some(sel) = &mut app.menu {
                                        *sel = sel.saturating_sub(1);
                                    }
                                }
                                KeyCode::Enter => {
                                    let sel = app.menu.take().unwrap_or(0);
                                    if let Some((label, hint, kind, enabled)) =
                                        items.get(sel).cloned()
                                    {
                                        if enabled {
                                            chrome_execute!(kind);
                                        } else {
                                            last_action = Some(format!(
                                                "{label}: {hint}"
                                            ));
                                        }
                                    }
                                }
                                _ => {}
                            }
                            continue;
                        }
                        // Mod picker is modal (#175): Esc
                        // cancels, Enter switches, arrows move,
                        // printable chars filter (j/k move only
                        // while the filter is empty, so typing
                        // "clock" still works), Backspace edits
                        // the filter, Shift+S sets the default.
                        // Ctrl+C falls through to copy handling.
                        if app.picker.is_some() {
                            let ctrl_c = key.code == KeyCode::Char('c')
                                && key.modifiers.contains(KeyModifiers::CONTROL);
                            if !ctrl_c {
                                let frame_h = last_frame
                                    .as_ref()
                                    .map_or(30, |b| b.area.height);
                                let mut choose: Option<config::ModInfo> = None;
                                let mut choose_none = false;
                                if let Some(picker) = &mut app.picker {
                                    let visible = picker_visible_rows(
                                        frame_h,
                                        picker.rows().len(),
                                    );
                                    match key.code {
                                        KeyCode::Esc => {
                                            app.picker = None;
                                            last_action = Some(
                                                "mod picker cancelled".into(),
                                            );
                                        }
                                        KeyCode::Enter => {
                                            if picker.selected_is_none() {
                                                choose_none = true;
                                            } else {
                                                choose = picker
                                                    .selected_entry()
                                                    .cloned();
                                            }
                                        }
                                        KeyCode::Down => {
                                            picker.move_sel(1);
                                        }
                                        KeyCode::Up => {
                                            picker.move_sel(-1);
                                        }
                                        KeyCode::PageDown => {
                                            picker.move_sel(10);
                                        }
                                        KeyCode::PageUp => {
                                            picker.move_sel(-10);
                                        }
                                        KeyCode::Backspace => {
                                            picker.pop_filter();
                                        }
                                        KeyCode::Char('S')
                                            if key.modifiers.contains(
                                                KeyModifiers::SHIFT,
                                            ) =>
                                        {
                                            if picker.selected_is_none() {
                                                match args.cfg.persist_no_default_mod() {
                                                    Ok(path) => {
                                                        picker.notice = Some(format!(
                                                            "default mod cleared (saved to {})",
                                                            path.display()
                                                        ));
                                                        picker.error = None;
                                                    }
                                                    Err(e) => {
                                                        picker.error = Some(format!(
                                                            "clear default failed: {e}"
                                                        ));
                                                        picker.notice = None;
                                                    }
                                                }
                                            } else if let Some(entry) =
                                                picker.selected_entry().cloned()
                                            {
                                                match args
                                                    .cfg
                                                    .persist_default_mod(
                                                        &entry.name,
                                                    )
                                                {
                                                    Ok(path) => {
                                                        picker.notice = Some(format!(
                                                            "default mod: {} (saved to {})",
                                                            entry.name,
                                                            path.display()
                                                        ));
                                                        picker.error = None;
                                                    }
                                                    Err(e) => {
                                                        picker.error = Some(format!(
                                                            "set default failed: {e}"
                                                        ));
                                                        picker.notice = None;
                                                    }
                                                }
                                            }
                                        }
                                        KeyCode::Char('j')
                                            if picker.filter.is_empty()
                                                && key.modifiers.is_empty() =>
                                        {
                                            picker.move_sel(1);
                                        }
                                        KeyCode::Char('k')
                                            if picker.filter.is_empty()
                                                && key.modifiers.is_empty() =>
                                        {
                                            picker.move_sel(-1);
                                        }
                                        KeyCode::Char(c)
                                            if !key.modifiers.contains(
                                                KeyModifiers::CONTROL,
                                            ) && !key.modifiers.contains(
                                                KeyModifiers::ALT,
                                            ) =>
                                        {
                                            picker.push_filter(c);
                                        }
                                        _ => {}
                                    }
                                    if let Some(picker) = &mut app.picker {
                                        picker.ensure_visible(visible);
                                    }
                                }
                                if choose_none {
                                    turn_off_all!();
                                } else if let Some(entry) = choose {
                                    picker_choose!(entry);
                                }
                                continue;
                            }
                        }
                        // Help overlay is modal (#152): Esc/q/?
                        // (or prefix+? again) closes it without
                        // quitting or typing into the pane, j/k
                        // scrolls, every other key is swallowed.
                        // Ctrl+C falls through to selection-copy
                        // handling (#151: it does not quit).
                        if app.help.is_some() {
                            // Exact modifiers: Alt+j must not
                            // scroll like plain j, Ctrl+q must
                            // not close like plain q.
                            let ctrl_c = key.code == KeyCode::Char('c')
                                && key.modifiers == KeyModifiers::CONTROL;
                            if key.modifiers.intersects(
                                KeyModifiers::ALT | KeyModifiers::SUPER | KeyModifiers::META,
                            ) || (key.modifiers.contains(KeyModifiers::CONTROL) && !ctrl_c)
                            {
                                continue;
                            }
                            if !ctrl_c {
                                let line_count =
                                    app.help.as_ref().map_or(0, |l| l.len());
                                let frame_h = last_frame
                                    .as_ref()
                                    .map_or(30, |b| b.area.height);
                                let inner_h = ((line_count + 2) as u16)
                                    .min(frame_h.saturating_sub(2))
                                    .saturating_sub(2)
                                    as usize;
                                let max_scroll = line_count
                                    .saturating_sub(inner_h)
                                    as u16;
                                if app.prefix_pending {
                                    app.prefix_pending = false;
                                    app.prefix_since = None;
                                    if key.code == KeyCode::Char('?') {
                                        app.help = None;
                                        last_action =
                                            Some("help closed".into());
                                    }
                                } else if chord_for_key(&key).as_ref()
                                    == Some(&args.cfg.prefix)
                                {
                                    app.prefix_pending = true;
                                    app.prefix_since = Some(std::time::Instant::now());
                                } else {
                                    match key.code {
                                        KeyCode::Esc
                                        | KeyCode::Enter
                                        | KeyCode::Char('q')
                                        | KeyCode::Char('?') => {
                                            app.help = None;
                                            last_action =
                                                Some("help closed".into());
                                        }
                                        KeyCode::Char('j')
                                        | KeyCode::Down => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_add(1)
                                                .min(max_scroll);
                                        }
                                        KeyCode::Char('k')
                                        | KeyCode::Up => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_sub(1);
                                        }
                                        KeyCode::PageDown
                                        | KeyCode::Char(' ') => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_add(10)
                                                .min(max_scroll);
                                        }
                                        KeyCode::PageUp => {
                                            app.help_scroll = app
                                                .help_scroll
                                                .saturating_sub(10);
                                        }
                                        _ => {}
                                    }
                                }
                                continue;
                            }
                        }
                        // Overlay Input field (#413): a focused
                        // field in the top overlay owns plain
                        // typing, like the dock. Esc blurs
                        // first (next Esc closes the modal);
                        // Tab cycles its fields; the prefix
                        // chord is never trapped.
                        if !app.locked
                            && !app.prefix_pending
                            && app.help.is_none()
                            && app.picker.is_none()
                            && app.menu.is_none()
                            && chord_for_key(&key).as_ref()
                                != Some(&args.cfg.prefix)
                        {
                            if let Some((oid, fid, kind)) =
                                overlays.top_input()
                            {
                                match key.code {
                                    KeyCode::Esc => {
                                        if let Some(w) =
                                            overlays.watcher_mut(&oid)
                                        {
                                            w.input(&fid, "blur", "");
                                        }
                                        last_action =
                                            Some("unfocus".into());
                                    }
                                    KeyCode::Tab
                                    | KeyCode::BackTab => {
                                        let next = overlays
                                            .watcher_mut(&oid)
                                            .and_then(|w| {
                                                mod_input_cycle(
                                                    &w.node,
                                                    &fid,
                                                    key.code
                                                        == KeyCode::Tab,
                                                )
                                            });
                                        if let Some(next) = next {
                                            if let Some(w) = overlays
                                                .watcher_mut(&oid)
                                            {
                                                w.input(
                                                    &next, "focus", "",
                                                );
                                            }
                                        }
                                    }
                                    _ => {
                                        if let Some((op, text)) =
                                            mod_input_op(
                                                &key,
                                                kind == "textarea",
                                            )
                                        {
                                            if let Some(w) = overlays
                                                .watcher_mut(&oid)
                                            {
                                                w.input(&fid, op, &text);
                                            }
                                            let effects: Vec<(
                                                Option<String>,
                                                ratatui_shell::HostEffect,
                                            )> = overlays
                                                .watcher_mut(&oid)
                                                .map(|w| {
                                                    w.take_effects()
                                                })
                                                .unwrap_or_default()
                                                .into_iter()
                                                .map(|e| {
                                                    (Some(oid.clone()), e)
                                                })
                                                .collect();
                                            let (msg, quit_effect) =
                                                handle_effects!(effects);
                                            if quit_effect {
                                                break;
                                            }
                                            if let Some(msg) = msg {
                                                last_action = Some(msg);
                                            }
                                        }
                                    }
                                }
                                continue;
                            }
                        }
                        // Mod dialog/popup is modal (#192):
                        // Esc closes the top one. Windows are
                        // non-modal: Esc falls through to
                        // normal handling, never closes them.
                        if overlays.top_modal().is_some()
                            && key.code == KeyCode::Esc
                            && key.modifiers.is_empty()
                        {
                            if let Some(msg) = overlays.esc_close() {
                                last_action = Some(msg);
                            }
                            continue;
                        }
                        // Config keybindings + mod hotkeys (incl.
                        // legacy prefix sequences) dispatch first
                        // and consume the key (#83): a bound key
                        // must never also run the selection keys,
                        // selection-copy, or the built-in handler
                        // (alt-down moved twice, q->help quit,
                        // prefix+] resized the sidebar). Only an
                        // unbound key falls through below. While
                        // the pane is focused, plain typing is
                        // never stolen: only the prefix key and
                        // ctrl/alt/cmd chords are intercepted.
                        let mut quit = false;
                        let mut consumed = false;
                        let mut action = None;
                        // Synthetic F13 = queued chrome
                        // action (refs #301); a real F13
                        // with an empty queue falls through
                        // to normal binding lookup.
                        if key.code == KeyCode::F(13)
                            && !pending_actions.is_empty()
                        {
                            action = pending_actions.pop_front();
                            consumed = true;
                            selection = None;
                            app.prefix_pending = false;
                            app.prefix_since = None;
                        }
                        // A closed mod's hotkeys do not fire
                        // (#195); place=none mods stay enabled.
                        let (mod_bindings, _) = if layout.mod_dock == ModDock::Hidden {
                            (std::collections::BTreeMap::new(), Vec::new())
                        } else {
                            args.cfg.resolve_mod_hotkeys(&watcher.hotkeys)
                        };
                        if action.is_none() {
                          if let Some(chord) = chord_for_key(&key) {
                            // #163 precedence: user keys.json
                            // > core prefix table > mod.
                            let loaded_mod = mod_short_name(&watcher.path);
                            let lookup = |c: &config::Chord| {
                                // Essential Ctrl+g lock cannot
                                // be remapped/disabled away.
                                config::essential_lock_action(c).or_else(|| {
                                args.cfg
                                    .lookup_binding(
                                        c,
                                        app.focused(),
                                        Some(loaded_mod.as_str()),
                                        args.cfg.layout_name.as_deref(),
                                    )
                                    .or_else(|| {
                                        config::builtin_prefix_action(
                                            c,
                                            args.cfg.hotkeys_enabled,
                                            &args.cfg.hotkey_remap,
                                        )
                                    })
                                    .or_else(|| mod_bindings.get(c).cloned())
                                })
                            };
                            // Prefix entry always works
                            // (essential keys are trap-proof),
                            // even with hotkeys: false.
                            let has_prefix_bindings = true;
                            match resolve_key_dispatch(
                                &chord,
                                app.prefix_pending,
                                app.focused(),
                                &args.cfg.prefix,
                                has_prefix_bindings,
                                lookup,
                            ) {
                                KeyDispatch::Action(a) => {
                                    consumed = true;
                                    selection = None;
                                    app.prefix_pending = false;
                                    app.prefix_since = None;
                                    action = Some(a);
                                }
                                KeyDispatch::Prefix => {
                                    consumed = true;
                                    selection = None;
                                    app.prefix_pending = true;
                                    app.prefix_since = Some(std::time::Instant::now());
                                    last_action = Some(format!(
                                        "{} … (prefix)",
                                        args.cfg.prefix.describe()
                                    ));
                                }
                                KeyDispatch::PrefixCancel => {
                                    consumed = true;
                                    app.prefix_pending = false;
                                    app.prefix_since = None;
                                    last_action = Some("prefix cancelled".into());
                                }
                                KeyDispatch::Consumed(pc) => {
                                    consumed = true;
                                    app.prefix_pending = false;
                                    app.prefix_since = None;
                                    last_action = Some(format!(
                                        "prefix: no binding for {}",
                                        pc.describe()
                                    ));
                                }
                                KeyDispatch::Fallthrough => {}
                            }
                          }
                        }
                        // Attached Pane (#287): draft-editor and
                        // send-prefix actions are the shell's
                        // own keys now — deliver the original
                        // key raw (Ctrl+A/W/U, Alt+B/F, literal
                        // prefix) instead of editing a draft
                        // that no longer exists on this pane.
                        // User bindings for other actions and
                        // the prefix table still win above.
                        let attach_focused =
                            app.focused() && attach_state.is_some();
                        if attach_focused
                            && matches!(
                                action,
                                Some(config::Action::Draft(_))
                                    | Some(config::Action::SendPrefix)
                            )
                        {
                            if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                if let Some(bytes) = attach::key_to_bytes(
                                    &key,
                                    grid.application_cursor(),
                                ) {
                                    handle.send(bytes);
                                }
                            }
                            action = None;
                            consumed = true;
                        }
                        // Modifier fallthrough fix (#163 PR2):
                        // an unbound ctrl/alt/cmd chord must
                        // never run its plain key (Alt+] widen,
                        // Ctrl+q hint, Alt+j select, Ctrl+Tab
                        // cycle). Exact matching everywhere.
                        // Pane draft editing chords are the
                        // only ctrl fallthrough allowed.
                        if action.is_none() && !consumed {
                            if let Some(chord) = chord_for_key(&key) {
                                let field_focused = layout.mod_shown()
                                    && app.focus_pane == FocusPane::Mod
                                    && watcher.node.focused_input_id().is_some();
                                let draft_chord = ((app.focused()
                                    || field_focused)
                                    && chord.ctrl
                                    && !chord.alt
                                    && !chord.cmd
                                    && matches!(
                                        chord.key.as_str(),
                                        "a" | "e" | "u" | "k" | "w"
                                    ))
                                    // Textarea submit chords reach
                                    // the focused field, not the
                                    // unbound-chord hint.
                                    || (field_focused
                                        && !chord.cmd
                                        && ((chord.ctrl
                                            && chord.key == "j")
                                            || ((chord.ctrl || chord.alt)
                                                && chord.key == "enter")));
                                let exact_ctrl_c = chord.ctrl
                                    && !chord.alt
                                    && !chord.cmd
                                    && !chord.shift
                                    && chord.key == "c";
                                if (chord.ctrl || chord.alt || chord.cmd)
                                    && !draft_chord
                                    && !exact_ctrl_c
                                    && !attach_focused
                                {
                                    consumed = true;
                                    last_action = Some(format!(
                                        "unbound chord {} — no binding ({} ? help)",
                                        chord.describe(),
                                        prefix_label(&args.cfg.prefix)
                                    ));
                                }
                            }
                        }
                        if action.is_none() && !consumed {
                            // Mouse selection keys, unbound keys
                            // only: Ctrl+C / y (unfocused) copy
                            // it, Esc clears it; any other keypress
                            // clears it and is then handled by the
                            // built-in keys below. Without a
                            // selection Ctrl+C does not quit
                            // either (#151: only prefix+q quits
                            // built-in); it hints instead.
                            let ctrl_c = key.code == KeyCode::Char('c')
                                && key.modifiers == KeyModifiers::CONTROL;
                            if ctrl_c {
                                match selection.filter(|s| s.is_drag()) {
                                    Some(sel) => {
                                        last_action = Some(copy_selection(
                                            &mut terminal,
                                            last_frame.as_ref(),
                                            last_wrap.as_ref(),
                                            selection_interiors.as_deref(),
                                            &sel,
                                        ));
                                        continue;
                                    }
                                    None if app.focused() => {
                                        // No selection to copy:
                                        // Ctrl+C interrupts the
                                        // program — raw ETX when
                                        // attached (#287), else
                                        // terminal.keys recovery.
                                        if let Some((handle, grid)) =
                                            &mut attach_state
                                        {
                                            grid.reset_scroll();
                                            handle.send(vec![3]);
                                        } else {
                                            last_action = Some(dispatch_program_keys(
                                                &snap,
                                                &app,
                                                vec!["ctrl+c".into()],
                                                &send_tx,
                                            ));
                                        }
                                        continue;
                                    }
                                    None => {
                                        last_action = Some(format!(
                                            "Ctrl+C: copy only — {} q quits",
                                            args.cfg.prefix.describe()
                                        ));
                                        continue;
                                    }
                                }
                            }
                            if selection.is_some() && !app.prefix_pending {
                                if key.code == KeyCode::Esc
                                    && key.modifiers.is_empty()
                                {
                                    selection = None;
                                    last_action =
                                        Some("selection cleared".into());
                                    continue;
                                }
                                if !app.focused()
                                    && key.code == KeyCode::Char('y')
                                    && key.modifiers.is_empty()
                                    && selection.is_some_and(|sel| sel.is_drag())
                                {
                                    let sel = selection.unwrap();
                                    last_action = Some(copy_selection(
                                        &mut terminal,
                                        last_frame.as_ref(),
                                        last_wrap.as_ref(),
                                        selection_interiors.as_deref(),
                                        &sel,
                                    ));
                                    continue;
                                }
                                selection = None;
                            }
                        }
                        if let Some(action) = action {
                            consumed = true;
                            last_action = Some(action.name());
                            match action {
                                config::Action::Quit => quit = true,
                                config::Action::Refresh => {
                                    refresh_all!();
                                    last_action = Some(format!(
                                        "refreshed \u{00b7} {} terminals \u{00b7} {}",
                                        snap.terminals.len(),
                                        if snap.stale { "stale" } else if snap.live { "live" } else { "demo" }
                                    ));
                                }
                                config::Action::Redraw => {
                                    let _ = terminal.clear();
                                    last_action = Some("redrawn".into());
                                }
                                config::Action::SelectNext => {
                                    app.select_visible(&snap, true);
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SelectPrev => {
                                    app.select_visible(&snap, false);
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SelectIndex(i) => {
                                    if i < snap.terminals.len() {
                                        app.selected = i;
                                        app.sidebar_scroll = None;
                                        refresh_output(&mut snap, app.selected);
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                }
                                config::Action::SpaceNext
                                | config::Action::SpacePrev
                                | config::Action::SpaceSelect(_) => {
                                    let switched = match action {
                                        config::Action::SpaceNext => {
                                    app.zoom = None;
                                            app.cycle_space(&snap, true)
                                        }
                                        config::Action::SpacePrev => {
                                            app.cycle_space(&snap, false)
                                        }
                                        config::Action::SpaceSelect(i) => app
                                            .spaces(&snap)
                                            .get(i)
                                            .map(|sp| sp.id.clone())
                                            .and_then(|id| app.select_space(&snap, &id)),
                                        _ => unreachable!(),
                                    };
                                    if let Some(id) = switched {
                                        refresh_output(&mut snap, app.selected);
                                        last_action = Some(format!("space {}", id.label()));
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Focus => {
                                    if app.focus(snap.terminals.len()) {
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                }
                                config::Action::Unfocus => {
                                    let was_zoomed = app.zoom.is_some();
                                    app.unfocus_to(args.cfg.sidebar_visible, layout.mod_shown());
                                    last_action = Some(unfocus_feedback(
                                        was_zoomed,
                                        app.zoom.is_none(),
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::FocusNext
                                | config::Action::FocusPrev => {
                                    let was_zoomed = app.zoom.is_some();
                                    app.cycle_focus_sidebar(
                                        action == config::Action::FocusNext,
                                        snap.terminals.len(),
                                        args.cfg.sidebar_visible,
                                        layout.mod_shown(),
                                    );
                                    last_action = Some(format!(
                                        "focus {}{}",
                                        app.focus_pane.label(),
                                        if was_zoomed && app.zoom.is_none() {
                                            " \u{00b7} zoom off"
                                        } else {
                                            ""
                                        }
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::FocusLeft
                                | config::Action::FocusDown
                                | config::Action::FocusUp
                                | config::Action::FocusRight => {
                                    let dir = match action {
                                        config::Action::FocusLeft => FocusDir::Left,
                                        config::Action::FocusDown => FocusDir::Down,
                                        config::Action::FocusUp => FocusDir::Up,
                                        _ => FocusDir::Right,
                                    };
                                    let was_zoomed = app.zoom.is_some();
                                    // Stack view (refs #351):
                                    // j/k cycle the expanded
                                    // pane in tree order (wrap);
                                    // h/l stay region focus, so
                                    // they skip the spatial tree
                                    // neighbor below.
                                    let mut stack_msg = None;
                                    if app.focused() && stack_active(&app, &snap) {
                                        stack_msg = match dir {
                                            FocusDir::Down => {
                                                cycle_stack(&mut app, &snap, true)
                                            }
                                            FocusDir::Up => {
                                                cycle_stack(&mut app, &snap, false)
                                            }
                                            FocusDir::Left | FocusDir::Right => None,
                                        };
                                        if stack_msg.is_some() {
                                            refresh_output(&mut snap, app.selected);
                                        }
                                    }
                                    let in_stack =
                                        app.focused() && stack_active(&app, &snap);
                                    // Tree panes first (#293):
                                    // hjkl/arrows move selection
                                    // spatially across nested
                                    // panes (zoomed: switch the
                                    // zoomed pane in place).
                                    let mut moved = stack_msg.is_some();
                                    if app.focused() && !in_stack {
                                        let frame = last_frame
                                            .as_ref()
                                            .map(|b| b.area)
                                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                        let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_lines(&snap, &app, &args.cfg).len() as u16);
                                        if let Some(output) = geo.output {
                                            let bordered = args
                                                .cfg
                                                .border_style
                                                .border_type()
                                                .is_some();
                                            if let Some(i) = pane_neighbor(
                                                &app, &snap, output, bordered, dir,
                                            ) {
                                                app.selected = i;
                                                refresh_output(&mut snap, app.selected);
                                                moved = true;
                                            }
                                        }
                                    }
                                    if !moved {
                                        let dock = last_frame
                                            .as_ref()
                                            .map(|b| {
                                                pane_geometry(b.area, &args.cfg, &layout).dock
                                            })
                                            .unwrap_or(layout.mod_dock);
                                        moved = app.focus_spatial(
                                            dir,
                                            args.cfg.sidebar_visible,
                                            snap.terminals.len(),
                                            dock,
                                        );
                                    }
                                    last_action = Some(if let Some(msg) = stack_msg {
                                        msg
                                    } else if moved {
                                        format!(
                                            "focus {}{}",
                                            app.focus_pane.label(),
                                            if was_zoomed && app.zoom.is_none() {
                                                " \u{00b7} zoom off"
                                            } else {
                                                ""
                                            }
                                        )
                                    } else {
                                        format!("focus {} (no pane that way)", app.focus_pane.label())
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::LockedToggle => {
                                    if app.locked {
                                        app.locked = false;
                                                                                last_action = Some("unlocked".into());
                                    } else if app.focused() {
                                        app.locked = true;
                                                                                last_action = Some(
                                            "locked \u{2014} Ctrl+g unlocks; keys reserved for program"
                                                .into(),
                                        );
                                    } else {
                                        last_action = Some(
                                            "locked only from Pane focus".into(),
                                        );
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::SendPrefix => {
                                    // Attached Pane converts this
                                    // to raw bytes above; here is
                                    // the fallback (demo/no attach).
                                    last_action = Some(format!(
                                        "{} reserved for program — not delivered without attach",
                                        args.cfg.prefix.describe()
                                    ));
                                }
                                config::Action::ToggleSidebar => {
                                    args.cfg.sidebar_visible =
                                        !args.cfg.sidebar_visible;
                                    if !args.cfg.sidebar_visible
                                        && app.focus_pane
                                            == FocusPane::Sidebar
                                    {
                                        // Never leave focus on the
                                        // now-invisible sidebar.
                                        if !app.focus(snap.terminals.len()) {
                                            app.focus_pane = if layout.mod_shown() {
                                                FocusPane::Mod
                                            } else {
                                                FocusPane::Pane
                                            };
                                        }
                                        watcher.set_data(herdr_data(
                                            &snap, &app, &args,
                                        ));
                                    }
                                    last_action = Some(if args
                                        .cfg
                                        .sidebar_visible
                                    {
                                        format!(
                                            "sidebar shown ({} b hides)",
                                            prefix_label(&args.cfg.prefix)
                                        )
                                    } else {
                                        format!(
                                            "sidebar hidden ({} b shows)",
                                            prefix_label(&args.cfg.prefix)
                                        )
                                    });
                                }
                                config::Action::Help => {
                                    // #152: toggle the shortcut
                                    // overlay. Built at open time
                                    // so the configured prefix and
                                    // the user's own bindings are
                                    // the ones named.
                                    if app.help.is_some() {
                                        app.help = None;
                                        last_action =
                                            Some("help closed".into());
                                    } else {
                                        app.help = Some(help_lines(
                                            &args.cfg,
                                            &mod_bindings,
                                        ));
                                        app.help_scroll = 0;
                                        last_action = Some(
                                            "keyboard shortcuts (Esc/q/? close)"
                                                .into(),
                                        );
                                    }
                                }
                                config::Action::ZoomToggle => {
                                    app.zoom = if app.zoom.is_some() { None } else { Some(app.focus_pane) };
                                    last_action = Some(if app.zoom.is_some() {
                                        format!(
                                            "zoom {} \u{2014} {} z back{}",
                                            app.focus_pane.label(),
                                            prefix_label(&args.cfg.prefix),
                                            if app.stack { " to stack" } else { "" }
                                        )
                                    } else if stack_active(&app, &snap) {
                                        "zoom off \u{00b7} stack view".into()
                                    } else { "zoom off".into() });
                                }
                                config::Action::StackToggle => {
                                    // Stack view (refs #351):
                                    // view-only toggle over
                                    // this tab's split tree.
                                    last_action = Some(toggle_stack(
                                        &mut app,
                                        &snap,
                                        &prefix_label(&args.cfg.prefix),
                                    ));
                                    refresh_output(&mut snap, app.selected);
                                    refresh_split_output(&mut snap, &app);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::PinToggle => {
                                    // Pin slice 2: pin/unpin
                                    // selected pane as a tab,
                                    // persist pins to settings.
                                    let msg = app.toggle_pin(&snap);
                                    last_action = Some(match args.cfg.persist_pinned_tabs(&app.pinned_tabs()) {
                                        Ok(_) => msg,
                                        Err(e) => format!("{msg} (not saved: {e})"),
                                    });
                                    refresh_output(&mut snap, app.selected);
                                    refresh_split_output(&mut snap, &app);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Menu => {
                                    // ≡ menu (refs #301):
                                    // prefix+= toggles it,
                                    // same as clicking ≡ / CM.
                                    app.help = None;
                                    app.picker = None;
                                    app.menu = if app.menu.is_some() {
                                        None
                                    } else {
                                        Some(0)
                                    };
                                    last_action = Some(
                                        if app.menu.is_some() {
                                            "menu: j/k move, Enter run, Esc close"
                                                .into()
                                        } else {
                                            "menu closed".into()
                                        },
                                    );
                                }
                                config::Action::CloseMod => {
                                    if layout.mod_shown() {
                                        close_mod!("closed");
                                    } else {
                                        last_action = Some(format!(
                                            "no mod shown \u{2014} {} m picker",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    }
                                }
                                config::Action::CloseTabOnly => {
                                    // Tab × (refs #301):
                                    // close the tab itself,
                                    // never a split pane
                                    // first (that is
                                    // prefix+x / pane ×).
                                    if app.close_tab(&snap) {
                                        refresh_output(
                                            &mut snap,
                                            app.selected,
                                        );
                                        refresh_split_output(
                                            &mut snap, &app,
                                        );
                                        last_action = Some(format!(
                                            "tab closed \u{2014} {}",
                                            app.tab_label()
                                        ));
                                    } else {
                                        last_action = Some(
                                            "last tab \u{2014} cannot close"
                                                .into(),
                                        );
                                    }
                                    let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                    watcher.set_data(herdr_data(
                                        &snap, &app, &args,
                                    ));
                                }
                                config::Action::ModPicker => {
                                    if app.picker.is_some() {
                                        app.picker = None;
                                        last_action = Some(
                                            "mod picker closed".into(),
                                        );
                                    } else {
                                        open_picker!();
                                    }
                                }
                                config::Action::LayoutSwitch(named) => {
                                    // #194: cycle layouts like
                                    // upstream layout.switch.
                                    // Build/switch the layout's
                                    // mod first (picker path,
                                    // #175); only on success
                                    // apply the root look and
                                    // make it active, so a
                                    // failure keeps the old
                                    // layout, mod, and palette.
                                    // Session only: settings.json
                                    // is never rewritten.
                                    let available =
                                        config::layouts(&args.cfg.rtui_home);
                                    let target = config::next_layout(
                                        &available,
                                        args.cfg.layout_name.as_deref(),
                                        named.as_deref(),
                                    );
                                    match target {
                                        Err(e) => {
                                            last_action = Some(format!(
                                                "layout switch: {e}"
                                            ));
                                        }
                                        Ok(info) if info.error.is_some() => {
                                            last_action = Some(format!(
                                                "layout switch failed: {} (keeping {})",
                                                info.error.as_deref().unwrap_or(""),
                                                args.cfg
                                                    .layout_name
                                                    .as_deref()
                                                    .unwrap_or("current mod")
                                            ));
                                        }
                                        Ok(info) => {
                                            let info = info.clone();
                                            let switched = match &info.mod_name {
                                                None => Ok(None),
                                                Some(mod_name) => {
                                                    let entry = config::picker_mods(
                                                        config::exe_dir().as_deref(),
                                                        &args.cfg.rtui_home,
                                                    )
                                                    .into_iter()
                                                    .find(|e| {
                                                        config::mod_name_is(
                                                            &e.name, mod_name,
                                                        )
                                                    });
                                                    match entry {
                                                        None => Err(format!(
                                                            "layout {}: mod {mod_name} not found (bundled/installed)",
                                                            info.name
                                                        )),
                                                        Some(entry) => switch_mod(
                                                            &mut watcher,
                                                            &entry,
                                                            herdr_data(&snap, &app, &args),
                                                        )
                                                        .map(|name| {
                                                            Some((name, entry))
                                                        }),
                                                    }
                                                }
                                            };
                                            match switched {
                                                Ok(entry) => {
                                                    if let Some((name, entry)) =
                                                        &entry
                                                    {
                                                        args.mod_path =
                                                            entry.main.clone();
                                                        // #195: enabling
                                                        // the layout's mod
                                                        // docks it by
                                                        // manifest
                                                        // place/size (layout
                                                        // presets are
                                                        // place:main and
                                                        // fill the main
                                                        // area), exactly
                                                        // like the picker.
                                                        // A look-only
                                                        // layout (no mod
                                                        // referenced) leaves
                                                        // the current dock
                                                        // untouched.
                                                        let sidebar_width =
                                                            layout.sidebar_width;
                                                        layout =
                                                            LayoutState::docked(
                                                                &args.cfg, name,
                                                                entry,
                                                            );
                                                        layout.sidebar_width =
                                                            sidebar_width;
                                                        if entry.focusable
                                                            && layout.mod_shown()
                                                        {
                                                            app.focus_pane =
                                                                FocusPane::Mod;
                                                        } else if app.focus_pane
                                                            == FocusPane::Mod
                                                            && !layout.mod_shown()
                                                        {
                                                            if !app.focus(
                                                                snap.terminals
                                                                    .len(),
                                                            ) {
                                                                app.focus_pane =
                                                                    FocusPane::Sidebar;
                                                            }
                                                        }
                                                    }
                                                    let look_errors = args
                                                        .cfg
                                                        .apply_layout_look(&info);
                                                    let mut status = format!(
                                                        "layout: {} ({}; {}; session only; {} L next)",
                                                        info.name,
                                                        info.source.label(),
                                                        match &info.mod_name {
                                                            Some(m) => format!(
                                                                "mod {m} ({})",
                                                                layout.dock_label()
                                                            ),
                                                            None => "no mod referenced, look only".into(),
                                                        },
                                                        prefix_label(&args.cfg.prefix)
                                                    );
                                                    if !look_errors.is_empty() {
                                                        status.push_str(&format!(
                                                            "; look warning: {}",
                                                            look_errors.join("; ")
                                                        ));
                                                    }
                                                    last_action = Some(status);
                                                }
                                                Err(e) => {
                                                    last_action = Some(format!(
                                                        "layout switch failed: {e} (keeping {})",
                                                        args.cfg
                                                            .layout_name
                                                            .as_deref()
                                                            .unwrap_or("current mod")
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                    watcher.set_data(herdr_data(
                                        &snap, &app, &args,
                                    ));
                                }
                                config::Action::ReloadConfig => {
                                    args.cfg =
                                        config::Config::load(&args.overrides);
                                    app.apply_space_fold_cfg(&args.cfg, &snap);
                                    // Reload moves only the
                                    // default for new tabs
                                    // (refs #427); live tabs
                                    // keep their session flag.
                                    app.stack_default =
                                        args.cfg.stack_default;
                                    last_action = Some(format!(
                                        "config reloaded (theme {})",
                                        args.cfg.palette.name
                                    ));
                                    refresh_all!();
                                }
                                config::Action::ReportIssue => {
                                    last_action = execute_effects(
&mut terminal,
report_issue_effects(&args, &snap),
&mut notify_limiter,
)
.0;
                                }
                                config::Action::TabNext
                                | config::Action::TabPrev
                                | config::Action::TabSelect(_) => {
                                    let switched = match action {
                                        config::Action::TabNext => {
                                    app.zoom = None;
                                            app.cycle_tab(true, &snap)
                                        }
                                        config::Action::TabPrev => {
                                            app.cycle_tab(false, &snap)
                                        }
                                        config::Action::TabSelect(i) => {
                                            tab_index_for_number(&app, i)
                                                .is_some_and(|j| app.switch_tab(j, &snap))
                                        }
                                        _ => unreachable!(),
                                    };
                                    if switched {
                                        refresh_output(&mut snap, app.selected);
                                        refresh_split_output(&mut snap, &app);
                                        last_action = Some(app.tab_label());
                                    } else {
                                        last_action = Some(format!(
                                            "{} (menu: new tab)",
                                            app.tab_label()
                                        ));
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::CloseTab => {
                                    // prefix+x: close the
                                    // selected split pane first
                                    // (tree collapses, focus
                                    // lands on the neighbor that
                                    // took its share), else the
                                    // tab. The terminal keeps
                                    // running. Never the mod
                                    // dock — when nothing can
                                    // close, the hint says so.
                                    let selected_addr =
                                        app.selected_address(&snap);
                                    let in_tree = match (&app.split, &selected_addr) {
                                        (Some(tree), Some(addr)) => {
                                            tree.contains(addr)
                                        }
                                        _ => false,
                                    };
                                    if in_tree {
                                        let addr = selected_addr.unwrap();
                                        let mut tree = app.split.take().unwrap();
                                        let neighbor = tree.remove(&addr);
                                        // Root collapsed to a
                                        // leaf = single pane.
                                        app.split = match tree {
                                            PaneTree::Leaf(_) => None,
                                            tree => Some(tree),
                                        };
                                        if let Some(neighbor) = neighbor {
                                            if let Some(i) = snap
                                                .terminals
                                                .iter()
                                                .position(|t| t.address == neighbor)
                                            {
                                                app.selected = i;
                                            }
                                        }
                                        app.focus_pane = FocusPane::Pane;
                                        // Down to one pane keeps
                                        // the stack flag (refs
                                        // #427): no title row,
                                        // prefix+c adds a pane
                                        // here again.
                                        refresh_output(&mut snap, app.selected);
                                        refresh_split_output(&mut snap, &app);
                                        last_action = Some(format!(
                                            "pane closed (terminal still running){} \u{2014} {}",
                                            if app.stack {
                                                " \u{00b7} stacked"
                                            } else {
                                                ""
                                            },
                                            app.tab_label()
                                        ));
                                    } else if app.close_tab(&snap) {
                                        refresh_output(&mut snap, app.selected);
                                        refresh_split_output(&mut snap, &app);
                                        last_action = Some(format!(
                                            "tab closed \u{2014} {}",
                                            app.tab_label()
                                        ));
                                    } else if app.split.is_some() {
                                        // Last tab, selection
                                        // outside its tree: x
                                        // cannot close the tab,
                                        // name the route to a
                                        // tree pane instead.
                                        last_action = Some(format!(
                                            "last tab \u{2014} select a split pane to close it (click / {} hjkl)",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    } else {
                                        last_action = Some(close_nothing_hint(
                                            layout.mod_shown(),
                                            &prefix_label(&args.cfg.prefix),
                                        ));
                                    }
                                    let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::NewTerminal
                                | config::Action::NewTab
                                | config::Action::NewTabOrStackPane
                                | config::Action::NewStackPane
                                | config::Action::SplitVertical
                                | config::Action::SplitHorizontal => {
                                    // #78 new panes: spawn a shell
                                    // terminal (live: hc run --bg;
                                    // demo: labelled local pane),
                                    // select + focus it; splits
                                    // keep the previous terminal
                                    // visible beside/below it.
                                    // Split tree (#293): no pane
                                    // limit, nothing evicted. A
                                    // split is refused before
                                    // spawning only when it
                                    // cannot render honestly
                                    // (see split_refusal).
                                    // #427 routing: only the
                                    // prefix+c key is context-
                                    // dependent. Stack on (or
                                    // the menu's new-pane-in-
                                    // stack) splits below the
                                    // expanded pane — tree
                                    // order puts the new pane
                                    // right after it, expanded
                                    // + focused, and toggle-off
                                    // shows it below its origin.
                                    // Menu/mod NewTab is always
                                    // a real tab.
                                    let (stack_pane, is_new_tab) =
                                        stack_pane_route(&action, app.stack);
                                    if stack_pane {
                                        app.stack = true;
                                    }
                                    let dir = match action {
                                        config::Action::SplitVertical => {
                                            Some(SplitDir::Vertical)
                                        }
                                        config::Action::SplitHorizontal => {
                                            Some(SplitDir::Horizontal)
                                        }
                                        _ if stack_pane => {
                                            Some(SplitDir::Horizontal)
                                        }
                                        _ => None,
                                    };
                                    let prev_address =
                                        app.selected_address(&snap);
                                    let refusal = match (dir, &prev_address) {
                                        (Some(d), Some(prev)) => {
                                            let frame = last_frame
                                                .as_ref()
                                                .map(|b| b.area)
                                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                            let geo = pane_geometry(
                                                frame, &args.cfg, &layout,
                                            );
                                            split_refusal(
                                                &app,
                                                prev,
                                                d,
                                                geo.output,
                                                args.cfg
                                                    .border_style
                                                    .border_type()
                                                    .is_some(),
                                                &prefix_label(&args.cfg.prefix),
                                            )
                                        }
                                        _ => None,
                                    };
                                    let finish = |app: &mut App,
                                                      snap: &hc::Snapshot,
                                                      idx: usize,
                                                      what: &str|
                                     -> String {
                                        if is_new_tab {
                                            let label = &snap.terminals[idx].label;
                                            let name = label
                                                .split_whitespace()
                                                .find(|w| w.starts_with("shell"))
                                                .or_else(|| label.split_whitespace().next())
                                                .unwrap_or("shell")
                                                .to_string();
                                            app.new_tab(&name, snap);
                                        }
                                        app.selected = idx;
                                        app.focus_pane = FocusPane::Pane;
                                        if let (Some(d), Some(prev)) =
                                            (dir, &prev_address)
                                        {
                                            // Split the target pane
                                            // in the tree (click-
                                            // ready API); a single
                                            // pane grows a tree.
                                            // Zoom exits so the
                                            // whole tree shows.
                                            let new_addr = snap.terminals[idx]
                                                .address
                                                .clone();
                                            if new_addr != *prev {
                                                match &mut app.split {
                                                    Some(tree) => {
                                                        tree.split(prev, d, &new_addr);
                                                    }
                                                    None => {
                                                        app.split = Some(
                                                            PaneTree::pair(
                                                                prev, d, &new_addr,
                                                            ),
                                                        );
                                                    }
                                                }
                                                app.zoom = None;
                                            }
                                        } else if is_new_tab {
                                            app.split = None;
                                        }
                                        // New terminal alone keeps
                                        // the tree: selection is
                                        // outside it (shown alone)
                                        // until a tree pane is
                                        // reselected.
                                        format!(
                                            "{what}: {} (typing here{})",
                                            snap.terminals[idx].label,
                                            if app.stack && dir.is_some() {
                                                " \u{00b7} stacked"
                                            } else {
                                                ""
                                            }
                                        )
                                    };
                                    if let Some(msg) = refusal {
                                        // Refused: nothing spawns,
                                        // every pane stays visible.
                                        last_action = Some(msg);
                                    } else if snap.live {
                                        let before: Vec<String> = snap
                                            .terminals
                                            .iter()
                                            .map(|t| t.address.clone())
                                            .collect();
                                        let name =
                                            unique_terminal_name(&snap);
                                        // #427: a stack pane
                                        // inherits the origin
                                        // pane's cwd (hc run
                                        // --cwd); other spawns
                                        // keep hc's default.
                                        let origin_cwd = if stack_pane {
                                            snap.terminals
                                                .get(app.selected)
                                                .and_then(|t| t.cwd.clone())
                                        } else {
                                            None
                                        };
                                        match hc::spawn_terminal(
                                            args.cfg.hc_path.as_deref(),
                                            args.cfg.core.as_deref(),
                                            args.cfg.socket.as_deref(),
                                            args.cfg.session.as_deref(),
                                            &name,
                                            origin_cwd.as_deref(),
                                        ) {
                                            Ok(()) => {
                                                let mut found = None;
                                                for attempt in 0..20 {
                                                    refresh_all!();
                                                    found = snap
                                                        .terminals
                                                        .iter()
                                                        .position(|t| {
                                                            !before.contains(
                                                                &t.address,
                                                            ) || t.label
                                                                .split_whitespace()
                                                                .any(|w| w == name)
                                                        });
                                                    if found.is_some()
                                                        || attempt == 19
                                                    {
                                                        break;
                                                    }
                                                    std::thread::sleep(
                                                        Duration::from_millis(100),
                                                    );
                                                }
                                                match found {
                                                    Some(idx) => {
                                                        last_action = Some(finish(
                                                            &mut app,
                                                            &snap,
                                                            idx,
                                                            if is_new_tab {
                                                                "new tab"
                                                            } else if stack_pane {
                                                                "new pane in stack"
                                                            } else {
                                                                "new terminal"
                                                            },
                                                        ));
                                                        refresh_output(
                                                            &mut snap,
                                                            app.selected,
                                                        );
                                                        refresh_split_output(
                                                            &mut snap, &app,
                                                        );
                                                    }
                                                    None => {
                                                        last_action = Some(format!(
                                                            "new terminal {name} spawned, not listed yet \u{2014} press r"
                                                        ));
                                                    }
                                                }
                                            }
                                            Err(e) => {
                                                last_action = Some(format!(
                                                    "new terminal failed: {e}"
                                                ));
                                            }
                                        }
                                    } else {
                                        let idx = demo_new_terminal(&mut snap);
                                        last_action = Some(finish(
                                            &mut app,
                                            &snap,
                                            idx,
                                            if is_new_tab {
                                                "new demo tab"
                                            } else if stack_pane {
                                                "new demo pane in stack"
                                            } else {
                                                "new demo terminal"
                                            },
                                        ));
                                    }
                                    watcher.set_data(herdr_data(
                                        &snap, &app, &args,
                                    ));
                                }
                                config::Action::Disabled => {
                                    last_action =
                                        Some("disabled (your binding)".into());
                                }
                                config::Action::Draft(draft) => {
                                    // send: draft-editor mapping
                                    // until raw attach. Submit
                                    // reuses the Enter path by
                                    // synthesizing it below via
                                    // draft_submit flag handling:
                                    // here we only edit the draft.
                                    use config::DraftAction as D;
                                    match draft {
                                        D::WordDeleteBefore => app.delete_word_before(),
                                        D::WordLeft => app.move_word(false),
                                        D::WordRight => app.move_word(true),
                                        D::WordDeleteAfter => app.delete_word_after(),
                                        D::Home => app.cursor_home(),
                                        D::End => app.cursor_end(),
                                        D::KillLine => app.kill_line(),
                                        D::KillToEnd => app.kill_to_end(),
                                        D::Backspace => app.backspace(),
                                        D::Delete => app.delete(),
                                        D::Left => app.move_cursor(-1),
                                        D::Right => app.move_cursor(1),
                                        D::Insert(text) => {
                                            for c in text.chars() {
                                                app.type_char(c);
                                            }
                                        }
                                        D::Submit => {
                                            if let Some(pin) = app.pin_unavailable(&snap) {
                                                // Keep the draft;
                                                // never send it to
                                                // the fallback pane.
                                                last_action = Some(format!(
                                                    "{}\u{b7}{} unavailable \u{2014} draft kept, not sent",
                                                    pin.machine, pin.name
                                                ));
                                            } else if let Some(line) = app.submit() {
                                                if snap.live {
                                                    if let (Some(socket), Some(address)) = (
                                                        snap.socket.clone(),
                                                        app.selected_address(&snap),
                                                    ) {
                                                        last_action = Some(format!("sending to {address}…"));
                                                        let tx = send_tx.clone();
                                                        std::thread::spawn(move || {
                                                            let msg = match hc::send_line(&socket, &address, &line) {
                                                                Ok(()) => format!("sent to {address}"),
                                                                Err(e) => format!("send failed: {e}"),
                                                            };
                                                            let _ = tx.send(msg);
                                                        });
                                                    }
                                                } else {
                                                    demo_echo(&mut snap, app.selected, &line);
                                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                                }
                                            }
                                        }
                                    }
                                }
                                config::Action::Mod(name) => {
                                    // Mod-registered named
                                    // action (herdr.action):
                                    // dispatch like a click. A
                                    // closed mod (#195) gets none.
                                    if layout.mod_dock == ModDock::Hidden {
                                        last_action = Some(format!(
                                            "mod closed — {name} not dispatched ({} m opens a mod)",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    } else if !watcher.click(&name) {
                                        last_action = Some(format!(
                                            "unsupported: {name} (mod registered no handler)"
                                        ));
                                    } else {
                                        let (msg, quit_effect) =
                                            handle_effects!(
                                            watcher
                                                .take_effects()
                                                .into_iter()
                                                .map(|e| (None::<String>, e))
                                                .collect::<Vec<_>>()
                                        );
                                        quit = quit_effect;
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    }
                                }
                                config::Action::RunCommand(cmd, args_json) => {
                                    // herdr.run dispatch (refs #424):
                                    // upstream semantics — failures
                                    // are status/toast, never fake.
                                    let v: serde_json::Value =
                                        serde_json::from_str(&args_json)
                                            .unwrap_or(serde_json::Value::Null);
                                    let obj = v.as_object();
                                    let get_s = |k: &str| -> Option<String> {
                                        obj.and_then(|o| o.get(k))
                                            .and_then(|x| x.as_str())
                                            .map(str::to_string)
                                            .filter(|s| !s.trim().is_empty())
                                    };
                                    let get_i = |k: &str| -> Option<i64> {
                                        obj.and_then(|o| o.get(k))
                                            .and_then(|x| x.as_i64())
                                    };
                                    let get_b = |k: &str| -> Option<bool> {
                                        obj.and_then(|o| o.get(k))
                                            .and_then(|x| x.as_bool())
                                    };
                                    let has = |k: &str| -> bool {
                                        obj.is_some_and(|o| {
                                            o.get(k).is_some_and(|x| !x.is_null())
                                        })
                                    };
                                    let fail = |cmd: &str, why: String| -> String {
                                        format!("{cmd} failed: {why}")
                                    };
                                    // Resolve terminal by address,
                                    // label, or 1-based index string.
                                    let resolve_term = |snap: &hc::Snapshot,
                                                        id: &str|
                                     -> Option<usize> {
                                        snap.terminals
                                            .iter()
                                            .position(|t| t.address == id)
                                            .or_else(|| {
                                                snap.terminals.iter().position(|t| {
                                                    t.label == id
                                                        || t.label
                                                            .split_whitespace()
                                                            .any(|w| w == id)
                                                })
                                            })
                                            .or_else(|| {
                                                id.parse::<usize>()
                                                    .ok()
                                                    .filter(|i| {
                                                        *i >= 1
                                                            && *i <= snap.terminals.len()
                                                    })
                                                    .map(|i| i - 1)
                                            })
                                    };
                                    let mut msg: Option<String> = None;
                                    match cmd.as_str() {
                                        "app.help" => {
                                            pending_actions.push_back(config::Action::Help);
                                        }
                                        "window.close" | "app.quit" => quit = true,
                                        "app.palette" => {
                                            pending_actions.push_back(config::Action::Menu);
                                        }
                                        "app.feedback" => {
                                            if has("message") || has("from") {
                                                msg = Some(fail(&cmd, "message/from draft args unsupported in herdr-rtui; opening report issue".into()));
                                            }
                                            pending_actions.push_back(config::Action::ReportIssue);
                                        }
                                        "app.theme" => {
                                            match get_s("name") {
                                                None => msg = Some(fail(&cmd, "app.theme needs name".into())),
                                                Some(n) => match args.cfg.apply_theme(&n) {
                                                    Ok(()) => msg = Some(format!("theme: {n}")),
                                                    Err(e) => msg = Some(fail(&cmd, e)),
                                                },
                                            }
                                        }
                                        "layout.switch" => {
                                            pending_actions.push_back(
                                                config::Action::LayoutSwitch(get_s("name")));
                                        }
                                        "layout.toggle" | "layout.show" | "layout.hide" => {
                                            match get_s("id") {
                                                Some(id) if id.starts_with("sidebar") => {
                                                    let want = match cmd.as_str() {
                                                        "layout.show" => Some(true),
                                                        "layout.hide" => Some(false),
                                                        _ => None,
                                                    };
                                                    match want {
                                                        Some(w) if args.cfg.sidebar_visible == w => {
                                                            msg = Some(format!("sidebar already {}", if w { "shown" } else { "hidden" }));
                                                        }
                                                        _ => pending_actions.push_back(config::Action::ToggleSidebar),
                                                    }
                                                }
                                                Some(id) => msg = Some(fail(&cmd, format!("layout node {id:?} unsupported in herdr-rtui (sidebar only)"))),
                                                None => msg = Some(fail(&cmd, format!("{cmd} needs id"))),
                                            }
                                        }
                                        "layout.resize" => {
                                            match get_s("id") {
                                                Some(id) if id.starts_with("sidebar") => {
                                                    if has("weight") {
                                                        msg = Some(fail(&cmd, "weight unsupported; use px".into()));
                                                    } else if let Some(px) = get_i("px") {
                                                        // px -> cells approx 8px/cell.
                                                        let cells = ((px + 4) / 8).clamp(16, 60) as u16;
                                                        args.cfg.sidebar_width = cells;
                                                        args.cfg.sidebar_visible = true;
                                                        msg = Some(format!("sidebar width {cells} cells (approx from {px}px)"));
                                                    } else {
                                                        msg = Some(fail(&cmd, "layout.resize needs px".into()));
                                                    }
                                                }
                                                Some(id) => msg = Some(fail(&cmd, format!("layout node {id:?} unsupported (sidebar only)"))),
                                                None => msg = Some(fail(&cmd, "layout.resize needs id".into())),
                                            }
                                        }
                                        "space.next" => pending_actions.push_back(config::Action::SpaceNext),
                                        "space.prev" => pending_actions.push_back(config::Action::SpacePrev),
                                        "tab.next" => pending_actions.push_back(config::Action::TabNext),
                                        "tab.prev" => pending_actions.push_back(config::Action::TabPrev),
                                        "agent.next" => pending_actions.push_back(config::Action::SelectNext),
                                        "agent.prev" => pending_actions.push_back(config::Action::SelectPrev),
                                        "agent.select" => match get_i("index") {
                                            Some(i) if i >= 1 => pending_actions
                                                .push_back(config::Action::SelectIndex((i - 1) as usize)),
                                            _ => msg = Some(fail(&cmd, "agent.select needs index >= 1".into())),
                                        },
                                        "space.select" => {
                                            if let Some(i) = get_i("index") {
                                                if i >= 1 {
                                                    pending_actions.push_back(config::Action::SpaceSelect((i - 1) as usize));
                                                } else {
                                                    msg = Some(fail(&cmd, "index must be >= 1".into()));
                                                }
                                            } else if let Some(id) = get_s("id") {
                                                let spaces: Vec<SpaceId> = {
                                                    let mut seen: Vec<SpaceId> = Vec::new();
                                                    for t in &snap.terminals {
                                                        let sid = terminal_space_id(&snap, t);
                                                        if !seen.contains(&sid) { seen.push(sid); }
                                                    }
                                                    seen
                                                };
                                                let found = spaces.iter().find(|s| {
                                                    s.key() == id || s.name == id
                                                }).cloned();
                                                match found {
                                                    Some(sid) => {
                                                        if app.select_space(&snap, &sid).is_some() {
                                                            refresh_output(&mut snap, app.selected);
                                                            msg = Some(format!("space: {}", sid.label()));
                                                        } else {
                                                            msg = Some(fail(&cmd, format!("space {id:?} has no selectable terminal")));
                                                        }
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown space {id:?}"))),
                                                }
                                            } else {
                                                msg = Some(fail(&cmd, "space.select needs index or id".into()));
                                            }
                                        }
                                        "tab.select" => {
                                            if let Some(i) = get_i("index") {
                                                if i >= 1 {
                                                    pending_actions.push_back(config::Action::TabSelect((i - 1) as usize));
                                                } else {
                                                    msg = Some(fail(&cmd, "index must be >= 1".into()));
                                                }
                                            } else if let Some(id) = get_s("id") {
                                                // Synthesized tab id = terminal
                                                // index+1 (loader tabs()).
                                                match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        app.focus_pane = FocusPane::Pane;
                                                        refresh_output(&mut snap, app.selected);
                                                        msg = Some(format!("tab: {}", snap.terminals[idx].label));
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown tab {id:?}"))),
                                                }
                                            } else {
                                                msg = Some(fail(&cmd, "tab.select needs index or id".into()));
                                            }
                                        }
                                        "pane.focus" | "agent.focus" | "terminal.peek" => {
                                            let id = get_s("terminal").or_else(|| get_s("pane"));
                                            match id {
                                                None if cmd == "pane.focus" => {
                                                    pending_actions.push_back(config::Action::Focus);
                                                }
                                                None => msg = Some(fail(&cmd, format!("{cmd} needs terminal"))),
                                                Some(id) => match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        app.force_leave_pin_tab(&snap);
                                                        app.focus_pane = FocusPane::Pane;
                                                        refresh_output(&mut snap, app.selected);
                                                        msg = Some(format!(
                                                            "{}: {} (approx: focus, no peek overlay)",
                                                            cmd, snap.terminals[idx].label));
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown terminal {id:?}"))),
                                                },
                                            }
                                        }
                                        "pane.go" => match get_s("direction").as_deref() {
                                            Some("left") => pending_actions.push_back(config::Action::FocusLeft),
                                            Some("down") => pending_actions.push_back(config::Action::FocusDown),
                                            Some("up") => pending_actions.push_back(config::Action::FocusUp),
                                            Some("right") => pending_actions.push_back(config::Action::FocusRight),
                                            _ => msg = Some(fail(&cmd, "pane.go needs direction left|down|up|right".into())),
                                        },
                                        "pane.zoom" => {
                                            match get_s("pane") {
                                                None => pending_actions.push_back(config::Action::ZoomToggle),
                                                Some(id) => match resolve_term(&snap, &id) {
                                                    Some(idx) if idx == app.selected => {
                                                        pending_actions.push_back(config::Action::ZoomToggle);
                                                    }
                                                    Some(_) => msg = Some(fail(&cmd, "pane.zoom pane arg must be the selected pane in herdr-rtui".into())),
                                                    None => msg = Some(fail(&cmd, format!("unknown pane {id:?}"))),
                                                },
                                            }
                                        }
                                        "tab.close" | "pane.close" => {
                                            if has("id") || has("pane") {
                                                let id = get_s("id").or_else(|| get_s("pane")).unwrap_or_default();
                                                match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        pending_actions.push_back(config::Action::CloseTab);
                                                        msg = Some("close: view only, terminal keeps running (approx)".into());
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown id {id:?}"))),
                                                }
                                            } else {
                                                pending_actions.push_back(config::Action::CloseTab);
                                                msg = Some("close: view only, terminal keeps running (approx)".into());
                                            }
                                        }
                                        "tab.rename" => {
                                            match get_s("name") {
                                                None => msg = Some(fail(&cmd, "tab.rename without name prompts upstream; no prompt in herdr-rtui — pass name".into())),
                                                Some(n) => {
                                                    let idx = match get_s("id") {
                                                        Some(id) => id.parse::<usize>().ok()
                                                            .filter(|i| *i >= 1 && *i <= app.tabs.len())
                                                            .map(|i| i - 1),
                                                        None => Some(app.active_tab),
                                                    };
                                                    match idx {
                                                        Some(i) => {
                                                            app.tabs[i].name = n.clone();
                                                            msg = Some(format!("tab renamed: {n} (local)"));
                                                        }
                                                        None => msg = Some(fail(&cmd, "unknown tab id".into())),
                                                    }
                                                }
                                            }
                                        }
                                        "tab.move" => {
                                            let cur = app.active_tab;
                                            let target = if let Some(i) = get_i("index") {
                                                if i >= 1 { Some((i - 1) as usize) } else { None }
                                            } else if let Some(by) = get_i("by") {
                                                let n = app.tabs.len() as i64;
                                                if n > 0 {
                                                    Some(((cur as i64 + by).rem_euclid(n)) as usize)
                                                } else { None }
                                            } else { None };
                                            match target {
                                                Some(t) if t < app.tabs.len() => {
                                                    let tab = app.tabs.remove(cur);
                                                    app.tabs.insert(t, tab);
                                                    app.active_tab = t;
                                                    app.reorder_tabs();
                                                    msg = Some(format!("tab moved: {}", app.tab_label()));
                                                }
                                                _ => msg = Some(fail(&cmd, "tab.move needs index>=1 or by, within range".into())),
                                            }
                                        }
                                        "terminal.pin" => {
                                            match (get_s("terminal"), get_b("pinned")) {
                                                (Some(id), Some(pinned)) => match resolve_term(&snap, &id) {
                                                    Some(idx) => {
                                                        app.selected = idx;
                                                        let is_pinned = app.tabs.iter().any(|t| {
                                                            t.pin.as_ref().is_some_and(|p| {
                                                                p.address == snap.terminals[idx].address
                                                            })
                                                        });
                                                        if is_pinned == pinned {
                                                            msg = Some(format!("terminal.pin: already {} (local pin approx)",
                                                                if pinned { "pinned" } else { "unpinned" }));
                                                        } else {
                                                            let m = app.toggle_pin(&snap);
                                                            let _ = args.cfg.persist_pinned_tabs(&app.pinned_tabs());
                                                            msg = Some(format!("{m} (local pin approx)"));
                                                        }
                                                    }
                                                    None => msg = Some(fail(&cmd, format!("unknown terminal {id:?}"))),
                                                },
                                                _ => msg = Some(fail(&cmd, "terminal.pin needs terminal + pinned".into())),
                                            }
                                        }
                                        "terminal.kill" => {
                                            match get_s("terminal") {
                                                None => msg = Some(fail(&cmd, "terminal.kill needs terminal".into())),
                                                Some(id) => {
                                                    let addr = resolve_term(&snap, &id)
                                                        .map(|i| snap.terminals[i].address.clone())
                                                        .unwrap_or(id);
                                                    if !snap.live {
                                                        msg = Some(fail(&cmd, "demo: no live hc, nothing killed".into()));
                                                    } else {
                                                        match hc::kill_terminal(
                                                            args.cfg.hc_path.as_deref(),
                                                            args.cfg.core.as_deref(),
                                                            args.cfg.socket.as_deref(),
                                                            args.cfg.session.as_deref(),
                                                            &addr,
                                                        ) {
                                                            Ok(()) => {
                                                                refresh_all!();
                                                                msg = Some(format!("terminal killed: {addr}"));
                                                            }
                                                            Err(e) => msg = Some(fail(&cmd, e)),
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        "mod.open" => {
                                            match get_s("name") {
                                                None => msg = Some(fail(&cmd, "mod.open needs name".into())),
                                                Some(n) => {
                                                    // Open-only (Q3): overlay spec
                                                    // like openOverlay{mod}.
                                                    let spec = serde_json::json!({"mod": n}).to_string();
                                                    let oid = format!("run-mod-{n}");
                                                    match overlays.open_from_spec(
                                                        oid, &spec,
                                                        &herdr_data(&snap, &app, &args),
                                                        &args.cfg,
                                                    ) {
                                                        Ok(m) => msg = Some(m),
                                                        Err(e) => msg = Some(fail(&cmd, e)),
                                                    }
                                                }
                                            }
                                        }
                                        "overlay.close" => {
                                            match get_s("id") {
                                                Some(id) => {
                                                    if overlays.close(&id).is_some() {
                                                        msg = Some(format!("overlay closed: {id}"));
                                                    } else {
                                                        msg = Some(fail(&cmd, format!("unknown overlay {id:?}")));
                                                    }
                                                }
                                                None => match overlays.esc_close() {
                                                    Some(m) => msg = Some(m),
                                                    None => msg = Some(fail(&cmd, "no overlay open".into())),
                                                },
                                            }
                                        }
                                        "space.new" | "tab.new" | "terminal.open" | "pane.split" => {
                                            // Spawn family (approx model).
                                            let unsupported_args: Vec<&str> = ["mod", "props", "space"]
                                                .into_iter().filter(|k| has(k)).collect();
                                            if !unsupported_args.is_empty() {
                                                msg = Some(fail(&cmd, format!(
                                                    "unsupported arg(s) {} in herdr-rtui",
                                                    unsupported_args.join(", "))));
                                            } else if has("task") && !has("argv") {
                                                msg = Some(fail(&cmd, "task without argv unsupported".into()));
                                            } else {
                                                let direction = get_s("direction");
                                                let place = get_s("place");
                                                let split_dir = if cmd == "pane.split" {
                                                    match direction.as_deref() {
                                                        Some("right") => Some(SplitDir::Vertical),
                                                        Some("down") => Some(SplitDir::Horizontal),
                                                        _ => None,
                                                    }
                                                } else if cmd == "terminal.open" {
                                                    match place.as_deref() {
                                                        None | Some("tab") => None,
                                                        Some("right") => Some(SplitDir::Vertical),
                                                        Some("down") => Some(SplitDir::Horizontal),
                                                        Some(_) => None,
                                                    }
                                                } else { None };
                                                let bad_place = (cmd == "pane.split" && split_dir.is_none())
                                                    || (cmd == "terminal.open" && place.is_some()
                                                        && !matches!(place.as_deref(), Some("tab" | "right" | "down")));
                                                if bad_place {
                                                    msg = Some(fail(&cmd, "needs direction/place right|down (tab for terminal.open)".into()));
                                                } else if has("pane") && get_s("pane")
                                                    .and_then(|id| resolve_term(&snap, &id))
                                                    .is_none() {
                                                    msg = Some(fail(&cmd, "unknown pane".into()));
                                                } else {
                                                    if let Some(id) = get_s("pane") {
                                                        if let Some(idx) = resolve_term(&snap, &id) {
                                                            app.selected = idx;
                                                        }
                                                    }
                                                    let focus = get_b("focus").unwrap_or(true);
                                                    let prev_address = app.selected_address(&snap);
                                                    let argv: Vec<String> = obj
                                                        .and_then(|o| o.get("argv"))
                                                        .and_then(|a| a.as_array())
                                                        .map(|a| a.iter()
                                                            .filter_map(|x| x.as_str().map(str::to_string))
                                                            .collect())
                                                        .unwrap_or_default();
                                                    let argv_bad = has("argv") && (argv.is_empty()
                                                        || obj.and_then(|o| o.get("argv"))
                                                            .and_then(|a| a.as_array())
                                                            .is_some_and(|a| a.len() != argv.len()));
                                                    if argv_bad {
                                                        msg = Some(fail(&cmd, "argv must be a non-empty string array".into()));
                                                    } else {
                                                        let mut argv = argv;
                                                        if let Some(task) = get_s("task") {
                                                            argv.push(task);
                                                        }
                                                        let name = get_s("name")
                                                            .or_else(|| get_s("tab"))
                                                            .unwrap_or_else(|| unique_terminal_name(&snap));
                                                        let machine = get_s("machine")
                                                            .filter(|m| !m.is_empty() && m != "local");
                                                        let folder = get_s("folder");
                                                        let labels: Vec<(&str, &str)> = Vec::new();
                                                        let idx = if snap.live {
                                                            let before: Vec<String> = snap.terminals.iter()
                                                                .map(|t| t.address.clone()).collect();
                                                            match hc::spawn_terminal_cmd(
                                                                args.cfg.hc_path.as_deref(),
                                                                args.cfg.core.as_deref(),
                                                                args.cfg.socket.as_deref(),
                                                                args.cfg.session.as_deref(),
                                                                &name,
                                                                machine.as_deref(),
                                                                folder.as_deref(),
                                                                &argv,
                                                                &labels,
                                                            ) {
                                                                Ok(()) => {
                                                                    let mut found = None;
                                                                    for attempt in 0..20 {
                                                                        refresh_all!();
                                                                        found = snap.terminals.iter().position(|t| {
                                                                            !before.contains(&t.address)
                                                                                || t.label.split_whitespace().any(|w| w == name)
                                                                        });
                                                                        if found.is_some() || attempt == 19 { break; }
                                                                        std::thread::sleep(Duration::from_millis(100));
                                                                    }
                                                                    found
                                                                }
                                                                Err(e) => {
                                                                    msg = Some(fail(&cmd, e));
                                                                    None
                                                                }
                                                            }
                                                        } else {
                                                            Some(demo_new_terminal(&mut snap))
                                                        };
                                                        if let Some(idx) = idx {
                                                            if run_spawn_opens_new_tab(&cmd, split_dir.is_some()) {
                                                                app.new_tab(&name, &snap);
                                                                app.split = None;
                                                            }
                                                            if let (Some(d), Some(prev)) = (split_dir, &prev_address) {
                                                                let new_addr = snap.terminals[idx].address.clone();
                                                                if new_addr != *prev {
                                                                    match &mut app.split {
                                                                        Some(tree) => { tree.split(prev, d, &new_addr); }
                                                                        None => app.split = Some(PaneTree::pair(prev, d, &new_addr)),
                                                                    }
                                                                    app.zoom = None;
                                                                }
                                                            }
                                                            if focus {
                                                                app.selected = idx;
                                                                app.focus_pane = FocusPane::Pane;
                                                            }
                                                            refresh_output(&mut snap, app.selected);
                                                            refresh_split_output(&mut snap, &app);
                                                            msg = Some(format!(
                                                                "{cmd}: {} (approx{})",
                                                                snap.terminals[idx].label,
                                                                if snap.live { "" } else { ", demo" }));
                                                        } else if msg.is_none() {
                                                            msg = Some(format!("{cmd}: spawned {name}, not listed yet — press r"));
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        _ => {
                                            msg = Some(fail(&cmd,
                                                "unsupported in herdr-rtui (see docs/mod-compat.md)".into()));
                                        }
                                    }
                                    if let Some(m) = msg {
                                        last_action = Some(m);
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                config::Action::Unsupported(name) => {
                                    last_action =
                                        Some(format!("unsupported: {name}"));
                                }
                            }
                        }
                        if quit {
                            break;
                        }
                        if !app.prefix_pending && alt_digit(&key).is_some()
                        {
                            let idx = alt_digit(&key).unwrap();
                            if tab_index_for_number(&app, idx)
                                .is_some_and(|i| app.switch_tab(i, &snap))
                            {
                                app.focus_pane = FocusPane::Pane;
                                refresh_output(&mut snap, app.selected);
                                watcher.set_data(herdr_data(&snap, &app, &args));
                                last_action = Some(app.tab_label());
                            } else {
                                last_action = Some(format!("no tab {}", idx + 1));
                            }
                        } else if !app.prefix_pending && alt_shift_digit(&key).is_some()
                        {
                            // Alt+Shift+1..9 switch
                            // machine; terminal/WM may eat
                            // it — fallback prefix+m cycles.
                            let idx = alt_shift_digit(&key).unwrap();
                            match app.switch_machine(&snap, idx) {
                                Some(label) => {
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                    last_action = Some(format!(
                                        "machine {label} \u{2014} j/k panes \u{b7} Enter focus"
                                    ));
                                }
                                None => {
                                    last_action = Some(format!(
                                        "no machine {} (prefix+m cycles machines)",
                                        idx + 1
                                    ));
                                }
                            }
                        } else if key.modifiers.contains(KeyModifiers::ALT)
                            && matches!(key.code, KeyCode::Up | KeyCode::Down)
                            && !blocked_indices(&snap).is_empty()
                        {
                            // Alt+Up/Down cycles (#398)
                            // needs-you panes. Only when
                            // someone is blocked, so the
                            // chord otherwise reaches the
                            // program (attach) untouched.
                            let dir = if key.code == KeyCode::Down { 1 } else { -1 };
                            if let Some(idx) = blocked_jump(&snap, app.selected, dir) {
                                app.selected = idx;
                                app.force_leave_pin_tab(&snap);
                                app.focus_pane = FocusPane::Pane;
                                refresh_output(&mut snap, app.selected);
                                watcher.set_data(herdr_data(&snap, &app, &args));
                                last_action = Some(format!(
                                    "needs you: {}",
                                    snap.terminals[idx].label
                                ));
                            }
                        } else if app.prefix_pending || consumed {
                            // Swallow the prefix key itself and
                            // any key a binding consumed.
                        } else if layout.mod_shown()
                            && app.focus_pane == FocusPane::Mod
                            && watcher.node.focused_input_id().is_some()
                        {
                            // Mod Input (#413, design A): a
                            // focused field owns plain typing.
                            // Prefix already dispatched above,
                            // so Ctrl+B is never trapped. Esc
                            // returns keyboard to the pane
                            // (value kept); Tab/Shift+Tab cycle
                            // fields in render order.
                            let id = watcher.node.focused_input_id().unwrap();
                            match key.code {
                                KeyCode::Esc => {
                                    watcher.input(&id, "blur", "");
                                    app.focus_pane = FocusPane::Pane;
                                    last_action = Some("unfocus".into());
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Tab | KeyCode::BackTab => {
                                    if let Some(next) = mod_input_cycle(
                                        &watcher.node,
                                        &id,
                                        key.code == KeyCode::Tab,
                                    ) {
                                        watcher.input(&next, "focus", "");
                                    }
                                }
                                _ => {
                                    if let Some((op, text)) = mod_input_op(
                                        &key,
                                        watcher.node.focused_input_kind()
                                            == Some("textarea"),
                                    ) {
                                        watcher.input(&id, op, &text);
                                        let (msg, quit_effect) = handle_effects!(
                                            watcher
                                                .take_effects()
                                                .into_iter()
                                                .map(|e| (None::<String>, e))
                                                .collect::<Vec<_>>()
                                        );
                                        quit = quit_effect;
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    }
                                }
                            }
                        } else if attach_focused {
                            // Raw keys (#287): every unbound key
                            // is the program's — vim hjkl/i/Esc/
                            // :q!, less Space/q, shell history
                            // and completion all behave like a
                            // normal shell. No draft, so no
                            // concatenation ($ qq) class of bug.
                            if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                if let Some(bytes) = attach::key_to_bytes(
                                    &key,
                                    grid.application_cursor(),
                                ) {
                                    handle.send(bytes);
                                }
                            }
                        } else if app.focused() {
                            match key.code {
                                // #163: Tab/Shift-Tab/Esc belong
                                // to the program in Pane focus —
                                // never cycle/unfocus/quit, and
                                // not inserted into the draft.
                                // Reserved honestly until raw
                                // attach can deliver them.
                                KeyCode::Tab
                                | KeyCode::BackTab
                                | KeyCode::Esc
                                | KeyCode::Up
                                | KeyCode::Down => {
                                    // Program keys, delivered
                                    // via terminal.keys (focus
                                    // stays prefix+Tab/Esc).
                                    if let Some(name) = hc_key_name(&key) {
                                        last_action = Some(dispatch_program_keys(
                                            &snap,
                                            &app,
                                            vec![name],
                                            &send_tx,
                                        ));
                                    }
                                }
                                KeyCode::Enter => {
                                    if let Some(pin) = app.pin_unavailable(&snap) {
                                        last_action = Some(format!(
                                            "{}\u{b7}{} unavailable \u{2014} draft kept, not sent",
                                            pin.machine, pin.name
                                        ));
                                    } else if let Some(line) = app.submit() {
                                        if line.is_empty() && snap.live {
                                            // Bare Enter = keys
                                            // enter, not empty
                                            // paste+Enter (paste-
                                            // guard TUIs swallow
                                            // the latter; this is
                                            // the submit recovery).
                                            last_action = Some(dispatch_program_keys(
                                                &snap,
                                                &app,
                                                vec!["enter".into()],
                                                &send_tx,
                                            ));
                                        } else if snap.live {
                                            if let (Some(socket), Some(address)) = (
                                                snap.socket.clone(),
                                                app.selected_address(&snap),
                                            ) {
                                                last_action =
                                                    Some(format!("sending to {address}…"));
                                                let tx = send_tx.clone();
                                                std::thread::spawn(move || {
                                                    let msg = match hc::send_line(
                                                        &socket, &address, &line,
                                                    ) {
                                                        Ok(()) => {
                                                            format!("sent to {address}")
                                                        }
                                                        Err(e) => format!("send failed: {e}"),
                                                    };
                                                    let _ = tx.send(msg);
                                                });
                                            }
                                        } else {
                                            demo_echo(&mut snap, app.selected, &line);
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        }
                                    }
                                }
                                KeyCode::Backspace => app.backspace(),
                                KeyCode::Delete => app.delete(),
                                KeyCode::Left => app.move_cursor(-1),
                                KeyCode::Right => app.move_cursor(1),
                                KeyCode::Home => app.cursor_home(),
                                KeyCode::End => app.cursor_end(),
                                KeyCode::Char(c)
                                    if key.modifiers.contains(KeyModifiers::CONTROL) =>
                                {
                                    match c.to_ascii_lowercase() {
                                        'a' => app.cursor_home(),
                                        'e' => app.cursor_end(),
                                        'u' => app.kill_line(),
                                        'k' => app.kill_to_end(),
                                        'w' => app.delete_word_before(),
                                        _ => {}
                                    }
                                }
                                // Plain/shift chars type; ctrl/alt
                                // chords never insert letters.
                                KeyCode::Char(c)
                                    if !key.modifiers.intersects(
                                        KeyModifiers::CONTROL
                                            | KeyModifiers::ALT
                                            | KeyModifiers::SUPER,
                                    ) =>
                                {
                                    app.type_char(c)
                                }
                                _ => {}
                            }
                        } else {
                            match key.code {
                                KeyCode::Tab | KeyCode::BackTab => {
                                    let was_zoomed = app.zoom.is_some();
                                    app.cycle_focus_sidebar(
                                        key.code == KeyCode::Tab,
                                        snap.terminals.len(),
                                        args.cfg.sidebar_visible,
                                        layout.mod_shown(),
                                    );
                                    if was_zoomed && app.zoom.is_none() {
                                        last_action = Some(format!(
                                            "focus {} \u{00b7} zoom off",
                                            app.focus_pane.label()
                                        ));
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Esc
                                    if app.focus_pane == FocusPane::Mod =>
                                {
                                    let was_zoomed = app.zoom.is_some();
                                    app.unfocus_to(args.cfg.sidebar_visible, layout.mod_shown());
                                    last_action = Some(unfocus_feedback(
                                        was_zoomed,
                                        app.zoom.is_none(),
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // #151: Esc is back/cancel only, never
                                // quit: it clears the machine/space
                                // filter, else hints how to quit.
                                KeyCode::Esc => {
                                    let cleared = if app.machine_switch.take().is_some() {
                                        app.selected_machine = None;
                                        true
                                    } else {
                                        app.clear_sidebar_filter()
                                    };
                                    refresh_output(&mut snap, app.selected);
                                    last_action = Some(if cleared {
                                        format!(
                                            "focus cleared — {} q quits",
                                            args.cfg.prefix.describe()
                                        )
                                    } else {
                                        format!(
                                            "Esc does not quit — {} q quits",
                                            args.cfg.prefix.describe()
                                        )
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                // #151: plain q does not quit;
                                // only prefix+q (Ctrl+B q) does.
                                KeyCode::Char('q') => {
                                    last_action = Some(format!(
                                        "q does not quit — {} q quits",
                                        args.cfg.prefix.describe()
                                    ));
                                }
                                KeyCode::Char('r') => refresh_all!(),
                                // #71/#349 machine selection: m
                                // cycles machines (then none),
                                // j/k move the machine while one
                                // is selected, f focuses it
                                // (folds the others), h/l fold
                                // it, y copies its id, i
                                // explains invite honestly.
                                KeyCode::Char('s') => {
                                    // #110/#349: cycle spaces in
                                    // hierarchy order, across
                                    // machines.
                                    if let Some(id) = app.cycle_space(&snap, true) {
                                        refresh_output(&mut snap, app.selected);
                                        last_action = Some(format!(
                                            "space {} — {} terminal(s) shown",
                                            id.label(),
                                            app.visible_terminals(&snap).len()
                                        ));
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('m') => {
                                    // Fallback when Alt+Shift+number
                                    // is eaten: m cycles machines
                                    // into the same switch mode.
                                    let count = machine_nodes(&snap).len();
                                    let next = match app.machine_switch {
                                        Some(i) if count > 0 => (i + 1) % count,
                                        _ => 0,
                                    };
                                    last_action = Some(match app.switch_machine(&snap, next) {
                                        Some(label) => format!(
                                            "machine {label} \u{2014} j/k panes \u{b7} Enter focus \u{b7} m next machine"
                                        ),
                                        None => "no machines".into(),
                                    });
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('f') if app.selected_machine.is_some() => {
                                    last_action = Some(match app.toggle_machine_focus(&snap) {
                                        Some(true) => format!(
                                            "focus {} — other machines folded (f/Esc unfolds)",
                                            app.selected_machine_key(&snap).unwrap_or_default()
                                        ),
                                        _ => "machine focus off — all machines unfolded".into(),
                                    });
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('y')
                                    if app.selected_machine.is_some() =>
                                {
                                    if let Some(key) =
                                        app.selected_machine_key(&snap)
                                    {
                                        last_action = execute_effects(
                                            &mut terminal,
                                            vec![ratatui_shell::HostEffect::CopyText(key.clone())],
                                            &mut notify_limiter,
                                        )
                                        .0
                                        .or(Some(format!("copied machine id {key} (OSC 52)")));
                                    }
                                }
                                KeyCode::Char('i')
                                    if app.selected_machine.is_some() =>
                                {
                                    // Short: status bar truncates;
                                    // full reason is in the JS
                                    // binding error (#71).
                                    let _ = hc::UNVERIFIED_RPC_REASON;
                                    last_action = Some(
                                        if app.selected_machine_node(&snap).is_some_and(|n| n.local)
                                        {
                                            "invite: local machine — nothing to invite".into()
                                        } else {
                                            "invite: network.invite.create unverified — not sent (#71)".into()
                                        },
                                    );
                                }
                                // refs #311/#349: plain h/l fold /
                                // unfold in Sidebar focus — the
                                // selected machine when one is
                                // selected, else the selected
                                // terminal's space (free keys
                                // there; prefix+h/l stays spatial
                                // focus, Pane typing untouched).
                                KeyCode::Char('h') if app.focus_pane == FocusPane::Sidebar => {
                                    if app.selected_machine.is_some() {
                                        if let Some((label, count, _, changed)) =
                                            app.set_selected_machine_fold(&snap, true)
                                        {
                                            last_action = Some(if changed {
                                                format!(
                                                    "machine {label} folded ({count} terminal{} hidden \u{2014} l unfolds)",
                                                    if count == 1 { "" } else { "s" }
                                                )
                                            } else {
                                                format!(
                                                    "machine {label} already folded (l unfolds)"
                                                )
                                            });
                                        }
                                    } else if let Some((id, count, _, changed)) =
                                        app.set_selected_space_fold(&snap, true)
                                    {
                                        last_action = Some(if changed {
                                            format!(
                                                "space {} folded ({count} terminal{} hidden \u{2014} l or click \u{25b8} unfolds)",
                                                id.label(),
                                                if count == 1 { "" } else { "s" }
                                            )
                                        } else {
                                            format!(
                                                "space {} already folded (l unfolds)",
                                                id.label()
                                            )
                                        });
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Char('l') if app.focus_pane == FocusPane::Sidebar => {
                                    if app.selected_machine.is_some() {
                                        if let Some((label, count, _, changed)) =
                                            app.set_selected_machine_fold(&snap, false)
                                        {
                                            last_action = Some(if changed {
                                                format!(
                                                    "machine {label} unfolded ({count} terminal{})",
                                                    if count == 1 { "" } else { "s" }
                                                )
                                            } else {
                                                format!(
                                                    "machine {label} already unfolded (h folds)"
                                                )
                                            });
                                        }
                                    } else if let Some((id, count, _, changed)) =
                                        app.set_selected_space_fold(&snap, false)
                                    {
                                        last_action = Some(if changed {
                                            format!(
                                                "space {} unfolded ({count} terminal{})",
                                                id.label(),
                                                if count == 1 { "" } else { "s" }
                                            )
                                        } else {
                                            format!(
                                                "space {} already unfolded (h folds)",
                                                id.label()
                                            )
                                        });
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Down | KeyCode::Char('j') => {
                                    if app.machine_switch.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.cycle_machine_pane(&snap, true);
                                        refresh_output(&mut snap, app.selected);
                                    } else if app.selected_machine.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.move_machine(&snap, true);
                                        last_action = app.machine_detail(&snap);
                                    } else {
                                        app.select_visible(&snap, true);
                                        refresh_output(&mut snap, app.selected);
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Up | KeyCode::Char('k') => {
                                    if app.machine_switch.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.cycle_machine_pane(&snap, false);
                                        refresh_output(&mut snap, app.selected);
                                    } else if app.selected_machine.is_some()
                                        && app.focus_pane == FocusPane::Sidebar
                                    {
                                        app.move_machine(&snap, false);
                                        last_action = app.machine_detail(&snap);
                                    } else {
                                        app.select_visible(&snap, false);
                                        refresh_output(&mut snap, app.selected);
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Enter
                                    if app.machine_switch.is_some()
                                        && app.focus_pane == FocusPane::Sidebar =>
                                {
                                    app.machine_switch = None;
                                    app.selected_machine = None;
                                    app.focus_pane = FocusPane::Pane;
                                    refresh_output(&mut snap, app.selected);
                                    last_action = Some(format!(
                                        "focus {}",
                                        snap.terminals.get(app.selected)
                                            .map(|t| t.label.clone()).unwrap_or_default()
                                    ));
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Enter
                                    if app.selected_machine.is_some()
                                        && app.focus_pane == FocusPane::Sidebar =>
                                {
                                    // #71/#349: new terminal on
                                    // the selected machine (live:
                                    // local = plain hc run, remote
                                    // = hc run --on; demo: honest
                                    // no-op message, nothing sent).
                                    match (snap.live, app.selected_machine_node(&snap)) {
                                        (true, Some(node)) => {
                                            let machine = node.label.clone();
                                            let on = if node.local {
                                                None
                                            } else {
                                                Some(node.id.as_str())
                                            };
                                            let before: Vec<String> = snap
                                                .terminals
                                                .iter()
                                                .map(|t| t.address.clone())
                                                .collect();
                                            let name = unique_terminal_name(&snap);
                                            match hc::spawn_terminal_on(
                                                args.cfg.hc_path.as_deref(),
                                                args.cfg.core.as_deref(),
                                                args.cfg.socket.as_deref(),
                                                args.cfg.session.as_deref(),
                                                &name,
                                                on,
                                            ) {
                                                Ok(()) => {
                                                    refresh_all!();
                                                    match snap.terminals.iter().position(|t| {
                                                        !before.contains(&t.address)
                                                    }) {
                                                        Some(idx) => {
                                                            app.selected = idx;
                                                            app.focus_pane = FocusPane::Pane;
                                                            refresh_output(&mut snap, app.selected);
                                                            last_action = Some(format!(
                                                                "new terminal on {machine}: {} (typing here)",
                                                                snap.terminals[idx].label
                                                            ));
                                                        }
                                                        None => {
                                                            last_action = Some(format!(
                                                                "new terminal {name} on {machine} spawned, not listed yet — press r"
                                                            ));
                                                        }
                                                    }
                                                }
                                                Err(e) => {
                                                    last_action = Some(format!(
                                                        "new terminal on {machine} failed: {e}"
                                                    ));
                                                }
                                            }
                                        }
                                        _ => {
                                            last_action = Some(
                                                "new terminal on machine: demo (no live hc) — nothing sent".into(),
                                            );
                                        }
                                    }
                                    watcher.set_data(herdr_data(&snap, &app, &args));
                                }
                                KeyCode::Enter => {
                                    // Explicit sidebar pick:
                                    // leave an unavailable pin
                                    // for this pane (refs #402).
                                    app.force_leave_pin_tab(&snap);
                                    if app.focus(snap.terminals.len()) {
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                }
                                // Keyboard resize fallback:
                                // [ ] sidebar, { } mod dock.
                                KeyCode::Char('[') | KeyCode::Char(']') => {
                                    let frame_w = last_frame
                                        .as_ref()
                                        .map(|b| b.area.width)
                                        .unwrap_or(100);
                                    let delta: i32 = if key.code == KeyCode::Char(']') { 2 } else { -2 };
                                    layout.sidebar_width =
                                        step_sidebar_width(layout.sidebar_width, delta, frame_w);
                                    persist_layout!(format!("sidebar {}", layout.sidebar_width));
                                }
                                KeyCode::Char('{') | KeyCode::Char('}') => {
                                    if layout.mod_shown()
                                        && layout.mod_dock != ModDock::Main
                                    {
                                        layout.mod_size = step_dock_size(
                                            layout.mod_size,
                                            key.code == KeyCode::Char('}'),
                                            layout.mod_dock,
                                        );
                                        persist_layout!(dock_label(&layout));
                                    } else {
                                        last_action = Some(format!(
                                            "no mod dock to resize — {} m opens a mod",
                                            prefix_label(&args.cfg.prefix)
                                        ));
                                    }
                                }
                                _ => {}
                            }
                        }
                        if quit {
                            break;
                        }
                    }
                    // Help overlay (#152): click closes it,
                    // wheel scrolls; nothing reaches the panes.
                    Event::Mouse(_) if app.locked => {}
                    // Mod picker (#175/#195): click a row opens/closes
                    // to it, click outside cancels, wheel
                    // moves the selection. Nothing reaches
                    // the panes underneath.
                    Event::Mouse(mouse) if app.picker.is_some() => {
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                let frame = last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                let mut choose: Option<config::ModInfo> = None;
                                let mut choose_none = false;
                                let mut cancel = false;
                                if let Some(picker) = &app.picker {
                                    let rows = picker.rows();
                                    let rect = picker_rect(frame, rows.len());
                                    let inside = mouse.column >= rect.x
                                        && mouse.column < rect.x + rect.width
                                        && mouse.row >= rect.y
                                        && mouse.row < rect.y + rect.height;
                                    if !inside {
                                        cancel = true;
                                    } else {
                                        // Inner rows start after
                                        // border + filter line.
                                        let row_idx = mouse.row
                                            .saturating_sub(rect.y + 2)
                                            as usize
                                            + picker.scroll;
                                        match rows.get(row_idx) {
                                            Some(PickerRow::NoneEntry) => {
                                                choose_none = true;
                                            }
                                            Some(PickerRow::Entry(fi)) => {
                                                choose = picker
                                                    .filtered()
                                                    .get(*fi)
                                                    .map(|&ei| picker.entries[ei].clone());
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                                if cancel {
                                    app.picker = None;
                                    last_action =
                                        Some("mod picker cancelled".into());
                                } else if choose_none {
                                    turn_off_all!();
                                } else if let Some(entry) = choose {
                                    picker_choose!(entry);
                                }
                            }
                            MouseEventKind::ScrollDown => {
                                if let Some(picker) = &mut app.picker {
                                    picker.move_sel(1);
                                    let frame_h = last_frame
                                        .as_ref()
                                        .map_or(30, |b| b.area.height);
                                    let visible = picker_visible_rows(
                                        frame_h,
                                        picker.rows().len(),
                                    );
                                    picker.ensure_visible(visible);
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(picker) = &mut app.picker {
                                    picker.move_sel(-1);
                                    let frame_h = last_frame
                                        .as_ref()
                                        .map_or(30, |b| b.area.height);
                                    let visible = picker_visible_rows(
                                        frame_h,
                                        picker.rows().len(),
                                    );
                                    picker.ensure_visible(visible);
                                }
                            }
                            _ => {}
                        }
                    }
                    Event::Mouse(mouse) if app.help.is_some() => {
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                app.help = None;
                                last_action = Some("help closed".into());
                            }
                            MouseEventKind::ScrollDown => {
                                app.help_scroll =
                                    app.help_scroll.saturating_add(3);
                            }
                            MouseEventKind::ScrollUp => {
                                app.help_scroll =
                                    app.help_scroll.saturating_sub(3);
                            }
                            _ => {}
                        }
                    }
                    // ≡ menu mouse (refs #301): click a row
                    // runs it, click outside closes, wheel /
                    // hover moves the selection. Modal like
                    // picker/help; nothing reaches panes.
                    Event::Mouse(mouse) if app.menu.is_some() => {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let items =
                            menu_items(&args.cfg, &app, &snap, &layout);
                        let rect = menu_rect(frame, items.len());
                        let row = (mouse.row >= rect.y + 1
                            && mouse.row < rect.y + rect.height - 1
                            && mouse.column >= rect.x
                            && mouse.column < rect.x + rect.width)
                            .then(|| (mouse.row - rect.y - 1) as usize)
                            .filter(|i| *i < items.len());
                        match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                match row {
                                    Some(i) => {
                                        let (label, hint, kind, enabled) =
                                            items[i].clone();
                                        app.menu = None;
                                        if enabled {
                                            chrome_execute!(kind);
                                        } else {
                                            last_action = Some(format!(
                                                "{label}: {hint}"
                                            ));
                                        }
                                    }
                                    None => {
                                        app.menu = None;
                                        last_action =
                                            Some("menu closed".into());
                                    }
                                }
                            }
                            MouseEventKind::Moved
                            | MouseEventKind::Drag(MouseButton::Left) => {
                                if let Some(i) = row {
                                    app.menu = Some(i);
                                }
                            }
                            MouseEventKind::ScrollDown => {
                                if let Some(sel) = &mut app.menu {
                                    *sel = (*sel + 1)
                                        .min(items.len().saturating_sub(1));
                                }
                            }
                            MouseEventKind::ScrollUp => {
                                if let Some(sel) = &mut app.menu {
                                    *sel = sel.saturating_sub(1);
                                }
                            }
                            _ => {}
                        }
                    }
                    // M1 chrome mouse (refs #301): symbols
                    // win over attach forwarding, separator
                    // resize, and selection — a pane-header
                    // split | / - / maximize / × click must
                    // never type into or drag the program.
                    // Shift stays the selection escape.
                    Event::Mouse(mouse)
                        if overlays.top_modal().is_none()
                            && !mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT)
                            && chrome_at(
                                last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(
                                        0, 0, 100, 30,
                                    )),
                                &args.cfg,
                                &app,
                                &snap,
                                &layout,
                                mouse.column,
                                mouse.row,
                            )
                            .is_some() =>
                    {
                        let frame = last_frame
                            .as_ref()
                            .map(|b| b.area)
                            .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                        let target = chrome_at(
                            frame,
                            &args.cfg,
                            &app,
                            &snap,
                            &layout,
                            mouse.column,
                            mouse.row,
                        )
                        .unwrap();
                        match mouse.kind {
                            MouseEventKind::Moved => {
                                app.hover_chrome = Some(target.kind);
                                app.pointer = Some((mouse.column, mouse.row));
                            }
                            MouseEventKind::Down(MouseButton::Left) => {
                                app.hover_chrome = Some(target.kind);
                                app.pointer = Some((mouse.column, mouse.row));
                                app.pressed_chrome = Some(target.kind);
                                selection = None;
                                // Pane symbols focus their
                                // pane on press, like any
                                // pane click (#59).
                                if let ChromeKind::SplitBeside(i)
                                | ChromeKind::SplitBelow(i)
                                | ChromeKind::ZoomPane(i)
                                | ChromeKind::StackPane(i)
                                | ChromeKind::ClosePane(i) = target.kind
                                {
                                    app.selected = i;
                                    app.sidebar_scroll = None;
                                    app.focus_pane = FocusPane::Pane;
                                    refresh_output(&mut snap, app.selected);
                                    watcher.set_data(herdr_data(
                                        &snap, &app, &args,
                                    ));
                                }
                            }
                            MouseEventKind::Drag(MouseButton::Left) => {
                                app.hover_chrome = Some(target.kind);
                                app.pointer = Some((mouse.column, mouse.row));
                            }
                            MouseEventKind::Up(MouseButton::Left) => {
                                let pressed = app.pressed_chrome.take();
                                app.hover_chrome = Some(target.kind);
                                app.pointer = Some((mouse.column, mouse.row));
                                if pressed == Some(target.kind) {
                                    if target.enabled {
                                        chrome_execute!(target.kind);
                                    } else {
                                        last_action = Some(format!(
                                            "{}: {}",
                                            target.label, target.hint
                                        ));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    // Attached pane mouse (#287): program
                    // mouse reporting / scrollback wheel win
                    // inside the pane; sidebar/mod/tab clicks
                    // and Shift+drag stay local (focus route).
                    Event::Mouse(mouse)
                        if overlays.top_modal().is_none()
                            && attach_mouse_forward(
                                &mut attach_state,
                                last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30)),
                                &args.cfg,
                                &layout,
                                &app,
                                &snap,
                                &mouse,
                            ) =>
                    {
                        selection = None;
                    }
                    Event::Mouse(mouse) => match mouse.kind {
                        // Press only records the anchor; the
                        // click-vs-drag decision is made on
                        // release, so a drag starting on a
                        // button never triggers it.
                        MouseEventKind::Down(MouseButton::Left)
                            if overlays.mouse_down(mouse.column, mouse.row)
                                != overlay::OverlayMouse::Pass =>
                        {
                            // #192: press inside an overlay (or
                            // dismissing a dialog/popup beside
                            // it) never reaches the panes.
                            selection = None;
                            persist_kept!();
                        }
                        MouseEventKind::Down(MouseButton::Left) => {
                            // Pressing anywhere but a mod
                            // input field blurs it (#413):
                            // explicit focus, typing follows
                            // the click.
                            if let Some(id) = watcher.node.focused_input_id() {
                                let on_field = ratatui_shell::action_at(
                                    &hitboxes, mouse.column, mouse.row,
                                )
                                .is_some_and(|a| {
                                    a.starts_with(
                                        ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                    )
                                });
                                if !on_field {
                                    watcher.input(&id, "blur", "");
                                }
                            }
                            // Separator grab wins over click /
                            // text-select: drag-resize instead.
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                            let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_lines(&snap, &app, &args.cfg).len() as u16);
                            layout.normalize(frame.width);
                            // Shift at press means cross-pane
                            // select (#350), never resize grab.
                            let shift_press = mouse
                                .modifiers
                                .contains(KeyModifiers::SHIFT);
                            // A mod hitbox (button/input) wins
                            // over the separator grab: content
                            // flush to the dock border stays
                            // clickable, resize keeps the
                            // border line itself.
                            match if shift_press
                                || ratatui_shell::action_at(
                                    &hitboxes, mouse.column, mouse.row,
                                )
                                .is_some()
                            {
                                None
                            } else {
                                resize_hit(&geo, &args.cfg, mouse.column, mouse.row)
                            } {
                                Some(kind) => {
                                    resize_drag = Some(start_resize_drag(&geo, kind, mouse.column, mouse.row));
                                    selection = None;
                                }
                                None => {
                                    // Focus on press, not only on
                                    // same-cell release (#59): a
                                    // click that drifts or becomes
                                    // a selection still switches
                                    // focus to the clicked pane.
                                    // Clicking a mod's pty_pane
                                    // focuses the host terminal
                                    // pane (#68): it looks like
                                    // the terminal, so typing
                                    // must go to the terminal.
                                    if needs_you_strip_at(&geo, &snap, mouse.column, mouse.row) {
                                        // Click strip (#398):
                                        // jump next blocked,
                                        // mouse parity Alt+Down.
                                        if let Some(idx) = blocked_jump(&snap, app.selected, 1) {
                                            app.selected = idx;
                                            app.force_leave_pin_tab(&snap);
                                            app.sidebar_scroll = None;
                                            app.focus_pane = FocusPane::Pane;
                                            refresh_output(&mut snap, app.selected);
                                            last_action = Some(format!(
                                                "needs you: {}",
                                                snap.terminals[idx].label
                                            ));
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        }
                                    } else if args.cfg.show_status_bar
                                        && mouse.row == geo.status_bar.y
                                    {
                                        // Status-bar click cycles
                                        // focus (#287): always a
                                        // visible route out of a
                                        // full-screen program,
                                        // even when an outer
                                        // multiplexer eats the
                                        // prefix chord.
                                        app.cycle_focus_sidebar(
                                            true,
                                            snap.terminals.len(),
                                            args.cfg.sidebar_visible,
                                            layout.mod_shown(),
                                        );
                                        last_action = Some(format!(
                                            "focus {} (click status bar cycles)",
                                            app.focus_pane.label()
                                        ));
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if args.cfg.show_tab_bar
                                        && mouse.row == geo.tab_bar.y
                                        && tab_at_snap(
                                            frame.width,
                                            &app,
                                            tab_bar_right_len(&snap, &args.cfg),
                                            mouse.column,
                                            Some(&snap),
                                        )
                                        .is_some_and(|i| app.switch_tab(i, &snap))
                                    {
                                        // Click a tab (#97): switch,
                                        // keeping each tab's own
                                        // terminal/input/split.
                                        refresh_output(&mut snap, app.selected);
                                        refresh_split_output(&mut snap, &app);
                                        last_action = Some(app.tab_label());
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if ratatui_shell::action_at(&hitboxes, mouse.column, mouse.row)
                                        == Some(ratatui_shell::PTY_PANE_ACTION)
                                        && !snap.terminals.is_empty()
                                    {
                                        app.focus_pane = FocusPane::Pane;
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if let Some(i) = split_click_index(
                                        &geo, &args.cfg, &app, &snap,
                                        mouse.column, mouse.row,
                                    ) {
                                        // Click a split sub-pane
                                        // (or a stack title row,
                                        // refs #351): select +
                                        // focus that terminal.
                                        let was_stack = stack_active(&app, &snap);
                                        app.selected = i;
                                        app.sidebar_scroll = None;
                                        app.focus_pane = FocusPane::Pane;
                                        if was_stack {
                                            if let Some(indices) =
                                                stack_indices(&app, &snap)
                                            {
                                                if let Some(pos) = indices
                                                    .iter()
                                                    .position(|x| *x == i)
                                                {
                                                    last_action = Some(format!(
                                                        "stack {}/{} \u{2014} {} (typing here)",
                                                        pos + 1,
                                                        indices.len(),
                                                        snap.terminals[i].address
                                                    ));
                                                }
                                            }
                                        }
                                        refresh_output(&mut snap, app.selected);
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if let Some((pane, hit)) = pane_at(
                                        &geo,
                                        &args.cfg,
                                        mouse.column,
                                        mouse.row,
                                        &windowed_sidebar_rows(&snap, &app, sidebar_inner_height(&geo, &args.cfg)),
                                    ) {
                                        app.focus_pane = pane;
                                        if let Some(hit) = hit {
                                            let picked = matches!(
                                                hit,
                                                SidebarHit::Terminal(_)
                                                    | SidebarHit::Space(_)
                                            );
                                            let (msg, refresh) = sidebar_click(
                                                &mut app, &snap, &args.cfg, hit,
                                            );
                                            if picked {
                                                app.force_leave_pin_tab(&snap);
                                            }
                                            if refresh {
                                                refresh_output(&mut snap, app.selected);
                                            }
                                            if msg.is_some() {
                                                last_action = msg;
                                            }
                                        }
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                    // Bounds from the drawn geometry:
                                    // zoomed, the visible pane fills
                                    // the frame, so unzoomed rects
                                    // would clamp to a pane that is
                                    // not on screen (#304).
                                    let sel_geo = match app.zoom {
                                        Some(z) => zoomed_geometry_strips(
                                            frame, &args.cfg, &layout, z,
                                            strip_lines(&snap, &app, &args.cfg).len() as u16,
                                        ),
                                        None => geo,
                                    };
                                    let (bounds, cross_pane) =
                                        selection_bounds(
                                            &sel_geo, &args.cfg, &app, &snap,
                                            mouse.column, mouse.row,
                                            shift_press,
                                        );
                                    selection_interiors = cross_pane.then(|| {
                                        cross_pane_interiors(
                                            &sel_geo, &args.cfg, &app, &snap,
                                        )
                                    });
                                    selection = Some(Selection {
                                        anchor: (mouse.column, mouse.row),
                                        head: (mouse.column, mouse.row),
                                        bounds: Some(bounds),
                                        terminal: sel_geo.output.is_some_and(|o| {
                                            mouse.column >= o.x
                                                && mouse.column < o.x + o.width
                                                && mouse.row >= o.y
                                                && mouse.row < o.y + o.height
                                        }),
                                        cross_pane,
                                    });
                                }
                            }
                        }
                        MouseEventKind::Drag(MouseButton::Left)
                            if overlays.mouse_drag(mouse.column, mouse.row)
                                != overlay::OverlayMouse::Pass =>
                        {
                            // #192: dragging a window title bar.
                            selection = None;
                        }
                        MouseEventKind::Drag(MouseButton::Left) => {
                            if let Some(drag) = resize_drag {
                                let frame = last_frame
                                    .as_ref()
                                    .map(|b| b.area)
                                    .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_lines(&snap, &app, &args.cfg).len() as u16);
                                apply_resize_drag(
                                    &mut layout, drag, &geo, frame,
                                    mouse.column, mouse.row,
                                );
                                last_action = Some(match drag.kind {
                                    ResizeKind::Sidebar => {
                                        format!("sidebar {} — release to save", layout.sidebar_width)
                                    }
                                    ResizeKind::Split => {
                                        format!("{} — release to save", dock_label(&layout))
                                    }
                                });
                            } else if let Some(sel) = &mut selection {
                                sel.head = (mouse.column, mouse.row);
                            }
                        }
                        MouseEventKind::Up(MouseButton::Left)
                            if !matches!(
                                overlays.mouse_up(mouse.column, mouse.row),
                                overlay::OverlayMouse::Pass
                            ) =>
                        {
                            // #192: overlay release — persist
                            // drags/closes, dispatch button
                            // clicks into that overlay's mod.
                            selection = None;
                            persist_kept!();
                            if let Some((id, action)) =
                                overlays.take_pending_click()
                            {
                                // Field-focus clicks are not
                                // status feedback: the internal
                                // action id must never show,
                                // and it would hide the hint.
                                if action.starts_with(
                                    ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                ) {
                                    last_action = None;
                                } else {
                                    last_action = Some(action.clone());
                                }
                                match action.as_str() {
                                    "quit" => break,
                                    // Close button: quit the
                                    // MOD, not the program.
                                    "close" => {
                                        if let Some((name, _, keep)) =
                                            overlays.close(&id)
                                        {
                                            if keep {
                                                persist_kept!();
                                            }
                                            last_action = Some(format!(
                                                "mod off: {name} (closed) \u{2014} {} m picker",
                                                prefix_label(
                                                    &args.cfg.prefix
                                                )
                                            ));
                                        }
                                    }
                                    "refresh" => refresh_all!(),
                                    "report_issue" => {
                                        last_action = execute_effects(
&mut terminal,
report_issue_effects(&args, &snap),
&mut notify_limiter,
)
.0;
                                    }
                                    _ => {
                                        if let Some(w) =
                                            overlays.watcher_mut(&id)
                                        {
                                            // Field click focuses
                                            // it (#413), not a
                                            // JS click handler.
                                            match action.strip_prefix(
                                                ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                            ) {
                                                Some(fid) => {
                                                    w.input(fid, "focus", "");
                                                }
                                                None => { w.click(&action); }
                                            }
                                        }
                                        let effects: Vec<(
                                            Option<String>,
                                            ratatui_shell::HostEffect,
                                        )> = overlays
                                            .watcher_mut(&id)
                                            .map(|w| w.take_effects())
                                            .unwrap_or_default()
                                            .into_iter()
                                            .map(|e| (Some(id.clone()), e))
                                            .collect();
                                        let (msg, quit) = handle_effects!(effects);
                                        if quit {
                                            break;
                                        }
                                        if let Some(msg) = msg {
                                            last_action = Some(msg);
                                        }
                                    }
                                }
                            }
                        }
                        MouseEventKind::Up(MouseButton::Left) => {
                            if let Some(drag) = resize_drag.take() {
                                // Release ends the resize and
                                // persists it; never a click,
                                // never a text selection.
                                persist_layout!(match drag.kind {
                                    ResizeKind::Sidebar => {
                                        format!("sidebar {}", layout.sidebar_width)
                                    }
                                    ResizeKind::Split => {
                                        dock_label(&layout)
                                    }
                                });
                            } else if let Some(mut sel) = selection {
                                sel.head = (mouse.column, mouse.row);
                                if sel.is_drag() {
                                    // Keep the highlight; copy now.
                                    selection = Some(sel);
                                    last_action = Some(copy_selection(
                                        &mut terminal,
                                        last_frame.as_ref(),
                                        last_wrap.as_ref(),
                                        selection_interiors.as_deref(),
                                        &sel,
                                    ));
                                } else {
                                    // Same cell: a click. Focus
                                    // the clicked pane first
                                    // (sidebar click also selects
                                    // that terminal), then dispatch
                                    // buttons exactly as before.
                                    selection = None;
                                    let frame = last_frame
                                        .as_ref()
                                        .map(|b| b.area)
                                        .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                                    let geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_lines(&snap, &app, &args.cfg).len() as u16);
                                    if geo.main.width > 0
                                        && sel.anchor.1 == geo.main.y
                                        && sel.anchor.0 > geo.main.x
                                        && (sel.anchor.0 as usize)
                                            < geo.main.x as usize
                                                + 2
                                                + display_width(&format!(
                                                    "mod: {}",
                                                    mod_short_name(&watcher.path)
                                                ))
                                    {
                                        // Click the mod pane
                                        // title (#175): open the
                                        // mod picker.
                                        open_picker!();
                                    } else if ratatui_shell::action_at(&hitboxes, sel.anchor.0, sel.anchor.1)
                                        == Some(ratatui_shell::PTY_PANE_ACTION)
                                        && !snap.terminals.is_empty()
                                    {
                                        app.focus_pane = FocusPane::Pane;
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    } else if let Some(i) = split_click_index(
                                        &geo, &args.cfg, &app, &snap,
                                        sel.anchor.0, sel.anchor.1,
                                    ) {
                                        // Stack (refs #351): the
                                        // Down press already
                                        // expanded this title and
                                        // the title window may
                                        // have shifted; re-hit-
                                        // testing on Up could
                                        // select a different pane.
                                        if !stack_active(&app, &snap) {
                                            app.selected = i;
                                            app.sidebar_scroll = None;
                                            app.focus_pane = FocusPane::Pane;
                                            refresh_output(&mut snap, app.selected);
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        }
                                    } else if let Some((pane, _hit)) = pane_at(
                                        &geo,
                                        &args.cfg,
                                        sel.anchor.0,
                                        sel.anchor.1,
                                        &windowed_sidebar_rows(&snap, &app, sidebar_inner_height(&geo, &args.cfg)),
                                    )
                                    .filter(|_| {
                                        // Sidebar hits already ran
                                        // on Down at this cell
                                        // (#59); re-hit-testing on
                                        // Up would toggle a fold
                                        // back (refs #311) or, after
                                        // the window shifted, select
                                        // whatever row moved under
                                        // the cursor.
                                        !(args.cfg.sidebar_visible
                                            && sel.anchor.0 >= geo.sidebar.x
                                            && sel.anchor.0
                                                < geo.sidebar.x + geo.sidebar.width
                                            && sel.anchor.1 >= geo.sidebar.y
                                            && sel.anchor.1
                                                < geo.sidebar.y + geo.sidebar.height)
                                    }) {
                                        app.focus_pane = pane;
                                        watcher.set_data(herdr_data(&snap, &app, &args));
                                    }
                                    if let Some(action) =
                                        ratatui_shell::action_at(
                                            &hitboxes,
                                            sel.anchor.0,
                                            sel.anchor.1,
                                        )
                                        .map(str::to_string)
                                    {
                                        if action == ratatui_shell::PTY_PANE_ACTION {
                                            // Focus handled above.
                                        } else if let Some(id) = action
                                            .strip_prefix(
                                                ratatui_shell::INPUT_FOCUS_ACTION_PREFIX,
                                            )
                                            .map(str::to_string)
                                        {
                                            // Click a mod field
                                            // (#413): focus it, mod
                                            // owns typing until
                                            // Esc / click elsewhere.
                                            app.focus_pane = FocusPane::Mod;
                                            last_action = None;
                                            watcher.input(&id, "focus", "");
                                            watcher.set_data(herdr_data(&snap, &app, &args));
                                        } else {
                                        last_action = Some(action.clone());
                                        match action.as_str() {
                                            "quit" => break,
                                            // Close button: quit
                                            // the MOD, not the
                                            // program.
                                            "close" => {
                                                close_mod!("closed");
                                            }
                                            "refresh" => refresh_all!(),
                                            // Host-owned like
                                            // refresh/quit, so
                                            // the default mod's
                                            // [ Report issue ]
                                            // button works with
                                            // no mod handler.
                                            "report_issue" => {
                                                last_action = execute_effects(
&mut terminal,
report_issue_effects(&args, &snap),
&mut notify_limiter,
)
.0;
                                            }
                                            // Compat .on_click(fn)
                                            // handlers registered by
                                            // the mod itself.
                                            _ => {
                                                watcher.click(&action);
                                                let (msg, quit) = handle_effects!(
                                                    watcher
                                                        .take_effects()
                                                        .into_iter()
                                                        .map(|e| (None::<String>, e))
                                                        .collect::<Vec<_>>()
                                                );
                                                if quit {
                                                    break;
                                                }
                                                if let Some(msg) = msg {
                                                    last_action = Some(msg);
                                                }
                                            }
                                        }
                                        }
                                    }
                                }
                            }
                        }
                        // Pointer left the chrome symbols
                        // (refs #301): hover hint clears.
                        // (Moved over a mouse-reporting
                        // program was forwarded above.)
                        MouseEventKind::Moved => {
                            app.hover_chrome = None;
                            app.pointer = Some((mouse.column, mouse.row));
                            overlays.mouse_move(mouse.column, mouse.row);
                        }
                        // Wheel over the sidebar scrolls its
                        // rows (refs #311/#104): 3 lines per
                        // notch, selection/focus untouched.
                        // Pane wheel never reaches here
                        // (attach forwarding/scrollback guard
                        // above); picker/help wheel have
                        // their own guards; a modal overlay
                        // blocks it like paste.
                        MouseEventKind::ScrollDown
                        | MouseEventKind::ScrollUp
                            if overlays.top_modal().is_none() =>
                        {
                            let frame = last_frame
                                .as_ref()
                                .map(|b| b.area)
                                .unwrap_or(ratatui::layout::Rect::new(0, 0, 100, 30));
                            // Zoomed Sidebar fills the frame;
                            // zoomed Pane/Mod hides the
                            // sidebar, so no scroll there.
                            let geo = match app.zoom {
                                Some(FocusPane::Sidebar) => zoomed_geometry_strips(
                                    frame,
                                    &args.cfg,
                                    &layout,
                                    FocusPane::Sidebar,
                                    strip_lines(&snap, &app, &args.cfg).len() as u16,
                                ),
                                // Zoomed Pane/Mod: sidebar not
                                // on screen, wheel is the
                                // pane's (handled above).
                                Some(_) => {
                                    let mut geo = pane_geometry_strips(frame, &args.cfg, &layout, strip_lines(&snap, &app, &args.cfg).len() as u16);
                                    geo.sidebar.width = 0;
                                    geo
                                }
                                None => pane_geometry(frame, &args.cfg, &layout),
                            };
                            let delta = if mouse.kind
                                == MouseEventKind::ScrollDown
                            {
                                3
                            } else {
                                -3
                            };
                            if sidebar_wheel(
                                &mut app,
                                &snap,
                                &geo,
                                &args.cfg,
                                mouse.column,
                                mouse.row,
                                delta,
                            ) {
                                selection = None;
                            }
                        }
                        _ => {}
                    },
                    // Paste never lands under the help overlay.
                    Event::Paste(_) if app.help.is_some() || app.picker.is_some() || app.menu.is_some() || app.locked || (overlays.top_modal().is_some() && overlays.top_input().is_none()) => {}
                    Event::Paste(text) => {
                        // Bracketed paste (#84): text, never
                        // keys — no submit/focus/selection
                        // side effects. Refused outside the
                        // pane so it cannot land wrong.
                        selection = None;
                        app.prefix_pending = false;
                                    app.prefix_since = None;
                        if let Some((oid, fid, _kind)) = overlays.top_input() {
                            // Paste into the focused overlay
                            // field (#413), same folding.
                            if let Some(w) = overlays.watcher_mut(&oid) {
                                w.input(&fid, "paste", &text);
                            }
                            let effects: Vec<(
                                Option<String>,
                                ratatui_shell::HostEffect,
                            )> = overlays
                                .watcher_mut(&oid)
                                .map(|w| w.take_effects())
                                .unwrap_or_default()
                                .into_iter()
                                .map(|e| (Some(oid.clone()), e))
                                .collect();
                            let (msg, quit_effect) =
                                handle_effects!(effects);
                            if quit_effect {
                                break;
                            }
                            last_action = msg;
                        } else if layout.mod_shown()
                            && app.focus_pane == FocusPane::Mod
                            && watcher.node.focused_input_id().is_some()
                        {
                            // Bracketed paste into the focused
                            // mod field (#413): newlines fold
                            // to spaces in JS, never submit.
                            let id = watcher.node.focused_input_id().unwrap();
                            watcher.input(&id, "paste", &text);
                            let (msg, quit_effect) = handle_effects!(
                                watcher
                                    .take_effects()
                                    .into_iter()
                                    .map(|e| (None::<String>, e))
                                    .collect::<Vec<_>>()
                            );
                            if quit_effect {
                                break;
                            }
                            // No "pasted N chars" feedback:
                            // the field itself shows it, and
                            // feedback would truncate the
                            // Esc/Enter hint mid-phrase.
                            last_action = msg;
                        } else if app.focused() && attach_state.is_some() {
                            // Attached: paste is program input,
                            // bracketed when it asked (#287).
                            let n = text.chars().count();
                            if let Some((handle, grid)) = &mut attach_state {
                                grid.reset_scroll();
                                handle.send(attach::paste_to_bytes(
                                    &text,
                                    grid.bracketed_paste(),
                                ));
                            }
                            last_action = Some(format!("pasted {n} chars"));
                        } else if app.focused() {
                            let (n, truncated) = app.paste(&text);
                            last_action = Some(if truncated {
                                format!("pasted {n} chars (truncated)")
                            } else {
                                format!("pasted {n} chars")
                            });
                        } else {
                            last_action = Some(
                                "paste ignored (focus the terminal pane first)".into(),
                            );
                        }
                    }
                    Event::Resize(_, _) => {
                        // Coordinates no longer match the frame.
                        selection = None;
                        resize_drag = None;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    })();

    if let Some((_, stop)) = &feed {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // Restore via the guard (#84) — same path as panic /
    // partial setup, idempotent.
    drop(terminal);
    guard.restore_now();
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn program_recovery_keys_and_sidebar_name_first() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let name = |c, m| hc_key_name(&KeyEvent::new(c, m));
        assert_eq!(name(KeyCode::Enter, KeyModifiers::NONE).as_deref(), Some("enter"));
        assert_eq!(name(KeyCode::Esc, KeyModifiers::NONE).as_deref(), Some("esc"));
        assert_eq!(name(KeyCode::BackTab, KeyModifiers::SHIFT).as_deref(), Some("shift+tab"));
        assert_eq!(name(KeyCode::Up, KeyModifiers::NONE).as_deref(), Some("up"));
        assert_eq!(
            name(KeyCode::Char('c'), KeyModifiers::CONTROL).as_deref(),
            Some("ctrl+c")
        );
        assert_eq!(name(KeyCode::Char('x'), KeyModifiers::NONE).as_deref(), Some("x"));
        // Sidebar: address prefix stripped, detail/@machine
        // dropped before the name truncates, hash shortened.
        let mut t = entry("t3 worker-long-name", "t3");
        t.detail = "some-detail".into();
        t.machine = Some("box".into());
        assert_eq!(terminal_row_text(&t, 16), "worker-long-name");
        assert_eq!(terminal_row_text(&t, 30), "worker-long-name some-detail");
        assert_eq!(terminal_row_text(&t, 40), "worker-long-name some-detail");
        let h = entry("t9 0123456789abcdef0123", "t9");
        assert_eq!(terminal_row_text(&h, 16), "01234567…");
    }
    #[test]
    fn refresh_redraw_chords_and_stale_marker() {
        for (spec, want) in [("prefix+r", config::Action::Refresh),
                             ("prefix+ctrl+r", config::Action::Redraw),
                             ("prefix+shift+r", config::Action::ReloadConfig)] {
            assert_eq!(config::builtin_prefix_action(
                &config::parse_chord(spec).unwrap(), true, &Default::default()),
                Some(want), "{spec}");
        }
        let cfg = config::Config::default();
        let mut snap = hc::demo_snapshot("test");
        snap.live = true; snap.stale = true;
        assert!(tab_bar_right(&snap, &cfg).contains("stale"));
        snap.stale = false;
        assert!(!tab_bar_right(&snap, &cfg).contains("stale"));
    }
    #[test]
    fn zoom_geometry_fills_frame_and_restores() {
        let cfg = config::Config::default();
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::Right,
            mod_size: 30, mod_name: Some("clock".into()) };
        for w in [60u16, 80, 100] {
            let area = ratatui::layout::Rect::new(0, 0, w, 24);
            let pane = zoomed_geometry(area, &cfg, &layout, FocusPane::Pane);
            assert_eq!(pane.output.unwrap().width, w);
            assert_eq!(pane.tab_bar.height, 0);
            assert_eq!(pane.status_bar.height, 1);
            let side = zoomed_geometry(area, &cfg, &layout, FocusPane::Sidebar);
            assert_eq!(side.sidebar.width, w);
            let md = zoomed_geometry(area, &cfg, &layout, FocusPane::Mod);
            assert_eq!(md.main.width, w);
            // Restore = normal geometry, layout untouched.
            assert_eq!(layout.mod_dock, ModDock::Right);
            assert!(pane_geometry(area, &cfg, &layout).sidebar.width < w);
        }
        assert_eq!(config::builtin_prefix_action(
            &config::parse_chord("prefix+z").unwrap(), true, &Default::default()),
            Some(config::Action::ZoomToggle));
    }

    #[test]
    fn chrome_targets_m1_clickable() {
        // #301: every visible symbol target exists, pane
        // header order is | - maximize x flush right, split
        // carries the clicked pane, compact/off/ascii hold.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        // Folded main (sidebar focus): no close x.
        let folded = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 30), &cfg,
            &App::default(), &snap, &LayoutState::from_cfg(&cfg));
        assert!(!folded.iter().any(|t| t.kind == ChromeKind::CloseTab(0)));
        let mut app = App::default();
        app.focus_pane = FocusPane::Pane;
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let kind = |k: ChromeKind| targets.iter().find(|t| t.kind == k);
        for k in [
            ChromeKind::NewTab,
            ChromeKind::CloseTab(0),
            ChromeKind::SplitBeside(0),
            ChromeKind::SplitBelow(0),
            ChromeKind::ZoomPane(0),
            ChromeKind::ClosePane(0),
            ChromeKind::Menu,
            ChromeKind::Help,
            ChromeKind::Refresh,
            ChromeKind::ModPicker,
            ChromeKind::ToggleSidebar,
            ChromeKind::Cm,
        ] {
            assert!(kind(k).is_some(), "missing {k:?}");
        }
        // Quit + report issue are menu-only (#398).
        assert!(kind(ChromeKind::Quit).is_none());
        assert!(kind(ChromeKind::ReportIssue).is_none());
        let (sb, sbl, zm, cp) = (
            kind(ChromeKind::SplitBeside(0)).unwrap(),
            kind(ChromeKind::SplitBelow(0)).unwrap(),
            kind(ChromeKind::ZoomPane(0)).unwrap(),
            kind(ChromeKind::ClosePane(0)).unwrap(),
        );
        assert_eq!(
            (sb.glyph.as_str(), sbl.glyph.as_str(),
             zm.glyph.as_str(), cp.glyph.as_str()),
            ("|", "-", "\u{2197}", "\u{00d7}")
        );
        assert!(sb.x < sbl.x && sbl.x < zm.x && zm.x < cp.x, "order | - max x");
        assert_eq!(cp.x, 99, "close flush to right edge (#314)");
        assert!(sb.enabled && sbl.enabled, "split enabled: {}", sb.hint);
        assert!(sb.hint.contains("^B"), "shortcut hint: {}", sb.hint);
        // Last tab: close tab/pane dim with honest hint.
        assert!(!kind(ChromeKind::CloseTab(0)).unwrap().enabled);
        assert!(!cp.enabled && cp.hint.contains("last"), "{}", cp.hint);
        // Hit test round-trips.
        assert_eq!(
            chrome_at(frame, &cfg, &app, &snap, &layout, sb.x, sb.y).unwrap().kind,
            ChromeKind::SplitBeside(0)
        );
        // Two panes: split still enabled on BOTH panes,
        // each target addressed to its own pane.
        let app2 = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t2", SplitDir::Vertical, "t3")),
            ..Default::default()
        };
        let t2 = chrome_targets(frame, &cfg, &app2, &snap, &layout);
        for i in [1usize, 2] {
            for k in [ChromeKind::SplitBeside(i), ChromeKind::SplitBelow(i)] {
                let t = t2.iter().find(|t| t.kind == k)
                    .unwrap_or_else(|| panic!("missing {k:?}"));
                assert!(t.enabled, "{k:?} dimmed at 2 panes: {}", t.hint);
            }
            assert!(t2.iter().any(|t| t.kind == ChromeKind::ClosePane(i) && t.enabled));
        }
        // 60 cols: compact automatic — refresh/maximize in
        // menu only, splits + menu/help stay.
        let f60 = ratatui::layout::Rect::new(0, 0, 60, 24);
        let t60 = chrome_targets(f60, &cfg, &app, &snap, &layout);
        assert!(!t60.iter().any(|t| t.kind == ChromeKind::Refresh));
        assert!(!t60.iter().any(|t| matches!(t.kind, ChromeKind::ZoomPane(_))));
        assert!(t60.iter().any(|t| matches!(t.kind, ChromeKind::SplitBeside(_))));
        assert!(t60.iter().any(|t| t.kind == ChromeKind::Menu));
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(items.iter().any(|(_, _, k, e)| *k == ChromeKind::Refresh && *e));
        assert!(items.iter().any(|(_, _, k, _)| matches!(k, ChromeKind::ZoomPane(_))));
        assert!(items.iter().any(|(_, _, k, e)| *k == ChromeKind::Quit && *e),
            "quit in menu");
        assert!(items.iter().any(|(_, _, k, _)| matches!(k, ChromeKind::SplitBeside(_))));
        assert!(items.iter().any(|(_, _, k, _)| matches!(k, ChromeKind::SplitBelow(_))));
        // click_bar off: no targets at all.
        let off = config::Config { click_bar: config::ClickBar::Off, ..cfg.clone() };
        assert!(chrome_targets(frame, &off, &app, &snap, &layout).is_empty());
        // Compact config at 100: same drops as 60 cols.
        let compact = config::Config { click_bar: config::ClickBar::Compact, ..cfg.clone() };
        let tc = chrome_targets(frame, &compact, &app, &snap, &layout);
        assert!(!tc.iter().any(|t| t.kind == ChromeKind::Refresh));
        assert!(tc.iter().any(|t| t.kind == ChromeKind::Menu));
        // ASCII escape hatch covers every glyph.
        let ascii = config::Config { icons: config::IconSet::Ascii, ..cfg.clone() };
        let ta = chrome_targets(frame, &ascii, &app, &snap, &layout);
        let glyph = |k: ChromeKind| {
            ta.iter().find(|t| t.kind == k).unwrap().glyph.clone()
        };
        assert_eq!(glyph(ChromeKind::ClosePane(0)), "x");
        assert_eq!(glyph(ChromeKind::ZoomPane(0)), "^");
        assert_eq!(glyph(ChromeKind::Menu), "=");
        assert_eq!(glyph(ChromeKind::ModPicker), "M");
        assert_eq!(glyph(ChromeKind::ToggleSidebar), "<");
        assert!(ta.iter().all(|t| t.glyph.is_ascii()), "ascii glyphs");
        // Mod docked: picker + close mod on its header.
        let docked = LayoutState {
            sidebar_width: 22,
            mod_dock: ModDock::Right,
            mod_size: 40,
            mod_name: Some("test".into()),
        };
        let tm = chrome_targets(frame, &cfg, &app, &snap, &docked);
        assert!(tm.iter().any(|t| t.kind == ChromeKind::CloseMod && t.enabled));
        assert!(tm.iter().filter(|t| t.kind == ChromeKind::ModPicker).count() >= 2,
            "mod header + status picker");
    }
    #[test]
    fn mod_badge_sanitize_display_kind() {
        // #355 validation: control/newline stripped, cap 4
        // cells width-aware, empty = clear, never crash.
        assert_eq!(sanitize_badge("!").as_deref(), Some("!"));
        assert_eq!(sanitize_badge(" 3 ").as_deref(), Some("3"));
        assert_eq!(sanitize_badge("").as_deref(), None);
        assert_eq!(sanitize_badge("   ").as_deref(), None);
        assert_eq!(sanitize_badge("\n\r\t\u{7}").as_deref(), None);
        assert_eq!(sanitize_badge("a\nb").as_deref(), Some("ab"));
        assert_eq!(sanitize_badge("abcdef").as_deref(), Some("abcd"));
        // CJK double-width: two chars fill the 4-cell cap.
        assert_eq!(sanitize_badge("你好世界").as_deref(), Some("你好"));
        assert_eq!(sanitize_badge("a你b").as_deref(), Some("a你b"));
        // A wide char that would overflow is dropped, not
        // split: "abc" + wide = 5 cells, wide dropped.
        assert_eq!(sanitize_badge("abc你").as_deref(), Some("abc"));
        // Ascii mapping: known glyphs map, arbitrary passes.
        use config::IconSet::{Ascii, Unicode};
        assert_eq!(badge_display("●", Ascii), "*");
        assert_eq!(badge_display("○", Ascii), "o");
        assert_eq!(badge_display("✓", Ascii), "+");
        assert_eq!(badge_display("×", Ascii), "x");
        assert_eq!(badge_display("⇅", Ascii), "v");
        assert_eq!(badge_display("●3", Ascii), "*3");
        assert_eq!(badge_display("你好", Ascii), "你好");
        assert_eq!(badge_display("●", Unicode), "●");
        // Semantic kinds; counts/letters get pill styling.
        assert_eq!(badge_kind("!"), Some(StatusKind::Blocked));
        assert_eq!(badge_kind("×"), Some(StatusKind::Error));
        assert_eq!(badge_kind("●"), Some(StatusKind::Live));
        assert_eq!(badge_kind("✓"), Some(StatusKind::Done));
        assert_eq!(badge_kind("○"), Some(StatusKind::Idle));
        assert_eq!(badge_kind("3"), None);
        assert_eq!(badge_kind("●3"), None);
        let cfg = config::Config::default();
        assert_eq!(badge_style("!", &cfg).fg,
                   status_style(StatusKind::Blocked, &cfg).fg);
        assert_eq!(badge_style("3", &cfg).bg,
                   Some(color(&cfg.palette.accent)));
    }

    #[test]
    fn mod_badge_slot_targets_and_owner() {
        // #355: slot left of the cluster at 60/80/100,
        // compact keeps it, off = visible but no target,
        // hover names mod + badge + hotkey, menu row is
        // the keyboard route, owner lifecycle clears.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let badge = ModBadge {
            text: "!".into(),
            owner: BadgeOwner::Dock,
            mod_name: "example-badge".into(),
            hotkey: Some("Ctrl+B .".into()),
        };
        let app = App { badge: Some(badge.clone()), ..Default::default() };
        for width in [60u16, 80, 100] {
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
            let t = targets.iter()
                .find(|t| t.kind == ChromeKind::ModBadge)
                .unwrap_or_else(|| panic!("{width}: badge target"));
            let cm = targets.iter()
                .find(|t| t.kind == ChromeKind::Cm).unwrap();
            let menu = targets.iter()
                .filter(|t| t.kind == ChromeKind::Menu)
                .max_by_key(|t| t.x).unwrap();
            assert!(t.x + t.w < menu.x, "{width}: badge left of cluster");
            assert_eq!(cm.x + cm.w, width, "{width}: CM flush right");
            assert_eq!(t.glyph, "!");
            assert_eq!(t.label, "example-badge badge !");
            assert!(t.hint.contains("click opens")
                    && t.hint.contains("Ctrl+B ."), "{width}: {}", t.hint);
            assert_eq!(
                chrome_at(frame, &cfg, &app, &snap, &layout, t.x, t.y)
                    .unwrap().kind,
                ChromeKind::ModBadge,
                "{width}: hit test"
            );
            // Reserve grows by badge + gap; segments yield.
            let plain = App::default();
            assert_eq!(
                status_chrome_reserve(&cfg, &app, width),
                status_chrome_reserve(&cfg, &plain, width) + 2,
                "{width}: reserve"
            );
        }
        // Compact config at 100 keeps the badge.
        let compact = config::Config {
            click_bar: config::ClickBar::Compact, ..cfg.clone()
        };
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        assert!(chrome_targets(frame, &compact, &app, &snap, &layout)
            .iter().any(|t| t.kind == ChromeKind::ModBadge));
        // Off: no targets at all, but the slot still
        // renders (layout exists) left of CM.
        let off = config::Config {
            click_bar: config::ClickBar::Off, ..cfg.clone()
        };
        assert!(chrome_targets(frame, &off, &app, &snap, &layout).is_empty());
        let (x, cells, display) = badge_layout(&off, &app, 100).unwrap();
        assert_eq!((cells, display.as_str()), (1, "!"));
        assert_eq!(x, 100 - 3 - 1 - 1, "off: badge left of CM");
        // Too narrow: no slot (menu row still names it).
        assert!(badge_layout(&cfg, &app, 19).is_none());
        // Menu row: keyboard route, names mod + badge.
        let items = menu_items(&cfg, &app, &snap, &layout);
        let row = items.iter()
            .find(|(_, _, k, _)| *k == ChromeKind::ModBadge)
            .expect("badge menu row");
        assert!(row.0.contains("example-badge") && row.0.contains('!'),
                "{}", row.0);
        assert!(row.3, "badge row enabled");
        // No badge: no row, no target.
        let plain = App::default();
        assert!(!menu_items(&cfg, &plain, &snap, &layout)
            .iter().any(|(_, _, k, _)| *k == ChromeKind::ModBadge));
        // Owner lifecycle: dock close/switch/error clears;
        // another overlay closing does not.
        assert!(badge_owner_alive(&badge, false,
                Some("example-badge"), false, &[]));
        assert!(!badge_owner_alive(&badge, true,
                Some("example-badge"), false, &[]), "dock closed");
        assert!(!badge_owner_alive(&badge, false,
                Some("other-mod"), false, &[]), "dock switched");
        assert!(!badge_owner_alive(&badge, false,
                Some("example-badge"), true, &[]), "owner error");
        let overlay_badge = ModBadge {
            owner: BadgeOwner::Overlay("overlay-1".into()),
            ..badge.clone()
        };
        assert!(badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-1".into(), false),
                  ("overlay-2".into(), false)]));
        assert!(badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-1".into(), false)]),
            "other overlay closing keeps badge");
        assert!(!badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-2".into(), false)]), "owner overlay closed");
        assert!(!badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-1".into(), true)]), "owner overlay error");
        // Click decision: focus dock / raise overlay /
        // honest feedback for place=none and gone owner.
        assert_eq!(badge_click(&badge, false, true, false, "Ctrl+B"),
                   BadgeClick::FocusDock);
        assert_eq!(badge_click(&overlay_badge, true, false, true, "Ctrl+B"),
                   BadgeClick::RaiseOverlay("overlay-1".into()));
        assert!(matches!(
            badge_click(&badge, false, false, false, "Ctrl+B"),
            BadgeClick::Feedback(m) if m.contains("place none")));
        assert!(matches!(
            badge_click(&badge, true, false, false, "Ctrl+B"),
            BadgeClick::Feedback(m) if m.contains("mod closed")));
        // Hotkey pretty-print names the configured prefix.
        assert_eq!(pretty_mod_hotkey("prefix+.", &cfg), "Ctrl+B .");
        assert_eq!(pretty_mod_hotkey("ctrl+.", &cfg), "ctrl+.");
    }

    #[test]
    fn mod_badge_frame_widths_and_modes() {
        // #355 drawn frame: badge visible at 60/80/100 in
        // full/compact/off, ascii maps the glyph, CM and
        // cluster never shift, nothing overflows the bar.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-badge-frame-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#)
            .unwrap();
        let watcher =
            ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let frame = |cfg: &config::Config, width: u16| -> String {
            let mut term = Terminal::new(
                ratatui::backend::TestBackend::new(width, 24),
            )
            .unwrap();
            let mut hitboxes = Vec::new();
            let app = App {
                badge: Some(ModBadge {
                    text: "●".into(),
                    owner: BadgeOwner::Dock,
                    mod_name: "example-badge".into(),
                    hotkey: Some("Ctrl+B .".into()),
                }),
                ..Default::default()
            };
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                draw(f, &snap, &watcher, &mut hitboxes, None, &app,
                     "events: demo", cfg, None, &layout,
                     &mut overlay::OverlayStack::default(), None);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.width)
                .map(|x| buf[(x, buf.area.height - 1)].symbol())
                .collect()
        };
        let cfg = config::Config::default();
        // Full (80/100): badge left of the whole cluster.
        for width in [80u16, 100] {
            let status = frame(&cfg, width);
            assert!(status.contains("● ≡?r◆◀ CM"),
                    "{width} full badge: {status}");
            assert_eq!(display_width(status.trim_end()), width as usize,
                       "{width} no overflow");
        }
        // Compact automatic at 60: badge + ≡ ? + CM.
        let status = frame(&cfg, 60);
        assert!(status.contains("● ≡? CM"), "60 compact badge: {status}");
        assert_eq!(display_width(status.trim_end()), 60);
        // Compact config at 100: same compact cluster.
        let compact = config::Config {
            click_bar: config::ClickBar::Compact, ..cfg.clone()
        };
        assert!(frame(&compact, 100).contains("● ≡? CM"),
                "compact cfg badge");
        // Off: badge visible as status, no cluster, CM last.
        let off = config::Config {
            click_bar: config::ClickBar::Off, ..cfg.clone()
        };
        let status = frame(&off, 100);
        assert!(status.trim_end().ends_with("● CM○"),
                "off badge visible: {status}");
        assert!(!status.contains('≡'), "off: no cluster: {status}");
        // Ascii: ● maps to *, cluster glyphs ascii too.
        let ascii = config::Config {
            icons: config::IconSet::Ascii, ..cfg.clone()
        };
        let status = frame(&ascii, 100);
        assert!(status.contains("* =?rM< CM"),
                "ascii badge: {status}");
        assert!(!status.contains('●'), "ascii no unicode badge");
        // Normal state earns no cells: no reload:0, and
        // demo source stays (reason) without events: demo.
        assert!(!status.contains("reload:0") && !status.contains('\u{21bb}'),
                "ascii reload 0 hidden: {status}");
        assert!(status.contains("demo data (--demo)")
                    && !status.contains("events: demo"),
                "demo reason kept, events restatement dropped: {status}");
    }

    #[test]
    fn typing_target_always_visible_and_zoom_single_pane() {
        // Tree shows t2/t3; selecting t1 (sidebar/tab) must
        // not leave typing aimed at an invisible terminal:
        // visible_panes yields None so t1 renders alone,
        // tree kept. Zooming Pane also yields None (focused
        // terminal only, not the whole tree).
        let snap = hc::demo_snapshot("test");
        let area = ratatui::layout::Rect::new(0, 0, 97, 36);
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t2", SplitDir::Vertical, "t3")),
            ..Default::default()
        };
        let panes = visible_panes(&app, &snap, area, true).unwrap();
        assert_eq!(
            panes.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![1, 2]
        );
        app.selected = 0;
        assert_eq!(visible_panes(&app, &snap, area, true), None);
        assert!(app.split.is_some(), "tree kept for return");
        app.selected = 2;
        app.zoom = Some(FocusPane::Pane);
        assert_eq!(visible_panes(&app, &snap, area, true), None);
        app.zoom = Some(FocusPane::Sidebar);
        assert!(visible_panes(&app, &snap, area, true).is_some());
    }
    // Upstream layout tests imported/adapted from
    // herdrdev/herdr-app src/layout.rs @ 3b155aa (Apache-2.0,
    // same as rtui); mapping in docs/upstream-alignment.md.
    #[test]
    fn splits_reuse_a_same_axis_parent_and_wrap_otherwise() {
        // a -row-> b, b -row-> c: parent gains a third
        // child (no nesting); c -column-> d nests.
        let mut tree = PaneTree::leaf("a");
        assert!(tree.split("a", SplitDir::Vertical, "b"));
        assert!(tree.split("b", SplitDir::Vertical, "c"));
        match &tree {
            PaneTree::Row(children) => assert_eq!(children.len(), 3),
            other => panic!("expected row of 3, got {other:?}"),
        }
        assert!(tree.split("c", SplitDir::Horizontal, "d"));
        assert_eq!(tree.terminals(), vec!["a", "b", "c", "d"]);
        match &tree {
            PaneTree::Row(children) => {
                assert_eq!(children.len(), 3);
                assert!(matches!(&children[2].1, PaneTree::Column(c) if c.len() == 2));
                // Shares: a 1/2, b 1/4, column 1/4.
                assert!((children[0].0 - 0.5).abs() < 1e-6);
                assert!((children[1].0 - 0.25).abs() < 1e-6);
                assert!((children[2].0 - 0.25).abs() < 1e-6);
            }
            other => panic!("expected row, got {other:?}"),
        }
        // No limit: keep splitting any pane, incl. a
        // non-focused target (click-ready API).
        assert!(tree.split("a", SplitDir::Horizontal, "e"));
        assert_eq!(tree.terminals(), vec!["a", "e", "b", "c", "d"]);
        assert!(!tree.split("a", SplitDir::Vertical, "e"), "duplicate refused");
        assert!(!tree.split("gone", SplitDir::Vertical, "f"));
    }
    #[test]
    fn closing_a_split_gives_its_share_back_to_the_pane_it_came_from() {
        let mut tree = PaneTree::leaf("a");
        tree.split("a", SplitDir::Vertical, "b");
        tree.split("b", SplitDir::Vertical, "c");
        // Close c: share returns to b (previous neighbor),
        // focus lands on b, a/b back to halves.
        assert_eq!(tree.remove("c").as_deref(), Some("b"));
        assert_eq!(tree.terminals(), vec!["a", "b"]);
        match &tree {
            PaneTree::Row(children) => {
                assert!((children[0].0 - 0.5).abs() < 1e-6);
                assert!((children[1].0 - 0.5).abs() < 1e-6);
            }
            other => panic!("expected row, got {other:?}"),
        }
        // Close the first pane: share goes to the next.
        let mut tree = PaneTree::leaf("a");
        tree.split("a", SplitDir::Vertical, "b");
        tree.split("b", SplitDir::Vertical, "c");
        assert_eq!(tree.remove("a").as_deref(), Some("b"));
        match &tree {
            PaneTree::Row(children) => {
                assert!((children[0].0 - 0.75).abs() < 1e-6, "{children:?}");
                assert!((children[1].0 - 0.25).abs() < 1e-6);
            }
            other => panic!("expected row, got {other:?}"),
        }
    }
    #[test]
    fn removing_collapses_single_children_but_keeps_stacks_and_the_root() {
        // Adapted: rtui has no Stack node and the per-tab
        // root may collapse to a leaf (single pane).
        let mut tree = PaneTree::leaf("a");
        tree.split("a", SplitDir::Vertical, "b");
        tree.split("b", SplitDir::Horizontal, "c");
        // Close c: column collapses back to leaf b.
        assert_eq!(tree.remove("c").as_deref(), Some("b"));
        assert_eq!(
            tree,
            PaneTree::Row(vec![
                (0.5, PaneTree::leaf("a")),
                (0.5, PaneTree::leaf("b")),
            ])
        );
        // Close b: root collapses to leaf a.
        assert_eq!(tree.remove("b").as_deref(), Some("a"));
        assert_eq!(tree, PaneTree::leaf("a"));
        assert_eq!(tree.remove("a"), None, "only pane stays");
    }
    #[test]
    fn four_pane_tree_visible_clickable_spatial_at_common_widths() {
        // Upstream shape row,row,column at 60/80/100/120
        // cols: all four panes render >= 8x4, click selects
        // each, spatial focus walks the nesting.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![
                entry("t1 shell", "t1"),
                entry("t2 shell", "t2"),
                entry("t3 shell", "t3"),
                entry("t4 shell", "t4"),
            ],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Vertical, "t3");
        tree.split("t3", SplitDir::Horizontal, "t4");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        for width in [60u16, 80, 100, 120] {
            let geo = pane_geometry(
                ratatui::layout::Rect::new(0, 0, width, 24),
                &cfg,
                &layout,
            );
            let output = geo.output.unwrap();
            let app = App {
                selected: 0,
                focus_pane: FocusPane::Pane,
                split: Some(tree.clone()),
                ..Default::default()
            };
            let panes = visible_panes(&app, &snap, output, true)
                .unwrap_or_else(|| panic!("4 panes visible at {width} cols"));
            assert_eq!(panes.len(), 4, "{width} cols");
            for (_, rect) in &panes {
                assert!(
                    rect.width >= 8 && rect.height >= 4,
                    "{width} cols: {rect:?}"
                );
            }
            // Click each pane center selects that terminal.
            for (idx, rect) in &panes {
                assert_eq!(
                    split_click_index(
                        &geo,
                        &cfg,
                        &app,
                        &snap,
                        rect.x + rect.width / 2,
                        rect.y + rect.height / 2,
                    ),
                    Some(*idx),
                    "{width} cols click {idx}"
                );
            }
            // Spatial: t1 -l-> t2 -l-> t3 -j-> t4 -k-> t3,
            // t4 -h-> t2, t2 -h-> t1; t1 -h-> edge (sidebar).
            let neighbor = |selected: usize, dir: FocusDir| {
                let app = App {
                    selected,
                    focus_pane: FocusPane::Pane,
                    split: Some(tree.clone()),
                    ..Default::default()
                };
                pane_neighbor(&app, &snap, output, true, dir)
            };
            assert_eq!(neighbor(0, FocusDir::Right), Some(1), "{width}");
            assert_eq!(neighbor(1, FocusDir::Right), Some(2), "{width}");
            assert_eq!(neighbor(2, FocusDir::Down), Some(3), "{width}");
            assert_eq!(neighbor(3, FocusDir::Up), Some(2), "{width}");
            assert_eq!(neighbor(3, FocusDir::Left), Some(1), "{width}");
            assert_eq!(neighbor(1, FocusDir::Left), Some(0), "{width}");
            assert_eq!(neighbor(0, FocusDir::Left), None, "{width} edge");
            // Drawn frame: tab label reads main·4p and each
            // pane's own top border carries its terminal
            // title (not just the sidebar listing).
            let mod_path = std::env::temp_dir().join(format!(
                "herdr-rtui-split-tree-test-{width}-{}.js",
                std::process::id()
            ));
            std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#)
                .unwrap();
            let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
            let mut term = Terminal::new(ratatui::backend::TestBackend::new(width, 24))
                .unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                let _ = draw(
                    f,
                    &snap,
                    &watcher,
                    &mut hitboxes,
                    None,
                    &app,
                    "events: live",
                    &cfg,
                    None,
                    &layout,
                    &mut overlay::OverlayStack::default(),
                    None,
                );
            })
            .unwrap();
            let buf = term.backend().buffer();
            let top: String =
                (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect();
            assert!(top.contains("\u{b7}4p") && !top.contains("main"), "{width} tab bar: {top:?}");
            for (idx, rect) in &panes {
                let title: String = (rect.x..rect.x + rect.width)
                    .map(|x| buf[(x, rect.y)].symbol())
                    .collect();
                assert!(
                    title.contains(&format!("t{}", idx + 1)),
                    "{width} pane {idx} title {title:?}"
                );
            }
        }
    }
    #[test]
    fn attach_inner_matches_tree_pane_rect() {
        // #287 attach claims selected_pane_inner in hc; after
        // the #293 tree it must be the selected leaf's drawn
        // interior, and the whole output interior when
        // zoomed or selection is outside the tree.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![
                entry("t1 shell", "t1"),
                entry("t2 shell", "t2"),
                entry("t3 shell", "t3"),
                entry("t4 shell", "t4"),
            ],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Horizontal, "t3");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let output = pane_geometry(frame, &cfg, &layout).output.unwrap();
        // Drawn interior (#351): insets only where a
        // border line is drawn; bottom row reclaimed.
        let pane_area = pane_geometry(frame, &cfg, &layout).pane_area;
        let inset = |r: ratatui::layout::Rect| pane_inner(r, pane_area, true);
        let app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            ..Default::default()
        };
        let leaf = visible_panes(&app, &snap, output, true)
            .unwrap()
            .into_iter()
            .find(|(idx, _)| *idx == 2)
            .unwrap()
            .1;
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &app, &snap),
            Some(inset(leaf)),
            "nested leaf interior"
        );
        let outside = App {
            selected: 3,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            ..Default::default()
        };
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &outside, &snap),
            Some(inset(output)),
            "outside tree: whole output"
        );
        let zoomed = App {
            zoom: Some(FocusPane::Pane),
            ..app
        };
        let zoom_output = zoomed_geometry(frame, &cfg, &layout, FocusPane::Pane)
            .output
            .unwrap();
        let zoom_area =
            zoomed_geometry(frame, &cfg, &layout, FocusPane::Pane).pane_area;
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &zoomed, &snap),
            Some(pane_inner(zoom_output, zoom_area, true)),
            "zoomed: zoom output, bottom row reclaimed"
        );
    }
    #[test]
    fn stack_view_toggle_cycle_geometry_351() {
        // #351 option A: view-only stack over the existing
        // split tree. Chord: prefix+shift+s, never prefix+s.
        let none = std::collections::BTreeMap::new();
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+shift+s").unwrap(),
                true,
                &none
            ),
            Some(config::Action::StackToggle)
        );
        assert_eq!(
            config::builtin_prefix_action(&config::parse_chord("prefix+s").unwrap(), true, &none),
            None,
            "prefix+s stays legacy settings"
        );
        assert_eq!(config::Action::StackToggle.name(), "stack_toggle");
        assert_eq!(
            config::action_for_command("stack_toggle"),
            config::Action::StackToggle
        );
        // Remappable/disableable like other core actions.
        let mut remap = std::collections::BTreeMap::new();
        remap.insert("prefix+shift+s".to_string(), String::new());
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+shift+s").unwrap(),
                true,
                &remap
            ),
            None,
            "disabled in keys.json"
        );
        remap.insert("prefix+shift+s".to_string(), "refresh".to_string());
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+shift+s").unwrap(),
                true,
                &remap
            ),
            Some(config::Action::Refresh)
        );

        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: (1..=10)
                .map(|i| {
                    let mut e = entry(&format!("t{i} shell"), &format!("t{i}"));
                    e.status = Some("idle".into());
                    e
                })
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        // Single pane (#427): toggle flips the flag only,
        // naming what prefix+c does next; no title row.
        let mut single = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        let msg = toggle_stack(&mut single, &snap, "Ctrl+B");
        assert!(single.stack && msg.contains("stack on"), "{msg}");
        let msg = toggle_stack(&mut single, &snap, "Ctrl+B");
        assert!(!single.stack && msg.contains("stack off"), "{msg}");
        toggle_stack(&mut single, &snap, "Ctrl+B");

        // Three panes, unequal weights: toggle on/off must
        // restore the exact tree and rects.
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Horizontal, "t3");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let output = pane_geometry(frame, &cfg, &layout).output.unwrap();
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            ..Default::default()
        };
        let split_rects = visible_panes(&app, &snap, output, true).unwrap();
        let msg = toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(app.stack && msg.contains("stack view"), "{msg}");
        assert_eq!(app.split.as_ref().unwrap(), &tree, "tree untouched");
        let stack = stack_layout(&app, &snap, output).unwrap();
        assert_eq!(
            stack.titles.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![0, 2],
            "collapsed titles in tree order; expanded header is its title row"
        );
        assert!(stack.more.is_none());
        assert_eq!(stack.expanded.0, 1);
        assert_eq!(stack.expanded.1.width, output.width, "full width");
        assert_eq!(stack.expanded.1.y, output.y + 2, "below 2 collapsed titles");
        assert_eq!(
            visible_panes(&app, &snap, output, true).unwrap(),
            vec![stack.expanded],
            "only expanded is a pane rect"
        );
        // Attach claims exactly the expanded interior.
        let e = stack.expanded.1;
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &app, &snap),
            Some(ratatui::layout::Rect {
                x: e.x + 1,
                y: e.y + 1,
                // Left divider only; right/bottom flush,
                // bottom row reclaimed (#351).
                width: e.width - 1,
                height: e.height - 1,
            })
        );
        // Title click hit + selection clamp to the title row.
        let (tidx, trect) = stack.titles[1];
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(
            split_click_index(&geo, &cfg, &app, &snap, trect.x + 3, trect.y),
            Some(tidx)
        );
        assert_eq!(
            selection_bounds(&geo, &cfg, &app, &snap, trect.x + 3, trect.y, false),
            (trect, false),
            "selection never leaks from a title row"
        );
        // Cycle wraps both ways, naming the typing target.
        let msg = cycle_stack(&mut app, &snap, true).unwrap();
        assert_eq!(app.selected, 2);
        assert!(msg.contains("stack 3/3") && msg.contains("t3"), "{msg}");
        cycle_stack(&mut app, &snap, true);
        assert_eq!(app.selected, 0, "wraps to first");
        cycle_stack(&mut app, &snap, false);
        assert_eq!(app.selected, 2, "wraps back to last");
        app.selected = 1;
        // Zoom from stack: full-screen, back to stack.
        app.zoom = Some(FocusPane::Pane);
        assert!(stack_layout(&app, &snap, output).is_none());
        assert_eq!(visible_panes(&app, &snap, output, true), None);
        app.zoom = None;
        assert!(stack_active(&app, &snap), "z again returns to stack");
        // Toggle while zoomed lands in stack (defined).
        app.stack = false;
        app.zoom = Some(FocusPane::Pane);
        toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(app.stack && app.zoom.is_none(), "zoomed toggle -> stack");
        // Toggle off restores exact split rects/weights.
        toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack);
        assert_eq!(app.split.as_ref().unwrap(), &tree);
        assert_eq!(
            visible_panes(&app, &snap, output, true).unwrap(),
            split_rects,
            "exact split restored"
        );
        // Selection outside the tree: honest refusal.
        app.selected = 5;
        let msg = toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack && msg.contains("outside"), "{msg}");
        app.selected = 1;

        // Many panes: title block capped at half height,
        // windowed around selected, honest +N more.
        let mut big = PaneTree::leaf("t1");
        for i in 2..=10 {
            assert!(big.split(&format!("t{}", i - 1), SplitDir::Vertical, &format!("t{i}")));
        }
        let mut app = App {
            selected: 7,
            focus_pane: FocusPane::Pane,
            split: Some(big),
            stack: true,
            ..Default::default()
        };
        let small = ratatui::layout::Rect::new(0, 0, 80, 12);
        let stack = stack_layout(&app, &snap, small).unwrap();
        assert_eq!(stack.titles.len(), 5, "cap 6 = 5 collapsed titles + more row");
        assert_eq!(stack.more.map(|(_, n)| n), Some(4), "9 collapsed - 5 visible");
        assert!(
            stack.titles.iter().all(|(i, _)| *i != 7),
            "expanded pane has no title row; its header names it"
        );
        assert_eq!(stack.expanded.1.height, 6, "expanded keeps half");
        // Split while stacked: refusal uses stack geometry.
        let narrow = ratatui::layout::Rect::new(0, 0, 30, 24);
        assert!(
            split_refusal(&app, "t8", SplitDir::Vertical, Some(narrow), true, "Ctrl+B").is_none(),
            "stacked split renders expanded, not tree rect"
        );
        app.stack = false;
        assert!(
            split_refusal(&app, "t8", SplitDir::Vertical, Some(narrow), true, "Ctrl+B").is_some(),
            "same split refused in split view at 30 cols"
        );

        // Closing the expanded pane expands a neighbor;
        // stack follows the tab across tab switches.
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            stack: true,
            ..Default::default()
        };
        let mut t = app.split.take().unwrap();
        let neighbor = t.remove("t2").unwrap();
        app.split = Some(t);
        app.selected = snap
            .terminals
            .iter()
            .position(|x| x.address == neighbor)
            .unwrap();
        assert_eq!(
            stack_layout(&app, &snap, output).unwrap().expanded.0,
            app.selected,
            "neighbor expanded after close"
        );
        app.tabs.push(TabState::new("two"));
        assert!(app.switch_tab(1, &snap));
        assert!(!app.stack, "other tab not stacked");
        assert!(app.switch_tab(0, &snap));
        assert!(app.stack, "stack follows its tab");

        // Chrome: stack icon + menu entry, dim when single.
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let st = targets
            .iter()
            .find(|t| t.kind == ChromeKind::StackPane(app.selected))
            .expect("stack header icon");
        assert!(st.enabled && st.glyph == "\u{25a4}", "{st:?}");
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(
            items.iter().any(|(label, _, k, e)| label == "split view"
                && matches!(k, ChromeKind::StackPane(_))
                && *e),
            "menu offers split view while stacked"
        );
        let single_targets = chrome_targets(frame, &cfg, &single, &snap, &layout);
        let st = single_targets
            .iter()
            .find(|t| matches!(t.kind, ChromeKind::StackPane(_)))
            .expect("stack icon on single pane");
        assert!(st.enabled && st.hint.contains("Shift+s"), "{st:?}");
        // Help names the chord + action.
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(
            help.contains("Shift+s") && help.contains("stack on/off"),
            "{help}"
        );
        assert!(
            help.contains("stack: new pane here; off: new tab"),
            "{help}"
        );

        // Drawn frame at 60 cols: titles, pill, compact
        // header icons, borderless outer edges.
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            stack: true,
            ..Default::default()
        };
        app.tabs[0].split = app.split.clone();
        let mod_path =
            std::env::temp_dir().join(format!("herdr-rtui-stack-test-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term = Terminal::new(ratatui::backend::TestBackend::new(60, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            draw(
                f,
                &snap,
                &watcher,
                &mut hitboxes,
                None,
                &app,
                "events: live",
                &cfg,
                None,
                &layout,
                &mut overlay::OverlayStack::default(),
                None,
            );
        })
        .unwrap();
        let buf = term.backend().buffer();
        let rows: Vec<String> = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        let all = rows.join("\n");
        assert!(
            all.contains("\u{25b8}") && all.contains("\u{25be}"),
            "title markers:\n{all}"
        );
        assert!(all.contains("Stack t2"), "stack pill:\n{all}");
        assert!(all.contains("\u{25a4}"), "stack header icon:\n{all}");
        let bottom = &rows[rows.len() - 2];
        assert!(
            !bottom.contains("\u{2500}\u{2500}\u{2500}")
                && !bottom.contains("\u{2570}"),
            "bottom row reclaimed, no border line above status: {bottom:?}"
        );
        for row in &rows[1..rows.len() - 1] {
            let first = row.chars().next().unwrap_or(' ');
            let last = row.chars().last().unwrap_or(' ');
            assert!(
                !"\u{2502}\u{256d}\u{2570}\u{251c}".contains(first),
                "left outer edge borderless: {row:?}"
            );
            assert!(
                !"\u{2502}\u{256e}\u{256f}\u{2524}".contains(last),
                "right outer edge borderless: {row:?}"
            );
        }
    }
    #[test]
    fn stack_default_on_prefix_c_427() {
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: (1..=4)
                .map(|i| {
                    let mut e = entry(&format!("t{i} shell"), &format!("t{i}"));
                    e.status = Some("idle".into());
                    e
                })
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let cfg = config::Config::default();
        assert!(cfg.stack_default, "stack on by default");
        // Launch: default on, 1 pane = no title row/layout.
        let mut app = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        app.apply_stack_cfg(&cfg);
        assert!(app.stack);
        let output = ratatui::layout::Rect::new(0, 0, 100, 24);
        assert!(
            stack_layout(&app, &snap, output).is_none(),
            "1 pane while stack on: no title row"
        );
        // Routing: only prefix+c is context-dependent.
        use config::Action as A;
        assert_eq!(stack_pane_route(&A::NewTabOrStackPane, true), (true, false));
        assert_eq!(stack_pane_route(&A::NewTabOrStackPane, false), (false, true));
        assert_eq!(stack_pane_route(&A::NewTab, true), (false, true), "menu/mod tab.new always a tab");
        assert_eq!(stack_pane_route(&A::NewStackPane, false), (true, false));
        assert_eq!(config::action_for_command("tab.new"), A::NewTab);
        // herdr.run (#424) dispatch: tab.new is a real tab
        // even while stacked — it never goes through the
        // prefix+c routing above.
        assert!(run_spawn_opens_new_tab("tab.new", false));
        assert!(run_spawn_opens_new_tab("space.new", false));
        assert!(run_spawn_opens_new_tab("terminal.open", false));
        assert!(!run_spawn_opens_new_tab("terminal.open", true));
        assert!(!run_spawn_opens_new_tab("pane.split", true));
        // Toggle off is per-tab; new tab starts stacked.
        toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack);
        app.new_tab("shell", &snap);
        assert!(app.stack, "new tab starts stacked");
        // Main anchors right, so indices move; switch to
        // whichever tab is not active.
        let other = 1 - app.active_tab;
        assert!(app.switch_tab(other, &snap));
        assert!(!app.stack, "toggle-off kept on its tab");
        assert!(app.switch_tab(1 - other, &snap));
        assert!(app.stack, "other tab still default on");
        // Opt-out: launch + new tabs unstacked.
        let off_cfg = config::Config {
            stack_default: false,
            ..Default::default()
        };
        let mut app = App::default();
        app.apply_stack_cfg(&off_cfg);
        assert!(!app.stack);
        app.new_tab("shell", &snap);
        assert!(!app.stack, "opt-out new tab unstacked");
        // Insertion: new pane after expanded in stack
        // order; toggle-off geometry puts it below origin.
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Horizontal, "t4");
        assert_eq!(tree.terminals(), vec!["t1", "t2", "t4"]);
        let rects: std::collections::BTreeMap<String, ratatui::layout::Rect> =
            tree.rects(output, true).into_iter().collect();
        assert!(
            rects["t4"].y > rects["t2"].y && rects["t4"].x == rects["t2"].x,
            "new pane split below origin: {rects:?}"
        );
        let mut app = App {
            selected: 3,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            stack: true,
            ..Default::default()
        };
        let stack = stack_layout(&app, &snap, output).unwrap();
        assert_eq!(stack.expanded.0, 3, "new pane expanded");
        assert_eq!(
            stack.titles.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![0, 1],
            "previous panes collapsed in stack order"
        );
        // Menu: stacked offers both, honestly hinted;
        // stack off disables new-pane-in-stack.
        let layout = LayoutState::from_cfg(&cfg);
        let items = menu_items(&cfg, &app, &snap, &layout);
        let row = |label: &str| {
            items
                .iter()
                .find(|(l, _, _, _)| l == label)
                .unwrap_or_else(|| panic!("menu row {label}: {items:?}"))
                .clone()
        };
        assert!(row("new tab").3 && row("new tab").1 == "menu");
        assert!(row("new pane in stack").3);
        assert!(row("new pane in stack").1.contains(" c"));
        app.stack = false;
        let items = menu_items(&cfg, &app, &snap, &layout);
        let off_row = items
            .iter()
            .find(|(l, _, _, _)| l == "new pane in stack")
            .unwrap();
        assert!(!off_row.3 && off_row.1.contains("stack off"), "{off_row:?}");
        let tab_row = items.iter().find(|(l, _, _, _)| l == "new tab").unwrap();
        assert!(tab_row.3 && tab_row.1.contains(" c"), "{tab_row:?}");
    }
    #[test]
    fn compact_status_and_glyph_brand() {
        // Brand: glyph-only while tabs exist (3 cells, tabs
        // start right after), wordmark only with no tabs.
        assert_eq!(brand_text(true), ">_ ");
        assert_eq!(brand_width(true), 3);
        assert_eq!(brand_text(false), ">_ herdr-rtui ");
        assert_eq!(brand_width(false), 14);
        let app = App::default();
        // Main anchors right beside the marker (refs
        // #409): width 100, right 10, label 8 -> x 81.
        assert_eq!(tab_regions(100, &app, 10)[0], (81, 89, 0), "main anchored right");
        assert_eq!(tab_at(100, &app, 10, 2), None, "brand not a tab");
        assert_eq!(tab_at(100, &app, 10, 81), Some(0));
        // Reload label: unicode glyph, ascii word.
        assert_eq!(reload_label(0, config::IconSet::Unicode), "\u{21bb}0");
        assert_eq!(reload_label(2, config::IconSet::Ascii), "reload:2");
        // Detail: connected/live/↻0 normal = no segment at
        // all (no socket path in the bar); abnormal states
        // stay with their next action.
        let u = config::IconSet::Unicode;
        let sock = "hc connected (/run/user/1000/herdr-core/default.sock)";
        assert_eq!(
            status_detail(true, false, sock, "events: live", 0, u, None, None, 0),
            ""
        );
        assert_eq!(
            status_detail(true, false, sock, "events: reconnecting (down)",
                          2, u, Some("refreshed"), None, 3),
            "\u{2502}refreshed\u{00b7}events: reconnecting (down)\u{00b7}\u{21bb}2\u{00b7}timers 3"
        );
        assert_eq!(
            status_detail(false, true, "demo data (no hc socket found)",
                          "events: demo", 0, u, None, None, 0),
            "\u{2502}demo, no shell: install hc / set hc_path\u{00b7}demo data (no hc socket found)"
        );
        assert_eq!(
            status_detail(false, false, "demo data (--demo)",
                          "events: demo", 0, u, None,
                          Some("mod error: boom".into()), 0),
            "\u{2502}mod error: boom\u{00b7}demo data (--demo)"
        );
        // Icon span unified: full 6, compact 3, off 0.
        let cfg = config::Config::default();
        assert_eq!(status_icon_span(&cfg, 100), 6);
        assert_eq!(status_icon_span(&cfg, 60), 3);
        let off = config::Config { click_bar: config::ClickBar::Off, ..cfg.clone() };
        assert_eq!(status_icon_span(&off, 100), 0);
        // Adjacent targets: menu..toggle consecutive, one
        // gap, then CM.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let x = |k: ChromeKind| targets.iter().find(|t| t.kind == k).unwrap().x;
        assert_eq!(x(ChromeKind::Help), x(ChromeKind::Menu) + 1);
        assert_eq!(x(ChromeKind::ToggleSidebar), x(ChromeKind::Menu) + 4);
        assert_eq!(x(ChromeKind::Cm), x(ChromeKind::ToggleSidebar) + 2);
    }

    #[test]
    fn pill_names_target_and_zoom_focus_never_invisible() {
        // Every pill state names the selected terminal.
        for label in ["Pane", "Sidebar", "Mod", "Overlay", "Locked", "Prefix\u{2026}", "Zoom"] {
            assert_eq!(mode_pill(label, Some("t2")), format!("{label} t2"));
        }
        assert_eq!(mode_pill("Sidebar", None), "Sidebar");
        // #398 pane pill: machine only, no Pane word/name.
        let demo = hc::demo_snapshot("demo");
        assert_eq!(pane_pill_label(&demo, 0, false), "local");
        assert_eq!(pane_pill_label(&demo, 0, true), "unavailable");
        // 60-col budget: longest narrow pill + hints + count
        // still fit the 56-cell segment budget whole.
        let segs = fit_status_segments(
            status_line_segments(
                mode_pill("Sidebar", Some("t1")),
                " Tab Pane\u{00b7}j/k\u{00b7}^B?".into(),
                "\u{2502}3 terms".into(),
                "\u{2502} detail".into(),
                None,
                false,
            ),
            56,
        );
        assert_eq!(segs[0].0, "Sidebar t1");
        assert!(segs.iter().any(|(t, _)| t.contains("3 terms")), "{segs:?}");
        // Zoom Pane + prefix+Tab cycle: focus lands on the
        // (previously invisible) Sidebar and zoom exits.
        let mut app = App {
            focus_pane: FocusPane::Pane,
            zoom: Some(FocusPane::Pane),
            ..Default::default()
        };
        app.cycle_focus_sidebar(true, 3, true, false);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert_eq!(app.zoom, None);
        // Spatial focus off a zoomed Pane likewise exits zoom.
        let mut app = App {
            focus_pane: FocusPane::Pane,
            zoom: Some(FocusPane::Pane),
            ..Default::default()
        };
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Hidden));
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert_eq!(app.zoom, None);
        // Unfocus from zoomed Mod; focus() into zoomed Sidebar.
        let mut app = App {
            focus_pane: FocusPane::Mod,
            zoom: Some(FocusPane::Mod),
            ..Default::default()
        };
        let was_zoomed = app.zoom.is_some();
        assert!(app.unfocus_to(true, true));
        assert_eq!(app.zoom, None);
        assert_eq!(
            unfocus_feedback(was_zoomed, app.zoom.is_none()),
            "unfocus \u{00b7} zoom off"
        );
        assert_eq!(unfocus_feedback(false, true), "unfocus");
        let mut app = App {
            focus_pane: FocusPane::Sidebar,
            zoom: Some(FocusPane::Sidebar),
            ..Default::default()
        };
        assert!(app.focus(3));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert_eq!(app.zoom, None);
        // Focus staying on the zoomed surface keeps zoom.
        let mut app = App {
            focus_pane: FocusPane::Pane,
            zoom: Some(FocusPane::Pane),
            ..Default::default()
        };
        assert!(!app.focus(3));
        assert_eq!(app.zoom, Some(FocusPane::Pane));
    }
    #[test]
    fn which_key_delay_entries_and_fit() {
        let cfg = config::Config::default();
        let mut app = App::default();
        let t0 = std::time::Instant::now();
        assert!(!which_key_visible(&app, &cfg, t0));
        app.prefix_pending = true;
        app.prefix_since = Some(t0);
        // Default delay is 800 ms (refs #382 trial).
        assert_eq!(cfg.which_key_delay_ms, 800);
        assert!(!which_key_visible(&app, &cfg, t0 + Duration::from_millis(799)));
        assert!(which_key_visible(&app, &cfg, t0 + Duration::from_millis(800)));
        // Poll wake lands on the deadline, not a 250 ms tick
        // after it; once visible, no wake is chained (that
        // would busy-loop), and disabled means no wake at all.
        assert_eq!(
            which_key_wake_in(&app, &cfg, t0 + Duration::from_millis(750)),
            Some(Duration::from_millis(50))
        );
        assert_eq!(
            which_key_wake_in(&app, &cfg, t0),
            Some(Duration::from_millis(800))
        );
        assert_eq!(which_key_wake_in(&app, &cfg, t0 + Duration::from_millis(800)), None);
        assert_eq!(which_key_wake_in(&app, &cfg, t0 + Duration::from_secs(2)), None);
        let mut off = cfg.clone();
        off.which_key = false;
        assert!(!which_key_visible(&app, &off, t0 + Duration::from_secs(2)));
        assert_eq!(which_key_wake_in(&app, &off, t0), None);
        let entries = which_key_entries(&cfg, &Default::default());
        assert!(entries.iter().any(|r| r[0].contains("c")), "{entries:?}");
        assert!(!entries.iter().any(|r| r[0] == "Ctrl+g"));
        for w in [58usize, 78, 98, 118] {
            for line in which_key_rows(&entries, w, &cfg) {
                let text: String = line.spans.iter().map(|sp| sp.content.as_ref()).collect();
                assert!(display_width(&text) <= w, "w={w}: {text:?}");
            }
        }
        // Which-key states the tree model, not just "split",
        // and never a pane limit.
        assert!(
            entries.iter().any(|r| r[0] == "v / -" && r[1].contains("no limit")),
            "{entries:?}"
        );
        assert!(
            !entries.iter().any(|r| r[1].contains("panes max")),
            "{entries:?}"
        );
    }
    #[test]
    fn split_refusal_only_for_size_or_outside_tree() {
        // No pane-count limit (#293): splitting a 4-pane
        // tree again is fine at 100 cols; refusal is only
        // for a pane that cannot render at 8x4, a target
        // outside the tree, or no pane area — before
        // anything spawns, nothing hidden.
        let area = ratatui::layout::Rect::new(0, 0, 79, 28);
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Vertical, "t3");
        tree.split("t3", SplitDir::Horizontal, "t4");
        let app = App {
            selected: 3,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            ..Default::default()
        };
        assert_eq!(
            split_refusal(&app, "t4", SplitDir::Vertical, Some(area), true, "Ctrl+B"),
            None,
            "5th pane allowed"
        );
        // Tiny area: honest size refusal, configured prefix.
        let tiny = ratatui::layout::Rect::new(0, 0, 20, 10);
        let msg = split_refusal(&app, "t4", SplitDir::Vertical, Some(tiny), true, "Ctrl+A")
            .unwrap();
        assert!(msg.contains("too small to split"), "{msg}");
        assert!(msg.contains("Ctrl+A x"), "configured prefix named: {msg}");
        assert!(!msg.contains("panes max"), "{msg}");
        // Target outside the tree: refused, tree named.
        let msg = split_refusal(&app, "t9", SplitDir::Vertical, Some(area), true, "Ctrl+B")
            .unwrap();
        assert!(msg.contains("outside this tab's 4-pane tree"), "{msg}");
        // No pane area (mod fills main).
        let msg = split_refusal(&app, "t4", SplitDir::Vertical, None, true, "Ctrl+B").unwrap();
        assert!(msg.contains("no terminal pane area"), "{msg}");
        // Help states the tree model too.
        let cfg = config::Config::default();
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("split beside/below \u{b7} tree, no limit"), "{help}");
        assert!(!help.contains("2 panes max"), "{help}");
    }
    #[test]
    fn tab_label_follows_split_panes() {
        // The tab label follows the panes: `·Np` while
        // split, gone once the last split pane closes;
        // inactive tabs keep their own marker.
        let mut app = App::default();
        assert_eq!(tab_labels(&app), vec!["\u{256d} main \u{256e}".to_string()]);
        app.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        assert_eq!(
            tab_labels(&app),
            vec!["\u{256d} main\u{b7}2p \u{256e}".to_string()]
        );
        assert_eq!(app.tab_label(), "tab 1/1 main \u{b7} 2 panes");
        // Frame: the marker is in the drawn tab bar at 80 cols.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-split-label-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let cfg = config::Config::default();
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", &cfg, None, &LayoutState::from_cfg(&cfg), &mut overlay::OverlayStack::default(), None);
        })
        .unwrap();
        let buf = term.backend().buffer();
        let top: String = (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect();
        assert!(top.contains("lc\u{b7}2p"), "main folded anchored: {top:?}");
        // Closing the split removes the marker everywhere.
        app.split = None;
        assert_eq!(tab_labels(&app), vec!["\u{256d} main \u{256e}".to_string()]);
        assert_eq!(app.tab_label(), "tab 1/1 main");
        // Inactive tab with its own split keeps its marker.
        app.tabs.push(TabState::new("shell"));
        app.tabs[1].split = Some(PaneTree::pair("t1", SplitDir::Horizontal, "t2"));
        let labels = tab_labels(&app);
        assert!(!labels[0].contains("2p"), "{labels:?}");
        assert!(labels[1].contains("shell\u{b7}2p"), "{labels:?}");
    }
    use super::*;
    #[test]
    fn hc_request_allowlist_and_caps() {
        // Typed allowlist only; unverified/unknown rejected.
        for bad in [
            r#"{"method":"machine.exec","params":{}}"#,
            r#"{"method":"network.invite.create","params":{}}"#,
            r#"{"method":"terminal.send","params":{"terminal":"t1","text":"x"}}"#,
            r#"{"method":"terminal.run","params":{"argv":["sh"],"machine":"box"}}"#,
            r#"{"method":"terminal.run","params":{}}"#,
            r#"{"method":"terminal.run","params":{"argv":[],"line":"sh"}}"#,
            r#"{"method":"terminal.read","params":{"terminal":"t1","lines":1001}}"#,
            r#"{"method":"terminal.wait","params":{}}"#,
            r#"{"method":"terminal.list","params":{"extra":1}}"#,
        ] {
            assert!(validate_hc_request(bad).is_err(), "{bad}");
        }
        let (m, p, t) = validate_hc_request(
            r#"{"method":"terminal.run","params":{"argv":["sh","-c","true"],"labels":{"job":"x"}}}"#,
        )
        .unwrap();
        assert_eq!(m, "terminal.run");
        assert_eq!(p["argv"][0], "sh");
        assert_eq!(t, 15_000);
        // Timeout asks clamp to the per-method cap.
        let (_, _, t) = validate_hc_request(
            r#"{"method":"terminal.wait","params":{"terminal":"t1"},"timeout_ms":9999999}"#,
        )
        .unwrap();
        assert_eq!(t, 300_000);
        let (_, _, t) = validate_hc_request(
            r#"{"method":"terminal.read","params":{"terminal":"t1"},"timeout_ms":50}"#,
        )
        .unwrap();
        assert_eq!(t, 50);
        // Result size cap rejects, never truncates silently.
        let big = serde_json::json!({"text": "x".repeat(HC_RESULT_CAP)});
        assert!(cap_hc_result(&big).unwrap_err().contains("cap"));
        assert!(cap_hc_result(&serde_json::json!({"ok": true})).is_ok());
        // Demo execution rejects clearly.
        let job = HostRequestJob {
            target: RequestTarget::Dock { generation: 1 },
            request: ratatui_shell::HostRequest {
                id: 1,
                op: "hc".into(),
                params: r#"{"method":"terminal.list","params":{}}"#.into(),
            },
            socket: None,
            live: false,
            workdir: None,
            worktree_root: PathBuf::new(),
            llm_config_path: PathBuf::new(),
            hc_binary: None,
            checking: false,
        };
        assert!(execute_host_request(&job)
            .unwrap_err()
            .contains("not available in demo"));
        // Worktree op: same demo gate; unknown ops rejected.
        let wt_job = HostRequestJob {
            target: RequestTarget::Dock { generation: 1 },
            request: ratatui_shell::HostRequest {
                id: 2,
                op: "worktree".into(),
                params: r#"{"action":"list","params":{}}"#.into(),
            },
            socket: None,
            live: false,
            workdir: None,
            worktree_root: PathBuf::new(),
            llm_config_path: PathBuf::new(),
            hc_binary: None,
            checking: false,
        };
        assert!(execute_host_request(&wt_job)
            .unwrap_err()
            .contains("herdr.worktree is not available in demo"));
        let llm_job = HostRequestJob {
            request: ratatui_shell::HostRequest {
                id: 4,
                op: "llmComplete".into(),
                params: r#"{"params":{"prompt":"x"}}"#.into(),
            },
            ..wt_job.clone()
        };
        assert!(execute_host_request(&llm_job)
            .unwrap_err()
            .contains("herdr.llmComplete is not available in demo"));
        // Exec op: demo gate rejects and never spawns;
        // live runs argv-only and resolves the result JSON.
        let exec_job = HostRequestJob {
            request: ratatui_shell::HostRequest {
                id: 5,
                op: "exec".into(),
                params: r#"{"command":"echo","args":["hi;there"],"options":{"cwd":null,"on":null,"timeout":null}}"#.into(),
            },
            ..wt_job.clone()
        };
        assert!(execute_host_request(&exec_job)
            .unwrap_err()
            .contains("herdr.exec is not available in demo"));
        // Live echo is Unix-only here (Windows has no
        // echo.exe); the exec host tests cover the rest.
        #[cfg(unix)]
        {
            let exec_live = HostRequestJob {
                live: true,
                workdir: Some(std::env::temp_dir()),
                ..exec_job
            };
            let out = execute_host_request(&exec_live).unwrap();
            assert!(out.contains(r#""code":0"#), "{out}");
            assert!(out.contains("hi;there"), "{out}");
        }
        #[cfg(not(unix))]
        let _ = exec_job;
        let bad_job = HostRequestJob {
            request: ratatui_shell::HostRequest {
                id: 3,
                op: "bogus".into(),
                params: "{}".into(),
            },
            ..wt_job
        };
        assert!(execute_host_request(&bad_job)
            .unwrap_err()
            .contains("unknown host request op"));
    }

    #[test]
    fn notify_rate_limit_coalesces_and_osc9_sanitizes() {
        let mut limiter = NotifyLimiter::default();
        let t0 = std::time::Instant::now();
        assert_eq!(
            limiter.admit("done", "job 1", t0).as_deref(),
            Some("notify: done — job 1")
        );
        // Inside the window: coalesced, not shown.
        assert!(limiter
            .admit("done", "job 2", t0 + Duration::from_millis(100))
            .is_none());
        assert!(limiter
            .admit("done", "job 3", t0 + Duration::from_millis(200))
            .is_none());
        // After the window: shown with the coalesced count.
        assert_eq!(
            limiter
                .admit("done", "job 4", t0 + NOTIFY_WINDOW)
                .as_deref(),
            Some("notify: done — job 4 (+2 coalesced)")
        );
        // Mod text cannot inject escapes into OSC 9.
        let esc = osc9_notify("a\x1b]52;c;evil\x07", "b\nc");
        // Only our own ESC/BEL survive; the payload text is
        // inert inside the OSC 9 string.
        assert_eq!(esc.matches('\x1b').count(), 1, "{esc:?}");
        assert_eq!(esc.matches('\x07').count(), 2, "{esc:?}");
    }

    /// Mock hc socket through the real dispatcher: submit a
    /// typed request, worker executes rpc_call, result
    /// returns on mpsc tagged with the target generation.
    #[cfg(unix)]
    #[test]
    fn dispatcher_mock_hc_socket_round_trip() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir()
            .join(format!("rtui-dispatch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .unwrap();
        let path = dir.join("hc.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
            .unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let req: serde_json::Value =
                serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "terminal.list");
            writeln!(
                stream,
                "{}",
                serde_json::json!({"jsonrpc":"2.0","id":1,
                    "result":{"terminals":[{"address":"t1"}]}})
            )
            .unwrap();
        });
        let snap = hc::Snapshot {
            source: "hc connected (mock)".into(),
            live: true,
            terminals: Vec::new(),
            machines: Vec::new(),
            socket: Some(path),
            diagnostic: Vec::new(),
            hc_missing: false, stale: false,
        };
        let mut dispatcher = HostRequestDispatcher::new();
        dispatcher
            .submit(
                RequestTarget::Dock { generation: 7 },
                ratatui_shell::HostRequest {
                    id: 42,
                    op: "hc".into(),
                    params: r#"{"method":"terminal.list","params":{}}"#
                        .into(),
                },
                &snap,
                None,
                PathBuf::new(),
                PathBuf::new(),
                None,
            )
            .map_err(|_| "submit rejected")
            .unwrap();
        let deadline =
            std::time::Instant::now() + Duration::from_secs(5);
        let done = loop {
            let mut done = dispatcher.drain_done();
            if !done.is_empty() {
                break done.remove(0);
            }
            assert!(std::time::Instant::now() < deadline, "no result");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(done.id, 42);
        assert_eq!(
            done.target,
            RequestTarget::Dock { generation: 7 }
        );
        assert!(done.result.unwrap().contains("\"t1\""));
        assert_eq!(dispatcher.outstanding, 0);
        server.join().unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }


    #[test]
    fn keybinding_dispatch_consumes_key_83() {
        // #83: a dispatched binding consumes the key; only an
        // unbound key falls through to built-in/selection/Ctrl+C.
        use config::Action;
        let bindings: std::collections::BTreeMap<config::Chord, Action> = [
            ("alt-down", Action::SelectNext),
            ("alt-j", Action::SelectNext),
            ("q", Action::Help),
            ("enter", Action::Refresh),
            ("ctrl-c", Action::Help),
            ("prefix+]", Action::Mod("changelog_next".into())),
            ("prefix+j", Action::SelectNext),
            ("ctrl+b", Action::Help),
        ]
        .into_iter()
        .map(|(spec, a)| (config::parse_chord(spec).unwrap(), a))
        .collect();
        let lookup = |c: &config::Chord| bindings.get(c).cloned();
        let prefix = config::parse_chord("ctrl+b").unwrap();
        let resolve = |spec: &str, pending: bool, focused: bool| {
            resolve_key_dispatch(
                &config::parse_chord(spec).unwrap(),
                pending,
                focused,
                &prefix,
                true,
                lookup,
            )
        };
        // Guide examples: exactly one action, no fallthrough.
        assert_eq!(resolve("alt-down", false, false), KeyDispatch::Action(Action::SelectNext));
        assert_eq!(resolve("alt-j", false, false), KeyDispatch::Action(Action::SelectNext));
        assert_eq!(resolve("q", false, false), KeyDispatch::Action(Action::Help));
        assert_eq!(resolve("enter", false, false), KeyDispatch::Action(Action::Refresh));
        // Ctrl+C remap wins over selection-copy.
        assert_eq!(resolve("ctrl-c", false, false), KeyDispatch::Action(Action::Help));
        assert_eq!(resolve("ctrl-c", false, true), KeyDispatch::Action(Action::Help));
        // Prefix sequences consume, bound or not.
        assert!(matches!(resolve("]", true, false), KeyDispatch::Action(_)));
        assert_eq!(resolve("j", true, false), KeyDispatch::Action(Action::SelectNext));
        assert!(matches!(resolve("z", true, false), KeyDispatch::Consumed(_)));
        // Explicit binding for the prefix chord itself wins
        // over entering prefix mode.
        assert_eq!(resolve("ctrl+b", false, false), KeyDispatch::Action(Action::Help));
        // Prefix key with no explicit binding enters prefix mode.
        assert_eq!(
            resolve_key_dispatch(&prefix, false, false, &prefix, true, |_| None),
            KeyDispatch::Prefix
        );
        // Unbound keys fall through; plain typing while focused
        // is never stolen, ctrl/alt chords still dispatch.
        assert_eq!(resolve("j", false, false), KeyDispatch::Fallthrough);
        assert_eq!(resolve("q", false, true), KeyDispatch::Fallthrough);
        assert_eq!(resolve("alt-j", false, true), KeyDispatch::Action(Action::SelectNext));
        // Event chords normalize like specs: shifted glyph and
        // uppercase imply shift, with or without SHIFT reported.
        let ev = |code: KeyCode, mods: KeyModifiers| {
            chord_for_key(&crossterm::event::KeyEvent::new(code, mods)).unwrap()
        };
        assert_eq!(
            ev(KeyCode::Char('}'), KeyModifiers::NONE),
            config::parse_chord("shift-]").unwrap()
        );
        assert_eq!(
            ev(KeyCode::Char('?'), KeyModifiers::SHIFT),
            config::parse_chord("prefix+?").map(|mut c| { c.prefix = false; c }).unwrap()
        );
        assert_eq!(
            ev(KeyCode::Char('Q'), KeyModifiers::SHIFT),
            config::parse_chord("shift-q").unwrap()
        );
        assert_eq!(
            ev(KeyCode::Down, KeyModifiers::ALT),
            config::parse_chord("alt-down").unwrap()
        );
    }

    #[test]
    fn focus_locked_dispatch_163() {
        // Start Focus = Pane with a terminal, Sidebar without.
        let mut app = App::default();
        app.start_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.start_focus(true, 0);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        app.start_focus(false, 0);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        // Spatial hjkl, right dock (#195):
        // Sidebar | Pane | Mod.
        let mut app = App::default();
        app.start_focus(true, 3);
        assert!(app.focus_spatial(FocusDir::Right, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Mod);
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert!(!app.focus_spatial(FocusDir::Left, true, 3, ModDock::Right));
        assert!(app.focus_spatial(FocusDir::Right, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        // No mod dock: Sidebar <-> Pane only, Mod unreachable.
        assert!(!app.focus_spatial(FocusDir::Right, true, 3, ModDock::Hidden));
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Hidden));
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        // Bottom dock: Pane Down -> Mod, Mod Up -> Pane.
        app.focus_pane = FocusPane::Pane;
        assert!(app.focus_spatial(FocusDir::Down, true, 3, ModDock::Bottom));
        assert_eq!(app.focus_pane, FocusPane::Mod);
        assert!(app.focus_spatial(FocusDir::Up, true, 3, ModDock::Bottom));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        // Lock: essential Ctrl+g only, single chord.
        assert_eq!(
            config::essential_lock_action(&config::parse_chord("ctrl+g").unwrap()),
            Some(config::Action::LockedToggle)
        );
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+g").unwrap(), true, &Default::default()),
            None
        );
        // prefix+prefix = SendPrefix; prefix+Esc with no
        // binding cancels; unknown prefix key is consumed.
        let prefix = config::parse_chord("ctrl+b").unwrap();
        assert_eq!(
            resolve_key_dispatch(&prefix, true, true, &prefix, true, |_| None),
            KeyDispatch::Action(config::Action::SendPrefix)
        );
        let esc = config::parse_chord("esc").unwrap();
        assert_eq!(
            resolve_key_dispatch(&esc, true, true, &prefix, true, |_| None),
            KeyDispatch::PrefixCancel
        );
        let z = config::parse_chord("z").unwrap();
        assert!(matches!(
            resolve_key_dispatch(&z, true, true, &prefix, true, |_| None),
            KeyDispatch::Consumed(_)
        ));
        // Core lookup beats a mod binding for the same chord:
        // prefix+tab is FocusNext, not mod select_next.
        let tab = config::parse_chord("tab").unwrap();
        let core = |c: &config::Chord| {
            config::builtin_prefix_action(c, true, &Default::default())
        };
        assert_eq!(
            resolve_key_dispatch(&tab, true, true, &prefix, true, core),
            KeyDispatch::Action(config::Action::FocusNext)
        );
    }

    #[test]
    fn input_draft_per_terminal_104() {
        // #104: a draft typed for one terminal must never be submitted
        // to another; switching away stashes it, switching back
        // restores it (with its cursor).
        let snap = hc::demo_snapshot("test");
        assert!(snap.terminals.len() >= 2);
        let mut app = App::default();
        app.selected = 0;
        app.sync_input_draft(&snap);
        assert!(app.focus(snap.terminals.len()));
        app.input = "echo for t1".into();
        app.input_cursor = app.input.chars().count();
        // Selection moves to the second terminal (click / j / refresh):
        // the t1 draft is stashed, t2 starts empty, Enter sends nothing.
        app.selected = 1;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "");
        assert_eq!(app.submit(), Some(String::new()));
        app.input = "ls".into();
        app.input_cursor = 2;
        // Back to t1: its own draft and cursor return, not t2's.
        app.selected = 0;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "echo for t1");
        assert_eq!(app.input_cursor, "echo for t1".chars().count());
        // t2 kept its own draft, and submitting it sends only that.
        app.selected = 1;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "ls");
        assert_eq!(app.submit().as_deref(), Some("ls"));
        // A submitted draft does not resurrect on switching back.
        app.selected = 0;
        app.sync_input_draft(&snap);
        app.selected = 1;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "");
    }

    #[test]
    fn esc_clears_sidebar_filter_151() {
        // #151/#349: sidebar Esc clears machine focus +
        // active space instead of quitting; no-op when
        // neither is set. Focus folds unfold too.
        let mut app = App::default();
        assert!(!app.clear_sidebar_filter());
        app.machine_focus = true;
        app.folded_machines.insert("box".into());
        app.active_space = Some(SpaceId::new("local", "ws-1"));
        assert!(app.clear_sidebar_filter());
        assert!(!app.machine_focus);
        assert!(app.folded_machines.is_empty());
        assert_eq!(app.active_space, None);
        assert!(!app.clear_sidebar_filter(), "second Esc is a no-op");
    }

    #[test]
    fn paste_inserts_text_never_keys_84() {
        // #84: pasted newlines/tabs must not submit, steal
        // focus, or move selection — text lands in the line.
        let mut app = App::default();
        // Unfocused: refused, nothing inserted.
        assert_eq!(app.paste("echo first\necho second\tmore\n"), (0, false));
        assert!(app.input.is_empty());
        assert!(app.focus(3));
        let (n, truncated) = app.paste("echo first\necho second\tmore\n");
        assert!(!truncated);
        assert_eq!(app.input, "echo first echo second more ");
        assert_eq!(n, app.input.chars().count());
        assert_eq!(app.input_cursor, n);
        assert!(app.focused(), "paste does not change focus");
        assert_eq!(app.selected, 0, "paste does not move selection");
        // Control chars (ESC etc.) are dropped, not executed.
        app.kill_line();
        app.paste("a\u{1b}[31mb\u{7}c");
        assert_eq!(app.input, "a[31mbc");
        // Insert at cursor, mid-line.
        app.cursor_home();
        app.move_cursor(1);
        app.paste("XY");
        assert_eq!(app.input, "aXY[31mbc");
        // Paste bomb is capped and reported truncated.
        app.kill_line();
        let (n, truncated) = app.paste(&"x".repeat(20_000));
        assert!(truncated);
        assert_eq!(n, 16_384);
        assert_eq!(app.input.chars().count(), 16_384);
    }

    #[test]
    fn terminal_guard_restores_once_84() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        fn count() {
            CALLS.fetch_add(1, Ordering::SeqCst);
        }
        // Normal path: explicit restore, drop is a no-op.
        let mut guard = TerminalGuard { restore: count, armed: true };
        guard.restore_now();
        guard.restore_now();
        drop(guard);
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        // Partial setup / panic unwind: drop alone restores.
        let result: Result<(), String> = (|| {
            let _guard = TerminalGuard { restore: count, armed: true };
            Err("setup failed after alternate screen".to_string())
        })();
        assert!(result.is_err());
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        // restore_terminal with nothing active is a no-op
        // (panic hook + guard both attempt; first wins).
        TERMINAL_ACTIVE.store(false, Ordering::SeqCst);
        restore_terminal();
        assert!(!TERMINAL_ACTIVE.load(Ordering::SeqCst));
    }

    #[test]
    fn bad_color_never_panics_84() {
        assert_eq!(color("#12345é"), Color::Reset);
        assert_eq!(color("red"), Color::Reset);
        assert_eq!(color("#39ff14"), Color::Rgb(0x39, 0xff, 0x14));
    }

    fn entry(label: &str, address: &str) -> hc::Entry {
        hc::Entry {
            label: label.into(),
            detail: String::new(),
            address: address.into(),
            output: Vec::new(),
            cwd: None,
            status: None,
            machine: None,
            space: None,
        read_error: None,
        }
    }

    #[test]
    fn pin_tab_toggle_unavailable_restore_persist() {
        // Slice 2: pin = tab machine·name,
        // unpin = close tab, pane gone = tab stays
        // unavailable, restore + settings round-trip.
        let mut a1 = entry("t1 a1", "t1");
        a1.cwd = Some("/work/alpha".into());
        a1.status = Some("blocked".into());
        let mut b1 = entry("box/t9 claude", "box/t9");
        b1.machine = Some("box".into());
        b1.space = Some("api".into());
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![a1, b1], machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let mut app = App::default();
        app.selected = 1;
        let msg = app.toggle_pin(&snap);
        assert!(msg.contains("box\u{b7}claude") && !msg.contains("\u{2691}"), "{msg}");
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 0);
        assert_eq!(app.tabs[0].name, "box\u{b7}claude");
        assert!(app.pin_unavailable(&snap).is_none());
        // Pane gone: tab stays, unavailable, not dropped.
        let gone = hc::Snapshot { terminals: vec![snap.terminals[0].clone()], ..snap.clone() };
        let un = app.pin_unavailable(&gone).expect("unavailable pin");
        assert_eq!(un.machine, "box");
        assert_eq!(app.tabs.len(), 2, "never silently dropped");
        // Unavailable: no typing target. Selection still
        // indexes the fallback terminal, but attach /
        // draft / program keys must not go to it.
        app.clamp(gone.terminals.len());
        assert_eq!(gone.terminals[app.selected].address, "t1");
        assert_eq!(app.selected_address(&gone), None);
        let (tx, _rx) = std::sync::mpsc::channel();
        let msg = dispatch_program_keys(&gone, &app, vec!["enter".into()], &tx);
        assert!(
            msg.contains("box\u{b7}claude unavailable")
                && msg.contains("not delivered"),
            "{msg}"
        );
        // Saving the tab keeps the pin identity address.
        app.save_tab(&gone);
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("box/t9"));
        assert_eq!(app.pinned_tabs()[0].address, "box/t9");
        // Returns: reconnects by address.
        assert!(app.pin_unavailable(&snap).is_none());
        // Already pinned from main switches, no duplicate.
        assert!(app.switch_tab(1, &snap));
        app.selected = 1;
        assert!(app.toggle_pin(&snap).contains("already pinned"));
        assert_eq!(app.tabs.len(), 2);
        // Unpin = close tab; terminal untouched in snap.
        assert!(app.toggle_pin(&snap).contains("unpinned"));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(snap.terminals.len(), 2);
        // Persistence round-trip through settings file.
        app.selected = 0;
        app.toggle_pin(&snap);
        let dir = std::env::temp_dir().join(format!("herdr-pin-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{\"sidebar_width\": 24}\n").unwrap();
        let cfg = config::Config { persist_path: Some(path.clone()), ..Default::default() };
        cfg.persist_pinned_tabs(&app.pinned_tabs()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"pinned_tabs\"") && text.contains("\"alpha\"") && text.contains("24"), "{text}");
        // Restore (always on, no gate): pinned tab back.
        let mut cfg2 = config::Config::default();
        cfg2.pinned_tabs = app.pinned_tabs();
        let mut app2 = App::default();
        app2.restore_pins(&cfg2);
        assert_eq!(app2.tabs.len(), 2);
        assert_eq!(app2.tabs[0].name, "local\u{b7}a1");
        assert_eq!(app2.active_tab, 1, "main stays active");
        // Chord: prefix+Shift+p, plain prefix+p untouched.
        let chord = config::parse_chord("prefix+shift+p").unwrap();
        assert_eq!(
            config::builtin_prefix_action(&chord, true, &Default::default()),
            Some(config::Action::PinToggle)
        );
        assert_eq!(config::action_for_command("pin.toggle"), config::Action::PinToggle);
        // Drawn unavailable frame: pill + pane title name
        // the pin, never the fallback terminal.
        let mut app3 = App::default();
        app3.selected = 1;
        app3.toggle_pin(&snap);
        app3.focus_pane = FocusPane::Pane;
        let cfg3 = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg3);
        let mod_path = std::env::temp_dir()
            .join(format!("herdr-rtui-pin-test-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            draw(
                f, &gone, &watcher, &mut hitboxes, None, &app3,
                "events: live", &cfg3, None, &layout,
                &mut overlay::OverlayStack::default(), None,
            );
        })
        .unwrap();
        let buf = term.backend().buffer();
        let rows: Vec<String> = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        let all = rows.join("\n");
        assert!(
            all.contains("box\u{b7}claude \u{2014} unavailable") && !all.contains("\u{2691}"),
            "pane title names pin:\n{all}"
        );
        let status = rows.last().unwrap();
        assert!(
            status.contains("unavailable") && !status.contains("Pane t1"),
            "pill names pin, not fallback: {status:?}"
        );
    }

    #[test]
    fn pin_highlight_follows_pane_short_inactive_no_flag() {
        // Refs #402: selecting a non-pin pane while on
        // the pinned tab moves active/highlight to main;
        // inactive pin is short initials, dim (no tint
        // that reads as a second highlight),
        // no fill; flag only on current pane header;
        // hover names full.
        let mut a1 = entry("t1 claude", "t1");
        a1.cwd = Some("/work/alpha".into());
        let mut b1 = entry("t2 codex", "t2");
        b1.cwd = Some("/work/beta".into());
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![a1, b1], machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mod_path = std::env::temp_dir()
            .join(format!("herdr-rtui-pin402-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let draw_buf = |app: &App| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                draw(
                    f, &snap, &watcher, &mut hitboxes, None, app,
                    "events: live", &cfg, None, &layout,
                    &mut overlay::OverlayStack::default(), None,
                );
            })
            .unwrap();
            term.backend().buffer().clone()
        };
        let row0 = |buf: &ratatui::buffer::Buffer| -> String {
            (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect()
        };
        let mut app = App::default();
        app.selected = 0;
        app.toggle_pin(&snap);
        assert_eq!(app.active_tab, 0);
        let buf = draw_buf(&app);
        let top = row0(&buf);
        assert!(top.contains("1 local\u{b7}claude"), "focused full: {top:?}");
        assert!(!top.contains('\u{2691}'), "no flag: {top:?}");
        let pin_x = top[..top.find("local").unwrap()].chars().count() as u16;
        let fill = buf[(pin_x, 0)].bg;
        assert_ne!(fill, color(&cfg.palette.chrome), "focused pin filled");
        // Switch to non-pin pane (sidebar j): highlight moves.
        app.selected = 1;
        assert!(app.sync_pin_tab_selection(&snap));
        assert_eq!(app.active_tab, 1, "main active again");
        assert_eq!(snap.terminals[app.selected].address, "t2");
        let buf = draw_buf(&app);
        let top = row0(&buf);
        assert!(top.contains("\u{256d} local\u{b7}codex"), "main full host pane no number: {top:?}");
        assert!(top.contains("1lc"), "inactive folded 1lc: {top:?}");
        assert!(!top.contains("local\u{b7}claude"), "full only focused/hover: {top:?}");
        let all: String = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(all.matches('\u{2691}').count(), 1, "flag current pane only:\n{all}");
        let short_x = top[..top.find("1lc").unwrap()].chars().count() as u16;
        // Host group fill, muted while folded (focused
        // full fill wins); text readable on it.
        let host = color(&machine_color_hex("local", &cfg).unwrap());
        let muted = blend_color(host, color(&cfg.palette.chrome), 0.45);
        assert_eq!(buf[(short_x, 0)].bg, muted, "folded host fill muted");
        assert_eq!(buf[(short_x + 1, 0)].bg, muted, "host char on host fill");
        assert_eq!(buf[(short_x, 0)].fg, fg_on(muted), "readable on fill");
        let main_x = top[..top.find("codex").unwrap()].chars().count() as u16;
        assert_ne!(buf[(main_x, 0)].bg, color(&cfg.palette.chrome), "main filled");
        // Hover target over short pin names the full pin.
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout,
        );
        let hover = targets
            .iter()
            .find(|t| t.kind == ChromeKind::PinTab(0))
            .expect("pin hover target");
        assert_eq!(hover.label, "local\u{b7}claude");
        assert!(short_x >= hover.x && short_x < hover.x + hover.w);
        // Flag target only on the current/focused pane.
        assert_eq!(
            targets.iter().filter(|t| matches!(t.kind, ChromeKind::PinPane(_))).count(),
            1
        );
        assert!(targets.iter().any(|t| t.kind == ChromeKind::PinPane(app.selected)));
        // Space switch first (sets active_space=alpha),
        // then pin, then select beta pane: shown space
        // and main fill must follow to beta, not keep
        // the old pin space identity (refs #402 reopen).
        let mut app4 = App::default();
        app4.sync_active_space(&snap);
        assert_eq!(
            app4.select_space(&snap, &SpaceId::new("local", "alpha")),
            Some(SpaceId::new("local", "alpha"))
        );
        app4.sync_active_space(&snap);
        app4.toggle_pin(&snap);
        assert_eq!(app4.active_tab, 0);
        app4.selected = 1;
        assert!(app4.sync_pin_tab_selection(&snap));
        app4.sync_active_space(&snap);
        assert_eq!(app4.active_tab, 1);
        assert_eq!(
            app4.shown_space(&snap),
            Some(SpaceId::new("local", "beta")),
            "shown space follows pane, not old pin space"
        );
        let buf = draw_buf(&app4);
        let top = row0(&buf);
        let main_x = top[..top.find("codex").unwrap()].chars().count() as u16;
        let host_fill = color(&machine_color_hex("local", &cfg).unwrap());
        assert_eq!(buf[(main_x, 0)].bg, host_fill, "main fill is host colour");
        // Empty space stays shown (selection unchanged).
        let mut app5 = App::default();
        app5.sync_active_space(&snap);
        app5.active_space = Some(SpaceId::new("local", "empty"));
        app5.sync_active_space(&snap);
        assert_eq!(
            app5.shown_space(&snap),
            Some(SpaceId::new("local", "empty"))
        );
        // Unavailable pin: merely viewing it stays (the
        // selection index is only a fallback), but
        // selecting another pane leaves it — the #403
        // early-return trapped the highlight there.
        let mut c1 = entry("t3 shell", "t3");
        c1.cwd = Some("/work/gamma".into());
        let gone = hc::Snapshot {
            terminals: vec![snap.terminals[1].clone(), c1],
            ..snap.clone()
        };
        assert!(app.switch_tab(0, &gone));
        assert!(app.pin_unavailable(&gone).is_some());
        assert!(!app.sync_pin_tab_selection(&gone), "viewing stays");
        assert_eq!(app.active_tab, 0);
        // j/k / sidebar / Alt jump to another pane: leave.
        let fallback = gone.terminals[app.selected].address.clone();
        app.selected = usize::from(app.selected == 0);
        assert!(app.sync_pin_tab_selection(&gone), "selecting other leaves");
        assert_eq!(app.active_tab, 1, "main active, pin not highlighted");
        assert_ne!(gone.terminals[app.selected].address, fallback);
        // Explicit pick of the fallback pane itself leaves too.
        assert!(app.switch_tab(0, &gone));
        assert!(!app.sync_pin_tab_selection(&gone), "viewing stays again");
        assert!(app.force_leave_pin_tab(&gone), "explicit pick leaves");
        assert_eq!(app.active_tab, 1);
    }


    #[test]
    fn pin_order_pins_others_main_fold_by_focus() {
        let mut a1 = entry("t1 claude", "t1");
        a1.cwd = Some("/work/alpha".into());
        let mut b1 = entry("t2 codex", "t2");
        b1.cwd = Some("/work/beta".into());
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![a1, b1], machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let cfg = config::Config {
            pinned_tabs: vec![config::PinnedTab {
                machine: "local".into(), space: "alpha".into(),
                address: "t1".into(), name: "claude".into(),
            }],
            ..Default::default()
        };
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.restore_pins(&cfg);
        // Pins left, other tabs, main anchored right
        // unnumbered; pin=1 (Alt+1), main active.
        assert!(app.tabs[0].pin.is_some());
        assert_eq!(app.tabs[1].name, "main");
        assert_eq!(app.active_tab, 1);
        let labels = tab_labels_snap(&app, Some(&snap));
        assert_eq!(labels[0], "1lc", "{labels:?}");
        assert_eq!(labels[1], "lc", "main folded no number: {labels:?}");
        assert_eq!(tab_index_for_number(&app, 0), Some(0), "Alt+1 pin");
        assert_eq!(tab_index_for_number(&app, 1), None, "main unnumbered");
        let regions = tab_regions_snap(100, &app, 2, Some(&snap));
        assert_eq!(regions[1], (95, 97, 1), "main anchored beside marker: {regions:?}");
        // Other tabs go between pins and main.
        app.new_tab("shell", &snap);
        assert_eq!(
            app.tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            vec!["local\u{b7}claude", "shell", "main"]
        );
        assert_eq!(app.active_tab, 1, "new tab active at its number");
        assert!(app.switch_tab(2, &snap));
        // No close x on folded pin or folded main
        // (sidebar focus); focused main keeps x.
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert!(!targets.iter().any(|t| t.kind == ChromeKind::CloseTab(2)));
        assert!(!targets.iter().any(|t| t.kind == ChromeKind::CloseTab(0)));
        app.focus_pane = FocusPane::Pane;
        let labels = tab_labels_snap(&app, Some(&snap));
        assert!(labels[2].contains("\u{256d} local\u{b7}claude"), "main full no number: {labels:?}");
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert!(targets.iter().any(|t| t.kind == ChromeKind::CloseTab(2)));
        // Focus pin tab + pane: full label.
        assert!(app.switch_tab(0, &snap));
        app.focus_pane = FocusPane::Pane;
        app.selected = 0;
        let labels = tab_labels_snap(&app, Some(&snap));
        assert!(labels[0].contains("1 local\u{b7}claude"), "{labels:?}");
        // Sidebar focus: folded again, still active tab.
        app.focus_pane = FocusPane::Sidebar;
        let labels = tab_labels_snap(&app, Some(&snap));
        assert_eq!(labels[0], "1lc", "{labels:?}");
        // Host char identity colour in drawn frame.
        let mod_path = std::env::temp_dir()
            .join(format!("herdr-rtui-pinleft-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term = Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| { draw(f, &snap, &watcher, &mut hitboxes, None, &app,
            "events: live", &cfg, None, &layout,
            &mut overlay::OverlayStack::default(), None); }).unwrap();
        let buf = term.backend().buffer().clone();
        let top: String = (0..100).map(|x| buf[(x, 0)].symbol()).collect();
        let host_x = top[..top.find("1lc").unwrap()].chars().count() as u16 + 1;
        let host = color(&machine_color_hex("local", &cfg).unwrap());
        // Active-but-folded (sidebar focus): full host
        // fill; inactive folded is the muted blend.
        assert_eq!(buf[(host_x, 0)].bg, host, "active folded host fill: {top:?}");
        assert_eq!(buf[(host_x, 0)].fg, fg_on(host), "readable on fill");
        // Machine-qualify: remote pin t1 != local t1.
        let pin = config::PinnedTab { machine: "box".into(), space: "alpha".into(),
            address: "t1".into(), name: "claude".into() };
        assert!(!app.pin_matches(&snap, &pin, &snap.terminals[0]));
        // Machine switch: Alt+Shift+number parsing +
        // j/k cycle only that machine's panes (wrap).
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        assert_eq!(alt_shift_digit(&KeyEvent::new(KeyCode::Char('!'), KeyModifiers::ALT)), Some(0));
        assert_eq!(alt_shift_digit(&KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT | KeyModifiers::SHIFT)), Some(1));
        assert_eq!(alt_shift_digit(&KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT)), None);
        assert_eq!(alt_digit(&KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT)), Some(0));
        assert_eq!(alt_digit(&KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT | KeyModifiers::SHIFT)), None);
        let mut remote = entry("t3 shell", "box/t3");
        remote.machine = Some("box".into());
        let snap2 = hc::Snapshot { terminals: vec![
            snap.terminals[0].clone(), snap.terminals[1].clone(), remote],
            ..snap.clone() };
        assert_eq!(app.switch_machine(&snap2, 1).as_deref(), Some("box"));
        assert_eq!(app.selected, 2);
        assert!(app.cycle_machine_pane(&snap2, true));
        assert_eq!(app.selected, 2, "only box panes cycle");
        assert_eq!(app.switch_machine(&snap2, 0).as_deref(), Some("local"));
        assert_eq!(app.selected, 0);
        assert!(app.cycle_machine_pane(&snap2, true));
        assert_eq!(app.selected, 1);
        assert!(app.cycle_machine_pane(&snap2, true));
        assert_eq!(app.selected, 0, "wraps within local");
        assert!(app.cycle_machine_pane(&snap2, false));
        assert_eq!(app.selected, 1);
        // Flag only on current/focused pane header.
        app.focus_pane = FocusPane::Pane;
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert_eq!(targets.iter().filter(|t| matches!(t.kind, ChromeKind::PinPane(_))).count(), 1);
        assert!(targets.iter().any(|t| t.kind == ChromeKind::PinPane(app.selected)));
        app.focus_pane = FocusPane::Sidebar;
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert!(!targets.iter().any(|t| matches!(t.kind, ChromeKind::PinPane(_))));
    }

    #[test]
    fn read_failure_keeps_last_good_74() {
        let mut t = entry("t3 opencode", "t3");
        assert!(apply_read_result(&mut t, Ok(vec!["agent screen".into()])));
        assert_eq!(t.output, vec!["agent screen"]);
        assert!(t.read_error.is_none());
        // EAGAIN/timeout: screen kept, error surfaced.
        assert!(apply_read_result(
            &mut t,
            Err("terminal.read: reply timed out".into())
        ));
        assert_eq!(t.output, vec!["agent screen"], "never blanked");
        assert!(t.read_error.as_deref().unwrap().contains("timed out"));
        // Empty alt-screen read: also kept.
        assert!(apply_read_result(&mut t, Ok(vec![])));
        assert_eq!(t.output, vec!["agent screen"]);
        assert!(t.read_error.as_deref().unwrap().contains("alt-screen"));
        // Recovery clears the error.
        assert!(apply_read_result(&mut t, Ok(vec!["new screen".into()])));
        assert_eq!(t.output, vec!["new screen"]);
        assert!(t.read_error.is_none());
        // No last good: placeholder, not blank.
        let mut t = entry("t1", "t1");
        apply_read_result(&mut t, Err("boom".into()));
        assert!(t.output[0].contains("terminal.read failed: boom"));
        let mut t = entry("t1", "t1");
        apply_read_result(&mut t, Ok(vec![]));
        assert!(t.output[0].contains("empty screen"));
        // Backoff: 1s, then doubling capped at 8s.
        assert_eq!(read_poll_delay(0), Duration::from_secs(1));
        assert_eq!(read_poll_delay(1), Duration::from_secs(2));
        assert_eq!(read_poll_delay(2), Duration::from_secs(4));
        assert_eq!(read_poll_delay(9), Duration::from_secs(8));
    }

    #[test]
    fn machine_select_filter_detail_71() {
        // #71/#349: hierarchy nodes local-first (local
        // synthesized, terminal-derived/listed after),
        // m cycles, f focuses by folding other machines.
        let mut remote = entry("box/t3 opencode", "box/t3");
        remote.machine = Some("box".into());
        remote.status = Some("working".into());
        let mut boxm = entry("box", "box");
        boxm.detail = "connected".into();
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![entry("t1 shell", "t1"), remote],
            machines: vec![boxm, entry("laptop", "laptop")],
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false, stale: false,
        };
        let nodes = machine_nodes(&snap);
        assert_eq!(
            nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            vec!["local", "box", "laptop"],
            "local first even when hc lists only remotes"
        );
        assert_eq!(
            nodes[0].terminals, 1,
            "unknown-machine terminal under local"
        );
        assert_eq!(nodes[2].terminals, 0, "empty machine still shown");
        let mut app = App::default();
        assert_eq!(app.visible_terminals(&snap), vec![0, 1]);
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine, Some(0));
        assert_eq!(app.selected_machine_key(&snap).as_deref(), Some("local"));
        assert!(app
            .machine_detail(&snap)
            .unwrap()
            .contains("not in machine.list"));
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine_key(&snap).as_deref(), Some("box"));
        assert_eq!(
            app.machine_detail(&snap).as_deref(),
            Some("connected \u{b7} 1 terminal")
        );
        // Focus: other machines fold, only box panes show;
        // j/k stay inside the unfolded machine.
        assert_eq!(app.toggle_machine_focus(&snap), Some(true));
        assert_eq!(app.visible_terminals(&snap), vec![1]);
        app.selected = 0;
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 1);
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 1, "clamps inside focused machine");
        let rows = sidebar_rows(&snap, &app);
        assert!(
            rows.contains(&SidebarRow::Machine(0)),
            "folded local row stays"
        );
        assert!(rows.contains(&SidebarRow::Terminal(1)));
        assert!(!rows.contains(&SidebarRow::Terminal(0)));
        assert!(rows.contains(&SidebarRow::MachineDetail));
        // f again unfolds all; m cycles then clears.
        assert_eq!(app.toggle_machine_focus(&snap), Some(false));
        assert_eq!(app.visible_terminals(&snap), vec![0, 1]);
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine, Some(2));
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine, None);
        assert!(!app.machine_focus);
    }

    #[test]
    fn spaces_sidebar_group_switch_filter_110() {
        // #110/#349: machine -> spaces -> panes hierarchy;
        // local synthesized when machine.list has only the
        // demo local entry / is empty.
        let snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        let spaces = app.spaces(&snap);
        assert_eq!(spaces.len(), 2);
        assert_eq!(spaces[0].id, SpaceId::new("local", "herdr-rtui"));
        assert_eq!(spaces[0].terminals, 2);
        assert_eq!(spaces[0].status.as_deref(), Some("blocked"));
        assert_eq!(spaces[1].name, "scratch");
        assert_eq!(app.visible_terminals(&snap), vec![0, 1, 2]);
        assert_eq!(
            app.shown_space(&snap),
            Some(SpaceId::new("local", "herdr-rtui"))
        );
        let rows = sidebar_rows(&snap, &app);
        assert_eq!(
            rows,
            vec![
                SidebarRow::Machine(0),
                SidebarRow::Space(0),
                SidebarRow::Terminal(0),
                SidebarRow::Terminal(1),
                SidebarRow::Space(1),
                SidebarRow::Terminal(2),
            ],
            "machine > spaces > panes, no flat sections"
        );
        // Switch space: select its first terminal; every
        // pane stays listed under its space.
        assert_eq!(
            app.cycle_space(&snap, true),
            Some(SpaceId::new("local", "scratch"))
        );
        assert_eq!(app.visible_terminals(&snap), vec![0, 1, 2]);
        assert_eq!(app.selected, 2);
        assert_eq!(
            app.cycle_space(&snap, true),
            Some(SpaceId::new("local", "herdr-rtui"))
        );
        assert_eq!(app.selected, 0);
        // cwd folder grouping when the record has no space.
        let mut t = entry("t9 shell", "t9");
        t.cwd = Some("/home/u/projects/api".into());
        assert_eq!(terminal_space(&t), "api");
        t.cwd = None;
        assert_eq!(terminal_space(&t), "main");
        // No machines reported: local node synthesized,
        // hierarchy intact (never a flat/none section).
        let mut bare = snap.clone();
        bare.machines.clear();
        let nodes = machine_nodes(&bare);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].label, "local");
        assert_eq!(nodes[0].entry, None);
        assert_eq!(sidebar_rows(&bare, &app)[0], SidebarRow::Machine(0));
        // No terminals at all: local > main (0) placeholder.
        let mut empty = bare.clone();
        empty.terminals.clear();
        assert_eq!(
            sidebar_rows(&empty, &app),
            vec![
                SidebarRow::Machine(0),
                SidebarRow::Space(0),
                SidebarRow::Empty(4),
            ]
        );
        // #108: 30 terminals in a short sidebar: rows window to
        // the height and the selected row stays visible.
        let many: Vec<SidebarRow> = (0..30).map(SidebarRow::Terminal).collect();
        app.selected = 29;
        let window = sidebar_window(&many, &app, 10);
        assert_eq!(window.len(), 10);
        assert!(window.contains(&SidebarRow::Terminal(29)), "{window:?}");
        app.selected = 0;
        assert_eq!(sidebar_window(&many, &app, 10)[0], SidebarRow::Terminal(0));
        app.selected = 15;
        let window = sidebar_window(&many, &app, 10);
        assert!(window.contains(&SidebarRow::Terminal(15)), "{window:?}");
        assert_eq!(sidebar_window(&many, &app, 40).len(), 30);
        assert!(sidebar_window(&many, &app, 0).is_empty());
        let mut rows = many.clone();
        rows.push(SidebarRow::Machine(0));
        app.selected_machine = Some(0);
        let window = sidebar_window(&rows, &app, 10);
        assert!(window.contains(&SidebarRow::Machine(0)), "{window:?}");
        app.selected_machine = None;
    }

    #[test]
    fn sidebar_space_fold_rows_visible_and_hl_311() {
        // refs #311 A/B + h/l: folded space keeps its row
        // (count/status in draw), terminal rows hidden,
        // j/k skips them, selection inside a folded space
        // steps to the nearest visible neighbour.
        let snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        assert_eq!(
            app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch")),
            Some((1, true))
        );
        assert!(app.is_folded(&SpaceId::new("local", "scratch")));
        let rows = sidebar_rows(&snap, &app);
        assert!(rows.contains(&SidebarRow::Space(1)));
        assert!(!rows.contains(&SidebarRow::Terminal(2)), "{rows:?}");
        assert_eq!(app.visible_terminals(&snap), vec![0, 1]);
        // j from t2 (index 1) cannot enter folded scratch.
        app.selected = 1;
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 1);
        // Marker toggle back: no switch, selection kept.
        assert_eq!(
            app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch")),
            Some((1, false))
        );
        assert_eq!(app.selected, 1);
        assert_eq!(app.visible_terminals(&snap), vec![0, 1, 2]);
        // h folds the selected terminal's space; the pane
        // selection stays, j steps out to the next visible.
        app.selected = 2;
        let (id, count, folded, changed) = app.set_selected_space_fold(&snap, true).unwrap();
        assert_eq!(
            (id.name.as_str(), count, folded, changed),
            ("scratch", 1, true, true)
        );
        assert_eq!(app.selected, 2, "folding keeps selection/pane");
        app.select_visible(&snap, false);
        assert_eq!(app.selected, 1, "k from folded space -> nearest visible");
        // Folded first space: k clamps, j skips to scratch
        // (unfold scratch first — with every space folded
        // j/k correctly does nothing).
        app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch"));
        app.selected = 0;
        app.toggle_space_fold(&snap, &SpaceId::new("local", "herdr-rtui"));
        app.select_visible(&snap, false);
        assert_eq!(app.selected, 0, "k at folded top clamps");
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 2, "j skips both folded terminals");
        app.toggle_space_fold(&snap, &SpaceId::new("local", "herdr-rtui"));
        app.selected = 1;
        // l unfolds (selected now in herdr-rtui: fold+unfold it).
        app.set_selected_space_fold(&snap, true);
        let (_, _, folded, changed) =
            app.set_selected_space_fold(&snap, false).unwrap();
        assert!(!folded && changed);
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        // Switching to a folded space unfolds it.
        app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch"));
        assert!(app.is_folded(&SpaceId::new("local", "scratch")));
        assert_eq!(
            app.select_space(&snap, &SpaceId::new("local", "scratch"))
                .map(|id| id.name)
                .as_deref(),
            Some("scratch")
        );
        assert!(!app.is_folded(&SpaceId::new("local", "scratch")));
        assert_eq!(app.selected, 2);
    }

    #[test]
    fn sidebar_space_click_marker_vs_name_311() {
        // refs #311 A: marker zone = first two inner cells;
        // B: name click folds the shown space, switches to
        // (and unfolds) any other.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let rows = [SidebarRow::Space(0), SidebarRow::Terminal(0), SidebarRow::Space(1)];
        let y = geo.sidebar.y + 1;
        // Bordered, padding 0: sidebar flush to the left
        // screen edge has no left border (refs #314), so
        // inner x = sidebar.x.
        let ix = geo.sidebar.x;
        // Space marker sits after the 2-cell hierarchy
        // indent (refs #349): cells ix+2..ix+4.
        assert_eq!(
            pane_at(&geo, &cfg, ix + 2, y, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, ix + 3, y, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, ix + 4, y, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::Space(0))))
        );
        // Machine marker is the first two inner cells.
        let mrows = [SidebarRow::Machine(0), SidebarRow::Space(0)];
        assert_eq!(
            pane_at(&geo, &cfg, ix, y, &mrows),
            Some((FocusPane::Sidebar, Some(SidebarHit::MachineMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, ix + 2, y, &mrows),
            Some((FocusPane::Sidebar, Some(SidebarHit::Machine(0))))
        );
        // Padding shifts the marker zone with draw.
        let mut cfg2 = cfg.clone();
        cfg2.padding = 2;
        assert_eq!(
            pane_at(&geo, &cfg2, ix + 4, y, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg2, ix + 6, y, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::Space(0))))
        );
        // Borderless: inner x = sidebar.x (+ padding).
        let mut cfg3 = cfg.clone();
        cfg3.border_style = ratatui_shell::BorderStyle::None;
        assert_eq!(
            pane_at(&geo, &cfg3, geo.sidebar.x + 2, y, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg3, geo.sidebar.x + 4, y, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::Space(0))))
        );

        let snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        // Shown space is herdr-rtui (selected t1): name
        // click folds it, selection/pane kept.
        let (msg, refresh) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(0));
        assert!(app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert_eq!(app.selected, 0);
        assert!(!refresh);
        assert!(msg.unwrap().contains("folded (2 terminals hidden"), "honest fold message");
        // Name click again: folded -> unfold + switch.
        let (msg, refresh) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(0));
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert!(refresh);
        assert!(msg.unwrap().contains("space herdr-rtui (2 terminals)"));
        // Inactive space name click switches + selects.
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(1));
        assert_eq!(app.selected, 2);
        assert_eq!(
            app.shown_space(&snap).map(|id| id.name).as_deref(),
            Some("scratch")
        );
        // Marker click on the other space folds only it.
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::SpaceMarker(0));
        assert!(app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert_eq!(app.selected, 2, "marker never switches");
        assert_eq!(
            app.shown_space(&snap).map(|id| id.name).as_deref(),
            Some("scratch")
        );
    }

    #[test]
    fn sidebar_space_fold_accordion_311() {
        // refs #311 C: accordion keeps only the active
        // space expanded on switch, cycle, and j/k cross.
        let snap = hc::demo_snapshot("demo");
        let mut cfg = config::Config::default();
        cfg.space_fold = config::SpaceFold::Accordion;
        let mut app = App::default();
        app.apply_space_fold_cfg(&cfg, &snap);
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert!(
            app.is_folded(&SpaceId::new("local", "scratch")),
            "accordion at startup"
        );
        // j/k crosses into the folded space and flips folds.
        app.selected = 1;
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 2);
        assert!(!app.is_folded(&SpaceId::new("local", "scratch")));
        assert!(app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        app.select_visible(&snap, false);
        assert_eq!(app.selected, 1);
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert!(app.is_folded(&SpaceId::new("local", "scratch")));
        // s cycle + select_space fold the others too.
        assert_eq!(
            app.cycle_space(&snap, true).map(|id| id.name).as_deref(),
            Some("scratch")
        );
        assert!(
            app.is_folded(&SpaceId::new("local", "herdr-rtui"))
                && !app.is_folded(&SpaceId::new("local", "scratch"))
        );
        assert_eq!(
            app.select_space(&snap, &SpaceId::new("local", "herdr-rtui"))
                .map(|id| id.name)
                .as_deref(),
            Some("herdr-rtui")
        );
        assert!(
            !app.is_folded(&SpaceId::new("local", "herdr-rtui"))
                && app.is_folded(&SpaceId::new("local", "scratch"))
        );
        // Manual mode: switching folds nothing.
        let mut app = App::default();
        app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch"));
        app.select_space(&snap, &SpaceId::new("local", "herdr-rtui"));
        assert!(
            app.is_folded(&SpaceId::new("local", "scratch")),
            "manual keeps other folds"
        );
    }

    #[test]
    #[test]
    fn hierarchy_same_space_two_machines_349() {
        // refs #349: same space name on two machines is
        // two spaces — fold/active/accordion keys are
        // machine+space qualified; machine fold hides its
        // spaces/panes; empty listed machine shows (0).
        let mut local_api = entry("t1 claude", "t1");
        local_api.space = Some("api".into());
        let mut remote_api = entry("box/t2 codex", "box/t2");
        remote_api.space = Some("api".into());
        remote_api.status = Some("blocked".into());
        let mut boxm = entry("box", "box");
        boxm.detail = "connected".into();
        let mut empty = entry("spare", "spare");
        empty.detail = "connected".into();
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![local_api, remote_api],
            machines: vec![boxm, empty],
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let local_id = SpaceId::new("local", "api");
        let box_id = SpaceId::new("box", "api");
        let spaces = spaces_of(&snap);
        assert_eq!(
            spaces.iter().map(|sp| sp.id.clone()).collect::<Vec<_>>(),
            vec![local_id.clone(), box_id.clone()],
            "hierarchy order: local spaces before box spaces"
        );
        assert_eq!(box_id.label(), "box\u{00b7}api");
        assert_eq!(local_id.label(), "api");
        let mut app = App::default();
        // Folding box/api leaves local/api expanded.
        assert_eq!(app.toggle_space_fold(&snap, &box_id), Some((1, true)));
        assert!(app.is_folded(&box_id));
        assert!(!app.is_folded(&local_id));
        assert_eq!(app.visible_terminals(&snap), vec![0]);
        // Switching to box/api unfolds it + its machine,
        // selects its pane, active key is qualified.
        app.folded_machines.insert("box".into());
        assert_eq!(app.select_space(&snap, &box_id), Some(box_id.clone()));
        assert!(!app.is_folded(&box_id));
        assert!(!app.is_machine_folded("box"));
        assert_eq!(app.selected, 1);
        assert_eq!(
            app.active_space.as_ref().map(|id| id.key()).as_deref(),
            Some("box/api")
        );
        // Machine fold hides spaces/panes, row + count stay;
        // empty spare machine row + (no terminals) present.
        let cfg = config::Config::default();
        let (msg, _) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::MachineMarker(1));
        assert!(app.is_machine_folded("box"));
        assert!(msg
            .unwrap()
            .contains("machine box folded (1 terminal hidden"));
        let rows = sidebar_rows(&snap, &app);
        assert!(rows.contains(&SidebarRow::Machine(1)));
        assert!(!rows.contains(&SidebarRow::Terminal(1)), "{rows:?}");
        assert!(rows.contains(&SidebarRow::Machine(2)), "empty spare shown");
        assert!(
            rows.contains(&SidebarRow::Empty(2)),
            "empty machine labelled"
        );
        assert_eq!(app.visible_terminals(&snap), vec![0]);
        // Name click on folded machine selects + unfolds;
        // name click again folds it (parallel to spaces).
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Machine(1));
        assert_eq!(app.selected_machine, Some(1));
        assert!(!app.is_machine_folded("box"));
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Machine(1));
        assert!(app.is_machine_folded("box"));
        // Pane click returns j/k to terminal selection.
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Terminal(0));
        assert_eq!(app.selected_machine, None);
        // Accordion across machines folds the other api.
        let mut cfg_acc = config::Config::default();
        cfg_acc.space_fold = config::SpaceFold::Accordion;
        let mut app = App::default();
        app.selected = 1;
        app.apply_space_fold_cfg(&cfg_acc, &snap);
        assert!(app.is_folded(&local_id));
        assert!(!app.is_folded(&box_id));
    }

    #[test]
    fn sidebar_wheel_scroll_window_and_clamp_311() {
        // refs #311/#104: wheel scrolls sidebar rows 3 per
        // notch, clamped, selection/focus untouched; the
        // manual offset overrides auto-window until a
        // selection change clears it.
        let mut snap = hc::demo_snapshot("demo");
        snap.terminals = (0..20)
            .map(|i| {
                let mut t = entry(&format!("t{i} shell"), &format!("t{i}"));
                t.space = Some(format!("sp{i}"));
                t
            })
            .collect();
        snap.machines.clear();
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 14);
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let height = sidebar_inner_height(&geo, &cfg);
        let rows = sidebar_rows(&snap, &App::default());
        assert_eq!(rows.len(), 41, "local machine + 20 spaces + 20 terminals");
        let mut app = App::default();
        app.selected = 0;
        // Wheel over sidebar: +3 rows, selection kept.
        assert!(sidebar_wheel(&mut app, &snap, &geo, &cfg,
                              geo.sidebar.x + 3, geo.sidebar.y + 2, 3));
        assert_eq!(app.sidebar_scroll, Some(3));
        assert_eq!(app.selected, 0);
        assert_eq!(windowed_sidebar_rows(&snap, &app, height)[0], rows[3]);
        // Clamp at the bottom, then back to the top.
        assert!(sidebar_scroll_by(&mut app, &snap, height, 300));
        assert_eq!(app.sidebar_scroll, Some(rows.len() - height));
        assert!(!sidebar_scroll_by(&mut app, &snap, height, 3), "already at bottom");
        assert!(sidebar_scroll_by(&mut app, &snap, height, -300));
        assert_eq!(app.sidebar_scroll, Some(0));
        // Wheel outside the sidebar (pane) does not scroll it.
        app.sidebar_scroll = Some(6);
        assert!(!sidebar_wheel(&mut app, &snap, &geo, &cfg, 60, 5, 3));
        assert_eq!(app.sidebar_scroll, Some(6));
        // Manual offset wins over auto-window; j clears it.
        assert_eq!(sidebar_window_start(&rows, &app, height), 6);
        app.select_visible(&snap, true);
        assert_eq!(app.sidebar_scroll, None);
        assert_eq!(app.selected, 1);
        // No overflow: wheel is a no-op.
        let small = hc::demo_snapshot("demo");
        let mut app = App::default();
        assert!(!sidebar_scroll_by(&mut app, &small, 30, 3));
        assert_eq!(app.sidebar_scroll, None);
    }

    #[test]
    fn selection_and_focus_transitions() {
        let mut app = App::default();
        assert_eq!(app.selected, 0);
        app.select_next(3);
        app.select_next(3);
        app.select_next(3); // clamps at the end
        assert_eq!(app.selected, 2);
        app.select_prev();
        assert_eq!(app.selected, 1);
        assert!(app.focus(3));
        assert!(app.focused());
        assert!(!app.focus(3), "already focused");
        assert!(app.unfocus());
        assert!(!app.unfocus());
        // Tab cycles sidebar -> mod -> pane -> sidebar, and back.
        let mut app = App::default();
        app.cycle_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        app.cycle_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        app.cycle_focus(false, 3);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus(false, 3);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        // No terminals: pane is skipped, cannot focus it.
        let mut app = App::default();
        app.cycle_focus(true, 0);
        app.cycle_focus(true, 0);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert!(!app.focus(0));
        // Hidden sidebar (Ctrl+B b): Tab skips it, Esc lands
        // on the mod pane, never on the invisible sidebar.
        let mut app = App::default();
        app.cycle_focus_sidebar(true, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        app.cycle_focus_sidebar(true, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus_sidebar(true, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Mod, "cycle wraps Mod<->Pane");
        app.cycle_focus_sidebar(false, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert!(app.unfocus_to(false, true));
        assert_eq!(app.focus_pane, FocusPane::Mod);
        assert!(!app.unfocus_to(false, true));
        // No mod dock (#195): Tab skips Mod entirely.
        let mut app = App::default();
        app.cycle_focus_sidebar(true, 3, true, false);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus_sidebar(true, 3, true, false);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        // Selection clamps, pane focus drops with no terminals.
        let mut app = App { selected: 5, focus_pane: FocusPane::Pane, ..App::default() };
        app.clamp(0);
        assert_eq!(app.selected, 0);
        assert!(!app.focused());
    }

    #[test]
    fn focused_typing_and_demo_echo() {
        let mut snap = hc::demo_snapshot("test");
        let mut app = App::default();
        // Unfocused typing is ignored (q/r/j/k stay commands).
        app.type_char('q');
        assert!(app.input.is_empty());
        assert!(app.submit().is_none());

        assert!(app.focus(snap.terminals.len()));
        for c in "echo hi".chars() {
            app.type_char(c);
        }
        app.type_char('x');
        app.backspace();
        assert_eq!(app.input, "echo hi");
        let line = app.submit().unwrap();
        assert_eq!(line, "echo hi");
        assert!(app.input.is_empty());
        demo_echo(&mut snap, app.selected, &line);
        let output = &snap.terminals[0].output;
        assert!(output.iter().any(|l| l.ends_with("$ echo hi") || l.ends_with("# echo hi")), "{output:?}");
        assert!(output.iter().any(|l| l.contains("demo")), "{output:?}");
        // Other terminals untouched.
        assert!(!snap.terminals[1].output.iter().any(|l| l.contains("echo hi")));
    }

    #[test]
    fn input_editing_cursor_keys() {
        // #58: insert/delete at cursor, home/end, ctrl kills.
        let mut app = App::default();
        assert!(app.focus(3));
        for c in "echo hi".chars() { app.type_char(c); }
        assert_eq!(app.input_cursor, 7);
        app.move_cursor(-2);
        app.type_char('X');
        assert_eq!(app.input, "echo Xhi");
        app.backspace();
        assert_eq!(app.input, "echo hi");
        app.delete();
        assert_eq!(app.input, "echo i");
        app.cursor_home();
        app.delete_word_before(); // nothing before cursor
        assert_eq!(app.input, "echo i");
        app.cursor_end();
        app.delete_word_before();
        assert_eq!(app.input, "echo ");
        app.kill_to_end();
        app.type_char('x');
        app.cursor_home();
        app.kill_to_end();
        assert!(app.input.is_empty());
        for c in "ls -la".chars() { app.type_char(c); }
        app.kill_line();
        assert!(app.input.is_empty() && app.input_cursor == 0);
        // Unicode cursor moves by char, not byte.
        for c in "aé中".chars() { app.type_char(c); }
        app.move_cursor(-1);
        app.backspace();
        assert_eq!(app.input, "a中");
        assert_eq!(app.submit().unwrap(), "a中");
        assert_eq!(app.input_cursor, 0);
        // #108: CJK = 2 cells, combining = 0, in ellipsize and
        // the prompt/cursor math (cursor must not land in a glyph).
        assert_eq!(char_width('中'), 2);
        assert_eq!(char_width('a'), 1);
        let combining = char::from_u32(0x301).unwrap();
        assert_eq!(char_width(combining), 0);
        assert_eq!(display_width(&format!("e{combining}中")), 3);
        assert_eq!(ellipsize("你好世界", 5), "你好…");
        assert_eq!(ellipsize("你好世界", 4), "你…");
        assert_eq!(ellipsize("hello", 5), "hello");
        assert_eq!(truncate_left("你好世界> ", 5), "…界> ");
        let cfg = config::Config::default();
        let cursor_at = |app: &App, prompt: &str| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(20, 1)).unwrap();
            let mut cur = None;
            term.draw(|f| {
                cur = draw_input_row(
                    f,
                    ratatui::layout::Rect::new(0, 0, 20, 1),
                    app,
                    &cfg,
                    prompt,
                );
            })
            .unwrap();
            cur
        };
        app.input = "你好".into();
        app.input_cursor = 2;
        assert_eq!(cursor_at(&app, "> "), Some((6, 0)), "prompt 2 + two wide glyphs");
        app.input = format!("e{combining}");
        app.input_cursor = 2;
        assert_eq!(cursor_at(&app, "> "), Some((3, 0)), "combining adds no cell");
        app.input = "a".into();
        app.input_cursor = 1;
        assert_eq!(cursor_at(&app, "你好> "), Some((7, 0)), "wide prompt");
    }

    #[test]
    fn input_row_no_whole_line_highlight_287() {
        // #287 shell-like row: focused or not, live prompt or
        // demo fallback, no cell of the input row carries the
        // selection background — prompt + text + cursor only,
        // like a plain shell. Wide row (242) is the field case.
        let cfg = config::Config::default();
        let selection_bg = color(&cfg.palette.selection);
        let plain_bg = color(&cfg.palette.background);
        assert_ne!(selection_bg, plain_bg, "test needs distinct palette colors");
        for focused in [true, false] {
            for prompt in ["user@host:~/work$ ", "demo$ "] {
                let mut app = App::default();
                app.focus_pane = if focused {
                    FocusPane::Pane
                } else {
                    FocusPane::Sidebar
                };
                app.input = "echo hi".into();
                app.input_cursor = app.input.chars().count();
                let mut term =
                    Terminal::new(ratatui::backend::TestBackend::new(242, 1)).unwrap();
                term.draw(|f| {
                    draw_input_row(
                        f,
                        ratatui::layout::Rect::new(0, 0, 242, 1),
                        &app,
                        &cfg,
                        prompt,
                    );
                })
                .unwrap();
                let buf = term.backend().buffer();
                for x in 0..242 {
                    assert_ne!(
                        buf[(x, 0)].bg, selection_bg,
                        "selection bg at x={x} focused={focused} prompt={prompt:?}"
                    );
                    assert_eq!(buf[(x, 0)].bg, plain_bg, "plain bg at x={x}");
                }
            }
        }
    }

    #[test]
    fn selection_clamped_to_starting_pane() {
        // #60: drag from sidebar across the border into the
        // mod pane: highlight/copy stay in sidebar interior.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Bottom, mod_size: 14, mod_name: Some("example-monitor".into()) };
        let geo = pane_geometry(frame, &cfg, &layout);
        let app = App::default();
        let snap = hc::demo_snapshot("test");
        let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, 5, 5, false);
        // Flush left edge is borderless (#314/#351):
        // sidebar interior starts at column 0.
        assert_eq!(bounds.x, 0);
        assert_eq!(bounds.x + bounds.width - 1, 26, "sidebar interior right edge");
        let sel = Selection { anchor: (5, 5), head: (90, 25), bounds: Some(bounds), terminal: false, cross_pane: false };
        let ((sx, sy), (ex, ey)) = sel.ordered();
        assert_eq!((sx, sy), (5, 5));
        assert!(ex <= 26 && ey < geo.pane_area.y + geo.pane_area.height, "clamped: {ex},{ey}");
        assert_eq!(sel.row_range(10, 100), Some((0, 26)), "middle rows = pane interior");
        let buffer = ratatui::buffer::Buffer::with_lines(
            (0..30).map(|_| "x".repeat(100)).collect::<Vec<_>>(),
        );
        let text = selection_text(&buffer, &sel, None, None);
        assert!(text.lines().all(|l| l.chars().count() <= 27), "{text}");
        // Drag starting in output pane clamps to its interior.
        let out = geo.output.unwrap();
        let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, 60, out.y + 2, false);
        assert_eq!(bounds.x, geo.main.x + 1);
        assert_eq!(bounds.y, out.y + 1);
        let sel = Selection { anchor: (60, out.y + 2), head: (0, 0), bounds: Some(bounds), terminal: false, cross_pane: false };
        let ((sx, sy), _) = sel.ordered();
        assert_eq!((sx, sy), (bounds.x, bounds.y), "clamped up-left to interior");
    }

    #[test]
    fn selection_clamped_to_starting_split_pane() {
        // #304: with a split tree, drag from one sub-pane
        // across the shared border must not highlight or
        // copy the neighboring pane. Nested tree: t1 beside
        // (t2 above t3).
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::None, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let output = geo.output.unwrap();
        let snap = hc::demo_snapshot("test");
        let mut tree = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        assert!(tree.split("t2", SplitDir::Horizontal, "t3"));
        let app = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            ..Default::default()
        };
        let panes = visible_panes(&app, &snap, output, true).unwrap();
        assert_eq!(panes.len(), 3);
        let buffer = ratatui::buffer::Buffer::with_lines(
            (0..30).map(|_| "x".repeat(100)).collect::<Vec<_>>(),
        );
        for (_, rect) in &panes {
            // Press inside this sub-pane, drag to both far
            // corners: selection stays in its interior.
            let (px, py) = (rect.x + 2, rect.y + 2);
            let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, px, py, false);
            assert_eq!(
                bounds,
                ratatui::layout::Rect {
                    x: rect.x + 1,
                    y: rect.y + 1,
                    width: rect.width
                        - 1
                        - u16::from(
                            rect.x + rect.width
                                < geo.pane_area.x + geo.pane_area.width
                        ),
                    height: rect.height
                        - 1
                        - u16::from(
                            rect.y + rect.height
                                < geo.pane_area.y + geo.pane_area.height
                        ),
                },
                "bounds = starting sub-pane interior"
            );
            for head in [(0, 0), (99, 29)] {
                let sel = Selection { anchor: (px, py), head, bounds: Some(bounds), terminal: false, cross_pane: false };
                let ((sx, sy), (ex, ey)) = sel.ordered();
                assert!(sx >= bounds.x && ex < bounds.x + bounds.width, "x clamped {sx}..{ex}");
                assert!(sy >= bounds.y && ey < bounds.y + bounds.height, "y clamped {sy}..{ey}");
                let text = selection_text(&buffer, &sel, None, None);
                assert!(
                    text.lines().all(|l| l.chars().count() <= bounds.width as usize),
                    "copied text stays in pane: {text}"
                );
            }
        }
        // Shared border press: later pane wins, matching the
        // pane a click there focuses.
        let right = panes[1].1;
        let (bx, by) = (right.x, right.y + 2);
        assert_eq!(split_click_index(&geo, &cfg, &app, &snap, bx, by), Some(panes[1].0));
        let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, bx, by, false);
        assert_eq!(bounds.x, right.x + 1, "border press selects the click pane");
        assert_eq!(bounds.y, right.y + 1);
    }

    #[test]
    fn check_fails_on_config_errors() {
        // #36: --check exits nonzero when config has errors.
        let mut cfg = config::Config::default();
        cfg.report.errors.push("theme \"nope\" not found".into());
        let args = Args {
            mod_path: Some(PathBuf::from("../../mods/example-json/mod.js")),
            demo: true,
            check: true,
            debug: false,
            snapshot: false,
            report_issue: false,
            install_mod: None,
            list_mods: false,
            force: false,
            dry_run: false,
            overrides: config::Overrides::default(),
            cfg,
        };
        let err = check(&args).unwrap_err();
        assert!(err.contains("config error"), "{err}");
    }

    #[test]
    fn check_fails_on_explicit_missing_hc_socket() {
        // Verify-real: naming a socket means "that real core";
        // if it does not answer, --check must fail, not pass
        // on labelled demo data. --demo stays an explicit,
        // honest choice and still passes.
        let mut cfg = config::Config::default();
        cfg.socket = Some(PathBuf::from(
            "/tmp/herdr-rtui-verify-real-missing.sock",
        ));
        let args = Args {
            mod_path: Some(PathBuf::from("../../mods/example-json/mod.js")),
            demo: false,
            check: true,
            debug: false,
            snapshot: false,
            report_issue: false,
            install_mod: None,
            list_mods: false,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg: cfg.clone(),
        };
        let err = check(&args).unwrap_err();
        assert!(err.contains("explicit hc socket"), "{err}");
        assert!(err.contains("not answering"), "{err}");
        let demo_args = Args { demo: true, cfg, ..args };
        check(&demo_args).unwrap();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn check_and_snapshot_async_mod_terminate() {
        // Render-function mod with a 1s interval: --check and
        // --snapshot evaluate once, never wait for timers.
        let args = Args {
            mod_path: Some(PathBuf::from("../../mods/example-async/mod.js")),
            demo: true,
            check: true,
            debug: false,
            snapshot: false,
            report_issue: false,
            install_mod: None,
            list_mods: false,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg: config::Config::default(),
        };
        check(&args).unwrap();
        snapshot(&args).unwrap();
    }

    #[test]
    fn embedded_example_mod_fallback_loads() {
        // #62: no mods/ anywhere -> embedded source, no error,
        // and set_data (static re-evaluate) keeps working.
        let mut w = ModWatcher::new_embedded(
            PathBuf::from("mods/herdr/mod.js (embedded)"),
            EMBEDDED_EXAMPLE_MOD,
            HerdrData::default(),
        )
        .unwrap();
        assert!(w.node.count() > 1, "{}", w.node.kind);
        assert!(w.watched_files().is_empty());
        assert!(w.set_data(HerdrData::default()));
        assert!(w.last_error.is_none(), "{:?}", w.last_error);
    }

    #[cfg(not(feature = "quickjs"))]
    #[test]
    fn no_quickjs_default_import_mod_falls_back_embedded() {
        // CI smoke regression: --check --demo from a checkout
        // finds mods/example/mod.js (import syntax) on disk;
        // the no-QuickJS build must fall back to the embedded
        // JSON-tree example, not exit 1. Explicit --mod errors.
        let example = PathBuf::from("../../mods/example/mod.js");
        assert!(example.exists(), "{example:?}");
        let mut cfg = config::Config::default();
        cfg.default_mod = Some(example.clone());
        let args = Args {
            mod_path: None,
            demo: true,
            check: true,
            debug: false,
            snapshot: false,
            report_issue: false,
            install_mod: None,
            list_mods: false,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg,
        };
        let w = args.watcher(HerdrData::default(), false).unwrap();
        assert!(w.node.count() > 1, "{}", w.node.kind);
        assert!(w.watched_files().is_empty(), "embedded fallback");
        check(&args).unwrap();

        let explicit = Args {
            mod_path: Some(example),
            ..Args {
                mod_path: None,
                demo: true,
                check: true,
                debug: false,
                snapshot: false,
                report_issue: false,
            install_mod: None,
            list_mods: false,
            force: false,
            dry_run: false,
                overrides: config::Overrides {
                    no_config: true,
                    ..Default::default()
                },
                cfg: config::Config::default(),
            }
        };
        let err = explicit.watcher(HerdrData::default(), false).err().unwrap();
        assert!(err.contains("import syntax needs the quickjs"), "{err}");
    }

    #[test]
    fn help_has_grouped_sections_and_examples() {
        let help = usage();
        for needle in [
            "USAGE:",
            "RUN:",
            "MODS:",
            "--install-mod",
            "--list-mods",
            "--force",
            "--dry-run",
            "CONFIG:",
            "DIAGNOSTICS:",
            "KEYS:",
            "EXAMPLES:",
            "--check",
            "--snapshot",
            "--changelog",
            "mods/changelog/mod.js",
            "--skill",
            "--mod",
            "--config",
            "--no-config",
            "--demo",
            "docs/user-guide.md",
            "convert-mod",
        ] {
            assert!(help.contains(needle), "help missing {needle}:\n{help}");
        }
    }

    #[test]
    fn mod_title_is_short_name_not_full_path() {
        // #75: pane title was the full installed path.
        assert_eq!(
            mod_short_name(&PathBuf::from("/home/x/.config/herdr-rtui/mods/hello/mod.js")),
            "hello"
        );
        assert_eq!(
            mod_short_name(&PathBuf::from("mods/legacy/main.js")),
            "legacy"
        );
        assert_eq!(mod_short_name(&PathBuf::from("solo.js")), "solo");
        assert_eq!(
            mod_short_name(&PathBuf::from("mods/herdr/mod.js (embedded)")),
            "herdr (embedded)"
        );
    }

    #[test]
    fn changelog_flag_text_is_embedded_changelog() {
        // --changelog prints exactly this (via print_text, so
        // broken-pipe safe like --help/--skill).
        let md = ratatui_shell::changelog::CHANGELOG_MD;
        assert!(md.starts_with("# Changelog"));
        // Changelog tracks the base release, not a dev stamp
        // (VERSION may be 0.2.10-pr111-12122229 in dev builds).
        assert!(md.contains(&format!("## {BASE_VERSION}")));
        let entries = ratatui_shell::changelog::entries();
        // Unreleased, or the next patch's release-prep section
        // (version lines sync only after it ships), may precede
        // the current release entry.
        let next_patch = {
            let mut parts = BASE_VERSION.split('.');
            let (major, minor, patch) = (
                parts.next().unwrap_or("0"),
                parts.next().unwrap_or("0"),
                parts.next().unwrap_or("0").parse::<u64>().unwrap_or(0),
            );
            format!("{major}.{minor}.{}", patch + 1)
        };
        assert!(
            entries[0].version == BASE_VERSION
                || entries[0].version == "Unreleased"
                || entries[0].version == next_patch,
            "{entries:?}"
        );
        assert!(entries.iter().any(|e| e.current && e.version == BASE_VERSION));
    }

    #[test]
    fn report_issue_markdown_and_url() {
        // Demo snapshot with a home path in diagnostics: report
        // carries version/platform/hc reason/counts, redacts
        // home, and never includes terminal output.
        let args = Args {
            mod_path: Some(PathBuf::from("mods/report-issue/mod.js")),
            demo: false,
            check: false,
            debug: false,
            snapshot: false,
            report_issue: true,
            install_mod: None,
            list_mods: false,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg: config::Config::default(),
        };
        let snap = hc::Snapshot {
            source: "demo (hc not found — start hc or set HC_SOCKET)".into(),
            live: false,
            terminals: vec![hc::Entry {
                label: "t1".into(),
                detail: "shell".into(),
                address: "t1".into(),
                output: vec!["SECRET-TERMINAL-OUTPUT".into()],
                cwd: None,
                status: None,
                machine: None,
                space: None,
        read_error: None,
            }],
            machines: vec![],
            socket: None,
            diagnostic: vec!["/home/someone/.local/state/herdr-core/default/default.sock — not found".into()],
            hc_missing: true, stale: false,
        };
        let md = report_markdown(&args, &snap, Some("/home/someone"));
        assert!(md.contains(&format!("herdr-rtui: {VERSION}")), "{md}");
        assert!(md.contains("hc: demo —"), "{md}");
        assert!(md.contains("~/.local/state/herdr-core"), "{md}");
        assert!(!md.contains("/home/someone"), "{md}");
        assert!(!md.contains("SECRET-TERMINAL-OUTPUT"), "{md}");
        assert!(md.contains("terminals: 1"), "{md}");
        assert!(md.contains("mod: mods/report-issue/mod.js"), "{md}");

        let url = report_issue_url(&md);
        assert!(url.starts_with("https://github.com/jshawnwang/herdr-rtui/issues/new?title="), "{url}");
        assert!(url.contains("&body="), "{url}");
        assert!(!url.contains(' '), "URL must be encoded: {url}");
        assert!(url.contains("%23%23%20Diagnostics"), "{url}");

        // Long bodies truncate with a paste-full-output note.
        let long = "x".repeat(10_000);
        let url = report_issue_url(&long);
        assert!(url.len() < 6_000, "{}", url.len());
        assert!(url.contains("truncated"), "{url}");

        assert_eq!(url_encode("a b/c?d=e&f"), "a%20b%2Fc%3Fd%3De%26f");
        assert!(usage().contains("--report-issue"));
    }

    #[test]
    fn skill_text_covers_key_commands() {
        for needle in [
            "name: herdr-rtui",
            "--check",
            "--snapshot",
            "--demo",
            "--mod",
            "--config",
            "--skill",
            "--changelog",
            "changelog()",
            "convert-mod",
            "settings.json",
            "keys.json",
            "hc connected",
            "demo data",
            "Not supported",
            "docs/user-guide.md",
        ] {
            assert!(SKILL.contains(needle), "skill missing {needle}");
        }
    }

    #[test]
    fn mouse_selection_extracts_text() {
        let buffer = ratatui::buffer::Buffer::with_lines([
            "hello world   ",
            "second line   ",
            "third         ",
        ]);
        // Single row, partial.
        let sel = Selection { anchor: (6, 0), head: (10, 0), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(selection_text(&buffer, &sel, None, None), "world");
        // Multi-row: partial first/last, full middle, trailing
        // spaces trimmed per line.
        let sel = Selection { anchor: (6, 0), head: (4, 2), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "world\nsecond line\nthird"
        );
        // Dragging up/left selects the same text.
        let sel = Selection { anchor: (4, 2), head: (6, 0), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "world\nsecond line\nthird"
        );
        // Head past the frame edge clamps instead of panicking.
        let sel = Selection { anchor: (0, 2), head: (99, 99), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(selection_text(&buffer, &sel, None, None), "third");
    }

    #[test]
    fn mouse_selection_wrapped_rows_copy_original_line() {
        // One logical line soft-wrapped over rows 0-1, then a
        // hard break, then a short line. Copy must reproduce
        // the original: no newline at the wrap seam, exactly
        // one at the hard break.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "WRAPSTART-AAAA",
            "AAAA-WRAPEND  ",
            "HARDONE       ",
            "HARDTWO       ",
        ]);
        let wrap = SelectionWrap {
            area: ratatui::layout::Rect::new(0, 0, 14, 4),
            wrapped: vec![true, false, false, false],
        };
        let sel = Selection {
            anchor: (0, 0),
            head: (13, 3),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 14, 4)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, Some(&wrap), None),
            "WRAPSTART-AAAAAAAA-WRAPEND\nHARDONE\nHARDTWO"
        );
        // Without wrap metadata (attach repaint / split
        // reflow lost the flags) the full-width-row heuristic
        // still joins in a terminal pane.
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "WRAPSTART-AAAAAAAA-WRAPEND\nHARDONE\nHARDTWO"
        );
        // Non-terminal surfaces keep one newline per visual
        // row: a full sidebar/mod row is a label, not a wrap.
        let sel_chrome = Selection { terminal: false, ..sel };
        assert_eq!(
            selection_text(&buffer, &sel_chrome, None, None),
            "WRAPSTART-AAAA\nAAAA-WRAPEND\nHARDONE\nHARDTWO"
        );
        // Partial first/last rows across the seam still join:
        // the selected span is one contiguous original span.
        let sel = Selection {
            anchor: (10, 0),
            head: (3, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 14, 4)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(selection_text(&buffer, &sel, Some(&wrap), None), "AAAAAAAA");
        // Borderless screen edge: bounds inset one column
        // more than the grid area still joins (no grid cell
        // unselected at the seam).
        let sel = Selection {
            anchor: (0, 0),
            head: (12, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 13, 4)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, Some(&wrap), None),
            "WRAPSTART-AAAAAAA-WRAPEND"
        );
        // Seam not covered (selection bounds narrower than the
        // wrapped pane, no heuristic): no invented contiguity,
        // newline stays.
        let sel = Selection {
            anchor: (0, 0),
            head: (9, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 10, 4)),
            terminal: false,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, Some(&wrap), None),
            "WRAPSTART-\nAAAA-WRAPE"
        );
        // Heuristic needs a filled edge: a row ending in
        // space (hard break or space at the seam) keeps its
        // newline without wrap flags.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "short line    ",
            "next line     ",
        ]);
        let sel = Selection {
            anchor: (0, 0),
            head: (13, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 14, 2)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "short line\nnext line"
        );
    }

    #[test]
    fn mouse_selection_wide_char_no_invented_space() {
        // Wide glyph + skip continuation cell (as the VT grid
        // paints it): copy is the glyphs only, no space after
        // each wide char.
        let mut buffer = ratatui::buffer::Buffer::empty(
            ratatui::layout::Rect::new(0, 0, 6, 1),
        );
        buffer.set_stringn(0, 0, "\u{4e2d}\u{6587}ab", 6, ratatui::style::Style::default());
        // Grid render marks continuations skip with a space
        // symbol left behind; extraction must ignore them.
        buffer[(1, 0)].set_symbol(" ");
        buffer[(1, 0)].set_skip(true);
        buffer[(3, 0)].set_symbol(" ");
        buffer[(3, 0)].set_skip(true);
        let sel = Selection { anchor: (0, 0), head: (5, 0), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "\u{4e2d}\u{6587}ab"
        );
    }

    #[test]
    fn shift_drag_cross_pane_selection() {
        // #350: Shift at press in the output area spans all
        // split panes; plain press and Shift in the sidebar
        // do not.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::None, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let output = geo.output.unwrap();
        let app = App::default();
        let snap = hc::demo_snapshot("test");
        let (bounds, cross) =
            selection_bounds(&geo, &cfg, &app, &snap, 60, output.y + 2, true);
        assert!(cross, "shift in output = cross-pane");
        assert_eq!(bounds.x, output.x + 1);
        assert_eq!(bounds.x + bounds.width, output.x + output.width);
        let (_, cross) =
            selection_bounds(&geo, &cfg, &app, &snap, 60, output.y + 2, false);
        assert!(!cross, "plain press stays in starting pane");
        let (_, cross) = selection_bounds(&geo, &cfg, &app, &snap, 5, 5, true);
        assert!(!cross, "shift in sidebar is not cross-pane");

        // Beside split: border column dropped, segments join
        // with one space, trailing padding trimmed.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "LLLL\u{2502}RRRR",
            "LL  \u{2502}RR  ",
        ]);
        let interiors = [
            ratatui::layout::Rect::new(0, 0, 4, 2),
            ratatui::layout::Rect::new(5, 0, 4, 2),
        ];
        let sel = Selection {
            anchor: (0, 0),
            head: (8, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 9, 2)),
            terminal: true,
            cross_pane: true,
        };
        assert_eq!(
            selection_text(&buffer, &sel, None, Some(&interiors)),
            "LLLL RRRR\nLL RR"
        );
        // Below split: pane title/border row adds no line.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "AAAA",
            "\u{2500}t2\u{2500}",
            "BBBB",
        ]);
        let interiors = [
            ratatui::layout::Rect::new(0, 0, 4, 1),
            ratatui::layout::Rect::new(0, 2, 4, 1),
        ];
        let sel = Selection {
            anchor: (0, 0),
            head: (3, 2),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 4, 3)),
            terminal: true,
            cross_pane: true,
        };
        assert_eq!(
            selection_text(&buffer, &sel, None, Some(&interiors)),
            "AAAA\nBBBB"
        );
    }

    #[test]
    fn mouse_drag_vs_click_threshold() {
        // Same cell down/up is a click (button dispatch).
        let click = Selection { anchor: (5, 5), head: (5, 5), bounds: None, terminal: false, cross_pane: false };
        assert!(!click.is_drag());
        // One-cell drift is still a click (#59: real mice
        // move between press and release; that must focus).
        assert!(!Selection { anchor: (5, 5), head: (6, 5), bounds: None, terminal: false, cross_pane: false }.is_drag());
        assert!(!Selection { anchor: (5, 5), head: (5, 6), bounds: None, terminal: false, cross_pane: false }.is_drag());
        // Beyond one cell is a drag-select.
        assert!(Selection { anchor: (5, 5), head: (7, 5), bounds: None, terminal: false, cross_pane: false }.is_drag());
        assert!(Selection { anchor: (5, 5), head: (5, 7), bounds: None, terminal: false, cross_pane: false }.is_drag());
    }

    #[test]
    fn open_url_validation() {
        assert!(open_url("http://example.com/").is_err());
        assert!(open_url("https://exa mple.com/").is_err());
        // #87: shell-injection shapes never reach the opener.
        assert!(open_url("https://example.com/&calc.exe").is_err());
        assert!(open_url("https://example.com/?x=1^&calc.exe").is_err());
    }

    #[test]
    fn osc52_and_base64_encoding() {
        // RFC 4648 test vectors, incl. padding.
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(osc52_copy("foo"), "\x1b]52;c;Zm9v\x07");
        // Non-ASCII copies as UTF-8 bytes.
        assert_eq!(osc52_copy("é"), "\x1b]52;c;w6k=\x07");
    }

    #[test]
    fn help_overlay_lines_and_draw_152() {
        // #152: Ctrl+B ? (configurable legacy prefix, default
        // ctrl+b) shows grouped shortcuts; the configured
        // prefix and the user's own bindings are named.
        let prefix = config::parse_chord("ctrl+b").unwrap();
        assert_eq!(prefix_label(&prefix), "Ctrl+B");
        let alt = config::parse_chord("ctrl+a").unwrap();
        assert_eq!(prefix_label(&alt), "Ctrl+A");
        // #398 status short form: ^B? not Ctrl+B ?; other
        // chords keep the full honest label.
        assert_eq!(prefix_short_label(&prefix), "^B");
        assert_eq!(prefix_short_label(&alt), "^A");
        let shift = config::parse_chord("ctrl+shift+b").unwrap();
        assert_eq!(prefix_short_label(&shift), prefix_label(&shift));
        let mut cfg = config::Config::default();
        cfg.key_bindings.push(config::KeyBinding {
            scope: config::KeyScope::Global,
            chord: config::parse_chord("alt-j").unwrap(),
            action: config::Action::SelectNext,
            raw: "agent.next".into(),
        });
        let lines = help_lines(&cfg, &std::collections::BTreeMap::new());
        let text = lines.join("\n");
        assert!(text.contains("Prefix: Ctrl+B, then"), "{text}");
        assert!(text.contains("this help (toggle)"), "{text}");
        assert!(text.contains("alt-j"), "{text}");
        assert!(text.contains("select_next"), "{text}");
        // Dynamic table: user config changes the rows, not
        // just the last section. Binding override, remap, and
        // disable each replace the default claim.
        let mut cfg = config::Config::default();
        for spec in ["prefix+c", "r"] {
            cfg.key_bindings.push(config::KeyBinding {
                scope: config::KeyScope::Global,
                chord: config::parse_chord(spec).unwrap(),
                action: config::Action::Quit,
                raw: "quit".into(),
            });
        }
        cfg.hotkey_remap.insert("prefix+n".into(), "refresh".into());
        cfg.hotkey_remap.insert("prefix+p".into(), String::new());
        let dyn_text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(dyn_text.contains("quit (your global binding)"), "{dyn_text}");
        assert!(!dyn_text.contains("new tab / close"), "{dyn_text}");
        assert!(
            dyn_text.contains("refresh (remapped in settings)"),
            "{dyn_text}"
        );
        assert!(dyn_text.contains("disabled in settings"), "{dyn_text}");
        assert!(!dyn_text.contains("next/previous tab"), "{dyn_text}");
        // Hotkeys off + remapped prefix: prefix rows say so.
        let mut cfg = config::Config::default();
        cfg.prefix = alt.clone();
        cfg.hotkeys_enabled = false;
        let off = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(off.contains("Prefix: Ctrl+A, then (optional keys off"), "{off}");
        assert!(off.contains("disabled (hotkeys: false; essential keys still work)"), "{off}");
        // Essential rows never claim disabled (#163 PR2).
        assert!(off.contains("quit"), "{off}");
        assert!(off.contains("(none)"), "{off}");
        // Drawn overlay covers the frame centre with its title.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-help-overlay-test-{}.js",
            std::process::id()
        ));
        std::fs::write(
            &mod_path,
            r#"export default {"type":"text","text":"header"};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let app = App { help: Some(lines), ..App::default() };
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        let mut hitboxes = Vec::new();
        let cfg = config::Config::default();
        term.draw(|f| {
            let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", &cfg, None, &LayoutState::from_cfg(&cfg), &mut overlay::OverlayStack::default(), None);
        })
        .unwrap();
        let buf = term.backend().buffer();
        let frame = (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(frame.contains("keyboard shortcuts"), "{frame}");
        assert!(frame.contains("Esc/q/? close"), "{frame}");
        assert!(frame.contains("Move / focus"), "{frame}");
        // Status hint names the configured prefix too.
        assert!(frame.contains("^B? help") || frame.contains("keyboard"), "{frame}");
    }

    #[test]
    fn selection_highlight_reverses_cells_only() {
        let mut buffer = ratatui::buffer::Buffer::with_lines(["abc", "def"]);
        let sel = Selection { anchor: (1, 0), head: (1, 1), bounds: None, terminal: false, cross_pane: false };
        highlight_selection(&mut buffer, &sel);
        assert!(!buffer[(0, 0)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(1, 0)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(2, 0)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(0, 1)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(1, 1)].modifier.contains(Modifier::REVERSED));
        assert!(!buffer[(2, 1)].modifier.contains(Modifier::REVERSED));
        // Symbols untouched: extraction still plain text.
        assert_eq!(selection_text(&buffer, &sel, None, None), "bc\nde");
    }

    #[test]
    fn zellij_chrome_tab_status_and_connected_frame() {
        // Issue #21: tab bar on top, Focus status/help bar at
        // the bottom, sidebar+mod+inner panes one connected
        // frame with tee junctions and no double borders.
        let snap = hc::demo_snapshot("demo data (--demo)");
        // JSON-tree mod so this also runs in no-QuickJS builds:
        // header text, then two bordered panes stacked gap-0.
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-zellij-chrome-test-{}.js",
            std::process::id()
        ));
        std::fs::write(
            &mod_path,
            r#"export default {"type":"v_flex","children":[
              {"type":"text","text":"header"},
              {"type":"div","title":" inner ","children":[{"type":"text","text":"body"}]},
              {"type":"list","title":" next ","items":["test"]}
            ]};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let draw_text_layout = |cfg: &config::Config, app: &App, layout: &LayoutState| -> String {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                let _ = draw(f, &snap, &watcher, &mut hitboxes, None, app, "events: demo", cfg, None, layout, &mut overlay::OverlayStack::default(), None);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.height)
                .map(|y| {
                    (0..buf.area.width)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let draw_text = |cfg: &config::Config, app: &App| -> String {
            draw_text_layout(cfg, app, &LayoutState::from_cfg(cfg))
        };
        let cfg = config::Config::default();
        let text = draw_text(&cfg, &App::default());
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].contains("+") && lines[0].contains("lc ○ demo"), "main folded anchored beside marker (#409): {}", lines[0]);
        // Report issue tab button removed (#398): marker
        // alone at the right; report lives in the menu/CLI.
        assert!(!lines[0].contains("Report issue"), "tab bar: {}", lines[0]);
        assert!(lines[0].trim_end().ends_with("○ demo"), "marker right: {}", lines[0]);
        // Needs-you strip (#398): demo codex blocked, so one
        // reserved row above the status bar; pane shrinks.
        assert!(lines[28].contains("! 1 needs you: codex"), "strip: {}", lines[28]);
        assert!(lines[28].contains("Alt+"), "strip hint: {}", lines[28]);
        assert!(!lines[0].contains("terminals"), "no label tabs: {}", lines[0]);
        assert!(lines[1].contains('┬'), "sidebar/terminal top junction: {}", lines[1]);
        // Borderless bottom edge (#351): no ┴ junction
        // row; the sidebar divider continues into the
        // reclaimed interior row above the status bar.
        assert!(!lines[27].contains('┴'), "no bottom junction: {}", lines[27]);
        assert!(lines[27].contains('┃'), "glow divider continues (#398): {}", lines[27]);
        // Docked mod: inner bordered panes share tee junctions.
        let docked = draw_text_layout(
            &cfg,
            &App::default(),
            &LayoutState { sidebar_width: 22, mod_dock: ModDock::Right, mod_size: 40, mod_name: Some("test".into()) },
        );
        assert!(docked.contains("mod:"), "docked mod title:\n{docked}");
        // #314: inner pane flush to the far-right edge omits
        // that side (no ┤ tee there); its title line runs
        // flush to the edge instead.
        assert!(!docked.contains('┤'), "no outer tee:\n{docked}");
        assert!(docked.contains(" inner "), "inner pane title:\n{docked}");
        assert!(docked.lines().nth(1).unwrap().contains('┬'), "dock top junction:\n{docked}");
        assert!(!text.contains("││"), "no double verticals:\n{text}");
        assert!(lines[29].starts_with("Sidebar"), "status bar: {}", lines[29]);
        assert!(lines[29].contains("j/k"), "{}", lines[29]); // short hints at 100 with chrome icons (#301)
        assert!(lines[29].contains("│3 terms"), "{}", lines[29]);
        // Focused: pill flips to machine-only (#398);
        // the input line itself is the last row inside the
        // output pane (#58), not in the status bar.
        let app = App { selected: 0, focus_pane: FocusPane::Pane, input: "ls".into(), input_cursor: 2, split: None, ..Default::default() };
        let text = draw_text(&cfg, &app);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[29].starts_with("local"), "{text}");
        // #90: demo PANE hints say echo/not sent, not send.
        assert!(lines[29].contains("Enter echo (demo)"), "{}", lines[29]); // short form at 100 with chrome icons (#301)
        assert!(!lines[29].contains("$ ls"), "input not in status bar: {}", lines[29]);
        // #195 default: no mod strip/pane; the terminal pane
        // starts at the top border row and takes the full
        // main height. Input directly under the demo output
        // lines, no blank gap (#58).
        assert!(!text.contains("mod:"), "no mod pane by default:\n{text}");
        assert!(lines[1].contains("t1 claude \u{25cf} working \u{00b7} demo"), "terminal title row 1: {}", lines[1]);
        // #90: demo title + prompt are labelled no-shell/echo.
        assert!(!lines[1].contains("typing here"), "no hint phrase in title: {}", lines[1]);
        assert!(lines[19].contains("not sent anywhere"), "last output: {}", lines[19]);
        assert!(lines[20].contains("demo$ ls"), "labelled demo prompt under output: {}", lines[20]);
        assert!(!lines[27].contains("$ ls"), "not at pane bottom: {}", lines[27]);
        assert!(!lines[27].contains('┴'), "borderless bottom (#351): {}", lines[27]);
        // Empty input: normal shell PS1 + cursor, no
        // placeholder text (#96).
        let app = App { selected: 0, focus_pane: FocusPane::Pane, input: String::new(), input_cursor: 0, split: None, ..Default::default() };
        let text = draw_text(&cfg, &app);
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[20].contains("$ ") || lines[20].contains("# "),
            "PS1 under output: {}", lines[20]
        );
        assert!(!text.contains("type command"), "no placeholder:\n{text}");
        // Bars off: frame fills the height, no chrome rows.
        let cfg = config::Config {
            show_tab_bar: false,
            show_status_bar: false,
            ..config::Config::default()
        };
        let text = draw_text(&cfg, &App::default());
        assert!(!text.contains("╭ main ╮") && !text.contains("Sidebar  Tab"), "{text}");
        // #314: no outer corner at the far-left edge.
        assert!(text.lines().next().unwrap().starts_with(" machines"), "{text}");
        // Borderless still draws chrome + titles, no pane glyphs.
        let cfg = config::Config {
            border_style: ratatui_shell::BorderStyle::None,
            ..config::Config::default()
        };
        let text = draw_text(&cfg, &App::default());
        assert!(
            text.contains("Sidebar") && text.contains("machines\u{00b7}demo"),
            "{text}"
        );
        assert!(!text.contains('┬') && !text.contains('├'), "{text}");
        // Sidebar hidden (show_sidebar false / Ctrl+B b):
        // no spaces/machines column, main pane takes the
        // full width from column 0, status hints say how to
        // bring it back.
        let cfg = config::Config {
            sidebar_visible: false,
            ..config::Config::default()
        };
        let text = draw_text(&cfg, &App::default());
        assert!(
            !text.contains("machines\u{00b7}demo"),
            "sidebar hidden:\n{text}"
        );
        assert!(!text.contains("machines"), "sidebar hidden:\n{text}");
        assert!(
            text.lines().nth(1).unwrap().starts_with(" t1 claude"),
            "main pane full width, borderless left edge (#314): {}",
            text.lines().nth(1).unwrap()
        );
        assert!(text.contains("t1 claude"), "{text}");
    }

    #[test]
    fn report_issue_menu_and_effects() {
        // Tab button removed (#398); menu row + effects stay.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let app = App::default();
        let layout = LayoutState::from_cfg(&cfg);
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(items.iter().any(|(label, _, k, e)| {
            label == "report issue" && *k == ChromeKind::ReportIssue && *e
        }), "menu report row");
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        assert!(!chrome_targets(frame, &cfg, &app, &snap, &layout)
            .iter().any(|t| t.kind == ChromeKind::ReportIssue),
            "no tab-bar report target");
        let args = Args { demo: true, ..Args::default() };
        let effects = report_issue_effects(&args, &snap);
        assert_eq!(effects.len(), 2);
        match &effects[1] {
            ratatui_shell::HostEffect::OpenUrl(url) => assert!(
                url.starts_with("https://github.com/jshawnwang/herdr-rtui/issues/new"),
                "{url}"
            ),
            other => panic!("expected OpenUrl, got {other:?}"),
        }
    }

    #[test]
    fn needs_you_strip_geometry_click_and_next_action() {
        // Demo: codex blocked -> strip; spaces non-empty,
        // live-ish demo -> no next-action line.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let strip = needs_you_strip(&snap, &cfg).expect("blocked strip");
        assert!(strip.starts_with("! 1 needs you: codex"), "{strip}");
        assert!(strip.contains("Alt+") && strip.contains("click next"), "{strip}");
        // Geometry: strip reserves a row, pane shrinks,
        // calm reserves nothing.
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let geo = pane_geometry_strips(frame, &cfg, &layout, 1);
        let calm_geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.strips.height, 1);
        assert_eq!(geo.strips.y, geo.status_bar.y - 1);
        assert_eq!(geo.pane_area.height, calm_geo.pane_area.height - 1);
        assert_eq!(calm_geo.strips.height, 0);
        // Click strip row jumps; other rows do not.
        assert!(needs_you_strip_at(&geo, &snap, 5, geo.strips.y));
        assert!(!needs_you_strip_at(&geo, &snap, 5, geo.strips.y - 1));
        assert!(!needs_you_strip_at(&calm_geo, &snap, 5, calm_geo.status_bar.y - 1));
        // Alt cycle wraps both ways.
        let blocked = blocked_indices(&snap);
        assert_eq!(blocked_jump(&snap, *blocked.last().unwrap(), 1), blocked.first().copied());
        assert_eq!(blocked_jump(&snap, blocked[0], -1), blocked.last().copied());
        assert_eq!(blocked_jump(&snap, 0, 1), blocked_indices(&snap).first().copied());
        assert!(next_action_line(&snap, &App::default(), &cfg).is_none());
        // No blocked -> no strip, no jump.
        let mut calm = snap.clone();
        for t in &mut calm.terminals { t.status = Some("idle".into()); }
        assert!(needs_you_strip(&calm, &cfg).is_none());
        assert_eq!(blocked_jump(&calm, 0, 1), None);
        // Empty live -> next action.
        let mut empty = snap.clone();
        empty.live = true; empty.hc_missing = false; empty.terminals.clear();
        let line = next_action_line(&empty, &App::default(), &cfg).unwrap();
        assert!(line.contains("no panes") && line.contains("Enter"), "{line}");
        // No hc -> next action with remedy.
        let mut missing = snap.clone();
        missing.hc_missing = true;
        assert!(next_action_line(&missing, &App::default(), &cfg)
            .unwrap().contains("hc_path"));
    }

    #[test]
    fn herdr_data_carries_selection_and_output() {
        let snap = hc::demo_snapshot("test");
        let mut app = App::default();
        app.select_next(snap.terminals.len());
        app.focus(snap.terminals.len());
        let args = Args { demo: true, cfg: config::Config::default(), ..Args::default() };
        let data = herdr_data(&snap, &app, &args);
        assert!(data.report_url.starts_with("https://github.com/"), "{}", data.report_url);
        assert!(data.report_markdown.contains("Diagnostics"));
        assert_eq!(data.selected.as_deref(), Some("t2"));
        assert!(data.focused);
        assert_eq!(data.terminals[0].address, "t1");
        assert!(!data.terminals[0].output.is_empty());
        // #152: default prefix + host help sections for mods.
        assert_eq!(data.prefix, "ctrl+b");
        assert_eq!(data.prefix_label, "Ctrl+B");
        assert!(data
            .help_sections
            .iter()
            .any(|s| s.title == "Prefix: Ctrl+B, then"));
    }

    #[test]
    fn herdr_data_help_follows_configured_prefix_152() {
        // Remapped prefix: mod-facing help names Ctrl+A and
        // never claims Ctrl+B (example-help hard-coded it).
        let snap = hc::demo_snapshot("test");
        let app = App::default();
        let mut cfg = config::Config::default();
        cfg.prefix = config::parse_chord("ctrl+a").unwrap();
        let args = Args { demo: true, cfg, ..Args::default() };
        let data = herdr_data(&snap, &app, &args);
        assert_eq!(data.prefix, "ctrl+a");
        assert_eq!(data.prefix_label, "Ctrl+A");
        let titles: Vec<&str> =
            data.help_sections.iter().map(|s| s.title.as_str()).collect();
        assert!(titles.contains(&"Prefix: Ctrl+A, then"), "{titles:?}");
        assert!(
            !titles.iter().any(|t| t.contains("Ctrl+B")),
            "{titles:?}"
        );
    }
    #[test]
    fn resize_hit_test_and_clamps() {
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        // Shared sidebar/terminal border is column 27; the
        // border + one outside cell grab it, the sidebar
        // interior (26) stays clickable content.
        for x in [27, 28] {
            assert_eq!(resize_hit(&geo, &cfg, x, 10), Some(ResizeKind::Sidebar), "x={x}");
        }
        assert_eq!(resize_hit(&geo, &cfg, 26, 10), None, "sidebar interior: click");
        assert_eq!(resize_hit(&geo, &cfg, 25, 10), None, "outside tolerance: select/click");
        // Docked mod: first inner column/row is content (a
        // Button label starts there), never a resize grab.
        for (dock, size) in [(ModDock::Right, 32), (ModDock::Bottom, 12), (ModDock::Left, 32), (ModDock::Top, 12)] {
            let layout = LayoutState { sidebar_width: 28, mod_dock: dock, mod_size: size, mod_name: Some("m".into()) };
            let geo = pane_geometry(frame, &cfg, &layout);
            let (ix, iy) = match dock {
                ModDock::Right => (geo.main.x + 1, geo.main.y + 5),
                ModDock::Left => (geo.main.x + geo.main.width - 2, geo.main.y + 5),
                ModDock::Bottom => (geo.main.x + 5, geo.main.y + 1),
                _ => (geo.main.x + 5, geo.main.y + geo.main.height - 2),
            };
            assert_eq!(resize_hit(&geo, &cfg, ix, iy), None, "{dock:?} interior click");
            let (bx, by) = match dock {
                ModDock::Right => (geo.main.x, geo.main.y + 5),
                ModDock::Left => (geo.main.x + geo.main.width - 1, geo.main.y + 5),
                ModDock::Bottom => (geo.main.x + 5, geo.main.y),
                _ => (geo.main.x + 5, geo.main.y + geo.main.height - 1),
            };
            assert_eq!(resize_hit(&geo, &cfg, bx, by), Some(ResizeKind::Split), "{dock:?} border grabs");
        }
        assert_eq!(resize_hit(&geo, &cfg, 60, 10), None);
        assert_eq!(resize_hit(&geo, &cfg, 27, 0), None, "tab bar row is not a separator");
        assert_eq!(resize_hit(&geo, &cfg, 27, 29), None, "status bar row neither");
        // Hidden sidebar: no separator to grab, main is full width.
        let cfg = config::Config { sidebar_visible: false, ..config::Config::default() };
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.sidebar.width, 0);
        assert_eq!(geo.output.unwrap().x, 0);
        assert_eq!(geo.output.unwrap().width, 100, "terminal full width, no mod");
        assert_eq!(resize_hit(&geo, &cfg, 0, 10), None);
        assert_eq!(resize_hit(&geo, &cfg, 27, 10), None);
        // Sidebar clamp: floor 16, cap 60% of frame.
        assert_eq!(clamp_sidebar_width(4, 100), 16);
        assert_eq!(clamp_sidebar_width(34, 100), 34);
        assert_eq!(clamp_sidebar_width(90, 100), 50);
        assert_eq!(clamp_sidebar_width(90, 40), 20);
        assert_eq!(clamp_sidebar_width(90, 20), 16, "tiny frame keeps floor");
        // Dragging the separator moves the width live, clamped.
        let mut layout = layout;
        apply_resize_drag(&mut layout, ResizeDrag{kind:ResizeKind::Sidebar,offset:0}, &geo, frame, 39, 10);
        assert_eq!(layout.sidebar_width, 40);
        apply_resize_drag(&mut layout, ResizeDrag{kind:ResizeKind::Sidebar,offset:0}, &geo, frame, 99, 10);
        assert_eq!(layout.sidebar_width, 50);
        apply_resize_drag(&mut layout, ResizeDrag{kind:ResizeKind::Sidebar,offset:0}, &geo, frame, 0, 10);
        assert_eq!(layout.sidebar_width, 16);
    }

    #[test]
    fn click_focuses_pane_and_selects_terminal() {
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        // Default (#195): sidebar rows select, main area is
        // the terminal (no mod pane to click).
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        // Terminal row click selects + focuses terminal pane (#68).
        let rows = [
            SidebarRow::Terminal(0),
            SidebarRow::Terminal(1),
            SidebarRow::Terminal(2),
            SidebarRow::Machine(0),
            SidebarRow::Space(0),
        ];
        assert_eq!(pane_at(&geo, &cfg, 5, geo.sidebar.y + 1, &rows),
                   Some((FocusPane::Pane, Some(SidebarHit::Terminal(0)))));
        assert_eq!(pane_at(&geo, &cfg, 5, geo.sidebar.y + 3, &rows),
                   Some((FocusPane::Pane, Some(SidebarHit::Terminal(2)))));
        // #71: machine row click selects the machine, sidebar focus.
        assert_eq!(
            pane_at(&geo, &cfg, 5, geo.sidebar.y + 4, &rows),
            Some((FocusPane::Sidebar, Some(SidebarHit::Machine(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, 5, geo.sidebar.y + 9, &rows),
            Some((FocusPane::Sidebar, None))
        );
        assert_eq!(
            pane_at(&geo, &cfg, 60, 10, &rows),
            Some((FocusPane::Pane, None))
        );
        assert_eq!(pane_at(&geo, &cfg, 60, 0, &rows), None, "tab bar");
        // Right dock: dock click focuses Mod, terminal click Pane.
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Right, mod_size: 32, mod_name: Some("braille-clock".into()) };
        let geo = pane_geometry(frame, &cfg, &layout);
        let out = geo.output.unwrap();
        assert_eq!(pane_at(&geo, &cfg, out.x + 5, out.y + 2, &rows),
                   Some((FocusPane::Pane, None)));
        assert_eq!(pane_at(&geo, &cfg, geo.main.x + 5, geo.main.y + 2, &rows),
                   Some((FocusPane::Mod, None)));
        // #59: shared border column focuses the terminal side.
        assert_eq!(pane_at(&geo, &cfg, out.x, out.y + 2, &rows),
                   Some((FocusPane::Pane, None)), "sidebar/terminal border -> pane");
        assert_eq!(pane_at(&geo, &cfg, geo.main.x, geo.main.y + 2, &rows),
                   Some((FocusPane::Pane, None)), "dock border -> pane (output first)");
        assert_eq!(pane_at(&geo, &cfg, 5, out.y + 9, &rows),
                   Some((FocusPane::Sidebar, None)), "sidebar body -> sidebar");
    }

    fn dock_layout(dock: ModDock, size: u16) -> LayoutState {
        LayoutState {
            sidebar_width: 22,
            mod_dock: dock,
            mod_size: size,
            mod_name: Some("test-mod".into()),
        }
    }

    #[test]
    fn default_no_mod_geometry_195() {
        // #195 acceptance 1: sidebar + terminal full main
        // height, no mod strip/pane, terminal largest.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState::from_cfg(&cfg);
        assert_eq!(layout.mod_dock, ModDock::Hidden);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.dock, ModDock::Hidden);
        assert_eq!(geo.main.width, 0, "no mod pane");
        let output = geo.output.expect("terminal pane");
        assert_eq!(output.height, geo.pane_area.height, "full main height");
        assert_eq!(output.y, geo.pane_area.y);
        assert!(output.width > geo.sidebar.width, "terminal largest");
        assert_eq!(resize_hit(&geo, &cfg, 60, 10), None, "no dock separator");
    }

    #[test]
    fn right_bottom_main_none_placement_195() {
        // #195 acceptance 2: manifest place decides geometry.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 120, 40);
        // Right: new right split at size cols (clock 32).
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::Right, 32));
        assert_eq!(geo.dock, ModDock::Right);
        assert_eq!(geo.main.width, 32);
        assert_eq!(geo.main.x + geo.main.width, 120, "flush right");
        assert_eq!(geo.main.height, geo.pane_area.height);
        let output = geo.output.unwrap();
        assert!(output.width >= MIN_TERMINAL_WIDTH, "terminal usable: {}", output.width);
        assert_eq!(output.x + output.width - 1, geo.main.x, "shared border col");
        // Bottom: bottom split at size rows (monitor 14).
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::Bottom, 14));
        assert_eq!(geo.dock, ModDock::Bottom);
        assert_eq!(geo.main.height, 14);
        assert_eq!(geo.main.y + geo.main.height, geo.pane_area.y + geo.pane_area.height);
        let output = geo.output.unwrap();
        assert_eq!(output.y + output.height - 1, geo.main.y, "shared border row");
        assert!(output.height >= MIN_TERMINAL_HEIGHT);
        // Main: layout preset replaces the main area.
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::Main, 0));
        assert_eq!(geo.dock, ModDock::Main);
        assert!(geo.output.is_none(), "no separate terminal pane");
        assert_eq!(geo.main.height, geo.pane_area.height);
        // None: enabled, no pane, terminal full area.
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::None, 0));
        assert_eq!(geo.dock, ModDock::None);
        assert_eq!(geo.main.width, 0);
        assert_eq!(geo.output.unwrap().height, geo.pane_area.height);
        // Manifest mapping + size conversion (cells vs px).
        assert_eq!(ModDock::from_place(Some("right")), ModDock::Right);
        assert_eq!(ModDock::from_place(Some("bottom")), ModDock::Bottom);
        assert_eq!(ModDock::from_place(Some("main")), ModDock::Main);
        assert_eq!(ModDock::from_place(Some("none")), ModDock::None);
        assert_eq!(ModDock::from_place(None), ModDock::Right);
        assert_eq!(dock_size_cells(Some(32.0), ModDock::Right), 32);
        assert_eq!(dock_size_cells(Some(320.0), ModDock::Right), 32, "upstream px");
        assert_eq!(dock_size_cells(Some(14.0), ModDock::Bottom), 14);
        assert_eq!(dock_size_cells(None, ModDock::Right), 36);
    }

    #[test]
    fn toggle_off_restores_full_terminal_195() {
        // #195 acceptance 3: closing the mod (picker None /
        // re-select) restores the full-width terminal.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 120, 40);
        let mut layout = dock_layout(ModDock::Right, 32);
        let docked = pane_geometry(frame, &cfg, &layout).output.unwrap();
        layout.close_mod();
        assert_eq!(layout.mod_dock, ModDock::Hidden);
        assert!(layout.mod_name.is_none());
        let geo = pane_geometry(frame, &cfg, &layout);
        let output = geo.output.unwrap();
        assert_eq!(geo.main.width, 0);
        assert!(output.width > docked.width, "terminal regains dock width");
        assert_eq!(output.height, geo.pane_area.height);
    }

    #[test]
    fn narrow_fallback_bottom_split_195() {
        // #195 acceptance 5: sidebar 22 + clock 32 on an
        // 80-col frame would leave a 26-col terminal, under
        // the 40-col minimum, so the dock falls back to a
        // bottom split; widening restores the right split
        // with the saved size untouched.
        let cfg = config::Config::default();
        let layout = dock_layout(ModDock::Right, 32);
        let narrow = ratatui::layout::Rect::new(0, 0, 80, 30);
        let geo = pane_geometry(narrow, &cfg, &layout);
        assert_eq!(geo.dock, ModDock::Bottom, "fallback dock");
        assert_eq!(geo.main.height, NARROW_FALLBACK_HEIGHT);
        let output = geo.output.unwrap();
        assert!(output.width >= MIN_TERMINAL_WIDTH, "terminal width kept: {}", output.width);
        assert!(output.height >= MIN_TERMINAL_HEIGHT, "terminal height kept");
        assert_eq!(layout.mod_size, 32, "saved right size untouched");
        let wide = ratatui::layout::Rect::new(0, 0, 120, 30);
        let geo = pane_geometry(wide, &cfg, &layout);
        assert_eq!(geo.dock, ModDock::Right, "right split restored");
        assert_eq!(geo.main.width, 32);
    }

    #[test]
    fn dock_resize_hit_drag_and_step_195() {
        // #195 acceptance 4: separator hit, drag and {/}
        // stepping resize the dock in cells, clamped.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 120, 40);
        let mut layout = dock_layout(ModDock::Right, 32);
        let geo = pane_geometry(frame, &cfg, &layout);
        for x in [geo.main.x - 1, geo.main.x] {
            assert_eq!(resize_hit(&geo, &cfg, x, 10), Some(ResizeKind::Split), "x={x}");
        }
        // First inner column is mod content, not a grab.
        assert_eq!(resize_hit(&geo, &cfg, geo.main.x + 1, 10), None);
        assert_eq!(resize_hit(&geo, &cfg, geo.main.x + 5, 10), None);
        // Drag left grows the dock, right shrinks it.
        let drag = start_resize_drag(&geo, ResizeKind::Split, geo.main.x, 10);
        apply_resize_drag(&mut layout, drag, &geo, frame, geo.main.x - 8, 10);
        assert_eq!(layout.mod_size, 40);
        apply_resize_drag(&mut layout, drag, &geo, frame, geo.main.x + 8, 10);
        assert_eq!(layout.mod_size, 24);
        apply_resize_drag(&mut layout, drag, &geo, frame, 119, 10);
        assert_eq!(layout.mod_size, 16, "clamped floor");
        // Bottom dock drag + keyboard steps.
        let mut layout = dock_layout(ModDock::Bottom, 14);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(resize_hit(&geo, &cfg, 60, geo.main.y), Some(ResizeKind::Split));
        let drag = start_resize_drag(&geo, ResizeKind::Split, 60, geo.main.y);
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, geo.main.y - 4);
        assert_eq!(layout.mod_size, 18);
        assert_eq!(step_dock_size(32, true, ModDock::Right), 34);
        assert_eq!(step_dock_size(32, false, ModDock::Right), 30);
        assert_eq!(step_dock_size(80, true, ModDock::Right), 80);
        assert_eq!(step_dock_size(16, false, ModDock::Right), 16);
        assert_eq!(step_dock_size(14, true, ModDock::Bottom), 15);
        assert_eq!(step_dock_size(5, false, ModDock::Bottom), 5);
    }

    #[test]
    fn resize_drag_both_directions_no_jump() {
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        // Grab sidebar at tolerance edge x=28 (sep 27): no jump,
        // one cell left shrinks, back right grows again.
        let mut layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Bottom, mod_size: 14, mod_name: Some("example-monitor".into()) };
        let geo = pane_geometry(frame, &cfg, &layout);
        let drag = start_resize_drag(&geo, ResizeKind::Sidebar, 28, 10);
        apply_resize_drag(&mut layout, drag, &geo, frame, 28, 10);
        assert_eq!(layout.sidebar_width, 28, "grab must not jump");
        apply_resize_drag(&mut layout, drag, &geo, frame, 27, 10);
        assert_eq!(layout.sidebar_width, 27, "drag left shrinks");
        apply_resize_drag(&mut layout, drag, &geo, frame, 30, 10);
        assert_eq!(layout.sidebar_width, 30, "drag right grows");
        apply_resize_drag(&mut layout, drag, &geo, frame, 26, 10);
        assert_eq!(layout.sidebar_width, 26, "and back left");
        // Dock: grab one row below separator, move up/down.
        let geo = pane_geometry(frame, &cfg, &layout);
        let sep = geo.main.y;
        let drag = start_resize_drag(&geo, ResizeKind::Split, 60, sep + 1);
        let before = layout.mod_size;
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, sep + 1);
        assert_eq!(layout.mod_size, before, "dock grab must not jump");
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, sep - 2);
        assert!(layout.mod_size > before, "drag up grows bottom dock");
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, sep + 4);
        assert!(layout.mod_size < before, "drag down shrinks bottom dock");
        // Stored width beyond this frame: keyboard both ways
        // move from the effective width immediately.
        assert_eq!(step_sidebar_width(60, -2, 60), 28);
        assert_eq!(step_sidebar_width(60, 2, 60), 30);
        assert_eq!(step_sidebar_width(16, 2, 100), 18);
        assert_eq!(step_sidebar_width(18, -2, 100), 16);
        let mut l = LayoutState { sidebar_width: 60, mod_dock: ModDock::Right, mod_size: 32, mod_name: None };
        l.normalize(60);
        assert_eq!(l.sidebar_width, 30);
    }

    #[test]
    fn shell_prompt_ps1_from_output() {
        // #96: normal PS1, extracted from the terminal's own
        // last prompt line; that line is not duplicated.
        assert_eq!(parse_shell_prompt("$").as_deref(), Some("$ "));
        assert_eq!(parse_shell_prompt("~ #").as_deref(), Some("~ # "));
        assert_eq!(
            parse_shell_prompt("user@host:~$").as_deref(),
            Some("user@host:~$ ")
        );
        assert_eq!(
            parse_shell_prompt("[root@host /work]#").as_deref(),
            Some("[root@host /work]# ")
        );
        assert_eq!(parse_shell_prompt("hello from t1"), None);
        assert_eq!(parse_shell_prompt("total 100$"), None);
        assert_eq!(parse_shell_prompt("$ echo hi"), None, "history, not current prompt");
        let out = vec!["echo REAL".into(), "REAL".into(), "~ # ".into(), "".into()];
        assert_eq!(shell_prompt(&out), ("~ # ".into(), 2));
        let (fallback, len) = shell_prompt(&["working".into()]);
        assert!(fallback == "$ " || fallback == "# ", "{fallback:?}");
        assert_eq!(len, 1);
    }

    #[test]
    fn long_shell_prompt_cursor_at_end() {
        // #284: an 84-char prompt (user@host + versioned dir)
        // was rejected by the old 80-char cap, so the prompt
        // stayed in output and the cursor sat on a synthetic
        // `$ ` row below it instead of at the prompt's end.
        let long = "jshawnwang@cloudshell:~/herdr-rtui-v0.2.10-pr283-12142339-x86_64-unknown-linux-musl$";
        assert_eq!(long.chars().count(), 84);
        assert_eq!(
            parse_shell_prompt(long).as_deref(),
            Some(format!("{long} ").as_str())
        );
        // Still longer prompts, up to the hc screen width.
        let longer = format!("user@host:~/{}$", "deep-dir/".repeat(16));
        assert!(longer.chars().count() > 140, "{}", longer.len());
        assert_eq!(
            parse_shell_prompt(&longer).as_deref(),
            Some(format!("{longer} ").as_str())
        );
        // Past the cap, and the false positives, stay rejected.
        let too_long = format!("user@host:~/{}$", "a".repeat(220));
        assert_eq!(parse_shell_prompt(&too_long), None);
        assert_eq!(parse_shell_prompt("the total price is 100$"), None, "sentence/price");
        assert_eq!(parse_shell_prompt("$ echo a very long history line here"), None);
        // The long prompt line becomes the input row: output
        // above it only, no duplicated prompt, no fallback.
        let out = vec!["echo hi".into(), "hi".into(), long.into()];
        assert_eq!(shell_prompt(&out), (format!("{long} "), 2));

        // Drawn row: full prompt + cursor at its end when it
        // fits with typing room (100 cols: 85 prompt + 15
        // typing; the old half-pane cap showed only 50).
        let cfg = config::Config::default();
        let row = |app: &App, width: u16, prompt: &str| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 1)).unwrap();
            let mut cur = None;
            term.draw(|f| {
                cur = draw_input_row(
                    f,
                    ratatui::layout::Rect::new(0, 0, width, 1),
                    app,
                    &cfg,
                    prompt,
                );
            })
            .unwrap();
            let buf = term.backend().buffer().clone();
            let text: String = (0..width).map(|x| buf[(x, 0)].symbol()).collect();
            (cur, text)
        };
        let prompt = format!("{long} ");
        let mut app = App::default();
        assert!(app.focus(1));
        let (cur, text) = row(&app, 100, &prompt);
        assert_eq!(cur, Some((85, 0)), "cursor right after the full prompt");
        assert!(text.starts_with(&prompt), "{text:?}");
        // Typing lands after the prompt on the same row.
        for c in "echo hi".chars() {
            app.type_char(c);
        }
        let (cur, text) = row(&app, 100, &prompt);
        assert_eq!(cur, Some((92, 0)));
        assert!(text.starts_with(&format!("{prompt}echo hi")), "{text:?}");
        // Narrow pane: left-truncate, tail ($ + space) and
        // cursor visible, typing room kept.
        let (cur, text) = row(&app, 60, &prompt);
        assert_eq!(prompt_budget(60), 48);
        assert!(text.starts_with('…'), "{text:?}");
        assert!(text.contains("$ echo hi"), "{text:?}");
        assert_eq!(cur, Some((55, 0)), "48 prompt + 7 typed");
        // Long typing on a narrow pane scrolls, cursor stays
        // in the row instead of running off the edge.
        app.input = "echo hello world again".into();
        app.input_cursor = app.input.chars().count();
        let (cur, text) = row(&app, 60, &prompt);
        let (cx, _) = cur.expect("focused cursor");
        assert!(cx < 60, "cursor {cx} inside the 60-cell row");
        assert!(text.contains('$'), "{text:?}");
    }

    #[test]
    fn new_pane_demo_split_draw_and_click() {
        // #78: demo new pane is labelled, unique, split shows
        // both terminals with input in the selected (new) one.
        let mut snap = hc::demo_snapshot("test");
        let idx = demo_new_terminal(&mut snap);
        assert_eq!(snap.terminals.len(), 4);
        assert!(snap.terminals[idx].label.contains("(demo)"));
        assert!(snap.terminals[idx].detail.contains("new pane"));
        let idx2 = demo_new_terminal(&mut snap);
        assert_ne!(snap.terminals[idx].address, snap.terminals[idx2].address);

        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let geo = pane_geometry(ratatui::layout::Rect::new(0, 0, 100, 30), &cfg, &layout);
        let output = geo.output.unwrap();
        let pair = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        let rects = pair.rects(output, true);
        assert!(rects[0].1.width >= 10 && rects[1].1.width >= 10);
        assert!(rects[1].1.x > rects[0].1.x);
        let pair = PaneTree::pair("t1", SplitDir::Horizontal, "t2");
        let rects = pair.rects(output, true);
        assert!(rects[0].1.height >= 5 && rects[1].1.height >= 5);
        assert!(rects[1].1.y > rects[0].1.y);

        let mut app = App { selected: idx, focus_pane: FocusPane::Pane, ..App::default() };
        app.split = Some(PaneTree::pair(
            &snap.terminals[0].address.clone(),
            SplitDir::Vertical,
            &snap.terminals[idx].address.clone(),
        ));
        // Clicking the first sub-pane selects terminal 0.
        let first = app.split.as_ref().unwrap().rects(output, true)[0].1;
        assert_eq!(
            split_click_index(&geo, &cfg, &app, &snap, first.x + 2, first.y + 2),
            Some(0)
        );
        // Draw: both pane titles visible, PS1 input, no placeholder.
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-split-test-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| { let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app,
            "events: demo", &cfg, None, &layout,
            &mut overlay::OverlayStack::default(), None); }).unwrap();
        let buf = term.backend().buffer();
        let text = (0..buf.area.height).map(|y| (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>().join("\n");
        assert!(text.contains("t1 claude"), "first pane:\n{text}");
        assert!(!text.contains("click to select"), "no hint phrases in titles:\n{text}");
        assert!(!text.contains("typing here"), "no hint phrases in titles:\n{text}");
        assert!(!text.contains("type command"), "no placeholder:\n{text}");
    }

    fn picker_entry(
        name: &str,
        source: config::ModSourceKind,
        main: Option<PathBuf>,
    ) -> config::ModInfo {
        config::ModInfo {
            name: name.into(),
            source,
            dir: PathBuf::from(format!("/mods/{name}")),
            main,
            ..Default::default()
        }
    }

    #[test]
    fn picker_filter_and_navigation_175() {
        // #175: grouped rows, current preselected, filter
        // narrows + resets selection, navigation clamps,
        // scroll window follows the selected row.
        use config::ModSourceKind::{Bundled, Installed};
        let entries = vec![
            picker_entry("braille-clock", Bundled, None),
            picker_entry("example-counter", Bundled, None),
            picker_entry("herdr", Bundled, None),
            picker_entry("my-mod", Installed, None),
        ];
        let mut picker = ModPicker::new(entries, "herdr", true);
        assert_eq!(picker.selected_entry().unwrap().name, "herdr");
        assert_eq!(
            picker.rows(),
            vec![
                PickerRow::NoneEntry,
                PickerRow::Header(Bundled),
                PickerRow::Entry(0),
                PickerRow::Entry(1),
                PickerRow::Entry(2),
                PickerRow::Header(Installed),
                PickerRow::Entry(3),
            ]
        );
        picker.move_sel(1);
        assert_eq!(picker.selected_entry().unwrap().name, "my-mod");
        picker.move_sel(5);
        assert_eq!(picker.selected_entry().unwrap().name, "my-mod", "clamps at end");
        // #195: moving to the top lands on None/close.
        picker.move_sel(-99);
        assert!(picker.selected_is_none());
        assert!(picker.selected_entry().is_none());
        picker.move_sel(1);
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        for c in "clock".chars() {
            picker.push_filter(c);
        }
        assert_eq!(picker.filtered().len(), 1);
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        picker.push_filter('z');
        assert_eq!(picker.rows(), vec![PickerRow::Empty]);
        assert!(picker.selected_entry().is_none());
        picker.pop_filter();
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        // #213: the pre-rename name still finds it.
        for _ in 0.."clock".len() {
            picker.pop_filter();
        }
        for c in "example-clock".chars() {
            picker.push_filter(c);
        }
        assert_eq!(picker.filtered().len(), 1);
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        // Scroll: many entries, small window.
        let many: Vec<config::ModInfo> = (0..30)
            .map(|i| picker_entry(&format!("mod-{i:02}"), Bundled, None))
            .collect();
        let mut picker = ModPicker::new(many, "mod-00", true);
        picker.move_sel(29);
        picker.ensure_visible(10);
        assert!(picker.scroll > 0, "window followed selection");
        assert!(picker.scroll + 10 >= 32, "selected row visible: scroll {}", picker.scroll);
        picker.move_sel(-29);
        picker.ensure_visible(10);
        assert_eq!(picker.scroll, 0);
    }

    #[test]
    fn picker_switch_success_and_failure_keeps_old_175() {
        // #175: switch replaces the watcher only on success;
        // a broken mod keeps the old one running (path +
        // node untouched), never a blank pane.
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-picker-switch-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("good")).unwrap();
        std::fs::create_dir_all(dir.join("bad")).unwrap();
        std::fs::create_dir_all(dir.join("next")).unwrap();
        std::fs::write(
            dir.join("good/mod.js"),
            r#"export default {"type":"text","text":"good mod"};"#,
        )
        .unwrap();
        std::fs::write(dir.join("bad/mod.js"), "export default {{{").unwrap();
        std::fs::write(
            dir.join("next/mod.js"),
            r#"export default {"type":"text","text":"next mod"};"#,
        )
        .unwrap();
        let mut watcher = ModWatcher::new_with(
            dir.join("good/mod.js"),
            HerdrData::default(),
        )
        .unwrap();
        let bad = picker_entry(
            "bad",
            config::ModSourceKind::Installed,
            Some(dir.join("bad/mod.js")),
        );
        let err = switch_mod(&mut watcher, &bad, HerdrData::default())
            .expect_err("broken mod must fail");
        assert!(err.contains("bad failed to load"), "{err}");
        assert_eq!(watcher.path, dir.join("good/mod.js"), "old mod kept");
        // No entry file: honest error, old mod kept.
        let no_entry = picker_entry("ghost", config::ModSourceKind::Bundled, None);
        assert!(switch_mod(&mut watcher, &no_entry, HerdrData::default()).is_err());
        assert_eq!(watcher.path, dir.join("good/mod.js"));
        // Success swaps path + tree.
        let next = picker_entry(
            "next",
            config::ModSourceKind::Bundled,
            Some(dir.join("next/mod.js")),
        );
        assert_eq!(
            switch_mod(&mut watcher, &next, HerdrData::default()).unwrap(),
            "next"
        );
        assert_eq!(watcher.path, dir.join("next/mod.js"));
        assert_eq!(watcher.node.text.as_deref(), Some("next mod"));
    }

    #[test]
    fn layout_switch_in_help_sections_194() {
        // #194: prefix+Shift+l is a core table entry, so the
        // overlay + helpSections() list it dynamically;
        // prefix+l spatial row is untouched; disable changes
        // the claim instead of lying.
        let cfg = config::Config::default();
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("Shift+l"), "{text}");
        assert!(text.contains("switch layout (next; session only)"), "{text}");
        assert!(text.contains("spatial focus left/down/up/right"), "{text}");
        let mut cfg = config::Config::default();
        cfg.hotkey_remap
            .insert("prefix+shift+l".into(), String::new());
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("disabled in settings"), "{text}");
        assert!(
            !text.contains("switch layout (next; session only)"),
            "{text}"
        );
    }

    #[test]
    fn layout_switch_docks_by_place_194_195() {
        // #194 x #195: prefix+L enabling a layout's mod docks
        // it by manifest place/size like the picker (the
        // handler builds LayoutState::docked from the switched
        // entry), replacing whatever dock was open; picker
        // None afterwards closes back to the full terminal.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 160, 36);
        let entry = |name: &str, place: &str, size: f64| config::ModInfo {
            name: name.into(),
            place: Some(place.into()),
            size: Some(size),
            ..Default::default()
        };
        // Right dock open (clock), then layout switch to a
        // place:main preset: dock replaced, main area filled.
        let mut layout =
            LayoutState::docked(&cfg, "braille-clock", &entry("braille-clock", "right", 32.0));
        assert_eq!(layout.mod_dock, ModDock::Right);
        assert_eq!(layout.mod_size, 32);
        layout =
            LayoutState::docked(&cfg, "layout-board", &entry("layout-board", "main", 64.0));
        assert_eq!(layout.mod_dock, ModDock::Main);
        assert_eq!(layout.mod_name.as_deref(), Some("layout-board"));
        let geo = pane_geometry(frame, &cfg, &layout);
        assert!(geo.output.is_none(), "preset fills main area");
        assert_eq!(geo.main.x + geo.main.width, frame.width, "flush right");
        // Layout referencing a right mod opens its right dock
        // at manifest size (saved mod_sizes would win).
        layout = LayoutState::docked(&cfg, "herdr", &entry("herdr", "right", 52.0));
        assert_eq!(layout.mod_dock, ModDock::Right);
        assert_eq!(layout.mod_size, 52);
        assert_eq!(layout.dock_label(), "herdr right 52 cols");
        // Picker None after a layout switch: full terminal.
        layout.close_mod();
        assert_eq!(layout.mod_dock, ModDock::Hidden);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.main.width, 0);
        assert_eq!(geo.output.unwrap().height, geo.pane_area.height);
    }

    #[test]
    fn picker_in_help_sections_and_draw_175() {
        // #175: prefix+m is a core table entry, so help
        // overlay + helpSections() list it; remap/disable
        // change the claim like every other core key.
        let cfg = config::Config::default();
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("mod picker (re-select or none turns mod off)"), "{text}");
        let mut cfg = config::Config::default();
        cfg.hotkey_remap.insert("prefix+m".into(), String::new());
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("disabled in settings"), "{text}");
        assert!(!text.contains("mod picker (dock or float"), "{text}");
        // Drawn overlay: groups, current marker, footer.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_dir = std::env::temp_dir().join(format!(
            "herdr-rtui-picker-draw-test-{}/herdr",
            std::process::id()
        ));
        std::fs::create_dir_all(&mod_dir).unwrap();
        let mod_path = mod_dir.join("mod.js");
        std::fs::write(
            &mod_path,
            r#"export default {"type":"text","text":"header"};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let entries = vec![
            picker_entry("braille-clock", config::ModSourceKind::Bundled, None),
            picker_entry("herdr", config::ModSourceKind::Bundled, None),
            picker_entry("my-mod", config::ModSourceKind::Installed, None),
        ];
        let app = App {
            picker: Some(ModPicker::new(entries, "herdr", true)),
            ..App::default()
        };
        let cfg = config::Config::default();
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", &cfg, None, &LayoutState::from_cfg(&cfg), &mut overlay::OverlayStack::default(), None);
        })
        .unwrap();
        let buf = term.backend().buffer();
        let frame = (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(frame.contains("mods — Enter open/close, none turns all off"), "{frame}");
        assert!(frame.contains("(none — turn off mods)"), "none row: {frame}");
        assert!(frame.contains("Bundled"), "{frame}");
        assert!(frame.contains("Installed"), "{frame}");
        assert!(frame.contains("herdr ●"), "current marked: {frame}");
        assert!(frame.contains("Shift+S default"), "{frame}");
        assert!(frame.contains("Overlay"), "status pill: {frame}");
    }


    #[test]
    fn mod_input_keys_and_cycle() {
        // #413: pane-line editing chords, plain typing is
        // insert, unknown chords swallow; Tab cycle wraps
        // in render order.
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let op = |c, m| mod_input_op(&KeyEvent::new(c, m), false);
        let top = |c, m| mod_input_op(&KeyEvent::new(c, m), true);
        assert_eq!(op(KeyCode::Char('x'), KeyModifiers::NONE),
            Some(("insert", "x".into())));
        assert_eq!(op(KeyCode::Char('\u{4e2d}'), KeyModifiers::NONE),
            Some(("insert", "\u{4e2d}".into())));
        assert_eq!(op(KeyCode::Enter, KeyModifiers::NONE).unwrap().0, "submit");
        assert_eq!(op(KeyCode::Char('a'), KeyModifiers::CONTROL).unwrap().0, "home");
        assert_eq!(op(KeyCode::Char('u'), KeyModifiers::CONTROL).unwrap().0, "kill_line");
        assert_eq!(op(KeyCode::Char('w'), KeyModifiers::CONTROL).unwrap().0, "delete_word");
        assert_eq!(op(KeyCode::Char('q'), KeyModifiers::CONTROL), None);
        assert_eq!(op(KeyCode::Char('q'), KeyModifiers::ALT), None);
        assert_eq!(op(KeyCode::Up, KeyModifiers::NONE), None);
        // Textarea: Enter newline, Ctrl/Alt+Enter + Ctrl+J
        // submit, Up/Down move.
        assert_eq!(top(KeyCode::Enter, KeyModifiers::NONE).unwrap().0, "newline");
        assert_eq!(top(KeyCode::Enter, KeyModifiers::CONTROL).unwrap().0, "submit");
        assert_eq!(top(KeyCode::Enter, KeyModifiers::ALT).unwrap().0, "submit");
        assert_eq!(top(KeyCode::Char('j'), KeyModifiers::CONTROL).unwrap().0, "submit");
        assert_eq!(top(KeyCode::Up, KeyModifiers::NONE).unwrap().0, "up");
        assert_eq!(top(KeyCode::Down, KeyModifiers::NONE).unwrap().0, "down");
        let node = ratatui_shell::v_flex(vec![
            ratatui_shell::input("input-1", ""),
            ratatui_shell::input("input-2", ""),
        ]);
        assert_eq!(mod_input_cycle(&node, "input-1", true).as_deref(), Some("input-2"));
        assert_eq!(mod_input_cycle(&node, "input-2", true).as_deref(), Some("input-1"));
        assert_eq!(mod_input_cycle(&node, "input-1", false).as_deref(), Some("input-2"));
    }

    #[test]
    fn close_nothing_hint_names_mod_picker_route() {
        // prefix+x semantics kept (split, else tab, never the
        // mod dock); only the nothing-to-close hint changes.
        assert_eq!(
            close_nothing_hint(true, "Ctrl+B"),
            "last tab · x won't close mod — Ctrl+B m → None closes it"
        );
        assert_eq!(
            close_nothing_hint(false, "Ctrl+B"),
            "last tab — Ctrl+B c opens another"
        );
        // Configured prefix is named, never hard-coded Ctrl+B.
        assert_eq!(
            close_nothing_hint(true, "Ctrl+A"),
            "last tab · x won't close mod — Ctrl+A m → None closes it"
        );
        // Feedback segment order: detail (last action first)
        // right after the mode pill; idle order unchanged.
        let seg = |feedback: bool| {
            status_line_segments(
                "Mod".into(),
                " hints".into(),
                "│3 terms".into(),
                "│detail".into(),
                None,
                feedback,
            )
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
        };
        assert_eq!(seg(true), ["Mod", "│detail", "│3 terms", " hints"]);
        assert_eq!(seg(false), ["Mod", " hints", "│3 terms", "│detail"]);
    }

    #[test]
    fn close_nothing_hint_readable_at_100_and_80_cols() {
        // Rendered status bar (not just the string): docked
        // mod, Mod focus, last-tab hint as last action. The
        // full hint must survive at 100 cols (it truncated to
        // `last tab — pre…` before) and at a narrow 80 cols.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-ctrlbx-hint-test-{}.js",
            std::process::id()
        ));
        std::fs::write(
            &mod_path,
            r#"export default {"type":"text","text":"clock"};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let cfg = config::Config::default();
        let app = App { focus_pane: FocusPane::Mod, ..Default::default() };
        let layout = LayoutState {
            sidebar_width: 22,
            mod_dock: ModDock::Right,
            mod_size: 32,
            mod_name: Some("paint-clock".into()),
        };
        let hint = close_nothing_hint(true, "Ctrl+B");
        for width in [100u16, 80] {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                let _ = draw(
                    f,
                    &snap,
                    &watcher,
                    &mut hitboxes,
                    Some(&hint),
                    &app,
                    "events: demo",
                    &cfg,
                    None,
                    &layout,
                    &mut overlay::OverlayStack::default(),
                    None,
                );
            })
            .unwrap();
            let buf = term.backend().buffer();
            let status: String = (0..buf.area.width)
                .map(|x| buf[(x, 29)].symbol())
                .collect();
            assert!(
                status.contains(&hint),
                "full hint at {width} cols, status: {status}"
            );
        }
    }

    #[test]
    fn cm_indicator_states_active_and_fixed_slot() {
        use config::IconSet::{Ascii, Unicode};
        // Text: fixed 3 cells in every state and icon set.
        for (state, uni, asc) in [
            (CmState::Off, "CM○", "CMo"),
            (CmState::On, "CM○", "CMo"),
            (CmState::Blocked, "CM!", "CM!"),
            (CmState::Error, "CM×", "CMx"),
            (CmState::HandoverRunning, "CM●", "CM*"),
            (CmState::HandoverWaiting, "CM⇅", "CMv"),
        ] {
            assert_eq!(cm_indicator(state, Unicode), uni);
            assert_eq!(cm_indicator(state, Ascii), asc);
            assert_eq!(display_width(&cm_indicator(state, Unicode)), 3);
            assert_eq!(display_width(&cm_indicator(state, Ascii)), 3);
        }
        // State: off wins, then error, then not-live blocked.
        assert_eq!(cm_state(false, true, true), CmState::Off);
        assert_eq!(cm_state(true, true, true), CmState::Error);
        assert_eq!(cm_state(true, false, false), CmState::Blocked);
        assert_eq!(cm_state(true, false, true), CmState::On);
        // Handover hint only when on + live; error/blocked win.
        assert_eq!(
            cm_state_handover(true, false, true, 1),
            CmState::HandoverRunning
        );
        assert_eq!(
            cm_state_handover(true, false, true, 2),
            CmState::HandoverWaiting
        );
        assert_eq!(
            cm_state_handover(true, false, false, 1),
            CmState::Blocked
        );
        assert_eq!(
            cm_state_handover(false, false, true, 2),
            CmState::Off
        );
        // Handover error: red CM× even when hc not live.
        assert_eq!(
            cm_state_handover(true, false, false, 3),
            CmState::Error
        );
        // Idle-on brighter than off.
        assert_ne!(
            cm_style(CmState::On, &config::Config::default()),
            cm_style(CmState::Off, &config::Config::default())
        );
        // Active: docked herdr-cm (incl. embedded label) or
        // overlay; hidden dock / other mods do not count.
        assert!(cm_active(false, Some("herdr-cm"), "herdr-cm", &[]));
        assert!(cm_active(false, None, "herdr-cm (embedded)", &[]));
        assert!(cm_active(true, None, "paint-clock", &["herdr-cm".into()]));
        assert!(!cm_active(true, None, "herdr-cm", &[]));
        assert!(!cm_active(false, Some("paint-clock"), "paint-clock", &[]));
        // Rendered bar at 60/80/100: indicator pinned to the
        // last 3 cells, off (demo, no mod) and blocked (cm
        // docked, demo) alike — the rest never shifts into it.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-cm-indicator-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"cm"};"#)
            .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let cfg = config::Config::default();
        let app = App::default();
        for (layout, want) in [
            (LayoutState::from_cfg(&cfg), "CM○"),
            (
                LayoutState {
                    sidebar_width: 22,
                    mod_dock: ModDock::Right,
                    mod_size: 32,
                    mod_name: Some("herdr-cm".into()),
                },
                "CM!",
            ),
        ] {
            for width in [60u16, 80, 100] {
                let mut term =
                    Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();
                let mut hitboxes = Vec::new();
                term.draw(|f| {
                    let _ = draw(
                        f,
                        &snap,
                        &watcher,
                        &mut hitboxes,
                        None,
                        &app,
                        "events: demo",
                        &cfg,
                        None,
                        &layout,
                        &mut overlay::OverlayStack::default(),
                        None,
                    );
                })
                .unwrap();
                let buf = term.backend().buffer();
                let status: String = (0..buf.area.width)
                    .map(|x| buf[(x, 29)].symbol())
                    .collect();
                assert_eq!(display_width(&status), width as usize, "{width}: {status}");
                assert!(
                    status.ends_with(want),
                    "{want} pinned at {width} cols, status: {status}"
                );
            }
        }
    }

    #[test]
    fn outer_borders_only_internal_dividers() {
        // #314/#351: far-left/far-right/bottom flush panes
        // omit that side (space is expensive; the bottom
        // row above the status bar is interior); internal
        // split leaves keep their dividers.
        let area = ratatui::layout::Rect { x: 0, y: 1, width: 100, height: 20 };
        let r = |x, w| ratatui::layout::Rect { x, y: 1, width: w, height: 20 };
        assert_eq!(
            outer_borders(r(0, 22), area),
            Borders::ALL - Borders::LEFT - Borders::BOTTOM
        );
        assert_eq!(
            outer_borders(r(60, 40), area),
            Borders::ALL - Borders::RIGHT - Borders::BOTTOM
        );
        // Internal leaf not touching the bottom: all sides.
        let leaf = ratatui::layout::Rect { x: 22, y: 1, width: 38, height: 10 };
        assert_eq!(outer_borders(leaf, area), Borders::ALL);
        // Full-area pane: top title line only.
        assert_eq!(outer_borders(r(0, 100), area), Borders::TOP);
        // pane_inner matches the drawn interior: bottom
        // row reclaimed, flush sides not inset.
        let inner = pane_inner(r(22, 78), area, true);
        assert_eq!(
            inner,
            ratatui::layout::Rect { x: 23, y: 2, width: 77, height: 19 }
        );
        assert_eq!(pane_inner(r(0, 100), area, false), r(0, 100));
    }

    #[test]
    fn status_symbols_both_sets_and_vivid_colors() {
        use config::IconSet::{Ascii, Unicode};
        let kinds = [
            (StatusKind::Live, "●", "*"),
            (StatusKind::Working, "●", "*"),
            (StatusKind::Idle, "○", "o"),
            (StatusKind::Demo, "○", "o"),
            (StatusKind::Blocked, "!", "!"),
            (StatusKind::Error, "×", "x"),
            (StatusKind::Done, "✓", "+"),
            (StatusKind::Unknown, "?", "?"),
        ];
        for (kind, uni, asc) in kinds {
            assert_eq!(status_symbol(kind, Unicode), uni, "{kind:?}");
            assert_eq!(status_symbol(kind, Ascii), asc, "{kind:?}");
        }
        assert_eq!(status_kind(Some("working")), Some(StatusKind::Working));
        assert_eq!(status_kind(Some("blocked")), Some(StatusKind::Blocked));
        assert_eq!(status_kind(Some("idle")), Some(StatusKind::Idle));
        assert_eq!(status_kind(Some("done")), Some(StatusKind::Done));
        assert_eq!(status_kind(Some("running")), Some(StatusKind::Working));
        assert_eq!(status_kind(Some("live")), Some(StatusKind::Live));
        assert_eq!(status_kind(Some("weird")), Some(StatusKind::Unknown));
        // #314: needs-you (blocked) is distinct from error in
        // symbol, color, and word; every kind has a word.
        assert_ne!(status_symbol(StatusKind::Blocked, Unicode),
                   status_symbol(StatusKind::Error, Unicode));
        assert_ne!(status_color_hex(StatusKind::Blocked, false),
                   status_color_hex(StatusKind::Error, false));
        for (kind, word) in [
            (StatusKind::Working, "working"),
            (StatusKind::Blocked, "blocked"),
            (StatusKind::Idle, "idle"),
            (StatusKind::Done, "done"),
            (StatusKind::Demo, "demo"),
            (StatusKind::Error, "error"),
            (StatusKind::Unknown, "unknown"),
        ] {
            assert_eq!(status_word(kind), word, "{kind:?}");
        }
        assert_eq!(status_kind(None), None);
        // Vivid state colors keep >=3:1 contrast against the
        // background and chrome of every bundled theme; idle
        // stays dim (energy contrast reads as state).
        let lum = |hex: &str| {
            let v = u32::from_str_radix(&hex[1..], 16).unwrap();
            let lin = |c: u32| {
                let c = c as f32 / 255.0;
                if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255)
        };
        for theme in ["graphite", "ink", "moss", "paper"] {
            let palette = config::preset_palette(theme).unwrap();
            let cfg = config::Config { palette: palette.clone(), ..Default::default() };
            let light = palette_is_light(&cfg);
            assert_eq!(light, theme == "paper", "{theme}");
            for kind in [StatusKind::Live, StatusKind::Blocked, StatusKind::Error, StatusKind::Done] {
                let fg = lum(status_color_hex(kind, light).unwrap());
                for bg_hex in [&palette.background, &palette.chrome] {
                    let bg = lum(bg_hex);
                    let ratio = (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05);
                    assert!(ratio >= 3.0, "{theme} {kind:?} vs {bg_hex}: {ratio:.2}");
                }
                assert!(status_style(kind, &cfg).add_modifier.contains(Modifier::BOLD));
            }
            assert_eq!(status_color_hex(StatusKind::Idle, light), None);
        }
    }

    #[test]
    fn cjk_tab_regions_use_display_width() {
        let mut app = App::default();
        app.tabs[0].name = "你好世界".into(); // 8 cells, 4 chars
        app.tabs.push(TabState::new("shell"));
        let labels = tab_labels(&app);
        assert_eq!(display_width(&labels[0]), 14); // ╭ 1 你好世界 ╮
        let regions = tab_regions(100, &app, 10);
        assert_eq!(regions[0], (3, 17, 0), "CJK tab spans its cells");
        assert_eq!(regions[1].0, 18, "next tab after one gap");
        assert_eq!(tab_at(100, &app, 10, 16), Some(0));
        assert_eq!(tab_at(100, &app, 10, 18), Some(1));
    }

    #[test]
    fn sidebar_word_and_count_policy() {
        // Space audit 5: sidebar word only working/blocked.
        for kind in [
            StatusKind::Live,
            StatusKind::Idle,
            StatusKind::Done,
            StatusKind::Error,
            StatusKind::Unknown,
            StatusKind::Demo,
        ] {
            assert!(!sidebar_word_allowed(kind), "{kind:?}");
        }
        assert!(sidebar_word_allowed(StatusKind::Working));
        assert!(sidebar_word_allowed(StatusKind::Blocked));
        // Drawn sidebar rows: live/idle icon+color only,
        // short working/blocked names keep the word whole.
        let cfg = config::Config::default();
        let text = |line: &Line| {
            line.spans.iter().map(|sp| sp.content.as_ref()).collect::<String>()
        };
        let row = |kind, name| {
            text(&sidebar_status_line("    ", Some(kind), name, 16, Style::default(), &cfg))
        };
        assert_eq!(row(StatusKind::Live, "a1"), "    \u{25cf} a1");
        assert_eq!(row(StatusKind::Idle, "a1"), "    \u{25cb} a1");
        assert_eq!(row(StatusKind::Working, "a1"), "    \u{25cf} a1 working");
        assert_eq!(row(StatusKind::Blocked, "a1"), "    ! a1 blocked");
        // Long name: word does not fit whole at 17-wide
        // sidebar, icon+color still pop (known tradeoff).
        assert_eq!(row(StatusKind::Blocked, "claude"), "    ! claude");
        // Space audit 6: count only when folded.
        assert_eq!(count_label("alpha", 2, false), "alpha");
        assert_eq!(count_label("alpha", 2, true), "alpha (2)");
        assert_eq!(count_label("local", 0, true), "local (0)");
        // Default sidebar width 17 (22 -> 17, item 5).
        assert_eq!(cfg.sidebar_width, 17);
    }

    #[test]
    fn machine_rows_state_count_and_budget() {
        // refs #349: one icon per line (fold marker),
        // identity color on marker+name, unreachable
        // dim/red, needs-you marker amber.
        let cfg = config::Config::default();
        let style = Style::default();
        let text = |line: &Line| {
            line.spans.iter().map(|sp| sp.content.as_ref()).collect::<String>()
        };
        let node = |id: &str, label: &str, state: MachineState, terminals: usize| MachineInfo {
            id: id.into(),
            label: label.into(),
            entry: Some(0),
            terminals,
            status: None,
            state,
            local: id == "local",
        };
        let box_node = node("box", "box", MachineState::Connected, 2);
        let line = machine_row_line(&box_node, false, 20, style, &cfg);
        assert_eq!(text(&line), "\u{25be} box");
        assert_eq!(
            line.spans[0].style.fg, line.spans[1].style.fg,
            "marker + name share identity color"
        );
        assert!(machine_color_hex("box", &cfg).is_some());
        assert_eq!(
            machine_color_hex("box", &cfg),
            machine_color_hex("box", &cfg),
            "same machine, same color"
        );
        let mut down = node("box", "box", MachineState::Unreachable, 0);
        let line = machine_row_line(&down, true, 20, style, &cfg);
        assert_eq!(text(&line), "\u{25b8} box (0)");
        assert_eq!(
            line.spans[0].style.fg,
            status_style(StatusKind::Error, &cfg).fg
        );
        assert_eq!(line.spans[1].style.fg, Some(color(&cfg.palette.dim)));
        down.state = MachineState::Connected;
        down.status = Some("blocked".into());
        let line = machine_row_line(&down, true, 20, style, &cfg);
        assert_eq!(
            line.spans[0].style.fg,
            status_style(StatusKind::Blocked, &cfg).fg,
            "needs-you inside: marker amber even folded"
        );
        // Space row: indent + marker only, no status symbol.
        let sp = SpaceInfo {
            id: SpaceId::new("box", "api"),
            name: "api".into(),
            terminals: 1,
            status: Some("blocked".into()),
        };
        let line = space_row_line(&sp, false, true, 20, &cfg);
        assert_eq!(text(&line), "  \u{25be} api");
        assert_eq!(
            line.spans[1].style.fg,
            status_style(StatusKind::Blocked, &cfg).fg
        );
        // Same space name, two machines: different identity
        // seed; qualified override wins over bare name.
        let mut cfg2 = cfg.clone();
        cfg2.space_colors.insert("api".into(), "#111111".into());
        cfg2.space_colors.insert("box/api".into(), "#222222".into());
        assert_eq!(
            space_color_hex_id(&SpaceId::new("box", "api"), &cfg2).as_deref(),
            Some("#222222")
        );
        assert_eq!(
            space_color_hex_id(&SpaceId::new("local", "api"), &cfg2).as_deref(),
            Some("#111111")
        );
        // 22-cell sidebar budget: ellipsized, never over.
        let long = node(
            "a-very-long-machine-name",
            "a-very-long-machine-name",
            MachineState::Unknown,
            12,
        );
        let line = machine_row_line(&long, false, 20, style, &cfg);
        assert!(display_width(&text(&line)) <= 20, "{}", text(&line));
        assert!(text(&line).contains('\u{2026}'));
        // Empty machine.list: local synthesized, count
        // includes machine-less terminals.
        let mut snap = hc::demo_snapshot("demo");
        snap.machines.clear();
        let nodes = machine_nodes(&snap);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].terminals, 3);
        assert_eq!(
            sidebar_rows(&snap, &App::default())[0],
            SidebarRow::Machine(0)
        );
        // Unconnected machine (refs #349): name only in the
        // sidebar, dim/unreachable state — never the
        // token-like core id or member key (decode-side
        // guarantee tested in hc.rs; here the rendered row).
        let mut snap = hc::demo_snapshot("demo");
        snap.machines = vec![hc::Entry {
            label: "build-box".into(),
            detail: "unconnected".into(),
            address: "build-box".into(),
            output: Vec::new(),
            cwd: None,
            status: Some("unconnected".into()),
            machine: Some("build-box".into()),
            space: None,
            read_error: None,
        }];
        let nodes = machine_nodes(&snap);
        let remote = nodes.iter().find(|n| n.id == "build-box").unwrap();
        assert_eq!(remote.label, "build-box");
        assert_eq!(remote.state, MachineState::Unreachable);
        let line = machine_row_line(remote, false, 20, style, &cfg);
        assert_eq!(text(&line), "\u{25be} build-box");
        assert_eq!(line.spans[1].style.fg, Some(color(&cfg.palette.dim)));
        assert!(!text(&line).contains("core-"));
    }

    #[test]
    fn chrome_fits_widths_60_80_100_120() {
        // Stability contract: fixed budgets, defined shrink
        // (hints long->short, names
        // ellipsize), right marker + mode pill never pushed
        // off, nothing jams the border.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-chrome-widths-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let frame = |cfg: &config::Config, width: u16| -> Vec<String> {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 24)).unwrap();
            let mut hitboxes = Vec::new();
            let app = App::default();
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", cfg, None, &layout, &mut overlay::OverlayStack::default(), None);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.height)
                .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
                .collect()
        };
        let cfg = config::Config::default();
        for width in [60u16, 80, 100, 120] {
            let lines = frame(&cfg, width);
            let top = &lines[0];
            assert!(top.contains("○ demo"), "{width} marker: {top}");
            assert!(!top.contains("Report issue") && !top.contains("report"),
                "{width} no report tab button (#398): {top}");
            // Needs-you strip reserved above status (#398).
            let strip = &lines[lines.len() - 2];
            assert!(strip.contains("needs you: codex"), "{width} strip: {strip}");
            // Pane-header chrome (#301): both splits direct,
            // maximize full-only, close flush right.
            if width >= 80 {
                assert!(lines[1].trim_end().ends_with("|\u{2500}-\u{2500}\u{2197}\u{2500}\u{00d7}"),
                    "{width} pane icons: {}", lines[1]);
            } else {
                assert!(lines[1].trim_end().ends_with("|\u{2500}-\u{2500}\u{00d7}"),
                    "{width} compact pane icons: {}", lines[1]);
            }
            let all = lines.join("\n");
            assert!(!all.contains("[working]") && !all.contains("[blocked]"), "{width}:\n{all}");
            assert!(all.contains("t1 claude"), "{width} name visible:\n{all}");
            // Expanded machine/space rows: no count (audit 6).
            assert!(
                all.contains("\u{25be} local") && !all.contains("local (3)"),
                "{width} machine row:\n{all}"
            );
            assert!(
                !all.contains("Enter new · y copy"),
                "{width} no actions row:\n{all}"
            );
            // Title ellipsized inside its budget, border intact.
            assert!(lines[1].contains("t1 claude ● working · demo"), "{width} title: {}", lines[1]);
            // #314: far-left/far-right outer edges borderless
            // (top/bottom lines flush), internal divider intact.
            assert!(lines[1].trim_end().ends_with('×'), "{width} close flush right: {}", lines[1]);
            for line in &lines[1..lines.len() - 1] {
                let first = line.chars().next().unwrap();
                let last = line.chars().last().unwrap();
                assert!(!"│╭╰├".contains(first), "{width} left edge: {line}");
                assert!(!"│╮╯┤".contains(last), "{width} right edge: {line}");
            }
            assert!(lines[2].contains('┃'), "{width} glow divider (#398): {}", lines[2]);
            // Sidebar at default 17: icon+color, word only
            // where it fits whole for working/blocked —
            // claude/codex names leave no room (audit 5).
            assert!(all.contains("● claude"), "{width} sidebar:\n{all}");
            assert!(all.contains("! codex"), "{width} sidebar:\n{all}");
            assert!(!all.contains("○ shell idle"), "{width} sidebar:\n{all}");
            // Status: pill + short hints + count fit whole.
            let status = lines.last().unwrap();
            assert!(status.starts_with("Sidebar t1"), "{width}: {status}");
            // Status chrome icons (#301) before CM slot.
            if width >= 80 {
                assert!(status.contains("\u{2261}?r\u{25c6}\u{25c0} CM"),
                    "{width} status icons: {status}");
            } else {
                assert!(status.contains("\u{2261}? CM"),
                    "{width} compact status icons: {status}");
            }
            assert!(status.contains("│3 terms"), "{width}: {status}");
            if width < 100 {
                assert!(status.contains("^B?"), "{width} short hints: {status}");
                assert!(!status.contains("Ctrl+B"), "{width} no long prefix in status: {status}");
            }
            if width >= 110 {
                // Status-bar icon+word segment, demo labelled.
                assert!(status.contains("○ demo"), "{width} status seg: {status}");
            }
            // Deterministic: same inputs, identical frame.
            assert_eq!(lines, frame(&cfg, width), "{width} deterministic");
        }
        // ASCII icons: same geometry, ASCII symbols only.
        let ascii = config::Config { icons: config::IconSet::Ascii, ..cfg.clone() };
        let lines = frame(&ascii, 80);
        let all = lines.join("\n");
        assert!(lines[0].contains("o demo"), "ascii marker: {}", lines[0]);
        assert!(all.contains("t1 claude * working · demo"), "ascii title:\n{all}");
        assert!(all.contains("* claude"), "ascii sidebar:\n{all}");
        assert!(!all.contains('●') && !all.contains('○'), "no unicode symbols:\n{all}");
        // Geometry identical across icon sets (hue/shape only).
        let uni = frame(&cfg, 80);
        for (a, b) in uni.iter().zip(&lines) {
            assert_eq!(display_width(a), display_width(b));
        }
    }

    #[test]
    fn space_base_color_deterministic_override_off_geometry() {
        let cfg = config::Config::default();
        // Deterministic: same name, same hue, every call.
        assert_eq!(space_color_hex("api", &cfg), space_color_hex("api", &cfg));
        assert!(SPACE_HUES_DARK.contains(&space_color_hex("api", &cfg).unwrap().as_str()));
        // Override wins; off disables even overrides.
        let mut cfg2 = cfg.clone();
        cfg2.space_colors.insert("api".into(), "#ff8800".into());
        assert_eq!(space_color_hex("api", &cfg2).as_deref(), Some("#ff8800"));
        cfg2.space_color = false;
        assert_eq!(space_color_hex("api", &cfg2), None);
        // Every curated hue keeps >=3:1 vs bundled bg/chrome.
        let lum = |hex: &str| {
            let v = u32::from_str_radix(&hex[1..], 16).unwrap();
            let lin = |c: u32| {
                let c = c as f32 / 255.0;
                if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255)
        };
        for theme in ["graphite", "ink", "moss", "paper"] {
            let palette = config::preset_palette(theme).unwrap();
            let hues = if theme == "paper" { SPACE_HUES_LIGHT } else { SPACE_HUES_DARK };
            for hue in hues {
                for bg_hex in [&palette.background, &palette.chrome] {
                    let (fg, bg) = (lum(hue), lum(bg_hex));
                    let ratio = (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05);
                    assert!(ratio >= 3.0, "{theme} {hue} vs {bg_hex}: {ratio:.2}");
                }
            }
        }
        // fg_on picks readable text on fills.
        assert_eq!(fg_on(Color::Rgb(0xf4, 0x72, 0xb6)), Color::Rgb(0x17, 0x19, 0x1d));
        assert_eq!(fg_on(Color::Rgb(0x25, 0x63, 0xeb)), Color::Rgb(0xff, 0xff, 0xff));
        // Frame: two spaces, different name colors in buffer;
        // geometry identical with space colors off.
        let snap = hc::demo_snapshot("demo");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-space-color-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let frame = |cfg: &config::Config| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            let mut hitboxes = Vec::new();
            let app = App::default();
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", cfg, None, &layout, &mut overlay::OverlayStack::default(), None);
            })
            .unwrap();
            term.backend().buffer().clone()
        };
        let buf = frame(&cfg);
        let row_text = |buf: &ratatui::buffer::Buffer, y: u16| -> String {
            (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
        };
        // Hierarchy rows (refs #349): local machine
        // (row 2), herdr-rtui space (row 3), scratch (row 6).
        assert!(row_text(&buf, 2).contains("\u{25be} local"), "{}", row_text(&buf, 2));
        assert!(row_text(&buf, 3).contains("herdr-rtui"), "{}", row_text(&buf, 3));
        assert!(row_text(&buf, 6).contains("scratch"), "{}", row_text(&buf, 6));
        // Expanded rows carry no count (audit 6).
        assert!(!row_text(&buf, 2).contains("(3)"), "{}", row_text(&buf, 2));
        assert!(!row_text(&buf, 3).contains("(2)"), "{}", row_text(&buf, 3));
        let fg_at = |buf: &ratatui::buffer::Buffer, y: u16, needle: &str| {
            let row = row_text(buf, y);
            let x = row.find(needle).unwrap() as u16;
            buf[(x, y)].fg
        };
        let c1 = fg_at(&buf, 3, "herdr-rtui");
        let c2 = fg_at(&buf, 6, "scratch");
        assert_ne!(c1, c2, "different spaces, different base colors");
        assert_eq!(
            c1,
            color(&space_color_hex_id(&SpaceId::new("local", "herdr-rtui"), &cfg).unwrap())
        );
        // Machine name in its identity color; space marker
        // (the line's one icon, after the 2-cell indent)
        // takes the aggregate blocked color, not identity.
        assert_eq!(
            fg_at(&buf, 2, "local"),
            color(&machine_color_hex("local", &cfg).unwrap())
        );
        assert_eq!(buf[(2, 3)].symbol(), "\u{25be}");
        assert_eq!(Some(buf[(2, 3)].fg), status_style(StatusKind::Blocked, &cfg).fg);
        let off = config::Config { space_color: false, ..cfg.clone() };
        let buf_off = frame(&off);
        for y in 0..24 {
            assert_eq!(row_text(&buf, y), row_text(&buf_off, y), "geometry row {y}");
        }
    }

}

fn main() {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let result = if (args.force || args.dry_run) && args.install_mod.is_none() {
        Err("--force and --dry-run only apply to --install-mod".to_string())
    } else if let Some(src) = &args.install_mod {
        install_mod_cmd(&args, src)
    } else if args.list_mods {
        list_mods_cmd(&args)
    } else if args.snapshot {
        snapshot(&args)
    } else if args.report_issue {
        report_issue(&args)
    } else if args.debug {
        debug_cmd(&args)
    } else if args.check {
        check(&args)
    } else {
        run_tui(args)
    };
    if let Err(e) = result {
        eprintln!("herdr-rtui: {e}");
        std::process::exit(1);
    }

    #[test]
    fn real_tabs_keep_own_terminal_input_split() {
        // #97: default main tab; new tab, switch by index /
        // cycle / click region, per-tab input+split, close.
        let mut snap = hc::demo_snapshot("test");
        let mut app = App::default();
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].name, "main");
        app.selected = 0;
        app.focus_pane = FocusPane::Pane;
        app.input = "echo main".into();
        app.input_cursor = 9;
        // New tab (menu/mod, or prefix+c stack-off):
        // demo terminal in a new tab.
        let idx = demo_new_terminal(&mut snap);
        app.new_tab("shell4", &snap);
        app.selected = idx;
        app.input = "ls".into();
        app.input_cursor = 2;
        app.split = Some(PaneTree::pair(
            &snap.terminals[0].address.clone(),
            SplitDir::Vertical,
            &snap.terminals[idx].address.clone(),
        ));
        assert_eq!(app.tab_label(), "tab 2/2 shell4");
        // prefix+p back: main input restored, no split.
        assert!(app.cycle_tab(false, &snap));
        assert_eq!(app.selected, 0);
        assert_eq!(app.input, "echo main");
        assert!(app.split.is_none());
        // prefix+2 / click region for tab 2.
        assert_eq!(tab_at(100, &app, 7, 14), Some(1));
        assert!(app.switch_tab(1, &snap));
        assert_eq!(app.selected, idx);
        assert_eq!(app.input, "ls");
        assert!(app.split.is_some());
        // prefix+n wraps to main; prefix+x closes tab 2,
        // terminal itself stays in the list.
        assert!(app.cycle_tab(true, &snap));
        assert!(app.switch_tab(1, &snap));
        app.split = None;
        assert!(app.close_tab(&snap));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(snap.terminals.len(), 4);
        assert!(!app.close_tab(&snap), "last tab stays");
        assert!(!app.cycle_tab(true, &snap));
    }

}
