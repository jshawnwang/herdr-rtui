//! Desktop HUD face for the headless daemon (refs #811
//! slice 2): behind the `desktop` Cargo feature, the daemon
//! imports the vendored DeskDive crate
//! (`crates/vendor/deskdive`) and shows the rtui phase on
//! DeskDive's HUD pill + a phase label. Without the feature
//! (the musl thin build) this module is only the pure phase
//! mapping and a named unavailable error — no desktop code
//! or deps enter the thin graph.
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
//! Boundary: daemon-side HUD only; observe/phase display, no desktop actuation, no capture.
//! Stock upstream: no equivalent in in-repo upstream docs (GUI UNVERIFIED); ours, refs #811.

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

/// Handle to the HUD thread. Cheap to clone; phase updates
/// are fire-and-forget and deduplicated in the thread, so
/// the daemon refresh loop can call `set_phase` every tick.
#[derive(Clone)]
pub struct DesktopHud {
    #[cfg(feature = "desktop")]
    tx: std::sync::mpsc::Sender<DesktopPhase>,
    #[cfg(not(feature = "desktop"))]
    _private: (),
}

impl DesktopHud {
    pub fn set_phase(&self, phase: DesktopPhase) {
        #[cfg(feature = "desktop")]
        {
            let _ = self.tx.send(phase);
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = phase;
        }
    }
}

/// Start the HUD. Explicit `--desktop` on a build without
/// the feature is a named error, never a silent no-op.
/// With the feature but no usable display, the caller logs
/// the named error and keeps serving: the daemon brain
/// must not die because a face is unavailable.
#[cfg(not(feature = "desktop"))]
pub fn start() -> Result<DesktopHud, String> {
    Err("desktop HUD unavailable: this build has no \
         `desktop` feature (thin musl build); use the \
         glibc daemon build with --features desktop"
        .into())
}

#[cfg(feature = "desktop")]
pub fn start() -> Result<DesktopHud, String> {
    use deskdive::overlay::{platform_overlay, Overlay};
    let overlay = platform_overlay()
        .map_err(|e| format!("desktop HUD unavailable: {e}"))?;
    if !overlay.is_visible_surface() {
        return Err(
            "desktop HUD unavailable: no visible overlay \
             surface on this session (Wayland portal / \
             display not reachable)"
                .into(),
        );
    }
    let (tx, rx) = std::sync::mpsc::channel::<DesktopPhase>();
    std::thread::spawn(move || hud_thread(overlay, rx));
    Ok(DesktopHud { tx })
}

#[cfg(feature = "desktop")]
fn hud_thread(
    overlay: std::sync::Arc<dyn deskdive::overlay::Overlay>,
    rx: std::sync::mpsc::Receiver<DesktopPhase>,
) {
    use deskdive::desktop::{NormPoint, Rect};
    use deskdive::overlay::{
        HudContext, OverlayShape, PillState, Scene,
    };
    let mut revision: u64 = 0;
    let mut shown: Option<DesktopPhase> = None;
    while let Ok(phase) = rx.recv() {
        // Drain to the latest phase; only redraw on change.
        let mut phase = phase;
        while let Ok(next) = rx.try_recv() {
            phase = next;
        }
        if shown == Some(phase) {
            continue;
        }
        shown = Some(phase);
        revision += 1;
        let pill = match phase {
            DesktopPhase::Command => PillState::Ready,
            DesktopPhase::Type => PillState::Listening,
            DesktopPhase::Handover => PillState::Running,
            DesktopPhase::Blocked => PillState::Paused,
            DesktopPhase::Stopped => PillState::Terminated,
        };
        let scene = Scene {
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
                text: phase.hud_text(),
            }],
            pill,
        };
        if let Err(e) = futures::executor::block_on(
            overlay.present_hud(scene, HudContext::default()),
        ) {
            eprintln!("desktop HUD: present failed: {e}");
        }
    }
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
    fn hud_text_names_rtui_phase() {
        assert_eq!(DesktopPhase::Command.hud_text(), "rtui · COMMAND");
        assert_eq!(DesktopPhase::Blocked.hud_text(), "rtui · BLOCKED");
    }
}
