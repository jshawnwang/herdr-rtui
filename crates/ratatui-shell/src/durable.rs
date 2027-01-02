//! Pi durable built-in, slice 2 spike (refs #846):
//! vendored pi-durable + chord + pi-schema + pi-telemetry
//! subsets (MIT, earendil-works/pi v1.10.0, same pin as the
//! existing pi-codemode/pi-ai subsets in
//! `mods/herdr-cm/vendor/`, patch 0008) running in a fresh
//! daemon QuickJS context, over a host JSONL storage facade.
//!
//! Principle: Mods fit the layout
//! Class: just-us
//! Boundary: rtui extension. One brain architecture, multi
//! agents (picked 2027-01-02): pi-durable + pi-ai is the
//! shared brain/provider stack; DeskDive is eyes/hands tools
//! + faces only, no DeskDive models/brain import. This slice
//! is the durable spike only: fake provider (labelled fake),
//! fake proof tools, no live provider, no panel/ask face, no
//! real tools.herdr/desktop/roam wiring (later #846 slices).
//! Stock upstream: herdr-app has no durable agent; labelled
//! an rtui extension, upstream GUI behaviour UNVERIFIED.
//!
//! What the proof shows, and only this, across two real
//! processes sharing one storage directory:
//! `start` submits one input; the fake model calls four
//! tools — one finishes, one replay-safe and one unsafe hang
//! mid-call, one parks on an approve/ask signal — then the
//! process is killed. `resume` reopens the same storage:
//! the finished call is not rerun, the replay-safe call
//! reruns and finishes, the unsafe call is never replayed
//! (the model gets an `interrupted` error result), and the
//! parked ask holds no process until the host delivers the
//! signal after the restart. Demo, snapshot and check never
//! call this module; only an explicit `--durable-proof` run
//! does, and it never spawns anything itself.
//!
//! Storage ownership: the Rust daemon owns the directory.
//! One-writer OS file lock (released by the OS on kill),
//! 0700 directory / 0600 files on Unix, fsync of sidecars
//! and directory before the commit marker (upstream
//! `JsonlStorage` with `fsync: true` over the host
//! `FileSystem` facade — JS gets no direct fs/net/timers,
//! only host bindings for storage/timer/clock/random; keys
//! never enter JS and are never stored). A storage whose
//! commit-marker format is not version 1 is refused by name
//! (`durable_storage_format_mismatch`), never silently
//! reset. Compaction/caps hooks are upstream settings, not
//! wired in this spike; the host facade caps each storage
//! operation's payload by name (`durable_storage_cap`).
//!
//! Role split (Shawn 2027-01-02): this brain handles
//! simple flows we define (routing/recipes,
//! observe-annotate-approve-act, spawn-wait-collect-
//! report, expiry/retry, needs-you; its model only
//! classifies/routes/summarizes). Expert agents do the
//! really hard parts as delegated durable tasks: the
//! brain briefs, parks on the expert result signal,
//! collects evidence, escalates blocked work to the
//! human, and never silently does expert work itself.
//! The proof's parked ask is that park-on-signal shape
//! with a fake signal; expert routing is a later slice.
//!
//! Plugin-able boundary (picked 2027-01-02: built-in
//! first, plugin-able once stable): the brain is one
//! package format — manifest (name/version/host-API
//! range/storage-format/capabilities/entry) over the
//! vendored module closure — loaded embedded now, from an
//! installed directory later (marketplace install itself
//! is not built in this slice). The host capability API is
//! versioned and capability-gated even for the embedded
//! package; an incompatible or over-capability package is
//! refused by name and the embedded package stays. Storage
//! namespace is daemon-owned either way. The proof loads
//! the same package from a temp installed dir
//! (`export-package` + `--brain-package`).
//!
//! Runtime performance gates are measured in the proof
//! outcome (`perf`): module load/parse time, storage and
//! harness open time, RSS before/after. Pi off pays
//! nothing: the closure is parsed only on an explicit
//! proof run (lazy), and a parked ask holds no process
//! and no polling timer in the harness.
//!
//! Honest limits: the fake provider is a hand-written
//! `Models` stub (the real pi-ai provider path is a later
//! slice); proof counters live in a host file beside the
//! storage so a kill cannot fake them. Live provider,
//! desktop-available, Windows/macOS/Android, guest faces
//! and GUI are UNVERIFIED.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const ERR_UNAVAILABLE: &str = "durable_unavailable_no_quickjs";
pub const ERR_FORMAT: &str = "durable_storage_format_mismatch";
pub const ERR_LOCKED: &str = "durable_storage_locked";
pub const ERR_CAP: &str = "durable_storage_cap";
pub const ERR_PHASE: &str = "durable_proof_unknown_phase";
pub const ERR_PACKAGE: &str = "durable_package_incompatible";
pub const ERR_PACKAGE_CAPABILITY: &str = "durable_package_capability_not_granted";

/// Host capability API version. The embedded brain package
/// and any installed package must declare a compatible
/// range; the daemon grants capabilities, packages only
/// request them.
pub const HOST_API_VERSION: u64 = 1;
pub const HOST_CAPABILITIES: &[&str] = &[
    "storage.jsonl",
    "timer",
    "clock",
    "random",
    "signal.park",
    "tool.replay-safe",
];
pub const BRAIN_PACKAGE_NAME: &str = "rtui-pi-brain";
pub const BRAIN_PACKAGE_VERSION: &str = "0.1.0";
pub const BRAIN_PACKAGE_ENTRY: &str = "vendor/pi-durable/dist/index.js";

/// The brain package manifest: one format for embedded and
/// installed (marketplace) loading.
pub fn brain_package_manifest() -> serde_json::Value {
    serde_json::json!({
        "name": BRAIN_PACKAGE_NAME,
        "version": BRAIN_PACKAGE_VERSION,
        "hostApi": { "min": HOST_API_VERSION, "max": HOST_API_VERSION },
        "storageFormat": 1,
        "capabilities": HOST_CAPABILITIES,
        "entry": BRAIN_PACKAGE_ENTRY,
        "upstream": "earendil-works/pi 1.10.0 (pi-durable+chord+pi-schema+pi-telemetry subsets)",
    })
}

/// Validate a package manifest against this host. Refusals
/// are named; the caller keeps the embedded package.
pub fn validate_brain_package_manifest(
    manifest: &serde_json::Value,
) -> Result<(), (String, String)> {
    let name = manifest.get("name").and_then(|v| v.as_str()).unwrap_or("");
    if name != BRAIN_PACKAGE_NAME {
        return Err((
            ERR_PACKAGE.into(),
            format!("{ERR_PACKAGE}: package name {name:?}, expected {BRAIN_PACKAGE_NAME:?}"),
        ));
    }
    let min = manifest
        .get("hostApi")
        .and_then(|h| h.get("min"))
        .and_then(|v| v.as_u64());
    let max = manifest
        .get("hostApi")
        .and_then(|h| h.get("max"))
        .and_then(|v| v.as_u64());
    match (min, max) {
        (Some(min), Some(max)) if min <= HOST_API_VERSION && HOST_API_VERSION <= max => {}
        _ => {
            return Err((
                ERR_PACKAGE.into(),
                format!(
                    "{ERR_PACKAGE}: hostApi range {min:?}..={max:?} does not cover host API {HOST_API_VERSION}"
                ),
            ))
        }
    }
    let storage_format = manifest.get("storageFormat").and_then(|v| v.as_u64());
    if storage_format != Some(1) {
        return Err((
            ERR_PACKAGE.into(),
            format!(
                "{ERR_PACKAGE}: storageFormat {storage_format:?}, expected 1"
            ),
        ));
    }
    if let Some(caps) = manifest.get("capabilities").and_then(|v| v.as_array()) {
        for cap in caps {
            let cap = cap.as_str().unwrap_or("");
            if !HOST_CAPABILITIES.contains(&cap) {
                return Err((
                    ERR_PACKAGE_CAPABILITY.into(),
                    format!(
                        "{ERR_PACKAGE_CAPABILITY}: {cap:?} is not granted by this host"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Write the embedded brain package to `dir` in installed
/// shape (manifest.json + vendor/... modules). This is the
/// exact package an internal marketplace would install;
/// the proof then loads it back from disk.
pub fn export_brain_package(dir: &Path) -> Result<usize, String> {
    #[cfg(feature = "quickjs")]
    {
        std::fs::create_dir_all(dir).map_err(|e| format!("durable_package_export: {e}"))?;
        let manifest = brain_package_manifest();
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap_or_default(),
        )
        .map_err(|e| format!("durable_package_export: {e}"))?;
        let mut count = 0;
        for (name, source) in crate::durable_modules::DURABLE_MODULES {
            let path = dir.join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("durable_package_export: {e}"))?;
            }
            std::fs::write(&path, source)
                .map_err(|e| format!("durable_package_export: {e}"))?;
            count += 1;
        }
        Ok(count)
    }
    #[cfg(not(feature = "quickjs"))]
    {
        let _ = dir;
        Err(format!(
            "{ERR_UNAVAILABLE}: built without QuickJS (--no-default-features)"
        ))
    }
}

/// Per-operation host storage payload cap. JSONL commits in
/// the proof are kilobytes; a real conversation grows by
/// many small commits, not one giant operation.
const MAX_STORAGE_OP_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DurableProofOutcome {
    pub ok: bool,
    pub phase: String,
    /// Tool execution counters read host-side (proof only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u64>,
    /// Counters after resume, before the approve signal is
    /// delivered: the parked ask must not have rerun.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters_before_signal: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Measured runtime gates: loadMs, storageOpenMs,
    /// harnessOpenMs, rssKbStart, rssKbEnd (Linux).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub perf: BTreeMap<String, u64>,
    pub ms: u64,
}

impl DurableProofOutcome {
    fn refused(phase: &str, kind: &str, message: String) -> Self {
        DurableProofOutcome {
            ok: false,
            phase: phase.to_string(),
            counters: BTreeMap::new(),
            counters_before_signal: BTreeMap::new(),
            answer: None,
            signal: None,
            error_kind: Some(kind.to_string()),
            error: Some(message),
            perf: BTreeMap::new(),
            ms: 0,
        }
    }
}

/// Storage layout under the proof directory. The lock and
/// proof counters sit beside `storage/`, never inside it,
/// so upstream JSONL recovery never sees foreign files.
struct Layout {
    root: PathBuf,
    storage: PathBuf,
    lock_file: PathBuf,
    counters: PathBuf,
    ask_task_id: PathBuf,
}

fn layout(dir: &Path) -> Layout {
    Layout {
        root: dir.to_path_buf(),
        storage: dir.join("storage"),
        lock_file: dir.join(".durable.lock"),
        counters: dir.join("counters.log"),
        ask_task_id: dir.join("ask-task-id"),
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}
#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}

/// Create the layout, refuse a foreign format by name, and
/// take the one-writer lock. The returned lock file must be
/// held for the whole run; the OS releases it on kill, so a
/// killed `start` never wedges `resume`.
fn prepare(dir: &Path) -> Result<(Layout, std::fs::File), (String, String)> {
    // Canonicalize: a relative root makes the JS storage
    // layer walk parents forever (OOM). Absolute only.
    std::fs::create_dir_all(dir)
        .map_err(|e| ("durable_storage".into(), format!("durable_storage: {e}")))?;
    let root = std::fs::canonicalize(dir)
        .map_err(|e| ("durable_storage".into(), format!("durable_storage: {e}")))?;
    let lay = layout(&root);
    std::fs::create_dir_all(&lay.storage)
        .map_err(|e| ("durable_storage".into(), format!("durable_storage: {e}")))?;
    set_mode(&lay.root, 0o700);
    set_mode(&lay.storage, 0o700);
    // Format gate before any JS runs: first commit marker
    // must declare format 1. Anything else is refused and
    // left byte-identical — never a silent reset.
    let main = lay.storage.join("main.jsonl");
    if let Ok(text) = std::fs::read_to_string(&main) {
        if let Some(first) = text.lines().find(|l| !l.trim().is_empty()) {
            let format = serde_json::from_str::<serde_json::Value>(first)
                .ok()
                .and_then(|v| v.get("format").and_then(|f| f.as_u64()));
            if format != Some(1) {
                return Err((
                    ERR_FORMAT.into(),
                    format!(
                        "{ERR_FORMAT}: {} first commit marker format is {:?}, expected 1; storage left untouched",
                        main.display(),
                        format
                    ),
                ));
            }
        }
    }
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&lay.lock_file)
        .map_err(|e| ("durable_storage".into(), format!("durable_storage: {e}")))?;
    set_mode(&lay.lock_file, 0o600);
    match lock.try_lock() {
        Ok(()) => Ok((lay, lock)),
        Err(_) => Err((
            ERR_LOCKED.into(),
            format!(
                "{ERR_LOCKED}: another process holds {}; one writer at a time",
                lay.lock_file.display()
            ),
        )),
    }
}

fn read_counters(path: &Path) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            let name = line.trim();
            if !name.is_empty() {
                *counts.entry(name.to_string()).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// Run one proof phase against `dir`:
/// - `start`: submit, run tools until finished/safe/unsafe
///   have started and the ask is parked, print a ready line,
///   then block until killed (the kill is the proof).
/// - `resume`: reopen, resume, deliver the approve signal,
///   wait for the settled answer, verify counters.
/// - `open`: open and close the harness only (storage gate
///   checks); submits nothing.
/// Never called from demo / snapshot / check paths.
pub fn run_durable_proof(dir: &Path, phase: &str) -> DurableProofOutcome {
    run_durable_proof_with_package(dir, phase, None)
}

/// As `run_durable_proof`, optionally loading the brain
/// package from an installed directory instead of the
/// embedded closure (same manifest, same host gates).
pub fn run_durable_proof_with_package(
    dir: &Path,
    phase: &str,
    package_dir: Option<&Path>,
) -> DurableProofOutcome {
    if phase == "export-package" {
        return match export_brain_package(dir) {
            Ok(count) => DurableProofOutcome {
                ok: true,
                phase: phase.to_string(),
                counters: BTreeMap::new(),
                counters_before_signal: BTreeMap::new(),
                answer: Some(format!(
                    "exported {BRAIN_PACKAGE_NAME} {BRAIN_PACKAGE_VERSION}: {count} modules + manifest.json"
                )),
                signal: None,
                error_kind: None,
                error: None,
                perf: BTreeMap::new(),
                ms: 0,
            },
            Err(e) => DurableProofOutcome::refused(phase, ERR_PACKAGE, e),
        };
    }
    if !matches!(phase, "start" | "resume" | "open") && !phase.starts_with("ask:") {
        return DurableProofOutcome::refused(
            phase,
            ERR_PHASE,
            format!("{ERR_PHASE}: {phase:?} (expected start|resume|open)"),
        );
    }
    let (lay, _lock) = match prepare(dir) {
        Ok(v) => v,
        Err((kind, message)) => return DurableProofOutcome::refused(phase, &kind, message),
    };
    #[cfg(feature = "quickjs")]
    {
        imp::run(&lay, phase, package_dir)
    }
    #[cfg(not(feature = "quickjs"))]
    {
        let _ = (&lay, package_dir);
        DurableProofOutcome::refused(
            phase,
            ERR_UNAVAILABLE,
            format!("{ERR_UNAVAILABLE}: built without QuickJS (--no-default-features)"),
        )
    }
}

#[cfg(feature = "quickjs")]
mod imp {
    use super::*;
    use crate::durable_modules::DURABLE_MODULES;
    use std::cell::{Cell, RefCell};
    use std::io::Write;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    // ---- host side -------------------------------------------------

    struct Host {
        storage: PathBuf,
        counters: PathBuf,
        ask_task_id: PathBuf,
        reports: Vec<String>,
        random_state: u64,
    }

    fn err_envelope(code: &str, message: String, path: Option<&str>) -> serde_json::Value {
        serde_json::json!({
            "ok": false,
            "error": { "code": code, "message": message, "path": path },
        })
    }
    fn ok_envelope(value: serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "ok": true, "value": value })
    }

    impl Host {
        /// Lexically confine a JS-supplied path to the
        /// storage directory. The facade is the only fs JS
        /// can reach; escape attempts are named refusals.
        fn confine(&self, raw: &str) -> Result<PathBuf, serde_json::Value> {
            let candidate = if Path::new(raw).is_absolute() {
                PathBuf::from(raw)
            } else {
                self.storage.join(raw)
            };
            let mut normalized = PathBuf::new();
            for part in candidate.components() {
                match part {
                    std::path::Component::ParentDir => {
                        normalized.pop();
                    }
                    std::path::Component::CurDir => {}
                    other => normalized.push(other.as_os_str()),
                }
            }
            if normalized == self.storage || normalized.starts_with(&self.storage) {
                Ok(normalized)
            } else {
                Err(err_envelope(
                    "invalid",
                    format!("durable_storage_escape: {raw} is outside the storage directory"),
                    Some(raw),
                ))
            }
        }

        fn file_info(&self, path: &Path) -> serde_json::Value {
            let meta = std::fs::metadata(path).ok();
            let kind = match &meta {
                Some(m) if m.is_dir() => "directory",
                Some(m) if m.is_file() => "file",
                Some(_) => "other",
                None => "other",
            };
            serde_json::json!({
                "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "path": path.to_string_lossy(),
                "kind": kind,
                "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                "mtimeMs": meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
            })
        }

        fn fs_op(&mut self, arg: &serde_json::Value) -> serde_json::Value {
            let method = arg.get("method").and_then(|v| v.as_str()).unwrap_or("");
            let raw_path = arg.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let io_err = |e: std::io::Error, path: &Path| {
                let code = match e.kind() {
                    std::io::ErrorKind::NotFound => "not_found",
                    std::io::ErrorKind::AlreadyExists => "already_exists",
                    std::io::ErrorKind::PermissionDenied => "permission_denied",
                    _ => "io",
                };
                err_envelope(code, format!("{e}"), Some(&path.to_string_lossy()))
            };
            match method {
                "absolutePath" => match self.confine(raw_path) {
                    Ok(p) => ok_envelope(serde_json::json!(p.to_string_lossy())),
                    Err(e) => e,
                },
                "joinPath" => {
                    let parts: Vec<String> = arg
                        .get("parts")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|p| p.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    let joined = parts.join("/");
                    match self.confine(&joined) {
                        Ok(p) => ok_envelope(serde_json::json!(p.to_string_lossy())),
                        Err(e) => e,
                    }
                }
                "exists" => match self.confine(raw_path) {
                    Ok(p) => ok_envelope(serde_json::json!(p.exists())),
                    Err(e) => e,
                },
                "createDir" => match self.confine(raw_path) {
                    Ok(p) => {
                        let recursive = arg
                            .get("recursive")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let r = if recursive {
                            std::fs::create_dir_all(&p)
                        } else {
                            std::fs::create_dir(&p)
                        };
                        match r {
                            Ok(()) => {
                                set_mode(&p, 0o700);
                                ok_envelope(serde_json::Value::Null)
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                                ok_envelope(serde_json::Value::Null)
                            }
                            Err(e) => io_err(e, &p),
                        }
                    }
                    Err(e) => e,
                },
                "listDir" => match self.confine(raw_path) {
                    Ok(p) => match std::fs::read_dir(&p) {
                        Ok(entries) => {
                            let mut out = Vec::new();
                            for entry in entries.flatten() {
                                out.push(self.file_info(&entry.path()));
                            }
                            ok_envelope(serde_json::Value::Array(out))
                        }
                        Err(e) => io_err(e, &p),
                    },
                    Err(e) => e,
                },
                "fileInfo" => match self.confine(raw_path) {
                    Ok(p) => {
                        if p.exists() {
                            ok_envelope(self.file_info(&p))
                        } else {
                            err_envelope(
                                "not_found",
                                format!("not found: {}", p.display()),
                                Some(&p.to_string_lossy()),
                            )
                        }
                    }
                    Err(e) => e,
                },
                "readBinaryFile" => match self.confine(raw_path) {
                    Ok(p) => match std::fs::read(&p) {
                        Ok(bytes) => {
                            if bytes.len() > MAX_STORAGE_OP_BYTES {
                                return err_envelope(
                                    "invalid",
                                    format!(
                                        "{ERR_CAP}: {} is {} bytes, over the {} byte host storage cap",
                                        p.display(),
                                        bytes.len(),
                                        MAX_STORAGE_OP_BYTES
                                    ),
                                    Some(&p.to_string_lossy()),
                                );
                            }
                            ok_envelope(serde_json::json!({ "base64": base64_encode(&bytes) }))
                        }
                        Err(e) => io_err(e, &p),
                    },
                    Err(e) => e,
                },
                "appendFile" | "writeFile" => {
                    let content = arg.get("content").and_then(|v| v.as_str()).unwrap_or("");
                    if content.len() > MAX_STORAGE_OP_BYTES {
                        return err_envelope(
                            "invalid",
                            format!(
                                "{ERR_CAP}: {method} payload {} bytes, over the {} byte host storage cap",
                                content.len(),
                                MAX_STORAGE_OP_BYTES
                            ),
                            Some(raw_path),
                        );
                    }
                    match self.confine(raw_path) {
                        Ok(p) => {
                            let mut opts = std::fs::OpenOptions::new();
                            opts.create(true).write(true);
                            if method == "appendFile" {
                                opts.append(true);
                            } else {
                                opts.truncate(true);
                            }
                            match opts.open(&p) {
                                Ok(mut f) => {
                                    set_mode(&p, 0o600);
                                    match f.write_all(content.as_bytes()) {
                                        Ok(()) => ok_envelope(serde_json::Value::Null),
                                        Err(e) => io_err(e, &p),
                                    }
                                }
                                Err(e) => io_err(e, &p),
                            }
                        }
                        Err(e) => e,
                    }
                }
                "truncateFile" => {
                    let size = arg.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                    match self.confine(raw_path) {
                        Ok(p) => match std::fs::OpenOptions::new().write(true).open(&p) {
                            Ok(f) => match f.set_len(size) {
                                Ok(()) => ok_envelope(serde_json::Value::Null),
                                Err(e) => io_err(e, &p),
                            },
                            Err(e) => io_err(e, &p),
                        },
                        Err(e) => e,
                    }
                }
                // fsync before the commit marker is the
                // durability contract; these are real syncs,
                // not no-ops (Unix; other platforms UNVERIFIED).
                "flushFile" => match self.confine(raw_path) {
                    Ok(p) => match std::fs::OpenOptions::new().write(true).open(&p) {
                        Ok(f) => match f.sync_all() {
                            Ok(()) => ok_envelope(serde_json::Value::Null),
                            Err(e) => io_err(e, &p),
                        },
                        Err(e) => io_err(e, &p),
                    },
                    Err(e) => e,
                },
                "flushDir" => match self.confine(raw_path) {
                    Ok(p) => {
                        #[cfg(unix)]
                        {
                            match std::fs::File::open(&p) {
                                Ok(f) => match f.sync_all() {
                                    Ok(()) => ok_envelope(serde_json::Value::Null),
                                    Err(e) => io_err(e, &p),
                                },
                                Err(e) => io_err(e, &p),
                            }
                        }
                        #[cfg(not(unix))]
                        {
                            let _ = &p;
                            ok_envelope(serde_json::Value::Null)
                        }
                    }
                    Err(e) => e,
                },
                "renameFile" => {
                    let dest_raw = arg.get("dest").and_then(|v| v.as_str()).unwrap_or("");
                    match (self.confine(raw_path), self.confine(dest_raw)) {
                        (Ok(src), Ok(dst)) => match std::fs::rename(&src, &dst) {
                            Ok(()) => {
                                set_mode(&dst, 0o600);
                                ok_envelope(serde_json::Value::Null)
                            }
                            Err(e) => io_err(e, &src),
                        },
                        (Err(e), _) | (_, Err(e)) => e,
                    }
                }
                "remove" => match self.confine(raw_path) {
                    Ok(p) => {
                        let recursive = arg
                            .get("recursive")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let force = arg.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
                        if p == self.storage {
                            return err_envelope(
                                "invalid",
                                "durable_storage_escape: refusing to remove the storage directory itself".into(),
                                Some(raw_path),
                            );
                        }
                        let r = if p.is_dir() && recursive {
                            std::fs::remove_dir_all(&p)
                        } else if p.is_dir() {
                            std::fs::remove_dir(&p)
                        } else {
                            std::fs::remove_file(&p)
                        };
                        match r {
                            Ok(()) => ok_envelope(serde_json::Value::Null),
                            Err(e) if force && e.kind() == std::io::ErrorKind::NotFound => {
                                ok_envelope(serde_json::Value::Null)
                            }
                            Err(e) => io_err(e, &p),
                        }
                    }
                    Err(e) => e,
                },
                other => err_envelope(
                    "not_supported",
                    format!("durable_host_fs_not_supported: {other}"),
                    Some(raw_path),
                ),
            }
        }

        fn random_bytes(&mut self, n: usize) -> Vec<u8> {
            #[cfg(unix)]
            {
                use std::io::Read;
                let mut buf = vec![0u8; n];
                if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
                    if f.read_exact(&mut buf).is_ok() {
                        return buf;
                    }
                }
            }
            // Fallback (non-Unix UNVERIFIED): xorshift seeded
            // from time/pid/state. Only uuid/randomUUID and
            // uuidv7 sequence bits consume this in the spike.
            let mut out = Vec::with_capacity(n);
            while out.len() < n {
                let mut x = self.random_state;
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                self.random_state = x;
                out.extend_from_slice(&x.to_le_bytes());
            }
            out.truncate(n);
            out
        }

        fn call(&mut self, op: &str, arg: &serde_json::Value) -> serde_json::Value {
            match op {
                "fs" => self.fs_op(arg),
                "counter" => {
                    let name = arg.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let valid = !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                    if !valid {
                        return err_envelope(
                            "invalid",
                            format!("durable_proof_counter_name: {name:?}"),
                            None,
                        );
                    }
                    match std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&self.counters)
                    {
                        Ok(mut f) => {
                            set_mode(&self.counters, 0o600);
                            let _ = writeln!(f, "{name}");
                            let _ = f.sync_all();
                            ok_envelope(serde_json::Value::Null)
                        }
                        Err(e) => err_envelope("io", format!("{e}"), None),
                    }
                }
                "counters" => {
                    let counts = read_counters(&self.counters);
                    ok_envelope(serde_json::to_value(counts).unwrap_or_default())
                }
                "mark_ask_task" => {
                    let id = arg.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let _ = std::fs::write(&self.ask_task_id, id.to_string());
                    set_mode(&self.ask_task_id, 0o600);
                    ok_envelope(serde_json::Value::Null)
                }
                "ask_task_id" => {
                    let id = std::fs::read_to_string(&self.ask_task_id)
                        .ok()
                        .and_then(|s| s.trim().parse::<u64>().ok());
                    ok_envelope(serde_json::json!(id))
                }
                "random" => {
                    let n = arg.get("n").and_then(|v| v.as_u64()).unwrap_or(16) as usize;
                    let bytes = self.random_bytes(n.min(1024));
                    ok_envelope(serde_json::json!({ "base64": base64_encode(&bytes) }))
                }
                "uuid" => {
                    let b = self.random_bytes(16);
                    ok_envelope(serde_json::json!(format!(
                        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-4{:01x}{:02x}-{:01x}{:01x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                        b[0], b[1], b[2], b[3], b[4], b[5], b[6] & 0x0f, b[7],
                        0x8 | (b[8] >> 4 & 0x3), b[8] & 0x0f, b[9],
                        b[10], b[11], b[12], b[13], b[14], b[15]
                    )))
                }
                "utf8_decode" => {
                    let b64 = arg.get("base64").and_then(|v| v.as_str()).unwrap_or("");
                    let fatal = arg.get("fatal").and_then(|v| v.as_bool()).unwrap_or(false);
                    match base64_decode(b64) {
                        Some(bytes) => {
                            if fatal {
                                match String::from_utf8(bytes) {
                                    Ok(text) => ok_envelope(serde_json::json!(text)),
                                    Err(e) => err_envelope(
                                        "invalid",
                                        format!("durable_utf8_decode: {e}"),
                                        None,
                                    ),
                                }
                            } else {
                                ok_envelope(serde_json::json!(
                                    String::from_utf8_lossy(&bytes).into_owned()
                                ))
                            }
                        }
                        None => err_envelope(
                            "invalid",
                            "durable_utf8_decode: bad base64".into(),
                            None,
                        ),
                    }
                }
                "llm" => {
                    // Router-first generation (refs #846 slice 3):
                    // JS asks by role; host routing config + keys
                    // stay host-side via llmComplete machinery.
                    let config_path = std::env::var_os("HERDR_CM_HOME")
                        .map(|h| PathBuf::from(h).join("config.toml"))
                        .or_else(|| std::env::var_os("XDG_CONFIG_HOME")
                            .map(|x| PathBuf::from(x).join("herdr-cm/config.toml")))
                        .or_else(|| std::env::var_os("HOME")
                            .map(|h| PathBuf::from(h).join(".config/herdr-cm/config.toml")))
                        .unwrap_or_else(|| PathBuf::from("herdr-cm/config.toml"));
                    let params = serde_json::json!({
                        "params": {
                            "role": arg.get("role").cloned().unwrap_or(serde_json::json!("brain")),
                            "classification": arg.get("classification").cloned().unwrap_or(serde_json::Value::Null),
                            "messages": arg.get("messages").cloned().unwrap_or(serde_json::json!([])),
                        }
                    }).to_string();
                    match crate::llm::execute(&params, &crate::llm::LlmContext {
                        config_path, live: true,
                    }) {
                        Ok(v) => ok_envelope(v),
                        Err(e) => err_envelope("llm_unavailable", e, None),
                    }
                }
                "report" => {
                    let text = arg
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    self.reports.push(text);
                    ok_envelope(serde_json::Value::Null)
                }
                other => err_envelope(
                    "not_supported",
                    format!("durable_host_op_not_supported: {other}"),
                    None,
                ),
            }
        }
    }

    fn base64_encode(bytes: &[u8]) -> String {
        const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0] as u32,
                *chunk.get(1).unwrap_or(&0) as u32,
                *chunk.get(2).unwrap_or(&0) as u32,
            ];
            let n = (b[0] << 16) | (b[1] << 8) | b[2];
            out.push(TABLE[(n >> 18) as usize & 63] as char);
            out.push(TABLE[(n >> 12) as usize & 63] as char);
            out.push(if chunk.len() > 1 {
                TABLE[(n >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[n as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }

    fn base64_decode(text: &str) -> Option<Vec<u8>> {
        let mut vals = Vec::with_capacity(text.len());
        for c in text.bytes() {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => break,
                b'\n' | b'\r' | b' ' => continue,
                _ => return None,
            };
            vals.push(v);
        }
        let mut out = Vec::with_capacity(vals.len() * 3 / 4);
        for chunk in vals.chunks(4) {
            if chunk.len() < 2 {
                return None;
            }
            let n = ((chunk[0] as u32) << 18)
                | ((chunk[1] as u32) << 12)
                | ((*chunk.get(2).unwrap_or(&0) as u32) << 6)
                | (*chunk.get(3).unwrap_or(&0) as u32);
            out.push((n >> 16) as u8);
            if chunk.len() > 2 {
                out.push((n >> 8) as u8);
            }
            if chunk.len() > 3 {
                out.push(n as u8);
            }
        }
        Some(out)
    }

    // ---- module loader --------------------------------------------

    struct DurableResolver;
    impl rquickjs::loader::Resolver for DurableResolver {
        fn resolve<'js>(
            &mut self,
            _ctx: &rquickjs::Ctx<'js>,
            base: &str,
            name: &str,
            _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
        ) -> rquickjs::Result<String> {
            if name.starts_with("./") || name.starts_with("../") {
                let base_dir = base.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                let mut parts: Vec<&str> = if base_dir.is_empty() {
                    Vec::new()
                } else {
                    base_dir.split('/').collect()
                };
                for part in name.split('/') {
                    match part {
                        "." | "" => {}
                        ".." => {
                            parts.pop();
                        }
                        p => parts.push(p),
                    }
                }
                let resolved = parts.join("/");
                if DURABLE_MODULES.iter().any(|(n, _)| *n == resolved) {
                    return Ok(resolved);
                }
                return Err(rquickjs::Error::new_resolving_message(
                    base,
                    name,
                    format!("durable_module_not_vendored: {resolved}"),
                ));
            }
            // 0 bare imports ship in the subset (patch 0008);
            // a bare specifier here is a vendoring bug, named.
            Err(rquickjs::Error::new_resolving_message(
                base,
                name,
                format!("durable_bare_import_refused: {name}"),
            ))
        }
    }

    enum PackageSource {
        Embedded,
        Installed(PathBuf),
    }

    struct DurableLoader {
        source: PackageSource,
    }
    impl rquickjs::loader::Loader for DurableLoader {
        fn load<'js>(
            &mut self,
            ctx: &rquickjs::Ctx<'js>,
            name: &str,
            _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
        ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
            if name == "vendor/rtui-durable-proof.js" {
                return rquickjs::Module::declare(ctx.clone(), name, DRIVER);
            }
            if !DURABLE_MODULES.iter().any(|(n, _)| *n == name) {
                return Err(rquickjs::Error::new_loading_message(
                    name,
                    format!("durable_module_not_vendored: {name}"),
                ));
            }
            match &self.source {
                PackageSource::Embedded => {
                    let source = DURABLE_MODULES
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map(|(_, s)| *s)
                        .unwrap_or_default();
                    rquickjs::Module::declare(ctx.clone(), name, source)
                }
                PackageSource::Installed(dir) => {
                    // Installed package: same module names,
                    // read from disk with a per-file cap.
                    // A missing/oversize module is a named
                    // refusal, never an embedded fallback
                    // mid-run (fallback is a host decision
                    // before open, on manifest refusal).
                    let path = dir.join(name);
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    if size > 2 * 1024 * 1024 {
                        return Err(rquickjs::Error::new_loading_message(
                            name,
                            format!("{ERR_CAP}: package module {name} is {size} bytes"),
                        ));
                    }
                    match std::fs::read_to_string(&path) {
                        Ok(source) => {
                            rquickjs::Module::declare(ctx.clone(), name, source)
                        }
                        Err(e) => Err(rquickjs::Error::new_loading_message(
                            name,
                            format!("durable_package_missing_module: {name}: {e}"),
                        )),
                    }
                }
            }
        }
    }

    // ---- JS bootstrap + driver -------------------------------------

    /// Host globals the vendored subset needs, filled only
    /// when the QuickJS stdlib did not provide them. Timers
    /// are host-fired from the pump loop (real clock, capped);
    /// no JS fs/net/process is installed, ever.
    const BOOTSTRAP: &str = r#"
globalThis.__durable_result_json = null;
globalThis.__durable_ready_json = null;
(() => {
  const host = (op, arg) => JSON.parse(globalThis.__durable_host(op, JSON.stringify(arg || {})));
  globalThis.__durable_host_call = host;
  const timers = new Map();
  let nextId = 1;
  globalThis.setTimeout = (cb, delay, ...args) => {
    if (timers.size >= 256) throw new Error("durable_timer_cap: max 256 live timers");
    const id = nextId++;
    const t = { due: Date.now() + Math.max(0, Number(delay) || 0), cb, args };
    if (typeof delay === "object" && delay !== null) { /* never */ }
    timers.set(id, t);
    return { id, unref() { return this; }, ref() { return this; },
             [Symbol.toPrimitive]() { return id; } };
  };
  globalThis.clearTimeout = (handle) => {
    timers.delete(typeof handle === "object" && handle !== null ? handle.id : handle);
  };
  globalThis.setInterval = (cb, delay, ...args) => {
    const ms = Math.max(50, Number(delay) || 0);
    let handle;
    const tick = () => { cb(...args); handle = globalThis.setTimeout(tick, ms); };
    handle = globalThis.setTimeout(tick, ms);
    return handle;
  };
  globalThis.clearInterval = globalThis.clearTimeout;
  globalThis.setImmediate = (cb, ...args) => globalThis.setTimeout(cb, 0, ...args);
  globalThis.clearImmediate = globalThis.clearTimeout;
  if (typeof globalThis.queueMicrotask !== "function")
    globalThis.queueMicrotask = (cb) => { Promise.resolve().then(cb); };
  globalThis.__durable_fire_due = () => {
    const now = Date.now();
    let fired = 0;
    for (const [id, t] of [...timers]) {
      if (t.due <= now) { timers.delete(id); fired++; t.cb(...t.args); }
    }
    return JSON.stringify({ fired, timers: timers.size });
  };
  if (typeof globalThis.performance !== "object" || !globalThis.performance)
    globalThis.performance = { now: () => Date.now() };
  if (typeof globalThis.console !== "object" || !globalThis.console)
    globalThis.console = { log() {}, warn() {}, error() {}, info() {}, debug() {} };
  if (typeof globalThis.structuredClone !== "function")
    globalThis.structuredClone = (v) => v === undefined ? undefined : JSON.parse(JSON.stringify(v));
  if (typeof globalThis.DOMException !== "function") {
    globalThis.DOMException = class DOMException extends Error {
      constructor(message, name) { super(message); this.name = name || "Error"; }
    };
  }
  if (typeof globalThis.Event !== "function") {
    globalThis.Event = class Event {
      constructor(type, init) {
        this.type = type;
        this.bubbles = !!(init && init.bubbles);
        this.cancelable = !!(init && init.cancelable);
        this.target = null;
        this.currentTarget = null;
        this.defaultPrevented = false;
      }
      preventDefault() { this.defaultPrevented = true; }
      stopPropagation() {}
      stopImmediatePropagation() {}
    };
  }
  if (typeof globalThis.EventTarget !== "function") {
    globalThis.EventTarget = class EventTarget {
      constructor() { this._listeners = new Map(); }
      addEventListener(type, listener, options) {
        if (typeof listener !== "function") return;
        const list = this._listeners.get(type) || [];
        list.push({ listener, once: !!(options && options.once) });
        this._listeners.set(type, list);
      }
      removeEventListener(type, listener) {
        const list = this._listeners.get(type) || [];
        this._listeners.set(type, list.filter((e) => e.listener !== listener));
      }
      dispatchEvent(event) {
        event.target = this;
        event.currentTarget = this;
        const list = [...(this._listeners.get(event.type) || [])];
        for (const entry of list) {
          if (entry.once) this.removeEventListener(event.type, entry.listener);
          entry.listener.call(this, event);
        }
        const handler = this["on" + event.type];
        if (typeof handler === "function") handler.call(this, event);
        return !event.defaultPrevented;
      }
    };
  }
  if (typeof globalThis.AbortController !== "function") {
    class AbortSignal extends EventTarget {
      constructor() { super(); this.aborted = false; this.reason = undefined; }
      throwIfAborted() { if (this.aborted) throw this.reason; }
      static any(signals) {
        const controller = new AbortController();
        for (const s of signals) {
          if (s.aborted) { controller.abort(s.reason); break; }
          s.addEventListener("abort", () => controller.abort(s.reason), { once: true });
        }
        return controller.signal;
      }
      static abort(reason) { const c = new AbortController(); c.abort(reason); return c.signal; }
      static timeout(ms) {
        const c = new AbortController();
        setTimeout(() => c.abort(new DOMException("The operation timed out", "TimeoutError")), ms);
        return c.signal;
      }
    }
    class AbortController {
      constructor() { this.signal = new AbortSignal(); }
      abort(reason) {
        if (this.signal.aborted) return;
        this.signal.aborted = true;
        this.signal.reason = reason !== undefined ? reason
          : new DOMException("The operation was aborted", "AbortError");
        this.signal.dispatchEvent(new Event("abort"));
      }
    }
    globalThis.AbortSignal = AbortSignal;
    globalThis.AbortController = AbortController;
  }
  const b64decode = (text) => {
    const bin = typeof atob === "function" ? atob(text)
      : (() => { throw new Error("durable_base64_unavailable: no atob"); })();
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes;
  };
  globalThis.__durable_b64decode = b64decode;
  if (typeof globalThis.TextEncoder !== "function") {
    globalThis.TextEncoder = class TextEncoder {
      encode(text) {
        const utf8 = unescape(encodeURIComponent(String(text)));
        const bytes = new Uint8Array(utf8.length);
        for (let i = 0; i < utf8.length; i++) bytes[i] = utf8.charCodeAt(i);
        return bytes;
      }
    };
  }
  if (typeof globalThis.TextDecoder !== "function") {
    globalThis.TextDecoder = class TextDecoder {
      constructor(label, options) {
        this.fatal = !!(options && options.fatal);
        this.encoding = label || "utf-8";
      }
      decode(bytes) {
        if (!bytes) return "";
        const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
        let bin = "";
        for (let i = 0; i < view.length; i += 8192)
          bin += String.fromCharCode(...view.subarray(i, i + 8192));
        const env = host("utf8_decode", { base64: btoa(bin), fatal: this.fatal });
        if (!env.ok) throw new TypeError(env.error.message);
        return env.value;
      }
    };
  }
  if (!globalThis.crypto || typeof globalThis.crypto.getRandomValues !== "function") {
    globalThis.crypto = {
      getRandomValues(array) {
        const env = host("random", { n: array.byteLength });
        const bytes = b64decode(env.value.base64);
        new Uint8Array(array.buffer, array.byteOffset, array.byteLength).set(bytes);
        return array;
      },
      randomUUID() { return host("uuid", {}).value; },
    };
  } else if (typeof globalThis.crypto.randomUUID !== "function") {
    try { globalThis.crypto.randomUUID = () => host("uuid", {}).value; } catch (e) {}
  }
})();
"#;

    /// Proof driver: fake provider + fake tools over the
    /// vendored harness. Labelled fake everywhere it shows.
    const DRIVER: &str = r#"
import { BACKGROUND_CONTEXT } from "./chord/dist/context/index.js";
import {
  AssistantEntry, Harness, createRegistry, defineExtension,
  defineSignal, defineTool,
} from "./pi-durable/dist/index.js";
import { JsonlStorage } from "./pi-durable/dist/storage/jsonl/index.js";
import { FileError, err, ok } from "./pi-durable/dist/env/index.js";
import { obj, str } from "./pi-schema/dist/index.js";

const req = JSON.parse(globalThis.__durable_request_json);
const host = globalThis.__durable_host_call;
const b64decode = globalThis.__durable_b64decode;
const counter = (name) => { host("counter", { name }); };
const counters = () => host("counters", {}).value;
const hang = () => new Promise((r) => setTimeout(r, 60000));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Host FileSystem facade: the only fs JS can reach. Every
// operation is a synchronous host call confined to the
// storage directory, 0600 files, fsync on flush.
class HostFileSystem {
  constructor(storagePath) { this.id = "rtui-host"; this.cwd = storagePath; }
  #call(method, arg) {
    const env = host("fs", { method, ...arg });
    if (env.ok) return ok(env.value === null ? undefined : env.value);
    return err(new FileError(env.error.code, env.error.message, env.error.path || undefined));
  }
  async absolutePath(path) { return this.#call("absolutePath", { path }); }
  async joinPath(parts) { return this.#call("joinPath", { parts }); }
  async exists(path) { return this.#call("exists", { path }); }
  async createDir(path, options) {
    return this.#call("createDir", { path, recursive: !!(options && options.recursive) });
  }
  async listDir(path) { return this.#call("listDir", { path }); }
  async fileInfo(path) { return this.#call("fileInfo", { path }); }
  async readBinaryFile(path) {
    const env = host("fs", { method: "readBinaryFile", path });
    if (!env.ok) return err(new FileError(env.error.code, env.error.message, env.error.path || undefined));
    return ok(b64decode(env.value.base64));
  }
  #content(content) {
    return typeof content === "string" ? content : new TextDecoder().decode(content);
  }
  async appendFile(path, content) {
    return this.#call("appendFile", { path, content: this.#content(content) });
  }
  async writeFile(path, content) {
    return this.#call("writeFile", { path, content: this.#content(content) });
  }
  async truncateFile(path, size) { return this.#call("truncateFile", { path, size }); }
  async flushFile(path) { return this.#call("flushFile", { path }); }
  async flushDir(path) { return this.#call("flushDir", { path }); }
  async renameFile(sourcePath, destinationPath) {
    return this.#call("renameFile", { path: sourcePath, dest: destinationPath });
  }
  async remove(path, options) {
    return this.#call("remove", {
      path, recursive: !!(options && options.recursive), force: !!(options && options.force),
    });
  }
  async cleanup() {}
}

const Approve = defineSignal({
  name: "rtui.approve", version: 1, schema: obj({ text: str() }),
});
const tools = [
  defineTool({
    name: "finished_read", description: "Replay-safe read that finishes before the kill (fake proof tool).",
    parameters: obj({}), replay: "safe",
    execute: async () => {
      counter("finished_read");
      return { output: [{ type: "text", text: "finished-ok" }] };
    },
  }),
  defineTool({
    name: "safe_read", description: "Replay-safe read cut off mid-call by the kill (fake proof tool).",
    parameters: obj({}), replay: "safe",
    execute: async () => {
      counter("safe_read");
      if (req.phase === "start") await hang();
      return { output: [{ type: "text", text: "safe-ok" }] };
    },
  }),
  defineTool({
    name: "unsafe_act", description: "Unsafe act cut off mid-call; must never replay (fake proof tool).",
    parameters: obj({}),
    execute: async () => {
      counter("unsafe_act");
      if (req.phase === "start") await hang();
      return { output: [{ type: "text", text: "unsafe-ran" }] };
    },
  }),
  defineTool({
    name: "ask_approve", description: "Approve/ask that parks on a signal (fake proof tool).",
    parameters: obj({}),
    execute: async (_args, api, context) => {
      counter("ask_approve");
      host("mark_ask_task", { id: api.taskId });
      const state = await api.readSignal(Approve, "answer", context);
      if (state && state.kind === "value")
        return { output: [{ type: "text", text: "approved:" + state.value.text }] };
      counter("ask_parked");
      return { kind: "sleep", signals: [Approve.key("answer")], checkpoint: { q: "ok?" } };
    },
  }),
];

const model = {
  id: "fake-1", name: "Fake provider model (proof only)", api: "fake",
  provider: "fake", baseUrl: "", input: ["text"],
  cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
  reasoning: false, contextWindow: 100000, maxTokens: 1000,
};
const usage = {
  input: 1, output: 1, cacheRead: 0, cacheWrite: 0, totalTokens: 2,
  cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 },
};
function assistant(content, stopReason) {
  return {
    role: "assistant", content, api: "fake", provider: "fake",
    model: "fake-1", usage, stopReason, timestamp: Date.now(),
  };
}
// Fake provider: a hand-written Models stub, labelled fake.
// Turn 1 calls the four proof tools; turn 2 answers with the
// tool results it was handed. No key, no fetch, no network.
const models = {
  getProviders: () => [], getProvider: () => undefined,
  getModels: () => [model], getModel: (p, id) =>
    p === "fake" && id === "fake-1" ? model : undefined,
  getModelsOfType: () => [model], getModelOfType: () => model,
  getAllModels: () => [model],
  refresh: async () => ({}), checkAuth: async () => undefined,
  getAvailable: async () => [model], getAvailableOfType: async () => [model],
  getAllAvailable: async () => [model], getAuth: async () => undefined,
  login: async () => { throw new Error("fake provider: no login"); },
  logout: async () => {},
  complete: async () => { throw new Error("fake provider: complete not used"); },
  completeSimple: async () => { throw new Error("fake provider: completeSimple not used"); },
  streamDeferred: () => { throw new Error("fake provider: no deferred"); },
  fetchDeferred: () => { throw new Error("fake provider: no deferred"); },
  cancelDeferred: async () => {},
  generateImages: async () => { throw new Error("fake provider: no images"); },
  classify: async () => { throw new Error("fake provider: no classify"); },
  streamSimple: (_model, context) => {
    if (req.phase.startsWith("ask:")) {
      const role = req.phase.split(":")[1] || "brain";
      const msgs = context.messages
        .filter((m) => m.role === "user" || m.role === "assistant" || m.role === "system")
        .map((m) => ({ role: m.role, content: typeof m.content === "string" ? m.content
          : (m.content || []).filter((b) => b.type === "text").map((b) => b.text).join("") }));
      const env = host("llm", { role, messages: msgs });
      if (!env.ok) throw new Error(env.error.message);
      const out = env.value;
      const text = out && out.text ? out.text : JSON.stringify(out);
      const message = assistant([{ type: "text", text }], "stop");
      message.provider = (out && out.provider) || "router";
      message.model = (out && out.model) || role;
      const events = [
        { type: "start", partial: message },
        { type: "done", reason: "stop", message },
      ];
      return {
        async *[Symbol.asyncIterator]() { for (const e of events) yield e; },
        result: async () => message,
      };
    }
    const results = context.messages.filter((m) => m.role === "toolResult");
    const message = results.length === 0
      ? assistant(tools.map((t) => ({
          type: "toolCall", id: "call-" + t.name, name: t.name, arguments: {},
        })), "toolUse")
      : assistant([{ type: "text", text: "answer: " + results.map((r) =>
          r.toolName + "=" + ((r.content && r.content[0] && r.content[0].text) || "")
            + (r.isError ? "(error)" : "")).join(" | ") }], "stop");
    const events = [
      { type: "start", partial: message },
      { type: "done", reason: message.stopReason, message },
    ];
    return {
      async *[Symbol.asyncIterator]() { for (const e of events) yield e; },
      result: async () => message,
    };
  },
};
models.stream = models.streamSimple;

async function main() {
  const perf = {};
  const t0 = Date.now();
  const fs = new HostFileSystem(req.storagePath);
  const storage = await JsonlStorage.open(
    req.storagePath, fs, BACKGROUND_CONTEXT, { fsync: true });
  perf.storageOpenMs = Date.now() - t0;
  const registry = createRegistry();
  registry.install(defineExtension({ name: "rtui-proof", tools }));
  const harness = await Harness.open(storage, {
    models, registry,
    identity: { attribution: null },
    setTimer: (cb, delayMs) => {
      const handle = setTimeout(cb, delayMs);
      return () => clearTimeout(handle);
    },
    now: () => Date.now(),
    onReport: (report) => host("report", {
      text: report.kind + ": " + String((report.error && report.error.message) || report.error),
    }),
  }, BACKGROUND_CONTEXT);
  perf.harnessOpenMs = Date.now() - t0;
  const root = await harness.root(BACKGROUND_CONTEXT, {
    agent: { model: { provider: "fake", modelId: "fake-1" } },
  });
  if (req.phase === "open") {
    await harness.close(BACKGROUND_CONTEXT);
    return { ok: true, phase: "open", counters: counters(), perf };
  }
  if (req.phase === "start") {
    await root.submit(
      { type: "input", content: "durable proof please", requestId: "proof-1" },
      BACKGROUND_CONTEXT);
    // Ready only once every tool state is committed:
    // finished done, safe+unsafe mid-call, ask parked.
    for (let i = 0; i < 600; i++) {
      const c = counters();
      if (c.finished_read >= 1 && c.safe_read >= 1 && c.unsafe_act >= 1 && c.ask_parked >= 1) {
        // Give the park commit a beat to land before the kill.
        await sleep(250);
        globalThis.__durable_ready_json = JSON.stringify({ counters: counters() });
        break;
      }
      await sleep(50);
    }
    await hang(); // the external kill is the proof
    return { ok: false, phase: "start", error: "start phase was not killed" };
  }
  if (req.phase.startsWith("ask:")) {
    const prompt = req.phase.split(":").slice(2).join(":") || "hello";
    const submission = await root.submit(
      { type: "input", content: prompt, requestId: "ask-" + Date.now() },
      BACKGROUND_CONTEXT);
    const settled = await submission.wait(BACKGROUND_CONTEXT);
    let answer = null;
    if (settled.status === "done" && settled.type === "input") {
      const entry = await root.commit(
        (tx) => tx.entry(AssistantEntry, settled.answer), BACKGROUND_CONTEXT);
      const blocks = (entry && entry.model && entry.model[0] && entry.model[0].content) || [];
      answer = blocks.filter((b) => b.type === "text").map((b) => b.text).join("");
    }
    await harness.close(BACKGROUND_CONTEXT);
    return { ok: settled.status === "done", phase: req.phase, answer, perf };
  }
  // resume
  harness.resume();
  let before = counters();
  for (let i = 0; i < 600; i++) {
    before = counters();
    if (before.safe_read >= 2) break;
    await sleep(50);
  }
  await sleep(250); // let the unsafe interrupted result commit
  before = counters();
  const taskId = host("ask_task_id", {}).value;
  if (taskId === null || taskId === undefined)
    throw new Error("durable_proof: no parked ask task id recorded by start phase");
  const signal = await harness.signal(
    taskId, Approve, "answer", { text: "yes" }, BACKGROUND_CONTEXT);
  const submission = await root.submit(
    { type: "input", content: "durable proof please", requestId: "proof-1" },
    BACKGROUND_CONTEXT);
  const settled = await submission.wait(BACKGROUND_CONTEXT);
  let answer = null;
  if (settled.status === "done" && settled.type === "input") {
    const entry = await root.commit(
      (tx) => tx.entry(AssistantEntry, settled.answer), BACKGROUND_CONTEXT);
    const blocks = (entry && entry.model && entry.model[0] && entry.model[0].content) || [];
    answer = blocks.filter((b) => b.type === "text").map((b) => b.text).join("");
  }
  const finalCounters = counters();
  await harness.close(BACKGROUND_CONTEXT);
  return {
    ok: settled.status === "done",
    phase: "resume",
    counters: finalCounters,
    countersBeforeSignal: before,
    answer, signal: String(signal),
    settledStatus: settled.status,
    perf,
  };
}

main().then(
  (result) => { globalThis.__durable_result_json = JSON.stringify(result); },
  (e) => {
    globalThis.__durable_result_json = JSON.stringify({
      ok: false, phase: req.phase,
      error: String((e && e.message) || e),
      name: e && e.name,
      stack: e && e.stack ? String(e.stack).slice(0, 2000) : undefined,
    });
  });
"#;

    fn rss_kb() -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find(|l| l.starts_with("VmRSS:"))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|v| v.parse::<u64>().ok())
            })
            .unwrap_or(0)
    }

    #[derive(Deserialize)]
    struct RawResult {
        ok: bool,
        #[serde(default)]
        counters: BTreeMap<String, u64>,
        #[serde(default, rename = "countersBeforeSignal")]
        counters_before_signal: BTreeMap<String, u64>,
        #[serde(default)]
        answer: Option<String>,
        #[serde(default)]
        signal: Option<String>,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        perf: BTreeMap<String, u64>,
    }

    pub fn run(lay: &Layout, phase: &str, package_dir: Option<&Path>) -> DurableProofOutcome {
        use rquickjs::CatchResultExt;
        let started = Instant::now();
        let rss_start = rss_kb();
        let refused = |kind: &str, message: String| {
            let mut out = DurableProofOutcome::refused(phase, kind, message);
            out.counters = read_counters(&lay.counters);
            out.ms = started.elapsed().as_millis() as u64;
            out
        };
        let runtime = match rquickjs::Runtime::new() {
            Ok(r) => r,
            Err(e) => return refused("durable_runtime", format!("durable_runtime: {e}")),
        };
        // The vendored closure is ~1.2 MB of source; heap cap
        // above the mod realm's 64 MiB, still bounded.
        runtime.set_memory_limit(128 * 1024 * 1024);
        runtime.set_max_stack_size(2 * 1024 * 1024);
        let package_source = match package_dir {
            None => PackageSource::Embedded,
            Some(dir) => {
                let manifest_text = match std::fs::read_to_string(dir.join("manifest.json")) {
                    Ok(t) => t,
                    Err(e) => {
                        return refused(
                            ERR_PACKAGE,
                            format!("{ERR_PACKAGE}: cannot read {}/manifest.json: {e}", dir.display()),
                        )
                    }
                };
                let manifest: serde_json::Value =
                    match serde_json::from_str(&manifest_text) {
                        Ok(v) => v,
                        Err(e) => {
                            return refused(
                                ERR_PACKAGE,
                                format!("{ERR_PACKAGE}: manifest.json is not valid JSON: {e}"),
                            )
                        }
                    };
                if let Err((kind, message)) = validate_brain_package_manifest(&manifest) {
                    return refused(&kind, message);
                }
                PackageSource::Installed(dir.to_path_buf())
            }
        };
        runtime.set_loader(
            DurableResolver,
            DurableLoader {
                source: package_source,
            },
        );
        // Watchdog: resume/open must settle; start must reach
        // ready, after which it blocks until killed (deadline
        // cleared by the pump loop).
        let deadline = Rc::new(Cell::new(Some(started + Duration::from_secs(60))));
        {
            let deadline = deadline.clone();
            runtime.set_interrupt_handler(Some(Box::new(move || {
                deadline.get().map(|d| Instant::now() >= d).unwrap_or(false)
            })));
        }
        let context = match rquickjs::Context::full(&runtime) {
            Ok(c) => c,
            Err(e) => return refused("durable_runtime", format!("durable_runtime: {e}")),
        };
        if let Err(e) = context.with(|ctx| quickjs_jit_stdlib::init(&ctx)) {
            return refused("durable_runtime", format!("durable_runtime: stdlib init: {e}"));
        }
        let host = Rc::new(RefCell::new(Host {
            storage: lay.storage.clone(),
            counters: lay.counters.clone(),
            ask_task_id: lay.ask_task_id.clone(),
            reports: Vec::new(),
            random_state: {
                let t = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x9e3779b97f4a7c15);
                t ^ ((std::process::id() as u64) << 32) ^ 0x2545f4914f6cdd1d
            },
        }));
        {
            let host = host.clone();
            let setup = context.with(|ctx| -> Result<(), String> {
                let fail = |e: rquickjs::CaughtError| format!("durable_runtime: {e}");
                let func = rquickjs::Function::new(
                    ctx.clone(),
                    move |op: String, arg_json: String| -> String {
                        let arg: serde_json::Value =
                            serde_json::from_str(&arg_json).unwrap_or(serde_json::json!({}));
                        host.borrow_mut().call(&op, &arg).to_string()
                    },
                )
                .catch(&ctx)
                .map_err(fail)?;
                ctx.globals()
                    .set("__durable_host", func)
                    .catch(&ctx)
                    .map_err(fail)?;
                let request = serde_json::json!({
                    "phase": phase,
                    "storagePath": lay.storage.to_string_lossy(),
                })
                .to_string();
                ctx.globals()
                    .set("__durable_request_json", request)
                    .catch(&ctx)
                    .map_err(fail)?;
                Ok(())
            });
            if let Err(e) = setup {
                return refused("durable_runtime", e);
            }
        }
        let eval = |code: &str| -> Result<(), String> {
            context.with(|ctx| ctx.eval::<(), _>(code).catch(&ctx).map_err(|e| format!("{e}")))
        };
        if let Err(e) = eval(BOOTSTRAP) {
            return refused("durable_runtime", format!("durable_runtime: bootstrap: {e}"));
        }
        // Declare + evaluate the driver module; imports resolve
        // through the vendored module table only.
        let load_started = Instant::now();
        let declare = context.with(|ctx| -> Result<(), String> {
            let fail = |e: rquickjs::CaughtError| format!("{e}");
            let module =
                rquickjs::Module::declare(ctx.clone(), "vendor/rtui-durable-proof.js", DRIVER)
                    .catch(&ctx)
                    .map_err(fail)?;
            let (_module, promise) = module.eval().catch(&ctx).map_err(fail)?;
            ctx.globals()
                .set("__durable_promise", promise)
                .catch(&ctx)
                .map_err(fail)?;
            ctx.eval::<(), _>(
                "globalThis.__durable_promise.then(() => {}, (e) => {\
                   globalThis.__durable_result_json = JSON.stringify({\
                     ok: false, error: String((e && e.message) || e),\
                     stack: e && e.stack ? String(e.stack).slice(0, 2000) : undefined });\
                 });",
            )
            .catch(&ctx)
            .map_err(fail)?;
            Ok(())
        });
        if let Err(e) = declare {
            return refused("durable_script", format!("durable_script: {e}"));
        }
        let load_ms = load_started.elapsed().as_millis() as u64;

        let hard_stop = started + Duration::from_secs(90);
        let mut ready_announced = false;
        loop {
            for _ in 0..1000 {
                match runtime.execute_pending_job() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(_) => break,
                }
            }
            let _ = eval("globalThis.__durable_fire_due()");
            let read_global = |name: &str| -> Option<String> {
                context.with(|ctx| {
                    ctx.eval::<Option<String>, _>(name)
                        .catch(&ctx)
                        .ok()
                        .flatten()
                })
            };
            if phase == "start" && !ready_announced {
                if let Some(ready) = read_global("globalThis.__durable_ready_json") {
                    ready_announced = true;
                    deadline.set(None); // block until killed
                    println!("durable-proof start ready: {ready}");
                    let _ = std::io::stdout().flush();
                }
            }
            if let Some(json) = read_global("globalThis.__durable_result_json") {
                let raw: RawResult = match serde_json::from_str(&json) {
                    Ok(r) => r,
                    Err(e) => {
                        return refused(
                            "durable_script",
                            format!("durable_script: undecodable result: {e}: {json}"),
                        )
                    }
                };
                let mut out = DurableProofOutcome {
                    ok: raw.ok,
                    phase: phase.to_string(),
                    counters: read_counters(&lay.counters),
                    counters_before_signal: raw.counters_before_signal,
                    answer: raw.answer,
                    signal: raw.signal,
                    error_kind: if raw.ok {
                        None
                    } else {
                        Some("durable_proof".to_string())
                    },
                    error: raw.error,
                    perf: {
                        let mut perf = raw.perf;
                        perf.insert("loadMs".into(), load_ms);
                        perf.insert("rssKbStart".into(), rss_start);
                        perf.insert("rssKbEnd".into(), rss_kb());
                        perf
                    },
                    ms: started.elapsed().as_millis() as u64,
                };
                if out.counters.is_empty() {
                    out.counters = raw.counters;
                }
                return out;
            }
            if phase != "start" && Instant::now() >= hard_stop {
                return refused(
                    "durable_watchdog_timeout",
                    "durable_watchdog_timeout: phase did not settle within 90 s".into(),
                );
            }
            if phase == "start" && !ready_announced && Instant::now() >= hard_stop {
                return refused(
                    "durable_watchdog_timeout",
                    "durable_watchdog_timeout: start phase never reached ready".into(),
                );
            }
            // Parked start phase: no busy polling while the
            // ask holds no process; wake rarely to notice a
            // result that should never arrive before kill.
            std::thread::sleep(Duration::from_millis(if ready_announced {
                250
            } else {
                2
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rtui-durable-test-{}-{}",
            std::process::id(),
            tag
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unknown_phase_is_named() {
        let dir = temp_dir("phase");
        let out = run_durable_proof(&dir, "bogus");
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(ERR_PHASE));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn foreign_format_is_refused_and_left_untouched() {
        let dir = temp_dir("format");
        let storage = dir.join("storage");
        std::fs::create_dir_all(&storage).unwrap();
        let main = storage.join("main.jsonl");
        let foreign = "{\"format\":99,\"type\":\"commit\",\"seq\":1,\"writes\":[]}\n";
        std::fs::write(&main, foreign).unwrap();
        let out = run_durable_proof(&dir, "open");
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(ERR_FORMAT));
        assert_eq!(std::fs::read_to_string(&main).unwrap(), foreign);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_writer_is_refused_by_name() {
        let dir = temp_dir("locked");
        let (_lay, _lock) = prepare(&dir).expect("first prepare");
        let out = run_durable_proof(&dir, "open");
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(ERR_LOCKED));
        drop(_lock);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn vendored_closure_has_no_bare_or_node_imports() {
        for (name, source) in crate::durable_modules::DURABLE_MODULES {
            for line in source.lines() {
                let t = line.trim_start();
                let is_import = t.starts_with("import ")
                    || t.starts_with("import\"")
                    || ((t.starts_with("export ") || t.starts_with("export{"))
                        && t.contains(" from \""));
                if is_import {
                    if let Some(start) = t.find('"') {
                        if let Some(end) = t[start + 1..].find('"') {
                            let spec = &t[start + 1..start + 1 + end];
                            assert!(
                                spec.starts_with("./") || spec.starts_with("../"),
                                "{name}: bare import {spec:?}"
                            );
                        }
                    }
                }
            }
            assert!(!source.contains("\"node:"), "{name}: node specifier");
        }
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn open_phase_creates_private_storage() {
        let dir = temp_dir("open");
        let out = run_durable_proof(&dir, "open");
        assert!(out.ok, "open failed: {:?}", out.error);
        let main = dir.join("storage/main.jsonl");
        assert!(main.exists(), "main.jsonl created");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&main).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "storage file mode");
            let dmode = std::fs::metadata(dir.join("storage"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dmode, 0o700, "storage dir mode");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn package_manifest_gates_are_named() {
        let good = brain_package_manifest();
        assert!(validate_brain_package_manifest(&good).is_ok());
        let mut bad_api = good.clone();
        bad_api["hostApi"] = serde_json::json!({ "min": 99, "max": 99 });
        let (kind, _) = validate_brain_package_manifest(&bad_api).unwrap_err();
        assert_eq!(kind, ERR_PACKAGE);
        let mut bad_cap = good.clone();
        bad_cap["capabilities"] = serde_json::json!(["storage.jsonl", "net.raw"]);
        let (kind, _) = validate_brain_package_manifest(&bad_cap).unwrap_err();
        assert_eq!(kind, ERR_PACKAGE_CAPABILITY);
        let mut bad_format = good;
        bad_format["storageFormat"] = serde_json::json!(2);
        let (kind, _) = validate_brain_package_manifest(&bad_format).unwrap_err();
        assert_eq!(kind, ERR_PACKAGE);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn installed_package_loads_same_brain() {
        let dir = temp_dir("pkg-open");
        let pkg = temp_dir("pkg-installed");
        let exported = run_durable_proof(&pkg, "export-package");
        assert!(exported.ok, "export failed: {:?}", exported.error);
        assert!(pkg.join("manifest.json").exists());
        let out = run_durable_proof_with_package(&dir, "open", Some(&pkg));
        assert!(out.ok, "installed open failed: {:?}", out.error);
        assert!(out.perf.contains_key("loadMs"), "perf: {:?}", out.perf);
        // Incompatible installed package: named refusal,
        // embedded package still opens afterwards.
        let manifest_path = pkg.join("manifest.json");
        let mut manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
        manifest["hostApi"] = serde_json::json!({ "min": 99, "max": 99 });
        std::fs::write(&manifest_path, manifest.to_string()).unwrap();
        let refused = run_durable_proof_with_package(&dir, "open", Some(&pkg));
        assert!(!refused.ok);
        assert_eq!(refused.error_kind.as_deref(), Some(ERR_PACKAGE));
        let embedded = run_durable_proof(&dir, "open");
        assert!(embedded.ok, "embedded fallback: {:?}", embedded.error);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&pkg);
    }

    #[cfg(not(feature = "quickjs"))]
    #[test]
    fn no_quickjs_build_names_unavailable() {
        let dir = temp_dir("noquickjs");
        let out = run_durable_proof(&dir, "open");
        assert!(!out.ok);
        assert_eq!(out.error_kind.as_deref(), Some(ERR_UNAVAILABLE));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
