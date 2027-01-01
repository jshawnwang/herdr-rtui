//! `herdr.desktop.*` mod API core (refs #820, slice of
//! #811): QuickJS mods run in the daemon core; faces render
//! declarative panels and carry no JS. Observe/annotate/hud
//! are free; `plan` is propose-only and returns a plan id +
//! SHA-256 hash of the canonical steps; `act` executes only
//! after a human approved that exact id+hash through a face
//! (daemon `desktop-approve` verb). Thin/Android builds
//! never mark the desktop available, so every call returns
//! the named unavailable error instead of faking success.
//!
//! Principle: Honesty (primary), Terminal-first (secondary).
//! Class: just-us.
//! Boundary: v1 act steps are annotate/hud/observe only;
//! other step kinds are named refusals, never guessed keys.
//! Stock upstream: no equivalent in in-repo upstream docs
//! (GUI UNVERIFIED); ours, refs #820.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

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
    annotations: Vec<Value>,
    plans: BTreeMap<String, Plan>,
    next_plan: u64,
}

#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

static CORE: Mutex<Core> = Mutex::new(Core {
    available: false,
    reason: String::new(),
    hud: None,
    annotations: Vec::new(),
    plans: BTreeMap::new(),
    next_plan: 0,
});

/// Daemon marks availability once the HUD face is up (or
/// names why not). Thin/Android never call this with true.
pub fn set_available(available: bool, reason: &str) {
    let mut core = CORE.lock().unwrap();
    core.available = available;
    core.reason = reason.to_string();
}

pub fn hud_label() -> Option<String> {
    CORE.lock().unwrap().hud.clone()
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

fn apply_step(core: &mut Core, step: &Value) -> Result<Value, String> {
    match step.get("kind").and_then(Value::as_str) {
        Some("annotate") => {
            let label = step
                .get("label")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.len() <= 200)
                .ok_or("desktop.annotate: label required (<=200 chars)")?;
            let ann = json!({"label": label,
                "x": step.get("x").cloned().unwrap_or(json!(0.5)),
                "y": step.get("y").cloned().unwrap_or(json!(0.5))});
            core.annotations.push(ann.clone());
            if core.annotations.len() > 64 {
                core.annotations.remove(0);
            }
            Ok(ann)
        }
        Some("hud") => {
            let text = step
                .get("text")
                .and_then(Value::as_str)
                .filter(|s| s.len() <= 120)
                .ok_or("desktop.hud: text required (<=120 chars)")?;
            core.hud = (!text.is_empty()).then(|| text.to_string());
            Ok(json!({"hud": core.hud}))
        }
        Some("observe") => Ok(observe_value(core)),
        Some(other) => Err(format!(
            "desktop.act: step kind {other:?} not supported in v1 \
             (annotate/hud/observe only)"
        )),
        None => Err("desktop.act: step kind required".into()),
    }
}

fn observe_value(core: &Core) -> Value {
    json!({
        "available": core.available,
        "hud": core.hud,
        "annotations": core.annotations,
        "plans": core.plans.iter().map(|(id, p)| json!({
            "planId": id, "hash": p.hash,
            "approved": p.approved, "acted": p.acted,
            "steps": p.steps.len(),
        })).collect::<Vec<_>>(),
    })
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
        "desktop.observe" => Ok(observe_value(&core)),
        "desktop.annotate" => apply_step(
            &mut core,
            &json!({"kind": "annotate", "label": value.get("label"),
                    "x": value.get("x"), "y": value.get("y")}),
        ),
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

    #[test]
    fn unavailable_named_then_plan_approve_act() {
        let _guard = TEST_LOCK.lock().unwrap();
        set_available(false, "");
        let env: Value =
            serde_json::from_str(&host_call("desktop.observe", None)).unwrap();
        assert_eq!(env["ok"], false);
        assert!(env["error"].as_str().unwrap().contains("desktop unavailable"));

        set_available(true, "");
        let plan: Value = serde_json::from_str(&host_call(
            "desktop.plan",
            Some(r#"{"steps":[{"kind":"annotate","label":"here"},{"kind":"hud","text":"hi"}]}"#),
        ))
        .unwrap();
        assert_eq!(plan["ok"], true, "{plan}");
        let id = plan["result"]["planId"].as_str().unwrap().to_string();
        let hash = plan["result"]["hash"].as_str().unwrap().to_string();
        assert_eq!(hash.len(), 64);

        // Act before approval: named refusal.
        let arg = format!(r#"{{"planId":"{id}","hash":"{hash}"}}"#);
        let env: Value =
            serde_json::from_str(&host_call("desktop.act", Some(&arg))).unwrap();
        assert_eq!(env["ok"], false);
        assert!(env["error"].as_str().unwrap().contains("not approved"));

        // Wrong-hash approval refused; exact approval acts once.
        assert!(approve(&id, "00").is_err());
        approve(&id, &hash).unwrap();
        let env: Value =
            serde_json::from_str(&host_call("desktop.act", Some(&arg))).unwrap();
        assert_eq!(env["result"]["status"], "acted", "{env}");
        let env: Value =
            serde_json::from_str(&host_call("desktop.act", Some(&arg))).unwrap();
        assert_eq!(env["ok"], false);
        assert_eq!(hud_label().as_deref(), Some("hi"));
        set_available(false, "");
    }
}
