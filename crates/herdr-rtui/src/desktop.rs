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
//! C1 eyes (refs #855): the same runtime owns the real
//! capture backend and overlay drawing behind
//! `herdr.desktop.observe`/`annotate`. A human face
//! grants one window/workspace (expiry-bound, HUD label
//! shows it while live); observe returns the semantic
//! window list first and a bounded crop only when the
//! granted window is foreground and changed — never
//! whole-desktop by default, never another window's
//! pixels. Annotate draws arrow/box/label + companion
//! ring on the real overlay with TTL + clear-by-id;
//! human mark-back queues a named `desktop.mark` event.
//! Stop/switch-off revokes the grant first, then drops
//! backend + overlay (zero capture work while off,
//! measured on->off->on like refs #849). Act
//! (click/type) stays plan id+hash approve and is not
//! this slice.
//!
//! Principle: Honesty (primary), Terminal-first (secondary).
//! Class: just-us.
//! Boundary: daemon-side HUD + switch + ask + grant-scoped
//! observe/annotate; no desktop actuation in this slice.
//! Stock upstream: no equivalent in in-repo upstream docs (GUI UNVERIFIED); ours, refs #811/#849/#855.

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
    pub phase: DesktopPhase,
}

impl DesktopState {
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::json!({
            "on": self.on,
            "stopped": !self.on,
            "switchable": self.switchable,
            "reason": self.reason,
            "phase": if self.on { self.phase.label() } else { "STOPPED" },
        })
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

#[cfg(feature = "desktop")]
type EyesFactory = Arc<
    dyn Fn(
        ) -> Result<Arc<dyn deskdive::desktop::DesktopBackend>, String>
        + Send
        + Sync,
>;

/// One annotation as the HUD thread draws it (refs
/// #855 slice 2): normalized coordinates over the
/// capture canvas, expiry in unix seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnDraw {
    pub id: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub box_: Option<(f64, f64, f64, f64)>,
    pub expires_at: u64,
}

enum HudCommand {
    Phase(DesktopPhase),
    Editing,
    Notice(String),
    /// Full live annotation set to draw (empty clears).
    Annotations(Vec<AnnDraw>),
    /// Live grant label + expiry unix secs (None clears).
    GrantLabel(Option<(String, u64)>),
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
    /// Real capture backend (refs #855), created on
    /// switch-on and dropped on switch-off so off means
    /// zero capture work, not a hidden capturer.
    #[cfg(feature = "desktop")]
    backend: Option<Arc<dyn deskdive::desktop::DesktopBackend>>,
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
    /// Why capture is unavailable while the HUD is on
    /// (no display for the backend), named on observe.
    eyes_error: String,
    /// Last crop (window id, hash) for changed-only
    /// crops (refs #855).
    last_crop: Option<(String, String)>,
}

/// The daemon desktop runtime: one switch, remembered
/// off, real release on off (refs #849).
pub struct DesktopRuntime {
    inner: Mutex<Inner>,
    remembered_path: Option<PathBuf>,
    #[cfg(feature = "desktop")]
    factory: OverlayFactory,
    #[cfg(feature = "desktop")]
    eyes_factory: EyesFactory,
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
            #[cfg(feature = "desktop")]
            Arc::new(platform_eyes_factory),
        )
    }

    fn start_with_factory(
        mode: DesktopMode,
        remembered_path: Option<PathBuf>,
        #[cfg(feature = "desktop")] factory: OverlayFactory,
        #[cfg(feature = "desktop")] eyes_factory: EyesFactory,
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
                    phase: DesktopPhase::Stopped,
                },
                false,
            ),
            DesktopDecision::OffRemembered => (
                DesktopState {
                    on: false,
                    switchable: true,
                    reason: REMEMBERED_OFF_REASON.into(),
                    phase: DesktopPhase::Stopped,
                },
                false,
            ),
            DesktopDecision::OffNoFeature(reason) => (
                DesktopState {
                    on: false,
                    switchable: false,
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
                eyes_error: String::new(),
                last_crop: None,
            }),
            remembered_path,
            #[cfg(feature = "desktop")]
            factory,
            #[cfg(feature = "desktop")]
            eyes_factory,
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
            let overlay = (self.factory)().map_err(|e| {
                let reason = format!("desktop HUD unavailable: {e}");
                let mut inner = self.inner.lock().unwrap();
                inner.state.on = false;
                inner.state.reason = reason.clone();
                drop(inner);
                self.notify();
                reason
            })?;
            if !overlay.is_visible_surface() {
                let reason = "desktop HUD unavailable: no visible overlay \
                     surface on this session (Wayland portal / \
                     display not reachable)"
                    .to_string();
                let mut inner = self.inner.lock().unwrap();
                inner.state.on = false;
                inner.state.reason = reason.clone();
                drop(inner);
                self.notify();
                return Err(reason);
            }
            // Real capture backend (refs #855): created
            // with the HUD, dropped at switch-off. A
            // backend failure does not kill the HUD;
            // observe names it instead of faking eyes.
            let (backend, eyes_error) = match (self.eyes_factory)() {
                Ok(backend) => (Some(backend), String::new()),
                Err(e) => {
                    eprintln!(
                        "desktop eyes unavailable: {e}; HUD on,                          observe will name this"
                    );
                    (None, e)
                }
            };
            let overlay_weak = Arc::downgrade(&overlay);
            let events = overlay.events();
            let (tx, rx) = std::sync::mpsc::channel::<HudCommand>();
            let phase = self.inner.lock().unwrap().machine.phase;
            let hud_thread = std::thread::Builder::new()
                .name("rtui-desktop-hud".into())
                .spawn(move || hud_thread(overlay, rx, phase))
                .map_err(|e| format!("desktop HUD thread: {e}"))?;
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
                .map_err(|e| format!("desktop HUD event thread: {e}"))?;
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
                    backend,
                });
                inner.eyes_error = eyes_error;
                inner.last_crop = None;
                inner.state.on = true;
                inner.state.reason = String::new();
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
            inner.machine.editing = false;
            inner.hud.take()
        };
        // Stop revokes the live grant first (refs #855),
        // before any teardown: no observe can slip in
        // against a grant the human just stopped.
        if let Some(revoked) =
            ratatui_shell::desktop::revoke(source)
        {
            eprintln!(
                "desktop grant revoked ({source}): {}",
                revoked["windowId"]
            );
        }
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
                    self.send_hud(HudCommand::Phase(phase));
                }
                HudAction::Notice(text) => self.notice(text),
                HudAction::Ask(text) => {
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

    /// Install this runtime as the daemon eyes provider
    /// behind `herdr.desktop.*` (refs #855). Called once
    /// by headless; thin builds install too, and every
    /// call names the no-feature reason instead of
    /// faking eyes.
    pub fn install_eyes(self: &Arc<Self>) {
        ratatui_shell::desktop::set_provider(Arc::new(Eyes {
            runtime: Arc::downgrade(self),
        }));
    }

    /// Human-face grant (refs #855): validate the window
    /// against the real semantic window list, then grant
    /// exactly that one window/workspace, expiry-bound,
    /// HUD-visible while live. Mods cannot grant
    /// themselves; only daemon face verbs reach this.
    pub fn grant_window(
        &self,
        window_id: &str,
        ttl_secs: u64,
    ) -> Result<serde_json::Value, String> {
        #[cfg(not(feature = "desktop"))]
        {
            let _ = (window_id, ttl_secs);
            Err(NO_FEATURE_REASON.into())
        }
        #[cfg(feature = "desktop")]
        {
            if !self.state().on {
                return Err(format!(
                    "desktop-grant: desktop switch is off ({})",
                    self.state().reason
                ));
            }
            let backend = self.backend()?;
            let windows = futures::executor::block_on(
                backend.list_windows(),
            )
            .map_err(|e| format!("desktop-grant: {e}"))?
            .ok_or(
                "desktop-grant: window enumeration unavailable \
                 on this desktop backend",
            )?;
            let window = windows
                .iter()
                .find(|w| w.id == window_id)
                .ok_or_else(|| {
                    format!(
                        "desktop-grant: unknown window {window_id} \
                         (observe the semantic list via a grant, \
                         or check the window still exists)"
                    )
                })?;
            let granted = ratatui_shell::desktop::grant(
                &window.id,
                &window.title,
                window.app.as_deref(),
                ttl_secs,
            )?;
            let expires = granted["expiresAt"].as_u64().unwrap_or(0);
            let title = if window.title.is_empty() {
                window.id.clone()
            } else {
                window.title.clone()
            };
            self.send_hud(HudCommand::GrantLabel(Some((
                format!("rtui · watching {title} · Stop revokes"),
                expires,
            ))));
            Ok(granted)
        }
    }

    /// Human revoke (refs #855): grant gone, HUD label
    /// back to phase truth.
    pub fn revoke_grant(&self, reason: &str) -> serde_json::Value {
        let revoked = ratatui_shell::desktop::revoke(reason);
        self.send_hud(HudCommand::GrantLabel(None));
        serde_json::json!({"revoked": revoked})
    }

    /// Daemon-face observe/annotate/mark entry points
    /// (refs #855): same core the mods use, so CI and
    /// faces exercise the real path, not a side door.
    pub fn observe(&self) -> Result<serde_json::Value, String> {
        host_result("desktop.observe", None)
    }

    pub fn annotate(
        &self,
        spec: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        host_result("desktop.annotate", Some(&spec.to_string()))
    }

    pub fn clear_annotate(
        &self,
        annotation_id: &str,
    ) -> Result<serde_json::Value, String> {
        host_result(
            "desktop.clear-annotate",
            Some(
                &serde_json::json!({"annotationId": annotation_id})
                    .to_string(),
            ),
        )
    }

    pub fn mark(
        &self,
        annotation_id: &str,
        x: f64,
        y: f64,
        note: &str,
    ) -> Result<serde_json::Value, String> {
        ratatui_shell::desktop::mark(annotation_id, x, y, note)
    }

    #[cfg(feature = "desktop")]
    fn backend(
        &self,
    ) -> Result<Arc<dyn deskdive::desktop::DesktopBackend>, String>
    {
        let inner = self.inner.lock().unwrap();
        match inner
            .hud
            .as_ref()
            .and_then(|h| h.backend.clone())
        {
            Some(backend) => Ok(backend),
            None if !inner.eyes_error.is_empty() => Err(format!(
                "desktop eyes unavailable: no display / capture \
                 backend ({})",
                inner.eyes_error
            )),
            None => Err(
                "desktop eyes unavailable: desktop switch is off"
                    .into(),
            ),
        }
    }

    /// Real observation for a live grant (refs #855
    /// slice 1): semantic window list first; bounded
    /// crop only when the granted window is foreground
    /// and its pixels changed since the last crop.
    /// Another window's pixels are never returned, and
    /// whole-desktop is never the default.
    #[cfg(feature = "desktop")]
    fn observe_grant(
        &self,
        grant: &ratatui_shell::desktop::Grant,
    ) -> Result<serde_json::Value, String> {
        use deskdive::desktop::CaptureRequest;
        if !self.state().on {
            return Err(format!(
                "desktop.observe: desktop switch is off ({})",
                self.state().reason
            ));
        }
        let backend = self.backend()?;
        let windows = futures::executor::block_on(
            backend.list_windows(),
        )
        .map_err(|e| format!("desktop.observe: {e}"))?;
        // Passive capture: HUD-excluded frame, bounded
        // size, foreground display only (never
        // full_desktop by default).
        let frame = futures::executor::block_on(
            backend.observe_passive(CaptureRequest {
                monitor_id: None,
                max_size: Some((1280, 800)),
                full_desktop: false,
            }),
        )
        .map_err(|e| {
            format!("desktop.observe: capture failed: {e}")
        })?;
        let active = frame.active_window.clone();
        let semantic: Vec<serde_json::Value> = windows
            .as_ref()
            .map(|list| {
                list.iter()
                    .map(|w| {
                        serde_json::json!({
                            "windowId": w.id,
                            "title": w.title,
                            "app": w.app,
                            "class": w.class,
                            "granted": w.id == grant.window_id,
                            "foreground": active.as_ref()
                                .is_some_and(|a| a.id == w.id),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut crop = serde_json::json!({
            "changed": false,
            "withheld": "granted window is not foreground; \
                         crop withheld (never whole-desktop, \
                         never another window's pixels)",
        });
        if let Some(active) = &active {
            if active.id == grant.window_id {
                match active.bounds {
                    Some(bounds) => {
                        crop = self.crop_frame(&frame, bounds, grant);
                    }
                    None => {
                        crop = serde_json::json!({
                            "changed": false,
                            "withheld": "granted window bounds \
                                         unknown on this backend; \
                                         semantic observation only",
                        });
                    }
                }
            }
        }
        Ok(serde_json::json!({
            "windows": semantic,
            "semanticUnavailable": windows.is_none(),
            "activeWindow": active.as_ref().map(|a| {
                serde_json::json!({
                    "windowId": a.id, "title": a.title,
                    "app": a.app,
                    "bounds": a.bounds.map(|b| serde_json::json!({
                        "x": b.x, "y": b.y,
                        "width": b.width, "height": b.height,
                    })),
                })
            }),
            "bounds": {
                "x": frame.bounds.x, "y": frame.bounds.y,
                "width": frame.bounds.width,
                "height": frame.bounds.height,
            },
            "monitors": frame.monitors.len(),
            "observationId": frame.observation_id,
            "crop": crop,
        }))
    }

    /// Crop the granted window out of the capture,
    /// downscale to a bounded size, hash for
    /// changed-only delivery (refs #855).
    #[cfg(feature = "desktop")]
    fn crop_frame(
        &self,
        frame: &deskdive::desktop::Observation,
        window: deskdive::desktop::Rect,
        grant: &ratatui_shell::desktop::Grant,
    ) -> serde_json::Value {
        let (fw, fh) = (frame.frame.width(), frame.frame.height());
        if fw == 0 || fh == 0 || frame.bounds.width == 0 {
            return serde_json::json!({
                "changed": false,
                "withheld": "capture frame empty",
            });
        }
        // Window bounds are desktop pixels; the frame may
        // be downscaled from the capture bounds.
        let sx = f64::from(fw) / f64::from(frame.bounds.width);
        let sy = f64::from(fh)
            / f64::from(frame.bounds.height.max(1));
        let x0 = ((f64::from(window.x - frame.bounds.x) * sx)
            .round() as i64)
            .clamp(0, i64::from(fw));
        let y0 = ((f64::from(window.y - frame.bounds.y) * sy)
            .round() as i64)
            .clamp(0, i64::from(fh));
        let x1 = (x0
            + (f64::from(window.width) * sx).round() as i64)
            .clamp(x0, i64::from(fw));
        let y1 = (y0
            + (f64::from(window.height) * sy).round() as i64)
            .clamp(y0, i64::from(fh));
        if x1 <= x0 || y1 <= y0 {
            return serde_json::json!({
                "changed": false,
                "withheld": "granted window outside the \
                             captured display",
            });
        }
        let (rgba, w, h) = crop_rgba_bounded(
            frame.frame.as_raw(),
            fw,
            fh,
            x0 as u32,
            y0 as u32,
            (x1 - x0) as u32,
            (y1 - y0) as u32,
            640,
        );
        let hash = fnv1a_hex(&rgba);
        let changed = {
            let mut inner = self.inner.lock().unwrap();
            let changed = inner.last_crop.as_ref().is_none_or(
                |(window_id, last)| {
                    window_id != &grant.window_id || last != &hash
                },
            );
            if changed {
                inner.last_crop =
                    Some((grant.window_id.clone(), hash.clone()));
            }
            changed
        };
        if !changed {
            return serde_json::json!({
                "changed": false,
                "width": w, "height": h, "hash": hash,
                "note": "unchanged since last crop; pixels \
                         not resent",
            });
        }
        serde_json::json!({
            "changed": true,
            "width": w, "height": h, "hash": hash,
            "format": "bmp",
            "dataUrl": format!(
                "data:image/bmp;base64,{}",
                base64_encode(&bmp_encode(&rgba, w, h))
            ),
        })
    }

    /// Draw the live annotation set on the real overlay
    /// (refs #855 slice 2). Switch off = named refusal.
    fn present_annotations(
        &self,
        annotations: &[ratatui_shell::desktop::Annotation],
    ) -> Result<(), String> {
        if !self.state().on {
            return Err(format!(
                "desktop switch is off ({})",
                self.state().reason
            ));
        }
        let draws: Vec<AnnDraw> = annotations
            .iter()
            .map(|a| AnnDraw {
                id: a.id.clone(),
                label: a.label.clone(),
                x: a.x,
                y: a.y,
                box_: a.box_,
                expires_at: a.expires_at,
            })
            .collect();
        let tx = {
            let inner = self.inner.lock().unwrap();
            inner.hud.as_ref().map(|h| h.tx.clone())
        };
        match tx {
            Some(tx) => tx
                .send(HudCommand::Annotations(draws))
                .map_err(|_| "HUD thread gone".to_string()),
            None => Err("HUD not running".into()),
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

/// Eyes provider installed into the mod-API core
/// (refs #855): weak runtime ref, so a dropped daemon
/// runtime names itself unavailable instead of leaking.
struct Eyes {
    runtime: std::sync::Weak<DesktopRuntime>,
}

impl ratatui_shell::desktop::EyesProvider for Eyes {
    fn observe(
        &self,
        grant: &ratatui_shell::desktop::Grant,
    ) -> Result<serde_json::Value, String> {
        let runtime = self.runtime.upgrade().ok_or(
            "desktop.observe: daemon desktop runtime gone",
        )?;
        #[cfg(feature = "desktop")]
        {
            runtime.observe_grant(grant)
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = grant;
            Err(NO_FEATURE_REASON.into())
        }
    }

    fn present_annotations(
        &self,
        annotations: &[ratatui_shell::desktop::Annotation],
    ) -> Result<(), String> {
        let runtime = self
            .runtime
            .upgrade()
            .ok_or("daemon desktop runtime gone")?;
        runtime.present_annotations(annotations)
    }

    fn hud_label(&self, text: &str) -> Result<(), String> {
        let runtime = self
            .runtime
            .upgrade()
            .ok_or("daemon desktop runtime gone")?;
        if text.is_empty() {
            runtime.send_hud(HudCommand::Phase(
                runtime.inner.lock().unwrap().machine.phase,
            ));
        } else {
            runtime.notice(format!("rtui · {text}"));
        }
        Ok(())
    }
}

fn host_result(
    op: &str,
    arg: Option<&str>,
) -> Result<serde_json::Value, String> {
    let envelope: serde_json::Value = serde_json::from_str(
        &ratatui_shell::desktop::host_call(op, arg),
    )
    .map_err(|e| format!("{op}: envelope undecodable: {e}"))?;
    if envelope["ok"].as_bool() == Some(true) {
        Ok(envelope["result"].clone())
    } else {
        Err(envelope["error"]
            .as_str()
            .unwrap_or("desktop unavailable")
            .to_string())
    }
}

/// Crop RGBA pixels and nearest-downscale so the long
/// edge is at most `max_edge` (bounded crop, refs
/// #855). Pure, so the bound is testable without a
/// display.
fn crop_rgba_bounded(
    raw: &[u8],
    frame_w: u32,
    frame_h: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    max_edge: u32,
) -> (Vec<u8>, u32, u32) {
    let w = w.min(frame_w.saturating_sub(x));
    let h = h.min(frame_h.saturating_sub(y));
    if w == 0 || h == 0 {
        return (Vec::new(), 0, 0);
    }
    let scale = (f64::from(max_edge) / f64::from(w.max(h))).min(1.0);
    let out_w = ((f64::from(w) * scale).round() as u32).max(1);
    let out_h = ((f64::from(h) * scale).round() as u32).max(1);
    let mut out = Vec::with_capacity((out_w * out_h * 4) as usize);
    for oy in 0..out_h {
        let sy = y + (u64::from(oy) * u64::from(h)
            / u64::from(out_h)) as u32;
        for ox in 0..out_w {
            let sx = x + (u64::from(ox) * u64::from(w)
                / u64::from(out_w)) as u32;
            let at = ((u64::from(sy) * u64::from(frame_w)
                + u64::from(sx))
                * 4) as usize;
            out.extend_from_slice(&raw[at..at + 4]);
        }
    }
    (out, out_w, out_h)
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(TABLE[(b[0] >> 2) as usize] as char);
        out.push(TABLE[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Minimal 32bpp BMP encode (no new deps in the thin
/// graph; the crop is bounded before this runs).
fn bmp_encode(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let pixels = (w * h * 4) as usize;
    let mut out = Vec::with_capacity(54 + pixels);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + pixels) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    // Negative height: top-down rows, matching RGBA order.
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for px in rgba.chunks_exact(4) {
        out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    out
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
    // Capture backend drops with the overlay (refs
    // #855): off = zero capture work, display
    // connection closed, not a hidden capturer.
    #[cfg(feature = "desktop")]
    drop(handle.backend.take());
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
    drop(handle.backend.take());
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
fn platform_eyes_factory(
) -> Result<Arc<dyn deskdive::desktop::DesktopBackend>, String> {
    deskdive::desktop::platform_desktop()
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
fn hud_thread(
    overlay: Arc<dyn deskdive::overlay::Overlay>,
    rx: std::sync::mpsc::Receiver<HudCommand>,
    initial_phase: DesktopPhase,
) {
    use deskdive::desktop::{NormPoint, Rect};
    use deskdive::overlay::{
        HudContext, OverlayShape, PillState, Scene,
    };
    // Normalized annotation canvas. Annotate coordinates
    // are normalized 0..=1 over the capture, so the
    // canvas size only scales box pixels; real-display
    // placement is UNVERIFIED until an owner desktop run.
    const CANVAS: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    fn now_unix() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
    let mut revision: u64 = 0;
    let mut phase = initial_phase;
    let mut editing = false;
    let mut notice: Option<(String, std::time::Instant)> = None;
    let mut annotations: Vec<AnnDraw> = Vec::new();
    let mut grant_label: Option<(String, u64)> = None;
    let mut shown: Option<String> = None;

    let pill_for = |phase: DesktopPhase| match phase {
        DesktopPhase::Command => PillState::Ready,
        DesktopPhase::Type => PillState::Listening,
        DesktopPhase::Handover => PillState::Running,
        DesktopPhase::Blocked => PillState::Paused,
        DesktopPhase::Stopped => PillState::Terminated,
    };

    // One present path for phase/notice/grant/annotation
    // state: label priority notice > editing > live
    // grant > phase; annotation shapes (arrow + companion
    // ring + label, box when given) ride every scene
    // until TTL/clear, and the companion cue follows the
    // newest target (refs #855 slice 2).
    let mut present = |overlay: &Arc<dyn deskdive::overlay::Overlay>,
                       revision: &mut u64,
                       shown: &mut Option<String>,
                       phase: DesktopPhase,
                       editing: bool,
                       notice: &Option<(String, std::time::Instant)>,
                       grant_label: &Option<(String, u64)>,
                       annotations: &[AnnDraw]| {
        let (pill, label) = if editing {
            (PillState::Editing, "rtui · ask".to_string())
        } else if let Some((text, _)) = notice {
            (pill_for(phase), text.clone())
        } else if let Some((text, _)) = grant_label {
            (pill_for(phase), text.clone())
        } else {
            (pill_for(phase), phase.hud_text())
        };
        let key = format!(
            "{pill:?}|{label}|{}",
            annotations
                .iter()
                .map(|a| format!("{}:{}", a.id, a.expires_at))
                .collect::<Vec<_>>()
                .join(",")
        );
        if shown.as_deref() == Some(key.as_str()) {
            return;
        }
        *shown = Some(key);
        *revision += 1;
        let mut shapes = vec![OverlayShape::Label {
            at: NormPoint { x: 0.5, y: 0.06 },
            text: label,
        }];
        for ann in annotations {
            shapes.push(OverlayShape::Arrow {
                from: NormPoint {
                    x: (ann.x - 0.08).clamp(0.0, 1.0),
                    y: (ann.y - 0.08).clamp(0.0, 1.0),
                },
                to: NormPoint { x: ann.x, y: ann.y },
            });
            // Companion ring at the target.
            shapes.push(OverlayShape::Circle {
                center: NormPoint { x: ann.x, y: ann.y },
                radius_px: 18.0,
            });
            if let Some((bx, by, bw, bh)) = ann.box_ {
                shapes.push(OverlayShape::Box {
                    bounds: Rect {
                        x: (bx * f64::from(CANVAS.width)) as i32,
                        y: (by * f64::from(CANVAS.height)) as i32,
                        width: (bw * f64::from(CANVAS.width))
                            .max(1.0) as u32,
                        height: (bh * f64::from(CANVAS.height))
                            .max(1.0) as u32,
                    },
                });
            }
            shapes.push(OverlayShape::Label {
                at: NormPoint {
                    x: ann.x,
                    y: (ann.y + 0.04).clamp(0.0, 1.0),
                },
                text: ann.label.clone(),
            });
        }
        let scene = Scene {
            revision: *revision,
            bounds: CANVAS,
            shapes,
            pill,
        };
        let context = HudContext {
            pointing_cue: annotations.last().map(|ann| NormPoint {
                x: ann.x,
                y: ann.y,
            }),
            ..HudContext::default()
        };
        if let Err(e) = futures::executor::block_on(
            overlay.present_hud(scene, context),
        ) {
            eprintln!("desktop HUD: present failed: {e}");
        }
    };

    present(
        &overlay,
        &mut revision,
        &mut shown,
        phase,
        editing,
        &notice,
        &grant_label,
        &annotations,
    );
    loop {
        // Wake for the nearest expiry: notice (5s),
        // annotation TTL, or grant expiry.
        let now = now_unix();
        let mut timeout: Option<std::time::Duration> = notice
            .as_ref()
            .map(|(_, at)| {
                std::time::Duration::from_secs(5)
                    .saturating_sub(at.elapsed())
            });
        let mut consider = |at: u64| {
            let wait = std::time::Duration::from_secs(
                at.saturating_sub(now).max(1),
            );
            timeout = Some(match timeout {
                Some(current) => current.min(wait),
                None => wait,
            });
        };
        for ann in &annotations {
            consider(ann.expires_at);
        }
        if let Some((_, expires)) = &grant_label {
            consider(*expires);
        }
        let command = match timeout {
            Some(timeout) => rx.recv_timeout(timeout),
            None => rx
                .recv()
                .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected),
        };
        match command {
            Ok(HudCommand::Shutdown) => break,
            Ok(HudCommand::Phase(next)) => {
                // A phase present means the editor is
                // closed (the runtime suppresses phase
                // ticks while editing, refs #849).
                phase = next;
                editing = false;
                notice = None;
            }
            Ok(HudCommand::Editing) => {
                editing = true;
                notice = None;
            }
            Ok(HudCommand::Notice(text)) => {
                editing = false;
                let label: String = text.chars().take(120).collect();
                notice =
                    Some((label, std::time::Instant::now()));
            }
            Ok(HudCommand::Annotations(next)) => {
                annotations = next;
            }
            Ok(HudCommand::GrantLabel(next)) => {
                grant_label = next;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Expiry wake: prune below, re-present.
                if notice.as_ref().is_some_and(|(_, at)| {
                    at.elapsed() >= std::time::Duration::from_secs(5)
                }) {
                    notice = None;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break
            }
        }
        let now = now_unix();
        annotations.retain(|a| now < a.expires_at);
        if grant_label
            .as_ref()
            .is_some_and(|(_, expires)| now >= *expires)
        {
            grant_label = None;
        }
        {
            present(
                &overlay,
                &mut revision,
                &mut shown,
                phase,
                editing,
                &notice,
                &grant_label,
                &annotations,
            );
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

    #[cfg(feature = "desktop")]
    #[test]
    fn fake_overlay_stop_releases_and_switch_restores_849() {
        use deskdive::overlay::{FakeOverlay, OverlayEvent, PillState};
        let fake = FakeOverlay::new();
        let factory_fake = fake.clone();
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
                Ok(Arc::new(factory_fake.clone())
                    as Arc<dyn deskdive::overlay::Overlay>)
            }),
            Arc::new(|| {
                Ok(Arc::new(deskdive::desktop::FakeDesktop::new())
                    as Arc<dyn deskdive::desktop::DesktopBackend>)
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
                if fake.scene().is_some_and(|s| s.pill == pill) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("scene pill never became {pill:?}: {:?}", fake.scene());
        };
        wait_scene(PillState::Ready);

        // Pencil -> Editing scene; Enter -> ask handler.
        fake.emit(OverlayEvent::BeginEdit);
        wait_scene(PillState::Editing);
        fake.emit(OverlayEvent::SubmitCommand("hello master".into()));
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

        // Stop click -> real release: state off, HUD +
        // pump threads gone, remembered off written.
        fake.emit(OverlayEvent::StopClicked);
        for _ in 0..100 {
            if !runtime.state().on {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!runtime.state().on, "{:?}", runtime.state());
        assert_eq!(runtime.hud_threads_owned(), 0);
        assert!(remembered.exists(), "switch-off remembered");

        // Way back on from a face; remembered cleared.
        let state = runtime.switch(true, "test").unwrap();
        assert!(state.on);
        assert!(!remembered.exists());
        assert_eq!(runtime.hud_threads_owned(), 2);

        // Daemon shutdown releases without remembering.
        runtime.shutdown();
        assert!(!runtime.state().on);
        assert_eq!(runtime.hud_threads_owned(), 0);
        assert!(!remembered.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn crop_bounded_bmp_base64_855() {
        // 4x2 RGBA frame, crop right half, bound 1px edge.
        let raw: Vec<u8> = (0..8)
            .flat_map(|i| [i as u8, 0, 0, 255])
            .collect();
        let (rgba, w, h) = crop_rgba_bounded(&raw, 4, 2, 2, 0, 2, 2, 640);
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgba.len(), 16);
        let (rgba, w, h) = crop_rgba_bounded(&raw, 4, 2, 0, 0, 4, 2, 2);
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba.len(), 8);
        assert_eq!(base64_encode(b"hi!"), "aGkh");
        assert_eq!(base64_encode(b"hi"), "aGk=");
        let bmp = bmp_encode(&[255, 0, 0, 255], 1, 1);
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(bmp.len(), 58);
        assert_ne!(fnv1a_hex(b"a"), fnv1a_hex(b"b"));
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn fake_eyes_grant_observe_annotate_mark_stop_855() {
        use deskdive::desktop::{
            FakeDesktop, FocusCandidate, Rect, WindowInfo,
        };
        use deskdive::overlay::{FakeOverlay, OverlayEvent, OverlayShape};
        let fake = FakeOverlay::new();
        let factory_fake = fake.clone();
        let eyes = FakeDesktop::new();
        eyes.set_windows(Some(vec![FocusCandidate {
            id: "win-1".into(),
            title: "Editor".into(),
            app: Some("editor".into()),
            class: None,
        }]));
        eyes.set_active_window(Some(WindowInfo {
            id: "win-1".into(),
            title: "Editor".into(),
            app: Some("editor".into()),
            editable: None,
            bounds: Some(Rect {
                x: 100,
                y: 50,
                width: 400,
                height: 300,
            }),
        }));
        let runtime = DesktopRuntime::start_with_factory(
            DesktopMode::Auto,
            None,
            Arc::new(move || {
                Ok(Arc::new(factory_fake.clone())
                    as Arc<dyn deskdive::overlay::Overlay>)
            }),
            Arc::new(move || {
                Ok(Arc::new(eyes.clone())
                    as Arc<dyn deskdive::desktop::DesktopBackend>)
            }),
        )
        .unwrap();
        assert!(runtime.state().on, "{:?}", runtime.state());
        runtime.install_eyes();
        runtime.set_listener(Arc::new(|state| {
            ratatui_shell::desktop::set_available(
                state.on,
                &state.reason,
            );
        }));

        let wait_label = |needle: &str| {
            for _ in 0..100 {
                let scene = fake.scene();
                if scene.as_ref().is_some_and(|s| {
                    s.shapes.iter().any(|shape| {
                        matches!(shape, OverlayShape::Label { text, .. }
                            if text.contains(needle))
                    })
                }) {
                    return;
                }
                std::thread::sleep(
                    std::time::Duration::from_millis(10),
                );
            }
            panic!("label {needle:?} never shown: {:?}", fake.scene());
        };

        // No grant: named refusal. Unknown window: named.
        let err = runtime.observe().unwrap_err();
        assert!(err.contains("no grant"), "{err}");
        let err = runtime.grant_window("win-404", 60).unwrap_err();
        assert!(err.contains("unknown window"), "{err}");

        // Human grant: HUD-visible while live.
        let granted = runtime.grant_window("win-1", 60).unwrap();
        assert_eq!(granted["windowId"], "win-1");
        wait_label("watching Editor");

        // Semantic first + bounded changed crop of exactly
        // the granted window.
        let observed = runtime.observe().unwrap();
        assert_eq!(observed["windows"][0]["windowId"], "win-1");
        assert_eq!(observed["windows"][0]["granted"], true);
        assert_eq!(observed["crop"]["changed"], true, "{observed}");
        assert_eq!(observed["crop"]["width"], 400);
        assert_eq!(observed["crop"]["height"], 300);
        assert!(observed["crop"]["dataUrl"]
            .as_str()
            .unwrap()
            .starts_with("data:image/bmp;base64,"));
        // Unchanged: pixels not resent.
        let observed = runtime.observe().unwrap();
        assert_eq!(observed["crop"]["changed"], false);
        assert!(observed["crop"].get("dataUrl").is_none());

        // Annotate draws arrow + companion ring + label.
        let ann = runtime
            .annotate(&serde_json::json!({
                "label": "here", "x": 0.25, "y": 0.5,
                "ttlSecs": 30,
                "box": {"x": 0.2, "y": 0.4, "w": 0.1, "h": 0.2},
            }))
            .unwrap();
        let ann_id = ann["annotationId"].as_str().unwrap().to_string();
        wait_label("here");
        let scene = fake.scene().unwrap();
        assert!(scene
            .shapes
            .iter()
            .any(|s| matches!(s, OverlayShape::Arrow { .. })));
        assert!(scene
            .shapes
            .iter()
            .any(|s| matches!(s, OverlayShape::Circle { .. })));
        assert!(scene
            .shapes
            .iter()
            .any(|s| matches!(s, OverlayShape::Box { .. })));

        // Human mark-back: named event for the mod.
        let event = runtime.mark(&ann_id, 0.25, 0.5, "this").unwrap();
        assert_eq!(event["type"], "desktop.mark");
        let envelope: serde_json::Value = serde_json::from_str(
            &ratatui_shell::desktop::host_call(
                "desktop.events",
                None,
            ),
        )
        .unwrap();
        assert_eq!(
            envelope["result"]["events"][0]["note"],
            "this"
        );

        // Clear-by-id: canvas back to the label only.
        runtime.clear_annotate(&ann_id).unwrap();
        for _ in 0..100 {
            if fake.scene().is_some_and(|s| s.shapes.len() == 1) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(fake.scene().unwrap().shapes.len(), 1);

        // Stop revokes the grant first and releases the
        // capture backend: observe names switch-off.
        fake.emit(OverlayEvent::StopClicked);
        for _ in 0..100 {
            if !runtime.state().on {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!runtime.state().on);
        assert!(ratatui_shell::desktop::state_value()["grant"]
            .is_null());
        assert!(runtime.backend().is_err());
        let err = runtime.observe().unwrap_err();
        assert!(
            err.contains("switched off") || err.contains("no grant"),
            "{err}"
        );
        runtime.shutdown();
    }
}
