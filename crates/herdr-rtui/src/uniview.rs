//! UniView v1 component support matrix (refs #840,
//! #853): the single source data for which UniView
//! components each face supports, and every surface
//! that reviews it — the `uniview` CLI command (text /
//! `--json` / `--live`), the web dashboard `/uniview/`
//! page, and the generated markdown table embedded in
//! README EN/zh-TW, the user guide and `--skill`.
//! UniView carries only the components human + AI need
//! to work together (needs-you, approve/choose, ask,
//! status, switch, progress, link); detail info lives
//! on web pages, and UniView carries the decision plus
//! a link to that detail. The same QuickJS mod runs on
//! every supporting face without recompile; a face that
//! cannot show a component degrades by name with a
//! detail link, never faked.
//!
//! Principle: Honesty.
//! Class: just-us.
//! Boundary: matrix data + renderers + the `uniview` CLI verb only; faces render components themselves, daemon protocol unchanged (no face capability declaration exists yet, `--live` names that).
//! Stock upstream: UniView is rtui-defined (ours, refs #840/#853); no equivalent in in-repo upstream docs (herdr-app GUI UNVERIFIED).

use serde_json::{json, Value};

/// Support level of one component on one face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// Face renders/acts on it natively.
    Native,
    /// Reduced form (e.g. HUD pill, count only).
    Reduced,
    /// Named unavailable + detail link, never faked.
    Unavailable,
}

impl Support {
    pub fn as_str(self) -> &'static str {
        match self {
            Support::Native => "native",
            Support::Reduced => "reduced",
            Support::Unavailable => "named-unavailable",
        }
    }
    fn symbol(self, ascii: bool) -> &'static str {
        match (self, ascii) {
            (Support::Native, false) => "✓",
            (Support::Reduced, false) => "~",
            (Support::Unavailable, false) => "—",
            (Support::Native, true) => "Y",
            (Support::Reduced, true) => "~",
            (Support::Unavailable, true) => "-",
        }
    }
}

use Support::{Native as N, Reduced as R, Unavailable as U};

/// One face (surface) that renders UniView.
pub struct Face {
    pub id: &'static str,
    pub label: &'static str,
    /// Short code for narrow terminals.
    pub code: &'static str,
    /// False = locked v1 target only, face UI not
    /// landed yet (Android); never claim it exists.
    pub verified: bool,
    pub note: &'static str,
}

/// Face order is the locked v1 column order.
pub const FACES: &[Face] = &[
    Face { id: "tui", label: "TUI", code: "TUI", verified: true, note: "terminal face" },
    Face { id: "web", label: "Web", code: "WEB", verified: true, note: "web dashboard face; detail lives here" },
    Face { id: "hud", label: "HUD", code: "HUD", verified: true, note: "desktop HUD, reduced form" },
    Face {
        id: "android",
        label: "Android",
        code: "AND",
        verified: false,
        note: "v1 target, unverified - Android face UI not landed",
    },
    Face { id: "vscode", label: "VS Code", code: "VSC", verified: true, note: "VS Code extension face" },
    Face { id: "guest", label: "Guest", code: "GST", verified: true, note: "roam/layout-tab guest face" },
];

/// Component groups in locked v1 order.
pub const GROUPS: &[(&str, &str)] = &[
    ("core", "Core - every face"),
    ("input", "Input - most faces"),
    ("layout", "Layout - simple only"),
    ("face-capability", "Face capability - not core UniView"),
];

/// One UniView component row. `support` is per face in
/// `FACES` order (TUI/Web/HUD/Android/VS Code/Guest).
pub struct Component {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub note: Option<&'static str>,
    pub support: [Support; 6],
}

/// The locked UniView v1 matrix (refs #840/#853).
/// Adjust a row here and every surface follows; the
/// anti-drift test fails until the docs tables are
/// regenerated to match.
pub const COMPONENTS: &[Component] = &[
    Component { id: "text-heading-badge", label: "text / heading / badge", group: "core", note: None, support: [N, N, N, N, N, N] },
    Component { id: "status", label: "status", group: "core", note: None, support: [N, N, N, N, N, N] },
    Component { id: "button-action", label: "button / action", group: "core", note: Some("HUD: Stop/pencil-class actions only"), support: [N, N, R, N, N, N] },
    Component { id: "switch", label: "switch", group: "core", note: Some("HUD/guest: state shown, switching elsewhere"), support: [N, N, R, N, N, R] },
    Component { id: "link", label: "link to detail", group: "core", note: None, support: [N, N, R, N, N, N] },
    Component { id: "progress-step-strip", label: "progress / step strip", group: "core", note: Some("current step explicit, never guessed"), support: [N, N, R, N, N, N] },
    Component { id: "needs-you", label: "needs-you card", group: "core", note: Some("HUD: pill form"), support: [N, N, R, N, N, N] },
    Component {
        id: "ask-input",
        label: "ask / input",
        group: "input",
        note: Some("HUD: pencil editor only"),
        support: [N, N, R, N, N, N],
    },
    Component { id: "textarea", label: "textarea", group: "input", note: None, support: [N, N, U, N, N, N] },
    Component { id: "choose-picker", label: "choose / picker", group: "input", note: None, support: [N, N, U, N, N, N] },
    Component { id: "group-row-column", label: "group / row / column", group: "layout", note: Some("HUD: flattened to pill"), support: [N, N, R, N, N, N] },
    Component { id: "short-list", label: "short list", group: "layout", note: Some("stable order; HUD: count only"), support: [N, N, R, N, N, N] },
    Component { id: "canvas-flowchart-full", label: "canvas / flowchart full", group: "face-capability", note: Some("UniView carries step strip + link; full detail is web"), support: [N, N, U, R, R, R] },
    Component { id: "image-svg", label: "image / svg", group: "face-capability", note: None, support: [R, N, U, N, N, R] },
    Component { id: "pty-pane", label: "pty pane", group: "face-capability", note: Some("non-TUI faces: read-only snapshot or named"), support: [N, R, U, R, R, R] },
    Component { id: "panel-html", label: "panel.html", group: "face-capability", note: Some("declarative fallback required"), support: [U, N, U, R, N, U] },
];

fn group_label(id: &str) -> &'static str {
    GROUPS
        .iter()
        .find(|(g, _)| *g == id)
        .map(|(_, label)| *label)
        .unwrap_or("unknown group")
}

/// Word-wrap `text` to `width` columns (char count;
/// matrix text is ASCII plus one-cell symbols). Long
/// words (paths in daemon errors) hard-split so no
/// line ever overflows the requested width.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_string();
        loop {
            let cur_len = cur.chars().count();
            let word_len = word.chars().count();
            if cur_len == 0 && word_len <= width {
                cur = word;
                break;
            }
            if cur_len > 0 && cur_len + 1 + word_len <= width {
                cur.push(' ');
                cur.push_str(&word);
                break;
            }
            if cur_len > 0 {
                lines.push(std::mem::take(&mut cur));
                continue;
            }
            // Single word longer than the line: split it.
            let head: String = word.chars().take(width).collect();
            word = word.chars().skip(width).collect();
            lines.push(head);
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn truncate(text: &str, width: usize, ascii: bool) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    if width <= 3 {
        return text.chars().take(width).collect();
    }
    let mark = if ascii { "..." } else { "…" };
    let keep = width - mark.chars().count();
    let mut out: String = text.chars().take(keep).collect();
    out.push_str(mark);
    out
}

fn pad(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        text.to_string()
    } else {
        format!("{text}{}", " ".repeat(width - len))
    }
}

/// Plain-text matrix for the terminal. No line exceeds
/// `width` columns; narrow widths use face codes with
/// the legend naming them.
pub fn render_text(width: usize, ascii: bool) -> String {
    let width = width.clamp(40, 200);
    let (col, codes) = if width >= 90 {
        (8, false)
    } else if width >= 72 {
        (7, false)
    } else {
        (4, true)
    };
    let label_w = width - FACES.len() * (col + 1);
    let mut out: Vec<String> = Vec::new();
    let dash = if ascii { "-" } else { "—" };
    out.extend(wrap(
        &format!("UniView v1 support matrix (refs #840/#853) {dash} locked target"),
        width,
    ));
    out.extend(wrap(
        "UniView = required human+AI working components only; detail info lives on web pages, UniView carries the decision + link. Same QuickJS mod on every supporting face, no recompile.",
        width,
    ));
    out.push(String::new());
    let mut header = pad("component", label_w);
    for face in FACES {
        let name = if codes { face.code } else { face.label };
        header.push(' ');
        header.push_str(&pad(&truncate(name, col, ascii), col));
    }
    out.push(header.trim_end().to_string());
    let mut last_group = "";
    for component in COMPONENTS {
        if component.group != last_group {
            last_group = component.group;
            out.push(truncate(
                &format!("-- {} --", group_label(component.group)),
                width,
                ascii,
            ));
        }
        let mut row = pad(&truncate(component.label, label_w, ascii), label_w);
        for support in component.support {
            row.push(' ');
            row.push_str(&pad(support.symbol(ascii), col));
        }
        out.push(row.trim_end().to_string());
    }
    out.push(String::new());
    let (native, unavailable, pencil) = if ascii {
        ("Y", "-", "pencil")
    } else {
        ("✓", "—", "✎")
    };
    out.extend(wrap(
        &format!(
            "Legend: {native} native, ~ reduced form, {unavailable} named unavailable + detail link (never faked). Faces: TUI / Web / HUD / Android / VS Code / Guest{}",
            if codes {
                " (codes TUI WEB HUD AND VSC GST)"
            } else {
                ""
            }
        ),
        width,
    ));
    out.extend(wrap(
        &format!(
            "HUD ask/input is {pencil} editor only; textarea and choose/picker are named unavailable on HUD."
        ),
        width,
    ));
    out.extend(wrap(
        "Android: v1 target, unverified - Android face UI not landed; the column is the locked target, not existing UI.",
        width,
    ));
    out.extend(wrap(
        "verified: true (--json) means a renderer/code path exists for that face in this build, not real-device verification; HUD/VS Code/guest rows still need real-device checks. verified: false = target only, no face UI yet.",
        width,
    ));
    out.extend(wrap(
        "Review: herdr-rtui uniview [--json] [--live] [--ascii] [--width N]; web dashboard /uniview/.",
        width,
    ));
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Machine-readable matrix. Stable schema: bump
/// `version` only on a breaking shape change; adding
/// a component/face is additive.
pub fn matrix_json() -> Value {
    json!({
        "schema": "herdr-rtui/uniview-matrix",
        "version": 1,
        "basis": "locked-v1-target",
        "refs": ["#840", "#853"],
        "note": "Static locked UniView v1 target. verified:true means a renderer/code path exists for that face in this build, not real-device verification (HUD/VS Code/guest rows still need real-device checks); verified:false (Android) means target only, face UI not landed. --live reports what connected faces declare today.",
        "faces": FACES.iter().map(|face| json!({
            "id": face.id,
            "label": face.label,
            "code": face.code,
            "verified": face.verified,
            "note": face.note,
        })).collect::<Vec<_>>(),
        "groups": GROUPS.iter().map(|(id, label)| json!({
            "id": id,
            "label": label,
            "core": *id != "face-capability",
        })).collect::<Vec<_>>(),
        "components": COMPONENTS.iter().map(|component| {
            let mut support = serde_json::Map::new();
            for (face, level) in FACES.iter().zip(component.support.iter()) {
                support.insert(face.id.to_string(), json!({
                    "level": level.as_str(),
                    "verified": face.verified,
                }));
            }
            json!({
                "id": component.id,
                "label": component.label,
                "group": component.group,
                "note": component.note,
                "support": Value::Object(support),
            })
        }).collect::<Vec<_>>(),
        "legend": {
            "native": "face renders/acts on it natively",
            "reduced": "reduced form (e.g. HUD pill, count only)",
            "named-unavailable": "named unavailable + detail link, never faked",
            "verified": "true = renderer/code path exists for that face in this build, not real-device verification; false = target only, no face UI yet",
        },
    })
}

/// Generated markdown table embedded verbatim in
/// README EN/zh-TW, the user guide and SKILL.md.
/// The anti-drift test asserts each surface contains
/// this exact text; hand-editing a doc table fails it.
pub fn render_markdown() -> String {
    let mut out = String::new();
    out.push_str("| Component |");
    for face in FACES {
        out.push_str(&format!(" {} |", face.label));
    }
    out.push('\n');
    out.push_str("|---|");
    for _ in FACES {
        out.push_str("---|");
    }
    out.push('\n');
    let mut last_group = "";
    for component in COMPONENTS {
        if component.group != last_group {
            last_group = component.group;
            out.push_str(&format!("| **{}** |", group_label(component.group)));
            for _ in FACES {
                out.push_str(" |");
            }
            out.push('\n');
        }
        out.push_str(&format!(
            "| {} (`{}`) |",
            component.label, component.id
        ));
        for support in component.support {
            out.push_str(&format!(" {} |", support.symbol(false)));
        }
        out.push('\n');
    }
    out.push_str(
        "\n`✓` native · `~` reduced · `—` named unavailable + detail link. \
         HUD ask/input is ✎ editor only. \
         Android: v1 target, unverified — Android face UI not landed. \
         In `--json`, `verified: true` means a renderer/code path exists for that face in this build, not real-device verification (HUD/VS Code/guest rows still need real-device checks); `verified: false` means target only, no face UI yet.\n",
    );
    out
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Web dashboard `/uniview/` page, rendered from the
/// same data. Static page, no script.
pub fn render_html() -> String {
    let mut rows = String::new();
    let mut last_group = "";
    for component in COMPONENTS {
        if component.group != last_group {
            last_group = component.group;
            rows.push_str(&format!(
                "<tr class=\"group\"><th colspan=\"{}\">{}</th></tr>\n",
                FACES.len() + 1,
                html_escape(group_label(component.group)),
            ));
        }
        rows.push_str(&format!(
            "<tr data-component=\"{}\"><th>{} <code>{}</code>{}</th>",
            component.id,
            html_escape(component.label),
            component.id,
            component
                .note
                .map(|note| format!(
                    "<div class=\"note\">{}</div>",
                    html_escape(note)
                ))
                .unwrap_or_default(),
        ));
        for (face, support) in FACES.iter().zip(component.support.iter()) {
            rows.push_str(&format!(
                "<td title=\"{}: {}{}\">{}</td>",
                html_escape(face.label),
                support.as_str(),
                if face.verified { "" } else { " (target, unverified)" },
                support.symbol(false),
            ));
        }
        rows.push_str("</tr>\n");
    }
    let mut head = String::from("<tr><th>Component</th>");
    for face in FACES {
        head.push_str(&format!(
            "<th>{}{}</th>",
            html_escape(face.label),
            if face.verified {
                ""
            } else {
                "<div class=\"note\">target, unverified</div>"
            },
        ));
    }
    head.push_str("</tr>");
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>UniView v1 support matrix</title>
<style>
body{{font-family:system-ui,sans-serif;margin:1rem;line-height:1.45}}
table{{border-collapse:collapse}}th,td{{border:1px solid #8884;padding:.3rem .5rem;text-align:left}}
td{{text-align:center;font-size:1.1rem}}.group th{{background:#8882}}
.note{{font-weight:normal;font-size:.8rem;opacity:.75}}
</style></head><body>
<p><a href="/">&larr; dashboard</a></p>
<h1>UniView v1 support matrix</h1>
<p>Locked v1 target (refs #840/#853). UniView carries only the
components human + AI need to work together; detail info lives on
web pages, UniView carries the decision + link. Same QuickJS mod on
every supporting face, no recompile. Unsupported components degrade
by name with a detail link, never faked.</p>
<p>✓ native · ~ reduced form · — named unavailable + detail link.
HUD ask/input is ✎ editor only.
<strong>Android: v1 target, unverified — Android face UI not
landed;</strong> the column is the locked target, not existing UI.
In <code>--json</code>, <code>verified: true</code> means a
renderer/code path exists for that face in this build, not
real-device verification (HUD/VS Code/guest rows still need
real-device checks); <code>verified: false</code> means target
only, no face UI yet.</p>
<table>
<thead>{head}</thead>
<tbody>
{rows}</tbody>
</table>
<p>Review from the terminal: <code>herdr-rtui uniview</code>,
<code>herdr-rtui uniview --json</code>,
<code>herdr-rtui uniview --live</code>.</p>
</body></html>
"#
    )
}

/// What `--live` found. There is no face capability
/// declaration in the daemon protocol yet, so a
/// reachable daemon still names every face as missing
/// a declaration — drift is not assessed, never
/// reported as none. Adding declarations is a later
/// protocol slice, not invented here.
pub enum LiveOutcome {
    NoDaemon { error: String },
    Daemon {
        version: String,
        session: String,
        desktop_reported: bool,
    },
}

impl LiveOutcome {
    fn missing_faces() -> Vec<&'static str> {
        FACES.iter().map(|face| face.id).collect()
    }

    pub fn to_json(&self) -> Value {
        match self {
            LiveOutcome::NoDaemon { error } => json!({
                "daemon": "unreachable",
                "error": error,
                "declarations": "none-read",
                "missing_faces": Self::missing_faces(),
                "drift": "not-assessed",
                "note": "No daemon reachable; static locked v1 table still shown. Start the TUI or headless daemon, then re-run --live.",
            }),
            LiveOutcome::Daemon {
                version,
                session,
                desktop_reported,
            } => json!({
                "daemon": "reachable",
                "version": version,
                "session": session,
                "desktop_reported": desktop_reported,
                "declarations": "none",
                "missing_faces": Self::missing_faces(),
                "drift": "not-assessed",
                "note": "Daemon reachable, but no face capability declarations exist yet (protocol has no declaration field); every face is named missing and drift is not assessed, not none.",
            }),
        }
    }

    pub fn render_text(&self, width: usize, ascii: bool) -> String {
        let width = width.clamp(40, 200);
        let mut out: Vec<String> = Vec::new();
        out.push("Live faces vs locked UniView v1:".to_string());
        match self {
            LiveOutcome::NoDaemon { error } => {
                let error = if ascii {
                    error
                        .chars()
                        .map(|c| if c.is_ascii() { c } else { '?' })
                        .collect::<String>()
                } else {
                    error.clone()
                };
                out.extend(wrap(
                    &format!("live: no daemon reachable ({error})"),
                    width,
                ));
                out.extend(wrap(
                    "Static locked v1 table below. Start the TUI or the headless daemon, then re-run: herdr-rtui uniview --live",
                    width,
                ));
            }
            LiveOutcome::Daemon {
                version,
                session,
                desktop_reported,
            } => {
                out.extend(wrap(
                    &format!(
                        "live: daemon reachable (version {version}, session {session}, desktop {})",
                        if *desktop_reported {
                            "reported"
                        } else {
                            "not reported"
                        }
                    ),
                    width,
                ));
                out.extend(wrap(
                    "live: no face capability declarations exist yet - the daemon protocol has no declaration field, so no connected face has declared UniView support.",
                    width,
                ));
                out.extend(wrap(
                    &format!(
                        "live: missing declarations: {}. Drift: not assessed (not none).",
                        Self::missing_faces().join(", ")
                    ),
                    width,
                ));
            }
        }
        out.push(String::new());
        let mut text = out.join("\n");
        text.push('\n');
        text
    }
}

const UNIVIEW_USAGE: &str = "\
herdr-rtui uniview [--json] [--live] [--ascii] [--width N]
                   [--session <name>] [--headless-socket <path>]
                   [--config <path>] [--icons unicode|ascii]
                   [--no-config]

Review the locked UniView v1 component support matrix
(refs #840/#853): components x faces (TUI/Web/HUD/
Android/VS Code/Guest), native / reduced / named-
unavailable + detail link. Android is the v1 target,
unverified (face UI not landed). In --json, verified:true
means a renderer/code path exists for that face in this
build, not real-device verification (HUD/VS Code/guest
rows still need real-device checks); verified:false
means target only, no face UI yet.
  (no flag)  readable table; width from --width, else
             $COLUMNS, else terminal, else 80; ascii
             symbols when --ascii, --icons ascii, or
             settings \"icons\": \"ascii\"
  --json     machine-readable matrix, stable schema
             herdr-rtui/uniview-matrix version 1
  --live     also ask the daemon (never spawns one):
             no daemon = named, static table still
             shown; daemon up but no face capability
             declarations yet = every face named
             missing, drift not assessed. Named live
             outcomes exit 0; bad flags exit 2.
";

/// `herdr-rtui uniview ...` verb. Returns text to print.
pub fn cli_command(raw: &[String]) -> Result<String, String> {
    let mut json_out = false;
    let mut live = false;
    let mut ascii_flag = false;
    let mut width_arg: Option<usize> = None;
    let mut overrides = crate::config::Overrides::default();
    let mut target = crate::web::DaemonTarget::default();
    let mut it = raw[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(UNIVIEW_USAGE.to_string()),
            "--json" => json_out = true,
            "--live" => live = true,
            "--ascii" => ascii_flag = true,
            "--width" => {
                let value = it.next().ok_or("uniview: --width needs columns")?;
                width_arg = Some(
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|w| *w >= 20)
                        .ok_or_else(|| {
                            format!("uniview: --width {value}: not columns >= 20")
                        })?,
                );
            }
            "--session" => {
                let value = it.next().ok_or("uniview: --session needs a name")?;
                target.session = Some(value.clone());
                overrides.session = Some(value.clone());
            }
            "--headless-socket" => {
                target.headless_socket = Some(std::path::PathBuf::from(
                    it.next().ok_or("uniview: --headless-socket needs a path")?,
                ));
            }
            "--config" => {
                overrides.config_file = Some(std::path::PathBuf::from(
                    it.next().ok_or("uniview: --config needs a path")?,
                ));
            }
            "--icons" => {
                overrides.icons = Some(
                    it.next()
                        .ok_or("uniview: --icons needs unicode or ascii")?
                        .clone(),
                );
            }
            "--no-config" => overrides.no_config = true,
            other => {
                return Err(format!(
                    "uniview: unknown argument {other}\n\n{UNIVIEW_USAGE}"
                ))
            }
        }
    }
    let width = width_arg
        .or_else(|| {
            std::env::var("COLUMNS")
                .ok()
                .and_then(|v| v.trim().parse::<usize>().ok())
                .filter(|w| *w >= 20)
        })
        .or_else(|| {
            crossterm::terminal::size()
                .ok()
                .map(|(cols, _)| cols as usize)
                .filter(|w| *w >= 20)
        })
        .unwrap_or(80);
    // Respect the settings icons choice like the TUI
    // chrome does; explicit --ascii/--icons wins.
    let cfg = crate::config::Config::load(&overrides);
    let ascii = ascii_flag || cfg.icons == crate::config::IconSet::Ascii;
    let outcome = if live {
        Some(match crate::web::daemon_info(&target) {
            Ok(info) => LiveOutcome::Daemon {
                version: info
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                session: info
                    .get("session")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                desktop_reported: info
                    .get("desktop")
                    .is_some_and(|d| !d.is_null()),
            },
            Err(error) => LiveOutcome::NoDaemon { error },
        })
    } else {
        None
    };
    if json_out {
        let mut value = matrix_json();
        if let Some(outcome) = &outcome {
            value["live"] = outcome.to_json();
        }
        return Ok(serde_json::to_string_pretty(&value).unwrap());
    }
    let mut text = String::new();
    if let Some(outcome) = &outcome {
        text.push_str(&outcome.render_text(width, ascii));
    }
    text.push_str(&render_text(width, ascii));
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_is_complete_and_locked() {
        // Every component x every face exactly once:
        // unique ids, known groups, 6 support cells.
        let mut ids = std::collections::BTreeSet::new();
        for component in COMPONENTS {
            assert!(ids.insert(component.id), "dup {}", component.id);
            assert!(
                GROUPS.iter().any(|(g, _)| *g == component.group),
                "unknown group {}",
                component.group
            );
            assert_eq!(component.support.len(), FACES.len());
        }
        assert_eq!(COMPONENTS.len(), 16);
        assert_eq!(FACES.len(), 6);
        let cell = |id: &str, face: &str| {
            let component = COMPONENTS.iter().find(|c| c.id == id).unwrap();
            let idx = FACES.iter().position(|f| f.id == face).unwrap();
            component.support[idx]
        };
        // Locked rows spot-checked against the preview.
        assert_eq!(cell("text-heading-badge", "hud"), N);
        assert_eq!(cell("button-action", "hud"), R);
        assert_eq!(cell("switch", "guest"), R);
        assert_eq!(cell("ask-input", "hud"), R);
        assert_eq!(cell("textarea", "hud"), U);
        assert_eq!(cell("choose-picker", "hud"), U);
        assert_eq!(cell("canvas-flowchart-full", "android"), R);
        assert_eq!(cell("image-svg", "tui"), R);
        assert_eq!(cell("pty-pane", "web"), R);
        assert_eq!(cell("panel-html", "tui"), U);
        assert_eq!(cell("panel-html", "guest"), U);
        assert_eq!(cell("panel-html", "vscode"), N);
        // Android honesty: target only, unverified.
        let android = FACES.iter().find(|f| f.id == "android").unwrap();
        assert!(!android.verified);
        assert!(android.note.contains("unverified"));
    }

    #[test]
    fn text_fits_widths_and_ascii_is_ascii() {
        for width in [60, 80, 100] {
            for ascii in [false, true] {
                let text = render_text(width, ascii);
                for line in text.lines() {
                    assert!(
                        line.chars().count() <= width,
                        "width {width} ascii {ascii}: {line:?}"
                    );
                }
                assert!(text.contains("Android"), "{text}");
                assert!(text.contains("unverified"), "{text}");
                assert!(text.contains("real-device"), "{text}");
                assert!(text.contains("verified: false"), "{text}");
                if ascii {
                    assert!(text.is_ascii(), "{text}");
                }
            }
        }
        // Narrow width uses face codes + legend names.
        let narrow = render_text(60, true);
        assert!(narrow.contains("AND"), "{narrow}");
        assert!(narrow.contains("codes TUI WEB HUD AND VSC GST"), "{narrow}");
    }

    #[test]
    fn json_schema_and_android_unverified() {
        let value = matrix_json();
        assert_eq!(value["schema"], "herdr-rtui/uniview-matrix");
        assert_eq!(value["version"], 1);
        assert_eq!(value["faces"].as_array().unwrap().len(), 6);
        assert_eq!(value["components"].as_array().unwrap().len(), 16);
        let android = value["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == "android")
            .unwrap();
        assert_eq!(android["verified"], false);
        for component in value["components"].as_array().unwrap() {
            let support = component["support"].as_object().unwrap();
            assert_eq!(support.len(), 6, "{component}");
            assert_eq!(support["android"]["verified"], false);
            assert!(matches!(
                support["tui"]["level"].as_str(),
                Some("native" | "reduced" | "named-unavailable")
            ));
        }
        // Parses back as JSON (python check is in the
        // real-run evidence; this is the unit half).
        let text = serde_json::to_string(&value).unwrap();
        let _: Value = serde_json::from_str(&text).unwrap();
    }

    #[test]
    fn live_outcomes_are_named_honestly() {
        let no_daemon = LiveOutcome::NoDaemon {
            error: "daemon: connect /tmp/x.sock: No such file".into(),
        };
        let text = no_daemon.render_text(80, false);
        assert!(text.contains("no daemon reachable"), "{text}");
        assert!(text.contains("Static locked v1 table below"), "{text}");
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "{line:?}");
        }
        assert_eq!(no_daemon.to_json()["drift"], "not-assessed");

        let daemon = LiveOutcome::Daemon {
            version: "0.0.0-test".into(),
            session: "default".into(),
            desktop_reported: false,
        };
        let text = daemon.render_text(60, true);
        assert!(text.is_ascii(), "{text}");
        assert!(text.contains("no face capability declarations"), "{text}");
        assert!(text.contains("missing declarations: tui, web, hud"), "{text}");
        assert!(text.contains("not assessed (not none)"), "{text}");
        assert!(!text.contains("drift: none"), "{text}");
        for line in text.lines() {
            assert!(line.chars().count() <= 60, "{line:?}");
        }
        let value = daemon.to_json();
        assert_eq!(value["declarations"], "none");
        assert_eq!(value["missing_faces"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn docs_surfaces_carry_generated_table() {
        // Anti-drift: README EN/zh-TW, user guide and
        // --skill (SKILL.md) embed render_markdown()
        // verbatim. Hand-editing a doc table, or
        // changing the data without regenerating the
        // docs, fails here.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let table = render_markdown();
        let table = table.trim_end();
        for rel in [
            "README.md",
            "README.zh-TW.md",
            "docs/user-guide.md",
            "skills/herdr-rtui/SKILL.md",
        ] {
            let text = std::fs::read_to_string(root.join(rel))
                .unwrap_or_else(|e| panic!("read {rel}: {e}"))
                // Windows checkout may be CRLF; table is LF.
                .replace("\r\n", "\n");
            assert!(
                text.contains(table),
                "{rel} missing generated UniView matrix table; \
                 regenerate from crates/herdr-rtui/src/uniview.rs render_markdown()"
            );
            for component in COMPONENTS {
                assert!(text.contains(component.id), "{rel} missing {}", component.id);
            }
            for face in FACES {
                assert!(text.contains(face.label), "{rel} missing {}", face.label);
            }
        }
    }

    #[test]
    fn html_page_comes_from_same_data() {
        let html = render_html();
        for component in COMPONENTS {
            assert!(html.contains(component.id), "missing {}", component.id);
            assert!(html.contains(component.label), "missing {}", component.label);
        }
        for face in FACES {
            assert!(html.contains(face.label), "missing {}", face.label);
        }
        assert!(html.contains("Android: v1 target, unverified"));
        assert!(html.contains("not\nreal-device") || html.contains("not real-device"));
        assert!(html.contains("herdr-rtui uniview --live"));
    }
}
