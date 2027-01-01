//! Static universal verdict engine (refs #772): scan a
//! mod's source without running it and say, per surface
//! (rtui / webview / universal), whether the mod is
//! Compatible or Partial — with the reasons named. The
//! scan mirrors scripts/mod-compat.py `static_scan` +
//! `compute_verdict` (top-level .js, herdr.* references,
//! `import {..} from "herdr"`, builder kinds, JSON-tree
//! "type" kinds, relative sibling imports), classified
//! against the generated registry in verdict_tables.rs.
//! Comments are not stripped: a name in a comment
//! over-reports, never under-reports. No mod code
//! executes anywhere in verdict computation, so the
//! verdict is labelled static and capped at Compatible —
//! never Full (Full needs the exercised trace). A broken
//! manifest or missing entry is no verdict plus the
//! error named, never a fake verdict.
//!
//! Principle: Honesty (primary), Mods fit the layout (secondary).
//! Class: just-us.
//! Boundary: static source scan + verdict rules only; surfaces render it, panel.html declaration parsing stays in headless.rs.
//! Stock upstream: no equivalent in in-repo upstream docs (GUI UNVERIFIED).

use crate::verdict_tables::{API_CLASSES, BUILDER_KINDS, NODE_SURFACES};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Static verdict level. Deliberately no Full: a source
/// scan cannot prove a mod runs, so Compatible is the
/// ceiling (refs #772). Unsupported is likewise dynamic
/// (panel error in the trace), never claimed statically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    Compatible,
    Partial,
}

impl Level {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Level::Compatible => "Compatible",
            Level::Partial => "Partial",
        }
    }
}

/// One mod's static verdict: per-surface level (None =
/// no verdict, broken manifest / missing entry, with
/// the error in `reasons`) plus the reasons that cap
/// each surface at its level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StaticVerdict {
    pub rtui: Option<Level>,
    pub webview: Option<Level>,
    pub universal: Option<Level>,
    pub reasons: Vec<String>,
}

impl StaticVerdict {
    pub(crate) fn none(reason: String) -> Self {
        StaticVerdict {
            rtui: None,
            webview: None,
            universal: None,
            reasons: vec![reason],
        }
    }

    /// Compact picker label: `uni:Compatible`,
    /// `uni:Partial`, or `uni:—` when there is no verdict.
    pub(crate) fn compact(&self) -> String {
        match self.universal {
            Some(level) => format!("uni:{}", level.label()),
            None => "uni:—".into(),
        }
    }

    /// Wire shape (headless mods[].verdict, refs #772):
    /// `{rtui, webview, universal, scope:"static",
    /// reasons:[...]}`; a surface is null when there is
    /// no verdict and `reasons` names why.
    pub(crate) fn to_value(&self) -> serde_json::Value {
        let level = |l: Option<Level>| match l {
            Some(level) => serde_json::Value::String(level.label().into()),
            None => serde_json::Value::Null,
        };
        serde_json::json!({
            "rtui": level(self.rtui),
            "webview": level(self.webview),
            "universal": level(self.universal),
            "scope": "static",
            "reasons": self.reasons,
        })
    }

    /// CLI report lines (--list-mods / install review /
    /// --check): one verdict line plus one line per
    /// capping reason, each prefixed for grep.
    pub(crate) fn report_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        match (self.rtui, self.webview, self.universal) {
            (Some(rtui), Some(webview), Some(universal)) => {
                out.push(format!(
                    "verdict (static, capped Compatible): rtui={} webview={} universal={}",
                    rtui.label(),
                    webview.label(),
                    universal.label()
                ));
            }
            _ => out.push("verdict (static): none".into()),
        }
        for reason in &self.reasons {
            out.push(format!("  verdict reason: {reason}"));
        }
        out
    }
}

/// Per-file source cap for the scan: discovery reads
/// untrusted project mods before trust, so reads are
/// bounded and FIFO-safe (config::open_regular_file).
/// Over-cap source is no verdict + error named, never a
/// truncated scan that could under-report.
const SOURCE_MAX_BYTES: u64 = 1024 * 1024;
const MANIFEST_MAX_BYTES: u64 = 64 * 1024;
/// Sibling-import walk bound (dirs visited).
const SCAN_MAX_DIRS: usize = 64;

#[derive(Default)]
struct Scan {
    apis: BTreeSet<String>,
    kinds: BTreeSet<String>,
    /// Relative imports that escape the mod tree: not
    /// scanned, and they cap every surface Partial so
    /// the verdict never under-reports what it skipped.
    escapes: BTreeSet<String>,
}

/// Static verdict for a mod directory (entry =
/// main.js/mod.js beside mod.json). Reads source as
/// data only; nothing executes.
pub(crate) fn static_verdict_for_dir(dir: &Path) -> StaticVerdict {
    if dir.as_os_str().is_empty() {
        return StaticVerdict::none(
            "no verdict: mod directory unknown".into(),
        );
    }
    let Some(entry) = crate::config::mod_entry(dir) else {
        return StaticVerdict::none(
            "no verdict: no mod.js/main.js entry file".into(),
        );
    };
    if let Some(error) = manifest_error(dir) {
        return StaticVerdict::none(format!("no verdict: {error}"));
    }
    let decl = match crate::headless::panel_html_decl(dir) {
        Ok(decl) => decl,
        Err(refusal) => {
            return StaticVerdict::none(format!("no verdict: {refusal}"));
        }
    };
    let tree_root = tree_root_of(dir);
    let mut scan = Scan::default();
    let mut seen = BTreeSet::new();
    if let Err(error) = scan_dir(dir, &tree_root, &mut seen, &mut scan) {
        return StaticVerdict::none(format!("no verdict: {error}"));
    }
    if entry_is_empty(&entry) {
        return StaticVerdict::none("no verdict: entry file is empty".into());
    }
    compute(&scan, decl.as_ref().map(|d| d.has_fallback))
}

/// Static verdict for one entry file: a mod.js/main.js
/// scans its whole mod directory; any other .js scans
/// just itself plus its relative imports inside the
/// parent tree (the --install-mod single-file shape).
pub(crate) fn static_verdict_for_entry(entry: &Path) -> StaticVerdict {
    let name = entry
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if crate::config::MOD_ENTRIES.contains(&name.as_str()) {
        if let Some(dir) = entry.parent() {
            return static_verdict_for_dir(dir);
        }
    }
    let Some(dir) = entry.parent() else {
        return StaticVerdict::none("no verdict: entry has no parent directory".into());
    };
    if !entry.is_file() {
        return StaticVerdict::none(format!(
            "no verdict: {} is not a regular file",
            entry.display()
        ));
    }
    let tree_root = tree_root_of(dir);
    let mut scan = Scan::default();
    let mut seen = BTreeSet::new();
    if let Err(error) = scan_file(entry, dir, &tree_root, &mut seen, &mut scan) {
        return StaticVerdict::none(format!("no verdict: {error}"));
    }
    if entry_is_empty(entry) {
        return StaticVerdict::none("no verdict: entry file is empty".into());
    }
    compute(&scan, None)
}

/// Static verdict for embedded source text (the
/// --check embedded-default shape): same scan, no
/// filesystem, no panel.html declaration.
pub(crate) fn static_verdict_for_source(source: &str) -> StaticVerdict {
    let mut scan = Scan::default();
    scan_source(source, &mut scan);
    compute(&scan, None)
}

/// The tree a relative import may stay inside: the mod
/// directory's parent (the mods root), so a sibling
/// mod import (layout presets re-export another mod)
/// scans, and anything escaping that root refuses.
/// Canonicalized so symlink escapes cannot slip past.
fn tree_root_of(dir: &Path) -> PathBuf {
    let parent = dir.parent().unwrap_or(dir);
    std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf())
}

fn entry_is_empty(entry: &Path) -> bool {
    read_capped(entry, SOURCE_MAX_BYTES)
        .map(|text| text.trim().is_empty())
        .unwrap_or(false)
}

/// Broken mod.json = no verdict (refs #772): present
/// but non-regular, oversize, unreadable, or invalid
/// JSON. Absent manifest is fine (all defaults).
fn manifest_error(dir: &Path) -> Option<String> {
    let manifest = dir.join("mod.json");
    if std::fs::symlink_metadata(&manifest).is_err() {
        return None;
    }
    match read_capped(&manifest, MANIFEST_MAX_BYTES) {
        Ok(text) => serde_json::from_str::<serde_json::Value>(&text)
            .err()
            .map(|e| format!("mod.json: {e}")),
        Err(error) => Some(error),
    }
}

/// FIFO-safe capped read (config::open_regular_file):
/// non-regular, missing, oversize, or non-UTF8 source
/// is a named error, never a hang or a silent skip.
fn read_capped(path: &Path, cap: u64) -> Result<String, String> {
    use std::io::Read as _;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    match crate::config::open_regular_file(path) {
        Ok(Some(file)) => {
            let mut buf = Vec::new();
            file.take(cap + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("{name}: {e}"))?;
            if buf.len() as u64 > cap {
                return Err(format!(
                    "{name} over {} KiB; refused",
                    cap / 1024
                ));
            }
            String::from_utf8(buf)
                .map_err(|_| format!("{name} is not UTF-8; refused"))
        }
        Ok(None) => Err(format!("{name} is not a regular file; refused")),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

/// Scan one directory's top-level .js files (mirrors
/// static_scan), following relative imports into
/// sibling directories inside the tree root.
fn scan_dir(
    dir: &Path,
    tree_root: &Path,
    seen: &mut BTreeSet<PathBuf>,
    scan: &mut Scan,
) -> Result<(), String> {
    let canon = std::fs::canonicalize(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    if !seen.insert(canon) {
        return Ok(());
    }
    if seen.len() > SCAN_MAX_DIRS {
        return Err(format!(
            "relative imports walk over {SCAN_MAX_DIRS} directories; refused"
        ));
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "js"))
        .collect();
    files.sort();
    for file in files {
        scan_file(&file, dir, tree_root, seen, scan)?;
    }
    Ok(())
}

fn scan_file(
    file: &Path,
    base_dir: &Path,
    tree_root: &Path,
    seen: &mut BTreeSet<PathBuf>,
    scan: &mut Scan,
) -> Result<(), String> {
    // A symlinked source escaping the tree refuses the
    // whole verdict: scanning it would read outside the
    // mod tree, skipping it could under-report.
    if let Ok(canon) = std::fs::canonicalize(file) {
        if !canon.starts_with(tree_root) {
            return Err(format!(
                "{} resolves outside the mod tree; refused",
                file.display()
            ));
        }
    }
    let text = read_capped(file, SOURCE_MAX_BYTES)?;
    let imports = scan_source(&text, scan);
    for rel in imports {
        let target = normalize_join(base_dir, &rel);
        let target_dir = if target.is_dir() {
            target
        } else {
            target.parent().map(Path::to_path_buf).unwrap_or_default()
        };
        match std::fs::canonicalize(&target_dir) {
            Ok(canon) if canon.starts_with(tree_root) => {
                scan_dir(&target_dir, tree_root, seen, scan)?;
            }
            // Missing or escaping import target: named,
            // capped Partial in compute(), never scanned.
            _ => {
                scan.escapes.insert(rel);
            }
        }
    }
    Ok(())
}

/// Lexically join + normalize `.`/`..` (no filesystem
/// access); canonicalize + prefix check decides escape.
fn normalize_join(base: &Path, rel: &str) -> PathBuf {
    use std::path::Component;
    let mut out = base.to_path_buf();
    for part in Path::new(rel).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(c) => out.push(c),
            _ => {}
        }
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Scan one source text for herdr.* references, herdr
/// imports, builder kinds, and JSON-tree kinds.
/// Returns relative import specifiers to follow.
/// Comments/strings are not stripped (over-report,
/// never under-report — same rule as static_scan).
fn scan_source(source: &str, scan: &mut Scan) -> Vec<String> {
    let bytes = source.as_bytes();
    // herdr.<name> with no word/dot before it
    // (`tools.herdr.*` strings and herdr.d.ts excluded,
    // mirroring static_scan).
    let mut at = 0;
    while let Some(pos) = source[at..].find("herdr.") {
        let start = at + pos;
        let prev_ok = start == 0 || {
            let prev = source[..start].chars().next_back().unwrap_or(' ');
            !is_word(prev) && prev != '.'
        };
        let name_start = start + "herdr.".len();
        let name_end = source[name_start..]
            .find(|c: char| !is_word(c))
            .map(|i| name_start + i)
            .unwrap_or(source.len());
        if prev_ok && name_end > name_start {
            let name = &source[name_start..name_end];
            if name != "d" {
                scan.apis.insert(name.to_string());
            }
        }
        at = name_start;
    }
    // import { a, b as c } from "herdr"
    let mut at = 0;
    while let Some(pos) = find_word(source, "import", at) {
        let i = skip_ws(bytes, pos + "import".len());
        if i < bytes.len() && bytes[i] == b'{' {
            if let Some(close) = source[i..].find('}') {
                let inner = &source[i + 1..i + close];
                let after = skip_ws(bytes, i + close + 1);
                if source[after..].starts_with("from") {
                    let q = skip_ws(bytes, after + "from".len());
                    if let Some(spec) = quoted(source, q) {
                        if spec == "herdr" {
                            for part in inner.split(',') {
                                let name = part
                                    .trim()
                                    .split(" as ")
                                    .next()
                                    .unwrap_or("")
                                    .trim();
                                if !name.is_empty()
                                    && name.chars().all(is_word)
                                {
                                    scan.apis.insert(name.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
        at = pos + "import".len();
    }
    // Builder calls: name( with a word boundary before.
    for (name, kind) in BUILDER_KINDS {
        let mut at = 0;
        while let Some(pos) = find_word(source, name, at) {
            let after = skip_ws(bytes, pos + name.len());
            if after < bytes.len() && bytes[after] == b'(' {
                scan.kinds.insert(kind.to_string());
                break;
            }
            at = pos + name.len();
        }
    }
    // JSON-tree kinds: {"type": "v_flex"}.
    let mut at = 0;
    while let Some(pos) = source[at..].find("\"type\"") {
        let start = at + pos + "\"type\"".len();
        let mut i = skip_ws(bytes, start);
        if i < bytes.len() && bytes[i] == b':' {
            i = skip_ws(bytes, i + 1);
            if let Some(kind) = quoted(source, i) {
                if BUILDER_KINDS.iter().any(|(_, k)| *k == kind) {
                    scan.kinds.insert(kind.to_string());
                }
            }
        }
        at = start;
    }
    // Relative imports: from "./x" / from "../x", plus
    // side-effect import "./x" and import("./x") —
    // stricter than static_scan so a side-effect import
    // cannot hide APIs from the verdict.
    let mut imports = Vec::new();
    for keyword in ["from", "import"] {
        let mut at = 0;
        while let Some(pos) = find_word(source, keyword, at) {
            let mut i = skip_ws(bytes, pos + keyword.len());
            if keyword == "import" && i < bytes.len() && bytes[i] == b'(' {
                i = skip_ws(bytes, i + 1);
            }
            if let Some(spec) = quoted(source, i) {
                if spec.starts_with('.') {
                    imports.push(spec.to_string());
                }
            }
            at = pos + keyword.len();
        }
    }
    imports.sort();
    imports.dedup();
    imports
}

/// Next word-boundary occurrence of `word` at/after
/// `from` (no word char on either side).
fn find_word(source: &str, word: &str, from: usize) -> Option<usize> {
    let mut at = from;
    while let Some(pos) = source[at..].find(word) {
        let start = at + pos;
        let end = start + word.len();
        let prev_ok = start == 0
            || !is_word(source[..start].chars().next_back().unwrap_or(' '));
        let next_ok = end >= source.len()
            || !is_word(source[end..].chars().next().unwrap_or(' '));
        if prev_ok && next_ok {
            return Some(start);
        }
        at = start + 1;
    }
    None
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// Quoted string starting at `i` ('"' or '\''), if any.
fn quoted(source: &str, i: usize) -> Option<&str> {
    let bytes = source.as_bytes();
    if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
        return None;
    }
    let quote = bytes[i] as char;
    let rest = &source[i + 1..];
    rest.find(quote).map(|end| &rest[..end])
}

fn api_class(name: &str) -> &'static str {
    API_CLASSES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, class)| *class)
        .unwrap_or("unknown")
}

/// Verdict rules (mirror compute_verdict, static half):
/// approximated/untested API caps Compatible;
/// unknown/unsupported API caps Partial; rtui-only API
/// caps Partial off-rtui; node approximated caps
/// Compatible, unsupported/untested caps Partial;
/// panel.html without declarative fallback caps
/// webview/universal Partial (webview-only). Dynamic
/// caps (panel error, no rows, unsupported wire nodes)
/// are trace-only and never claimed here.
fn compute(scan: &Scan, panel_has_fallback: Option<bool>) -> StaticVerdict {
    const SURFACES: [&str; 3] = ["rtui", "webview", "universal"];
    let mut caps: Vec<(usize, Level, String)> = Vec::new();
    let mut cap = |surface: usize, level: Level, reason: String| {
        caps.push((surface, level, reason));
    };
    for api in &scan.apis {
        match api_class(api) {
            "same" => {}
            class @ ("approximated" | "untested") => {
                for (i, surface) in SURFACES.iter().enumerate() {
                    cap(
                        i,
                        Level::Compatible,
                        format!(
                            "{surface}: herdr.{api} is {class} in the registry"
                        ),
                    );
                }
            }
            class @ ("unsupported" | "unknown") => {
                for (i, surface) in SURFACES.iter().enumerate() {
                    cap(
                        i,
                        Level::Partial,
                        format!(
                            "{surface}: herdr.{api} is {class} in the registry"
                        ),
                    );
                }
            }
            "rtui-only" => {
                for (i, surface) in SURFACES.iter().enumerate().skip(1) {
                    cap(
                        i,
                        Level::Partial,
                        format!(
                            "{surface}: herdr.{api} is rtui-only (no upstream equivalent)"
                        ),
                    );
                }
            }
            _ => {}
        }
    }
    for kind in &scan.kinds {
        match NODE_SURFACES.iter().find(|(k, _, _, _)| k == kind) {
            None => {
                for (i, surface) in SURFACES.iter().enumerate() {
                    cap(
                        i,
                        Level::Partial,
                        format!(
                            "{surface}: node kind {kind} is not in the vocabulary"
                        ),
                    );
                }
            }
            Some((_, rtui, webview, universal)) => {
                for (i, (surface, class)) in SURFACES
                    .iter()
                    .zip([rtui, webview, universal])
                    .enumerate()
                {
                    match *class {
                        "full" => {}
                        "approximated" => cap(
                            i,
                            Level::Compatible,
                            format!(
                                "{surface}: node {kind} is approximated on {surface}"
                            ),
                        ),
                        class => cap(
                            i,
                            Level::Partial,
                            format!(
                                "{surface}: node {kind} is {class} on {surface}"
                            ),
                        ),
                    }
                }
            }
        }
    }
    if panel_has_fallback == Some(false) {
        for (i, surface) in SURFACES.iter().enumerate().skip(1) {
            cap(
                i,
                Level::Partial,
                format!(
                    "{surface}: panel.html declared without declarative fallback (webview-only)"
                ),
            );
        }
    }
    for rel in &scan.escapes {
        for (i, surface) in SURFACES.iter().enumerate() {
            cap(
                i,
                Level::Partial,
                format!(
                    "{surface}: relative import {rel} escapes the mod tree; not scanned"
                ),
            );
        }
    }
    let levels: [Level; 3] = std::array::from_fn(|i| {
        caps.iter()
            .filter(|(surface, _, _)| *surface == i)
            .map(|(_, level, _)| *level)
            .max()
            .unwrap_or(Level::Compatible)
    });
    // Reasons that actually cap each surface at its
    // final level (Compatible caps are noise once a
    // surface is Partial), grouped by surface.
    let mut reasons: Vec<String> = Vec::new();
    for i in 0..3 {
        for (surface, level, reason) in &caps {
            if *surface == i && *level == levels[i] && !reasons.contains(reason)
            {
                reasons.push(reason.clone());
            }
        }
    }
    reasons.push(
        "static scan only; capped at Compatible, never Full; no mod code ran"
            .into(),
    );
    StaticVerdict {
        rtui: Some(levels[0]),
        webview: Some(levels[1]),
        universal: Some(levels[2]),
        reasons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-verdict-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mod_dir = dir.join("mods").join(name);
        std::fs::create_dir_all(&mod_dir).unwrap();
        for (file, text) in files {
            let path = mod_dir.join(file);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, text).unwrap();
        }
        mod_dir
    }

    #[test]
    fn declarative_only_mod_is_compatible_never_full_772() {
        let dir = fixture(
            "decl",
            &[(
                "mod.js",
                "import { theme } from \"herdr\";\n\
                 export default v_flex([text(\"hi\"), button(\"Go\", \"go\")]);\n",
            )],
        );
        let verdict = static_verdict_for_dir(&dir);
        assert_eq!(verdict.rtui, Some(Level::Compatible));
        assert_eq!(verdict.webview, Some(Level::Compatible));
        assert_eq!(verdict.universal, Some(Level::Compatible));
        assert_eq!(verdict.compact(), "uni:Compatible");
        assert!(verdict
            .reasons
            .iter()
            .any(|r| r.contains("capped at Compatible, never Full")));
    }

    #[test]
    fn rtui_only_api_caps_universal_partial_with_reason_772() {
        let dir = fixture(
            "rtuionly",
            &[(
                "mod.js",
                "import { username } from \"herdr\";\n\
                 export default text(username());\n",
            )],
        );
        let verdict = static_verdict_for_dir(&dir);
        assert_eq!(verdict.rtui, Some(Level::Compatible));
        assert_eq!(verdict.webview, Some(Level::Partial));
        assert_eq!(verdict.universal, Some(Level::Partial));
        assert!(verdict.reasons.iter().any(|r| {
            r == "universal: herdr.username is rtui-only (no upstream equivalent)"
        }));
    }

    #[test]
    fn unknown_api_caps_partial_named_772() {
        let dir = fixture(
            "unknown",
            &[(
                "mod.js",
                "export default text(String(herdr.noSuchApi()));\n",
            )],
        );
        let verdict = static_verdict_for_dir(&dir);
        assert_eq!(verdict.rtui, Some(Level::Partial));
        assert_eq!(verdict.universal, Some(Level::Partial));
        assert!(verdict
            .reasons
            .iter()
            .any(|r| r.contains("herdr.noSuchApi is unknown")));
    }

    #[test]
    fn panel_html_without_fallback_partial_webview_only_772() {
        let dir = fixture(
            "panelonly",
            &[
                ("mod.js", "export default text(\"hi\");\n"),
                (
                    "herdr.universal.json",
                    "{\"version\":1,\"renderers\":[\"panel-html\"],\
                     \"panel\":{\"html\":\"panel.html\",\"label\":\"webview-only\"}}",
                ),
                ("panel.html", "<p>hi</p>"),
            ],
        );
        let verdict = static_verdict_for_dir(&dir);
        assert_eq!(verdict.rtui, Some(Level::Compatible));
        assert_eq!(verdict.webview, Some(Level::Partial));
        assert_eq!(verdict.universal, Some(Level::Partial));
        assert!(verdict
            .reasons
            .iter()
            .any(|r| r.contains("panel.html declared without declarative fallback")));
    }

    #[test]
    fn panel_html_with_fallback_does_not_cap_772() {
        let dir = fixture(
            "panelfallback",
            &[
                ("mod.js", "export default text(\"hi\");\n"),
                (
                    "herdr.universal.json",
                    "{\"version\":1,\"renderers\":[\"declarative\",\"panel-html\"],\
                     \"panel\":{\"html\":\"panel.html\",\"fallback\":\"declarative\"}}",
                ),
                ("panel.html", "<p>hi</p>"),
            ],
        );
        let verdict = static_verdict_for_dir(&dir);
        assert_eq!(verdict.universal, Some(Level::Compatible));
    }

    #[test]
    fn broken_manifest_and_missing_entry_no_verdict_772() {
        let broken = fixture(
            "broken",
            &[
                ("mod.js", "export default text(\"hi\");\n"),
                ("mod.json", "{not json"),
            ],
        );
        let verdict = static_verdict_for_dir(&broken);
        assert_eq!(verdict.universal, None);
        assert_eq!(verdict.compact(), "uni:—");
        assert!(verdict.reasons[0].starts_with("no verdict: mod.json:"));
        let empty = fixture("noentry", &[("mod.json", "{}")]);
        let verdict = static_verdict_for_dir(&empty);
        assert_eq!(verdict.universal, None);
        assert!(verdict.reasons[0].contains("no mod.js/main.js entry"));
    }

    #[test]
    fn sibling_import_scans_and_escape_caps_partial_772() {
        let dir = fixture(
            "sibling",
            &[(
                "mod.js",
                "import { helper } from \"../sibling-helper/mod.js\";\n\
                 export default text(helper());\n",
            )],
        );
        let helper = dir.parent().unwrap().join("sibling-helper");
        std::fs::create_dir_all(&helper).unwrap();
        std::fs::write(
            helper.join("mod.js"),
            "import { username } from \"herdr\";\n\
             export function helper() { return username(); }\n",
        )
        .unwrap();
        let verdict = static_verdict_for_dir(&dir);
        assert_eq!(verdict.universal, Some(Level::Partial));
        assert!(verdict
            .reasons
            .iter()
            .any(|r| r.contains("herdr.username is rtui-only")));

        let escaping = fixture(
            "escaping",
            &[(
                "mod.js",
                "import { x } from \"../../outside/mod.js\";\n\
                 export default text(String(x));\n",
            )],
        );
        let verdict = static_verdict_for_dir(&escaping);
        assert_eq!(verdict.rtui, Some(Level::Partial));
        assert!(verdict
            .reasons
            .iter()
            .any(|r| r.contains("escapes the mod tree; not scanned")));
    }

    /// Corpus gate (refs #772): the static verdict for
    /// every shipped mod vs compat/trace-baseline.json.
    /// Differences are allowed only by the named dynamic
    /// reasons — trace Full vs static Compatible cap,
    /// panel error, no wire rows, unsupported wire nodes
    /// — applied here exactly as compute_verdict does.
    /// Scan parity (apis + node kinds) is asserted too,
    /// so the Rust scan cannot drift from static_scan.
    #[test]
    fn corpus_static_verdict_matches_trace_baseline_772() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let baseline: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                root.join("compat/trace-baseline.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let mods = baseline["mods"].as_object().unwrap();
        assert_eq!(mods.len(), 39, "shipped corpus size");
        for (name, trace) in mods {
            let dir = root.join("mods").join(name);
            // Scan parity with the recorded static_scan.
            let mut scan = Scan::default();
            let mut seen = BTreeSet::new();
            scan_dir(&dir, &root.join("mods"), &mut seen, &mut scan)
                .unwrap_or_else(|e| panic!("{name}: scan failed: {e}"));
            let want_apis: Vec<String> = trace["apis"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            assert_eq!(
                scan.apis.iter().cloned().collect::<Vec<_>>(),
                want_apis,
                "{name}: api scan drift vs static_scan"
            );
            let want_kinds: Vec<String> = trace["node_kinds_static"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            assert_eq!(
                scan.kinds.iter().cloned().collect::<Vec<_>>(),
                want_kinds,
                "{name}: node-kind scan drift vs static_scan"
            );
            let verdict = static_verdict_for_dir(&dir);
            let rank = |label: &str| match label {
                "Full" => 0,
                "Compatible" => 1,
                "Partial" => 2,
                _ => 3,
            };
            for (surface, level) in [
                ("rtui", verdict.rtui),
                ("webview", verdict.webview),
                ("universal", verdict.universal),
            ] {
                let level = level
                    .unwrap_or_else(|| panic!("{name}: no static verdict"));
                // Apply the named dynamic caps to the
                // static level, as compute_verdict does.
                let mut expected = rank(level.label());
                if !trace["error"].is_null() {
                    expected = expected.max(if surface == "rtui" {
                        rank("Partial")
                    } else {
                        rank("Unsupported")
                    });
                }
                if trace["wire_rows"].as_array().unwrap().is_empty() {
                    expected = expected.max(rank("Partial"));
                }
                if surface != "rtui"
                    && !trace["unsupported_nodes"]
                        .as_array()
                        .unwrap()
                        .is_empty()
                {
                    expected = expected.max(rank("Partial"));
                }
                let trace_rank = rank(trace["verdict"][surface].as_str().unwrap());
                if trace_rank == rank("Full") {
                    // Static cap: Full is trace-only.
                    assert_eq!(
                        level,
                        Level::Compatible,
                        "{name}/{surface}: trace Full must be static Compatible"
                    );
                    assert_eq!(
                        expected,
                        rank("Compatible"),
                        "{name}/{surface}: dynamic cap on a Full trace"
                    );
                } else {
                    assert_eq!(
                        expected, trace_rank,
                        "{name}/{surface}: static {level:?} + dynamic caps != trace {}",
                        trace["verdict"][surface]
                    );
                }
            }
        }
    }
}
