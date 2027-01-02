//! `herdr.desktop.*` mod API core (refs #820, C1 eyes
//! refs #855): QuickJS mods run in the daemon core; faces
//! render declarative panels and carry no JS.
//! Observe/annotate/hud are free; `plan` is propose-only
//! and returns a plan id + SHA-256 hash of the canonical
//! steps; `act` executes only after a human approved that
//! exact id+hash through a face (daemon `desktop-approve`
//! verb).
//!
//! C1 eyes (refs #855): observe is real and grant-scoped.
//! A human face grants ONE window/workspace for a bounded
//! time (daemon `desktop-grant` verb; mods cannot grant
//! themselves), the HUD shows the live grant, Stop /
//! switch-off revokes it first, and `desktop.observe`
//! returns the daemon provider's real observation
//! (semantic window list first, bounded crop only when
//! changed) or a named refusal — no grant, expired,
//! switch off, no desktop feature, no display. Annotate
//! draws on the real overlay through the same provider
//! (arrow/box/label + companion ring, TTL, clear-by-id);
//! a human mark-back is queued as a named
//! `desktop.mark` event mods drain with
//! `desktop.events()`, never silent. Thin/Android builds
//! never mark the desktop available, so every call
//! returns the named unavailable error instead of faking
//! success. Observation never leaves the daemon except
//! through the mod/agent surfaces; no telemetry, no
//! upload.
//!
//! Principle: Honesty (primary), Terminal-first
//! (secondary).
//! Class: just-us.
//! Boundary: v1 act steps are annotate/hud/observe only;
//! other step kinds are named refusals, never guessed
//! keys. Act (click/type) is not this slice.
//! Stock upstream: no equivalent in in-repo upstream docs
//! (GUI UNVERIFIED); ours, refs #820/#855.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// One human-granted window/workspace the agent may
/// observe (refs #855). View desktop is a separate grant
/// from view tab and from act on desktop.
#[derive(Clone, Debug)]
pub struct Grant {
    pub id: String,
    pub window_id: String,
    pub title: String,
    pub app: Option<String>,
    pub granted_at: u64,
    pub expires_at: u64,
}

impl Grant {
    pub fn to_value(&self) -> Value {
        json!({
            "grantId": self.id,
            "windowId": self.window_id,
            "title": self.title,
            "app": self.app,
            "grantedAt": self.granted_at,
            "expiresAt": self.expires_at,
        })
    }
}

/// One live annotation drawn on the real overlay
/// (refs #855 slice 2). Coordinates are normalized
/// 0..=1 over the capture canvas.
#[derive(Clone, Debug)]
pub struct Annotation {
    pub id: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    /// Optional normalized box (x, y, w, h).
    pub box_: Option<(f64, f64, f64, f64)>,
    pub expires_at: u64,
}

impl Annotation {
    pub fn to_value(&self) -> Value {
        json!({
            "annotationId": self.id,
            "label": self.label,
            "x": self.x,
            "y": self.y,
            "box": self.box_.map(|(x, y, w, h)| json!({
                "x": x, "y": y, "w": w, "h": h,
            })),
            "expiresAt": self.expires_at,
        })
    }
}

/// The daemon-side eyes/hands provider (refs #855): the
/// glibc daemon installs the real DeskDive-backed
/// provider; tests install a fake. Without a provider,
/// observe/annotate are named refusals, never in-memory
/// fakes. The provider owns capture and overlay drawing;
/// this core owns grant/annotate/mark state and policy.
pub trait EyesProvider: Send + Sync {
    /// Real observation for a live grant: semantic
    /// window list first, bounded crop only when
    /// changed, never whole-desktop by default.
    fn observe(&self, grant: &Grant) -> Result<Value, String>;
    /// Draw the full live annotation set on the real
    /// overlay (companion follows the newest target).
    /// An empty set clears the canvas.
    fn present_annotations(
        &self,
        annotations: &[Annotation],
    ) -> Result<(), String>;
    /// Show a hud label on the real HUD face.
    fn hud_label(&self, text: &str) -> Result<(), String>;
}

#[derive(Default)]
struct Plan {
    hash: String,
    steps: Vec<Value>,
    approved: bool,
    acted: bool,
}

#[derive(Default)]
struct Core {
    available: bool,
    reason: String,
    hud: Option<String>,
    grant: Option<Grant>,
    annotations: Vec<Annotation>,
    marks: Vec<Value>,
    plans: BTreeMap<String, Plan>,
    next_plan: u64,
    next_grant: u64,
    next_annotation: u64,
    provider: Option<Arc<dyn EyesProvider>>,
}

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

static CORE: Mutex<Core> = Mutex::new(Core {
    available: false,
    reason: String::new(),
    hud: None,
    grant: None,
    annotations: Vec::new(),
    marks: Vec::new(),
    plans: BTreeMap::new(),
    next_plan: 0,
    next_grant: 0,
    next_annotation: 0,
    provider: None,
});

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Daemon marks availability once the HUD face is up (or
/// names why not). Thin/Android never call this with
/// true. Switching off revokes the live grant and clears
/// annotations first (refs #855: Stop revokes).
pub fn set_available(available: bool, reason: &str) {
    let provider = {
        let mut core = CORE.lock().unwrap();
        core.available = available;
        core.reason = reason.to_string();
        if available {
            None
        } else {
            core.grant = None;
            core.annotations.clear();
            core.provider.clone()
        }
    };
    if let Some(provider) = provider {
        let _ = provider.present_annotations(&[]);
    }
}

/// Install the daemon eyes provider (refs #855). Called
/// once by the headless daemon in desktop builds; thin
/// builds never install one.
pub fn set_provider(provider: Arc<dyn EyesProvider>) {
    CORE.lock().unwrap().provider = Some(provider);
}

pub fn hud_label() -> Option<String> {
    CORE.lock().unwrap().hud.clone()
}

/// Human-face grant (refs #855): one window/workspace,
/// expiry-bound. Mods cannot call this; only the daemon
/// `desktop-grant` verb (a human face) reaches it.
/// Replaces any previous grant (one live grant at a
/// time, HUD-visible).
pub fn grant(
    window_id: &str,
    title: &str,
    app: Option<&str>,
    ttl_secs: u64,
) -> Result<Value, String> {
    grant_at(window_id, title, app, ttl_secs, now_unix())
}

fn grant_at(
    window_id: &str,
    title: &str,
    app: Option<&str>,
    ttl_secs: u64,
    now: u64,
) -> Result<Value, String> {
    if window_id.is_empty() {
        return Err("desktop-grant: windowId required".into());
    }
    let ttl = ttl_secs.clamp(5, 3600);
    let mut core = CORE.lock().unwrap();
    if !core.available {
        return Err(unavailable(&core));
    }
    core.next_grant += 1;
    let grant = Grant {
        id: format!("grant-{}", core.next_grant),
        window_id: window_id.to_string(),
        title: title.chars().take(120).collect(),
        app: app.map(|a| a.chars().take(80).collect()),
        granted_at: now,
        expires_at: now + ttl,
    };
    let value = grant.to_value();
    core.grant = Some(grant);
    Ok(value)
}

/// Revoke the live grant (Stop, switch-off, human
/// revoke verb). Returns the revoked grant, if any.
pub fn revoke(reason: &str) -> Option<Value> {
    let mut core = CORE.lock().unwrap();
    core.grant.take().map(|grant| {
        let mut value = grant.to_value();
        value["revoked"] = json!(reason);
        value
    })
}

/// The live grant, expiring it on read. `Err` names why
/// observe must refuse.
fn live_grant(core: &mut Core, now: u64) -> Result<Grant, String> {
    match &core.grant {
        None => Err(
            "desktop.observe: no grant — a human grants one \
             window/workspace first (desktop-grant verb); \
             view desktop is separate from view tab and \
             from act"
                .into(),
        ),
        Some(grant) if now >= grant.expires_at => {
            let id = grant.id.clone();
            core.grant = None;
            Err(format!(
                "desktop.observe: grant {id} expired — a \
                 human must grant again"
            ))
        }
        Some(grant) => Ok(grant.clone()),
    }
}

/// Human mark-back (refs #855 slice 2): a human mark on
/// a live annotation is queued as a named
/// `desktop.mark` event for the requesting mod/agent,
/// drained by `desktop.events()`. Never silent: an
/// unknown annotation id is a named refusal.
pub fn mark(
    annotation_id: &str,
    x: f64,
    y: f64,
    note: &str,
) -> Result<Value, String> {
    let mut core = CORE.lock().unwrap();
    if !core.available {
        return Err(unavailable(&core));
    }
    if !core.annotations.iter().any(|a| a.id == annotation_id) {
        return Err(format!(
            "desktop-mark: unknown annotation {annotation_id} \
             (expired or cleared)"
        ));
    }
    let event = json!({
        "type": "desktop.mark",
        "annotationId": annotation_id,
        "x": x.clamp(0.0, 1.0),
        "y": y.clamp(0.0, 1.0),
        "note": note.chars().take(200).collect::<String>(),
        "at": now_unix(),
    });
    core.marks.push(event.clone());
    if core.marks.len() > 64 {
        core.marks.remove(0);
    }
    Ok(event)
}

/// Eyes state for faces (web card, desktop-state verb):
/// live grant, live annotations, pending marks.
pub fn state_value() -> Value {
    let mut core = CORE.lock().unwrap();
    let now = now_unix();
    if core
        .grant
        .as_ref()
        .is_some_and(|g| now >= g.expires_at)
    {
        core.grant = None;
    }
    core.annotations.retain(|a| now < a.expires_at);
    json!({
        "available": core.available,
        "grant": core.grant.as_ref().map(|g| g.to_value()),
        "annotations": core.annotations.iter()
            .map(|a| a.to_value()).collect::<Vec<_>>(),
        "pendingMarks": core.marks.len(),
    })
}

fn unavailable(core: &Core) -> String {
    if core.reason.is_empty() {
        "desktop unavailable: no desktop face in this build \
         (thin/Android, desktop feature off)"
            .into()
    } else {
        format!("desktop unavailable: {}", core.reason)
    }
}

fn hash_steps(steps: &[Value]) -> String {
    let canonical = serde_json::to_string(steps).unwrap_or_default();
    let digest = Sha256::digest(canonical.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn norm(value: Option<&Value>, default: f64) -> Result<f64, String> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|n| (0.0..=1.0).contains(n))
            .ok_or_else(|| {
                "desktop.annotate: x/y must be normalized 0..=1"
                    .to_string()
            }),
    }
}

/// Draw one annotation for real through the provider
/// (refs #855 slice 2): arrow/box/label + companion
/// ring on the overlay, TTL-bound, clear-by-id via
/// `desktop.clear-annotate`. No provider = named
/// refusal, never an in-memory fake.
fn annotate(core: &mut Core, spec: &Value) -> Result<Value, String> {
    if let Some(clear) = spec.get("clear").and_then(Value::as_str) {
        return clear_annotation(core, clear);
    }
    let label = spec
        .get("label")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 200)
        .ok_or("desktop.annotate: label required (<=200 chars)")?
        .to_string();
    let x = norm(spec.get("x"), 0.5)?;
    let y = norm(spec.get("y"), 0.5)?;
    let box_ = match spec.get("box") {
        None | Some(Value::Null) => None,
        Some(b) => {
            let bx = norm(b.get("x"), x)?;
            let by = norm(b.get("y"), y)?;
            let bw = b
                .get("w")
                .and_then(Value::as_f64)
                .filter(|n| *n > 0.0 && *n <= 1.0)
                .ok_or("desktop.annotate: box.w must be 0<w<=1")?;
            let bh = b
                .get("h")
                .and_then(Value::as_f64)
                .filter(|n| *n > 0.0 && *n <= 1.0)
                .ok_or("desktop.annotate: box.h must be 0<h<=1")?;
            Some((bx, by, bw, bh))
        }
    };
    let ttl = spec
        .get("ttlSecs")
        .and_then(Value::as_u64)
        .unwrap_or(30)
        .clamp(1, 300);
    let provider = core.provider.clone().ok_or(
        "desktop.annotate: eyes provider not wired \
         (no display, or thin/Android build)",
    )?;
    let now = now_unix();
    core.annotations.retain(|a| now < a.expires_at);
    core.next_annotation += 1;
    let annotation = Annotation {
        id: format!("ann-{}", core.next_annotation),
        label,
        x,
        y,
        box_,
        expires_at: now + ttl,
    };
    core.annotations.push(annotation.clone());
    if core.annotations.len() > 16 {
        core.annotations.remove(0);
    }
    let live = core.annotations.clone();
    if let Err(e) = provider.present_annotations(&live) {
        core.annotations.retain(|a| a.id != annotation.id);
        return Err(format!("desktop.annotate: {e}"));
    }
    Ok(annotation.to_value())
}

fn clear_annotation(
    core: &mut Core,
    annotation_id: &str,
) -> Result<Value, String> {
    let before = core.annotations.len();
    core.annotations.retain(|a| a.id != annotation_id);
    if core.annotations.len() == before {
        return Err(format!(
            "desktop.clear-annotate: unknown annotation \
             {annotation_id}"
        ));
    }
    if let Some(provider) = core.provider.clone() {
        let live = core.annotations.clone();
        provider
            .present_annotations(&live)
            .map_err(|e| format!("desktop.clear-annotate: {e}"))?;
    }
    Ok(json!({"cleared": annotation_id}))
}

fn observe(core: &mut Core) -> Result<Value, String> {
    let grant = live_grant(core, now_unix())?;
    let provider = core.provider.clone().ok_or(
        "desktop.observe: eyes provider not wired \
         (no display, or thin/Android build)",
    )?;
    let mut value = provider.observe(&grant)?;
    if let Some(obj) = value.as_object_mut() {
        obj.insert("available".into(), json!(true));
        obj.insert("grant".into(), grant.to_value());
        obj.insert("hud".into(), json!(core.hud));
        obj.insert(
            "annotations".into(),
            json!(core
                .annotations
                .iter()
                .map(|a| a.to_value())
                .collect::<Vec<_>>()),
        );
        obj.insert("pendingMarks".into(), json!(core.marks.len()));
    }
    Ok(value)
}

fn apply_step(core: &mut Core, step: &Value) -> Result<Value, String> {
    match step.get("kind").and_then(Value::as_str) {
        Some("annotate") => annotate(core, step),
        Some("hud") => {
            let text = step
                .get("text")
                .and_then(Value::as_str)
                .filter(|s| s.len() <= 120)
                .ok_or("desktop.hud: text required (<=120 chars)")?;
            core.hud = (!text.is_empty()).then(|| text.to_string());
            if let Some(provider) = core.provider.clone() {
                provider
                    .hud_label(text)
                    .map_err(|e| format!("desktop.hud: {e}"))?;
            }
            Ok(json!({"hud": core.hud}))
        }
        Some("observe") => observe(core),
        Some(other) => Err(format!(
            "desktop.act: step kind {other:?} not supported in v1 \
             (annotate/hud/observe only)"
        )),
        None => Err("desktop.act: step kind required".into()),
    }
}

/// Human approval from a face: exact id+hash or refusal.
pub fn approve(plan_id: &str, hash: &str) -> Result<Value, String> {
    let mut core = CORE.lock().unwrap();
    let plan = core
        .plans
        .get_mut(plan_id)
        .ok_or_else(|| format!("desktop-approve: unknown plan {plan_id}"))?;
    if plan.hash != hash {
        return Err("desktop-approve: hash mismatch, not approved".into());
    }
    plan.approved = true;
    Ok(json!({"planId": plan_id, "hash": hash, "approved": true}))
}

/// JS host-call entry: op `desktop.<name>`, arg JSON string.
/// Returns the host_call envelope JSON.
pub fn host_call(op: &str, arg: Option<&str>) -> String {
    let result = dispatch(op, arg);
    match result {
        Ok(value) => json!({"ok": true, "result": value}).to_string(),
        Err(error) => json!({"ok": false, "error": error}).to_string(),
    }
}

fn dispatch(op: &str, arg: Option<&str>) -> Result<Value, String> {
    let mut core = CORE.lock().unwrap();
    if !core.available {
        return Err(unavailable(&core));
    }
    let value: Value = match arg {
        Some(text) if !text.is_empty() => {
            serde_json::from_str(text).map_err(|e| format!("{op}: bad JSON: {e}"))?
        }
        _ => json!({}),
    };
    match op {
        "desktop.observe" => observe(&mut core),
        "desktop.annotate" => annotate(&mut core, &value),
        "desktop.clear-annotate" => {
            let id = value
                .get("annotationId")
                .and_then(Value::as_str)
                .ok_or("desktop.clear-annotate: annotationId required")?;
            clear_annotation(&mut core, id)
        }
        "desktop.events" => {
            let events = std::mem::take(&mut core.marks);
            Ok(json!({"events": events}))
        }
        "desktop.hud" => apply_step(
            &mut core,
            &json!({"kind": "hud", "text": value.get("text")}),
        ),
        "desktop.plan" => {
            let steps = value
                .get("steps")
                .and_then(Value::as_array)
                .filter(|s| !s.is_empty() && s.len() <= 32)
                .ok_or("desktop.plan: steps required (1..=32)")?
                .clone();
            core.next_plan += 1;
            let id = format!("plan-{}", core.next_plan);
            let hash = hash_steps(&steps);
            core.plans.insert(
                id.clone(),
                Plan { hash: hash.clone(), steps, approved: false, acted: false },
            );
            Ok(json!({"planId": id, "hash": hash, "status": "proposed"}))
        }
        "desktop.act" => {
            let id = value
                .get("planId")
                .and_then(Value::as_str)
                .ok_or("desktop.act: planId required")?
                .to_string();
            let hash = value
                .get("hash")
                .and_then(Value::as_str)
                .ok_or("desktop.act: hash required")?
                .to_string();
            let (steps, approved, acted) = {
                let plan = core
                    .plans
                    .get(&id)
                    .ok_or_else(|| format!("desktop.act: unknown plan {id}"))?;
                if plan.hash != hash {
                    return Err("desktop.act: hash mismatch, refused".into());
                }
                (plan.steps.clone(), plan.approved, plan.acted)
            };
            if !approved {
                return Err(format!(
                    "desktop.act: plan {id} not approved by human \
                     (approve exact id+hash first)"
                ));
            }
            if acted {
                return Err(format!("desktop.act: plan {id} already acted"));
            }
            let mut results = Vec::new();
            for step in &steps {
                results.push(apply_step(&mut core, step)?);
            }
            if let Some(plan) = core.plans.get_mut(&id) {
                plan.acted = true;
            }
            Ok(json!({"planId": id, "hash": hash,
                      "status": "acted", "results": results}))
        }
        _ => Err(format!("{op}: unknown desktop op")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeEyes {
        presented: Mutex<Vec<Vec<String>>>,
        hud: Mutex<Vec<String>>,
    }

    impl EyesProvider for FakeEyes {
        fn observe(&self, grant: &Grant) -> Result<Value, String> {
            Ok(json!({
                "windows": [{"windowId": grant.window_id,
                             "title": grant.title}],
                "crop": {"changed": true, "width": 4, "height": 2},
            }))
        }
        fn present_annotations(
            &self,
            annotations: &[Annotation],
        ) -> Result<(), String> {
            self.presented.lock().unwrap().push(
                annotations.iter().map(|a| a.id.clone()).collect(),
            );
            Ok(())
        }
        fn hud_label(&self, text: &str) -> Result<(), String> {
            self.hud.lock().unwrap().push(text.to_string());
            Ok(())
        }
    }

    fn reset() -> Arc<FakeEyes> {
        let fake = Arc::new(FakeEyes::default());
        {
            let mut core = CORE.lock().unwrap();
            *core = Core::default();
        }
        set_provider(fake.clone());
        fake
    }

    fn call(op: &str, arg: Option<&str>) -> Value {
        serde_json::from_str(&host_call(op, arg)).unwrap()
    }

    #[test]
    fn unavailable_named_then_plan_approve_act() {
        let _guard = TEST_LOCK.lock().unwrap();
        let fake = reset();
        set_available(false, "");
        let env = call("desktop.observe", None);
        assert_eq!(env["ok"], false);
        assert!(env["error"].as_str().unwrap().contains("desktop unavailable"));

        set_available(true, "");
        let plan = call(
            "desktop.plan",
            Some(r#"{"steps":[{"kind":"annotate","label":"here"},{"kind":"hud","text":"hi"}]}"#),
        );
        assert_eq!(plan["ok"], true, "{plan}");
        let id = plan["result"]["planId"].as_str().unwrap().to_string();
        let hash = plan["result"]["hash"].as_str().unwrap().to_string();
        assert_eq!(hash.len(), 64);

        // Act before approval: named refusal.
        let arg = format!(r#"{{"planId":"{id}","hash":"{hash}"}}"#);
        let env = call("desktop.act", Some(&arg));
        assert_eq!(env["ok"], false);
        assert!(env["error"].as_str().unwrap().contains("not approved"));

        // Wrong-hash approval refused; exact approval acts once,
        // drawing the annotation through the provider for real.
        assert!(approve(&id, "00").is_err());
        approve(&id, &hash).unwrap();
        let env = call("desktop.act", Some(&arg));
        assert_eq!(env["result"]["status"], "acted", "{env}");
        // Switch-off clear + the acted annotation draw.
        assert_eq!(fake.presented.lock().unwrap().len(), 2);
        assert_eq!(fake.hud.lock().unwrap().as_slice(), ["hi"]);
        let env = call("desktop.act", Some(&arg));
        assert_eq!(env["ok"], false);
        assert_eq!(hud_label().as_deref(), Some("hi"));
        set_available(false, "");
    }

    #[test]
    fn grant_lifecycle_observe_refusals_855() {
        let _guard = TEST_LOCK.lock().unwrap();
        reset();
        set_available(true, "");

        // No grant: named refusal, never a fake observation.
        let env = call("desktop.observe", None);
        assert_eq!(env["ok"], false);
        assert!(env["error"].as_str().unwrap().contains("no grant"), "{env}");

        // Human grant -> real provider observation, grant-scoped.
        let granted = grant("win-1", "Editor", Some("editor"), 60).unwrap();
        assert_eq!(granted["windowId"], "win-1");
        let env = call("desktop.observe", None);
        assert_eq!(env["ok"], true, "{env}");
        assert_eq!(env["result"]["windows"][0]["windowId"], "win-1");
        assert_eq!(env["result"]["grant"]["windowId"], "win-1");
        assert_eq!(state_value()["grant"]["windowId"], "win-1");

        // Expired grant: named refusal, grant cleared.
        grant_at("win-2", "Old", None, 5, now_unix() - 100).unwrap();
        let env = call("desktop.observe", None);
        assert_eq!(env["ok"], false);
        assert!(env["error"].as_str().unwrap().contains("expired"), "{env}");
        assert!(state_value()["grant"].is_null());

        // Stop / switch-off revokes the live grant first.
        grant("win-3", "Term", None, 60).unwrap();
        let revoked = revoke("stop").unwrap();
        assert_eq!(revoked["windowId"], "win-3");
        assert_eq!(revoked["revoked"], "stop");
        let env = call("desktop.observe", None);
        assert!(env["error"].as_str().unwrap().contains("no grant"));

        grant("win-4", "Term", None, 60).unwrap();
        set_available(false, "desktop HUD switched off (hud-stop)");
        assert!(state_value()["grant"].is_null());
        let env = call("desktop.observe", None);
        assert!(env["error"].as_str().unwrap().contains("switched off"), "{env}");
    }

    #[test]
    fn annotate_ttl_clear_and_mark_back_855() {
        let _guard = TEST_LOCK.lock().unwrap();
        let fake = reset();
        set_available(true, "");

        let env = call(
            "desktop.annotate",
            Some(r#"{"label":"here","x":0.25,"y":0.5,"ttlSecs":30,
                      "box":{"x":0.2,"y":0.4,"w":0.1,"h":0.2}}"#),
        );
        assert_eq!(env["ok"], true, "{env}");
        let ann_id = env["result"]["annotationId"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            fake.presented.lock().unwrap().last().unwrap(),
            &vec![ann_id.clone()]
        );

        // Out-of-range coordinates: named refusal.
        let env = call(
            "desktop.annotate",
            Some(r#"{"label":"bad","x":1.5,"y":0.5}"#),
        );
        assert_eq!(env["ok"], false);

        // Human mark-back: named event, drained once.
        let event = mark(&ann_id, 0.25, 0.5, "this one").unwrap();
        assert_eq!(event["type"], "desktop.mark");
        assert!(mark("ann-999", 0.0, 0.0, "").is_err());
        let env = call("desktop.events", None);
        assert_eq!(env["result"]["events"][0]["note"], "this one");
        let env = call("desktop.events", None);
        assert_eq!(env["result"]["events"].as_array().unwrap().len(), 0);

        // Clear-by-id redraws empty; second clear is named.
        let arg = format!(r#"{{"annotationId":"{ann_id}"}}"#);
        let env = call("desktop.clear-annotate", Some(&arg));
        assert_eq!(env["result"]["cleared"], ann_id);
        assert!(fake.presented.lock().unwrap().last().unwrap().is_empty());
        let env = call("desktop.clear-annotate", Some(&arg));
        assert_eq!(env["ok"], false);

        // TTL expiry drops the annotation from state.
        let env = call(
            "desktop.annotate",
            Some(r#"{"label":"short","x":0.5,"y":0.5,"ttlSecs":1}"#),
        );
        assert_eq!(env["ok"], true, "{env}");
        {
            let mut core = CORE.lock().unwrap();
            for ann in &mut core.annotations {
                ann.expires_at = now_unix() - 1;
            }
        }
        assert_eq!(
            state_value()["annotations"].as_array().unwrap().len(),
            0
        );
        set_available(false, "");
    }
}
