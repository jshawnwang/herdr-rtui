//! Desktop HUD face for the headless daemon (refs #811
//! slice 2, auto-on default refs #839, clickable HUD +
//! runtime switch refs #849): behind the `desktop` Cargo
//! feature, the daemon imports the vendored DeskDive crate
//! (`crates/vendor/deskdive`, built in — no separate
//! DeskDive binary) and shows the rtui phase on DeskDive's
//! HUD pill + a phase label. Without the feature (the musl
//! thin / Android build) this module is the pure phase /
//! event mapping plus a switch that is disabled with the
//! named no-feature reason — no desktop code or deps enter
//! the thin graph.
//!
//! The daemon owns one desktop runtime switch (refs #849).
//! The HUD Stop click, the TUI menu row, and the web
//! dashboard card all flip the same state. Switching off
//! is a real release, not a hide: the HUD thread stops,
//! the overlay is dropped (its worker thread joins and the
//! display connection closes with it), the event pump
//! ends, and `herdr.desktop.*` names itself unavailable.
//! Daemon / TUI / hc / QuickJS / Pi are untouched. A user
//! switch-off is remembered across daemon restarts;
//! `--no-desktop` wins for that whole run (switch disabled,
//! named), and explicit `--desktop` wins over remembered
//! off. The pencil presents the Editing scene; Enter asks
//! the focused space master through the daemon ask verb
//! (wired by headless); Resume on BLOCKED re-checks hc.
//!
//! Phase truth comes from daemon state, never invented:
//! hc not live = BLOCKED, a frontend holding the one-writer
//! handover = HANDOVER, otherwise COMMAND. TUI TYPE mode
//! lives in the TUI process today; mirroring it is core
//! extraction work (later slice), so TYPE is mapped here
//! but not yet fed by the daemon.
//!
//! Principle: Honesty (primary), Terminal-first (secondary).
//! Class: just-us.
//! Boundary: daemon-side HUD + switch + ask + Show rtui
//! window raise (refs #852, direct in-process EWMH
//! activation of the exact registered terminal window;
//! no capture, no synthetic click, no other desktop
//! actuation in this slice).
//! Stock upstream: no equivalent in in-repo upstream docs (GUI UNVERIFIED); ours, refs #811/#849/#852.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Rtui phase shown on the desktop HUD. `Type` is mapped
/// but not yet fed by the daemon (TUI process owns it
/// today), hence dead_code until core extraction.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopPhase {
    Command,
    Type,
    Handover,
    Blocked,
    Stopped,
}

impl DesktopPhase {
    pub fn label(self) -> &'static str {
        match self {
            DesktopPhase::Command => "COMMAND",
            DesktopPhase::Type => "TYPE",
            DesktopPhase::Handover => "HANDOVER",
            DesktopPhase::Blocked => "BLOCKED",
            DesktopPhase::Stopped => "STOPPED",
        }
    }

    /// HUD label text, e.g. `rtui · COMMAND`.
    pub fn hud_text(self) -> String {
        format!("rtui · {}", self.label())
    }
}

/// Daemon-state phase: handover (one writer) wins, then
/// hc liveness. Pure, so the mapping is testable without
/// a display.
pub fn phase_for(hc_live: bool, handover_held: bool) -> DesktopPhase {
    if handover_held {
        DesktopPhase::Handover
    } else if hc_live {
        DesktopPhase::Command
    } else {
        DesktopPhase::Blocked
    }
}

/// Whether the daemon tries the desktop HUD (refs #839):
/// `Auto` is the default — plain `--headless` (and the
/// TUI-spawned daemon) tries the HUD in desktop-feature
/// builds; `--desktop` is explicit-on; `--no-desktop` is
/// the opt-out. Last flag wins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DesktopMode {
    #[default]
    Auto,
    On,
    Off,
}

/// What the daemon does at startup for a mode, given
/// whether this build compiled the `desktop` feature and
/// whether a previous user switch-off was remembered
/// (refs #849). Pure, so every combination is testable
/// without a display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopDecision {
    /// Try to start the HUD; no display = named log,
    /// daemon keeps serving, switch stays usable.
    TryHud,
    /// `--no-desktop`: off for this whole run, switch
    /// disabled with that reason named.
    OffOptOut,
    /// Remembered user switch-off (Auto only): off at
    /// startup, switch usable from TUI/web.
    OffRemembered,
    /// Auto on a no-feature build: off, switch disabled,
    /// and `herdr.desktop.*` names this reason.
    OffNoFeature(String),
    /// Explicit `--desktop` on a no-feature build:
    /// named hard error, never a silent no-op.
    HardError(String),
}

pub const NO_FEATURE_REASON: &str = "desktop HUD unavailable: this build has no \
     `desktop` feature (thin musl/Android build); use the \
     glibc desktop build (dev x86_64 gnu, refs #839)";

pub const NO_DESKTOP_REASON: &str = "desktop HUD off by --no-desktop for this run; \
     restart the daemon without --no-desktop to enable the switch";

pub const REMEMBERED_OFF_REASON: &str = "desktop HUD off (remembered switch off); \
     turn it on from the TUI menu or the web dashboard";

pub fn decide(
    mode: DesktopMode,
    feature_compiled: bool,
    remembered_off: bool,
) -> DesktopDecision {
    match (mode, feature_compiled) {
        (DesktopMode::Off, _) => DesktopDecision::OffOptOut,
        (DesktopMode::Auto, false) => {
            DesktopDecision::OffNoFeature(NO_FEATURE_REASON.into())
        }
        (DesktopMode::On, false) => {
            DesktopDecision::HardError(NO_FEATURE_REASON.into())
        }
        // Explicit --desktop wins over remembered off;
        // Auto honors it (refs #849).
        (DesktopMode::Auto, true) if remembered_off => {
            DesktopDecision::OffRemembered
        }
        (DesktopMode::Auto, true) | (DesktopMode::On, true) => {
            DesktopDecision::TryHud
        }
    }
}

/// One overlay click/editor event, mapped from the
/// vendored DeskDive `OverlayEvent` at the feature edge
/// so the event-to-action mapping is testable in every
/// build (refs #849 acceptance: fake-overlay tests).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HudEvent {
    StopClicked,
    BeginEdit,
    CancelEdit,
    SubmitCommand(String),
    ResumeClicked,
}

/// What one HUD event makes the daemon do. Pure output
/// of [`HudMachine::on_event`]; the runtime executes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HudAction {
    /// Stop click: desktop runtime switch off, real
    /// release (not hide).
    SwitchOff,
    /// Pencil click: present the Editing scene (the
    /// overlay owns editor + IME).
    PresentEditing,
    /// Back to the phase pill + label.
    PresentPhase,
    /// Editor Enter: ask the focused space master via
    /// the daemon ask verb.
    Ask(String),
    /// Resume on BLOCKED: re-check hc honestly.
    RecheckHc,
    /// Named notice on the HUD label; never silent.
    Notice(String),
}

/// Pure HUD interaction state: current daemon phase plus
/// whether the pencil editor is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudMachine {
    pub phase: DesktopPhase,
    pub editing: bool,
}

impl Default for HudMachine {
    fn default() -> Self {
        HudMachine {
            phase: DesktopPhase::Blocked,
            editing: false,
        }
    }
}

impl HudMachine {
    pub fn on_event(&mut self, event: HudEvent) -> Vec<HudAction> {
        match event {
            HudEvent::StopClicked => {
                self.editing = false;
                vec![HudAction::SwitchOff]
            }
            HudEvent::BeginEdit => {
                self.editing = true;
                vec![HudAction::PresentEditing]
            }
            HudEvent::CancelEdit => {
                if self.editing {
                    self.editing = false;
                    vec![HudAction::PresentPhase]
                } else {
                    Vec::new()
                }
            }
            HudEvent::SubmitCommand(text) => {
                self.editing = false;
                let text = text.trim().to_string();
                if text.is_empty() {
                    // Enter on an empty editor cancels;
                    // nothing is sent, nothing is lost.
                    vec![HudAction::PresentPhase]
                } else {
                    vec![HudAction::Ask(text)]
                }
            }
            HudEvent::ResumeClicked => {
                if self.phase == DesktopPhase::Blocked {
                    vec![HudAction::RecheckHc]
                } else {
                    vec![HudAction::Notice(format!(
                        "rtui · {} · nothing to resume",
                        self.phase.label()
                    ))]
                }
            }
        }
    }
}

/// Daemon-owned desktop switch state, shared by the HUD
/// Stop click, the TUI menu, and the web card (one state,
/// every face renders it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopState {
    pub on: bool,
    /// False on thin/Android builds and under
    /// `--no-desktop`: faces show the switch disabled
    /// with `reason` named.
    pub switchable: bool,
    pub reason: String,
    /// Short named reason for narrow faces (TUI menu
    /// row): front-loaded, fits untruncated at 60 cols
    /// beside the row label; `reason` keeps the full
    /// text for the toast / web card (refs #849 reopen:
    /// the menu row truncated the reason to `daem\u{2026}`).
    pub reason_short: String,
    pub phase: DesktopPhase,
}

/// Short form of a switch reason for the TUI menu row.
/// Known states map to a fixed short name; an unknown
/// failure keeps its front-loaded head, capped so the
/// row never ellipsizes the name itself.
pub fn short_reason(reason: &str) -> String {
    let short = if reason.is_empty() {
        ""
    } else if reason.contains("no `desktop` feature") {
        "no desktop feature"
    } else if reason.contains("--no-desktop") {
        "off by --no-desktop"
    } else if reason.contains("remembered switch off") {
        "remembered off"
    } else if reason.contains("switched off") {
        "off by Stop"
    } else if reason.contains("present failed") {
        "present failed"
    } else if reason.contains("timed out") {
        "switch-on timed out"
    } else if reason.contains("no visible overlay") {
        "no visible surface"
    } else if let Some(rest) =
        reason.strip_prefix("desktop HUD unavailable: ")
    {
        return rest.chars().take(24).collect::<String>()
            .trim_end().to_string();
    } else {
        return reason.chars().take(24).collect::<String>()
            .trim_end().to_string();
    };
    short.to_string()
}

impl DesktopState {
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::json!({
            "on": self.on,
            "stopped": !self.on,
            "switchable": self.switchable,
            "reason": self.reason,
            "reason_short": self.reason_short,
            "phase": if self.on { self.phase.label() } else { "STOPPED" },
        })
    }
}

/// Window identity a registered TUI frontend reports
/// for web **Show rtui** (refs #852): its own pid, the
/// X11 window id from `WINDOWID` when the terminal set
/// one, its `DISPLAY`, and whether it sits in a Wayland
/// session. Never guessed: with no `WINDOWID` the
/// daemon finds the exact window whose `_NET_WM_PID`
/// is an ancestor of the TUI pid (the terminal process),
/// and zero/several matches are named missing/ambiguous
/// instead of raising a guessed window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalWindowIdentity {
    pub pid: Option<u32>,
    /// `/proc/<pid>/stat` start time (field 22) the TUI
    /// registered with its pid, so a reused pid is never
    /// mistaken for the TUI that registered.
    pub start_time: Option<u64>,
    pub x11_id: Option<String>,
    pub display: Option<String>,
    pub wayland: bool,
}

impl TerminalWindowIdentity {
    /// Short kind for the web snapshot. The id/pid
    /// themselves stay daemon-internal; the snapshot
    /// only says whether Show has an identity to work
    /// with.
    pub fn kind(&self) -> &'static str {
        if self.x11_id.is_some() {
            "x11"
        } else if self.wayland {
            "wayland"
        } else if self.pid.is_some() {
            "pid"
        } else {
            "unknown"
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pid.is_none() && self.x11_id.is_none()
    }
}

/// Parse a `/proc/<pid>/stat` parent pid. `comm` may
/// contain spaces and `)`, so fields start after the
/// last `)`: state, then ppid.
pub fn parse_ppid(stat: &str) -> Option<u32> {
    let rest = stat.rsplit_once(')')?.1;
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// Parse a `/proc/<pid>/stat` start time (field 22,
/// clock ticks since boot). After the last `)` the
/// fields restart at state (field 3), so start time is
/// index 19 of the remainder.
pub fn parse_start_time(stat: &str) -> Option<u64> {
    let rest = stat.rsplit_once(')')?.1;
    rest.split_whitespace().nth(19)?.parse().ok()
}

fn process_start_time(pid: u32) -> Option<u64> {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| parse_start_time(&stat))
}

/// Ancestor pids of `pid` (itself first), walking
/// `/proc` parents. Bounded and cycle-safe; a broken
/// chain (ssh/tmux server boundary, process gone)
/// simply ends the list, and Show then names the
/// missing window instead of guessing.
pub fn ancestor_pids(pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut current = Some(pid);
    while let Some(p) = current {
        if p <= 1 || out.contains(&p) || out.len() >= 32 {
            break;
        }
        out.push(p);
        current = std::fs::read_to_string(format!("/proc/{p}/stat"))
            .ok()
            .and_then(|stat| parse_ppid(&stat));
    }
    out
}

/// Ancestors of a registered TUI, identity-verified
/// (refs #852): the registered pid must still be the
/// same process (start time matches, so pid reuse is
/// named, never trusted), and the chain only extends
/// through parents that started no later than their
/// child — a reused parent pid started after the TUI
/// and ends the chain there instead of lending its
/// windows to the TUI.
pub fn verified_ancestors(
    pid: Option<u32>,
    start_time: Option<u64>,
) -> Result<Vec<u32>, String> {
    let (Some(pid), Some(start_time)) = (pid, start_time) else {
        return Err(
            "show rtui unavailable: TUI registered no verified process \
             identity (pid + start time); not raising an unverified window"
                .into(),
        );
    };
    if process_start_time(pid) != Some(start_time) {
        return Err(
            "show rtui unavailable: registered TUI process is gone or its \
             pid was reused (start time mismatch); not raising an \
             unverified window"
                .into(),
        );
    }
    let mut out = vec![pid];
    let mut child_start = start_time;
    let mut current = pid;
    while out.len() < 32 {
        let Some(parent) = std::fs::read_to_string(format!("/proc/{current}/stat"))
            .ok()
            .and_then(|stat| parse_ppid(&stat))
        else {
            break;
        };
        if parent <= 1 || out.contains(&parent) {
            break;
        }
        match process_start_time(parent) {
            Some(parent_start) if parent_start <= child_start => {
                out.push(parent);
                child_start = parent_start;
                current = parent;
            }
            _ => break,
        }
    }
    Ok(out)
}

/// Normalize an X11 display name for equality:
/// `:0`, `localhost:0.0` and `unix:0` are one server;
/// a remote host is a different server, where window
/// ids collide and must never be activated.
pub fn normalize_display(display: &str) -> Option<String> {
    let display = display.trim();
    let (host, rest) = display.rsplit_once(':')?;
    let (number, screen) = match rest.split_once('.') {
        Some((number, screen)) => (number, screen),
        None => (rest, "0"),
    };
    let number: u32 = number.parse().ok()?;
    let screen: u32 = screen.parse().ok()?;
    let host = if host.is_empty() || host == "unix" || host == "localhost" {
        String::new()
    } else {
        host.to_ascii_lowercase()
    };
    Some(format!("{host}:{number}.{screen}"))
}

/// Choose the exact window to raise from the reported
/// `WINDOWID` (if any) and the windows owned by the
/// TUI's ancestor processes. Pure, so every
/// missing/ambiguous/conflict outcome is testable.
pub fn choose_terminal_window(
    x11_id: Option<&str>,
    owned: &[String],
) -> Result<String, String> {
    match x11_id {
        Some(id) => {
            if owned.iter().any(|owned_id| owned_id == id) {
                // Terminal-reported id confirmed by
                // ancestor-process ownership.
                Ok(id.to_string())
            } else if owned.is_empty() {
                Err(format!(
                    "show rtui unavailable: WINDOWID {id} is unverified — \
                     no window owned by an ancestor of the TUI confirms \
                     it (terminal sets no _NET_WM_PID?); not raising an \
                     unverified window"
                ))
            } else {
                Err(format!(
                    "show rtui ambiguous: WINDOWID {id} is not owned by \
                     an ancestor of the TUI (stale or nested terminal?); \
                     not raising a guessed window"
                ))
            }
        }
        None => match owned {
            [] => Err(
                "show rtui unavailable: no terminal window owned by an \
                 ancestor of the TUI (ssh/tmux boundary, or the terminal \
                 sets no _NET_WM_PID)"
                    .into(),
            ),
            [only] => Ok(only.clone()),
            many => Err(format!(
                "show rtui ambiguous: {} terminal windows belong to \
                 ancestors of the TUI (several windows of one terminal?); \
                 not raising a guessed window",
                many.len()
            )),
        },
    }
}

/// Ask handler wired by headless: text in, notice text
/// out (`ask sent to <label>`), or the named error
/// (`no agent to ask in <space>`, hc down, …).
pub type AskHandler =
    Arc<dyn Fn(String) -> Result<String, String> + Send + Sync>;
/// Resume handler wired by headless: re-check hc and
/// report the honest phase + a short note.
pub type RecheckHandler =
    Arc<dyn Fn() -> (DesktopPhase, String) + Send + Sync>;
/// State listener wired by headless: `herdr.desktop.*`
/// availability + web snapshot state follow the switch.
pub type StateListener = Arc<dyn Fn(DesktopState) + Send + Sync>;

#[cfg(feature = "desktop")]
type OverlayFactory = Arc<
    dyn Fn() -> Result<Arc<dyn deskdive::overlay::Overlay>, String>
        + Send
        + Sync,
>;

enum HudCommand {
    Phase(DesktopPhase),
    /// Explicit back-to-pill (empty Enter / Esc):
    /// exits editing, clears notice, presents phase.
    PresentPhase(DesktopPhase),
    Editing,
    Notice(String),
    Shutdown,
}

struct HudHandle {
    tx: std::sync::mpsc::Sender<HudCommand>,
    /// Ends the event pump even if its stream outlives
    /// the overlay (fake overlay in tests; the real
    /// stream also closes when the overlay drops).
    #[cfg(feature = "desktop")]
    pump_shutdown: Option<futures::channel::oneshot::Sender<()>>,
    hud_thread: Option<std::thread::JoinHandle<()>>,
    pump_thread: Option<std::thread::JoinHandle<()>>,
    pump_id: std::thread::ThreadId,
    /// Weak overlay ref: after switch-off teardown this
    /// must not upgrade (display connection released).
    #[cfg(feature = "desktop")]
    overlay_weak: std::sync::Weak<dyn deskdive::overlay::Overlay>,
}

struct Inner {
    state: DesktopState,
    machine: HudMachine,
    hud: Option<HudHandle>,
    ask: Option<AskHandler>,
    recheck: Option<RecheckHandler>,
    listener: Option<StateListener>,
    first_event_logged: bool,
    /// On-period generation: a stale event pump from a
    /// previous on-period (its stream outlived the
    /// overlay) must not deliver events twice.
    generation: u64,
}

/// The daemon desktop runtime: one switch, remembered
/// off, real release on off (refs #849).
pub struct DesktopRuntime {
    inner: Mutex<Inner>,
    remembered_path: Option<PathBuf>,
    #[cfg(feature = "desktop")]
    factory: OverlayFactory,
}

impl DesktopRuntime {
    /// Start from the startup mode. Explicit `--desktop`
    /// on a no-feature build is the only hard error; every
    /// other off state returns a runtime whose switch
    /// faces can render (disabled + named, or usable).
    pub fn start(
        mode: DesktopMode,
        remembered_path: Option<PathBuf>,
    ) -> Result<Arc<Self>, String> {
        Self::start_with_factory(
            mode,
            remembered_path,
            #[cfg(feature = "desktop")]
            Arc::new(platform_overlay_factory),
        )
    }

    fn start_with_factory(
        mode: DesktopMode,
        remembered_path: Option<PathBuf>,
        #[cfg(feature = "desktop")] factory: OverlayFactory,
    ) -> Result<Arc<Self>, String> {
        let remembered_off = remembered_path
            .as_ref()
            .is_some_and(|p| p.exists());
        let decision = decide(
            mode,
            cfg!(feature = "desktop"),
            remembered_off,
        );
        let (state, try_on) = match decision {
            DesktopDecision::HardError(e) => return Err(e),
            DesktopDecision::OffOptOut => (
                DesktopState {
                    on: false,
                    switchable: false,
                    reason: NO_DESKTOP_REASON.into(),
                    reason_short: short_reason(NO_DESKTOP_REASON),
                    phase: DesktopPhase::Stopped,
                },
                false,
            ),
            DesktopDecision::OffRemembered => (
                DesktopState {
                    on: false,
                    switchable: true,
                    reason: REMEMBERED_OFF_REASON.into(),
                    reason_short: short_reason(REMEMBERED_OFF_REASON),
                    phase: DesktopPhase::Stopped,
                },
                false,
            ),
            DesktopDecision::OffNoFeature(reason) => (
                DesktopState {
                    on: false,
                    switchable: false,
                    reason_short: short_reason(&reason),
                    reason,
                    phase: DesktopPhase::Stopped,
                },
                false,
            ),
            DesktopDecision::TryHud => (
                DesktopState {
                    on: false,
                    switchable: true,
                    reason: String::new(),
                    reason_short: String::new(),
                    phase: DesktopPhase::Blocked,
                },
                true,
            ),
        };
        let runtime = Arc::new(DesktopRuntime {
            inner: Mutex::new(Inner {
                state,
                machine: HudMachine::default(),
                hud: None,
                ask: None,
                recheck: None,
                listener: None,
                first_event_logged: false,
                generation: 0,
            }),
            remembered_path,
            #[cfg(feature = "desktop")]
            factory,
        });
        if try_on {
            // No display = named off state, daemon keeps
            // serving; the switch stays usable for a
            // later retry from TUI/web.
            if let Err(e) = runtime.switch(true, "startup") {
                eprintln!("herdr-rtui headless: {e}; serving without HUD");
            } else if mode == DesktopMode::On {
                // Explicit --desktop won over remembered
                // off; clear the memory so Auto stays on.
                runtime.clear_remembered();
            }
        }
        Ok(runtime)
    }

    pub fn state(&self) -> DesktopState {
        self.inner.lock().unwrap().state.clone()
    }

    pub fn set_ask_handler(&self, handler: AskHandler) {
        self.inner.lock().unwrap().ask = Some(handler);
    }

    pub fn set_recheck_handler(&self, handler: RecheckHandler) {
        self.inner.lock().unwrap().recheck = Some(handler);
    }

    pub fn set_listener(&self, listener: StateListener) {
        let state = {
            let mut inner = self.inner.lock().unwrap();
            inner.listener = Some(listener.clone());
            inner.state.clone()
        };
        listener(state);
    }

    fn notify(&self) {
        let (listener, state) = {
            let inner = self.inner.lock().unwrap();
            (inner.listener.clone(), inner.state.clone())
        };
        if let Some(listener) = listener {
            listener(state);
        }
    }

    /// Daemon refresh feeds phase truth here every tick;
    /// the HUD thread deduplicates redraws, and an open
    /// pencil editor is never redrawn over.
    pub fn set_phase(&self, phase: DesktopPhase) {
        let tx = {
            let mut inner = self.inner.lock().unwrap();
            inner.machine.phase = phase;
            if inner.state.on {
                inner.state.phase = phase;
            }
            if inner.state.on && !inner.machine.editing {
                inner.hud.as_ref().map(|h| h.tx.clone())
            } else {
                None
            }
        };
        if let Some(tx) = tx {
            let _ = tx.send(HudCommand::Phase(phase));
        }
    }

    /// Named notice on the HUD label (ask outcome,
    /// no-agent, resume result); reverts to the phase
    /// label after a few seconds in the HUD thread.
    pub fn notice(&self, text: String) {
        let tx = {
            let inner = self.inner.lock().unwrap();
            if inner.state.on {
                inner.hud.as_ref().map(|h| h.tx.clone())
            } else {
                None
            }
        };
        if let Some(tx) = tx {
            let _ = tx.send(HudCommand::Notice(text));
        }
    }

    /// Raise the exact terminal window a registered TUI
    /// runs in (web **Show rtui**, refs #852). Direct
    /// DeskDive `focus_window_by_id` in-process — EWMH
    /// activation + workspace switch, no `wmctrl`, no
    /// synthetic click (a click could toggle-minimize
    /// an already-active window). Every refusal is
    /// named: desktop switch off / no desktop feature,
    /// Wayland session, different display, missing or
    /// ambiguous window identity, window gone, or the
    /// window manager not confirming activation. The
    /// caller has already sent `focus.request`, so the
    /// pane focus inside the TUI stands either way.
    pub fn show_terminal_window(
        &self,
        identity: &TerminalWindowIdentity,
    ) -> Result<String, String> {
        let state = self.state();
        if !state.on {
            return Err(format!(
                "show rtui unavailable: desktop switch is off ({})",
                if state.reason.is_empty() {
                    "turn it on from the TUI menu or the web dashboard"
                } else {
                    &state.reason
                }
            ));
        }
        if identity.wayland && identity.x11_id.is_none() {
            return Err(
                "show rtui unavailable: Wayland session — the compositor \
                 owns window activation and no exact terminal window id \
                 is available (focus inside the TUI still moved)"
                    .into(),
            );
        }
        // Display identity is required, never skipped:
        // window ids collide across X servers, so a
        // missing/unparseable display on either side is
        // a named refusal, not a guess.
        let theirs = identity
            .display
            .as_deref()
            .and_then(normalize_display)
            .ok_or_else(|| {
                "show rtui unavailable: TUI registered no parseable \
                 DISPLAY; not raising an unverified window"
                    .to_string()
            })?;
        let ours = std::env::var("DISPLAY")
            .ok()
            .and_then(|display| normalize_display(&display))
            .ok_or_else(|| {
                "show rtui unavailable: daemon desktop has no parseable \
                 DISPLAY; not raising an unverified window"
                    .to_string()
            })?;
        if theirs != ours {
            return Err(format!(
                "show rtui unavailable: TUI is on display {theirs}, \
                 daemon desktop is on {ours}; window ids are not \
                 portable across displays"
            ));
        }
        #[cfg(all(feature = "desktop", target_os = "linux"))]
        {
            let ancestors = verified_ancestors(identity.pid, identity.start_time)?;
            let owned =
                deskdive::desktop::x11::window_ids_owned_by_processes(&ancestors)
                    .map_err(|e| format!("show rtui unavailable: {e}"))?;
            // Owned ids are decimal; a hex WINDOWID must
            // compare equal to its decimal twin.
            let reported = identity.x11_id.as_deref().map(|id| {
                deskdive::desktop::x11::parse_window_id(id)
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| id.to_string())
            });
            let target = choose_terminal_window(reported.as_deref(), &owned)?;
            match deskdive::desktop::x11::focus_window_by_id(&target) {
                Ok(true) => Ok(format!(
                    "terminal window {target} raised — window manager confirmed it active/focused (workspace switched if needed)"
                )),
                Ok(false) => Err(format!(
                    "show rtui unavailable: window manager did not confirm \
                     activating terminal window {target} (window gone, or \
                     activation refused)"
                )),
                Err(e) => Err(format!("show rtui unavailable: {e}")),
            }
        }
        #[cfg(not(all(feature = "desktop", target_os = "linux")))]
        {
            let _ = identity;
            Err(
                "show rtui unavailable: raising the terminal window needs \
                 the Linux desktop build (X11); this build/platform is \
                 UNVERIFIED for it"
                    .into(),
            )
        }
    }

    /// Flip the one daemon-owned switch. `source` names
    /// the face for logs (`hud-stop`, `tui-menu`, `web`,
    /// `startup`). User switch-off is remembered;
    /// switch-on clears the memory.
    pub fn switch(
        self: &Arc<Self>,
        on: bool,
        source: &str,
    ) -> Result<DesktopState, String> {
        if on {
            self.switch_on(source)
        } else {
            self.switch_off(source, true)
        }
    }

    /// Daemon shutdown: release the overlay without
    /// remembering off (a daemon stop is not a user
    /// switch-off).
    pub fn shutdown(self: &Arc<Self>) {
        let _ = self.switch_off("daemon-stop", false);
    }

    fn switch_on(
        self: &Arc<Self>,
        source: &str,
    ) -> Result<DesktopState, String> {
        {
            let inner = self.inner.lock().unwrap();
            if inner.state.on {
                return Ok(inner.state.clone());
            }
            if !inner.state.switchable {
                return Err(inner.state.reason.clone());
            }
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = source;
            Err(NO_FEATURE_REASON.into())
        }
        #[cfg(feature = "desktop")]
        {
            let before = proc_metrics();
            // Every switch-on failure lands in state +
            // notify + the returned error, so TUI toast,
            // menu row, and web card all name it — never
            // a silent no-op (refs #849 reopen).
            let fail = |reason: String| -> String {
                let mut inner = self.inner.lock().unwrap();
                inner.state.on = false;
                inner.state.phase = DesktopPhase::Stopped;
                inner.state.reason_short = short_reason(&reason);
                inner.state.reason = reason.clone();
                drop(inner);
                self.notify();
                eprintln!("desktop HUD switch on ({source}) failed: {reason}");
                reason
            };
            // Bounded recreate: a hung overlay factory or
            // present must name itself within the TUI
            // daemon-request budget, not hang the menu
            // action silent. A late factory result drops
            // its overlay in the factory thread (receiver
            // gone), so no orphan HUD survives a timeout.
            let (factory_tx, factory_rx) =
                std::sync::mpsc::channel();
            let factory = self.factory.clone();
            std::thread::Builder::new()
                .name("rtui-desktop-factory".into())
                .spawn(move || {
                    let _ = factory_tx.send(factory());
                })
                .map_err(|e| {
                    fail(format!("desktop HUD unavailable: factory thread: {e}"))
                })?;
            let overlay = match factory_rx
                .recv_timeout(std::time::Duration::from_secs(8))
            {
                Ok(Ok(overlay)) => overlay,
                Ok(Err(e)) => {
                    return Err(fail(format!(
                        "desktop HUD unavailable: {e}"
                    )));
                }
                Err(_) => {
                    return Err(fail(
                        concat!("desktop HUD unavailable: overlay create ",
                                "timed out after 8s (display not answering)")
                            .into(),
                    ));
                }
            };
            if !overlay.is_visible_surface() {
                return Err(fail(
                    "desktop HUD unavailable: no visible overlay \
                     surface on this session (Wayland portal / \
                     display not reachable)"
                        .into(),
                ));
            }
            // Present-ack before claiming on (refs #849
            // reopen): state `on` must mean a scene was
            // accepted by the overlay, not merely that a
            // thread spawned. The old path presented
            // fire-and-forget in the HUD thread and only
            // logged a present failure in the daemon, so
            // a failed recreate looked like a silent
            // no-op on the desktop.
            let phase = self.inner.lock().unwrap().machine.phase;
            let (present_tx, present_rx) =
                std::sync::mpsc::channel();
            let present_overlay = overlay.clone();
            std::thread::Builder::new()
                .name("rtui-desktop-present".into())
                .spawn(move || {
                    let result = futures::executor::block_on(
                        present_overlay.present_hud(
                            hud_scene(phase, 1),
                            deskdive::overlay::HudContext::default(),
                        ),
                    )
                    .map_err(|e| e.to_string());
                    let _ = present_tx.send(result);
                })
                .map_err(|e| {
                    fail(format!("desktop HUD unavailable: present thread: {e}"))
                })?;
            match present_rx
                .recv_timeout(std::time::Duration::from_secs(3))
            {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    return Err(fail(format!(
                        "desktop HUD unavailable: present failed: {e}"
                    )));
                }
                Err(_) => {
                    return Err(fail(
                        concat!("desktop HUD unavailable: present timed out ",
                                "after 3s (overlay not answering)")
                            .into(),
                    ));
                }
            }
            if !overlay.is_visible_surface() {
                return Err(fail(
                    "desktop HUD unavailable: no visible overlay \
                     surface after present (display not reachable)"
                        .into(),
                ));
            }
            let overlay_weak = Arc::downgrade(&overlay);
            let events = overlay.events();
            let (tx, rx) = std::sync::mpsc::channel::<HudCommand>();
            let hud_thread = std::thread::Builder::new()
                .name("rtui-desktop-hud".into())
                .spawn(move || hud_thread(overlay, rx, phase))
                .map_err(|e| {
                    fail(format!("desktop HUD unavailable: hud thread: {e}"))
                })?;
            let generation = {
                let mut inner = self.inner.lock().unwrap();
                inner.generation += 1;
                inner.generation
            };
            let (pump_shutdown, pump_stop) =
                futures::channel::oneshot::channel::<()>();
            let weak = Arc::downgrade(self);
            let pump_thread = std::thread::Builder::new()
                .name("rtui-desktop-events".into())
                .spawn(move || {
                    event_pump(events, weak, generation, pump_stop)
                })
                .map_err(|e| {
                    fail(format!(
                        "desktop HUD unavailable: event thread: {e}"
                    ))
                })?;
            let pump_id = pump_thread.thread().id();
            let state = {
                let mut inner = self.inner.lock().unwrap();
                // A pump thread from a previous on-period
                // that switched itself off could not join
                // itself; reap it now if it has finished.
                if let Some(old) = inner.hud.take() {
                    reap(old);
                }
                inner.hud = Some(HudHandle {
                    tx,
                    pump_shutdown: Some(pump_shutdown),
                    hud_thread: Some(hud_thread),
                    pump_thread: Some(pump_thread),
                    pump_id,
                    overlay_weak,
                });
                inner.state.on = true;
                inner.state.reason = String::new();
                inner.state.reason_short = String::new();
                inner.state.phase = inner.machine.phase;
                inner.state.clone()
            };
            self.clear_remembered();
            self.notify();
            let after = proc_metrics();
            eprintln!(
                "desktop HUD switch on ({source}): {} -> {}",
                metrics_label(before),
                metrics_label(after)
            );
            Ok(state)
        }
    }

    fn switch_off(
        self: &Arc<Self>,
        source: &str,
        remember: bool,
    ) -> Result<DesktopState, String> {
        let before = proc_metrics();
        let handle = {
            let mut inner = self.inner.lock().unwrap();
            if !inner.state.on && inner.hud.is_none() {
                return Ok(inner.state.clone());
            }
            inner.state.on = false;
            inner.state.phase = DesktopPhase::Stopped;
            inner.state.reason = format!(
                "desktop HUD switched off ({source}); turn it on \
                 from the TUI menu or the web dashboard"
            );
            inner.state.reason_short =
                short_reason(&inner.state.reason.clone());
            inner.machine.editing = false;
            inner.hud.take()
        };
        // Real release, outside the lock: HUD thread
        // stops, overlay drops (worker joins, display
        // connection closes), event pump ends. Hide-only
        // would leave all three alive — that is the bug
        // this switch exists to not have (refs #849).
        let overlay_released = match handle {
            Some(handle) => teardown(handle),
            None => true,
        };
        if remember {
            self.remember_off();
        }
        self.notify();
        let after = proc_metrics();
        eprintln!(
            "desktop HUD switch off ({source}): {} -> {}; \
             overlay released: {overlay_released}",
            metrics_label(before),
            metrics_label(after)
        );
        Ok(self.state())
    }

    fn remember_off(&self) {
        if let Some(path) = &self.remembered_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::write(path, "off\n") {
                eprintln!(
                    "desktop HUD: remember switch-off failed: {e}"
                );
            }
        }
    }

    fn clear_remembered(&self) {
        if let Some(path) = &self.remembered_path {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Execute one mapped overlay event. Called by the
    /// event pump thread; also the fake-overlay test
    /// entry point.
    #[allow(dead_code)]
    pub fn handle_event(self: &Arc<Self>, event: HudEvent) {
        let generation = self.inner.lock().unwrap().generation;
        self.handle_event_gen(event, generation);
    }

    fn handle_event_gen(
        self: &Arc<Self>,
        event: HudEvent,
        generation: u64,
    ) {
        if self.inner.lock().unwrap().generation != generation {
            return;
        }
        {
            let mut inner = self.inner.lock().unwrap();
            if !inner.first_event_logged {
                inner.first_event_logged = true;
                // First-test evidence (refs #849): if a
                // real click passes through to the window
                // underneath, this line never appears; if
                // it reaches the pill, it names the event.
                eprintln!(
                    "desktop HUD: first overlay event {event:?} \
                     — click reached the pill (not pass-through)"
                );
            }
        }
        let actions = {
            let mut inner = self.inner.lock().unwrap();
            inner.machine.on_event(event)
        };
        for action in actions {
            match action {
                HudAction::SwitchOff => {
                    if let Err(e) = self.switch(false, "hud-stop") {
                        eprintln!("desktop HUD stop: {e}");
                    }
                }
                HudAction::PresentEditing => {
                    self.send_hud(HudCommand::Editing);
                }
                HudAction::PresentPhase => {
                    let phase =
                        self.inner.lock().unwrap().machine.phase;
                    self.send_hud(HudCommand::PresentPhase(phase));
                }
                HudAction::Notice(text) => self.notice(text),
                HudAction::Ask(text) => {
                    // Visible confirm first (refs #849
                    // pencil verdict): Enter must never
                    // look silent while delivery waits
                    // on hc. Outcome notice replaces it.
                    eprintln!(
                        "desktop HUD ask: submit received \
                         ({} chars)",
                        text.chars().count()
                    );
                    self.notice("rtui \u{b7} ask sending\u{2026}".into());
                    let handler =
                        self.inner.lock().unwrap().ask.clone();
                    let runtime = self.clone();
                    // Delivery can wait on hc; never block
                    // the event pump (Stop must stay live).
                    std::thread::spawn(move || {
                        let outcome = match handler {
                            Some(handler) => handler(text),
                            None => Err(
                                "ask unavailable: daemon ask \
                                 handler not wired"
                                    .into(),
                            ),
                        };
                        match outcome {
                            Ok(note) => {
                                eprintln!("desktop HUD ask: {note}");
                                runtime
                                    .notice(format!("rtui · {note}"));
                            }
                            Err(e) => {
                                eprintln!("desktop HUD ask: {e}");
                                runtime.notice(format!("rtui · {e}"));
                            }
                        }
                    });
                }
                HudAction::RecheckHc => {
                    let handler =
                        self.inner.lock().unwrap().recheck.clone();
                    let runtime = self.clone();
                    std::thread::spawn(move || {
                        let (phase, note) = match handler {
                            Some(handler) => handler(),
                            None => (
                                DesktopPhase::Blocked,
                                "hc re-check unavailable: handler \
                                 not wired"
                                    .into(),
                            ),
                        };
                        eprintln!("desktop HUD resume: {note}");
                        runtime.set_phase(phase);
                        runtime.notice(format!("rtui · {note}"));
                    });
                }
            }
        }
    }

    fn send_hud(&self, command: HudCommand) {
        let tx = {
            let inner = self.inner.lock().unwrap();
            inner.hud.as_ref().map(|h| h.tx.clone())
        };
        if let Some(tx) = tx {
            let _ = tx.send(command);
        }
    }

    /// HUD + pump threads still owned (test/measurement
    /// evidence: 0 after switch-off teardown).
    pub fn hud_threads_owned(&self) -> usize {
        let inner = self.inner.lock().unwrap();
        match &inner.hud {
            None => 0,
            Some(handle) => {
                usize::from(handle.hud_thread.is_some())
                    + usize::from(handle.pump_thread.is_some())
            }
        }
    }
}

/// Stop the HUD thread (overlay drops inside it, joining
/// the overlay worker and closing the display
/// connection), then end the event pump. Returns whether
/// the overlay weak ref is dead afterwards. Called from
/// the pump thread itself on a Stop click: it must not
/// join itself, so the pump handle is left for the next
/// switch-on to reap; the pump exits as soon as the
/// event handler returns and the stream is closed.
fn teardown(mut handle: HudHandle) -> bool {
    let _ = handle.tx.send(HudCommand::Shutdown);
    #[cfg(feature = "desktop")]
    if let Some(stop) = handle.pump_shutdown.take() {
        let _ = stop.send(());
    }
    if let Some(thread) = handle.hud_thread.take() {
        let _ = thread.join();
    }
    #[cfg(feature = "desktop")]
    let released = handle.overlay_weak.upgrade().is_none();
    #[cfg(not(feature = "desktop"))]
    let released = true;
    if std::thread::current().id() != handle.pump_id {
        if let Some(thread) = handle.pump_thread.take() {
            let _ = thread.join();
        }
    }
    released
}

fn reap(mut handle: HudHandle) {
    #[cfg(feature = "desktop")]
    if let Some(stop) = handle.pump_shutdown.take() {
        let _ = stop.send(());
    }
    // Previous on-period leftovers (pump that switched
    // itself off). Join only finished threads; a still
    // running pump ends when its stream closes, which
    // already happened at switch-off.
    if let Some(thread) = handle.hud_thread.take() {
        let _ = thread.join();
    }
    if let Some(thread) = handle.pump_thread.take() {
        if thread.is_finished() {
            let _ = thread.join();
        }
    }
}

/// (threads, rss_kb, cpu_ticks) from /proc on Linux;
/// zeros elsewhere. Switch on/off logs both sides so
/// resource acceptance is measured, not claimed
/// (refs #849). RSS may stay near peak after off
/// (allocator reuse) and DeskDive code stays in the
/// binary file — stated honestly in docs; thread count
/// and overlay release are the hard signals.
fn proc_metrics() -> (u64, u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default();
    let mut threads = 0;
    let mut rss_kb = 0;
    for line in status.lines() {
        if let Some(v) = line.strip_prefix("Threads:") {
            threads = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("VmRSS:") {
            rss_kb = v
                .trim()
                .trim_end_matches("kB")
                .trim()
                .parse()
                .unwrap_or(0);
        }
    }
    let cpu_ticks = std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|stat| {
            // Fields after comm (in parens): utime is
            // field 14, stime 15 overall.
            let rest = stat.rsplit(") ").next()?;
            let fields: Vec<&str> = rest.split_whitespace().collect();
            let utime: u64 = fields.get(11)?.parse().ok()?;
            let stime: u64 = fields.get(12)?.parse().ok()?;
            Some(utime + stime)
        })
        .unwrap_or(0);
    (threads, rss_kb, cpu_ticks)
}

fn metrics_label((threads, rss_kb, cpu_ticks): (u64, u64, u64)) -> String {
    format!("threads={threads} rss_kb={rss_kb} cpu_ticks={cpu_ticks}")
}

#[cfg(feature = "desktop")]
fn platform_overlay_factory(
) -> Result<Arc<dyn deskdive::overlay::Overlay>, String> {
    deskdive::overlay::platform_overlay()
        .map_err(|e| e.to_string())
}

#[cfg(feature = "desktop")]
fn map_overlay_event(
    event: deskdive::overlay::OverlayEvent,
) -> Option<HudEvent> {
    use deskdive::overlay::OverlayEvent;
    match event {
        OverlayEvent::StopClicked => Some(HudEvent::StopClicked),
        OverlayEvent::BeginEdit => Some(HudEvent::BeginEdit),
        OverlayEvent::CancelEdit => Some(HudEvent::CancelEdit),
        OverlayEvent::SubmitCommand(text) => {
            Some(HudEvent::SubmitCommand(text))
        }
        OverlayEvent::ResumeClicked { .. } => {
            Some(HudEvent::ResumeClicked)
        }
        // Trusted-presentation review events: no HUD
        // scene here ever creates one; ignore by name.
        OverlayEvent::ConfirmClicked(_)
        | OverlayEvent::CancelClicked(_) => None,
    }
}

/// Event pump: overlay event stream -> runtime. Ends
/// when the overlay drops at switch-off (stream closed)
/// or the runtime is gone.
#[cfg(feature = "desktop")]
fn event_pump(
    mut events: futures::stream::BoxStream<
        'static,
        Result<
            deskdive::overlay::OverlayEvent,
            deskdive::overlay::OverlayError,
        >,
    >,
    runtime: std::sync::Weak<DesktopRuntime>,
    generation: u64,
    mut stop: futures::channel::oneshot::Receiver<()>,
) {
    use futures::future::Either;
    use futures::StreamExt as _;
    futures::executor::block_on(async move {
        loop {
            let item = match futures::future::select(
                events.next(),
                &mut stop,
            )
            .await
            {
                Either::Left((item, _)) => item,
                Either::Right(_) => return,
            };
            match item {
                Some(Ok(event)) => {
                    let Some(runtime) = runtime.upgrade() else {
                        return;
                    };
                    if let Some(event) = map_overlay_event(event) {
                        runtime.handle_event_gen(event, generation);
                    }
                }
                Some(Err(e)) => {
                    eprintln!("desktop HUD event stream: {e}");
                    return;
                }
                None => return,
            }
        }
    });
}

#[cfg(feature = "desktop")]
fn pill_for(phase: DesktopPhase) -> deskdive::overlay::PillState {
    use deskdive::overlay::PillState;
    match phase {
        DesktopPhase::Command => PillState::Ready,
        DesktopPhase::Type => PillState::Listening,
        DesktopPhase::Handover => PillState::Running,
        DesktopPhase::Blocked => PillState::Paused,
        DesktopPhase::Stopped => PillState::Terminated,
    }
}

/// One HUD scene: pill + phase label. Shared by the
/// switch-on present-ack and the HUD thread so the
/// acknowledged first scene is the scene that stays.
#[cfg(feature = "desktop")]
fn hud_scene(
    phase: DesktopPhase,
    revision: u64,
) -> deskdive::overlay::Scene {
    hud_label_scene(pill_for(phase), phase.hud_text(), revision)
}

#[cfg(feature = "desktop")]
fn hud_label_scene(
    pill: deskdive::overlay::PillState,
    label: String,
    revision: u64,
) -> deskdive::overlay::Scene {
    use deskdive::desktop::{NormPoint, Rect};
    use deskdive::overlay::{OverlayShape, Scene};
    Scene {
        revision,
        // Phase label only; no capture is taken, so
        // bounds are the normalized label canvas, not
        // a measured display (real-display placement
        // is UNVERIFIED until an owner desktop run).
        bounds: Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        shapes: vec![OverlayShape::Label {
            at: NormPoint { x: 0.5, y: 0.06 },
            text: label,
        }],
        pill,
    }
}

#[cfg(feature = "desktop")]
fn hud_thread(
    overlay: Arc<dyn deskdive::overlay::Overlay>,
    rx: std::sync::mpsc::Receiver<HudCommand>,
    initial_phase: DesktopPhase,
) {
    use deskdive::overlay::{HudContext, PillState};
    // Revision 1 was the switch-on present-ack; seed
    // `shown` with it so the thread does not re-present
    // the same scene (refs #849 reopen).
    let mut revision: u64 = 1;
    let mut phase = initial_phase;
    let mut editing = false;
    let mut notice: Option<(String, std::time::Instant)> = None;
    let mut shown: Option<(PillState, String)> =
        Some((pill_for(phase), phase.hud_text()));
    let present = |overlay: &Arc<dyn deskdive::overlay::Overlay>,
                   revision: &mut u64,
                   shown: &mut Option<(PillState, String)>,
                   pill: PillState,
                   label: String| {
        if shown.as_ref() == Some(&(pill.clone(), label.clone())) {
            return;
        }
        *shown = Some((pill.clone(), label.clone()));
        *revision += 1;
        let scene = hud_label_scene(pill, label, *revision);
        if let Err(e) = futures::executor::block_on(
            overlay.present_hud(scene, HudContext::default()),
        ) {
            eprintln!("desktop HUD: present failed: {e}");
            // Not shown: next command re-presents
            // instead of deduping against a scene the
            // desktop never accepted.
            *shown = None;
        }
    };
    loop {
        let timeout = notice.as_ref().map(|(_, at)| {
            std::time::Duration::from_secs(8)
                .saturating_sub(at.elapsed())
        });
        let command = match timeout {
            Some(timeout) => rx.recv_timeout(timeout),
            None => rx
                .recv()
                .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected),
        };
        match command {
            Ok(HudCommand::Shutdown) => break,
            Ok(HudCommand::Phase(next)) => {
                phase = next;
                // Refresh ticks feed phase truth every
                // tick; an active notice (ask outcome)
                // must stay readable until it expires,
                // not be overwritten within one tick
                // (refs #849 pencil verdict: editor
                // closed, pill back, no result visible).
                if !editing && notice.is_none() {
                    present(
                        &overlay,
                        &mut revision,
                        &mut shown,
                        pill_for(phase),
                        phase.hud_text(),
                    );
                }
            }
            Ok(HudCommand::PresentPhase(next)) => {
                phase = next;
                editing = false;
                notice = None;
                present(
                    &overlay,
                    &mut revision,
                    &mut shown,
                    pill_for(phase),
                    phase.hud_text(),
                );
            }
            Ok(HudCommand::Editing) => {
                editing = true;
                notice = None;
                present(
                    &overlay,
                    &mut revision,
                    &mut shown,
                    PillState::Editing,
                    "rtui · ask".into(),
                );
            }
            Ok(HudCommand::Notice(text)) => {
                editing = false;
                let label: String = text.chars().take(120).collect();
                notice = Some((label.clone(), std::time::Instant::now()));
                present(
                    &overlay,
                    &mut revision,
                    &mut shown,
                    pill_for(phase),
                    label,
                );
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Notice expired: back to phase truth.
                notice = None;
                if !editing {
                    present(
                        &overlay,
                        &mut revision,
                        &mut shown,
                        pill_for(phase),
                        phase.hud_text(),
                    );
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break
            }
        }
    }
    // Overlay drops here: worker thread joins, overlay
    // window disappears, display connection closes.
    drop(overlay);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_mapping_is_honest() {
        assert_eq!(phase_for(true, false), DesktopPhase::Command);
        assert_eq!(phase_for(false, false), DesktopPhase::Blocked);
        assert_eq!(phase_for(true, true), DesktopPhase::Handover);
        assert_eq!(phase_for(false, true), DesktopPhase::Handover);
    }

    #[test]
    fn decide_covers_auto_on_off_by_feature_and_remembered() {
        // refs #839/#849: HUD auto-on is the default in
        // desktop-feature builds; explicit-on without
        // the feature is a named hard error; auto
        // without it is off + named unavailable;
        // --no-desktop always wins; remembered off
        // holds Auto off but explicit --desktop wins.
        assert_eq!(DesktopMode::default(), DesktopMode::Auto);
        assert_eq!(
            decide(DesktopMode::Auto, true, false),
            DesktopDecision::TryHud
        );
        assert_eq!(
            decide(DesktopMode::On, true, true),
            DesktopDecision::TryHud
        );
        assert_eq!(
            decide(DesktopMode::Auto, true, true),
            DesktopDecision::OffRemembered
        );
        assert_eq!(
            decide(DesktopMode::Off, true, false),
            DesktopDecision::OffOptOut
        );
        assert_eq!(
            decide(DesktopMode::Off, false, true),
            DesktopDecision::OffOptOut
        );
        match decide(DesktopMode::Auto, false, false) {
            DesktopDecision::OffNoFeature(reason) => {
                assert!(reason.contains("no `desktop` feature"), "{reason}");
                assert!(reason.contains("glibc desktop build"), "{reason}");
            }
            other => panic!("auto/no-feature: {other:?}"),
        }
        match decide(DesktopMode::On, false, false) {
            DesktopDecision::HardError(reason) => {
                assert!(reason.contains("desktop HUD unavailable"), "{reason}");
            }
            other => panic!("on/no-feature: {other:?}"),
        }
    }

    #[test]
    fn hud_text_names_rtui_phase() {
        assert_eq!(DesktopPhase::Command.hud_text(), "rtui · COMMAND");
        assert_eq!(DesktopPhase::Blocked.hud_text(), "rtui · BLOCKED");
    }

    #[test]
    fn event_to_action_mapping_849() {
        // Stop always switches off, even mid-edit.
        let mut machine = HudMachine {
            phase: DesktopPhase::Command,
            editing: true,
        };
        assert_eq!(
            machine.on_event(HudEvent::StopClicked),
            vec![HudAction::SwitchOff]
        );
        assert!(!machine.editing);

        // Pencil -> Editing; Enter asks; Esc cancels;
        // empty Enter cancels without asking.
        let mut machine = HudMachine {
            phase: DesktopPhase::Command,
            editing: false,
        };
        assert_eq!(
            machine.on_event(HudEvent::BeginEdit),
            vec![HudAction::PresentEditing]
        );
        assert_eq!(
            machine.on_event(HudEvent::SubmitCommand(
                "  check the build  ".into()
            )),
            vec![HudAction::Ask("check the build".into())]
        );
        assert_eq!(
            machine.on_event(HudEvent::BeginEdit),
            vec![HudAction::PresentEditing]
        );
        assert_eq!(
            machine.on_event(HudEvent::CancelEdit),
            vec![HudAction::PresentPhase]
        );
        assert_eq!(
            machine.on_event(HudEvent::CancelEdit),
            Vec::<HudAction>::new()
        );
        machine.on_event(HudEvent::BeginEdit);
        assert_eq!(
            machine.on_event(HudEvent::SubmitCommand("   ".into())),
            vec![HudAction::PresentPhase]
        );

        // Resume re-checks only on BLOCKED; elsewhere it
        // is a named notice, never a fake resume.
        let mut blocked = HudMachine {
            phase: DesktopPhase::Blocked,
            editing: false,
        };
        assert_eq!(
            blocked.on_event(HudEvent::ResumeClicked),
            vec![HudAction::RecheckHc]
        );
        let mut command = HudMachine {
            phase: DesktopPhase::Command,
            editing: false,
        };
        match &command.on_event(HudEvent::ResumeClicked)[..] {
            [HudAction::Notice(text)] => {
                assert!(text.contains("nothing to resume"), "{text}")
            }
            other => panic!("resume on COMMAND: {other:?}"),
        }
    }

    #[test]
    fn switch_disabled_named_without_feature_or_no_desktop() {
        // Thin/Android (no feature): Auto starts off and
        // switch-on is the named no-feature reason.
        // --no-desktop: switch disabled for the run in
        // every build. (In desktop builds the Auto arm
        // tries a real overlay, so only test it where
        // the feature is off.)
        #[cfg(not(feature = "desktop"))]
        {
            let runtime =
                DesktopRuntime::start(DesktopMode::Auto, None)
                    .unwrap();
            let state = runtime.state();
            assert!(!state.on && !state.switchable);
            let err = runtime.switch(true, "test").unwrap_err();
            assert!(err.contains("no `desktop` feature"), "{err}");
        }
        let runtime =
            DesktopRuntime::start(DesktopMode::Off, None).unwrap();
        let state = runtime.state();
        assert!(!state.on && !state.switchable);
        assert!(state.reason.contains("--no-desktop"), "{state:?}");
        let err = runtime.switch(true, "test").unwrap_err();
        assert!(err.contains("--no-desktop"), "{err}");
        // Explicit --desktop without the feature: hard
        // error, never a silent no-op.
        #[cfg(not(feature = "desktop"))]
        assert!(
            DesktopRuntime::start(DesktopMode::On, None).is_err()
        );
    }

    #[test]
    fn show_window_choice_named_outcomes_852() {
        // Ancestor-owned exact window, no WINDOWID
        // (Rio-style): unique match raises.
        assert_eq!(
            choose_terminal_window(None, &["42".into()]).unwrap(),
            "42"
        );
        // Missing: named, never guessed.
        let err = choose_terminal_window(None, &[]).unwrap_err();
        assert!(err.contains("unavailable"), "{err}");
        // Ambiguous: several windows of one terminal.
        let err =
            choose_terminal_window(None, &["42".into(), "43".into()])
                .unwrap_err();
        assert!(err.contains("ambiguous"), "{err}");
        // WINDOWID confirmed by ancestor ownership.
        assert_eq!(
            choose_terminal_window(Some("42"), &["42".into()]).unwrap(),
            "42"
        );
        // WINDOWID with no _NET_WM_PID evidence is
        // unverified: named refusal, never raised.
        let err = choose_terminal_window(Some("42"), &[]).unwrap_err();
        assert!(err.contains("unverified"), "{err}");
        // WINDOWID contradicting ancestor ownership:
        // stale/nested, refuse rather than guess.
        let err =
            choose_terminal_window(Some("99"), &["42".into()]).unwrap_err();
        assert!(err.contains("ambiguous"), "{err}");
    }

    #[test]
    fn show_identity_helpers_852() {
        assert_eq!(
            parse_ppid("123 (rio) S 100 123 123 0 -1 4194304"),
            Some(100)
        );
        assert_eq!(
            parse_ppid("123 (weird ) name) S 100 123"),
            Some(100)
        );
        assert_eq!(parse_ppid("garbage"), None);
        assert_eq!(normalize_display(":0").as_deref(), Some(":0.0"));
        assert_eq!(
            normalize_display("localhost:0.0").as_deref(),
            Some(":0.0")
        );
        assert_eq!(
            normalize_display("unix:1").as_deref(),
            Some(":1.0")
        );
        assert_eq!(
            normalize_display("otherhost:0").as_deref(),
            Some("otherhost:0.0")
        );
        assert_ne!(
            normalize_display(":0"),
            normalize_display("otherhost:0")
        );
        assert_eq!(normalize_display("nonsense"), None);
        // Ancestor walk includes self, bounded, no cycle.
        let ancestors = ancestor_pids(std::process::id());
        assert_eq!(ancestors.first(), Some(&std::process::id()));
        assert!(ancestors.len() <= 32);
        // Start time parses field 22 and verifies self;
        // missing/mismatched identity is named. /proc is
        // Linux-only; other platforms skip this part.
        #[cfg(target_os = "linux")]
        {
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        let start = parse_start_time(&stat).unwrap();
        assert!(start > 0);
        let verified =
            verified_ancestors(Some(std::process::id()), Some(start))
                .unwrap();
        assert_eq!(verified.first(), Some(&std::process::id()));
        assert!(verified_ancestors(Some(std::process::id()), None)
            .unwrap_err()
            .contains("unverified"));
        assert!(verified_ancestors(
            Some(std::process::id()),
            Some(start + 1)
        )
        .unwrap_err()
        .contains("reused"));
        }
    }

    #[test]
    fn show_named_unavailable_when_desktop_off_852() {
        // --no-desktop: switch off, Show names it and
        // never touches a window.
        let runtime =
            DesktopRuntime::start(DesktopMode::Off, None).unwrap();
        let identity = TerminalWindowIdentity {
            pid: Some(std::process::id()),
            start_time: process_start_time(std::process::id()),
            x11_id: Some("42".into()),
            display: Some(":0".into()),
            wayland: false,
        };
        let err = runtime.show_terminal_window(&identity).unwrap_err();
        assert!(err.contains("desktop switch is off"), "{err}");
        assert!(err.contains("--no-desktop"), "{err}");
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn fake_overlay_stop_releases_and_switch_restores_849() {
        use deskdive::overlay::{FakeOverlay, OverlayEvent, PillState};
        // Fresh fake per factory call (refs #849
        // reopen): switch-on must recreate the overlay,
        // not revive the released one. The old test
        // reused one fake clone, so recreate was
        // untested while the real desktop failed it.
        let latest: Arc<Mutex<Option<FakeOverlay>>> =
            Arc::new(Mutex::new(None));
        let factory_latest = latest.clone();
        let fake = || {
            latest.lock().unwrap().clone().expect("factory ran")
        };
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-849-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let remembered = dir.join("default.desktop-off");
        let runtime = DesktopRuntime::start_with_factory(
            DesktopMode::Auto,
            Some(remembered.clone()),
            Arc::new(move || {
                let fresh = FakeOverlay::new();
                *factory_latest.lock().unwrap() =
                    Some(fresh.clone());
                Ok(Arc::new(fresh)
                    as Arc<dyn deskdive::overlay::Overlay>)
            }),
        )
        .unwrap();
        // FakeOverlay is not a visible surface by
        // default; if start refused it, the switch state
        // names why and this test cannot proceed.
        if !runtime.state().on {
            panic!(
                "fake overlay start refused: {:?}",
                runtime.state()
            );
        }
        assert_eq!(runtime.hud_threads_owned(), 2);
        runtime.set_phase(DesktopPhase::Command);

        // Ask handler capture for the pencil path.
        let asked = Arc::new(Mutex::new(Vec::<String>::new()));
        let asked2 = asked.clone();
        runtime.set_ask_handler(Arc::new(move |text| {
            asked2.lock().unwrap().push(text);
            Ok("ask sent to master".into())
        }));

        let wait_scene = |pill: PillState| {
            for _ in 0..100 {
                if fake().scene().is_some_and(|s| s.pill == pill) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("scene pill never became {pill:?}: {:?}", fake().scene());
        };
        wait_scene(PillState::Ready);

        // Pencil -> Editing scene; Enter -> ask handler.
        fake().emit(OverlayEvent::BeginEdit);
        wait_scene(PillState::Editing);
        fake().emit(OverlayEvent::SubmitCommand("hello master".into()));
        for _ in 0..100 {
            if !asked.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["hello master".to_string()]
        );
        // Enter visibly confirms: notice label scene
        // (ask sending / ask sent), never silent.
        let label_of = |fake: &FakeOverlay| {
            fake.scene().and_then(|scene| {
                scene.shapes.iter().find_map(|shape| {
                    match shape {
                        deskdive::overlay::OverlayShape::Label {
                            text, ..
                        } => Some(text.clone()),
                        _ => None,
                    }
                })
            })
        };
        let mut notice_seen = String::new();
        for _ in 0..100 {
            notice_seen = label_of(&fake()).unwrap_or_default();
            if notice_seen.contains("ask sent to master") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            notice_seen.contains("ask sent to master"),
            "notice label: {notice_seen:?}"
        );
        // Daemon refresh phase ticks must not
        // overwrite the outcome notice.
        for _ in 0..5 {
            runtime.set_phase(DesktopPhase::Command);
            std::thread::sleep(
                std::time::Duration::from_millis(20),
            );
        }
        assert!(
            label_of(&fake())
                .unwrap_or_default()
                .contains("ask sent to master"),
            "notice overwritten by phase tick: {:?}",
            label_of(&fake())
        );
        // Empty Enter cancels visibly back to phase
        // pill, sends nothing.
        fake().emit(OverlayEvent::BeginEdit);
        wait_scene(PillState::Editing);
        fake().emit(OverlayEvent::SubmitCommand("   ".into()));
        wait_scene(PillState::Ready);
        assert_eq!(asked.lock().unwrap().len(), 1);

        // Stop click -> real release: state off, HUD +
        // pump threads gone, remembered off written.
        fake().emit(OverlayEvent::StopClicked);
        // State flips off before teardown + remembered
        // write finish; poll for the full release, not
        // just the state (load made this race real).
        for _ in 0..500 {
            if !runtime.state().on
                && runtime.hud_threads_owned() == 0
                && remembered.exists()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!runtime.state().on, "{:?}", runtime.state());
        assert_eq!(runtime.hud_threads_owned(), 0);
        assert!(remembered.exists(), "switch-off remembered");

        // Way back on from a face; remembered cleared.
        assert_eq!(runtime.state().reason_short, "off by Stop");
        let state = runtime.switch(true, "test").unwrap();
        assert!(state.on);
        assert!(state.reason.is_empty() && state.reason_short.is_empty());
        assert!(!remembered.exists());
        assert_eq!(runtime.hud_threads_owned(), 2);
        // Recreated overlay already presented Ready
        // (present-ack), not a fire-and-forget thread.
        wait_scene(PillState::Ready);

        // Daemon shutdown releases without remembering.
        runtime.shutdown();
        assert!(!runtime.state().on);
        assert_eq!(runtime.hud_threads_owned(), 0);
        assert!(!remembered.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_reason_names_failure_untruncated_849() {
        assert_eq!(short_reason(""), "");
        assert_eq!(short_reason(NO_FEATURE_REASON), "no desktop feature");
        assert_eq!(short_reason(NO_DESKTOP_REASON), "off by --no-desktop");
        assert_eq!(short_reason(REMEMBERED_OFF_REASON), "remembered off");
        assert_eq!(
            short_reason("desktop HUD switched off (hud-stop); turn it on"),
            "off by Stop"
        );
        assert_eq!(
            short_reason("desktop HUD unavailable: present failed: x"),
            "present failed"
        );
        assert_eq!(
            short_reason("desktop HUD unavailable: overlay create timed out after 8s"),
            "switch-on timed out"
        );
        for reason in [
            NO_FEATURE_REASON,
            NO_DESKTOP_REASON,
            REMEMBERED_OFF_REASON,
        ] {
            assert!(short_reason(reason).chars().count() <= 24);
        }
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn switch_on_present_failure_named_not_silent_849() {
        use deskdive::overlay::{
            FakeOverlay, Overlay, OverlayError, Scene,
        };
        // Overlay that is a visible surface but refuses
        // every present: switch-on must fail named and
        // stay off, never claim on (refs #849 reopen).
        struct PresentFail(FakeOverlay);
        impl Overlay for PresentFail {
            fn presentation_slot(
                &self,
            ) -> &deskdive::overlay::PresentationSlot {
                self.0.presentation_slot()
            }
            fn is_visible_surface(&self) -> bool {
                true
            }
            fn present(
                &self,
                _scene: Scene,
            ) -> futures::future::BoxFuture<
                '_,
                Result<(), OverlayError>,
            > {
                Box::pin(async {
                    Err(OverlayError::Unavailable(
                        "fake present refused".into(),
                    ))
                })
            }
            fn events(
                &self,
            ) -> futures::stream::BoxStream<
                'static,
                Result<
                    deskdive::overlay::OverlayEvent,
                    OverlayError,
                >,
            > {
                self.0.events()
            }
            fn hide_for_capture(
                &self,
            ) -> futures::future::BoxFuture<
                '_,
                Result<(), OverlayError>,
            > {
                Box::pin(async { Ok(()) })
            }
            fn restore_after_capture(
                &self,
            ) -> futures::future::BoxFuture<
                '_,
                Result<(), OverlayError>,
            > {
                Box::pin(async { Ok(()) })
            }
        }
        let runtime = DesktopRuntime::start_with_factory(
            DesktopMode::Auto,
            None,
            Arc::new(|| {
                Ok(Arc::new(PresentFail(FakeOverlay::new()))
                    as Arc<dyn Overlay>)
            }),
        )
        .unwrap();
        assert!(!runtime.state().on, "{:?}", runtime.state());
        assert!(
            runtime.state().reason.contains("present failed"),
            "{:?}",
            runtime.state()
        );
        assert_eq!(runtime.state().reason_short, "present failed");
        assert_eq!(runtime.hud_threads_owned(), 0);
        let err = runtime.switch(true, "test").unwrap_err();
        assert!(err.contains("present failed"), "{err}");
        assert!(err.contains("fake present refused"), "{err}");
        assert!(!runtime.state().on);
        // Factory failure likewise named in state.
        let runtime = DesktopRuntime::start_with_factory(
            DesktopMode::Auto,
            None,
            Arc::new(|| Err("no display fake".to_string())),
        )
        .unwrap();
        assert!(!runtime.state().on);
        assert!(
            runtime.state().reason.contains("no display fake"),
            "{:?}",
            runtime.state()
        );
        assert_eq!(runtime.state().reason_short, "no display fake");
    }
}
