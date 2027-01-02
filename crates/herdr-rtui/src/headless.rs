//! Headless protocol v1 (refs #617, commands refs #626).
//!
//! `herdr-rtui --headless` serves frontends (a VS Code
//! extension first) over an owner-only (`0600`) Unix socket,
//! one JSON object per line: `hello` + full `snapshot` +
//! pushed `snapshot.invalidated` / `notify` events, plus
//! commands — per-frontend `focus` / `space`, `ask` (to a
//! pane or the space's master agent), `send` (text / file /
//! selection payloads), one-writer `handover`,
//! `open-terminal`, and universal mods (refs #673 slice A):
//! snapshot `mods[]` (badge/state/commands from the backend
//! config catalog) + `mod` open. Runtime `setBadge` state
//! lives in a TUI process, so headless badge is declared /
//! warning state only — never invented; sharing the live
//! badge is slice B backend-host work. Panel mods are
//! fed live `HerdrData` and ticked in the background
//! (refs #686 slice 0), pushing `panel.changed` only
//! on actual tree/badge change. Async host requests
//! (`herdr.hc`/`exec`/`llmComplete`/`worktree`/`bundle`)
//! run on the same bounded dispatcher + executors as
//! the TUI dock (refs #686 async slice), delivered on
//! the panel host thread, then pushed as
//! `panel.changed`. An unknown verb is an error, never
//! silently ignored. The TUI is not a protocol client; it
//! keeps its direct hc path. Focus/space are per-connection
//! frontend state, never shared between frontends; handover
//! is the one global: at most one frontend holds typing
//! ownership of one pane, and `send` to that pane from
//! anyone else is blocked (`ask` stays allowed).
//!
//! Honesty rules, same as the rest of rtui: data comes from
//! a real hc snapshot (`hc::snapshot_with`), never demo
//! data. When no hc answers the server keeps serving with
//! `live:false` and empty machines/spaces/panes, and picks
//! hc up when it appears (slow poll + the hc events feed).
//! Headless never auto-launches hc. Remote access is not
//! this socket exposed: same-machine only. Windows has no
//! transport yet (named pipe later, UNVERIFIED).
//!
//! Principle: Honesty (primary), Input (secondary), Agent communication (secondary).
//! Class: generic-adoptable.
//! Boundary: owner-only same-machine socket serving real hc snapshots, never demo; unknown verbs error, handover is one-writer, remote access is not this socket exposed.
//! Stock upstream: degrades honestly — no hc means live:false with empty state, never auto-launch; Windows transport UNVERIFIED.

use crate::hc;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Wire protocol version spoken by this build.
pub const PROTOCOL_VERSION: u64 = 1;
/// One request line cap; overlong closes that client only.
#[cfg_attr(not(unix), allow(dead_code))]
// 2MiB: a 1MiB published HTML page (refs #782) plus
// JSON escaping must fit one publish line.
const LINE_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Clone)]
pub struct HeadlessOpts {
    /// Explicit `--headless-socket` path; None = default
    /// per-session path (see `default_socket_path`).
    pub socket: Option<PathBuf>,
    /// hc socket override (`--socket` / config), if any.
    pub hc_socket: Option<PathBuf>,
    /// hc session (`--session` / config / $HC_SESSION).
    pub session: Option<String>,
    pub known_agents: Vec<String>,
    /// hc binary override (`--hc-path` / config), for
    /// `open-terminal` spawns.
    pub hc_path: Option<PathBuf>,
    /// Settings "core" value, for hc binary discovery on
    /// `open-terminal` spawns.
    pub core: Option<String>,
    /// Universal mod catalog (refs #673 slice A), built
    /// from config at startup: bundled/installed mods plus
    /// pinned/dir-triggered state. Static for the server's
    /// life; a config change needs a headless restart.
    pub mods: Vec<ModEntry>,
    /// Config for project-mod discovery (refs #686):
    /// `.herdr-mods/` entries join the catalog from live
    /// pane cwds, trust-gated. None in tests / disabled.
    pub project_cfg: Option<crate::config::Config>,
    /// CLI overrides the daemon config was loaded with
    /// (refs #787 slice 2): the Global tab reloads with
    /// exactly these after a settings.json write, so a
    /// CLI-won value stays CLI and named.
    pub config_overrides: crate::config::Overrides,
    /// Static `HerdrData` fields for panel mods (refs
    /// #686 slice 0): home/config roots/prefix/help built
    /// from config at startup; live terminals/machines/
    /// workdir are filled per hc snapshot by
    /// `panel_herdr_data`. Default in tests.
    pub panel_data: ratatui_shell::HerdrData,
    /// Host worktree root for panel `herdr.worktree`
    /// (refs #686 async): settings-derived, never
    /// mod-supplied; empty = unconfigured (named error).
    pub worktree_root: PathBuf,
    /// herdr-cm config path for panel
    /// `herdr.llmComplete`: providers/budgets +
    /// `api_key_env` names only; key values never enter
    /// mod JS or the wire.
    pub llm_config_path: PathBuf,
    /// Internal web dashboard settings (refs #782): the
    /// daemon is the brain and serves the web face.
    pub web: crate::config::WebSettings,
    /// Build version for the daemon handshake: a TUI from
    /// a newer build names a stale daemon instead of
    /// silently using it.
    pub version: String,
    /// Desktop HUD mode (refs #811, auto-on default
    /// refs #839): Auto tries the HUD in
    /// desktop-feature builds, On is explicit
    /// `--desktop`, Off is `--no-desktop`.
    pub desktop: crate::desktop::DesktopMode,
}

/// One universal mod on the wire (refs #673 slice A).
/// `badge` is real declared/warning state only: `"!"`
/// when the manifest is broken, the entry file is
/// missing, or a pinned/dir mod is not installed; else
/// null. A running mod's live `setBadge` text lives in
/// its TUI process and headless cannot see it yet
/// (slice B), so it is never guessed here. `state`
/// names config truth: source (`bundled`/`installed`),
/// `pinned`, `pinned-active` (remembered dock state),
/// `dir-triggered`. Whether a mod is running in some
/// TUI is unknown to headless and is not claimed.
/// `commands` is `["open"]` when the mod can really be
/// opened, else empty with `error` naming why.
#[derive(Debug, Clone, PartialEq)]
pub struct ModEntry {
    pub name: String,
    pub label: String,
    pub icon: Option<String>,
    pub ascii: Option<String>,
    pub source: String,
    pub badge: Option<String>,
    pub state: Vec<String>,
    pub commands: Vec<String>,
    pub error: Option<String>,
    /// Project-mod trust (refs #686):
    /// trusted/untrusted/denied/changed; null otherwise.
    pub trust: Option<String>,
    /// Project directory for project mods; null else.
    pub dir: Option<String>,
    /// Entry file for the panel host (refs #673 B1);
    /// internal, never on the wire.
    pub path: Option<PathBuf>,
    /// Static universal verdict (refs #772): computed
    /// by scanning source at catalog build, no mod code
    /// runs. Project mods verdict from the same static
    /// read before trust; `trust` still gates execution
    /// and is shown first by frontends.
    pub verdict: crate::verdict::StaticVerdict,
}

impl ModEntry {
    /// Backend panel instance identity: project mods
    /// from different dirs never share an instance.
    pub fn panel_key(&self) -> String {
        match &self.dir {
            Some(dir) => format!("{}\0{dir}", self.name),
            None => self.name.clone(),
        }
    }
    pub fn to_value(&self) -> Value {
        json!({
            "name": self.name,
            "label": self.label,
            "icon": self.icon,
            "ascii": self.ascii,
            "source": self.source,
            "badge": self.badge,
            "state": self.state,
            "commands": self.commands,
            "error": self.error,
            "trust": self.trust,
            "dir": self.dir,
            "verdict": self.verdict.to_value(),
        })
    }
}

/// Build the universal mod catalog from loaded config
/// (refs #673 slice A): every bundled/installed mod,
/// annotated with pinned / pinned-active / dir-triggered
/// state, plus pinned or dir mods that are not installed
/// where config can see (badge `"!"`, no commands, error
/// named — the same honesty as the TUI buttons).
pub fn mod_catalog(cfg: &crate::config::Config) -> Vec<ModEntry> {
    let pinned_active = cfg
        .pinned_state
        .as_ref()
        .and_then(|s| s.active.as_deref());
    let mut out: Vec<ModEntry> = Vec::new();
    for m in &cfg.mods {
        if out.iter().any(|e| e.name == m.name) {
            continue;
        }
        let mut state = vec![m.source.label().to_string()];
        if cfg.pinned_mods.iter().any(|p| p.name == m.name)
            || cfg.pinned_overflow.iter().any(|n| n == &m.name)
        {
            state.push("pinned".into());
        }
        if pinned_active == Some(m.name.as_str()) {
            state.push("pinned-active".into());
        }
        if cfg.dir_mods.iter().any(|d| d.name == m.name) {
            state.push("dir-triggered".into());
        }
        let error = match (&m.manifest_error, &m.main) {
            (Some(e), _) => Some(e.clone()),
            (None, None) => {
                Some("no mod.js/main.js entry file".into())
            }
            (None, Some(_)) => None,
        };
        out.push(ModEntry {
            label: m
                .label
                .clone()
                .or_else(|| m.title.clone())
                .unwrap_or_else(|| m.name.clone()),
            name: m.name.clone(),
            icon: m.icon.clone(),
            ascii: m.ascii.clone(),
            source: m.source.label().into(),
            badge: error.as_ref().map(|_| "!".to_string()),
            state,
            commands: if error.is_none() {
                vec!["open".into(), "panel".into()]
            } else {
                Vec::new()
            },
            trust: None,
            dir: None,
            path: m.main.clone(),
            verdict: crate::verdict::static_verdict_for_dir(&m.dir),
            error,
        });
    }
    for p in &cfg.pinned_mods {
        if out.iter().any(|e| e.name == p.name) {
            continue;
        }
        let missing = p.path.as_ref().is_none_or(|path| !path.exists());
        let mut state = vec!["pinned".to_string()];
        if pinned_active == Some(p.name.as_str()) {
            state.push("pinned-active".into());
        }
        out.push(ModEntry {
            label: p.display_label().to_string(),
            name: p.name.clone(),
            icon: p.icon.clone(),
            ascii: p.ascii.clone(),
            source: "pinned".into(),
            badge: missing.then(|| "!".to_string()),
            state,
            commands: if missing {
                Vec::new()
            } else {
                vec!["open".into(), "panel".into()]
            },
            trust: None,
            dir: None,
            verdict: match &p.path {
                Some(path) => {
                    crate::verdict::static_verdict_for_entry(path)
                }
                None => crate::verdict::StaticVerdict::none(
                    "no verdict: pinned mod not installed".into(),
                ),
            },
            path: p.path.clone(),
            error: missing.then(|| {
                "pinned mod not installed where headless can see".into()
            }),
        });
    }
    for d in &cfg.dir_mods {
        if out.iter().any(|e| e.name == d.name) {
            continue;
        }
        let missing = d.missing();
        out.push(ModEntry {
            label: d.display_label().to_string(),
            name: d.name.clone(),
            icon: d.icon.clone(),
            ascii: d.ascii.clone(),
            source: "dir".into(),
            badge: missing.then(|| "!".to_string()),
            state: vec!["dir-triggered".into()],
            commands: if missing {
                Vec::new()
            } else {
                vec!["open".into(), "panel".into()]
            },
            trust: None,
            dir: None,
            verdict: match &d.path {
                Some(path) => {
                    crate::verdict::static_verdict_for_entry(path)
                }
                None => crate::verdict::StaticVerdict::none(
                    "no verdict: dir mod not installed".into(),
                ),
            },
            path: d.path.clone(),
            error: missing.then(|| {
                "dir mod not installed where headless can see".into()
            }),
        });
    }
    out
}


/// Project-mod catalog entries (refs #686): discover
/// `.herdr-mods/` from live pane cwds (nearest ancestor
/// wins, same walk as the TUI, refs #582), one entry per
/// project dir + identity. Manifests are data only —
/// discovery runs no mod code (FIFO-safe capped reads in
/// config.rs), labels are control-stripped, and commands
/// exist only when trusted with no error; the entry path
/// is withheld until then so no host can run it early.
/// Trust stays a TUI decision (no frontend prompt verb):
/// untrusted/changed/denied errors name that honestly.
pub fn project_entries(
    cfg: &crate::config::Config,
    cwds: &[String],
) -> Vec<ModEntry> {
    use crate::config::{clean_display_text, ProjectTrust};
    let clean = |v: &str| -> String {
        clean_display_text(v).trim().chars().take(64).collect()
    };
    let mut out: Vec<ModEntry> = Vec::new();
    let mut seen_cwd: Vec<&str> = Vec::new();
    for cwd in cwds {
        if seen_cwd.contains(&cwd.as_str()) {
            continue;
        }
        seen_cwd.push(cwd);
        let found = cfg.project_mods_for(cwd);
        let Some(project_dir) = found.project_dir.clone() else {
            continue;
        };
        let dir_label =
            clean_display_text(&project_dir.display().to_string());
        if let Some(error) = &found.error {
            let name = ".herdr-mods".to_string();
            if !out.iter().any(|e| {
                e.name == name && e.dir.as_deref() == Some(&dir_label)
            }) {
                out.push(ModEntry {
                    label: name.clone(),
                    name,
                    icon: None,
                    ascii: None,
                    source: "project".into(),
                    badge: Some("!".into()),
                    state: vec!["project".into(), "refused".into()],
                    commands: Vec::new(),
                    error: Some(clean_display_text(error)),
                    trust: Some("untrusted".into()),
                    dir: Some(dir_label.clone()),
                    path: None,
                    verdict: crate::verdict::StaticVerdict::none(
                        "no verdict: project mod discovery refused".into(),
                    ),
                });
            }
            continue;
        }
        for m in &found.mods {
            let name = clean(&m.identity());
            if out.iter().any(|e| {
                e.name == name && e.dir.as_deref() == Some(&dir_label)
            }) {
                continue;
            }
            let trust = if m.changed {
                "changed"
            } else {
                m.trust.label()
            };
            let trusted =
                m.trust == ProjectTrust::Allowed && !m.changed;
            let error = match (&m.error, trusted, m.changed, m.trust) {
                (Some(e), _, _, _) => {
                    Some(clean_display_text(e))
                }
                (None, true, _, _) => None,
                (None, _, true, _) => Some(
                    "project mod changed since the trust decision; \
                     trust it again in the TUI first \
                     (mods are not sandboxed)"
                        .into(),
                ),
                (None, _, _, ProjectTrust::Denied) => Some(
                    "project mod trust denied; revoke the denial \
                     in the TUI first"
                        .into(),
                ),
                (None, _, _, _) => Some(
                    "project mod not trusted yet; trust it in \
                     the TUI first (mods are not sandboxed)"
                        .into(),
                ),
            };
            let openable = trusted && error.is_none();
            out.push(ModEntry {
                label: clean(&m.display_label()),
                name,
                icon: m.icon.as_deref().map(clean),
                ascii: m.ascii.as_deref().map(clean),
                source: "project".into(),
                badge: (!openable).then(|| "!".to_string()),
                state: vec!["project".into(), trust.into()],
                commands: if openable {
                    vec!["open".into(), "panel".into()]
                } else {
                    Vec::new()
                },
                error,
                trust: Some(trust.into()),
                dir: Some(dir_label.clone()),
                // Withheld until trusted: no code path
                // reaches a host before the trust gate.
                path: openable.then(|| m.entry.clone()).flatten(),
                // Static read only (refs #772): the
                // verdict scans source as data before
                // trust; trust above still gates runs.
                verdict: crate::verdict::static_verdict_for_dir(&m.dir),
            });
        }
    }
    out
}


/// Cheap project-mod change stamp (refs #686): stat
/// (mtime+len) of `.herdr-mods/*` entries under pane-cwd
/// ancestors, so editing a project mod refreshes the
/// snapshot catalog to `changed` on the next poll —
/// hashing still runs only when this stamp moves.
pub fn project_stamp(cwds: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for cwd in cwds {
        let mut dir = Some(std::path::Path::new(cwd));
        while let Some(d) = dir {
            let candidate = d.join(".herdr-mods");
            if candidate.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&candidate) {
                    let mut rows: Vec<String> = Vec::new();
                    for e in entries.flatten() {
                        // Mod dir + its files (one level):
                        // editing mod.js moves the stamp.
                        let mut paths = vec![e.path()];
                        if let Ok(inner) =
                            std::fs::read_dir(e.path())
                        {
                            paths.extend(
                                inner.flatten().map(|i| i.path()),
                            );
                        }
                        for path in paths {
                            let meta =
                                std::fs::metadata(&path).ok();
                            rows.push(format!(
                                "{}:{:?}:{}",
                                path.display(),
                                meta.as_ref()
                                    .and_then(|m| m.modified().ok()),
                                meta.map(|m| m.len()).unwrap_or(0)
                            ));
                        }
                    }
                    rows.sort();
                    parts.extend(rows);
                }
                break;
            }
            dir = d.parent();
        }
    }
    parts.sort();
    parts.dedup();
    parts.join("\n")
}

/// Base catalog + project entries for these pane cwds.
/// A project identity colliding with a base name already
/// carries the `(project)` label from discovery; a
/// same-name entry from another project dir is kept
/// distinct by `dir` and the verb lookup below.
pub fn catalog_with_project(
    base: &[ModEntry],
    cfg: Option<&crate::config::Config>,
    cwds: &[String],
) -> Vec<ModEntry> {
    let mut out = base.to_vec();
    if let Some(cfg) = cfg {
        out.extend(project_entries(cfg, cwds));
    }
    out
}

/// panel.html auto-serving (refs #770): the backend
/// resolves a mod's declared panel.html beside its entry
/// and carries it once on the `mod panel` reply as
/// `panel_html: {html, label, hash}` (sha256 hex), or
/// `panel_html: null` plus a named
/// `panel_html_refusal` string when a declaration exists
/// but is refused (missing / oversize / escape / invalid
/// declaration). No declaration = both null, no refusal.
/// `panel.changed` stays snapshot-only. Declaration
/// precedence: sidecar `herdr.universal.json` wins, then
/// a mod.json `universal` object, then the legacy mod.json
/// `"panel": "x.html"` string. A winning universal
/// declaration with no panel means no panel.html (the
/// legacy string is not consulted). The path must stay
/// inside the mod dir (canonicalize + prefix check, so a
/// symlink escape refuses), reads are FIFO-safe capped
/// like manifest reads, html is capped at 256 KiB, and
/// project mods serve nothing until trusted (the entry
/// path is already withheld then; this re-checks).
pub const PANEL_HTML_LIMIT: usize = 256 * 1024;
const PANEL_DECL_LIMIT: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct PanelHtml {
    pub html: String,
    pub label: String,
    pub hash: String,
}

impl PanelHtml {
    pub fn to_value(&self) -> Value {
        json!({
            "html": self.html,
            "label": self.label,
            "hash": self.hash,
        })
    }
}

/// Read one small declaration file FIFO-safely.
/// Ok(None) = absent; Err = named refusal.
fn read_decl_file(
    path: &std::path::Path,
    what: &str,
) -> Result<Option<String>, String> {
    use std::io::Read as _;
    let exists = std::fs::symlink_metadata(path).is_ok();
    match crate::config::open_regular_file(path) {
        Ok(Some(f)) => {
            let mut buf = String::new();
            f.take(PANEL_DECL_LIMIT as u64 + 1)
                .read_to_string(&mut buf)
                .map_err(|e| {
                    format!("panel.html refused: invalid declaration ({what}: {e})")
                })?;
            if buf.len() > PANEL_DECL_LIMIT {
                return Err(format!(
                    "panel.html refused: invalid declaration ({what} over 64 KiB)"
                ));
            }
            Ok(Some(buf))
        }
        Ok(None) if exists => Err(format!(
            "panel.html refused: invalid declaration ({what} is not a regular file)"
        )),
        Ok(None) => Ok(None),
        Err(e) => Err(format!(
            "panel.html refused: invalid declaration ({what}: {e})"
        )),
    }
}

/// One resolved panel.html declaration (refs #770):
/// the relative html path plus whether a declarative
/// fallback rides beside it. The static verdict engine
/// (refs #772) reuses this exact resolution — one parser,
/// never a second declaration reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PanelDecl {
    pub rel: String,
    pub has_fallback: bool,
}

impl PanelDecl {
    pub fn label(&self) -> String {
        panel_html_label(self.has_fallback)
    }
}

/// Validate a universal declaration object (sidecar or
/// mod.json `universal`), mirroring
/// scripts/mod-compat.py manifest_errors. Returns
/// Ok(Some(decl)) / Ok(None) = declared no panel /
/// Err(named refusal).
fn universal_panel_decl(
    obj: &Value,
    source: &str,
) -> Result<Option<PanelDecl>, String> {
    let bad = |why: &str| -> String {
        format!(
            "panel.html refused: invalid declaration ({source}: {why})"
        )
    };
    let Some(map) = obj.as_object() else {
        return Err(bad("universal manifest must be a JSON object"));
    };
    for k in map.keys() {
        if matches!(
            k.as_str(),
            "verdict" | "universalVerdict" | "universal_verdict"
                | "badge" | "universal"
        ) {
            return Err(bad(
                "verdict/badge is computed by verify, not author-declared",
            ));
        }
        if !matches!(
            k.as_str(),
            "version" | "renderers" | "ui" | "panel" | "$schema"
        ) {
            return Err(bad("unknown field (compat/manifest-schema.json)"));
        }
    }
    if obj.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(bad("version must be 1"));
    }
    let renderers: Vec<&str> = match obj.get("renderers") {
        Some(Value::Array(items))
            if !items.is_empty()
                && items.iter().all(|r| {
                    matches!(
                        r.as_str(),
                        Some("declarative" | "panel-html" | "tui")
                    )
                }) =>
        {
            let mut out: Vec<&str> =
                items.iter().filter_map(Value::as_str).collect();
            out.sort_unstable();
            out.dedup();
            if out.len() != items.len() {
                return Err(bad("renderers must be unique"));
            }
            out
        }
        _ => {
            return Err(bad(
                "renderers must be a non-empty unique subset of declarative/panel-html/tui",
            ))
        }
    };
    let panel = obj.get("panel");
    if renderers.contains(&"panel-html") && panel.is_none() {
        return Err(bad("renderer panel-html requires panel.html"));
    }
    let Some(panel) = panel else {
        return Ok(None);
    };
    let Some(pmap) = panel.as_object() else {
        return Err(bad("panel may only carry html/fallback/label"));
    };
    if pmap
        .keys()
        .any(|k| !matches!(k.as_str(), "html" | "fallback" | "label"))
    {
        return Err(bad("panel may only carry html/fallback/label"));
    }
    let html = panel.get("html").and_then(Value::as_str).unwrap_or("");
    if !panel_html_path_ok(html) {
        return Err(bad(
            "panel.html must be a relative .html path inside the mod dir",
        ));
    }
    let fallback = panel.get("fallback");
    if !matches!(
        fallback.and_then(Value::as_str),
        None | Some("declarative" | "none")
    ) || (fallback.is_some() && fallback.and_then(Value::as_str).is_none()) {
        return Err(bad("panel.fallback must be declarative|none"));
    }
    let label = panel.get("label");
    if !matches!(
        label.and_then(Value::as_str),
        None | Some("partial" | "webview-only")
    ) || (label.is_some() && label.and_then(Value::as_str).is_none()) {
        return Err(bad("panel.label must be partial|webview-only"));
    }
    let has_fallback =
        fallback.and_then(Value::as_str) == Some("declarative");
    if !has_fallback && label.is_none() {
        return Err(bad(
            "panel.html requires declarative fallback or honest Partial/webview-only label",
        ));
    }
    if !renderers.contains(&"panel-html") {
        return Err(bad("panel declared but panel-html not in renderers"));
    }
    Ok(Some(PanelDecl {
        rel: html.to_string(),
        has_fallback,
    }))
}

fn panel_html_label(has_fallback: bool) -> String {
    if has_fallback {
        "panel.html + declarative fallback".into()
    } else {
        "Partial (webview-only, no declarative fallback)".into()
    }
}

/// Relative .html path inside the mod dir, same charset
/// as compat/manifest-schema.json.
fn panel_html_path_ok(p: &str) -> bool {
    !p.is_empty()
        && p.ends_with(".html")
        && !p.starts_with('/')
        && p.split('/').all(|seg| seg != ".." && !seg.is_empty())
        && p.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-')
        })
}

/// Resolve + read the declared panel.html for one entry.
/// (Some(html), None) served; (None, Some(refusal))
/// declared but refused; (None, None) no declaration or
/// not servable (untrusted project mod / no entry path).
pub fn panel_html_for(
    entry: &ModEntry,
) -> (Option<PanelHtml>, Option<String>) {
    // Trust gate: project mods serve nothing until
    // trusted, even if a path somehow reaches here.
    if entry.source == "project"
        && entry.trust.as_deref() != Some("trusted")
    {
        return (None, None);
    }
    let Some(entry_path) = &entry.path else {
        return (None, None);
    };
    let Some(mod_dir) = entry_path.parent() else {
        return (None, None);
    };
    let decl = match panel_html_decl(mod_dir) {
        Ok(d) => d,
        Err(refusal) => return (None, Some(refusal)),
    };
    let Some(decl) = decl else {
        return (None, None);
    };
    let (rel, label) = (decl.rel.clone(), decl.label());
    match read_panel_html(mod_dir, &rel) {
        Ok(html) => {
            use sha2::Digest as _;
            let hash = format!(
                "{:x}",
                sha2::Sha256::digest(html.as_bytes())
            );
            (Some(PanelHtml { html, label, hash }), None)
        }
        Err(refusal) => (None, Some(refusal)),
    }
}

pub(crate) fn panel_html_decl(
    mod_dir: &std::path::Path,
) -> Result<Option<PanelDecl>, String> {
    // 1. Sidecar wins.
    if let Some(text) =
        read_decl_file(&mod_dir.join("herdr.universal.json"), "herdr.universal.json")?
    {
        let obj: Value = serde_json::from_str(&text).map_err(|e| {
            format!(
                "panel.html refused: invalid declaration (herdr.universal.json: {e})"
            )
        })?;
        return universal_panel_decl(&obj, "herdr.universal.json");
    }
    // 2. mod.json universal object, then 3. legacy string.
    let Some(text) =
        read_decl_file(&mod_dir.join("mod.json"), "mod.json")?
    else {
        return Ok(None);
    };
    let obj: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        // A broken mod.json is the manifest error's job;
        // it declares no panel.html here.
        Err(_) => return Ok(None),
    };
    if let Some(universal) = obj.get("universal") {
        return universal_panel_decl(universal, "mod.json universal");
    }
    match obj.get("panel") {
        Some(Value::String(p)) => {
            if panel_html_path_ok(p) {
                // Legacy form rides beside the declarative
                // render() tree, which is the fallback.
                Ok(Some(PanelDecl {
                    rel: p.clone(),
                    has_fallback: true,
                }))
            } else {
                Err(
                    "panel.html refused: invalid declaration (mod.json panel must be a relative .html path inside the mod dir)"
                        .into(),
                )
            }
        }
        _ => Ok(None),
    }
}

fn read_panel_html(
    mod_dir: &std::path::Path,
    rel: &str,
) -> Result<String, String> {
    use std::io::Read as _;
    let target = mod_dir.join(rel);
    let canon_dir = std::fs::canonicalize(mod_dir).map_err(|e| {
        format!("panel.html refused: missing (mod dir: {e})")
    })?;
    let canon = match std::fs::canonicalize(&target) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "panel.html refused: missing ({rel} not found in the mod dir)"
            ));
        }
        Err(e) => {
            return Err(format!(
                "panel.html refused: missing ({rel}: {e})"
            ));
        }
    };
    if !canon.starts_with(&canon_dir) {
        return Err(format!(
            "panel.html refused: escape ({rel} resolves outside the mod dir)"
        ));
    }
    match crate::config::open_regular_file(&canon) {
        Ok(Some(f)) => {
            let mut buf = Vec::new();
            f.take(PANEL_HTML_LIMIT as u64 + 1)
                .read_to_end(&mut buf)
                .map_err(|e| {
                    format!("panel.html refused: missing ({rel}: {e})")
                })?;
            if buf.len() > PANEL_HTML_LIMIT {
                return Err(
                    "panel.html refused: oversize (over 256 KiB cap)"
                        .into(),
                );
            }
            String::from_utf8(buf).map_err(|_| {
                "panel.html refused: invalid declaration (panel.html is not UTF-8)"
                    .to_string()
            })
        }
        Ok(None) => Err(format!(
            "panel.html refused: missing ({rel} is not a regular file)"
        )),
        Err(e) => Err(format!(
            "panel.html refused: missing ({rel}: {e})"
        )),
    }
}

/// Live `HerdrData` for backend panel mods (refs #686
/// slice 0): the same terminals/machines mapping the TUI
/// builds in `app::herdr_data`, from the headless hc
/// snapshot, over the static config template. Headless
/// has no global sidebar selection (focus is
/// per-frontend), so `selected`/`active_space`/`focused`
/// stay honest none/false and `workdir` follows the
/// first pane's cwd, labelled as such — never a guessed
/// selection. No hc: empty terminals/machines,
/// `live:false`, process-cwd workdir labelled; demo data
/// is never dressed up as real.
pub fn panel_herdr_data(
    snap: &hc::Snapshot,
    template: &ratatui_shell::HerdrData,
) -> ratatui_shell::HerdrData {
    let mut data = template.clone();
    data.checking = false;
    data.demo = false;
    data.selected = None;
    data.selected_machine = None;
    data.active_space = None;
    data.focused = false;
    if !snap.live {
        data.source =
            "hc not connected (headless does not auto-launch hc)"
                .into();
        data.live = false;
        data.terminals = Vec::new();
        data.machines = Vec::new();
        data.workdir = std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().into_owned());
        data.workdir_source =
            "process cwd (hc not connected)".into();
        return data;
    }
    data.source = snap.source.clone();
    data.live = true;
    data.terminals = snap
        .terminals
        .iter()
        .map(|e| {
            let mut entry = ratatui_shell::HerdrEntry::new(
                e.label.clone(),
                e.detail.clone(),
            );
            entry.address = e.address.clone();
            entry.output = e.output.clone();
            entry.cwd = e.cwd.clone();
            entry.status = e.status.clone();
            entry.machine =
                Some(crate::terminal_machine_id(snap, e));
            entry.space = Some(crate::terminal_space(e));
            entry
        })
        .collect();
    data.machines = crate::machine_nodes(snap)
        .iter()
        .map(|node| {
            let detail = match node.state {
                crate::MachineState::Connected => "connected",
                crate::MachineState::Unreachable => "unreachable",
                crate::MachineState::Local => "local",
                crate::MachineState::Unknown => "unknown",
            };
            let mut entry = ratatui_shell::HerdrEntry::new(
                node.label.clone(),
                detail,
            );
            entry.address = if node.local {
                String::new()
            } else {
                node.id.clone()
            };
            entry.machine = Some(node.id.clone());
            entry
        })
        .collect();
    let (workdir, workdir_source) = match snap
        .terminals
        .iter()
        .find_map(|t| t.root_cwd.clone().or_else(|| t.cwd.clone()))
        .filter(|c| std::path::Path::new(c).is_dir())
    {
        Some(cwd) => (
            Some(cwd),
            "first terminal cwd (headless has no global              selection)"
                .to_string(),
        ),
        None => (
            std::env::current_dir()
                .ok()
                .map(|p| p.to_string_lossy().into_owned()),
            "process cwd (terminal records have no cwd)"
                .to_string(),
        ),
    };
    data.workdir = workdir;
    data.workdir_source = workdir_source;
    data
}

/// Declarative panel (refs #673 slices B1+B2): the mod's
/// own render tree — the same `UiNode` tree the TUI dock
/// paints as cells — flattened to wire rows every frontend
/// can render (VS Code webview first). No new JS API: a mod
/// written for the dock already declares this tree, so one
/// backend instance serves all frontends. Rows are text,
/// buttons, inputs, images, canvas shapes, nested
/// groups and read-only pty text snapshots (refs
/// #686). A `flowchart` node (refs #690) rides as a
/// declarative `flowchart` row carrying its nodes/edges,
/// so a frontend can paint the same data later (#686);
/// until then it shows honest text.
pub const PANEL_ROW_LIMIT: usize = 200;
pub const PANEL_TEXT_LIMIT: usize = 500;
/// Panel input value cap, chars (wire + submit).
pub const PANEL_INPUT_LIMIT: usize = 4096;
/// Panel group nesting cap; deeper containers flatten.
pub const PANEL_GROUP_DEPTH: usize = 4;
/// Panel image payload cap, bytes before base64. Bigger
/// assets stay in the TUI dock (kitty/sixel) and become an
/// honest `unsupported` row naming the cap.
pub const PANEL_IMAGE_LIMIT: usize = 256 * 1024;
/// Panel pty snapshot caps (refs #686): tail lines per
/// row, and terminals headless read-polls for open
/// panels. Over-cap lines truncate honestly (flagged),
/// never silently.
pub const PANEL_PTY_LINE_LIMIT: usize = 200;
pub const PANEL_PTY_TERMINAL_LIMIT: usize = 16;

/// Panel canvas caps (refs #686): shapes per canvas row
/// and total points across them. Over cap the row is an
/// honest `unsupported` naming the counts — a partial
/// drawing would be a wrong drawing, never truncated.
pub const PANEL_CANVAS_SHAPES: usize = 512;
pub const PANEL_CANVAS_POINTS: usize = 8192;

/// Strip control chars (escape injection from mod text
/// into a terminal/webview) and cap length.
fn panel_text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(PANEL_TEXT_LIMIT)
        .collect()
}

/// Button/action id allowlist: the ids mods register
/// (`badge_cycle`, compat handler ids). Anything else is
/// not dispatchable from the wire.
fn panel_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')
        })
}

/// Clean a panel input value from the wire: cap chars,
/// strip controls; newline kept only for textarea.
fn panel_input_value(s: &str, multiline: bool) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control() || (multiline && *c == '\n')
        })
        .take(PANEL_INPUT_LIMIT)
        .collect()
}

/// Base64 (standard alphabet, padded) for image data URIs.
fn panel_b64(bytes: &[u8]) -> String {
    const T: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0),
                 *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else { '=' });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else { '=' });
    }
    out
}

/// Sniff a raster image by magic bytes; extension and mod
/// claims are never trusted for the wire MIME.
fn panel_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.len() >= 12
        && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
    {
        Some("image/webp")
    } else {
        None
    }
}

/// Sanitize inline SVG for a webview `<img>` data URI:
/// drop script/foreignObject elements, event-handler
/// attributes and `javascript:` hrefs. The webview also
/// loads it via `<img>` (SVG scripts never run there) with
/// `img-src data:` CSP; this is defence in depth, and the
/// TUI rasterizer already refuses external references.
fn panel_svg_sanitize(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let lower = svg.to_ascii_lowercase();
    let mut i = 0;
    while i < svg.len() {
        // Drop <script>…</script> / <foreignObject>… blocks.
        let mut dropped = false;
        for tag in ["script", "foreignobject"] {
            let open = format!("<{tag}");
            if lower[i..].starts_with(&open) {
                let close = format!("</{tag}>");
                i = lower[i..]
                    .find(&close)
                    .map(|p| i + p + close.len())
                    .unwrap_or(svg.len());
                dropped = true;
                break;
            }
        }
        if dropped {
            continue;
        }
        // Drop on*="…" / on*='…' attributes and
        // href="javascript:…" values inside a tag.
        if svg[i..].starts_with(|c: char| c.is_ascii_alphabetic())
            && (out.ends_with(|c: char| c.is_whitespace() || c == '<'))
        {
            let rest = &lower[i..];
            let is_event = rest.starts_with("on")
                && rest[2..].starts_with(|c: char| c.is_ascii_alphabetic());
            if is_event {
                if let Some(eq) = rest.find('=') {
                    let after = &svg[i + eq + 1..];
                    let q = after.chars().next();
                    if let Some(q @ ('"' | '\'')) = q {
                        if let Some(end) = after[1..].find(q) {
                            i += eq + 1 + 1 + end + 1;
                            continue;
                        }
                    }
                }
            }
        }
        let ch = svg[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out.replace("javascript:", "blocked:")
        .replace("JavaScript:", "blocked:")
}

/// One image/svg node as a wire row: data URI only, size
/// capped, asset resolved under the mod root with the
/// same refuse-`..` rule as the TUI. Anything else is an
/// honest `unsupported` row naming why — never a remote
/// fetch, never a leaked file path.
fn panel_image_row(
    node: &ratatui_shell::UiNode,
    root: Option<&std::path::Path>,
) -> Value {
    let alt = node
        .text
        .as_deref()
        .map(panel_text)
        .filter(|t| !t.trim().is_empty());
    let unsupported = |note: String| {
        json!({"kind": "unsupported", "node": panel_text(&node.kind),
               "text": alt, "note": note})
    };
    if let Some(svg) = node.svg_text.as_deref().filter(|s| !s.is_empty()) {
        if svg.len() > PANEL_IMAGE_LIMIT {
            return unsupported(format!(
                "inline svg over the {PANEL_IMAGE_LIMIT}-byte \
                 panel cap; open the mod in the TUI dock"));
        }
        let clean = panel_svg_sanitize(svg);
        return json!({
            "kind": "image", "alt": alt,
            "src": format!("data:image/svg+xml;base64,{}",
                           panel_b64(clean.as_bytes())),
        });
    }
    let Some(src) = node.src.as_deref() else {
        return unsupported("image has no asset; open the mod \
                            in the TUI dock".into());
    };
    let Some(path) = root
        .and_then(|r| ratatui_shell::resolve_asset(r, src))
    else {
        return unsupported("image asset path refused; open \
                            the mod in the TUI dock".into());
    };
    // Read at most cap+1 bytes: a huge asset must not be
    // loaded whole just to refuse it.
    let bytes = std::fs::File::open(&path).and_then(|f| {
        use std::io::Read;
        let mut buf = Vec::new();
        f.take((PANEL_IMAGE_LIMIT + 1) as u64)
            .read_to_end(&mut buf)?;
        Ok(buf)
    });
    let bytes = match bytes {
        Ok(b) => b,
        Err(_) => {
            return unsupported("image asset missing; open the \
                                mod in the TUI dock".into())
        }
    };
    if bytes.len() > PANEL_IMAGE_LIMIT {
        return unsupported(format!(
            "image over the {PANEL_IMAGE_LIMIT}-byte panel \
             cap; open the mod in the TUI dock"));
    }
    if src.to_ascii_lowercase().ends_with(".svg") {
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return unsupported("svg asset is not utf-8; open \
                                the mod in the TUI dock".into());
        };
        let clean = panel_svg_sanitize(text);
        return json!({
            "kind": "image", "alt": alt,
            "src": format!("data:image/svg+xml;base64,{}",
                           panel_b64(clean.as_bytes())),
        });
    }
    match panel_image_mime(&bytes) {
        Some(mime) => json!({
            "kind": "image", "alt": alt,
            "src": format!("data:{mime};base64,{}",
                           panel_b64(&bytes)),
        }),
        None => unsupported(
            "image format not on the panel wire (png/jpeg/\
             gif/webp/svg); open the mod in the TUI dock"
                .into()),
    }
}

/// One pty snapshot line for the wire: ANSI escape
/// sequences (CSI/OSC/other ESC) and control chars
/// stripped — no raw escape ever reaches a frontend —
/// tabs expanded, capped like other panel text. Plain
/// text v1: SGR colour is dropped, named in docs.
fn panel_pty_line(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                // CSI: params/intermediates then a final byte.
                Some('[') => {
                    for n in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&n) {
                            break;
                        }
                    }
                }
                // OSC: until BEL or ST (ESC \\).
                Some(']') => {
                    let mut prev_esc = false;
                    for n in chars.by_ref() {
                        if n == '\u{7}' || (prev_esc && n == '\\') {
                            break;
                        }
                        prev_esc = n == '\u{1b}';
                    }
                }
                // Other escape: drop its final byte too.
                _ => {}
            },
            '\t' => out.push_str("    "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.chars().take(PANEL_TEXT_LIMIT).collect()
}

/// One `pty_pane` node as a read-only text-snapshot row
/// (refs #686): the output lines the JS builder copied
/// from live `HerdrData`, tail-windowed by the node's
/// scroll like the TUI dock, capped and escape-stripped.
/// Honest label: snapshot only, no input — typing stays
/// with the real terminal (live stream is a named
/// follow-up). Empty lines stay empty with the note
/// naming why, never demo text.
fn panel_pty_row(node: &ratatui_shell::UiNode) -> Value {
    let terminal = node
        .terminal
        .as_deref()
        .map(panel_text)
        .filter(|t| !t.trim().is_empty());
    let title = node
        .title
        .as_deref()
        .map(panel_text)
        .filter(|t| !t.trim().is_empty());
    let end = node
        .lines
        .len()
        .saturating_sub(node.scroll as usize);
    let start = end.saturating_sub(PANEL_PTY_LINE_LIMIT);
    let lines: Vec<String> = node.lines[start..end]
        .iter()
        .map(|l| panel_pty_line(l))
        .collect();
    let note = if terminal.is_none() {
        "no terminal selected — read-only snapshot, open the terminal to type"
    } else if lines.is_empty() {
        "no output yet — read-only snapshot, open the terminal to type"
    } else {
        "read-only snapshot — open the terminal to type"
    };
    json!({
        "kind": "pty",
        "terminal": terminal,
        "title": title,
        "lines": lines,
        "truncated_lines": start > 0,
        "scroll": node.scroll,
        "note": note,
    })
}

/// Validate a mod color for the wire: `#rgb` / `#rrggbb`
/// hex or a named-color allowlist (same names the loader
/// accepts for paint_path). Anything else is None — mod
/// text never reaches a frontend style unvalidated.
fn panel_color(s: Option<&str>) -> Option<String> {
    let s = s?.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        if (hex.len() == 3 || hex.len() == 6)
            && hex.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(format!("#{hex}"));
        }
        return None;
    }
    Some(match s.as_str() {
        "black" => "#000000",
        "white" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "cyan" => "#00ffff",
        "magenta" => "#ff00ff",
        "gray" | "grey" => "#808080",
        "orange" => "#ffa500",
        "purple" => "#800080",
        "pink" => "#ffc0cb",
        _ => return None,
    }
    .to_string())
}

/// One canvas node as a wire row (refs #686): validated
/// shapes transformed backend-side into one viewBox
/// (160 wide, height from the node's rows), mirroring
/// the TUI geometry — normalized shapes stretch to the
/// box, circle radius is a fraction of the smaller
/// dimension, `path` shapes letterbox with one uniform
/// scale (never independent x/y stretch). Frontends
/// render the shapes as inline SVG; no mod JS, no mod
/// strings beyond validated colors. Consecutive path
/// shapes with identical style merge into one shape
/// with `subpaths` (gameboy shade-runs: hundreds of
/// rects become one shape per shade, z-order kept).
/// Over the shape/point caps, or with no drawable
/// shape at all, the row is honest `unsupported`
/// naming why; unknown/malformed shapes are counted
/// in `dropped`, never silently vanished.
fn panel_canvas_row(
    node: &ratatui_shell::UiNode,
    inherited_fg: Option<&str>,
    inherited_bg: Option<&str>,
) -> Value {
    let title = node
        .title
        .as_deref()
        .or(node.text.as_deref())
        .map(panel_text)
        .filter(|t| !t.trim().is_empty());
    let unsupported = |note: String| {
        json!({"kind": "unsupported", "node": "canvas",
               "text": title, "note": note})
    };
    let points_total: usize =
        node.shapes.iter().map(|s| s.points.len()).sum();
    if node.shapes.len() > PANEL_CANVAS_SHAPES
        || points_total > PANEL_CANVAS_POINTS
    {
        return unsupported(format!(
            "canvas has {} shapes / {points_total} points, \
             over the panel cap ({PANEL_CANVAS_SHAPES} \
             shapes / {PANEL_CANVAS_POINTS} points); open \
             the mod in the TUI dock",
            node.shapes.len()));
    }
    let rows = if node.height == 0 {
        10
    } else {
        node.height.clamp(1, 20)
    };
    let (wf, hf) = (160.0f64, f64::from(rows) * 10.0);
    let node_fg = panel_color(node.fg.as_deref())
        .or_else(|| panel_color(inherited_fg));
    let clamp01 = |v: f64| {
        if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
    };
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let mut shapes: Vec<Value> = Vec::new();
    let mut dropped = 0usize;
    for shape in &node.shapes {
        let fg = panel_color(shape.fg.as_deref())
            .or_else(|| node_fg.clone());
        let color = |mut v: Value| {
            if let Some(fg) = &fg {
                v["fg"] = json!(fg);
            }
            v
        };
        match shape.kind.as_str() {
            "line" => match (shape.x1, shape.y1, shape.x2, shape.y2) {
                (Some(x1), Some(y1), Some(x2), Some(y2)) => {
                    shapes.push(color(json!({
                        "type": "line",
                        "x1": round(clamp01(x1) * wf),
                        "y1": round(clamp01(y1) * hf),
                        "x2": round(clamp01(x2) * wf),
                        "y2": round(clamp01(y2) * hf),
                        "width": 1.2,
                    })));
                }
                _ => dropped += 1,
            },
            "circle" => match (shape.cx, shape.cy, shape.r) {
                (Some(cx), Some(cy), Some(r)) => {
                    shapes.push(color(json!({
                        "type": "circle",
                        "cx": round(clamp01(cx) * wf),
                        "cy": round(clamp01(cy) * hf),
                        "r": round(clamp01(r) * wf.min(hf)),
                        "width": 1.2,
                    })));
                }
                _ => dropped += 1,
            },
            "rect" => match (shape.x, shape.y, shape.w, shape.h) {
                (Some(x), Some(y), Some(w), Some(h)) => {
                    let x = clamp01(x);
                    let y = clamp01(y);
                    shapes.push(color(json!({
                        "type": "rect",
                        "x": round(x * wf),
                        "y": round(y * hf),
                        "w": round(clamp01(w).min(1.0 - x) * wf),
                        "h": round(clamp01(h).min(1.0 - y) * hf),
                        "width": 1.2,
                    })));
                }
                _ => dropped += 1,
            },
            "points" => {
                let pts: Vec<Value> = shape
                    .points
                    .iter()
                    .filter(|p| p[0].is_finite() && p[1].is_finite())
                    .map(|p| json!([
                        round(clamp01(p[0]) * wf),
                        round(clamp01(p[1]) * hf)]))
                    .collect();
                if pts.is_empty() {
                    dropped += 1;
                } else {
                    shapes.push(color(json!({
                        "type": "points", "points": pts,
                    })));
                }
            }
            "path" => {
                let pts: Vec<(f64, f64)> = shape
                    .points
                    .iter()
                    .filter(|p| {
                        p[0].is_finite() && p[1].is_finite()
                    })
                    .map(|p| (p[0], p[1]))
                    .collect();
                if pts.is_empty() {
                    dropped += 1;
                    continue;
                }
                // Letterbox, origin rule mirrors the TUI
                // braille/kitty path mapping.
                let (min_x, min_y) = pts.iter().fold(
                    (f64::MAX, f64::MAX),
                    |(a, b), p| (a.min(p.0), b.min(p.1)));
                let (max_x, max_y) = pts.iter().fold(
                    (f64::MIN, f64::MIN),
                    |(a, b), p| (a.max(p.0), b.max(p.1)));
                let view_w = shape
                    .view_w
                    .filter(|v| *v > 0.0)
                    .unwrap_or(max_x - min_x);
                let view_h = shape
                    .view_h
                    .filter(|v| *v > 0.0)
                    .unwrap_or(max_y - min_y);
                let (ox, oy) = if shape.view_w.is_some()
                    && min_x >= 0.0
                    && min_y >= 0.0
                    && max_x <= view_w.max(1.0)
                    && max_y <= view_h.max(1.0)
                {
                    (0.0, 0.0)
                } else {
                    (min_x, min_y)
                };
                let scale = match (view_w > 0.0, view_h > 0.0) {
                    (true, true) => {
                        (wf / view_w).min(hf / view_h)
                    }
                    (true, false) => wf / view_w,
                    (false, true) => hf / view_h,
                    (false, false) => 1.0,
                };
                let off_x = (wf - view_w * scale) / 2.0;
                let off_y = (hf - view_h * scale) / 2.0;
                let sub: Vec<Value> = pts
                    .iter()
                    .map(|p| json!([
                        round((off_x + (p.0 - ox) * scale)
                            .clamp(0.0, wf)),
                        round((off_y + (p.1 - oy) * scale)
                            .clamp(0.0, hf))]))
                    .collect();
                let width = if shape.fill {
                    Value::Null
                } else {
                    json!(round(
                        (shape
                            .width
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .unwrap_or(1.0)
                            * scale)
                            .clamp(0.5, 24.0)))
                };
                // Merge into the previous shape when it is
                // a path with identical style (shade-runs).
                let merge = shapes.last().is_some_and(|last| {
                    last["type"] == "path"
                        && last["fill"] == json!(shape.fill)
                        && last["closed"] == json!(shape.closed)
                        && last["width"] == width
                        && last.get("fg")
                            == fg.as_ref().map(|f| json!(f)).as_ref()
                });
                if merge {
                    shapes
                        .last_mut()
                        .unwrap()["subpaths"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(sub));
                } else {
                    let mut v = json!({
                        "type": "path",
                        "subpaths": [sub],
                        "fill": shape.fill,
                        "closed": shape.closed,
                    });
                    if !width.is_null() {
                        v["width"] = width;
                    }
                    shapes.push(color(v));
                }
            }
            _ => dropped += 1,
        }
    }
    if shapes.is_empty() && !node.shapes.is_empty() {
        return unsupported(format!(
            "canvas has no drawable shapes on the panel \
             wire ({dropped} dropped); open the mod in \
             the TUI dock"));
    }
    let mut row = json!({
        "kind": "canvas",
        "title": title,
        "view_w": wf,
        "view_h": hf,
        "shapes": shapes,
    });
    if let Some(bg) = panel_color(node.bg.as_deref())
        .or_else(|| panel_color(inherited_bg))
    {
        row["bg"] = json!(bg);
    }
    if dropped > 0 {
        row["dropped"] = json!(dropped);
    }
    row
}

/// Flatten a mod `UiNode` tree to panel rows. Containers
/// with a title, `h_flex` and `div` become nested `group`
/// rows (depth + total-row caps; deeper/overflow flattens
/// or truncates honestly); the root container and plain
/// `v_flex` flatten so B1 trees keep their shape.
/// `root` resolves image assets under the mod dir.
/// Returns (rows, truncated).
pub fn panel_rows(
    node: &ratatui_shell::UiNode,
    root: Option<&std::path::Path>,
) -> (Vec<Value>, bool) {
    struct Walk<'a> {
        root: Option<&'a std::path::Path>,
        budget: usize,
        truncated: bool,
    }
    impl Walk<'_> {
        fn push(&mut self, rows: &mut Vec<Value>, row: Value) {
            if self.budget == 0 {
                self.truncated = true;
                return;
            }
            self.budget -= 1;
            rows.push(row);
        }
        fn walk(
            &mut self,
            node: &ratatui_shell::UiNode,
            depth: usize,
            rows: &mut Vec<Value>,
            fg: Option<&str>,
            bg: Option<&str>,
        ) {
            let fg = node.fg.as_deref().or(fg);
            let bg = node.bg.as_deref().or(bg);
            match node.kind.as_str() {
                "v_flex" | "h_flex" | "div" => {
                    let title = node
                        .title
                        .as_deref()
                        .map(panel_text)
                        .filter(|t| !t.trim().is_empty());
                    let grouped = depth > 0
                        && depth <= PANEL_GROUP_DEPTH
                        && (title.is_some()
                            || node.kind != "v_flex");
                    if grouped {
                        let mut inner = Vec::new();
                        for child in &node.children {
                            self.walk(child, depth + 1, &mut inner, fg, bg);
                        }
                        self.push(rows, json!({
                            "kind": "group",
                            "label": title,
                            "layout": if node.kind == "h_flex" {
                                "row"
                            } else {
                                "column"
                            },
                            "rows": inner,
                        }));
                    } else {
                        if let Some(title) = title {
                            self.push(rows, json!({
                                "kind": "text", "text": title,
                                "bold": true}));
                        }
                        for child in &node.children {
                            self.walk(child, depth + 1, rows, fg, bg);
                        }
                    }
                }
                "text" | "paragraph" => {
                    if let Some(text) = &node.text {
                        self.push(rows, json!({
                            "kind": "text",
                            "text": panel_text(text),
                            "bold": node.bold,
                            "dim": node.dim,
                        }));
                    }
                }
                "button" => {
                    let label = panel_text(
                        node.text.as_deref().unwrap_or("button"));
                    match node.on_click.as_deref() {
                        Some(id) if panel_id_ok(id) => {
                            self.push(rows, json!({
                                "kind": "button", "id": id,
                                "label": label,
                                "active": node.active,
                                "disabled": node.disabled,
                                "plain": node.plain,
                                // Roam UiNode protocol (refs
                                // #832): stable node id, tone,
                                // authored action descriptor
                                // carried through, never
                                // downgraded to participant/mod.
                                "node_id": node.id,
                                "tone": node.tone,
                                "action": node.action.as_ref().map(|a| json!({
                                    "id": panel_text(&a.id),
                                    "label": panel_text(&a.label),
                                    "role": panel_text(&a.role),
                                    "effect": panel_text(&a.effect),
                                    "confirm": a.confirm,
                                })),
                            }))
                        }
                        _ => self.push(rows, json!({
                            "kind": "text", "text": label,
                            "dim": true,
                        })),
                    }
                }
                "input" | "textarea" => {
                    let multiline = node.kind == "textarea";
                    match node.input_id.as_deref() {
                        Some(id) if panel_id_ok(id) => {
                            self.push(rows, json!({
                                "kind": "input", "id": id,
                                "value": panel_input_value(
                                    node.text.as_deref()
                                        .unwrap_or(""),
                                    multiline),
                                "placeholder": node.placeholder
                                    .as_deref().map(panel_text),
                                "multiline": multiline,
                                "rows": node.input_rows
                                    .unwrap_or(1).clamp(1, 20),
                            }))
                        }
                        _ => self.push(rows, json!({
                            "kind": "unsupported",
                            "node": panel_text(&node.kind),
                            "text": node.placeholder.as_deref()
                                .map(panel_text),
                            "note": "input has no dispatchable \
                                     id; open the mod in the \
                                     TUI dock",
                        })),
                    }
                }
                "pty_pane" => {
                    let row = panel_pty_row(node);
                    self.push(rows, row);
                }
                "image" | "svg" => {
                    let row = panel_image_row(node, self.root);
                    self.push(rows, row);
                }
                "flowchart" => {
                    // Declarative nodes/edges on the wire
                    // (refs #690/#686): sanitized text,
                    // dispatchable action ids only. Frontends
                    // that cannot paint it yet show `text`.
                    let nodes: Vec<Value> = node.flow_nodes.iter().map(|n| json!({
                        "id": panel_text(&n.id),
                        "label": panel_text(&n.label),
                        "summary": panel_text(&n.summary),
                        "status": panel_text(&n.status),
                        "decision": n.decision,
                        "monitor": n.monitor,
                        "selected": n.selected,
                        "current": n.current,
                        "action": n.action.as_deref()
                            .filter(|a| panel_id_ok(a)),
                    })).collect();
                    let edges: Vec<Value> = node.flow_edges.iter().map(|e| json!({
                        "from": panel_text(&e.from),
                        "to": panel_text(&e.to),
                        "label": panel_text(&e.label),
                        "status": panel_text(&e.status),
                    })).collect();
                    self.push(rows, json!({
                        "kind": "flowchart",
                        "text": format!(
                            "flowchart: {} nodes, {} edges \
                             (cells in the TUI dock; panel \
                             painting not yet)",
                            nodes.len(), edges.len()),
                        "nodes": nodes,
                        "edges": edges,
                    }));
                }
                "list" => {
                    for item in &node.items {
                        self.push(rows, json!({
                            "kind": "text",
                            "text": panel_text(item)}));
                    }
                }
                "table" => {
                    for row in &node.rows {
                        let cells: Vec<String> = row
                            .iter()
                            .map(|c| panel_text(c))
                            .collect();
                        self.push(rows, json!({
                            "kind": "text",
                            "text": cells.join(" · ")}));
                    }
                }
                "canvas" => {
                    let row = panel_canvas_row(node, fg, bg);
                    self.push(rows, row);
                }
                other => {
                    // other kinds: real in the TUI dock,
                    // not on the panel wire yet; never
                    // dropped, never faked.
                    let label = node
                        .text
                        .as_deref()
                        .map(panel_text)
                        .filter(|t| !t.trim().is_empty());
                    self.push(rows, json!({
                        "kind": "unsupported",
                        "node": panel_text(other),
                        "text": label,
                        "note": "not on the panel wire yet; \
                                 open the mod in the TUI dock",
                    }));
                }
            }
        }
    }
    let mut walk = Walk {
        root,
        budget: PANEL_ROW_LIMIT,
        truncated: false,
    };
    let mut rows = Vec::new();
    walk.walk(node, 0, &mut rows, None, None);
    (rows, walk.truncated)
}

/// Collect dispatchable ids of one row kind, recursing
/// into groups (button/input existence checks).
fn panel_row_ids(rows: &[Value], kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    for row in rows {
        if row.get("kind").and_then(Value::as_str) == Some(kind) {
            if let Some(id) = row.get("id").and_then(Value::as_str) {
                out.push(id.to_string());
            }
        }
        if let Some(inner) = row.get("rows").and_then(Value::as_array) {
            out.extend(panel_row_ids(inner, kind));
        }
    }
    out
}

/// One backend panel instance: the mod running once in
/// headless (QuickJS via `ModWatcher`, same host as the
/// TUI dock), its live badge captured from `setBadge`.
struct PanelMod {
    watcher: ratatui_shell::ModWatcher,
    badge: Option<String>,
    tree: Value,
    /// Catalog label, for ticker/data-push trees.
    label: String,
    name: String,
    dir: Option<String>,
    /// Async host requests submitted, not yet delivered
    /// (refs #686 async): per-mod in-flight cap.
    inflight: usize,
}

/// Per-mod async in-flight cap (refs #686 async): the
/// shared dispatcher caps 64 outstanding process-wide;
/// one panel mod may hold at most this many, excess
/// rejects by name immediately.
const PANEL_MAX_INFLIGHT: usize = 4;

/// Host-derived context for panel async requests: hc
/// socket/live refreshed per snapshot, the rest static
/// from config/discovery at startup. Nothing here is
/// mod- or frontend-supplied.
#[derive(Clone, Default)]
pub struct PanelHostCtx {
    pub socket: Option<PathBuf>,
    pub live: bool,
    pub worktree_root: PathBuf,
    pub llm_config_path: PathBuf,
    pub hc_binary: Option<PathBuf>,
    /// Web publish bridge (refs #794): this daemon's
    /// own socket + version; source stamped per mod.
    pub web_target: Option<crate::web::DaemonTarget>,
    pub web_version: String,
}

/// Async state owned by the panel host thread: the
/// bounded dispatcher (spawned lazily on first request,
/// so a panel that never calls async costs no worker
/// threads) + latest host context.
struct PanelAsync {
    dispatcher: Option<crate::HostRequestDispatcher>,
    ctx: PanelHostCtx,
}

/// Panel ticker cadence (refs #686 slice 0): the host
/// thread wakes this often only while a panel instance
/// exists; with no instance it blocks on the channel
/// (idle cost zero). 250 ms keeps 1 s clocks honest
/// without a busy loop; broadcasts still fire only on
/// an actual tree/badge change.
const PANEL_TICK: std::time::Duration =
    std::time::Duration::from_millis(250);

/// Backend panel host (refs #673 B1): one instance per
/// mod name, shared by every frontend — two VS Code
/// windows see and click the same counter. Effects a
/// panel mod queues: `setBadge` is captured (live badge
/// on `mods[]`), `notify` broadcasts; copy/open-url/
/// overlay/run/x-window/quit are named in the reply as
/// not executed headless, never silently dropped.
/// Async host requests (hc/exec/llmComplete/worktree/
/// bundle) run on the TUI's bounded dispatcher +
/// executors (refs #686 async slice): same allowlists,
/// argv-only exec, env-name-only llm keys, timeouts
/// and caps; results deliver on this host thread and
/// push `panel.changed`. No live hc rejects by name.
pub struct PanelOutcome {
    pub tree: Value,
    pub badge: Option<String>,
    pub changed: bool,
    pub closed: bool,
    pub ignored_effects: Vec<String>,
    pub notifies: Vec<Value>,
}

pub struct PanelHost {
    /// QuickJS sessions are not `Send`, so panel mods
    /// live on one dedicated host thread; frontends talk
    /// to it over a channel. Spawned lazily on first use.
    tx: Mutex<Option<std::sync::mpsc::Sender<PanelMsg>>>,
    /// Latest live `HerdrData` (refs #686 slice 0),
    /// updated by the refresh loop on every hc snapshot
    /// change; panel verbs and the ticker read it.
    data: Arc<Mutex<ratatui_shell::HerdrData>>,
    /// Broadcast sink for ticker/data-push events
    /// (`panel.changed` / `notify` /
    /// `snapshot.invalidated`), wired by the socket
    /// server; None in unit tests that capture instead.
    sink: Arc<Mutex<Option<Arc<dyn Fn(Value) + Send + Sync>>>>,
    /// Async host context (refs #686): socket/live
    /// refreshed per hc snapshot; static roots/binary
    /// set once by the server.
    ctx: Arc<Mutex<PanelHostCtx>>,
    /// Single-writer panel lease (refs #692 slice 5):
    /// panel_key -> (conn_id, frontend name). First
    /// frontend to open a panel writes; others read and
    /// get a named read-only refusal on action/input.
    /// Released on disconnect; owner may change this.
    writers: Mutex<HashMap<String, (u64, String)>>,
    /// Terminals named by `pty_pane` nodes in running
    /// panel trees (refs #686), maintained by the host
    /// thread; the refresh loop read-polls only these,
    /// so a panel with no pty costs no terminal reads.
    pty_wanted: Arc<Mutex<Vec<String>>>,
    /// Last good screen per terminal address, so an
    /// empty/failed read keeps the snapshot (same
    /// last-good rule as the TUI, refs #74) instead of
    /// blanking the panel row every refresh.
    pty_outputs: Arc<Mutex<HashMap<String, Vec<String>>>>,
}

enum PanelMsg {
    Panel(
        ModEntry,
        std::sync::mpsc::Sender<Result<PanelOutcome, String>>,
    ),
    Action(
        ModEntry,
        String,
        std::sync::mpsc::Sender<Result<PanelOutcome, String>>,
    ),
    Input(
        ModEntry,
        String,
        String,
        std::sync::mpsc::Sender<Result<PanelOutcome, String>>,
    ),
    Badge(
        String,
        std::sync::mpsc::Sender<Option<Option<String>>>,
    ),
    Close(String),
    /// Live data changed in the shared slot; apply the
    /// latest to every running panel instance and push
    /// what changed. Unit payload: queued duplicates
    /// collapse (applying equal data is a no-op).
    Data,
}

impl Default for PanelHost {
    fn default() -> Self {
        PanelHost {
            tx: Mutex::new(None),
            data: Arc::new(Mutex::new(
                ratatui_shell::HerdrData::default(),
            )),
            sink: Arc::new(Mutex::new(None)),
            ctx: Arc::new(Mutex::new(PanelHostCtx::default())),
            writers: Mutex::new(HashMap::new()),
            pty_wanted: Arc::new(Mutex::new(Vec::new())),
            pty_outputs: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl PanelHost {
    pub fn new() -> Self {
        PanelHost::default()
    }

    fn sender(&self) -> std::sync::mpsc::Sender<PanelMsg> {
        let mut guard = self.tx.lock().unwrap();
        if let Some(tx) = &*guard {
            return tx.clone();
        }
        let (tx, rx) = std::sync::mpsc::channel::<PanelMsg>();
        let data = self.data.clone();
        let sink = self.sink.clone();
        let ctx = self.ctx.clone();
        let pty_wanted = self.pty_wanted.clone();
        std::thread::spawn(move || {
            let mut mods: HashMap<String, PanelMod> =
                HashMap::new();
            let mut async_host = PanelAsync {
                dispatcher: None,
                ctx: PanelHostCtx::default(),
            };
            loop {
                // Block with no instance (idle cost
                // zero); tick at PANEL_TICK while any
                // panel mod runs (refs #686 slice 0).
                let msg = if mods.is_empty() {
                    match rx.recv() {
                        Ok(m) => Some(m),
                        Err(_) => break,
                    }
                } else {
                    match rx.recv_timeout(PANEL_TICK) {
                        Ok(m) => Some(m),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            async_host.ctx =
                                ctx.lock().unwrap().clone();
                            panel_tick_all(
                                &mut mods, &sink,
                                &mut async_host,
                            );
                            panel_update_pty_wanted(
                                &mods, &pty_wanted);
                            continue;
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            break;
                        }
                    }
                };
                let Some(msg) = msg else { break };
                async_host.ctx = ctx.lock().unwrap().clone();
                let current =
                    data.lock().unwrap().clone();
                match msg {
                    PanelMsg::Panel(entry, reply) => {
                        let _ = reply.send(panel_open(
                            &mut mods, &entry, &current,
                            &mut async_host,
                        ));
                    }
                    PanelMsg::Action(entry, id, reply) => {
                        let _ = reply.send(panel_action(
                            &mut mods, &entry, &id, &current,
                            &mut async_host,
                        ));
                    }
                    PanelMsg::Input(entry, id, value, reply) => {
                        let _ = reply.send(panel_input(
                            &mut mods, &entry, &id, &value,
                            &current, &mut async_host,
                        ));
                    }
                    PanelMsg::Badge(name, reply) => {
                        let _ = reply.send(
                            mods.get(&name)
                                .map(|m| m.badge.clone()),
                        );
                    }
                    PanelMsg::Close(key) => {
                        // Child sessions die with the panel
                        // instance (refs #812, no orphans).
                        if let Some(panel) = mods.remove(&key) {
                            ratatui_shell::child::kill_owner(
                                &format!(
                                    "panel:{key}:{}",
                                    panel.watcher.generation()
                                ),
                            );
                        }
                    }
                    PanelMsg::Data => {
                        panel_apply_data(
                            &mut mods, &current, &sink,
                            &mut async_host,
                        );
                    }
                }
                panel_update_pty_wanted(&mods, &pty_wanted);
            }
            // Daemon stop: no panel child outlives the
            // host thread (refs #812).
            ratatui_shell::child::retain_owners("panel:", &[]);
        });
        *guard = Some(tx.clone());
        tx
    }

    /// Live badge for a running panel mod, if any.
    pub fn badge(&self, name: &str) -> Option<Option<String>> {
        // Never spawn the host thread just to ask.
        let tx = self.tx.lock().unwrap().clone()?;
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        tx.send(PanelMsg::Badge(name.to_string(), reply_tx)).ok()?;
        reply_rx.recv().ok()?
    }

    /// Stop one panel instance (trust lost, refs #686).
    pub fn close(&self, entry: &ModEntry) {
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(PanelMsg::Close(entry.panel_key()));
        }
    }

    /// Feed fresh live data (refs #686 slice 0). Equal
    /// data is a no-op; changed data wakes the host
    /// thread, which `set_data`s every running panel
    /// instance and pushes only real tree/badge
    /// changes. Never spawns the host thread.
    pub fn set_data(&self, data: ratatui_shell::HerdrData) {
        {
            let mut guard = self.data.lock().unwrap();
            if *guard == data {
                return;
            }
            *guard = data;
        }
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(PanelMsg::Data);
        }
    }

    /// Fill `output` on snapshot terminals an open
    /// panel shows via `pty_pane` (refs #686): the hc
    /// snapshot itself carries no output, so headless
    /// read-polls exactly the wanted terminals (capped,
    /// deduped, resolved address/label/prefix like the
    /// JS builder) on each refresh and keeps the last
    /// good screen on empty/failed reads. No panel or
    /// no pty node: no reads at all. Runs on the
    /// refresh loop before `set_data`, so changed
    /// output pushes `panel.changed` through data.
    pub fn fill_pty_outputs(&self, snap: &mut hc::Snapshot) {
        if !snap.live {
            return;
        }
        let wanted = self.pty_wanted.lock().unwrap().clone();
        if wanted.is_empty() {
            return;
        }
        let mut done: Vec<String> = Vec::new();
        for id in &wanted {
            if done.len() >= PANEL_PTY_TERMINAL_LIMIT {
                break;
            }
            let Some(i) = snap
                .terminals
                .iter()
                .position(|t| t.address == *id || t.label == *id)
                .or_else(|| {
                    snap.terminals.iter().position(|t| {
                        t.label
                            .strip_prefix(id.as_str())
                            .is_some_and(|r| r.starts_with(' '))
                    })
                })
            else {
                continue;
            };
            let address = snap.terminals[i].address.clone();
            if address.is_empty() || done.contains(&address) {
                continue;
            }
            done.push(address.clone());
            let result = hc::read_terminal(snap, &address);
            let term = &mut snap.terminals[i];
            if term.output.is_empty() {
                if let Some(cached) =
                    self.pty_outputs.lock().unwrap().get(&address)
                {
                    term.output = cached.clone();
                }
            }
            crate::apply_read_result(term, result);
            if crate::pane_io::has_last_good(&term.output) {
                self.pty_outputs
                    .lock()
                    .unwrap()
                    .insert(address, term.output.clone());
            }
        }
    }

    /// Wire the broadcast sink for ticker/data-push
    /// events. The socket server passes its client
    /// broadcast; tests pass a capture channel.
    pub fn set_event_sink(
        &self,
        sink: Arc<dyn Fn(Value) + Send + Sync>,
    ) {
        *self.sink.lock().unwrap() = Some(sink);
    }

    /// Set static async context (worktree root, llm
    /// config, hc binary) at server startup.
    pub fn set_host_context(&self, ctx: PanelHostCtx) {
        *self.ctx.lock().unwrap() = ctx;
    }

    /// Refresh hc socket/live for async requests on
    /// every snapshot (refs #686 async).
    pub fn set_live(&self, socket: Option<PathBuf>, live: bool) {
        let mut guard = self.ctx.lock().unwrap();
        guard.socket = socket;
        guard.live = live;
    }

    /// Claim/check the single-writer lease for one panel
    /// (refs #692 slice 5). Returns (is_writer, owner).
    pub fn claim_writer(
        &self,
        entry: &ModEntry,
        conn_id: u64,
        frontend: &str,
    ) -> (bool, String) {
        let mut guard = self.writers.lock().unwrap();
        match guard.get(&entry.panel_key()) {
            Some((owner_id, owner)) if *owner_id != conn_id => {
                (false, owner.clone())
            }
            _ => {
                guard.insert(
                    entry.panel_key(),
                    (conn_id, frontend.to_string()),
                );
                (true, frontend.to_string())
            }
        }
    }

    /// Release every panel lease a disconnecting
    /// frontend held (refs #692 slice 5).
    pub fn release_writer(&self, conn_id: u64) {
        self.writers
            .lock()
            .unwrap()
            .retain(|_, (owner_id, _)| *owner_id != conn_id);
    }

    pub fn panel(
        &self,
        entry: &ModEntry,
    ) -> Result<PanelOutcome, String> {
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        self.sender()
            .send(PanelMsg::Panel(entry.clone(), reply_tx))
            .map_err(|_| "mod: panel host thread died".to_string())?;
        reply_rx
            .recv()
            .map_err(|_| "mod: panel host thread died".to_string())?
    }

    pub fn action(
        &self,
        entry: &ModEntry,
        id: &str,
    ) -> Result<PanelOutcome, String> {
        if !panel_id_ok(id) {
            return Err(format!("mod: bad panel action id {id:?}"));
        }
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        self.sender()
            .send(PanelMsg::Action(
                entry.clone(),
                id.to_string(),
                reply_tx,
            ))
            .map_err(|_| "mod: panel host thread died".to_string())?;
        reply_rx
            .recv()
            .map_err(|_| "mod: panel host thread died".to_string())?
    }

    /// Submit one panel input value (refs #673 B2): set
    /// the field, then fire submit — the same host ops a
    /// TUI Enter takes.
    pub fn input(
        &self,
        entry: &ModEntry,
        id: &str,
        value: &str,
    ) -> Result<PanelOutcome, String> {
        if !panel_id_ok(id) {
            return Err(format!("mod: bad panel input id {id:?}"));
        }
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        self.sender()
            .send(PanelMsg::Input(
                entry.clone(),
                id.to_string(),
                value.to_string(),
                reply_tx,
            ))
            .map_err(|_| "mod: panel host thread died".to_string())?;
        reply_rx
            .recv()
            .map_err(|_| "mod: panel host thread died".to_string())?
    }
}

/// Recompute the pty terminals running panels show
/// (refs #686): deduped, capped, from each instance's
/// current tree. Called by the host thread after every
/// verb/tick/data push so close/switch stops polling.
fn panel_update_pty_wanted(
    mods: &HashMap<String, PanelMod>,
    wanted: &Arc<Mutex<Vec<String>>>,
) {
    let mut out: Vec<String> = Vec::new();
    for panel in mods.values() {
        let mut named = Vec::new();
        crate::pane_io::collect_pty_pane_terminals(
            &panel.watcher.node, &mut named);
        for id in named {
            if out.len() >= PANEL_PTY_TERMINAL_LIMIT {
                break;
            }
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    let mut guard = wanted.lock().unwrap();
    if *guard != out {
        *guard = out;
    }
}

fn panel_drain(
    name: &str,
    panel: &mut PanelMod,
    async_host: &mut PanelAsync,
) -> (Vec<String>, Vec<Value>) {
    // Async host requests (refs #686): route to the
    // same bounded dispatcher + executors as the TUI
    // dock. Non-blocking: results deliver on the host
    // thread in the ticker, then push panel.changed.
    // A promise must always settle: no live hc, over
    // the per-mod cap, and dispatcher rejection all
    // deliver a named error immediately. Bounded loop:
    // an immediate rejection can queue a follow-up
    // request from the mod's catch handler; leftovers
    // past the bound wait for the next tick, never lost.
    for _ in 0..64 {
        let requests = panel.watcher.take_requests();
        if requests.is_empty() {
            break;
        }
        for req in requests {
            if !async_host.ctx.live {
                panel.watcher.deliver(
                    req.id,
                    Err(format!(
                        "herdr.{}: not available in the \
                         headless panel without live hc",
                        req.op
                    )),
                );
                continue;
            }
            if panel.inflight >= PANEL_MAX_INFLIGHT {
                panel.watcher.deliver(
                    req.id,
                    Err(format!(
                        "herdr.{}: too many host requests \
                         outstanding for this panel mod \
                         (max {PANEL_MAX_INFLIGHT})",
                        req.op
                    )),
                );
                continue;
            }
            let workdir = panel
                .watcher
                .data()
                .workdir
                .clone()
                .map(PathBuf::from);
            let dispatcher = async_host
                .dispatcher
                .get_or_insert_with(
                    crate::HostRequestDispatcher::new,
                );
            match dispatcher.submit(
                crate::RequestTarget::Panel {
                    name: name.to_string(),
                    generation: panel.watcher.generation(),
                },
                req,
                async_host.ctx.socket.clone(),
                async_host.ctx.live,
                workdir,
                async_host.ctx.worktree_root.clone(),
                async_host.ctx.llm_config_path.clone(),
                async_host.ctx.hc_binary.clone(),
                async_host.ctx.web_target.clone().map(|target| {
                    crate::host::WebJobContext {
                        target,
                        version: async_host.ctx.web_version.clone(),
                        source: format!("mod:{name}"),
                    }
                }),
            ) {
                Ok(()) => panel.inflight += 1,
                Err(done) => {
                    panel.watcher.deliver(done.id, done.result);
                }
            }
        }
    }
    let mut ignored = Vec::new();
    let mut notifies = Vec::new();
    for effect in panel.watcher.take_effects() {
        use ratatui_shell::HostEffect as E;
        match effect {
            E::SetBadge(badge) => {
                panel.badge = badge
                    .map(|b| panel_text(&b))
                    .filter(|b| !b.is_empty());
            }
            E::Notify { title, body } => notifies.push(json!({
                "type": "event", "event": "notify",
                "mod": name,
                "label": panel_text(&title),
                "body": panel_text(&body),
            })),
            E::CopyText(_) => ignored.push("copyText".into()),
            E::OpenUrl(_) => ignored.push("openUrl".into()),
            E::OpenOverlay { .. } => ignored.push("openOverlay".into()),
            E::CloseOverlay(_) => ignored.push("closeOverlay".into()),
            E::HandoverState(_) => ignored.push("handoverState".into()),
            E::Quit => ignored.push("quit".into()),
            E::CloseSelf => ignored.push("close".into()),
            E::RunCommand { .. } => ignored.push("run".into()),
            E::XWindowCapture { .. } => {
                ignored.push("xWindowCapture".into())
            }
            E::XWindowStop => ignored.push("xWindowStop".into()),
        }
    }
    (ignored, notifies)
}

fn panel_tree_value(name: &str, label: &str, panel: &PanelMod) -> Value {
    let root = panel.watcher.asset_root();
    let (rows, truncated) =
        panel_rows(&panel.watcher.node, Some(&root));
    json!({
        "mod": name,
        "title": panel_text(label),
        "badge": panel.badge,
        "rows": rows,
        "truncated": truncated,
        // Last mod JS error (timer/render), cleaned:
        // a frozen panel must say why, never look live.
        // First line only: stack traces carry local
        // paths, which stay off the wire.
        "error": panel.watcher.last_error.as_deref()
            .map(|e| panel_text(
                e.lines().next().unwrap_or(""))),
    })
}

/// Drain effects, rebuild the tree, report change.
/// Shared by verbs, the ticker and data push so every
/// path applies the same caps/drain rules.
fn panel_refresh(
    name: &str,
    panel: &mut PanelMod,
    async_host: &mut PanelAsync,
) -> (bool, Vec<String>, Vec<Value>) {
    let (ignored, notifies) =
        panel_drain(name, panel, async_host);
    let tree = panel_tree_value(name, &panel.label, panel);
    let changed = tree != panel.tree;
    panel.tree = tree;
    (changed, ignored, notifies)
}

/// Push one batch of ticker/data events through the
/// sink: notifies always, `panel.changed` per changed
/// mod, one `snapshot.invalidated` when any badge/tree
/// changed (frontends re-read `mods[]`). No change, no
/// event — a static panel never spams.
fn panel_emit(
    sink: &Arc<Mutex<Option<Arc<dyn Fn(Value) + Send + Sync>>>>,
    events: Vec<Value>,
    any_changed: bool,
) {
    if events.is_empty() && !any_changed {
        return;
    }
    let Some(sink) = sink.lock().unwrap().clone() else {
        return;
    };
    for event in events {
        sink(event);
    }
    if any_changed {
        sink(json!({
            "type": "event",
            "event": "snapshot.invalidated",
        }));
    }
}

fn panel_changed_event(
    _key: &str,
    panel: &PanelMod,
    ignored: &[String],
) -> Value {
    let mut event = json!({
        "type": "event",
        "event": "panel.changed",
        "mod": panel.name,
        "dir": panel.dir,
        "panel": panel.tree,
        "closed": false,
    });
    if !ignored.is_empty() {
        // Tick/data effects have no reply channel; name
        // the not-executed ones on the event, same
        // honesty as verb replies' `ignored_effects`.
        event["ignored_effects"] = json!(ignored);
    }
    event
}

/// Background ticker (refs #686 slice 0): poll every
/// running panel instance (timers + hot reload) and
/// push only actual changes. Runs on the host thread
/// at `PANEL_TICK` while any instance exists.
fn panel_tick_all(
    mods: &mut HashMap<String, PanelMod>,
    sink: &Arc<Mutex<Option<Arc<dyn Fn(Value) + Send + Sync>>>>,
    async_host: &mut PanelAsync,
) {
    // Deliver finished async results first (refs #686):
    // generation must still match (hot reload / close
    // drops the delivery, never settles a fresh
    // session with a stale result).
    if let Some(dispatcher) = &mut async_host.dispatcher {
        for done in dispatcher.drain_done() {
            if let crate::RequestTarget::Panel {
                name,
                generation,
            } = &done.target
            {
                if let Some(panel) = mods.get_mut(name) {
                    panel.inflight =
                        panel.inflight.saturating_sub(1);
                    if *generation
                        == panel.watcher.generation()
                    {
                        panel.watcher.deliver(
                            done.id, done.result,
                        );
                    }
                }
            }
        }
    }
    // Child sessions (refs #812): sweep stale owners
    // (hot reload / close kills the process group), then
    // deliver streamed lines/exit before refresh so the
    // tree push carries them.
    let live_owners: Vec<String> = mods
        .iter()
        .map(|(key, panel)| {
            format!("panel:{key}:{}", panel.watcher.generation())
        })
        .collect();
    ratatui_shell::child::retain_owners("panel:", &live_owners);
    for event in ratatui_shell::child::drain_events("panel:", 256) {
        let rest = event
            .owner
            .strip_prefix("panel:")
            .unwrap_or_default();
        if let Some((key, generation)) = rest.rsplit_once(':') {
            if let Ok(generation) = generation.parse::<u64>() {
                if let Some(panel) = mods.get_mut(key) {
                    if panel.watcher.generation() == generation {
                        panel.watcher.deliver_child(
                            event.child_id,
                            &event.kind,
                            &event.payload,
                        );
                    }
                }
            }
        }
    }
    let mut events = Vec::new();
    let mut any_changed = false;
    for (name, panel) in mods.iter_mut() {
        panel.watcher.poll();
        let (changed, ignored, notifies) =
            panel_refresh(name, panel, async_host);
        events.extend(notifies);
        if changed {
            any_changed = true;
            events.push(panel_changed_event(name, panel, &ignored));
        }
    }
    panel_emit(sink, events, any_changed);
}

/// Apply fresh live data to every running panel
/// instance (refs #686 slice 0) and push only actual
/// changes. Equal data per instance is skipped, so
/// queued duplicate `Data` wakes collapse.
fn panel_apply_data(
    mods: &mut HashMap<String, PanelMod>,
    data: &ratatui_shell::HerdrData,
    sink: &Arc<Mutex<Option<Arc<dyn Fn(Value) + Send + Sync>>>>,
    async_host: &mut PanelAsync,
) {
    let mut events = Vec::new();
    let mut any_changed = false;
    for (name, panel) in mods.iter_mut() {
        if panel.watcher.data() == data {
            continue;
        }
        panel.watcher.set_data(data.clone());
        panel.watcher.poll();
        let (changed, ignored, notifies) =
            panel_refresh(name, panel, async_host);
        events.extend(notifies);
        if changed {
            any_changed = true;
            events.push(panel_changed_event(name, panel, &ignored));
        }
    }
    panel_emit(sink, events, any_changed);
}

/// Open (or reuse) the backend instance and return its
/// current tree. The instance is fed the latest live
/// `HerdrData` (refs #686 slice 0) at creation and on
/// every verb; between verbs the host ticker polls
/// timers and data push re-renders on hc change.
fn panel_open(
    mods: &mut HashMap<String, PanelMod>,
    entry: &ModEntry,
    data: &ratatui_shell::HerdrData,
    async_host: &mut PanelAsync,
) -> Result<PanelOutcome, String> {
    let key = entry.panel_key();
    if !mods.contains_key(&key) {
        let path = entry.path.as_ref().ok_or_else(|| {
            format!(
                "mod: {} has no entry file for a panel: {}",
                entry.name,
                entry.error.as_deref().unwrap_or("not installed")
            )
        })?;
        // Host-requests watcher (refs #686 async): JS
        // async bindings queue instead of rejecting.
        let watcher =
            ratatui_shell::ModWatcher::new_with_host_requests(
                path.clone(),
                data.clone(),
            )
        .map_err(|e| {
            format!("mod: panel {} failed to load: {e}", entry.name)
        })?;
        mods.insert(
            key.clone(),
            PanelMod {
                watcher,
                badge: None,
                tree: Value::Null,
                label: entry.label.clone(),
                inflight: 0,
                name: entry.name.clone(),
                dir: entry.dir.clone(),
            },
        );
    }
    let panel = mods.get_mut(&entry.panel_key()).unwrap();
    panel.label = entry.label.clone();
    if panel.watcher.data() != data {
        panel.watcher.set_data(data.clone());
    }
    panel.watcher.poll();
    let (changed, ignored, notifies) =
        panel_refresh(&entry.panel_key(), panel, async_host);
    let tree = panel.tree.clone();
    Ok(PanelOutcome {
        tree,
        badge: panel.badge.clone(),
        changed,
        closed: false,
        ignored_effects: ignored,
        notifies,
    })
}

/// Dispatch one button action id from the current tree.
/// Unknown id is an explicit error. `close`/`quit` stop
/// the backend instance.
fn panel_action(
    mods: &mut HashMap<String, PanelMod>,
    entry: &ModEntry,
    id: &str,
    data: &ratatui_shell::HerdrData,
    async_host: &mut PanelAsync,
) -> Result<PanelOutcome, String> {
    let _ = panel_open(mods, entry, data, async_host)?;
    let panel = mods.get_mut(&entry.panel_key()).unwrap();
    let root = panel.watcher.asset_root();
    let (rows, _) = panel_rows(&panel.watcher.node, Some(&root));
    let known = panel_row_ids(&rows, "button")
        .iter()
        .any(|b| b == id);
    if !known {
        return Err(format!(
            "mod: {} panel has no button {id}",
            entry.name
        ));
    }
    if id == "close" || id == "quit" {
        let badge = panel.badge.clone();
        let tree = panel.tree.clone();
        let generation = panel.watcher.generation();
        mods.remove(&entry.panel_key());
        // Child sessions die with the panel (refs #812).
        ratatui_shell::child::kill_owner(&format!(
            "panel:{}:{generation}",
            entry.panel_key()
        ));
        return Ok(PanelOutcome {
            tree,
            badge,
            changed: true,
            closed: true,
            ignored_effects: Vec::new(),
            notifies: Vec::new(),
        });
    }
    panel.watcher.click(id);
    panel.watcher.poll();
    let (changed, ignored, notifies) =
        panel_refresh(&entry.panel_key(), panel, async_host);
    let tree = panel.tree.clone();
    Ok(PanelOutcome {
        tree,
        badge: panel.badge.clone(),
        changed,
        closed: false,
        ignored_effects: ignored,
        notifies,
    })
}

/// Submit one input value to the backend instance
/// (refs #673 B2): `set` replaces the field (change
/// fires), then `submit` fires — exactly the TUI Enter
/// path through `ModWatcher::input`. Unknown input id is
/// an explicit error; value cleaned/capped server-side.
fn panel_input(
    mods: &mut HashMap<String, PanelMod>,
    entry: &ModEntry,
    id: &str,
    value: &str,
    data: &ratatui_shell::HerdrData,
    async_host: &mut PanelAsync,
) -> Result<PanelOutcome, String> {
    let _ = panel_open(mods, entry, data, async_host)?;
    let panel = mods.get_mut(&entry.panel_key()).unwrap();
    let root = panel.watcher.asset_root();
    let (rows, _) = panel_rows(&panel.watcher.node, Some(&root));
    // Multiline-ness comes from the tree, not the wire.
    fn find_input<'a>(rows: &'a [Value], id: &str) -> Option<&'a Value> {
        rows.iter().find_map(|r| {
            if r.get("kind").and_then(Value::as_str) == Some("input")
                && r.get("id").and_then(Value::as_str) == Some(id)
            {
                Some(r)
            } else {
                r.get("rows")
                    .and_then(Value::as_array)
                    .and_then(|inner| find_input(inner, id))
            }
        })
    }
    let Some(row) = find_input(&rows, id) else {
        return Err(format!(
            "mod: {} panel has no input {id}",
            entry.name
        ));
    };
    let multiline =
        row.get("multiline").and_then(Value::as_bool) == Some(true);
    let clean = panel_input_value(value, multiline);
    if !panel.watcher.input(id, "set", &clean)
        || !panel.watcher.input(id, "submit", "")
    {
        return Err(format!(
            "mod: {} panel input {id} not dispatchable              (no QuickJS input state)",
            entry.name
        ));
    }
    panel.watcher.poll();
    let (changed, ignored, notifies) =
        panel_refresh(&entry.panel_key(), panel, async_host);
    let tree = panel.tree.clone();
    Ok(PanelOutcome {
        tree,
        badge: panel.badge.clone(),
        changed,
        closed: false,
        ignored_effects: ignored,
        notifies,
    })
}

/// Per-connection frontend state (refs #626): who this
/// frontend says it is, which pane it focuses, which space
/// it views. Never shared between connections — two
/// frontends focus independently.
#[derive(Debug, Clone, PartialEq)]
pub struct FrontendState {
    pub name: String,
    pub focus: Option<String>,
    pub space: Option<String>,
}

impl Default for FrontendState {
    fn default() -> Self {
        FrontendState {
            name: "frontend".into(),
            focus: None,
            space: None,
        }
    }
}

/// One-writer HANDOVER ownership (refs #626): the single
/// frontend connection allowed to `send` into `pane`.
/// `owner_id` is the connection id (never on the wire);
/// `owner` is its hello frontend name.
#[derive(Debug, Clone, PartialEq)]
pub struct Handover {
    pub pane: String,
    pub owner_id: u64,
    pub owner: String,
    /// Unix seconds when granted.
    pub since: u64,
}

impl Handover {
    pub fn to_value(&self) -> Value {
        json!({
            "pane": self.pane,
            "owner": self.owner,
            "since": self.since,
        })
    }
}

/// Ask/send payload cap, bytes (refs #626).
const PAYLOAD_LIMIT: usize = 65_536;

/// One live reach lease into a pane (refs #592): who is
/// reading / co-working there. Actor is the reaching
/// pane's address when hc reports it, else unknown.
#[derive(Debug, Clone, PartialEq)]
pub struct ReachInfo {
    pub actor: Option<String>,
    pub write: bool,
}

/// Effective session name for socket naming: explicit
/// override, else $HC_SESSION, else `default` (same order
/// as hc discovery).
fn effective_session(session_override: Option<&str>) -> String {
    session_override
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            std::env::var("HC_SESSION")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "default".into())
        })
}

/// Default headless socket: `$XDG_RUNTIME_DIR/herdr-rtui/
/// <session>.sock`, else `${XDG_STATE_HOME:-~/.local/state}/
/// herdr-rtui/<session>.sock`. The session name becomes a
/// path component, so it is allowlisted exactly like hc
/// session names; an invalid name is a clear error, never
/// a path escape.
pub fn default_socket_path(session_override: Option<&str>) -> Result<PathBuf, String> {
    let session = effective_session(session_override);
    if !hc::valid_session_name(&session) {
        return Err(format!(
            "headless: session name {session:?} rejected \
             (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, max 64)"
        ));
    }
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
    {
        return Ok(PathBuf::from(dir)
            .join("herdr-rtui")
            .join(format!("{session}.sock")));
    }
    let state = match std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        // Windows has no XDG/HOME by default: per-user local app data
        // (%LOCALAPPDATA%) is the valid home for a runtime socket file,
        // with %USERPROFILE% as the home fallback (refs #707).
        None => match std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => {
                let home = std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .or_else(|| std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
                    .ok_or("headless: no XDG_RUNTIME_DIR, XDG_STATE_HOME, LOCALAPPDATA, HOME or USERPROFILE for the socket path; pass --headless-socket")?;
                PathBuf::from(home).join(".local").join("state")
            }
        },
    };
    Ok(state.join("herdr-rtui").join(format!("{session}.sock")))
}

/// Stable space id for the wire: machine + identity kind +
/// identity (repo common dir / exact dir / legacy name),
/// so two same-label spaces never collide and a frontend
/// can key rows by it across snapshots.
fn space_wire_id(id: &crate::SpaceId) -> String {
    let kind = match id.kind() {
        2 => "repo",
        1 => "dir",
        _ => "name",
    };
    format!("{}/{kind}:{}", id.machine, id.identity())
}

/// Build the full snapshot object (without request `id`)
/// from an hc snapshot. Pure: unit-testable from a fixture.
/// A non-live snapshot yields empty arrays — demo terminals
/// are never dressed up as real panes.
pub fn snapshot_value(
    snap: &hc::Snapshot,
    reaches: &HashMap<String, ReachInfo>,
    handover: Option<&Handover>,
    mods: &[ModEntry],
) -> Value {
    let mods_value: Vec<Value> =
        mods.iter().map(ModEntry::to_value).collect();
    let handover_value = handover
        .map(Handover::to_value)
        .unwrap_or(Value::Null);
    if !snap.live {
        return json!({
            "type": "snapshot",
            "version": PROTOCOL_VERSION,
            "live": false,
            "source": "hc not connected (headless does not auto-launch hc)",
            "diagnostic": snap.diagnostic,
            "machines": [],
            "spaces": [],
            "panes": [],
            // Mods are config truth, known even with no hc.
            "mods": mods_value,
            "handover": handover_value,
        });
    }
    let machines: Vec<Value> = crate::machine_nodes(snap)
        .iter()
        .map(|node| {
            let state = match node.state {
                crate::MachineState::Connected => "connected",
                crate::MachineState::Unreachable => "unreachable",
                crate::MachineState::Local => "local",
                crate::MachineState::Unknown => "unknown",
            };
            json!({
                "id": node.id,
                "label": node.label,
                "status": state,
                "pane_status": node.status,
                "panes": node.terminals,
                "agents": node.agents,
            })
        })
        .collect();
    // Spaces derived exactly like the TUI (machine + repo /
    // exact dir / legacy name), first-seen order, no
    // synthetic empty space: no panes means no spaces.
    let mut spaces: Vec<Value> = Vec::new();
    let mut space_pos: HashMap<String, usize> = HashMap::new();
    let mut panes: Vec<Value> = Vec::new();
    for t in &snap.terminals {
        let sid = crate::terminal_space_id(snap, t);
        let wire = space_wire_id(&sid);
        let pos = match space_pos.get(&wire) {
            Some(&i) => i,
            None => {
                spaces.push(json!({
                    "id": wire,
                    "label": sid.name,
                    "machine": sid.machine,
                    "dir": sid.dir,
                    "status": Value::Null,
                    "panes": 0,
                }));
                space_pos.insert(wire.clone(), spaces.len() - 1);
                spaces.len() - 1
            }
        };
        let count = spaces[pos]["panes"].as_u64().unwrap_or(0) + 1;
        spaces[pos]["panes"] = json!(count);
        if crate::status_rank(t.status.as_deref())
            > crate::status_rank(spaces[pos]["status"].as_str())
        {
            spaces[pos]["status"] = json!(t.status);
        }
        // Agent: kind only when detection actually knows
        // one; reach only when hc reported a live lease
        // into this pane. Never guessed.
        let kind = t.agent_name.clone().or_else(|| {
            crate::ask_is_agent(t).then(|| crate::ask_agent_label(t))
        });
        let reach = reaches.get(&t.address);
        let agent = if kind.is_some() || reach.is_some() {
            json!({
                "kind": kind,
                "reach": reach.map(|r| {
                    if r.write { "co-working" } else { "reading" }
                }),
                "reach_actor": reach.and_then(|r| r.actor.clone()),
            })
        } else {
            Value::Null
        };
        panes.push(json!({
            "address": t.address,
            "label": t.name_override.clone()
                .unwrap_or_else(|| crate::pane_title_name(t).to_string()),
            "cwd": t.root_cwd.clone().or_else(|| t.cwd.clone()),
            "status": t.status,
            "machine": crate::terminal_machine_id(snap, t),
            "space": wire,
            "agent": agent,
        }));
    }
    json!({
        "type": "snapshot",
        "version": PROTOCOL_VERSION,
        "live": true,
        "source": snap.source,
        "machines": machines,
        "spaces": spaces,
        "panes": panes,
        "mods": mods_value,
        // Current one-writer owner, or honest null when
        // nobody holds handover.
        "handover": handover_value,
    })
}

/// Pane statuses by address, for notify transition checks.
fn pane_statuses(snap: &Value) -> HashMap<String, (Option<String>, String)> {
    let mut out = HashMap::new();
    if let Some(panes) = snap.get("panes").and_then(Value::as_array) {
        for p in panes {
            if let Some(addr) = p.get("address").and_then(Value::as_str) {
                out.insert(
                    addr.to_string(),
                    (
                        p.get("status")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        p.get("label")
                            .and_then(Value::as_str)
                            .unwrap_or(addr)
                            .to_string(),
                    ),
                );
            }
        }
    }
    out
}

/// Notify events for panes that transitioned into
/// `blocked` (the needs-you status the TUI already
/// treats as notify-worthy). Already-blocked at first
/// snapshot is state, not a transition: the caller
/// passes the previous map, and startup passes itself.
pub fn notify_events(
    prev: &HashMap<String, (Option<String>, String)>,
    next: &Value,
) -> Vec<Value> {
    let mut out = Vec::new();
    for (addr, (status, label)) in pane_statuses(next) {
        let was = prev.get(&addr).and_then(|(s, _)| s.as_deref());
        if status.as_deref() == Some("blocked") && was != Some("blocked") {
            out.push(json!({
                "type": "event",
                "event": "notify",
                "pane": addr,
                "status": "blocked",
                "label": label,
            }));
        }
    }
    out.sort_by(|a, b| {
        a["pane"].as_str().cmp(&b["pane"].as_str())
    });
    out
}

/// Error reply, id echoed.
fn error_reply(id: &Value, error: String) -> Value {
    json!({"id": id, "type": "error", "error": error})
}

/// Snapshot JSON helpers (refs #626): commands resolve
/// panes/spaces against the same snapshot the frontend
/// sees, so an address the snapshot does not name is an
/// error, never a guess at hc state.
fn snapshot_live(snapshot: &Value) -> bool {
    snapshot.get("live").and_then(Value::as_bool) == Some(true)
}

fn find_pane<'a>(snapshot: &'a Value, address: &str) -> Option<&'a Value> {
    snapshot
        .get("panes")
        .and_then(Value::as_array)?
        .iter()
        .find(|p| p.get("address").and_then(Value::as_str) == Some(address))
}

fn find_space<'a>(snapshot: &'a Value, id: &str) -> Option<&'a Value> {
    snapshot
        .get("spaces")
        .and_then(Value::as_array)?
        .iter()
        .find(|sp| sp.get("id").and_then(Value::as_str) == Some(id))
}

fn pane_space(pane: &Value) -> Option<&str> {
    pane.get("space").and_then(Value::as_str)
}

fn pane_label(pane: &Value) -> String {
    pane.get("label")
        .and_then(Value::as_str)
        .unwrap_or_else(|| {
            pane.get("address").and_then(Value::as_str).unwrap_or("")
        })
        .to_string()
}

/// Space display label for ask framing; falls back to the
/// space id when the snapshot names no label.
fn space_label(snapshot: &Value, space_id: &str) -> String {
    find_space(snapshot, space_id)
        .and_then(|sp| sp.get("label").and_then(Value::as_str))
        .filter(|l| !l.is_empty())
        .unwrap_or(space_id)
        .to_string()
}

/// Format a `send` payload (refs #626). Pure, so the exact
/// framing is unit-testable without hc:
/// - text: the text as-is;
/// - file: `[file] <path>` plus the note on the next line;
/// - selection: `[selection]`, `[selection <path>]`, or
///   `[selection <path>:<start>-<end>]` header, then text.
pub fn format_send_payload(
    kind: &str,
    text: Option<&str>,
    path: Option<&str>,
    range: Option<&Value>,
) -> Result<String, String> {
    let payload = match kind {
        "text" => match text {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => return Err("send: text required for kind text".into()),
        },
        "file" => {
            let path = match path {
                Some(p) if !p.trim().is_empty() => p,
                _ => return Err("send: path required for kind file".into()),
            };
            match text {
                Some(t) if !t.is_empty() => format!("[file] {path}\n{t}"),
                _ => format!("[file] {path}"),
            }
        }
        "selection" => {
            let text = match text {
                Some(t) if !t.is_empty() => t,
                _ => {
                    return Err(
                        "send: text required for kind selection".into()
                    )
                }
            };
            let path = path.filter(|p| !p.trim().is_empty());
            let header = match (path, range) {
                (Some(p), Some(r)) => {
                    let start = r.get("start").and_then(Value::as_u64);
                    let end = r.get("end").and_then(Value::as_u64);
                    match (start, end) {
                        (Some(start), Some(end)) if end >= start => {
                            format!("[selection {p}:{start}-{end}]")
                        }
                        (Some(start), Some(end)) => {
                            return Err(format!(
                                "send: selection range end {end} \
                                 is before start {start}"
                            ))
                        }
                        _ => {
                            return Err(
                                "send: selection range needs numeric \
                                 start and end"
                                    .into(),
                            )
                        }
                    }
                }
                (Some(p), None) => format!("[selection {p}]"),
                // Range without a path (untitled buffer):
                // keep the range, invent no path.
                (None, Some(r)) => {
                    let start = r.get("start").and_then(Value::as_u64);
                    let end = r.get("end").and_then(Value::as_u64);
                    match (start, end) {
                        (Some(start), Some(end)) if end >= start => {
                            format!("[selection {start}-{end}]")
                        }
                        (Some(start), Some(end)) => {
                            return Err(format!(
                                "send: selection range end {end} \
                                 is before start {start}"
                            ))
                        }
                        _ => {
                            return Err(
                                "send: selection range needs numeric \
                                 start and end"
                                    .into(),
                            )
                        }
                    }
                }
                (None, None) => "[selection]".to_string(),
            };
            format!("{header}\n{text}")
        }
        other => {
            return Err(format!(
                "send: unknown kind {other} \
                 (expected text, file, or selection)"
            ))
        }
    };
    if payload.len() > PAYLOAD_LIMIT {
        return Err(format!(
            "send: payload too large ({} bytes, max {PAYLOAD_LIMIT})",
            payload.len()
        ));
    }
    Ok(payload)
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Release handover when its owner disconnects (refs
/// #626): returns the `handover.changed` broadcast event
/// to send, or None when this connection held nothing.
/// Pure over the mutex so the disconnect rule is testable
/// outside the socket loop.
pub fn release_handover_on_disconnect(
    handover: &Mutex<Option<Handover>>,
    conn_id: u64,
) -> Option<Value> {
    let mut guard = handover.lock().unwrap();
    if guard.as_ref().is_some_and(|h| h.owner_id == conn_id) {
        *guard = None;
        Some(json!({
            "type": "event",
            "event": "handover.changed",
            "handover": Value::Null,
            "reason": "disconnect",
        }))
    } else {
        None
    }
}

/// Answer one request line (refs #617, commands #626).
/// `snapshot` is the current full snapshot object;
/// `frontend` is this connection's state; `handover` is
/// the shared one-writer state; `deliver(pane, text)`
/// submits a line to a pane (hc `terminal.send` in the
/// server, a fake in tests); `spawn(cwd)` opens a terminal
/// and may report its pane address.
///
/// Returns `(reply, self_events, broadcast_events)`: the
/// reply goes to this client first, then self events
/// (focus/space changed) to this client only, then
/// broadcast events (handover changed) to every client —
/// the handover owner included, so all frontends render
/// ownership from the same event.
///
/// Unknown fields are ignored everywhere; an unknown verb
/// is an error naming the verb; malformed JSON is an
/// error and the connection stays open.
#[allow(clippy::too_many_arguments)]
pub fn handle_request(
    line: &str,
    snapshot: &Value,
    frontend: &mut FrontendState,
    conn_id: u64,
    handover: &Mutex<Option<Handover>>,
    deliver: &dyn Fn(&str, &str) -> Result<(), String>,
    spawn: &dyn Fn(Option<&str>) -> Result<Option<String>, String>,
    mods: &[ModEntry],
    open_mod: &dyn Fn(&str) -> Result<Option<String>, String>,
    panel: &PanelHost,
) -> (Value, Vec<Value>, Vec<Value>) {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return (
                error_reply(&Value::Null, format!("malformed JSON: {e}")),
                Vec::new(),
                Vec::new(),
            );
        }
    };
    let id = v.get("id").cloned().unwrap_or(Value::Null);
    let verb = v.get("type").and_then(Value::as_str);
    // Commands need real panes to act on; with no live hc
    // snapshot they error by name instead of guessing.
    // `mod panel` / `panel-action` run in the backend
    // panel host and need no hc; `mod open` spawns a pane
    // and does. Every other command needs live panes.
    let mod_needs_live = verb == Some("mod")
        && !matches!(
            v.get("action").and_then(Value::as_str),
            Some("panel" | "panel-action" | "panel-input")
        );
    if (matches!(
        verb,
        Some(
            "focus" | "space" | "ask" | "send" | "handover"
                | "open-terminal"
        )
    ) || mod_needs_live)
        && !snapshot_live(snapshot)
    {
        return (
            error_reply(
                &id,
                format!(
                    "hc not connected: {} needs a live hc snapshot",
                    verb.unwrap_or("")
                ),
            ),
            Vec::new(),
            Vec::new(),
        );
    }
    let (reply, self_events, broadcast_events) = match verb {
        Some("hello") => {
            if let Some(ver) = v.get("version") {
                if ver.as_u64() != Some(PROTOCOL_VERSION) {
                    return (
                        error_reply(
                            &id,
                            format!(
                                "unsupported protocol version: {ver} \
                                 (server speaks {PROTOCOL_VERSION})"
                            ),
                        ),
                        Vec::new(),
                        Vec::new(),
                    );
                }
            }
            // Record who this frontend is (ask framing,
            // handover owner). Trimmed, capped, defaulted —
            // never trusted beyond a display label.
            if let Some(name) = v.get("frontend").and_then(Value::as_str) {
                let name: String =
                    name.trim().chars().take(64).collect();
                if !name.is_empty() {
                    frontend.name = name;
                }
            }
            (
                json!({
                    "id": id,
                    "type": "hello",
                    "version": PROTOCOL_VERSION,
                    "capabilities": [
                        "snapshot", "events", "notify", "focus",
                        "ask", "send", "handover", "space",
                        "open-terminal", "mods", "panel",
                        "web", "daemon-info", "cards", "desktop",
                    ],
                    "read_only": false,
                    "frontend": frontend.name,
                }),
                Vec::new(),
                Vec::new(),
            )
        }
        Some("snapshot") => {
            let mut out = snapshot.clone();
            out["id"] = id;
            // Overlay current ownership + this frontend's
            // own state; the stored snapshot is shared.
            out["handover"] = handover
                .lock()
                .unwrap()
                .as_ref()
                .map(Handover::to_value)
                .unwrap_or(Value::Null);
            // Live panel badge wins over declared state
            // for a running backend panel mod (#673 B1).
            if out.get("mods").is_none() {
                out["mods"] = Value::Array(
                    mods.iter().map(ModEntry::to_value).collect(),
                );
            }
            if let Some(list) =
                out.get_mut("mods").and_then(Value::as_array_mut)
            {
                for m in list.iter_mut() {
                    if let Some(name) =
                        m.get("name").and_then(Value::as_str)
                    {
                        let key = match m
                            .get("dir")
                            .and_then(Value::as_str)
                        {
                            Some(dir) => format!("{name}\0{dir}"),
                            None => name.to_string(),
                        };
                        if let Some(badge) = panel.badge(&key) {
                            m["badge"] = json!(badge);
                            if let Some(state) = m
                                .get_mut("state")
                                .and_then(Value::as_array_mut)
                            {
                                if !state.iter().any(|x| {
                                    x.as_str() == Some("panel")
                                }) {
                                    state.push(json!("panel"));
                                }
                            }
                        }
                    }
                }
            }
            out["frontend"] = json!({
                "name": frontend.name,
                "focus": frontend.focus,
                "space": frontend.space,
            });
            (out, Vec::new(), Vec::new())
        }
        Some("desktop-approve") => {
            // Human approval from a face (refs #820):
            // exact plan id+hash or named refusal.
            let plan_id = v.get("planId").and_then(Value::as_str).unwrap_or("");
            let hash = v.get("hash").and_then(Value::as_str).unwrap_or("");
            match ratatui_shell::desktop::approve(plan_id, hash) {
                Ok(result) => (
                    json!({"id": id, "type": "ok",
                           "verb": "desktop-approve",
                           "result": result}),
                    Vec::new(), Vec::new(),
                ),
                Err(e) => (error_reply(&id, e), Vec::new(), Vec::new()),
            }
        }
        Some("focus") => {
            let pane = match v.get("pane").and_then(Value::as_str) {
                Some(p) => p.to_string(),
                None => {
                    return (
                        error_reply(
                            &id,
                            "focus: pane required (string)".into(),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            let found = match find_pane(snapshot, &pane) {
                Some(p) => p,
                None => {
                    return (
                        error_reply(
                            &id,
                            format!("focus: unknown pane {pane}"),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            let space = pane_space(found).map(str::to_string);
            frontend.focus = Some(pane.clone());
            frontend.space = space.clone();
            (
                json!({
                    "id": id, "type": "ok", "verb": "focus",
                    "pane": pane,
                }),
                vec![json!({
                    "type": "event", "event": "focus.changed",
                    "pane": pane, "space": space,
                })],
                Vec::new(),
            )
        }
        Some("space") => {
            if let Some(action) = v.get("action") {
                if action.as_str() != Some("switch") {
                    return (
                        error_reply(
                            &id,
                            format!(
                                "space: unknown action {action} \
                                 (only switch)"
                            ),
                        ),
                        Vec::new(),
                        Vec::new(),
                    );
                }
            }
            let space = match v.get("space").and_then(Value::as_str) {
                Some(s) => s.to_string(),
                None => {
                    return (
                        error_reply(
                            &id,
                            "space: space required (string)".into(),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            if find_space(snapshot, &space).is_none() {
                return (
                    error_reply(
                        &id,
                        format!("space: unknown space {space}"),
                    ),
                    Vec::new(),
                    Vec::new(),
                );
            }
            // Viewing a space moves no focus: focus stays
            // on its pane until the frontend focuses anew.
            frontend.space = Some(space.clone());
            (
                json!({
                    "id": id, "type": "ok", "verb": "space",
                    "space": space,
                }),
                vec![json!({
                    "type": "event", "event": "space.changed",
                    "space": space,
                })],
                Vec::new(),
            )
        }
        Some("ask") => {
            let text = match v.get("text").and_then(Value::as_str) {
                Some(t) if !t.trim().is_empty() => t,
                _ => {
                    return (
                        error_reply(
                            &id,
                            "ask: text required (non-empty)".into(),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            if text.len() > PAYLOAD_LIMIT {
                return (
                    error_reply(
                        &id,
                        format!(
                            "ask: text too large ({} bytes, \
                             max {PAYLOAD_LIMIT})",
                            text.len()
                        ),
                    ),
                    Vec::new(),
                    Vec::new(),
                );
            }
            // Target: explicit pane, else the master agent
            // of the frontend's space (focused agent wins,
            // else first known agent in that space).
            let target: &Value = if let Some(p) = v.get("pane") {
                let pane = match p.as_str() {
                    Some(p) => p,
                    None => {
                        return (
                            error_reply(
                                &id,
                                "ask: pane must be a string".into(),
                            ),
                            Vec::new(),
                            Vec::new(),
                        )
                    }
                };
                match find_pane(snapshot, pane) {
                    Some(found) => found,
                    None => {
                        return (
                            error_reply(
                                &id,
                                format!("ask: unknown pane {pane}"),
                            ),
                            Vec::new(),
                            Vec::new(),
                        )
                    }
                }
            } else {
                let space_id = frontend.space.clone().or_else(|| {
                    frontend
                        .focus
                        .as_deref()
                        .and_then(|f| find_pane(snapshot, f))
                        .and_then(pane_space)
                        .map(str::to_string)
                });
                let space_id = match space_id {
                    Some(s) => s,
                    None => {
                        return (
                            error_reply(
                                &id,
                                "no agent to ask: focus a pane, \
                                 switch space, or pass pane"
                                    .into(),
                            ),
                            Vec::new(),
                            Vec::new(),
                        )
                    }
                };
                let agents: Vec<&Value> = snapshot
                    .get("panes")
                    .and_then(Value::as_array)
                    .map(|panes| {
                        panes
                            .iter()
                            .filter(|p| {
                                pane_space(p) == Some(space_id.as_str())
                                    && p.get("agent")
                                        .and_then(|a| a.get("kind"))
                                        .is_some_and(Value::is_string)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let picked = frontend
                    .focus
                    .as_deref()
                    .and_then(|f| {
                        agents.iter().copied().find(|p| {
                            p.get("address").and_then(Value::as_str)
                                == Some(f)
                        })
                    })
                    .or_else(|| agents.first().copied());
                match picked {
                    Some(p) => p,
                    None => {
                        return (
                            error_reply(
                                &id,
                                format!(
                                    "no agent to ask in space \
                                     {space_id}: no pane with a \
                                     known agent kind (pass pane \
                                     to ask a specific pane)"
                                ),
                            ),
                            Vec::new(),
                            Vec::new(),
                        )
                    }
                }
            };
            let address = target
                .get("address")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let label = pane_label(target);
            let space_name = pane_space(target)
                .map(|sid| space_label(snapshot, sid))
                .unwrap_or_default();
            // Ask framing: who asks, from which space, as a
            // human — the agent must never mistake this for
            // another agent's reach message. No handover
            // guard: asking is always allowed.
            let formatted = format!(
                "[ask · {} · {space_name} · human] {text}",
                frontend.name
            );
            match deliver(&address, &formatted) {
                Ok(()) => (
                    json!({
                        "id": id, "type": "ok", "verb": "ask",
                        "pane": address, "label": label,
                    }),
                    Vec::new(),
                    Vec::new(),
                ),
                Err(e) => (
                    error_reply(
                        &id,
                        format!("ask to pane {address} failed: {e}"),
                    ),
                    Vec::new(),
                    Vec::new(),
                ),
            }
        }
        Some("send") => {
            let pane = match v.get("pane").and_then(Value::as_str) {
                Some(p) => p.to_string(),
                None => {
                    return (
                        error_reply(
                            &id,
                            "send: pane required (string)".into(),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            if find_pane(snapshot, &pane).is_none() {
                return (
                    error_reply(
                        &id,
                        format!("send: unknown pane {pane}"),
                    ),
                    Vec::new(),
                    Vec::new(),
                );
            }
            let kind = match v.get("kind").and_then(Value::as_str) {
                Some(k) => k.to_string(),
                None => {
                    return (
                        error_reply(
                            &id,
                            "send: kind required (text, file, or \
                             selection)"
                                .into(),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            for field in ["text", "path"] {
                if v.get(field).is_some_and(|f| !f.is_string()) {
                    return (
                        error_reply(
                            &id,
                            format!("send: {field} must be a string"),
                        ),
                        Vec::new(),
                        Vec::new(),
                    );
                }
            }
            let payload = match format_send_payload(
                &kind,
                v.get("text").and_then(Value::as_str),
                v.get("path").and_then(Value::as_str),
                v.get("range"),
            ) {
                Ok(p) => p,
                Err(e) => {
                    return (error_reply(&id, e), Vec::new(), Vec::new())
                }
            };
            // One-writer guard, before deliver: a pane
            // handed over to another frontend rejects send
            // (ask above has no such guard).
            {
                let guard = handover.lock().unwrap();
                if let Some(h) = guard.as_ref() {
                    if h.owner_id != conn_id && h.pane == pane {
                        return (
                            error_reply(
                                &id,
                                format!(
                                    "send blocked: pane {pane} is \
                                     handed over to {} (one \
                                     writer); ask is still allowed",
                                    h.owner
                                ),
                            ),
                            Vec::new(),
                            Vec::new(),
                        );
                    }
                }
            }
            match deliver(&pane, &payload) {
                Ok(()) => (
                    json!({
                        "id": id, "type": "ok", "verb": "send",
                        "pane": pane, "kind": kind,
                    }),
                    Vec::new(),
                    Vec::new(),
                ),
                Err(e) => (
                    error_reply(
                        &id,
                        format!("send to pane {pane} failed: {e}"),
                    ),
                    Vec::new(),
                    Vec::new(),
                ),
            }
        }
        Some("handover") => {
            let action = v.get("action").and_then(Value::as_str);
            match action {
                Some("request") => {
                    let pane =
                        match v.get("pane").and_then(Value::as_str) {
                            Some(p) => p.to_string(),
                            None => {
                                return (
                                    error_reply(
                                        &id,
                                        "handover: pane required \
                                         (string)"
                                            .into(),
                                    ),
                                    Vec::new(),
                                    Vec::new(),
                                )
                            }
                        };
                    if find_pane(snapshot, &pane).is_none() {
                        return (
                            error_reply(
                                &id,
                                format!(
                                    "handover: unknown pane {pane}"
                                ),
                            ),
                            Vec::new(),
                            Vec::new(),
                        );
                    }
                    let mut guard = handover.lock().unwrap();
                    if let Some(h) = guard.as_ref() {
                        if h.owner_id != conn_id {
                            return (
                                error_reply(
                                    &id,
                                    format!(
                                        "handover held by {} on \
                                         pane {}; not stealing \
                                         (one writer)",
                                        h.owner, h.pane
                                    ),
                                ),
                                Vec::new(),
                                Vec::new(),
                            );
                        }
                    }
                    // Held by nobody, or by this connection:
                    // grant. Requesting a different pane while
                    // already holding one moves the handover
                    // (the old pane is released implicitly) —
                    // one writer, one pane, no leak.
                    let held = Handover {
                        pane: pane.clone(),
                        owner_id: conn_id,
                        owner: frontend.name.clone(),
                        since: now_unix_secs(),
                    };
                    let value = held.to_value();
                    *guard = Some(held);
                    drop(guard);
                    (
                        json!({
                            "id": id, "type": "ok",
                            "verb": "handover",
                            "action": "request", "pane": pane,
                            "owner": frontend.name,
                        }),
                        Vec::new(),
                        vec![json!({
                            "type": "event",
                            "event": "handover.changed",
                            "handover": value,
                        })],
                    )
                }
                Some("release") => {
                    let mut guard = handover.lock().unwrap();
                    match guard.as_ref() {
                        None => (
                            error_reply(
                                &id,
                                "handover: nothing held".into(),
                            ),
                            Vec::new(),
                            Vec::new(),
                        ),
                        Some(h) if h.owner_id != conn_id => (
                            error_reply(
                                &id,
                                format!(
                                    "handover held by {} on pane \
                                     {}; only the owner can \
                                     release it",
                                    h.owner, h.pane
                                ),
                            ),
                            Vec::new(),
                            Vec::new(),
                        ),
                        Some(h) => {
                            let pane = h.pane.clone();
                            *guard = None;
                            drop(guard);
                            (
                                json!({
                                    "id": id, "type": "ok",
                                    "verb": "handover",
                                    "action": "release",
                                    "pane": pane,
                                    "owner": frontend.name,
                                }),
                                Vec::new(),
                                vec![json!({
                                    "type": "event",
                                    "event": "handover.changed",
                                    "handover": Value::Null,
                                })],
                            )
                        }
                    }
                }
                _ => (
                    error_reply(
                        &id,
                        "handover: action required (request or \
                         release)"
                            .into(),
                    ),
                    Vec::new(),
                    Vec::new(),
                ),
            }
        }
        Some("open-terminal") => {
            let given_space = match v.get("space") {
                Some(s) => match s.as_str() {
                    Some(s) => Some(s.to_string()),
                    None => {
                        return (
                            error_reply(
                                &id,
                                "open-terminal: space must be a \
                                 string"
                                    .into(),
                            ),
                            Vec::new(),
                            Vec::new(),
                        )
                    }
                },
                None => None,
            };
            if let Some(space) = &given_space {
                if find_space(snapshot, space).is_none() {
                    return (
                        error_reply(
                            &id,
                            format!(
                                "open-terminal: unknown space \
                                 {space}"
                            ),
                        ),
                        Vec::new(),
                        Vec::new(),
                    );
                }
            }
            // cwd precedence: explicit, else focused pane's
            // cwd, else the given/frontend space's dir,
            // else hc's default (None).
            let cwd: Option<String> = match v.get("cwd") {
                Some(c) => {
                    let c = match c.as_str() {
                        Some(c) if !c.is_empty() => c.to_string(),
                        _ => {
                            return (
                                error_reply(
                                    &id,
                                    "open-terminal: cwd must be a \
                                     non-empty string"
                                        .into(),
                                ),
                                Vec::new(),
                                Vec::new(),
                            )
                        }
                    };
                    match std::fs::metadata(&c) {
                        Ok(m) if m.is_dir() => Some(c),
                        _ => {
                            return (
                                error_reply(
                                    &id,
                                    format!(
                                        "open-terminal: cwd {c} \
                                         does not exist or is not \
                                         a directory"
                                    ),
                                ),
                                Vec::new(),
                                Vec::new(),
                            )
                        }
                    }
                }
                None => frontend
                    .focus
                    .as_deref()
                    .and_then(|f| find_pane(snapshot, f))
                    .and_then(|p| {
                        p.get("cwd").and_then(Value::as_str)
                    })
                    .filter(|c| !c.is_empty())
                    .map(str::to_string)
                    .or_else(|| {
                        let space_id = given_space
                            .as_deref()
                            .or(frontend.space.as_deref())?;
                        find_space(snapshot, space_id)
                            .and_then(|sp| {
                                sp.get("dir").and_then(Value::as_str)
                            })
                            .filter(|d| !d.is_empty())
                            .map(str::to_string)
                    }),
            };
            match spawn(cwd.as_deref()) {
                Ok(Some(address)) => (
                    json!({
                        "id": id, "type": "ok",
                        "verb": "open-terminal",
                        "pane": address, "cwd": cwd,
                    }),
                    Vec::new(),
                    Vec::new(),
                ),
                Ok(None) => (
                    json!({
                        "id": id, "type": "ok",
                        "verb": "open-terminal",
                        "pane": Value::Null, "cwd": cwd,
                        "note": "spawned; pane address not \
                                 reported by hc, watch \
                                 snapshot.invalidated",
                    }),
                    Vec::new(),
                    Vec::new(),
                ),
                Err(e) => (
                    error_reply(
                        &id,
                        format!("open-terminal failed: {e}"),
                    ),
                    Vec::new(),
                    Vec::new(),
                ),
            }
        }
        Some("mod") => {
            // Universal mod command (refs #673):
            // {"type":"mod","action":"open","mod":"<name>"}
            // spawns a TUI pane (slice A);
            // {"action":"panel"} returns the declarative
            // panel tree from the backend instance and
            // {"action":"panel-action","id":"<button>"}
            // clicks it (slice B1). Action may be omitted
            // (= open). Unknown mod/command/button is an
            // explicit error, never a no-op.
            let action = match v.get("action") {
                None => "open",
                Some(a) => match a.as_str() {
                    Some(x @ ("open" | "panel" | "panel-action"
                        | "panel-input")) => x,
                    _ => {
                        return (
                            error_reply(
                                &id,
                                format!(
                                    "mod: unknown command {a} \
                                     (open, panel, panel-action, \
                                      panel-input)"
                                ),
                            ),
                            Vec::new(),
                            Vec::new(),
                        )
                    }
                },
            };
            let name = match v.get("mod").and_then(Value::as_str) {
                Some(n) if !n.trim().is_empty() => n.to_string(),
                _ => {
                    return (
                        error_reply(
                            &id,
                            "mod: mod required (string name)".into(),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            let want_dir =
                v.get("dir").and_then(Value::as_str);
            let entry = match mods.iter().find(|m| {
                m.name == name
                    && want_dir
                        .is_none_or(|d| m.dir.as_deref() == Some(d))
            }) {
                Some(e) => e,
                None => {
                    return (
                        error_reply(
                            &id,
                            format!("mod: unknown mod {name}"),
                        ),
                        Vec::new(),
                        Vec::new(),
                    )
                }
            };
            if action != "open" {
                if !entry.commands.iter().any(|c| c == "panel") {
                    return (
                        error_reply(
                            &id,
                            format!(
                                "mod: {name} cannot panel: {}",
                                entry
                                    .error
                                    .as_deref()
                                    .unwrap_or("no panel command")
                            ),
                        ),
                        Vec::new(),
                        Vec::new(),
                    );
                }
                // Single-writer lease (refs #692 slice 5):
                // panel open claims, action/input require
                // the lease; other frontends read only.
                let (is_writer, writer_owner) = panel
                    .claim_writer(entry, conn_id, &frontend.name);
                if action != "panel" && !is_writer {
                    return (
                        error_reply(
                            &id,
                            format!(
                                "mod: panel read-only: writer                                  is {writer_owner}                                  (single-writer, refs #692)"
                            ),
                        ),
                        Vec::new(),
                        Vec::new(),
                    );
                }
                let outcome = match action {
                    "panel" => panel.panel(entry),
                    "panel-action" => {
                        match v.get("button").and_then(Value::as_str) {
                            Some(button) => {
                                panel.action(entry, button)
                            }
                            None => Err(
                                "mod: panel-action button required \
                                 (string button id)"
                                    .into(),
                            ),
                        }
                    }
                    _ => match (
                        v.get("input").and_then(Value::as_str),
                        v.get("value").and_then(Value::as_str),
                    ) {
                        (Some(input), Some(value)) => {
                            panel.input(entry, input, value)
                        }
                        (None, _) => Err(
                            "mod: panel-input input required \
                             (string input id)"
                                .into(),
                        ),
                        (_, None) => Err(
                            "mod: panel-input value required \
                             (string value)"
                                .into(),
                        ),
                    },
                };
                return match outcome {
                    Ok(out) => {
                        let mut broadcast = out.notifies.clone();
                        if out.changed {
                            broadcast.push(json!({
                                "type": "event",
                                "event": "panel.changed",
                                "mod": name,
                                "dir": entry.dir,
                                "panel": out.tree,
                                "closed": out.closed,
                            }));
                            broadcast.push(json!({
                                "type": "event",
                                "event": "snapshot.invalidated",
                            }));
                        }
                        // panel.html rides once on panel
                        // open (refs #770); action/input
                        // replies and panel.changed stay
                        // snapshot-only.
                        let (panel_html, panel_html_refusal) =
                            if action == "panel" {
                                panel_html_for(entry)
                            } else {
                                (None, None)
                            };
                        let mut reply = json!({
                                "id": id, "type": "ok",
                                "verb": "mod", "action": action,
                                "mod": name, "label": entry.label,
                                "panel": out.tree,
                                "badge": out.badge,
                                "closed": out.closed,
                                "ignored_effects":
                                    out.ignored_effects,
                                "writer": is_writer,
                                "writer_owner": writer_owner,
                            });
                        if action == "panel" {
                            reply["panel_html"] = panel_html
                                .as_ref()
                                .map(PanelHtml::to_value)
                                .unwrap_or(Value::Null);
                            reply["panel_html_refusal"] =
                                json!(panel_html_refusal);
                        }
                        (reply, Vec::new(), broadcast)
                    }
                    Err(e) => {
                        (error_reply(&id, e), Vec::new(), Vec::new())
                    }
                };
            }
            if !entry.commands.iter().any(|c| c == "open") {
                return (
                    error_reply(
                        &id,
                        format!(
                            "mod: {name} cannot open: {}",
                            entry
                                .error
                                .as_deref()
                                .unwrap_or("no open command")
                        ),
                    ),
                    Vec::new(),
                    Vec::new(),
                );
            }
            // Project mods open by entry path (trusted
            // only — commands gate above); others by name.
            let open_ref = if entry.source == "project" {
                entry
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| name.clone())
            } else {
                name.clone()
            };
            match open_mod(&open_ref) {
                Ok(pane) => (
                    json!({
                        "id": id, "type": "ok", "verb": "mod",
                        "action": "open", "mod": name,
                        "label": entry.label, "pane": pane,
                        "note": if pane.is_none() {
                            json!("opened in a new pane; pane \
                                   address not reported by hc, \
                                   watch snapshot.invalidated")
                        } else {
                            Value::Null
                        },
                    }),
                    Vec::new(),
                    Vec::new(),
                ),
                Err(e) => (
                    error_reply(
                        &id,
                        format!("mod: open {name} failed: {e}"),
                    ),
                    Vec::new(),
                    Vec::new(),
                ),
            }
        }
        Some(other) => (
            error_reply(&id, format!("unknown verb: {other}")),
            Vec::new(),
            Vec::new(),
        ),
        None => (
            error_reply(&id, "unknown verb: (missing type)".into()),
            Vec::new(),
            Vec::new(),
        ),
    };
    (reply, self_events, broadcast_events)
}

/// Serve until Ctrl-C / SIGTERM. Non-Unix has no
/// transport yet: a clear error, never a fake server.
#[cfg(not(unix))]
pub fn run(_opts: HeadlessOpts) -> Result<(), String> {
    Err("headless: Unix-socket transport only; \
         Windows named pipe is later (UNVERIFIED)"
        .into())
}

#[cfg(unix)]
pub fn run(opts: HeadlessOpts) -> Result<(), String> {
    unix::run(opts)
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::io::{BufReader, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// Set by the SIGINT/SIGTERM handler; the accept loop
    /// polls it and cleans the socket file up on the way
    /// out. No new dependency for two signals.
    static STOP: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_signal(_sig: i32) {
        STOP.store(true, Ordering::SeqCst);
    }

    struct Shared {
        snapshot: Value,
        serialized: String,
        statuses: HashMap<String, (Option<String>, String)>,
        reaches: HashMap<String, ReachInfo>,
        clients: HashMap<u64, Arc<Mutex<UnixStream>>>,
        /// hc socket that answered the last refresh, for
        /// ask/send delivery; None when hc is not live.
        hc_socket_live: Option<PathBuf>,
        /// Base + project catalog for current pane cwds
        /// (refs #686), recomputed when cwds or the trust
        /// file change — discovery hashes, never per poll.
        catalog: Vec<ModEntry>,
        catalog_key: String,
    }

    type SharedState = Arc<Mutex<Shared>>;
    /// One-writer handover, shared by every connection
    /// and the refresh loop (its value rides the snapshot,
    /// so grant/release invalidates like any change).
    /// Lock order: refresh takes Shared then this; request
    /// handling takes only this — never the reverse.
    type HandoverState = Arc<Mutex<Option<Handover>>>;

    /// Bind the socket: create the parent dir, refuse to
    /// steal a live socket (probe connect), remove only a
    /// stale one, chmod 0600 (owner-only: the snapshot
    /// names panes, dirs and agents).
    fn bind_socket(path: &PathBuf) -> Result<UnixListener, String> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("headless: create {}: {e}", parent.display())
            })?;
        }
        // Bind first; only on AddrInUse probe whether the
        // existing socket is live (refuse) or stale
        // (remove + rebind). Probing first would race two
        // simultaneous starters into stealing each other.
        let listener = match UnixListener::bind(path) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if UnixStream::connect(path).is_ok() {
                    return Err(format!(
                        "headless: {} is already served by a live \
                         headless herdr-rtui; refusing to steal it",
                        path.display()
                    ));
                }
                std::fs::remove_file(path).map_err(|e| {
                    format!(
                        "headless: remove stale {}: {e}",
                        path.display()
                    )
                })?;
                UnixListener::bind(path).map_err(|e| {
                    format!("headless: bind {}: {e}", path.display())
                })?
            }
            Err(e) => {
                return Err(format!(
                    "headless: bind {}: {e}",
                    path.display()
                ));
            }
        };
        std::fs::set_permissions(
            path,
            std::fs::Permissions::from_mode(0o600),
        )
        .map_err(|e| format!("headless: chmod 0600 {}: {e}", path.display()))?;
        Ok(listener)
    }

    fn broadcast(shared: &SharedState, line: &str) {
        let clients: Vec<(u64, Arc<Mutex<UnixStream>>)> = {
            let guard = shared.lock().unwrap();
            guard
                .clients
                .iter()
                .map(|(id, w)| (*id, w.clone()))
                .collect()
        };
        // Write outside the shared lock; a dead or slow
        // client (2 s write timeout) is dropped and never
        // blocks the others or the refresh loop.
        let mut dead = Vec::new();
        for (id, writer) in clients {
            let ok = writer
                .lock()
                .map(|mut w| {
                    w.write_all(line.as_bytes())
                        .and_then(|_| w.write_all(b"\n"))
                        .is_ok()
                })
                .unwrap_or(false);
            if !ok {
                dead.push(id);
            }
        }
        if !dead.is_empty() {
            let mut guard = shared.lock().unwrap();
            for id in dead {
                guard.clients.remove(&id);
            }
        }
    }

    /// Re-snapshot from real hc and broadcast what
    /// changed: `notify` for blocked transitions first,
    /// then one `snapshot.invalidated` when the
    /// serialized snapshot actually changed (no fragile
    /// diff protocol in v1; frontends re-request).
    /// Returns the hc socket that answered, if any.
    fn refresh(
        shared: &SharedState,
        handover: &HandoverState,
        panel: &PanelHost,
        brain: &Arc<crate::web::Brain>,
        opts: &HeadlessOpts,
        hud: &crate::desktop::DesktopRuntime,
        first: bool,
    ) -> Option<PathBuf> {
        let mut snap = hc::snapshot_with(
            false,
            opts.hc_socket.as_deref(),
            opts.session.as_deref(),
        );
        crate::enrich_agent_detection(&mut snap, &opts.known_agents);
        // Pty snapshots for open panels (refs #686):
        // read-poll only terminals a panel tree shows.
        panel.fill_pty_outputs(&mut snap);
        // Live data for panel mods (refs #686 slice 0):
        // outside the shared lock — the host thread may
        // broadcast panel.changed, which locks shared.
        panel.set_data(panel_herdr_data(&snap, &opts.panel_data));
        panel.set_live(snap.socket.clone(), snap.live);
        // Desktop HUD phase (refs #811): daemon truth —
        // handover held wins, else hc liveness.
        hud.set_phase(crate::desktop::phase_for(
            snap.live,
            handover.lock().unwrap().is_some(),
        ));
        let socket = snap.socket.clone();
        // Project catalog (refs #686): key = pane cwds +
        // trust-file stamp, so a TUI trust decision or a
        // pane cd refreshes entries; hashing runs only
        // on key change, outside the shared lock.
        let cwds: Vec<String> = snap
            .terminals
            .iter()
            .filter_map(|t| t.root_cwd.clone().or_else(|| t.cwd.clone()))
            .collect();
        let trust_stamp = opts
            .project_cfg
            .as_ref()
            .map(|cfg| {
                let path = crate::config::project_trust_path(
                    &cfg.rtui_home,
                );
                std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .map(|t| format!("{t:?}"))
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let catalog_key =
            format!("{}|{trust_stamp}|{}", cwds.join("\n"), project_stamp(&cwds));
        let catalog = {
            let stale = shared.lock().unwrap().catalog_key
                != catalog_key;
            stale.then(|| {
                catalog_with_project(
                    &opts.mods,
                    opts.project_cfg.as_ref(),
                    &cwds,
                )
            })
        };
        let (changed, notifies) = {
            let mut guard = shared.lock().unwrap();
            if !snap.live {
                guard.reaches.clear();
            }
            guard.hc_socket_live = snap.socket.clone();
            if let Some(catalog) = catalog {
                guard.catalog = catalog;
                guard.catalog_key = catalog_key;
            }
            let base = snapshot_value(
                &snap,
                &guard.reaches,
                handover.lock().unwrap().as_ref(),
                &guard.catalog.clone(),
            );
            // The daemon brain enriches with web/cards/
            // frontends (refs #782): one snapshot truth
            // for headless clients and the web face.
            brain.set_hc_socket(snap.socket.clone());
            let value = brain.set_snapshot(base);
            let serialized = value.to_string();
            let changed = serialized != guard.serialized;
            let notifies = if first {
                Vec::new()
            } else {
                notify_events(&guard.statuses, &value)
            };
            guard.statuses = pane_statuses(&value);
            guard.snapshot = value;
            guard.serialized = serialized;
            (changed, notifies)
        };
        for n in notifies {
            broadcast(shared, &n.to_string());
        }
        if changed && !first {
            broadcast(
                shared,
                &json!({"type": "event", "event": "snapshot.invalidated"})
                    .to_string(),
            );
        }
        socket
    }

    /// Refresh loop: hc events feed when a socket is
    /// known (coalesced), plus a ~2 s poll so hc
    /// appearing/disappearing is picked up either way.
    fn refresh_loop(
        shared: SharedState,
        handover: HandoverState,
        panel: Arc<PanelHost>,
        brain: Arc<crate::web::Brain>,
        opts: HeadlessOpts,
        hud: Arc<crate::desktop::DesktopRuntime>,
    ) {
        let (tx, rx) = std::sync::mpsc::channel::<hc::LiveEvent>();
        let mut events_stop: Option<Arc<AtomicBool>> = None;
        let mut events_socket: Option<PathBuf> = None;
        // run() already did the first (notify-suppressed)
        // refresh before announcing the socket.
        let mut first = false;
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            let socket = refresh(&shared, &handover, &panel, &brain, &opts, &hud, first);
            first = false;
            if socket != events_socket {
                if let Some(stop) = events_stop.take() {
                    stop.store(true, Ordering::SeqCst);
                }
                events_socket = socket.clone();
                if let Some(path) = socket {
                    let stop = Arc::new(AtomicBool::new(false));
                    hc::spawn_events(path, tx.clone(), stop.clone());
                    events_stop = Some(stop);
                }
            }
            // Wait for an hc event or the poll tick, in
            // short slices: shutdown joins this thread,
            // and a full 2s wait kept the socket served
            // past a successor's start (refs #849 CI
            // remembered-restart race).
            let deadline =
                std::time::Instant::now() + Duration::from_secs(2);
            loop {
                if STOP.load(Ordering::SeqCst) {
                    break;
                }
                let left = deadline
                    .saturating_duration_since(std::time::Instant::now());
                if left.is_zero() {
                    break;
                }
                match rx.recv_timeout(
                    left.min(Duration::from_millis(100)),
                ) {
                    Ok(ev) => {
                        apply_event(&shared, ev);
                        // Coalesce bursts into one re-snapshot.
                        while let Ok(ev) =
                            rx.recv_timeout(Duration::from_millis(50))
                        {
                            apply_event(&shared, ev);
                        }
                        break;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        continue;
                    }
                    Err(
                        std::sync::mpsc::RecvTimeoutError::Disconnected,
                    ) => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        }
        if let Some(stop) = events_stop {
            stop.store(true, Ordering::SeqCst);
        }
    }

    fn apply_event(shared: &SharedState, ev: hc::LiveEvent) {
        match ev {
            hc::LiveEvent::Reach { actor, target, write, start } => {
                let mut guard = shared.lock().unwrap();
                if start {
                    // Co-working wins over reading when
                    // several leases target one pane.
                    let entry = guard
                        .reaches
                        .entry(target)
                        .or_insert(ReachInfo { actor: actor.clone(), write });
                    if write || !entry.write {
                        entry.actor = actor;
                        entry.write = write;
                    }
                } else {
                    guard.reaches.remove(&target);
                }
            }
            hc::LiveEvent::Subscribed | hc::LiveEvent::Disconnected(_) => {
                // Leases from a dead feed are stale.
                shared.lock().unwrap().reaches.clear();
            }
            hc::LiveEvent::Changed(_) => {}
        }
    }

    fn serve_client(
        shared: SharedState,
        handover: HandoverState,
        panel: Arc<PanelHost>,
        brain: Arc<crate::web::Brain>,
        desktop: Arc<crate::desktop::DesktopRuntime>,
        opts: Arc<HeadlessOpts>,
        id: u64,
        stream: UnixStream,
        writer: Arc<Mutex<UnixStream>>,
    ) {
        let mut reader = BufReader::new(stream);
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 8192];
        // This connection's own focus/space/name; other
        // frontends never see or move it.
        let mut frontend = FrontendState::default();
        'outer: loop {
            // Read one bounded line, keeping partials.
            let line = loop {
                if let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                    let raw: Vec<u8> = buf.drain(..=pos).collect();
                    break String::from_utf8_lossy(&raw).into_owned();
                }
                if buf.len() > LINE_LIMIT {
                    let err = json!({
                        "id": Value::Null,
                        "type": "error",
                        "error": "line too long; closing this connection",
                    });
                    if let Ok(mut w) = writer.lock() {
                        let _ = w.write_all(err.to_string().as_bytes());
                        let _ = w.write_all(b"\n");
                    }
                    break 'outer;
                }
                match reader.read(&mut chunk) {
                    Ok(0) => break 'outer, // client went away
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    Err(_) => break 'outer,
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            let (snapshot, hc_socket_live, mut catalog) = {
                let guard = shared.lock().unwrap();
                (
                    guard.snapshot.clone(),
                    guard.hc_socket_live.clone(),
                    guard.catalog.clone(),
                )
            };
            // Project trust revalidation (refs #686):
            // a mod verb re-discovers its project entry
            // fresh (hash + trust file), so a changed or
            // revoked mod is refused — and a running panel
            // stopped — before any code runs again. The
            // snapshot catalog may lag; the gate never does.
            if let (Some(cfg), Ok(req)) = (
                &opts.project_cfg,
                serde_json::from_str::<Value>(line.trim()),
            ) {
                if req.get("type").and_then(Value::as_str)
                    == Some("mod")
                {
                    if let Some(name) =
                        req.get("mod").and_then(Value::as_str)
                    {
                        let want_dir =
                            req.get("dir").and_then(Value::as_str);
                        if let Some(pos) =
                            catalog.iter().position(|m| {
                                m.name == name
                                    && m.source == "project"
                                    && want_dir.is_none_or(|d| {
                                        m.dir.as_deref() == Some(d)
                                    })
                            })
                        {
                            let dir = catalog[pos]
                                .dir
                                .clone()
                                .unwrap_or_default();
                            let fresh = project_entries(
                                cfg,
                                std::slice::from_ref(&dir),
                            )
                            .into_iter()
                            .find(|m| m.name == name);
                            match fresh {
                                Some(entry) => {
                                    if entry.commands.is_empty() {
                                        panel.close(&entry);
                                    }
                                    catalog[pos] = entry;
                                }
                                None => {
                                    panel.close(&catalog[pos]);
                                    catalog[pos].commands.clear();
                                    catalog[pos].path = None;
                                    catalog[pos].badge =
                                        Some("!".into());
                                    catalog[pos].error = Some(
                                        "project mod no longer \
                                         discovered; refused"
                                            .into(),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            // Delivery runs on this client's thread only,
            // holding no shared locks: hc terminal.send may
            // wait up to 65 s (draft/quiet period), and
            // that stall must not block other clients or
            // the refresh loop.
            let deliver = |address: &str, text: &str| {
                match &hc_socket_live {
                    Some(socket) => hc::send_line(socket, address, text),
                    None => Err(
                        "hc not connected: no hc socket known".into(),
                    ),
                }
            };
            // Spawn likewise: hc binary discovery + `hc run`
            // can be slow on a slow-shell machine; this
            // client's thread only, no shared locks held.
            // hc reports no new pane address, hence Ok(None)
            // — the frontend learns it from the next
            // snapshot.invalidated.
            let spawn = |cwd: Option<&str>| {
                hc::spawn_terminal_cmd(
                    opts.hc_path.as_deref(),
                    opts.core.as_deref(),
                    opts.hc_socket.as_deref(),
                    opts.session.as_deref(),
                    &format!("frontend-{id}"),
                    None,
                    cwd,
                    &[],
                    &[],
                )
                .map(|()| None)
            };
            // Open a universal mod (refs #673): a new hc
            // pane running this same binary with `--mod`,
            // so the mod runs once in a real rtui backend
            // and every frontend sees the pane. Session /
            // socket ride along so it joins this hc.
            let open_mod = |name: &str| {
                let exe = std::env::current_exe().map_err(|e| {
                    format!("current_exe: {e}")
                })?;
                let mut argv = vec![exe.display().to_string()];
                if let Some(session) = &opts.session {
                    argv.push("--session".into());
                    argv.push(session.clone());
                }
                if let Some(socket) = &opts.hc_socket {
                    argv.push("--socket".into());
                    argv.push(socket.display().to_string());
                }
                argv.push("--mod".into());
                argv.push(name.to_string());
                hc::spawn_terminal_cmd(
                    opts.hc_path.as_deref(),
                    opts.core.as_deref(),
                    opts.hc_socket.as_deref(),
                    opts.session.as_deref(),
                    &format!("mod-{name}-{id}"),
                    None,
                    None,
                    &argv,
                    &[],
                )
                .map(|()| None)
            };
            // Dashboard brain verbs (refs #782) live on
            // the same owner-only socket: daemon handshake,
            // web token rotate, explicit daemon stop.
            // Cards/reports/actions join here in later
            // slices; unknown verbs still error below.
            let conn_id = id;
            let brain_reply = serde_json::from_str::<Value>(line.trim())
                .ok()
                .and_then(|req| {
                    let verb = req.get("type").and_then(Value::as_str)?;
                    let req_id = req.get("id").cloned().unwrap_or(Value::Null);
                    match verb {
                        "daemon-info" => {
                            let mut info = brain.daemon_info();
                            info["id"] = req_id;
                            Some(info)
                        }
                        "web-rotate" => Some(match brain.rotate() {
                            Ok(web) => json!({
                                "id": req_id, "type": "ok",
                                "verb": "web-rotate", "web": web,
                            }),
                            Err(e) => error_reply(&req_id, e),
                        }),
                        "register-frontend" => {
                            brain.register_frontend(conn_id, &req);
                            Some(json!({
                                "id": req_id, "type": "ok",
                                "verb": "register-frontend",
                            }))
                        }
                        "publish-card" | "publish-report"
                        | "publish-html" | "publish-plan" => {
                            // Source is brain-stamped from
                            // the hello frontend name; any
                            // source field in the payload is
                            // ignored, never trusted.
                            let source = frontend.name.clone();
                            let result = match verb {
                                "publish-card" => {
                                    brain.publish_card(&req, &source)
                                }
                                "publish-report" => {
                                    brain.publish_report(&req, &source)
                                }
                                "publish-plan" => {
                                    brain.publish_plan_items(&req, &source)
                                }
                                _ => brain.publish_html(&req, &source),
                            };
                            Some(match result {
                                Ok(mut value) => {
                                    value["id"] = req_id;
                                    value["type"] = json!("ok");
                                    value["verb"] = json!(verb);
                                    value
                                }
                                Err(e) => error_reply(&req_id, e),
                            })
                        }
                        "agent-register" | "agent-heartbeat" => {
                            let source = frontend.name.clone();
                            let result = if verb == "agent-register" {
                                brain.register_agent(&req, &source)
                            } else {
                                brain.heartbeat_agent(&req, &source)
                            };
                            Some(match result {
                                Ok(mut value) => {
                                    value["id"] = req_id;
                                    value["type"] = json!("ok");
                                    value["verb"] = json!(verb);
                                    value
                                }
                                Err(e) => error_reply(&req_id, e),
                            })
                        }
                        "agent-answer" => {
                            let source = frontend.name.clone();
                            Some(match brain.answer_question(&req, &source) {
                                Ok(mut value) => {
                                    value["id"] = req_id;
                                    value["type"] = json!("ok");
                                    value["verb"] = json!("agent-answer");
                                    value
                                }
                                Err(e) => error_reply(&req_id, e),
                            })
                        }
                        "wait-action" => {
                            let card = req
                                .get("card")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let timeout_ms = req
                                .get("timeout_ms")
                                .and_then(Value::as_u64)
                                .unwrap_or(60_000)
                                .min(600_000);
                            Some(
                                match brain.wait_action(
                                    &card,
                                    std::time::Duration::from_millis(
                                        timeout_ms,
                                    ),
                                ) {
                                    Ok(mut value) => {
                                        value["id"] = req_id;
                                        value["type"] = json!("ok");
                                        value["verb"] =
                                            json!("wait-action");
                                        value
                                    }
                                    Err(e) => error_reply(&req_id, e),
                                },
                            )
                        }
                        "ack-action" => {
                            let card = req
                                .get("card")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            Some(match brain.ack_action(card) {
                                Ok(mut value) => {
                                    value["id"] = req_id;
                                    value["type"] = json!("ok");
                                    value["verb"] = json!("ack-action");
                                    value
                                }
                                Err(e) => error_reply(&req_id, e),
                            })
                        }
                        "desktop-state" => Some(json!({
                            "id": req_id, "type": "ok",
                            "verb": "desktop-state",
                            "desktop": desktop.state().to_value(),
                        })),
                        "desktop-switch" => {
                            // TUI menu way back (refs #849):
                            // same daemon-owned switch as the
                            // HUD Stop click and web card.
                            // Explicit on/off, or toggle.
                            let on = req
                                .get("on")
                                .and_then(Value::as_bool)
                                .unwrap_or(!desktop.state().on);
                            Some(match desktop.switch(on, "tui-menu") {
                                Ok(state) => json!({
                                    "id": req_id, "type": "ok",
                                    "verb": "desktop-switch",
                                    "desktop": state.to_value(),
                                }),
                                Err(e) => error_reply(&req_id, e),
                            })
                        }
                        "daemon-stop" => {
                            STOP.store(true, Ordering::SeqCst);
                            Some(json!({
                                "id": req_id, "type": "ok",
                                "verb": "daemon-stop",
                                "note": "daemon stopping; panes keep running in hc",
                            }))
                        }
                        _ => None,
                    }
                });
            let (reply, self_events, broadcast_events) = match brain_reply {
                Some(reply) => (reply, Vec::new(), Vec::new()),
                None => handle_request(
                line.trim(),
                &snapshot,
                &mut frontend,
                id,
                &handover,
                &deliver,
                &spawn,
                &catalog,
                &open_mod,
                &panel,
                ),
            };
            // Reply first, then this client's own events,
            // then broadcasts to everyone (handover owner
            // included, so ownership renders from one event).
            let mut lines = vec![reply.to_string()];
            lines.extend(self_events.iter().map(Value::to_string));
            let ok = writer
                .lock()
                .map(|mut w| {
                    lines.iter().all(|l| {
                        w.write_all(l.as_bytes())
                            .and_then(|_| w.write_all(b"\n"))
                            .is_ok()
                    })
                })
                .unwrap_or(false);
            for event in &broadcast_events {
                broadcast(&shared, &event.to_string());
            }
            if !ok {
                break;
            }
        }
        shared.lock().unwrap().clients.remove(&id);
        // A vanished TUI leaves the dashboard at once.
        brain.unregister_frontend(id);
        // A vanished writer must not hold panels forever.
        panel.release_writer(id);
        // A vanished owner must not hold typing forever.
        if let Some(event) =
            release_handover_on_disconnect(&handover, id)
        {
            broadcast(&shared, &event.to_string());
        }
    }

    pub fn run(opts: HeadlessOpts) -> Result<(), String> {
        let path = match &opts.socket {
            Some(p) => p.clone(),
            None => default_socket_path(opts.session.as_deref())?,
        };
        let listener = bind_socket(&path)?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("headless: listener nonblocking: {e}"))?;
        unsafe {
            libc::signal(libc::SIGINT, on_signal as *const () as usize);
            libc::signal(libc::SIGTERM, on_signal as *const () as usize);
        }
        let shared: SharedState = Arc::new(Mutex::new(Shared {
            snapshot: snapshot_value(
                &hc::Snapshot {
                    source: String::new(),
                    live: false,
                    terminals: Vec::new(),
                    machines: Vec::new(),
                    socket: None,
                    diagnostic: vec!["starting".into()],
                    hc_missing: true,
                    stale: false,
                },
                &HashMap::new(),
                None,
                &opts.mods,
            ),
            serialized: String::new(),
            statuses: HashMap::new(),
            reaches: HashMap::new(),
            clients: HashMap::new(),
            hc_socket_live: None,
            catalog: opts.mods.clone(),
            catalog_key: String::new(),
        }));
        let handover: HandoverState = Arc::new(Mutex::new(None));
        let panel: Arc<PanelHost> = Arc::new(PanelHost::new());
        // Async panel context (refs #686): host-derived
        // roots + discovered hc binary, same discovery
        // as the TUI; socket/live refresh per snapshot.
        panel.set_host_context(PanelHostCtx {
            socket: None,
            live: false,
            worktree_root: opts.worktree_root.clone(),
            llm_config_path: opts.llm_config_path.clone(),
            hc_binary: hc::find_hc_binary(
                opts.hc_path.as_deref(),
                opts.core.as_deref(),
            ),
            web_target: Some(crate::web::DaemonTarget {
                session: opts.session.clone(),
                hc_socket: opts.hc_socket.clone(),
                config_file: None,
                headless_socket: Some(path.clone()),
            }),
            web_version: opts.version.clone(),
        });
        // Dashboard brain (refs #782): token file beside
        // the socket (<session>.web-token, 0600), web face
        // on 127.0.0.1 unless config opts out. A token
        // failure is a named web error, never a daemon
        // failure: headless protocol keeps serving.
        let brain = {
            let token_path = path.with_extension("web-token");
            let session = effective_session(opts.session.as_deref());
            match crate::web::Brain::new(
                session,
                opts.version.clone(),
                &opts.web,
                token_path,
            ) {
                Ok(brain) => brain,
                Err(e) => {
                    let mut web = opts.web.clone();
                    web.enabled = false;
                    let brain = crate::web::Brain::new(
                        effective_session(opts.session.as_deref()),
                        opts.version.clone(),
                        &web,
                        path.with_extension("web-token"),
                    )
                    .expect("disabled brain cannot fail");
                    brain.set_port_error(e);
                    brain
                }
            }
        };
        // Global defaults under per-space config (refs
        // #787): settings.json values + sources for the
        // web Config editor badges, installed mod names
        // pinned_mods may name.
        if let Some(cfg) = &opts.project_cfg {
            brain.set_global_config(
                cfg.clone(),
                opts.config_overrides.clone(),
            );
        }
        {
            let shared_sink = shared.clone();
            brain.set_sink(Arc::new(move |event: Value| {
                broadcast(&shared_sink, &event.to_string());
            }));
        }
        // Desktop HUD + runtime switch (refs #811/#839,
        // clickable Stop/pencil refs #849): one
        // daemon-owned state for HUD Stop, TUI menu, and
        // web card. Remembered switch-off lives beside
        // the socket; --no-desktop wins for the run;
        // explicit --desktop without the feature is the
        // named hard error. No display = named off state,
        // daemon keeps serving.
        let desktop = match crate::desktop::DesktopRuntime::start(
            opts.desktop,
            Some(path.with_extension("desktop-off")),
        ) {
            Ok(desktop) => desktop,
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                return Err(e);
            }
        };
        brain.set_desktop_runtime(&desktop);
        {
            let brain = brain.clone();
            desktop.set_listener(Arc::new(move |state| {
                ratatui_shell::desktop::set_available(
                    state.on,
                    &state.reason,
                );
                brain.set_desktop_state(state.to_value());
            }));
        }
        {
            // Pencil ask (refs #849 slice 2): Enter in
            // the HUD editor goes through the existing
            // daemon ask verb as frontend `hud`, focused
            // pane/space from the registered TUI, framed
            // [ask \u{b7} hud \u{b7} space \u{b7} human] by the verb
            // itself. No focused pane / no agent / hc
            // down are the verb's named errors, shown on
            // the HUD label — never silent loss.
            let shared = shared.clone();
            let handover = handover.clone();
            let panel = panel.clone();
            let brain = brain.clone();
            desktop.set_ask_handler(Arc::new(move |text| {
                let (snapshot, hc_socket_live, catalog) = {
                    let guard = shared.lock().unwrap();
                    (
                        guard.snapshot.clone(),
                        guard.hc_socket_live.clone(),
                        guard.catalog.clone(),
                    )
                };
                let mut frontend = FrontendState {
                    name: "hud".into(),
                    focus: brain.focused_pane(),
                    space: None,
                };
                let line = json!({
                    "id": 1, "type": "ask", "text": text,
                })
                .to_string();
                let deliver = |address: &str, text: &str| {
                    match &hc_socket_live {
                        Some(socket) => {
                            hc::send_line(socket, address, text)
                        }
                        None => Err(
                            "hc not connected: no hc socket known"
                                .into(),
                        ),
                    }
                };
                let spawn = |_: Option<&str>| {
                    Err("ask: spawn not available from HUD".into())
                };
                let open_mod = |_: &str| {
                    Err("ask: mod open not available from HUD".into())
                };
                let (reply, _, _) = handle_request(
                    &line,
                    &snapshot,
                    &mut frontend,
                    0,
                    &handover,
                    &deliver,
                    &spawn,
                    &catalog,
                    &open_mod,
                    &panel,
                );
                if reply.get("type").and_then(Value::as_str)
                    == Some("ok")
                {
                    let label = reply
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("agent");
                    Ok(format!("ask sent to {label}"))
                } else {
                    Err(reply
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("ask failed")
                        .to_string())
                }
            }));
        }
        {
            // Resume on BLOCKED (refs #849 slice 2):
            // re-snapshot hc for real; still down stays
            // BLOCKED, named — never a fake resume.
            let handover = handover.clone();
            let hc_socket = opts.hc_socket.clone();
            let session = opts.session.clone();
            desktop.set_recheck_handler(Arc::new(move || {
                let snap = hc::snapshot_with(
                    false,
                    hc_socket.as_deref(),
                    session.as_deref(),
                );
                let phase = crate::desktop::phase_for(
                    snap.live,
                    handover.lock().unwrap().is_some(),
                );
                let note = if snap.live {
                    format!(
                        "hc live again \u{b7} {}",
                        phase.label()
                    )
                } else {
                    "BLOCKED \u{b7} hc still not connected".into()
                };
                (phase, note)
            }));
        }
        {
            let state = desktop.state();
            if state.on {
                println!(
                    "herdr-rtui headless: desktop HUD on (phase from daemon state; Stop/pencil wired, refs #849)"
                );
            } else if opts.desktop
                == crate::desktop::DesktopMode::Off
            {
                eprintln!(
                    "herdr-rtui headless: desktop HUD off (--no-desktop); serving without HUD"
                );
            } else {
                eprintln!(
                    "herdr-rtui headless: {}; serving without HUD",
                    state.reason
                );
            }
        }
        crate::web::serve(brain.clone());
        let opts = Arc::new(opts);
        // First snapshot before announcing, so the first
        // client already sees real state (or honest
        // live:false), never a placeholder.
        refresh(&shared, &handover, &panel, &brain, &opts, &desktop, true);
        println!(
            "herdr-rtui headless: protocol v{PROTOCOL_VERSION} \
             commands, socket {}",
            path.display()
        );
        let _ = std::io::stdout().flush();
        let refresh_opts = (*opts).clone();
        let shared2 = shared.clone();
        let handover2 = handover.clone();
        // Ticker/data-push events broadcast to every
        // client, same as verb-driven panel.changed.
        {
            let shared_sink = shared.clone();
            panel.set_event_sink(Arc::new(move |event: Value| {
                broadcast(&shared_sink, &event.to_string());
            }));
        }
        let panel2 = panel.clone();
        let brain2 = brain.clone();
        let hud2 = desktop.clone();
        let refresher = std::thread::spawn(move || {
            refresh_loop(shared2, handover2, panel2, brain2, refresh_opts, hud2)
        });
        let next_id = AtomicU64::new(1);
        let mut result = Ok(());
        loop {
            if STOP.load(Ordering::SeqCst) {
                break;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream
                        .set_write_timeout(Some(Duration::from_secs(2)));
                    let writer = match stream.try_clone() {
                        Ok(w) => Arc::new(Mutex::new(w)),
                        Err(_) => continue,
                    };
                    let id = next_id.fetch_add(1, Ordering::SeqCst);
                    shared
                        .lock()
                        .unwrap()
                        .clients
                        .insert(id, writer.clone());
                    let shared3 = shared.clone();
                    let handover3 = handover.clone();
                    let panel3 = panel.clone();
                    let brain3 = brain.clone();
                    let opts3 = opts.clone();
                    let desktop3 = desktop.clone();
                    std::thread::spawn(move || {
                        serve_client(
                            shared3, handover3, panel3, brain3,
                            desktop3, opts3, id, stream, writer,
                        )
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    result = Err(format!("headless: accept: {e}"));
                    break;
                }
            }
        }
        STOP.store(true, Ordering::SeqCst);
        desktop.set_phase(crate::desktop::DesktopPhase::Stopped);
        let _ = refresher.join();
        // Release the overlay; a daemon stop does not
        // remember switch-off (refs #849).
        desktop.shutdown();
        // Clean up our socket file; a successor may bind
        // the same path immediately.
        let _ = std::fs::remove_file(&path);
        result
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn temp_socket(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!(
                "herdr-rtui-headless-test-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            dir.join("h.sock")
        }

        #[test]
        fn socket_is_0600_and_live_socket_refused() {
            let path = temp_socket("perms");
            let listener = bind_socket(&path).expect("bind");
            let mode = std::fs::metadata(&path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
            // A second bind while the first is live must
            // refuse, not steal.
            assert!(bind_socket(&path).is_err());
            drop(listener);
            // Stale socket file is removed and rebound.
            let listener2 = bind_socket(&path).expect("rebind stale");
            drop(listener2);
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn entry(address: &str, label: &str) -> hc::Entry {
        hc::Entry {
            label: label.into(),
            detail: String::new(),
            address: address.into(),
            output: Vec::new(),
            cwd: Some("/home/u/proj".into()),
            root_cwd: None,
            status: None,
            machine: None,
            read_error: None,
            space: None,
            space_id: None,
            name_override: None,
            foreground_name: None,
            foreground_is_root: false,
            root_pid: None,
            foreground_pid: None,
            agent_name: None,
        }
    }

    fn fixture() -> hc::Snapshot {
        let mut agent = entry("t2", "t2 claude");
        agent.status = Some("blocked".into());
        agent.agent_name = Some("claude".into());
        hc::Snapshot {
            source: "hc connected (/tmp/hc.sock)".into(),
            live: true,
            terminals: vec![entry("t1", "t1 shell"), agent],
            machines: Vec::new(),
            socket: Some(PathBuf::from("/tmp/hc.sock")),
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        }
    }

    /// Hand-built live snapshot for command tests: space
    /// s1 (proj) with shell t1 + agents t2/t4, space s2
    /// (other) with agent-less shell t3.
    fn manual_snap() -> Value {
        json!({
            "type": "snapshot", "version": 1, "live": true,
            "source": "test",
            "machines": [],
            "spaces": [
                {"id": "s1", "label": "proj", "machine": "local",
                 "dir": "/home/u/proj", "status": null, "panes": 3},
                {"id": "s2", "label": "other", "machine": "local",
                 "dir": "/home/u/other", "status": null, "panes": 1},
            ],
            "panes": [
                {"address": "t1", "label": "shell",
                 "cwd": "/home/u/proj", "status": null,
                 "machine": "local", "space": "s1", "agent": null},
                {"address": "t2", "label": "claude",
                 "cwd": "/home/u/proj", "status": "blocked",
                 "machine": "local", "space": "s1",
                 "agent": {"kind": "claude", "reach": null,
                           "reach_actor": null}},
                {"address": "t4", "label": "codex",
                 "cwd": "/home/u/proj", "status": null,
                 "machine": "local", "space": "s1",
                 "agent": {"kind": "codex", "reach": null,
                           "reach_actor": null}},
                {"address": "t3", "label": "shell2",
                 "cwd": "/home/u/other", "status": null,
                 "machine": "local", "space": "s2", "agent": null},
            ],
            "handover": null,
        })
    }

    type Delivered = RefCell<Vec<(String, String)>>;

    /// handle_request with capturing deliver + spawn-none.
    fn req(
        line: &str,
        snapshot: &Value,
        frontend: &mut FrontendState,
        conn_id: u64,
        handover: &Mutex<Option<Handover>>,
        delivered: &Delivered,
    ) -> (Value, Vec<Value>, Vec<Value>) {
        let deliver = |addr: &str, text: &str| {
            delivered
                .borrow_mut()
                .push((addr.to_string(), text.to_string()));
            Ok(())
        };
        let spawn = |_cwd: Option<&str>| Ok(None);
        let open_mod = |_name: &str| Ok(None);
        handle_request(
            line, snapshot, frontend, conn_id, handover, &deliver,
            &spawn, &test_mods(), &open_mod, &PanelHost::new(),
        )
    }

    fn open_mod_stub(_name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn no_handover() -> Mutex<Option<Handover>> {
        Mutex::new(None)
    }

    #[test]
    fn hello_advertises_commands_and_records_frontend() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut fe = FrontendState::default();
        let (out, self_ev, bcast) = req(
            r#"{"id":7,"type":"hello","version":1,"frontend":"  vscode  ","future_field":true}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["id"], 7);
        assert_eq!(out["type"], "hello");
        assert_eq!(out["version"], 1);
        assert_eq!(out["read_only"], false);
        assert_eq!(
            out["capabilities"],
            json!(["snapshot", "events", "notify", "focus",
                   "ask", "send", "handover", "space",
                   "open-terminal", "mods", "panel", "web",
                   "daemon-info", "cards", "desktop"])
        );
        assert_eq!(fe.name, "vscode");
        assert!(self_ev.is_empty() && bcast.is_empty());
        // Name capped at 64 chars; missing name defaults.
        let long = "x".repeat(100);
        let mut fe2 = FrontendState::default();
        req(
            &json!({"type": "hello", "frontend": long}).to_string(),
            &snap, &mut fe2, 2, &handover, &delivered,
        );
        assert_eq!(fe2.name.chars().count(), 64);
        let mut fe3 = FrontendState::default();
        req(
            r#"{"type":"hello"}"#,
            &snap, &mut fe3, 3, &handover, &delivered,
        );
        assert_eq!(fe3.name, "frontend");
        // Wrong version is a named error, not a guess.
        let (bad, _, _) = req(
            r#"{"id":"x","type":"hello","version":99}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(bad["type"], "error");
        assert_eq!(bad["id"], "x");
    }

    #[test]
    fn snapshot_shape_machines_spaces_panes() {
        let mut reaches = HashMap::new();
        reaches.insert(
            "t1".to_string(),
            ReachInfo { actor: Some("t2".into()), write: false },
        );
        let snap = snapshot_value(&fixture(), &reaches, None, &test_mods());
        assert_eq!(snap["live"], true);
        assert_eq!(snap["handover"], Value::Null);
        assert_eq!(snap["machines"][0]["id"], "local");
        assert_eq!(snap["spaces"].as_array().unwrap().len(), 1);
        let panes = snap["panes"].as_array().unwrap();
        assert_eq!(panes.len(), 2);
        assert_eq!(panes[0]["address"], "t1");
        assert_eq!(panes[0]["label"], "shell");
        assert_eq!(panes[0]["cwd"], "/home/u/proj");
        assert_eq!(panes[0]["machine"], "local");
        assert_eq!(panes[0]["space"], snap["spaces"][0]["id"]);
        // Reach into t1 reported; kind unknown stays null.
        assert_eq!(panes[0]["agent"]["reach"], "reading");
        assert_eq!(panes[0]["agent"]["reach_actor"], "t2");
        assert_eq!(panes[0]["agent"]["kind"], Value::Null);
        assert_eq!(panes[1]["status"], "blocked");
        assert_eq!(panes[1]["agent"]["kind"], "claude");
        assert_eq!(panes[1]["agent"]["reach"], Value::Null);
    }

    #[test]
    fn snapshot_handover_value_and_frontend_overlay() {
        let held = Handover {
            pane: "t2".into(),
            owner_id: 9,
            owner: "vscode".into(),
            since: 123,
        };
        // snapshot_value carries it in both branches.
        let live = snapshot_value(&fixture(), &HashMap::new(), Some(&held), &[]);
        assert_eq!(
            live["handover"],
            json!({"pane": "t2", "owner": "vscode", "since": 123})
        );
        let mut dead = fixture();
        dead.live = false;
        let not_live =
            snapshot_value(&dead, &HashMap::new(), Some(&held), &test_mods());
        assert_eq!(not_live["handover"]["owner"], "vscode");
        // Snapshot verb overlays current handover + this
        // frontend's own focus/space, id echoed.
        let snap = manual_snap();
        let handover = Mutex::new(Some(held));
        let delivered = Delivered::default();
        let mut fe = FrontendState {
            name: "vscode".into(),
            focus: Some("t1".into()),
            space: Some("s1".into()),
        };
        let (out, _, _) = req(
            r#"{"id":3,"type":"snapshot","whatever":[1,2]}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["id"], 3);
        assert_eq!(out["handover"]["pane"], "t2");
        assert_eq!(
            out["frontend"],
            json!({"name": "vscode", "focus": "t1", "space": "s1"})
        );
        assert_eq!(out["panes"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn not_live_is_empty_never_demo() {
        let mut snap = fixture();
        snap.live = false;
        snap.diagnostic = vec!["/tmp/x.sock — not found".into()];
        let out = snapshot_value(&snap, &HashMap::new(), None, &[]);
        assert_eq!(out["live"], false);
        assert!(out["panes"].as_array().unwrap().is_empty());
        assert!(out["machines"].as_array().unwrap().is_empty());
        assert!(out["spaces"].as_array().unwrap().is_empty());
    }

    #[test]
    fn unknown_verb_and_malformed_json_error() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut fe = FrontendState::default();
        for line in [r#"{"id":1,"type":"teleport"}"#, r#"{"id":1}"#] {
            let (out, _, _) =
                req(line, &snap, &mut fe, 1, &handover, &delivered);
            assert_eq!(out["type"], "error", "{line}");
            assert!(
                out["error"].as_str().unwrap().contains("unknown verb")
            );
        }
        let (out, _, _) =
            req("not json", &snap, &mut fe, 1, &handover, &delivered);
        assert_eq!(out["type"], "error");
        assert_eq!(out["id"], Value::Null);
        assert!(out["error"].as_str().unwrap().contains("malformed"));
    }

    #[test]
    fn commands_error_when_not_live() {
        let mut snap = manual_snap();
        snap["live"] = json!(false);
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut fe = FrontendState::default();
        for verb in [
            "focus", "space", "ask", "send", "handover",
            "open-terminal",
        ] {
            let line = json!({"id": 1, "type": verb}).to_string();
            let (out, _, _) =
                req(&line, &snap, &mut fe, 1, &handover, &delivered);
            assert_eq!(out["type"], "error", "{verb}");
            assert_eq!(
                out["error"],
                format!(
                    "hc not connected: {verb} needs a live hc snapshot"
                )
            );
        }
        assert!(delivered.borrow().is_empty());
    }

    #[test]
    fn focus_sets_state_self_event_and_isolation() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut a = FrontendState::default();
        let mut b = FrontendState::default();
        let (out, self_ev, bcast) = req(
            r#"{"id":1,"type":"focus","pane":"t3"}"#,
            &snap, &mut a, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        assert_eq!(out["verb"], "focus");
        assert_eq!(out["pane"], "t3");
        assert_eq!(a.focus.as_deref(), Some("t3"));
        assert_eq!(a.space.as_deref(), Some("s2"));
        assert_eq!(self_ev.len(), 1);
        assert_eq!(self_ev[0]["event"], "focus.changed");
        assert_eq!(self_ev[0]["pane"], "t3");
        assert_eq!(self_ev[0]["space"], "s2");
        assert!(bcast.is_empty());
        // Other frontend untouched.
        assert_eq!(b.focus, None);
        assert_eq!(b.space, None);
        // Bad pane named; missing pane errors; state kept.
        for line in [
            r#"{"type":"focus","pane":"nope"}"#,
            r#"{"type":"focus"}"#,
            r#"{"type":"focus","pane":42}"#,
        ] {
            let (out, self_ev, _) =
                req(line, &snap, &mut b, 2, &handover, &delivered);
            assert_eq!(out["type"], "error", "{line}");
            assert!(self_ev.is_empty());
        }
        let (out, _, _) = req(
            r#"{"type":"focus","pane":"nope"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert!(out["error"].as_str().unwrap().contains("nope"));
        assert_eq!(a.focus.as_deref(), Some("t3"));
    }

    #[test]
    fn space_switch_sets_space_only_and_isolation() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut a = FrontendState {
            focus: Some("t1".into()),
            space: Some("s1".into()),
            ..Default::default()
        };
        let mut b = FrontendState::default();
        let (out, self_ev, _) = req(
            r#"{"id":2,"type":"space","action":"switch","space":"s2"}"#,
            &snap, &mut a, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        assert_eq!(out["verb"], "space");
        assert_eq!(out["space"], "s2");
        assert_eq!(a.space.as_deref(), Some("s2"));
        assert_eq!(a.focus.as_deref(), Some("t1"), "focus unmoved");
        assert_eq!(self_ev[0]["event"], "space.changed");
        assert_eq!(self_ev[0]["space"], "s2");
        assert_eq!(b.space, None);
        // Omitted action defaults to switch.
        let (out, _, _) = req(
            r#"{"type":"space","space":"s1"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        // Bad action / unknown / missing space error.
        for line in [
            r#"{"type":"space","action":"delete","space":"s1"}"#,
            r#"{"type":"space","space":"nope"}"#,
            r#"{"type":"space"}"#,
        ] {
            let (out, self_ev, _) =
                req(line, &snap, &mut b, 2, &handover, &delivered);
            assert_eq!(out["type"], "error", "{line}");
            assert!(self_ev.is_empty());
        }
        let (out, _, _) = req(
            r#"{"type":"space","space":"nope"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert!(out["error"].as_str().unwrap().contains("nope"));
    }

    #[test]
    fn ask_explicit_pane_exact_format() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut fe = FrontendState {
            name: "vscode".into(),
            ..Default::default()
        };
        let (out, _, _) = req(
            r#"{"id":5,"type":"ask","pane":"t2","text":"why red?"}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        assert_eq!(out["verb"], "ask");
        assert_eq!(out["pane"], "t2");
        assert_eq!(out["label"], "claude");
        assert_eq!(
            delivered.borrow().as_slice(),
            [(
                "t2".to_string(),
                "[ask · vscode · proj · human] why red?".to_string()
            )]
        );
        // Explicit non-agent pane is allowed; unknown named.
        let (out, _, _) = req(
            r#"{"type":"ask","pane":"t3","text":"hi"}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["pane"], "t3");
        assert_eq!(
            delivered.borrow()[1].1,
            "[ask · vscode · other · human] hi"
        );
        let (out, _, _) = req(
            r#"{"type":"ask","pane":"nope","text":"hi"}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "error");
        assert!(out["error"].as_str().unwrap().contains("nope"));
    }

    #[test]
    fn ask_master_resolution_and_errors() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        // Focused shell in s1: first agent in space (t2).
        let mut fe = FrontendState {
            name: "vscode".into(),
            focus: Some("t1".into()),
            space: Some("s1".into()),
        };
        let (out, _, _) = req(
            r#"{"type":"ask","text":"status?"}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["pane"], "t2");
        // Focused agent wins over first agent.
        fe.focus = Some("t4".into());
        let (out, _, _) = req(
            r#"{"type":"ask","text":"status?"}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["pane"], "t4");
        // Space-only frontend (no focus): space master.
        let mut fe2 = FrontendState {
            space: Some("s1".into()),
            ..Default::default()
        };
        let (out, _, _) = req(
            r#"{"type":"ask","text":"status?"}"#,
            &snap, &mut fe2, 2, &handover, &delivered,
        );
        assert_eq!(out["pane"], "t2");
        // Focused pane's space used when space unset.
        let mut fe3 = FrontendState {
            focus: Some("t1".into()),
            ..Default::default()
        };
        let (out, _, _) = req(
            r#"{"type":"ask","text":"status?"}"#,
            &snap, &mut fe3, 3, &handover, &delivered,
        );
        assert_eq!(out["pane"], "t2");
        // Agent-less space: named error, nothing delivered.
        let before = delivered.borrow().len();
        let mut fe4 = FrontendState {
            space: Some("s2".into()),
            ..Default::default()
        };
        let (out, _, _) = req(
            r#"{"type":"ask","text":"anyone?"}"#,
            &snap, &mut fe4, 4, &handover, &delivered,
        );
        assert_eq!(out["type"], "error");
        assert!(out["error"]
            .as_str()
            .unwrap()
            .contains("no agent to ask in space s2"));
        // No focus, no space, no pane.
        let mut fe5 = FrontendState::default();
        let (out, _, _) = req(
            r#"{"type":"ask","text":"anyone?"}"#,
            &snap, &mut fe5, 5, &handover, &delivered,
        );
        assert_eq!(
            out["error"],
            "no agent to ask: focus a pane, switch space, or pass pane"
        );
        assert_eq!(delivered.borrow().len(), before);
    }

    #[test]
    fn ask_rejects_empty_and_too_long_and_deliver_error() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut fe = FrontendState::default();
        for line in [
            r#"{"type":"ask","pane":"t2","text":""}"#,
            r#"{"type":"ask","pane":"t2","text":"   "}"#,
            r#"{"type":"ask","pane":"t2"}"#,
        ] {
            let (out, _, _) =
                req(line, &snap, &mut fe, 1, &handover, &delivered);
            assert_eq!(out["type"], "error", "{line}");
        }
        let long = "x".repeat(PAYLOAD_LIMIT + 1);
        let line =
            json!({"type": "ask", "pane": "t2", "text": long}).to_string();
        let (out, _, _) =
            req(&line, &snap, &mut fe, 1, &handover, &delivered);
        assert_eq!(out["type"], "error");
        assert!(delivered.borrow().is_empty());
        // Deliver failure names ask + reason.
        let deliver = |_: &str, _: &str| Err("hc said no".to_string());
        let spawn = |_: Option<&str>| Ok(None);
        let (out, _, _) = handle_request(
            r#"{"type":"ask","pane":"t2","text":"hi"}"#,
            &snap, &mut fe, 1, &handover, &deliver, &spawn, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["type"], "error");
        let msg = out["error"].as_str().unwrap();
        assert!(msg.contains("ask") && msg.contains("hc said no"), "{msg}");
    }

    #[test]
    fn send_payload_formatting_exact() {
        assert_eq!(
            format_send_payload("text", Some("hello"), None, None)
                .unwrap(),
            "hello"
        );
        assert_eq!(
            format_send_payload("file", None, Some("/a/b.rs"), None)
                .unwrap(),
            "[file] /a/b.rs"
        );
        assert_eq!(
            format_send_payload(
                "file",
                Some("look here"),
                Some("/a/b.rs"),
                None
            )
            .unwrap(),
            "[file] /a/b.rs\nlook here"
        );
        assert_eq!(
            format_send_payload("selection", Some("code"), None, None)
                .unwrap(),
            "[selection]\ncode"
        );
        assert_eq!(
            format_send_payload(
                "selection",
                Some("code"),
                Some("/a/b.rs"),
                None
            )
            .unwrap(),
            "[selection /a/b.rs]\ncode"
        );
        assert_eq!(
            format_send_payload(
                "selection",
                Some("code"),
                Some("/a/b.rs"),
                Some(&json!({"start": 3, "end": 9}))
            )
            .unwrap(),
            "[selection /a/b.rs:3-9]\ncode"
        );
        // Bad kind / missing fields / bad range / too large.
        assert!(format_send_payload("image", Some("x"), None, None)
            .is_err());
        assert!(format_send_payload("text", None, None, None).is_err());
        assert!(format_send_payload("text", Some(""), None, None).is_err());
        assert!(format_send_payload("file", Some("n"), None, None)
            .is_err());
        assert!(format_send_payload("selection", None, None, None)
            .is_err());
        assert!(format_send_payload(
            "selection",
            Some("code"),
            Some("/a/b.rs"),
            Some(&json!({"start": 9, "end": 3}))
        )
        .is_err());
        assert!(format_send_payload(
            "selection",
            Some("code"),
            Some("/a/b.rs"),
            Some(&json!({"start": "3", "end": 9}))
        )
        .is_err());
        let long = "x".repeat(PAYLOAD_LIMIT + 1);
        assert!(format_send_payload("text", Some(&long), None, None)
            .is_err());
    }

    #[test]
    fn send_delivers_and_validates() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut fe = FrontendState::default();
        let (out, _, _) = req(
            r#"{"id":8,"type":"send","pane":"t2","kind":"selection","path":"/a/b.rs","range":{"start":1,"end":2},"text":"code"}"#,
            &snap, &mut fe, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        assert_eq!(out["verb"], "send");
        assert_eq!(out["pane"], "t2");
        assert_eq!(out["kind"], "selection");
        assert_eq!(
            delivered.borrow().as_slice(),
            [("t2".to_string(), "[selection /a/b.rs:1-2]\ncode".into())]
        );
        for line in [
            r#"{"type":"send","pane":"t2","kind":"image","text":"x"}"#,
            r#"{"type":"send","pane":"nope","kind":"text","text":"x"}"#,
            r#"{"type":"send","kind":"text","text":"x"}"#,
            r#"{"type":"send","pane":"t2","text":"x"}"#,
        ] {
            let (out, _, _) =
                req(line, &snap, &mut fe, 1, &handover, &delivered);
            assert_eq!(out["type"], "error", "{line}");
        }
        assert_eq!(delivered.borrow().len(), 1);
    }

    #[test]
    fn handover_request_conflict_release_and_send_guard() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut a = FrontendState {
            name: "vscode".into(),
            ..Default::default()
        };
        let mut b = FrontendState {
            name: "other-fe".into(),
            ..Default::default()
        };
        // Release with nothing held errors.
        let (out, _, _) = req(
            r#"{"type":"handover","action":"release"}"#,
            &snap, &mut a, 1, &handover, &delivered,
        );
        assert_eq!(out["error"], "handover: nothing held");
        // Unknown/missing action errors.
        for line in [
            r#"{"type":"handover","action":"steal","pane":"t2"}"#,
            r#"{"type":"handover","pane":"t2"}"#,
            r#"{"type":"handover","action":"request"}"#,
            r#"{"type":"handover","action":"request","pane":"nope"}"#,
        ] {
            let (out, _, bcast) =
                req(line, &snap, &mut a, 1, &handover, &delivered);
            assert_eq!(out["type"], "error", "{line}");
            assert!(bcast.is_empty());
        }
        // A takes t2: reply + broadcast to everyone.
        let (out, _, bcast) = req(
            r#"{"id":9,"type":"handover","action":"request","pane":"t2"}"#,
            &snap, &mut a, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        assert_eq!(out["verb"], "handover");
        assert_eq!(out["action"], "request");
        assert_eq!(out["pane"], "t2");
        assert_eq!(out["owner"], "vscode");
        assert_eq!(bcast.len(), 1);
        assert_eq!(bcast[0]["event"], "handover.changed");
        assert_eq!(bcast[0]["handover"]["pane"], "t2");
        assert_eq!(bcast[0]["handover"]["owner"], "vscode");
        assert!(bcast[0]["handover"]["since"].as_u64().is_some());
        // B cannot steal, cannot release A's hold.
        let (out, _, _) = req(
            r#"{"type":"handover","action":"request","pane":"t1"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert_eq!(out["type"], "error");
        assert!(out["error"]
            .as_str()
            .unwrap()
            .contains("handover held by vscode on pane t2"));
        let (out, _, _) = req(
            r#"{"type":"handover","action":"release"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert_eq!(out["type"], "error");
        assert!(out["error"].as_str().unwrap().contains("vscode"));
        // Guard: B's send to t2 blocked, A's allowed,
        // B's ask to t2 still allowed, B's send elsewhere ok.
        let (out, _, _) = req(
            r#"{"type":"send","pane":"t2","kind":"text","text":"x"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert_eq!(out["type"], "error");
        assert!(out["error"]
            .as_str()
            .unwrap()
            .contains("handed over to vscode"));
        let (out, _, _) = req(
            r#"{"type":"send","pane":"t2","kind":"text","text":"mine"}"#,
            &snap, &mut a, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        let (out, _, _) = req(
            r#"{"type":"ask","pane":"t2","text":"please?"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok", "ask allowed during handover");
        let (out, _, _) = req(
            r#"{"type":"send","pane":"t1","kind":"text","text":"x"}"#,
            &snap, &mut b, 2, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        // A re-requests a different pane: hold moves.
        let (out, _, bcast) = req(
            r#"{"type":"handover","action":"request","pane":"t1"}"#,
            &snap, &mut a, 1, &handover, &delivered,
        );
        assert_eq!(out["pane"], "t1");
        assert_eq!(bcast[0]["handover"]["pane"], "t1");
        // A releases: broadcast null.
        let (out, _, bcast) = req(
            r#"{"type":"handover","action":"release"}"#,
            &snap, &mut a, 1, &handover, &delivered,
        );
        assert_eq!(out["type"], "ok");
        assert_eq!(out["action"], "release");
        assert_eq!(out["pane"], "t1");
        assert_eq!(bcast[0]["handover"], Value::Null);
        assert!(handover.lock().unwrap().is_none());
    }

    #[test]
    fn disconnect_releases_only_owners_handover() {
        let handover = Mutex::new(Some(Handover {
            pane: "t2".into(),
            owner_id: 7,
            owner: "vscode".into(),
            since: 1,
        }));
        // Someone else disconnecting changes nothing.
        assert!(release_handover_on_disconnect(&handover, 8).is_none());
        assert!(handover.lock().unwrap().is_some());
        let event = release_handover_on_disconnect(&handover, 7)
            .expect("owner disconnect broadcasts");
        assert_eq!(event["event"], "handover.changed");
        assert_eq!(event["handover"], Value::Null);
        assert_eq!(event["reason"], "disconnect");
        assert!(handover.lock().unwrap().is_none());
        assert!(release_handover_on_disconnect(&handover, 7).is_none());
    }

    #[test]
    fn open_terminal_cwd_precedence_and_validation() {
        let snap = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let spawned: RefCell<Vec<Option<String>>> = RefCell::default();
        let deliver = |_: &str, _: &str| Ok(());
        let spawn = |cwd: Option<&str>| {
            spawned.borrow_mut().push(cwd.map(str::to_string));
            Ok(None)
        };
        let mut fe = FrontendState {
            focus: Some("t3".into()), // cwd /home/u/other
            space: Some("s1".into()), // dir /home/u/proj
            ..Default::default()
        };
        // Explicit cwd wins, validated as a real directory.
        // Explicit cwd wins over the space dir; use a real directory
        // on every OS ("/tmp" does not exist on Windows, refs #707).
        let tmp_cwd = std::env::temp_dir().to_string_lossy().into_owned();
        let (out, _, _) = handle_request(
            &serde_json::json!({"id": 4, "type": "open-terminal", "cwd": tmp_cwd}).to_string(),
            &snap, &mut fe, 1, &handover, &deliver, &spawn, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["type"], "ok");
        assert_eq!(out["verb"], "open-terminal");
        assert_eq!(out["cwd"], tmp_cwd);
        assert_eq!(out["pane"], Value::Null);
        assert!(out["note"]
            .as_str()
            .unwrap()
            .contains("snapshot.invalidated"));
        // Focused pane cwd beats space dir.
        let (out, _, _) = handle_request(
            r#"{"type":"open-terminal"}"#,
            &snap, &mut fe, 1, &handover, &deliver, &spawn, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["cwd"], "/home/u/other");
        // No focus: given space dir; else frontend space dir.
        fe.focus = None;
        let (out, _, _) = handle_request(
            r#"{"type":"open-terminal","space":"s2"}"#,
            &snap, &mut fe, 1, &handover, &deliver, &spawn, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["cwd"], "/home/u/other");
        let (out, _, _) = handle_request(
            r#"{"type":"open-terminal"}"#,
            &snap, &mut fe, 1, &handover, &deliver, &spawn, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["cwd"], "/home/u/proj");
        // Nothing known: cwd None (hc default).
        let mut bare = FrontendState::default();
        let (out, _, _) = handle_request(
            r#"{"type":"open-terminal"}"#,
            &snap, &mut bare, 2, &handover, &deliver, &spawn, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["cwd"], Value::Null);
        assert_eq!(
            spawned.borrow().as_slice(),
            [
                Some(tmp_cwd.clone()),
                Some("/home/u/other".to_string()),
                Some("/home/u/other".to_string()),
                Some("/home/u/proj".to_string()),
                None,
            ]
        );
        // Bad explicit cwd (missing / not a directory) and
        // unknown space error by name, spawn not called.
        for line in [
            r#"{"type":"open-terminal","cwd":"/no/such/dir-626"}"#,
            r#"{"type":"open-terminal","cwd":"/dev/null"}"#,
            r#"{"type":"open-terminal","space":"nope"}"#,
        ] {
            let (out, _, _) = handle_request(
                line, &snap, &mut fe, 1, &handover, &deliver, &spawn, &[], &open_mod_stub, &PanelHost::new(),
            );
            assert_eq!(out["type"], "error", "{line}");
        }
        assert_eq!(spawned.borrow().len(), 5);
        // Spawn reporting an address / spawn failure.
        let spawn_addr = |_: Option<&str>| Ok(Some("t9".to_string()));
        let (out, _, _) = handle_request(
            &serde_json::json!({"type":"open-terminal","cwd":tmp_cwd}).to_string(),
            &snap, &mut fe, 1, &handover, &deliver, &spawn_addr, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["pane"], "t9");
        let spawn_err =
            |_: Option<&str>| Err("no hc binary found".to_string());
        let (out, _, _) = handle_request(
            &serde_json::json!({"type":"open-terminal","cwd":tmp_cwd}).to_string(),
            &snap, &mut fe, 1, &handover, &deliver, &spawn_err, &[], &open_mod_stub, &PanelHost::new(),
        );
        assert_eq!(out["type"], "error");
        assert!(out["error"]
            .as_str()
            .unwrap()
            .contains("no hc binary found"));
        let _ = &delivered;
    }

    /// Universal mod catalog fixture (refs #673): one
    /// openable pinned mod, one broken installed mod.
    fn test_mods() -> Vec<ModEntry> {
        vec![
            ModEntry {
                name: "example-badge".into(),
                label: "Badge".into(),
                icon: Some("\u{25c6}".into()),
                ascii: Some("bdg".into()),
                source: "installed".into(),
                badge: None,
                state: vec!["installed".into(), "pinned".into()],
                commands: vec!["open".into(), "panel".into()],
                error: None,
                trust: None,
                dir: None,
                path: None,
                verdict: crate::verdict::StaticVerdict::none(
                    "no verdict: test fixture".into(),
                ),
            },
            ModEntry {
                name: "broken".into(),
                label: "broken".into(),
                icon: None,
                ascii: None,
                source: "installed".into(),
                badge: Some("!".into()),
                state: vec!["installed".into()],
                commands: Vec::new(),
                error: Some("mod.json: bad".into()),
                trust: None,
                dir: None,
                path: None,
                verdict: crate::verdict::StaticVerdict::none(
                    "no verdict: test fixture".into(),
                ),
            },
        ]
    }

    /// panel.html auto-serving fixture (refs #770): a
    /// temp mod dir with entry + given files.
    fn panel_html_entry(
        tag: &str,
        files: &[(&str, &str)],
    ) -> (std::path::PathBuf, ModEntry) {
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-770-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mod.js"), "export default () => null;")
            .unwrap();
        for (name, text) in files {
            let path = dir.join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, text).unwrap();
        }
        let entry = ModEntry {
            name: tag.into(),
            label: tag.into(),
            icon: None,
            ascii: None,
            source: "installed".into(),
            badge: None,
            state: vec!["installed".into()],
            commands: vec!["open".into(), "panel".into()],
            error: None,
            trust: None,
            dir: None,
            path: Some(dir.join("mod.js")),
            verdict: crate::verdict::StaticVerdict::none(
                "no verdict: test fixture".into(),
            ),
        };
        (dir, entry)
    }

    #[test]
    fn panel_html_declaration_precedence_770() {
        // Sidecar wins over mod.json universal + legacy.
        let (dir, entry) = panel_html_entry(
            "prec",
            &[
                ("herdr.universal.json", r#"{"version":1,"renderers":["panel-html"],"panel":{"html":"side.html","label":"partial"}}"#),
                ("mod.json", r#"{"panel":"legacy.html","universal":{"version":1,"renderers":["declarative","panel-html"],"panel":{"html":"uni.html","fallback":"declarative"}}}"#),
                ("side.html", "<p>side</p>"),
                ("uni.html", "<p>uni</p>"),
                ("legacy.html", "<p>legacy</p>"),
            ],
        );
        let (html, refusal) = panel_html_for(&entry);
        assert_eq!(refusal, None);
        let html = html.expect("sidecar html served");
        assert_eq!(html.html, "<p>side</p>");
        assert_eq!(
            html.label,
            "Partial (webview-only, no declarative fallback)"
        );
        assert_eq!(html.hash.len(), 64);
        assert_eq!(html.to_value()["html"], "<p>side</p>");
        let _ = std::fs::remove_dir_all(&dir);

        // mod.json universal wins over legacy string.
        let (dir, entry) = panel_html_entry(
            "uni",
            &[
                ("mod.json", r#"{"panel":"legacy.html","universal":{"version":1,"renderers":["declarative","panel-html"],"panel":{"html":"uni.html","fallback":"declarative"}}}"#),
                ("uni.html", "<p>uni</p>"),
                ("legacy.html", "<p>legacy</p>"),
            ],
        );
        let (html, refusal) = panel_html_for(&entry);
        assert_eq!(refusal, None);
        let html = html.expect("universal html served");
        assert_eq!(html.html, "<p>uni</p>");
        assert_eq!(html.label, "panel.html + declarative fallback");
        let _ = std::fs::remove_dir_all(&dir);

        // Legacy string alone; no declaration = both null.
        let (dir, entry) = panel_html_entry(
            "legacy",
            &[
                ("mod.json", r#"{"panel":"panel.html"}"#),
                ("panel.html", "<p>legacy</p>"),
            ],
        );
        let (html, refusal) = panel_html_for(&entry);
        assert_eq!(refusal, None);
        assert_eq!(html.expect("legacy served").html, "<p>legacy</p>");
        let _ = std::fs::remove_dir_all(&dir);
        let (dir, entry) =
            panel_html_entry("none", &[("mod.json", "{}")]);
        assert_eq!(panel_html_for(&entry), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn panel_html_refusals_named_770() {
        // Missing file.
        let (dir, entry) = panel_html_entry(
            "missing",
            &[("mod.json", r#"{"panel":"panel.html"}"#)],
        );
        let (html, refusal) = panel_html_for(&entry);
        assert!(html.is_none());
        assert!(
            refusal.as_deref().unwrap_or("").contains("missing"),
            "{refusal:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // Oversize.
        let big = "x".repeat(PANEL_HTML_LIMIT + 1);
        let (dir, entry) = panel_html_entry(
            "big",
            &[("mod.json", r#"{"panel":"panel.html"}"#)],
        );
        std::fs::write(dir.join("panel.html"), big).unwrap();
        let (html, refusal) = panel_html_for(&entry);
        assert!(html.is_none());
        assert!(
            refusal.as_deref().unwrap_or("").contains("oversize"),
            "{refusal:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // Invalid declaration: fallback/label rule + bad path.
        for (tag, sidecar) in [
            (
                "nolabel",
                r#"{"version":1,"renderers":["panel-html"],"panel":{"html":"panel.html"}}"#,
            ),
            (
                "dotdot",
                r#"{"version":1,"renderers":["panel-html"],"panel":{"html":"../panel.html","label":"partial"}}"#,
            ),
            ("badjson", "{nope"),
        ] {
            let (dir, entry) = panel_html_entry(
                tag,
                &[
                    ("herdr.universal.json", sidecar),
                    ("panel.html", "<p>x</p>"),
                ],
            );
            let (html, refusal) = panel_html_for(&entry);
            assert!(html.is_none(), "{tag}");
            assert!(
                refusal
                    .as_deref()
                    .unwrap_or("")
                    .contains("invalid declaration"),
                "{tag}: {refusal:?}"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[cfg(unix)]
    #[test]
    fn panel_html_symlink_escape_and_untrusted_770() {
        // Symlink inside the mod dir pointing out refuses.
        let (dir, entry) = panel_html_entry(
            "escape",
            &[("mod.json", r#"{"panel":"panel.html"}"#)],
        );
        let outside = std::env::temp_dir().join(format!(
            "herdr-rtui-770-outside-{}.html",
            std::process::id()
        ));
        std::fs::write(&outside, "<p>outside</p>").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("panel.html"))
            .unwrap();
        let (html, refusal) = panel_html_for(&entry);
        assert!(html.is_none());
        assert!(
            refusal.as_deref().unwrap_or("").contains("escape"),
            "{refusal:?}"
        );
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&dir);

        // Untrusted project mod serves nothing, even with
        // a path present (defense in depth over the
        // withheld-path gate in project_entries).
        let (dir, mut entry) = panel_html_entry(
            "untrusted",
            &[
                ("mod.json", r#"{"panel":"panel.html"}"#),
                ("panel.html", "<p>x</p>"),
            ],
        );
        entry.source = "project".into();
        entry.trust = Some("untrusted".into());
        assert_eq!(panel_html_for(&entry), (None, None));
        entry.trust = Some("trusted".into());
        assert!(panel_html_for(&entry).0.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn panel_html_reply_shape_once_on_open_770() {
        let (dir, entry) = panel_html_entry(
            "reply",
            &[
                ("mod.json", r#"{"panel":"panel.html"}"#),
                ("panel.html", "<p>hi</p>"),
            ],
        );
        std::fs::write(
            dir.join("mod.js"),
            "import { action } from \"herdr\";\n\
             import { v_flex, text, button } from \"ratatui-shell\";\n\
             let n = 0;\n\
             action(\"inc\", () => { n += 1; });\n\
             export default function render() {\n\
               return v_flex([text(\"count: \" + n), button(\"Increment\", \"inc\")]);\n\
             }\n",
        )
        .unwrap();
        let mods = vec![entry];
        let panel = PanelHost::new();
        let snap = manual_snap();
        let handover = no_handover();
        let mut fe = FrontendState::default();
        let deliver = |_: &str, _: &str| Ok(());
        let spawn = |_: Option<&str>| Ok(None);
        let open_mod = |_: &str| Ok(None);
        let (out, _, bcast) = handle_request(
            r#"{"id":1,"type":"mod","action":"panel","mod":"reply"}"#,
            &snap, &mut fe, 1, &handover, &deliver, &spawn,
            &mods, &open_mod, &panel,
        );
        assert_eq!(out["type"], "ok", "{out}");
        assert_eq!(out["panel_html"]["html"], "<p>hi</p>");
        assert_eq!(
            out["panel_html"]["label"],
            "panel.html + declarative fallback"
        );
        assert_eq!(out["panel_html"]["hash"].as_str().unwrap().len(), 64);
        assert_eq!(out["panel_html_refusal"], Value::Null);
        // panel.changed broadcast stays snapshot-only.
        for e in &bcast {
            assert!(e.get("panel_html").is_none(), "{e}");
        }
        // Action reply carries no panel_html again.
        let (out, _, _) = handle_request(
            r#"{"type":"mod","action":"panel-action","mod":"reply","button":"inc"}"#,
            &snap, &mut fe, 1, &handover, &deliver, &spawn,
            &mods, &open_mod, &panel,
        );
        assert_eq!(out["panel"]["rows"][0]["text"], "count: 1");
        assert!(out.get("panel_html").is_none(), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mods_in_snapshot_and_mod_open_verb() {
        // Snapshot carries mods[] with badge/state/commands.
        let snap = snapshot_value(
            &fixture(), &HashMap::new(), None, &test_mods());
        assert_eq!(snap["mods"][0]["name"], "example-badge");
        assert_eq!(snap["mods"][0]["badge"], Value::Null);
        assert_eq!(
            snap["mods"][0]["state"],
            json!(["installed", "pinned"]));
        assert_eq!(snap["mods"][0]["commands"], json!(["open", "panel"]));
        assert_eq!(snap["mods"][1]["badge"], "!");
        assert_eq!(snap["mods"][1]["commands"], json!([]));
        // Open verb: real callback, ok reply names the mod.
        let live = manual_snap();
        let handover = no_handover();
        let delivered = Delivered::default();
        let mut fe = FrontendState::default();
        let (out, _, _) = req(
            r#"{"id":1,"type":"mod","action":"open","mod":"example-badge"}"#,
            &live, &mut fe, 1, &handover, &delivered);
        assert_eq!(out["type"], "ok");
        assert_eq!(out["verb"], "mod");
        assert_eq!(out["mod"], "example-badge");
        // Unknown mod / command / broken mod: explicit errors.
        for (line, needle) in [
            (r#"{"type":"mod","mod":"nope"}"#, "unknown mod nope"),
            (r#"{"type":"mod","action":"close","mod":"example-badge"}"#,
             "unknown command"),
            (r#"{"type":"mod","mod":"broken"}"#, "cannot open"),
            (r#"{"type":"mod"}"#, "mod required"),
        ] {
            let (out, _, _) = req(
                line, &live, &mut fe, 1, &handover, &delivered);
            assert_eq!(out["type"], "error", "{line}");
            assert!(
                out["error"].as_str().unwrap().contains(needle),
                "{line} -> {out}");
        }
        // No live hc: mod open errors like other commands,
        // but snapshot still lists mods (config truth).
        let dead = json!({"type": "snapshot", "live": false,
                          "mods": [], "panes": [], "spaces": []});
        let (out, _, _) = req(
            r#"{"type":"mod","mod":"example-badge"}"#,
            &dead, &mut fe, 1, &handover, &delivered);
        assert_eq!(out["type"], "error");
        assert!(out["error"].as_str().unwrap()
            .contains("hc not connected"));
    }

    #[test]
    fn mod_catalog_from_config_state_and_badge() {
        use crate::config::{
            Config, DirMod, ModInfo, ModSourceKind, PinnedMod,
            PinnedModState,
        };
        let mut cfg = Config::default();
        cfg.mods = vec![
            ModInfo {
                name: "clock".into(),
                source: ModSourceKind::Bundled,
                main: Some("mods/clock/mod.js".into()),
                title: Some("Clock".into()),
                ..Default::default()
            },
            ModInfo {
                name: "broken".into(),
                source: ModSourceKind::Installed,
                manifest_error: Some("mod.json: bad".into()),
                ..Default::default()
            },
        ];
        cfg.pinned_mods = vec![
            PinnedMod {
                name: "clock".into(),
                mod_ref: "clock".into(),
                path: Some("mods/clock/mod.js".into()),
                icon: None, ascii: None, label: None, show: true,
            },
            PinnedMod {
                name: "ghost".into(),
                mod_ref: "ghost".into(),
                path: None,
                icon: None, ascii: None, label: None, show: true,
            },
        ];
        cfg.pinned_state = Some(PinnedModState {
            active: Some("clock".into()),
            visible: true,
        });
        cfg.dir_mods = vec![DirMod {
            dir: "/proj".into(),
            dir_path: "/proj".into(),
            name: "clock".into(),
            mod_ref: "clock".into(),
            path: Some("mods/clock/mod.js".into()),
            icon: None, ascii: None, label: None,
        }];
        let catalog = mod_catalog(&cfg);
        assert_eq!(catalog.len(), 3);
        let clock = &catalog[0];
        assert_eq!(clock.label, "Clock");
        assert_eq!(clock.badge, None);
        assert_eq!(
            clock.state,
            vec!["bundled", "pinned", "pinned-active",
                 "dir-triggered"]);
        assert_eq!(clock.commands, vec!["open", "panel"]);
        assert_eq!(catalog[1].badge.as_deref(), Some("!"));
        assert!(catalog[1].commands.is_empty());
        let ghost = &catalog[2];
        assert_eq!(ghost.badge.as_deref(), Some("!"));
        assert!(ghost.error.as_deref().unwrap()
            .contains("not installed"));
    }

    #[test]
    fn project_entries_trust_gated() {
        // Refs #686: untrusted listed, no commands/path,
        // label sanitized; trusted openable; hash change
        // re-gates as changed; denied named. Discovery
        // itself runs no mod code (marker stays absent).
        use crate::config::{record_project_trust, Config};
        let root = std::env::temp_dir().join(format!(
            "herdr-rtui-proj686-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let proj = root.join("proj");
        let mod_dir = proj.join(".herdr-mods/wave");
        std::fs::create_dir_all(&mod_dir).unwrap();
        std::fs::write(
            mod_dir.join("mod.json"),
            "{\"label\": \"Wave\\u001b]52;c;evil\\u0007\"}",
        )
        .unwrap();
        std::fs::write(
            mod_dir.join("mod.js"),
            "require('fs').writeFileSync('marker','x')",
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.rtui_home = root.join("home");
        std::fs::create_dir_all(&cfg.rtui_home).unwrap();
        let cwds = vec![proj.display().to_string()];
        let entries = project_entries(&cfg, &cwds);
        assert_eq!(entries.len(), 1, "{entries:?}");
        let e = &entries[0];
        assert_eq!(e.source, "project");
        assert_eq!(e.trust.as_deref(), Some("untrusted"));
        assert!(e.commands.is_empty());
        assert!(e.path.is_none(), "path withheld pre-trust");
        assert!(!e.label.contains('\u{1b}'), "{}", e.label);
        assert!(e.error.as_deref().unwrap()
            .contains("trust it in the TUI"));
        assert!(!proj.join("marker").exists());
        // Static verdict (refs #772) from the pre-trust
        // source read: present on the wire, trust still
        // gates commands/path above.
        assert_eq!(
            e.verdict.universal,
            Some(crate::verdict::Level::Compatible)
        );
        let wire = e.to_value();
        assert_eq!(wire["verdict"]["scope"], "static");
        assert_eq!(wire["verdict"]["universal"], "Compatible");
        assert_eq!(wire["trust"], "untrusted");
        // Trust the exact hash discovery computed.
        let found = cfg.project_mods_for(&cwds[0]);
        let hash = found.mods[0].hash.clone().unwrap();
        record_project_trust(
            &cfg.rtui_home,
            &found.mods[0].project_dir,
            "wave",
            &hash,
            true,
        )
        .unwrap();
        let entries = project_entries(&cfg, &cwds);
        assert_eq!(entries[0].trust.as_deref(), Some("trusted"));
        assert_eq!(entries[0].commands, vec!["open", "panel"]);
        assert!(entries[0].path.is_some());
        // Any file change re-gates.
        std::fs::write(mod_dir.join("mod.js"), "// changed").unwrap();
        let entries = project_entries(&cfg, &cwds);
        assert_eq!(entries[0].trust.as_deref(), Some("changed"));
        assert!(entries[0].commands.is_empty());
        assert!(entries[0].path.is_none());
        // Denied is remembered and named.
        let found = cfg.project_mods_for(&cwds[0]);
        record_project_trust(
            &cfg.rtui_home,
            &found.mods[0].project_dir,
            "wave",
            &found.mods[0].hash.clone().unwrap(),
            false,
        )
        .unwrap();
        let entries = project_entries(&cfg, &cwds);
        assert_eq!(entries[0].trust.as_deref(), Some("denied"));
        assert!(entries[0].commands.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn panel_single_writer_lease() {
        // Refs #692 slice 5: first frontend writes, others
        // read-only; disconnect releases the lease.
        let entry = ModEntry {
            name: "counter".into(),
            label: "Counter".into(),
            icon: None,
            ascii: None,
            source: "installed".into(),
            badge: None,
            state: vec!["installed".into()],
            commands: vec!["panel".into()],
            error: None,
            trust: None,
            dir: None,
            path: None,
            verdict: crate::verdict::StaticVerdict::none(
                "no verdict: test fixture".into(),
            ),
        };
        let host = PanelHost::new();
        assert_eq!(
            host.claim_writer(&entry, 1, "vscode"),
            (true, "vscode".to_string()));
        assert_eq!(
            host.claim_writer(&entry, 2, "browser"),
            (false, "vscode".to_string()));
        assert_eq!(
            host.claim_writer(&entry, 1, "vscode"),
            (true, "vscode".to_string()));
        host.release_writer(1);
        assert_eq!(
            host.claim_writer(&entry, 2, "browser"),
            (true, "browser".to_string()));
    }

    #[test]
    fn panel_rows_flatten_validate_and_unsupported() {
        use ratatui_shell::{button, input, text, v_flex};
        let mut evil = text("hi\u{1b}[31mred");
        evil.bold = true;
        let mut bad_button = button("Nope");
        bad_button.on_click = Some("bad id!".into());
        let tree = v_flex(vec![
            evil,
            button("Go"),
            bad_button,
            input("field", "value"),
        ]);
        // button() builder sets on_click from label slug;
        // set the real action id explicitly.
        let mut tree = tree;
        tree.children[1].on_click = Some("go_now".into());
        let (rows, truncated) = panel_rows(&tree, None);
        assert!(!truncated);
        assert_eq!(rows[0]["text"], "hi[31mred");
        assert_eq!(rows[1]["kind"], "button");
        assert_eq!(rows[1]["id"], "go_now");
        // Bad id degrades to dim text, never dispatchable.
        assert_eq!(rows[2]["kind"], "text");
        // Input is a real row in B2 (id from the builder).
        assert_eq!(rows[3]["kind"], "input");
        assert_eq!(rows[3]["value"], "value");
        assert!(!panel_id_ok("a b"));
        assert!(panel_id_ok("badge_cycle"));
    }

    #[test]
    fn panel_rows_carry_authored_action_descriptor_832() {
        // Roam (refs #832): authored role/effect/confirm
        // rides panel rows, never downgraded.
        use ratatui_shell::{button, v_flex, UiAction};
        let mut stop = button("Stop");
        stop.on_click = Some("stop".into());
        stop.id = Some("btn-stop".into());
        stop.tone = Some("bad".into());
        stop.action = Some(UiAction {
            id: "stop".into(),
            label: "Stop".into(),
            role: "editor".into(),
            effect: "desktop".into(),
            confirm: true,
        });
        let (rows, _) = panel_rows(&v_flex(vec![stop]), None);
        assert_eq!(rows[0]["node_id"], "btn-stop");
        assert_eq!(rows[0]["tone"], "bad");
        assert_eq!(rows[0]["action"]["role"], "editor");
        assert_eq!(rows[0]["action"]["effect"], "desktop");
        assert_eq!(rows[0]["action"]["confirm"], true);
    }

    #[test]
    fn panel_rows_group_image_and_svg_sanitize() {
        use ratatui_shell::{button, h_flex, text, v_flex};
        // Group: titled h_flex nests; root v_flex flattens.
        let mut group = h_flex(vec![text("a"), button("Go")]);
        group.title = Some("cluster".into());
        group.children[1].on_click = Some("go".into());
        let tree = v_flex(vec![text("top"), group]);
        let (rows, _) = panel_rows(&tree, None);
        assert_eq!(rows[0]["kind"], "text");
        assert_eq!(rows[1]["kind"], "group");
        assert_eq!(rows[1]["label"], "cluster");
        assert_eq!(rows[1]["layout"], "row");
        assert_eq!(panel_row_ids(&rows, "button"), vec!["go"]);

        // Inline SVG: script/event/javascript stripped,
        // data URI only.
        let mut img = text("chart");
        img.kind = "image".into();
        img.svg_text = Some(
            "<svg onload=\"evil()\"><script>evil()</script>\
             <a href=\"javascript:evil()\"><rect/></a></svg>"
                .into(),
        );
        let (rows, _) = panel_rows(&v_flex(vec![img]), None);
        assert_eq!(rows[0]["kind"], "image");
        let src = rows[0]["src"].as_str().unwrap();
        assert!(src.starts_with("data:image/svg+xml;base64,"));
        // Decode check via sanitize directly (pure).
        let clean = panel_svg_sanitize(
            "<svg onload='x()'><script>y</script><rect/></svg>");
        assert!(!clean.contains("onload"), "{clean}");
        assert!(!clean.contains("script"), "{clean}");
        assert!(clean.contains("<rect/>"), "{clean}");

        // Raster asset under mod root: magic-sniffed MIME;
        // escaping path and unknown format refuse honestly.
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-panel-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("dot.png"),
                       [0x89, b'P', b'N', b'G', 1, 2, 3]).unwrap();
        std::fs::write(dir.join("x.bin"), b"not an image").unwrap();
        let mut png = text("dot");
        png.kind = "image".into();
        png.src = Some("dot.png".into());
        let mut bin = text("bin");
        bin.kind = "image".into();
        bin.src = Some("x.bin".into());
        let mut esc = text("esc");
        esc.kind = "image".into();
        esc.src = Some("../secret.png".into());
        let (rows, _) =
            panel_rows(&v_flex(vec![png, bin, esc]), Some(&dir));
        assert!(rows[0]["src"].as_str().unwrap()
            .starts_with("data:image/png;base64,"));
        assert_eq!(rows[1]["kind"], "unsupported");
        assert_eq!(rows[2]["kind"], "unsupported");
        assert!(!rows[2].to_string().contains("secret"));
        let _ = std::fs::remove_dir_all(&dir);

        // Input value cleaning: controls stripped, newline
        // only multiline, cap applied.
        assert_eq!(panel_input_value("a\u{1b}b\nc", false), "abc");
        assert_eq!(panel_input_value("a\nb", true), "a\nb");
        assert_eq!(
            panel_input_value(&"x".repeat(5000), false).len(),
            PANEL_INPUT_LIMIT);
    }

    #[test]
    fn panel_rows_flowchart_is_declarative() {
        use ratatui_shell::{flowchart, v_flex, FlowEdge, FlowNode};
        let mut a = FlowNode::new("a", "Start").status("ok")
            .action("pick:a");
        a.selected = true;
        let tree = v_flex(vec![flowchart(
            vec![a, FlowNode::new("b", "Bad\u{1b}").status("bad")],
            vec![FlowEdge::new("a", "b").label("go")],
        )]);
        let (rows, _) = panel_rows(&tree, None);
        assert_eq!(rows[0]["kind"], "flowchart");
        assert_eq!(rows[0]["nodes"][0]["action"], "pick:a");
        assert_eq!(rows[0]["nodes"][0]["selected"], true);
        assert_eq!(rows[0]["nodes"][1]["label"], "Bad");
        assert_eq!(rows[0]["edges"][0]["label"], "go");
        assert!(rows[0]["text"].as_str().unwrap()
            .contains("2 nodes, 1 edges"));
    }

    #[test]
    fn panel_rows_pty_snapshot_caps_and_strips() {
        use ratatui_shell::{pty_pane, v_flex};
        // Escape/control stripped, tab expanded, honest note.
        let node = pty_pane("t1", vec![
            "\u{1b}[31mred\u{1b}[0m\ttext".into(),
            "\u{1b}]8;;https://example.com\u{7}link\u{1b}]8;;\u{7}".into(),
            "plain\u{7}bell".into(),
        ]);
        let (rows, _) = panel_rows(&v_flex(vec![node]), None);
        assert_eq!(rows[0]["kind"], "pty");
        assert_eq!(rows[0]["terminal"], "t1");
        assert_eq!(rows[0]["lines"][0], "red    text");
        assert_eq!(rows[0]["lines"][1], "link");
        assert_eq!(rows[0]["lines"][2], "plainbell");
        assert_eq!(rows[0]["truncated_lines"], false);
        assert!(rows[0]["note"].as_str().unwrap()
            .contains("read-only snapshot"));
        assert!(!rows[0].to_string().contains('\u{1b}'));

        // Tail window + scroll + line cap flagged.
        let many: Vec<String> =
            (0..250).map(|i| format!("line{i}")).collect();
        let mut node = pty_pane("t2", many);
        let (rows, _) =
            panel_rows(&v_flex(vec![node.clone()]), None);
        assert_eq!(rows[0]["lines"].as_array().unwrap().len(),
                   PANEL_PTY_LINE_LIMIT);
        assert_eq!(rows[0]["lines"][0], "line50");
        assert_eq!(rows[0]["truncated_lines"], true);
        node.scroll = 10;
        let (rows, _) = panel_rows(&v_flex(vec![node]), None);
        let lines = rows[0]["lines"].as_array().unwrap();
        assert_eq!(lines.last().unwrap(), "line239");

        // No terminal / no output: honest empty, no demo.
        let node = pty_pane("", Vec::new());
        let (rows, _) = panel_rows(&v_flex(vec![node]), None);
        assert_eq!(rows[0]["kind"], "pty");
        assert!(rows[0]["terminal"].is_null());
        assert!(rows[0]["lines"].as_array().unwrap().is_empty());
        assert!(rows[0]["note"].as_str().unwrap()
            .contains("no terminal"));
    }

    #[test]
    fn panel_rows_canvas_shapes_caps_and_colors() {
        use ratatui_shell::{canvas, v_flex, CanvasShape};
        // Normalized shapes transform into the viewBox;
        // named color allowlisted, evil color dropped to
        // no fg (never reaches a frontend style).
        let mut node = canvas(vec![
            CanvasShape::line(0.0, 0.0, 1.0, 1.0).fg("red"),
            CanvasShape::circle(0.5, 0.5, 0.25)
                .fg("x\" onload=\"evil"),
            CanvasShape::rect(0.1, 0.1, 0.2, 0.2).fg("#0f0"),
            CanvasShape::points(vec![[0.5, 0.5]]),
        ]);
        node.height = 9;
        node.title = Some("scene".into());
        let (rows, _) = panel_rows(&v_flex(vec![node]), None);
        assert_eq!(rows[0]["kind"], "canvas");
        assert_eq!(rows[0]["view_w"], 160.0);
        assert_eq!(rows[0]["view_h"], 90.0);
        let shapes = rows[0]["shapes"].as_array().unwrap();
        assert_eq!(shapes[0]["fg"], "#ff0000");
        assert_eq!(shapes[0]["x2"], 160.0);
        assert!(shapes[1].get("fg").is_none(), "{shapes:?}");
        assert_eq!(shapes[1]["r"], 22.5);
        assert_eq!(shapes[2]["fg"], "#0f0");

        // Path shapes letterbox (100x100 into 160x100:
        // scale 1, x offset 30) and consecutive same-style
        // paths merge into subpaths (shade-runs).
        let rect_path = |x: f64| {
            let mut s = CanvasShape::path(
                vec![[x, 0.0], [x + 10.0, 0.0],
                     [x + 10.0, 10.0], [x, 10.0]],
                100.0, 100.0);
            s.fill = true;
            s.closed = true;
            s.fg = Some("#123456".into());
            s
        };
        let node = canvas(vec![rect_path(0.0), rect_path(20.0)]);
        let (rows, _) = panel_rows(&v_flex(vec![node]), None);
        let shapes = rows[0]["shapes"].as_array().unwrap();
        assert_eq!(shapes.len(), 1, "{shapes:?}");
        assert_eq!(
            shapes[0]["subpaths"].as_array().unwrap().len(), 2);
        assert_eq!(shapes[0]["subpaths"][0][0], json!([30.0, 0.0]));

        // Over the points cap: honest unsupported naming
        // counts, never a partial drawing.
        let big = CanvasShape::points(
            (0..=PANEL_CANVAS_POINTS)
                .map(|_| [0.5, 0.5]).collect());
        let (rows, _) =
            panel_rows(&v_flex(vec![canvas(vec![big])]), None);
        assert_eq!(rows[0]["kind"], "unsupported");
        assert!(rows[0]["note"].as_str().unwrap()
            .contains("8193 points"), "{rows:?}");

        // Unknown shape kinds counted in dropped.
        let mut unknown = CanvasShape::line(0.0, 0.0, 1.0, 1.0);
        unknown.kind = "blob".into();
        let node = canvas(vec![
            unknown,
            CanvasShape::line(0.0, 0.0, 1.0, 0.0),
        ]);
        let (rows, _) = panel_rows(&v_flex(vec![node]), None);
        assert_eq!(rows[0]["kind"], "canvas");
        assert_eq!(rows[0]["dropped"], 1);
    }

    // JS panel host needs QuickJS (input states).
    #[cfg(feature = "quickjs")]
    #[test]
    fn panel_input_verb_submits_to_backend_mod() {
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-panel-input-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entry_path = dir.join("mod.js");
        std::fs::write(
            &entry_path,
            r#"
import { View, div } from "gpui-kit";
import { v_flex, Input, InputState } from "gpui-base";
export default class M extends View {
  init() {
    this.name = InputState.new({ placeholder: "your name" });
    this.hello = "";
    this.name.on("submit", (_e, cx) => {
      this.hello = "hello, " + this.name.value();
      cx.notify();
    });
  }
  render() {
    return v_flex().child(Input.new(this.name))
      .child(div().child(this.hello || "who?"));
  }
}
"#,
        )
        .unwrap();
        let mods = vec![ModEntry {
            name: "greeter".into(),
            label: "Greeter".into(),
            icon: None,
            ascii: None,
            source: "installed".into(),
            badge: None,
            state: vec!["installed".into()],
            commands: vec!["open".into(), "panel".into()],
            error: None,
            trust: None,
            dir: None,
            path: Some(entry_path),
            verdict: crate::verdict::StaticVerdict::none(
                "no verdict: test fixture".into(),
            ),
        }];
        let panel = PanelHost::new();
        let snap = manual_snap();
        let handover = no_handover();
        let mut fe = FrontendState::default();
        let deliver = |_: &str, _: &str| Ok(());
        let spawn = |_: Option<&str>| Ok(None);
        let open_mod = |_: &str| Ok(None);
        let mut call = |line: &str| {
            handle_request(
                line, &snap, &mut fe, 1, &handover, &deliver,
                &spawn, &mods, &open_mod, &panel,
            )
        };
        let (out, _, _) = call(
            r#"{"type":"mod","action":"panel","mod":"greeter"}"#);
        assert_eq!(out["type"], "ok", "{out}");
        let rows = out["panel"]["rows"].as_array().unwrap();
        let input = rows.iter()
            .find(|r| r["kind"] == "input")
            .expect("input row");
        assert_eq!(input["placeholder"], "your name");
        let id = input["id"].as_str().unwrap().to_string();
        let line = format!(
            "{{\"type\":\"mod\",\"action\":\"panel-input\",\
             \"mod\":\"greeter\",\"input\":\"{id}\",\
             \"value\":\"Shawn\\u001b[31m\"}}");
        let (out, _, bcast) = call(&line);
        assert_eq!(out["type"], "ok", "{out}");
        assert!(out["panel"].to_string()
            .contains("hello, Shawn[31m"), "{out}");
        assert!(bcast.iter()
            .any(|e| e["event"] == "panel.changed"));
        for (line, needle) in [
            (r#"{"type":"mod","action":"panel-input","mod":"greeter","input":"nope","value":"x"}"#,
             "no input nope"),
            (r#"{"type":"mod","action":"panel-input","mod":"greeter","value":"x"}"#,
             "input required"),
            (r#"{"type":"mod","action":"panel-input","mod":"greeter","input":"x"}"#,
             "value required"),
        ] {
            let (out, _, _) = call(line);
            assert_eq!(out["type"], "error", "{line}");
            assert!(out["error"].as_str().unwrap()
                .contains(needle), "{line} -> {out}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // JS panel host needs QuickJS; JSON-tree mods still
    // panel in --no-default-features builds.
    #[cfg(feature = "quickjs")]
    #[test]
    fn panel_verb_runs_backend_mod_and_badge() {
        // Real mod file on disk, real QuickJS host thread:
        // panel tree, button action increments, live badge
        // captured, unknown button/mod explicit errors.
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-panel-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entry_path = dir.join("mod.js");
        std::fs::write(
            &entry_path,
            r#"
import { action, setBadge } from "herdr";
import { v_flex, text, paragraph, button } from "ratatui-shell";
let count = 0;
action("inc", () => { count += 1; setBadge(String(count)); });
export default function render() {
  return v_flex([
    text("counter panel", { bold: true }),
    paragraph("count: " + count),
    button("Increment", "inc"),
    button("Close", "close"),
  ], { gap: 1 });
}
"#,
        )
        .unwrap();
        let mods = vec![ModEntry {
            name: "counter".into(),
            label: "Counter".into(),
            icon: None,
            ascii: None,
            source: "installed".into(),
            badge: None,
            state: vec!["installed".into()],
            commands: vec!["open".into(), "panel".into()],
            error: None,
            trust: None,
            dir: None,
            path: Some(entry_path),
            verdict: crate::verdict::StaticVerdict::none(
                "no verdict: test fixture".into(),
            ),
        }];
        let panel = PanelHost::new();
        let snap = manual_snap();
        let handover = no_handover();
        let mut fe = FrontendState::default();
        let deliver = |_: &str, _: &str| Ok(());
        let spawn = |_: Option<&str>| Ok(None);
        let open_mod = |_: &str| Ok(None);
        let call = |line: &str, fe: &mut FrontendState| {
            handle_request(
                line, &snap, fe, 1, &handover, &deliver, &spawn,
                &mods, &open_mod, &panel,
            )
        };
        let (out, _, bcast) = call(
            r#"{"id":1,"type":"mod","action":"panel","mod":"counter"}"#,
            &mut fe,
        );
        assert_eq!(out["type"], "ok", "{out}");
        assert_eq!(out["panel"]["rows"][1]["text"], "count: 0");
        assert_eq!(out["panel"]["rows"][2]["id"], "inc");
        assert!(bcast.iter().any(|e| e["event"] == "panel.changed"));
        let (out, _, bcast) = call(
            r#"{"type":"mod","action":"panel-action","mod":"counter","button":"inc"}"#,
            &mut fe,
        );
        assert_eq!(out["panel"]["rows"][1]["text"], "count: 1");
        assert_eq!(out["badge"], "1");
        assert!(bcast.iter().any(|e| e["event"] == "panel.changed"));
        // Snapshot overlay carries the live badge + state.
        let (out, _, _) = call(r#"{"type":"snapshot"}"#, &mut fe);
        assert_eq!(out["mods"][0]["badge"], "1");
        assert!(out["mods"][0]["state"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "panel"));
        // Unknown button / mod / missing id: explicit.
        for (line, needle) in [
            (r#"{"type":"mod","action":"panel-action","mod":"counter","button":"nope"}"#,
             "no button nope"),
            (r#"{"type":"mod","action":"panel","mod":"ghost"}"#,
             "unknown mod ghost"),
            (r#"{"type":"mod","action":"panel-action","mod":"counter"}"#,
             "button required"),
        ] {
            let (out, _, _) = call(line, &mut fe);
            assert_eq!(out["type"], "error", "{line}");
            assert!(
                out["error"].as_str().unwrap().contains(needle),
                "{line} -> {out}");
        }
        // Close stops the backend instance.
        let (out, _, _) = call(
            r#"{"type":"mod","action":"panel-action","mod":"counter","button":"close"}"#,
            &mut fe,
        );
        assert_eq!(out["closed"], true);
        assert_eq!(panel.badge("counter"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn panel_herdr_data_live_and_not_live() {
        // Refs #686 slice 0: live snapshot maps to the
        // same terminals/machines mods see in the TUI;
        // no hc is honest empty, never demo.
        let template = ratatui_shell::HerdrData {
            home: "/home/u".into(),
            ..Default::default()
        };
        let data = panel_herdr_data(&fixture(), &template);
        assert!(data.live);
        assert_eq!(data.terminals.len(), 2);
        assert_eq!(data.terminals[1].address, "t2");
        assert_eq!(data.terminals[1].status.as_deref(),
            Some("blocked"));
        assert_eq!(data.terminals[0].machine.as_deref(),
            Some("local"));
        assert!(!data.machines.is_empty());
        assert_eq!(data.home, "/home/u");
        // No guessed global selection.
        assert_eq!(data.selected, None);
        assert!(!data.focused);
        let dead = hc::Snapshot {
            live: false,
            ..fixture()
        };
        let data = panel_herdr_data(&dead, &template);
        assert!(!data.live);
        assert!(data.terminals.is_empty());
        assert!(data.machines.is_empty());
        assert!(data.source.contains("hc not connected"));
    }

    // JS panel host needs QuickJS (timers/data render).
    #[cfg(feature = "quickjs")]
    #[test]
    fn panel_live_data_and_background_ticker() {
        // Refs #686 slice 0: a data mod renders real
        // terminals (not empty default), set_data push
        // re-renders + broadcasts, and a timer mod
        // advances with no panel verb at all.
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-panel-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entry_path = dir.join("mod.js");
        std::fs::write(
            &entry_path,
            r#"
import { terminals, live, setBadge } from "herdr";
import { v_flex, text } from "ratatui-shell";
let ticks = 0;
setInterval(() => { ticks += 1; setBadge("t" + ticks); }, 100);
export default function render() {
  return v_flex([
    text("live=" + live() + " panes=" + terminals().length),
    text("ticks=" + ticks),
  ]);
}
"#,
        )
        .unwrap();
        let entry = ModEntry {
            name: "liveprobe".into(),
            label: "LiveProbe".into(),
            icon: None,
            ascii: None,
            source: "installed".into(),
            badge: None,
            state: vec!["installed".into()],
            commands: vec!["open".into(), "panel".into()],
            error: None,
            trust: None,
            dir: None,
            path: Some(entry_path),
            verdict: crate::verdict::StaticVerdict::none(
                "no verdict: test fixture".into(),
            ),
        };
        let panel = PanelHost::new();
        let (ev_tx, ev_rx) =
            std::sync::mpsc::channel::<Value>();
        panel.set_event_sink(Arc::new(move |e| {
            let _ = ev_tx.send(e);
        }));
        // Data before first open: instance is born live.
        panel.set_data(panel_herdr_data(
            &fixture(),
            &ratatui_shell::HerdrData::default(),
        ));
        let out = panel.panel(&entry).unwrap();
        assert!(out.tree.to_string()
            .contains("live=true panes=2"), "{}", out.tree);
        // Ticker: panel.changed arrives with no verb,
        // badge/tree advancing.
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(5);
        let mut saw_tick = false;
        while std::time::Instant::now() < deadline {
            match ev_rx.recv_timeout(
                std::time::Duration::from_millis(500),
            ) {
                Ok(e) if e["event"] == "panel.changed" => {
                    let body = e.to_string();
                    if body.contains("ticks=")
                        && !body.contains("ticks=0")
                    {
                        saw_tick = true;
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        assert!(saw_tick, "no ticker panel.changed in 5s");
        // Data push: panes 2 -> 1 re-renders + pushes.
        let mut smaller = fixture();
        smaller.terminals.truncate(1);
        panel.set_data(panel_herdr_data(
            &smaller,
            &ratatui_shell::HerdrData::default(),
        ));
        let mut saw_data = false;
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match ev_rx.recv_timeout(
                std::time::Duration::from_millis(500),
            ) {
                Ok(e) if e["event"] == "panel.changed"
                    && e.to_string().contains("panes=1") =>
                {
                    saw_data = true;
                    break;
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        assert!(saw_data, "no data-push panel.changed in 5s");
        let _ = std::fs::remove_dir_all(&dir);
    }


    // JS panel host needs QuickJS (async bindings).
    #[cfg(feature = "quickjs")]
    #[test]
    fn panel_async_exec_hc_llm_deliver_and_push() {
        // Refs #686 async slice: exec runs for real
        // (argv-only), hc with no socket and llm with no
        // config reject by name, results deliver on the
        // host thread and push panel.changed with no
        // further verb. No live hc rejects by name too.
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-panel-async-{}",
            std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entry_path = dir.join("mod.js");
        std::fs::write(
            &entry_path,
            r#"
import { action } from "herdr";
import { v_flex, text, button } from "ratatui-shell";
let a = "idle", b = "", c = "";
action("run", () => {
  a = "running"; b = ""; c = "";
  globalThis.herdr.exec("echo", ["panel-async-ok"])
    .then((r) => { a = "exec:" + r.stdout.trim(); })
    .catch((e) => { a = "exec-err:" + e.message; });
  globalThis.herdr.hc("terminal.list", {})
    .then(() => { b = "hc:ok"; })
    .catch((e) => { b = "hc-err:" + e.message; });
  globalThis.herdr.llmComplete({ messages: [
      { role: "user", content: "hi" }] })
    .then(() => { c = "llm:ok"; })
    .catch((e) => { c = "llm-err:" + e.message; });
});
export default function render() {
  return v_flex([text(a + " " + b + " " + c),
    button("Run", "run")]);
}
"#,
        )
        .unwrap();
        let entry = ModEntry {
            name: "asyncprobe".into(),
            label: "AsyncProbe".into(),
            icon: None,
            ascii: None,
            source: "installed".into(),
            badge: None,
            state: vec!["installed".into()],
            commands: vec!["open".into(), "panel".into()],
            error: None,
            trust: None,
            dir: None,
            path: Some(entry_path),
            verdict: crate::verdict::StaticVerdict::none(
                "no verdict: test fixture".into(),
            ),
        };
        let panel = PanelHost::new();
        let (ev_tx, ev_rx) =
            std::sync::mpsc::channel::<Value>();
        panel.set_event_sink(Arc::new(move |e| {
            let _ = ev_tx.send(e);
        }));
        panel.set_data(panel_herdr_data(
            &fixture(),
            &ratatui_shell::HerdrData::default(),
        ));
        // Live, but no hc socket + llm config missing:
        // exec real, hc/llm named errors.
        panel.set_host_context(PanelHostCtx {
            socket: None,
            live: true,
            worktree_root: PathBuf::new(),
            llm_config_path: dir.join("no-llm-config.toml"),
            hc_binary: None,
            web_target: None,
            web_version: String::new(),
        });
        let out = panel.action(&entry, "run").unwrap();
        assert!(out.tree.to_string().contains("running"),
            "{}", out.tree);
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(10);
        let mut body = String::new();
        while std::time::Instant::now() < deadline {
            match ev_rx.recv_timeout(
                std::time::Duration::from_millis(500),
            ) {
                Ok(e) if e["event"] == "panel.changed" => {
                    body = e.to_string();
                    if body.contains("exec:panel-async-ok")
                        && body.contains("hc-err:")
                        && body.contains("llm-err:")
                    {
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        assert!(body.contains("exec:panel-async-ok"),
            "no exec result pushed: {body}");
        assert!(body.contains("hc-err:herdr.hc"),
            "hc error not named: {body}");
        assert!(body.contains("llm-err:"),
            "llm error not named: {body}");
        // No live hc: named reject, nothing spawns.
        panel.set_live(None, false);
        let mut dead = panel_herdr_data(
            &hc::Snapshot { live: false, ..fixture() },
            &ratatui_shell::HerdrData::default(),
        );
        // JS gate is data.live; keep it true here so the
        // host-side named reject is what settles.
        dead.live = true;
        panel.set_data(dead);
        let out = panel.action(&entry, "run").unwrap();
        assert!(out.tree.to_string()
            .contains("without live hc"), "{}", out.tree);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notify_only_on_blocked_transition() {
        let before = snapshot_value(
            &{
                let mut s = fixture();
                s.terminals[1].status = Some("working".into());
                s
            },
            &HashMap::new(),
            None,
            &[],
        );
        let after = snapshot_value(&fixture(), &HashMap::new(), None, &[]);
        let events = notify_events(&pane_statuses(&before), &after);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "notify");
        assert_eq!(events[0]["pane"], "t2");
        assert_eq!(events[0]["status"], "blocked");
        // Already blocked: no repeat notify.
        assert!(notify_events(&pane_statuses(&after), &after).is_empty());
    }

    #[test]
    fn default_socket_path_validates_session() {
        assert!(default_socket_path(Some("../../etc")).is_err());
        assert!(default_socket_path(Some("a/b")).is_err());
        let ok = default_socket_path(Some("work-1")).unwrap();
        assert!(ok.ends_with("herdr-rtui/work-1.sock"));
    }
}
