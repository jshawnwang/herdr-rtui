//! Pure core for the standalone desktop applet (refs #809).
//!
//! Principle: Honesty. Class: just-us. Boundary: no GUI types
//! and no I/O, so an Iced shell today and a libcosmic shell
//! later can both paint the same view model. Stock upstream:
//! no equivalent in in-repo upstream docs (GUI UNVERIFIED).
//!
//! The helper owns the session and the gate; the applet is a
//! face. This crate decides phase, colour, buttons and which
//! helper operation a press means. It never invents a plan:
//! Approve carries the exact plan id + hash from helper state.

/// Helper state schema major version this core understands.
pub const SCHEMA_MAJOR: u32 = 1;
/// Live phases older than this (seconds) are stale.
pub const STALE_AFTER_SECS: i64 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Watching,
    Acting,
    Blocked,
    Handover,
    Error,
    Unavailable,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Watching => "watching",
            Phase::Acting => "acting",
            Phase::Blocked => "blocked",
            Phase::Handover => "handover",
            Phase::Error => "error",
            Phase::Unavailable => "unavailable",
        }
    }

    pub fn from_label(s: &str) -> Option<Phase> {
        Some(match s {
            "idle" => Phase::Idle,
            "watching" => Phase::Watching,
            "acting" => Phase::Acting,
            "blocked" => Phase::Blocked,
            "handover" => Phase::Handover,
            "error" => Phase::Error,
            "unavailable" => Phase::Unavailable,
            _ => return None,
        })
    }

    /// Colour-wins priority: a worse state always beats a
    /// calmer one (error > blocked > handover > acting >
    /// watching > idle). Unavailable sits with blocked: it
    /// needs a human action, but it is not an error.
    pub fn priority(self) -> u8 {
        match self {
            Phase::Error => 6,
            Phase::Blocked => 5,
            Phase::Unavailable => 5,
            Phase::Handover => 4,
            Phase::Acting => 3,
            Phase::Watching => 2,
            Phase::Idle => 1,
        }
    }

    fn is_live(self) -> bool {
        matches!(
            self,
            Phase::Watching | Phase::Acting | Phase::Blocked | Phase::Handover
        )
    }
}

/// Status colour, named so shells map it to their own type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    Dim,
    Green,
    Amber,
    Red,
}

impl Colour {
    pub fn hex(self) -> &'static str {
        match self {
            Colour::Dim => "#6b7280",
            Colour::Green => "#39ff14",
            Colour::Amber => "#ffb000",
            Colour::Red => "#ff4444",
        }
    }
}

pub fn colour_for(phase: Phase) -> Colour {
    match phase {
        Phase::Idle => Colour::Dim,
        Phase::Watching | Phase::Acting => Colour::Green,
        Phase::Blocked | Phase::Handover | Phase::Unavailable => Colour::Amber,
        Phase::Error => Colour::Red,
    }
}

pub fn dot_for(phase: Phase) -> &'static str {
    match phase {
        Phase::Idle => "○",
        Phase::Watching | Phase::Acting => "●",
        Phase::Blocked | Phase::Unavailable => "!",
        Phase::Handover => "⇅",
        Phase::Error => "×",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRef {
    pub id: String,
    pub hash: String,
    pub expires_at: Option<i64>,
}

/// One helper state snapshot (from state.json / socket),
/// already parsed by the shell. `schema` is the major version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelperState {
    pub schema: u32,
    pub phase: Phase,
    pub workspace: Option<String>,
    pub target: Option<String>,
    pub detail: Option<String>,
    pub plan: Option<PlanRef>,
    pub error: Option<String>,
    pub next: Option<String>,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub phase: Phase,
    pub workspace: Option<String>,
    pub target: Option<String>,
    pub detail: Option<String>,
    pub plan: Option<PlanRef>,
    pub error: Option<String>,
    pub next: Option<String>,
    pub busy: bool,
    pub show_details: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            phase: Phase::Unavailable,
            workspace: None,
            target: None,
            detail: Some("not checked yet".to_string()),
            plan: None,
            error: None,
            next: Some("run Doctor, or start the helper from rtui".to_string()),
            busy: false,
            show_details: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Fresh helper snapshot; `now` is unix seconds (the core
    /// has no clock of its own, so staleness stays testable).
    HelperState { state: HelperState, now: i64 },
    /// Helper state could not be read at all (named reason).
    HelperMissing { reason: String, next: String },
    Observe,
    Point,
    Stop,
    Resume,
    Approve,
    Decline,
    Doctor,
    ToggleDetails,
    HelperDone(Result<String, String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelperOp {
    Observe,
    Point,
    Stop,
    Resume,
    Approve { plan: PlanRef },
    Decline,
    Doctor,
}

impl HelperOp {
    pub fn name(&self) -> &'static str {
        match self {
            HelperOp::Observe => "observe",
            HelperOp::Point => "point",
            HelperOp::Stop => "stop",
            HelperOp::Resume => "resume",
            HelperOp::Approve { .. } => "approve",
            HelperOp::Decline => "decline",
            HelperOp::Doctor => "doctor",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Helper(HelperOp),
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Observe,
    Point,
    Stop,
    Resume,
    Approve,
    Decline,
    Doctor,
    Details,
}

impl Button {
    pub fn label(self) -> &'static str {
        match self {
            Button::Observe => "Observe",
            Button::Point => "Point",
            Button::Stop => "Stop",
            Button::Resume => "Resume",
            Button::Approve => "Approve",
            Button::Decline => "Decline",
            Button::Doctor => "Doctor",
            Button::Details => "Details",
        }
    }
}

/// Buttons come only from phase. Busy disables command
/// buttons; Stop stays enabled while busy (except Idle,
/// where there is nothing to stop) so a stuck helper op can
/// always be interrupted by the human.
pub fn buttons_for(phase: Phase, busy: bool) -> Vec<(Button, bool)> {
    let buttons: &[Button] = match phase {
        Phase::Idle => &[Button::Observe, Button::Details],
        Phase::Watching | Phase::Acting => &[Button::Point, Button::Stop],
        Phase::Blocked => &[Button::Approve, Button::Decline, Button::Stop],
        Phase::Handover => &[Button::Resume, Button::Stop],
        Phase::Error => &[Button::Doctor, Button::Details],
        Phase::Unavailable => &[Button::Doctor],
    };
    buttons
        .iter()
        .map(|b| {
            let enabled = !busy || *b == Button::Stop || *b == Button::Details;
            (*b, enabled)
        })
        .collect()
}

fn command(state: &mut State, op: HelperOp) -> Effect {
    if state.busy && op != HelperOp::Stop {
        return Effect::None;
    }
    state.busy = true;
    Effect::Helper(op)
}

pub fn update(state: &mut State, event: Event) -> Effect {
    match event {
        Event::HelperState { state: hs, now } => {
            if hs.schema != SCHEMA_MAJOR {
                state.phase = Phase::Unavailable;
                state.error = Some(format!(
                    "helper state schema {} not understood (applet speaks {})",
                    hs.schema, SCHEMA_MAJOR
                ));
                state.next = Some("upgrade the applet or the helper so they match".into());
                state.plan = None;
                return Effect::None;
            }
            let stale = hs.phase.is_live()
                && hs
                    .updated_at
                    .map(|t| now - t > STALE_AFTER_SECS)
                    .unwrap_or(false);
            if stale {
                state.phase = Phase::Unavailable;
                state.error = Some(format!(
                    "helper state is stale ({}s old, phase was {})",
                    now - hs.updated_at.unwrap_or(now),
                    hs.phase.label()
                ));
                state.next = Some("check the helper is running, then Doctor".into());
                state.plan = None;
                state.workspace = hs.workspace;
                state.target = hs.target;
                return Effect::None;
            }
            state.phase = hs.phase;
            state.workspace = hs.workspace;
            state.target = hs.target;
            state.detail = hs.detail;
            // A plan only exists while Blocked; never carry a
            // stale plan into another phase where Approve
            // could replay it.
            state.plan = if hs.phase == Phase::Blocked { hs.plan } else { None };
            state.error = hs.error;
            state.next = hs.next;
            Effect::None
        }
        Event::HelperMissing { reason, next } => {
            // Colour wins: a live error already on screen is
            // worse than "missing", so do not downgrade it.
            if state.phase.priority() < Phase::Unavailable.priority()
                || state.phase == Phase::Unavailable
            {
                state.phase = Phase::Unavailable;
                state.error = Some(reason);
                state.next = Some(next);
                state.plan = None;
            }
            Effect::None
        }
        Event::Observe => command(state, HelperOp::Observe),
        Event::Point => command(state, HelperOp::Point),
        Event::Stop => {
            if state.phase == Phase::Idle {
                Effect::None
            } else {
                command(state, HelperOp::Stop)
            }
        }
        Event::Resume => command(state, HelperOp::Resume),
        Event::Approve => match &state.plan {
            // Approve carries the exact plan from state; with
            // no plan there is nothing to approve, ever.
            Some(plan) if state.phase == Phase::Blocked => {
                let plan = plan.clone();
                command(state, HelperOp::Approve { plan })
            }
            _ => Effect::None,
        },
        Event::Decline => command(state, HelperOp::Decline),
        Event::Doctor => command(state, HelperOp::Doctor),
        Event::ToggleDetails => {
            state.show_details = !state.show_details;
            Effect::None
        }
        Event::HelperDone(result) => {
            state.busy = false;
            match result {
                Ok(summary) => {
                    state.detail = Some(summary);
                }
                Err(reason) => {
                    state.phase = Phase::Error;
                    state.error = Some(reason);
                    state.next = Some("run Doctor for named checks".into());
                }
            }
            Effect::None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewModel {
    pub dot: &'static str,
    pub colour: Colour,
    pub title: String,
    pub detail: String,
    pub buttons: Vec<(Button, bool)>,
    pub show_details: bool,
    pub busy: bool,
}

pub fn view(state: &State) -> ViewModel {
    let mut title = format!("Desktop · {}", state.phase.label());
    if let Some(ws) = &state.workspace {
        if !ws.is_empty() {
            title.push_str(" · ");
            title.push_str(ws);
        }
    }
    let detail = if let Some(err) = &state.error {
        match &state.next {
            Some(next) => format!("{err} — next: {next}"),
            None => err.clone(),
        }
    } else if let Some(target) = &state.target {
        match &state.detail {
            Some(d) if !d.is_empty() => format!("target: {target} · {d}"),
            _ => format!("target: {target}"),
        }
    } else {
        state.detail.clone().unwrap_or_default()
    };
    ViewModel {
        dot: dot_for(state.phase),
        colour: colour_for(state.phase),
        title,
        detail,
        buttons: buttons_for(state.phase, state.busy),
        show_details: state.show_details,
        busy: state.busy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hs(phase: Phase) -> HelperState {
        HelperState {
            schema: SCHEMA_MAJOR,
            phase,
            workspace: Some("ws4".into()),
            target: Some("waveform".into()),
            detail: None,
            plan: None,
            error: None,
            next: None,
            updated_at: Some(1_000),
        }
    }

    fn state_in(phase: Phase) -> State {
        let mut s = State::default();
        update(&mut s, Event::HelperState { state: hs(phase), now: 1_000 });
        s
    }

    #[test]
    fn every_phase_has_its_buttons() {
        let labels = |p: Phase| {
            buttons_for(p, false)
                .iter()
                .map(|(b, _)| b.label())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(Phase::Idle), ["Observe", "Details"]);
        assert_eq!(labels(Phase::Watching), ["Point", "Stop"]);
        assert_eq!(labels(Phase::Acting), ["Point", "Stop"]);
        assert_eq!(labels(Phase::Blocked), ["Approve", "Decline", "Stop"]);
        assert_eq!(labels(Phase::Handover), ["Resume", "Stop"]);
        assert_eq!(labels(Phase::Error), ["Doctor", "Details"]);
        assert_eq!(labels(Phase::Unavailable), ["Doctor"]);
    }

    #[test]
    fn colour_priority_wins() {
        assert!(Phase::Error.priority() > Phase::Blocked.priority());
        assert!(Phase::Blocked.priority() > Phase::Handover.priority());
        assert!(Phase::Handover.priority() > Phase::Acting.priority());
        assert!(Phase::Acting.priority() > Phase::Watching.priority());
        assert!(Phase::Watching.priority() > Phase::Idle.priority());
        assert_eq!(colour_for(Phase::Error), Colour::Red);
        assert_eq!(colour_for(Phase::Blocked), Colour::Amber);
        assert_eq!(colour_for(Phase::Idle), Colour::Dim);
    }

    #[test]
    fn stale_live_state_becomes_unavailable_named() {
        let mut s = State::default();
        update(
            &mut s,
            Event::HelperState {
                state: hs(Phase::Watching),
                now: 1_000 + STALE_AFTER_SECS + 1,
            },
        );
        assert_eq!(s.phase, Phase::Unavailable);
        assert!(s.error.as_deref().unwrap().contains("stale"));
        assert!(s.next.is_some());
    }

    #[test]
    fn stale_idle_state_is_not_unavailable() {
        let s = {
            let mut s = State::default();
            update(
                &mut s,
                Event::HelperState { state: hs(Phase::Idle), now: 999_999 },
            );
            s
        };
        assert_eq!(s.phase, Phase::Idle);
    }

    #[test]
    fn unknown_schema_is_unavailable_with_upgrade_next() {
        let mut h = hs(Phase::Watching);
        h.schema = SCHEMA_MAJOR + 1;
        let mut s = State::default();
        update(&mut s, Event::HelperState { state: h, now: 1_000 });
        assert_eq!(s.phase, Phase::Unavailable);
        assert!(s.next.as_deref().unwrap().contains("upgrade"));
    }

    #[test]
    fn approve_carries_exact_plan_id_and_hash() {
        let mut h = hs(Phase::Blocked);
        h.plan = Some(PlanRef {
            id: "plan-7".into(),
            hash: "abc123".into(),
            expires_at: Some(2_000),
        });
        let mut s = State::default();
        update(&mut s, Event::HelperState { state: h, now: 1_000 });
        match update(&mut s, Event::Approve) {
            Effect::Helper(HelperOp::Approve { plan }) => {
                assert_eq!(plan.id, "plan-7");
                assert_eq!(plan.hash, "abc123");
            }
            other => panic!("expected approve effect, got {other:?}"),
        }
    }

    #[test]
    fn approve_without_plan_does_nothing() {
        let mut s = state_in(Phase::Blocked);
        assert_eq!(update(&mut s, Event::Approve), Effect::None);
        assert!(!s.busy);
    }

    #[test]
    fn plan_is_dropped_when_phase_leaves_blocked() {
        let mut h = hs(Phase::Blocked);
        h.plan = Some(PlanRef { id: "p".into(), hash: "h".into(), expires_at: None });
        let mut s = State::default();
        update(&mut s, Event::HelperState { state: h, now: 1_000 });
        update(
            &mut s,
            Event::HelperState { state: hs(Phase::Watching), now: 1_001 },
        );
        assert!(s.plan.is_none());
        assert_eq!(update(&mut s, Event::Approve), Effect::None);
    }

    #[test]
    fn busy_disables_commands_but_stop_stays_enabled() {
        let buttons = buttons_for(Phase::Blocked, true);
        let enabled = |b: Button| buttons.iter().find(|(x, _)| *x == b).unwrap().1;
        assert!(!enabled(Button::Approve));
        assert!(!enabled(Button::Decline));
        assert!(enabled(Button::Stop));
        // And update() agrees: a second command while busy is
        // dropped, Stop still goes through.
        let mut s = state_in(Phase::Watching);
        assert_eq!(
            update(&mut s, Event::Point),
            Effect::Helper(HelperOp::Point)
        );
        assert_eq!(update(&mut s, Event::Observe), Effect::None);
        assert_eq!(
            update(&mut s, Event::Stop),
            Effect::Helper(HelperOp::Stop)
        );
    }

    #[test]
    fn stop_in_idle_does_nothing() {
        let mut s = state_in(Phase::Idle);
        assert_eq!(update(&mut s, Event::Stop), Effect::None);
    }

    #[test]
    fn helper_missing_does_not_downgrade_error() {
        let mut s = state_in(Phase::Error);
        s.error = Some("boom".into());
        update(
            &mut s,
            Event::HelperMissing { reason: "gone".into(), next: "doctor".into() },
        );
        assert_eq!(s.phase, Phase::Error);
        assert_eq!(s.error.as_deref(), Some("boom"));
    }

    #[test]
    fn helper_done_error_is_named_error_phase() {
        let mut s = state_in(Phase::Watching);
        update(&mut s, Event::Stop);
        update(&mut s, Event::HelperDone(Err("helper op unavailable: stop".into())));
        assert_eq!(s.phase, Phase::Error);
        assert!(!s.busy);
        assert!(view(&s).detail.contains("helper op unavailable"));
    }

    #[test]
    fn view_title_and_detail() {
        let s = state_in(Phase::Watching);
        let vm = view(&s);
        assert_eq!(vm.title, "Desktop · watching · ws4");
        assert_eq!(vm.detail, "target: waveform");
        assert_eq!(vm.dot, "●");
        assert_eq!(vm.colour, Colour::Green);
    }
}
