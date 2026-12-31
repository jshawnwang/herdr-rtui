//! Per-space config (refs #787 slice 1):
//! `<space>/.herdr/config.json`, nearest ancestor wins,
//! walk stops at `$HOME` (same rule as `.herdr-mods/`
//! discovery, refs #582). Global `settings.json` is the
//! default layer; this file overrides it for one space.
//! v1 safe keys only — `color`, `web.pages`,
//! `web.pages_dir`, `stack_default`, `pinned_mods`
//! (installed mods only) — with no trust prompt because
//! nothing here can run code: env, commands, paths
//! outside the space and unknown keys are ignored with a
//! named warning, never silently applied. Opening a
//! space never creates `.herdr/`; the web editor creates
//! it only on first save. Files stay the source of
//! truth; the web Config page is the default editor and
//! `/config` TUI remains the global fallback.
//!
//! Principle: Honesty (primary), UI (secondary).
//! Class: just-us.
//! Boundary: safe keys only, no env/command/code ever runs from this file in v1; powerful keys + trust are a later issue.
//! Stock upstream: no equivalent in in-repo upstream docs (herdr-app GUI UNVERIFIED); rtui-only (ours, #787).

use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// Safe keys the web editor / API may write, in editor
/// row order.
pub(crate) const SAFE_KEYS: [&str; 5] = [
    "color",
    "web.pages",
    "web.pages_dir",
    "stack_default",
    "pinned_mods",
];

/// Read cap: a hand-edited config is small; anything
/// bigger is refused by name instead of parsed.
const MAX_CONFIG_BYTES: u64 = 256 * 1024;

/// Parsed safe keys from one `.herdr/config.json`.
/// `None` per key = not set here (global/default wins).
/// `warnings` names every ignored key/value.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SpaceConfig {
    /// Discovered file, when one exists.
    pub(crate) path: Option<PathBuf>,
    pub(crate) color: Option<String>,
    pub(crate) web_pages: Option<bool>,
    pub(crate) web_pages_dir: Option<String>,
    pub(crate) stack_default: Option<bool>,
    pub(crate) pinned_mods: Option<Vec<String>>,
    pub(crate) warnings: Vec<String>,
}

fn normalize_abs(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::RootDir => {
                out.push(std::path::MAIN_SEPARATOR_STR)
            }
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(c) => out.push(c),
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(std::path::MAIN_SEPARATOR_STR);
    }
    out
}

/// Canonicalize as far as the path exists, normalize the
/// rest (space dirs exist; test dirs may not).
fn canonical_lenient(path: &Path) -> PathBuf {
    let normalized = normalize_abs(path);
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur: &Path = &normalized;
    loop {
        if let Ok(canon) = std::fs::canonicalize(cur) {
            let mut out = normalize_abs(&canon);
            for part in tail.iter().rev() {
                out.push(part);
            }
            return normalize_abs(&out);
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                cur = parent;
            }
            _ => return normalized,
        }
    }
}

/// Nearest `.herdr/config.json` walking up from `dir`,
/// stopping at `$HOME`: `~/.herdr/config.json` applies
/// only when the space dir is `$HOME` itself, never to
/// every directory under it (mirrors `.herdr-mods/`).
/// Returns (ancestor dir, config path). Stats only —
/// never creates anything.
pub(crate) fn find_config_path(
    dir: &Path,
    home: &Path,
) -> Option<(PathBuf, PathBuf)> {
    if !dir.is_absolute() {
        return None;
    }
    let dir_canon = canonical_lenient(dir);
    let home_canon = canonical_lenient(home);
    let mut cur: &Path = &dir_canon;
    loop {
        if cur == home_canon && dir_canon != home_canon {
            return None;
        }
        let candidate = cur.join(".herdr").join("config.json");
        if std::fs::symlink_metadata(&candidate).is_ok() {
            return Some((cur.to_path_buf(), candidate));
        }
        if cur == home_canon {
            return None;
        }
        cur = cur.parent()?;
    }
}

fn warn(path: &Path, msg: String) -> String {
    format!("space config {}: {msg}", path.display())
}

/// Validate a `web.pages_dir` value: a relative folder
/// inside the space. Absolute paths, `..`, backslashes,
/// control characters and `.herdr` itself (or under it,
/// which would serve the config) are refused by name.
/// Returns the normalized `/`-joined relative path.
pub(crate) fn validate_pages_dir(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(
            "web.pages_dir must be a non-empty relative folder inside the space"
                .into(),
        );
    }
    if value.chars().any(char::is_control) || value.contains('\\') {
        return Err(format!(
            "web.pages_dir {value:?} refused (no backslash/control characters)"
        ));
    }
    let path = Path::new(value);
    if path.is_absolute() {
        return Err(format!(
            "web.pages_dir {value:?} refused (absolute path escapes the space)"
        ));
    }
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(c) => {
                parts.push(c.to_string_lossy().into_owned())
            }
            Component::CurDir => {}
            _ => {
                return Err(format!(
                    "web.pages_dir {value:?} refused (path escapes the space)"
                ))
            }
        }
    }
    if parts.is_empty() {
        return Err(
            "web.pages_dir must name a folder inside the space, not the space itself"
                .into(),
        );
    }
    if parts[0] == ".herdr" {
        return Err(format!(
            "web.pages_dir {value:?} refused (.herdr holds config, never served)"
        ));
    }
    Ok(parts.join("/"))
}

/// Validate one editor/API write value for a safe key;
/// returns the normalized value to store. Same rules as
/// the read path, so a value the editor saves is a value
/// the reader applies.
pub(crate) fn validate_value(
    key: &str,
    value: &Value,
    installed_mods: &[String],
) -> Result<Value, String> {
    match key {
        "color" => {
            let color = value.as_str().unwrap_or_default();
            if crate::config::valid_hex_color(color) {
                Ok(Value::String(color.to_string()))
            } else {
                Err(format!(
                    "color {color:?} refused (want #rrggbb)"
                ))
            }
        }
        "web.pages" | "stack_default" => match value.as_bool() {
            Some(b) => Ok(Value::Bool(b)),
            None => Err(format!("{key} must be true or false")),
        },
        "web.pages_dir" => {
            let raw = value.as_str().ok_or_else(|| {
                "web.pages_dir must be a string".to_string()
            })?;
            Ok(Value::String(validate_pages_dir(raw)?))
        }
        "pinned_mods" => {
            let items = value.as_array().ok_or_else(|| {
                "pinned_mods must be an array of installed mod names"
                    .to_string()
            })?;
            let mut out: Vec<Value> = Vec::new();
            for item in items {
                let name = item.as_str().ok_or_else(|| {
                    "pinned_mods entries must be mod name strings"
                        .to_string()
                })?;
                if !installed_mods.iter().any(|m| m == name) {
                    return Err(format!(
                        "pinned_mods {name:?} refused (not an installed mod)"
                    ));
                }
                if !out.iter().any(|v| v.as_str() == Some(name)) {
                    out.push(Value::String(name.to_string()));
                }
            }
            Ok(Value::Array(out))
        }
        other => Err(format!(
            "space config key {other:?} is not a v1 safe key (safe: {})",
            SAFE_KEYS.join(", ")
        )),
    }
}

/// Read the raw JSON object of a discovered config,
/// refusing symlink escape out of the ancestor dir,
/// oversize files, invalid JSON and non-object roots —
/// by name, never a silent empty config.
fn read_raw_object(
    ancestor: &Path,
    path: &Path,
) -> Result<Map<String, Value>, String> {
    let herdr_dir = ancestor.join(".herdr");
    for (what, candidate, expected) in [
        (".herdr", &herdr_dir, herdr_dir.clone()),
        ("config.json", &path.to_path_buf(), path.to_path_buf()),
    ] {
        match std::fs::canonicalize(candidate) {
            Ok(canon) if canon == expected => {}
            Ok(_) => {
                return Err(warn(
                    path,
                    format!(
                        "{what} symlink escapes the space directory; refused"
                    ),
                ))
            }
            Err(e) => {
                return Err(warn(path, format!("cannot read: {e}")))
            }
        }
    }
    let meta = std::fs::metadata(path)
        .map_err(|e| warn(path, format!("cannot read: {e}")))?;
    if !meta.is_file() {
        return Err(warn(path, "not a file; ignored".into()));
    }
    if meta.len() > MAX_CONFIG_BYTES {
        return Err(warn(
            path,
            format!(
                "file is {} bytes (cap {MAX_CONFIG_BYTES}); ignored",
                meta.len()
            ),
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| warn(path, format!("cannot read: {e}")))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        warn(path, format!("invalid JSON ({e}); no values applied"))
    })?;
    value.as_object().cloned().ok_or_else(|| {
        warn(path, "root must be a JSON object; no values applied".into())
    })
}

/// Parse safe keys out of a raw config object. Unknown
/// and powerful keys, and invalid values, are ignored
/// with a named warning each.
fn parse_object(
    path: &Path,
    object: &Map<String, Value>,
    installed_mods: &[String],
) -> SpaceConfig {
    let mut out = SpaceConfig {
        path: Some(path.to_path_buf()),
        ..SpaceConfig::default()
    };
    for (key, value) in object {
        match key.as_str() {
            "color" => match validate_value("color", value, installed_mods)
            {
                Ok(v) => {
                    out.color = v.as_str().map(str::to_string);
                }
                Err(e) => out.warnings.push(warn(
                    path,
                    format!("\"color\" ignored ({e})"),
                )),
            },
            "stack_default" => match value.as_bool() {
                Some(b) => out.stack_default = Some(b),
                None => out.warnings.push(warn(
                    path,
                    "\"stack_default\" ignored (must be true or false)"
                        .into(),
                )),
            },
            "pinned_mods" => match value.as_array() {
                Some(items) => {
                    let mut names: Vec<String> = Vec::new();
                    for item in items {
                        match item.as_str() {
                            Some(name)
                                if installed_mods
                                    .iter()
                                    .any(|m| m == name) =>
                            {
                                if !names.iter().any(|n| n == name) {
                                    names.push(name.to_string());
                                }
                            }
                            Some(name) => out.warnings.push(warn(
                                path,
                                format!(
                                    "\"pinned_mods\" entry {name:?} ignored (not an installed mod)"
                                ),
                            )),
                            None => out.warnings.push(warn(
                                path,
                                "\"pinned_mods\" entry ignored (must be a mod name string)"
                                    .into(),
                            )),
                        }
                    }
                    out.pinned_mods = Some(names);
                }
                None => out.warnings.push(warn(
                    path,
                    "\"pinned_mods\" ignored (must be an array of installed mod names)"
                        .into(),
                )),
            },
            "web" => match value.as_object() {
                Some(web) => {
                    for (sub, sub_value) in web {
                        match sub.as_str() {
                            "pages" => match sub_value.as_bool() {
                                Some(b) => out.web_pages = Some(b),
                                None => out.warnings.push(warn(
                                    path,
                                    "\"web.pages\" ignored (must be true or false)"
                                        .into(),
                                )),
                            },
                            "pages_dir" => {
                                match sub_value
                                    .as_str()
                                    .map(validate_pages_dir)
                                {
                                    Some(Ok(dir)) => {
                                        out.web_pages_dir = Some(dir)
                                    }
                                    Some(Err(e)) => out
                                        .warnings
                                        .push(warn(
                                            path,
                                            format!(
                                                "\"web.pages_dir\" ignored ({e})"
                                            ),
                                        )),
                                    None => out.warnings.push(warn(
                                        path,
                                        "\"web.pages_dir\" ignored (must be a string)"
                                            .into(),
                                    )),
                                }
                            }
                            other => out.warnings.push(warn(
                                path,
                                format!(
                                    "\"web.{other}\" ignored (not a v1 safe key)"
                                ),
                            )),
                        }
                    }
                }
                None => out.warnings.push(warn(
                    path,
                    "\"web\" ignored (must be an object with pages/pages_dir)"
                        .into(),
                )),
            },
            other => out.warnings.push(warn(
                path,
                format!(
                    "\"{other}\" ignored (not a v1 safe key; no env/command/code runs from this file)"
                ),
            )),
        }
    }
    out
}

/// Load a discovered config file (see `find_config_path`).
pub(crate) fn load_config(
    ancestor: &Path,
    path: &Path,
    installed_mods: &[String],
) -> SpaceConfig {
    match read_raw_object(ancestor, path) {
        Ok(object) => parse_object(path, &object, installed_mods),
        Err(warning) => SpaceConfig {
            path: Some(path.to_path_buf()),
            warnings: vec![warning],
            ..SpaceConfig::default()
        },
    }
}

/// Discover + load the config applying to `dir`.
pub(crate) fn discover_with_home(
    dir: &Path,
    home: &Path,
    installed_mods: &[String],
) -> SpaceConfig {
    match find_config_path(dir, home) {
        Some((ancestor, path)) => {
            load_config(&ancestor, &path, installed_mods)
        }
        None => SpaceConfig::default(),
    }
}

/// Discover + load with the real `$HOME`.
pub(crate) fn discover(
    dir: &Path,
    installed_mods: &[String],
) -> SpaceConfig {
    discover_with_home(dir, &crate::config::user_home(), installed_mods)
}

/// Write one safe key (`value: None` = Reset, removes
/// only that key) for the space at `space_dir`. Writes
/// the discovered ancestor file when one exists, else
/// `<space>/.herdr/config.json`, creating `.herdr/` only
/// on this first save (a Reset with no file creates
/// nothing). Unknown keys and other keys are preserved;
/// an existing invalid file is refused, never clobbered.
/// Atomic temp + rename in the same directory.
pub(crate) fn write_key_with_home(
    space_dir: &Path,
    home: &Path,
    key: &str,
    value: Option<&Value>,
    installed_mods: &[String],
) -> Result<PathBuf, String> {
    if !SAFE_KEYS.contains(&key) {
        return Err(format!(
            "space config key {key:?} is not a v1 safe key (safe: {})",
            SAFE_KEYS.join(", ")
        ));
    }
    let normalized = match value {
        Some(v) => Some(validate_value(key, v, installed_mods)?),
        None => None,
    };
    let found = find_config_path(space_dir, home);
    let (ancestor, path) = match &found {
        Some((ancestor, path)) => (ancestor.clone(), path.clone()),
        None => {
            if normalized.is_none() {
                // Reset with no file: nothing to remove,
                // and Reset never creates .herdr/.
                return Ok(space_dir.join(".herdr").join("config.json"));
            }
            (
                canonical_lenient(space_dir),
                canonical_lenient(space_dir)
                    .join(".herdr")
                    .join("config.json"),
            )
        }
    };
    let mut object = if found.is_some() {
        read_raw_object(&ancestor, &path)?
    } else {
        Map::new()
    };
    match key {
        "web.pages" | "web.pages_dir" => {
            let sub = key.trim_start_matches("web.");
            match object.get_mut("web") {
                Some(Value::Object(web)) => match &normalized {
                    Some(v) => {
                        web.insert(sub.to_string(), v.clone());
                    }
                    None => {
                        web.remove(sub);
                    }
                },
                Some(_) => {
                    return Err(warn(
                        &path,
                        "\"web\" is not an object; refusing to overwrite it"
                            .into(),
                    ))
                }
                None => {
                    if let Some(v) = &normalized {
                        let mut web = Map::new();
                        web.insert(sub.to_string(), v.clone());
                        object.insert(
                            "web".to_string(),
                            Value::Object(web),
                        );
                    }
                }
            }
            if matches!(object.get("web"), Some(Value::Object(web)) if web.is_empty())
            {
                object.remove("web");
            }
        }
        _ => match &normalized {
            Some(v) => {
                object.insert(key.to_string(), v.clone());
            }
            None => {
                object.remove(key);
            }
        },
    }
    let parent = path.parent().ok_or_else(|| {
        warn(&path, "no parent directory; cannot write".into())
    })?;
    std::fs::create_dir_all(parent).map_err(|e| {
        warn(&path, format!("cannot create {}: {e}", parent.display()))
    })?;
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(object))
            .unwrap_or_else(|_| "{}".to_string())
    );
    let tmp = parent.join(format!(
        ".config.json.tmp-{}",
        std::process::id()
    ));
    std::fs::write(&tmp, text).map_err(|e| {
        warn(&path, format!("cannot write {}: {e}", tmp.display()))
    })?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        warn(&path, format!("cannot rename into place: {e}"))
    })?;
    Ok(path)
}

/// `write_key_with_home` with the real `$HOME`.
pub(crate) fn write_key(
    space_dir: &Path,
    key: &str,
    value: Option<&Value>,
    installed_mods: &[String],
) -> Result<PathBuf, String> {
    write_key_with_home(
        space_dir,
        &crate::config::user_home(),
        key,
        value,
        installed_mods,
    )
}

/// `--check` report for the space config applying to
/// `dir`: discovered file or honest none, each safe key
/// set here, and every named warning.
pub(crate) fn report_for_dir(
    dir: &Path,
    installed_mods: &[String],
) -> String {
    use std::fmt::Write as _;
    let cfg = discover(dir, installed_mods);
    let mut out = String::new();
    match &cfg.path {
        Some(path) => {
            let _ = writeln!(
                out,
                "space config: {} (nearest .herdr/config.json; safe keys override settings.json for this space)",
                path.display()
            );
        }
        None => {
            let _ = writeln!(
                out,
                "space config: none found from {} (web Config Space tab creates .herdr/config.json on first save; opening a space never creates it)",
                dir.display()
            );
            return out;
        }
    }
    let mut line = |key: &str, value: Option<String>| {
        let _ = writeln!(
            out,
            "space config {key}: {}",
            value.unwrap_or_else(|| "not set (settings.json/default)".into())
        );
    };
    line("color", cfg.color.clone());
    line("web.pages", cfg.web_pages.map(|b| b.to_string()));
    line("web.pages_dir", cfg.web_pages_dir.clone());
    line(
        "stack_default",
        cfg.stack_default.map(|b| b.to_string()),
    );
    line(
        "pinned_mods",
        cfg.pinned_mods.as_ref().map(|names| {
            if names.is_empty() {
                "(none)".to_string()
            } else {
                names.join(", ")
            }
        }),
    );
    for warning in &cfg.warnings {
        let _ = writeln!(out, "space config warning: {warning}");
    }
    out
}

// TUI-side cache: sidebar colour / new-tab stack read
// the space file through a short TTL cache keyed by
// space dir, never file IO per frame (idle CPU, #564).
// A web save lands within the TTL; the dashboard itself
// applies immediately.
thread_local! {
    static TUI_CACHE: std::cell::RefCell<
        HashMap<String, (std::time::Instant, SpaceConfig)>,
    > = std::cell::RefCell::new(HashMap::new());
}

fn cached_for_dir(dir: &str) -> SpaceConfig {
    const TTL: std::time::Duration = std::time::Duration::from_secs(2);
    TUI_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((at, cfg)) = cache.get(dir) {
            if at.elapsed() < TTL {
                return cfg.clone();
            }
        }
        // Installed-mod validation needs the catalog the
        // TUI draw path does not carry; colour/stack do
        // not depend on it and warnings are not shown here.
        let cfg = discover(Path::new(dir), &[]);
        cache.insert(
            dir.to_string(),
            (std::time::Instant::now(), cfg.clone()),
        );
        cfg
    })
}

/// Per-space `color` for the TUI sidebar, if set.
pub(crate) fn color_for_dir(dir: &str) -> Option<String> {
    cached_for_dir(dir).color
}

/// Per-space `stack_default` for a new tab created
/// while focused in this space, if set.
pub(crate) fn stack_default_for_dir(dir: &str) -> Option<bool> {
    cached_for_dir(dir).stack_default
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_base(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "herdr-rtui-space-config-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        base.canonicalize().unwrap()
    }

    fn write_config(dir: &Path, text: &str) {
        std::fs::create_dir_all(dir.join(".herdr")).unwrap();
        std::fs::write(dir.join(".herdr/config.json"), text).unwrap();
    }

    #[test]
    fn discovery_nearest_wins_and_stops_at_home() {
        let base = temp_base("discover");
        let home = base.join("home");
        let project = home.join("p/proj");
        let sub = project.join("src/deep");
        std::fs::create_dir_all(&sub).unwrap();
        // Home config must not leak into projects under it.
        write_config(&home, r##"{"color":"#111111"}"##);
        let cfg = discover_with_home(&sub, &home, &[]);
        assert_eq!(cfg.path, None, "{cfg:?}");
        assert_eq!(cfg.color, None);
        // Home itself as the space dir does read it.
        let cfg = discover_with_home(&home, &home, &[]);
        assert_eq!(cfg.color.as_deref(), Some("#111111"));
        // Nearest ancestor wins over a farther one.
        write_config(&home.join("p"), r##"{"color":"#222222"}"##);
        write_config(&project, r##"{"color":"#333333"}"##);
        let cfg = discover_with_home(&sub, &home, &[]);
        assert_eq!(cfg.color.as_deref(), Some("#333333"));
        assert_eq!(
            cfg.path,
            Some(project.join(".herdr/config.json"))
        );
        // Discovery never creates .herdr/.
        let fresh = home.join("fresh");
        std::fs::create_dir_all(&fresh).unwrap();
        let cfg = discover_with_home(&fresh, &home, &[]);
        assert_eq!(cfg.path, None);
        assert!(!fresh.join(".herdr").exists());
    }

    #[test]
    fn safe_keys_parse_and_powerful_keys_warn_named() {
        let base = temp_base("parse");
        let home = base.join("home");
        let space = home.join("proj");
        std::fs::create_dir_all(&space).unwrap();
        write_config(
            &space,
            r##"{
              "color": "#39c5cf",
              "stack_default": false,
              "pinned_mods": ["clock", "nope", "clock", 7],
              "web": {"pages": false, "pages_dir": "docs/site",
                      "static_dir": "/etc"},
              "env": {"X": "1"},
              "command": "rm -rf /",
              "theme": "ink"
            }"##,
        );
        let installed = vec!["clock".to_string()];
        let cfg = discover_with_home(&space, &home, &installed);
        assert_eq!(cfg.color.as_deref(), Some("#39c5cf"));
        assert_eq!(cfg.stack_default, Some(false));
        assert_eq!(cfg.pinned_mods, Some(vec!["clock".to_string()]));
        assert_eq!(cfg.web_pages, Some(false));
        assert_eq!(cfg.web_pages_dir.as_deref(), Some("docs/site"));
        let warnings = cfg.warnings.join("\n");
        for named in [
            "\"pinned_mods\" entry \"nope\"",
            "\"web.static_dir\"",
            "\"env\"",
            "\"command\"",
            "\"theme\"",
        ] {
            assert!(warnings.contains(named), "{named} in {warnings}");
        }
    }

    #[test]
    fn invalid_values_warn_and_apply_nothing() {
        let base = temp_base("invalid");
        let home = base.join("home");
        let space = home.join("proj");
        std::fs::create_dir_all(&space).unwrap();
        write_config(
            &space,
            r#"{"color":"red","stack_default":"yes",
                "web":{"pages":"off","pages_dir":"../outside"}}"#,
        );
        let cfg = discover_with_home(&space, &home, &[]);
        assert_eq!(cfg.color, None);
        assert_eq!(cfg.stack_default, None);
        assert_eq!(cfg.web_pages, None);
        assert_eq!(cfg.web_pages_dir, None);
        assert_eq!(cfg.warnings.len(), 4, "{:?}", cfg.warnings);
        // pages_dir escape forms are all refused by name.
        for bad in [
            "../x",
            "/abs",
            "a/../../x",
            ".herdr",
            ".herdr/pages",
            "a\\b",
            "",
            ".",
        ] {
            assert!(validate_pages_dir(bad).is_err(), "{bad:?}");
        }
        assert_eq!(validate_pages_dir("./docs//site/").unwrap(), "docs/site");
        // Invalid JSON: named warning, no values.
        write_config(&space, "{not json");
        let cfg = discover_with_home(&space, &home, &[]);
        assert_eq!(cfg.color, None);
        assert!(cfg.warnings[0].contains("invalid JSON"), "{cfg:?}");
    }

    #[test]
    fn write_creates_on_first_save_preserves_unknown_and_resets_one_key(
    ) {
        let base = temp_base("write");
        let home = base.join("home");
        let space = home.join("proj");
        std::fs::create_dir_all(&space).unwrap();
        let installed = vec!["clock".to_string()];
        // Reset with no file creates nothing.
        write_key_with_home(&space, &home, "color", None, &installed)
            .unwrap();
        assert!(!space.join(".herdr").exists());
        // First save creates .herdr/config.json.
        let path = write_key_with_home(
            &space,
            &home,
            "color",
            Some(&json!("#39c5cf")),
            &installed,
        )
        .unwrap();
        assert_eq!(path, space.join(".herdr/config.json"));
        // Hand-add an unknown key + another safe key, then
        // save a third: unknown and other keys preserved.
        std::fs::write(
            &path,
            r##"{"color":"#39c5cf","future_key":{"x":1},"web":{"pages":false,"future":true}}"##,
        )
        .unwrap();
        write_key_with_home(
            &space,
            &home,
            "stack_default",
            Some(&json!(false)),
            &installed,
        )
        .unwrap();
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                .unwrap();
        assert_eq!(raw["future_key"]["x"], 1);
        assert_eq!(raw["web"]["pages"], false);
        assert_eq!(raw["web"]["future"], true);
        assert_eq!(raw["stack_default"], false);
        // Reset removes only that key.
        write_key_with_home(&space, &home, "web.pages", None, &installed)
            .unwrap();
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                .unwrap();
        assert!(raw["web"].get("pages").is_none(), "{raw}");
        assert_eq!(raw["web"]["future"], true);
        assert_eq!(raw["color"], "#39c5cf");
        // Invalid writes are refused and change nothing.
        assert!(write_key_with_home(
            &space,
            &home,
            "web.pages_dir",
            Some(&json!("../outside")),
            &installed
        )
        .is_err());
        assert!(write_key_with_home(
            &space,
            &home,
            "pinned_mods",
            Some(&json!(["nope"])),
            &installed
        )
        .is_err());
        assert!(write_key_with_home(
            &space,
            &home,
            "env",
            Some(&json!({"X": "1"})),
            &installed
        )
        .is_err());
    }

    #[test]
    fn write_refuses_to_clobber_invalid_json_and_writes_ancestor_file() {
        let base = temp_base("ancestor");
        let home = base.join("home");
        let project = home.join("proj");
        let sub = project.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        write_config(&project, "{broken");
        let err = write_key_with_home(
            &sub,
            &home,
            "color",
            Some(&json!("#39c5cf")),
            &[],
        )
        .unwrap_err();
        assert!(err.contains("invalid JSON"), "{err}");
        assert_eq!(
            std::fs::read_to_string(project.join(".herdr/config.json"))
                .unwrap(),
            "{broken"
        );
        // A valid ancestor file is the one edited (nearest
        // wins), no shadowing file appears in the subdir.
        write_config(&project, r##"{"color":"#111111"}"##);
        let path = write_key_with_home(
            &sub,
            &home,
            "color",
            Some(&json!("#222222")),
            &[],
        )
        .unwrap();
        assert_eq!(path, project.join(".herdr/config.json"));
        assert!(!sub.join(".herdr").exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_config_escaping_space_is_refused() {
        let base = temp_base("symlink");
        let home = base.join("home");
        let space = home.join("proj");
        std::fs::create_dir_all(space.join(".herdr")).unwrap();
        let outside = base.join("outside.json");
        std::fs::write(&outside, r##"{"color":"#111111"}"##).unwrap();
        std::os::unix::fs::symlink(
            &outside,
            space.join(".herdr/config.json"),
        )
        .unwrap();
        let cfg = discover_with_home(&space, &home, &[]);
        assert_eq!(cfg.color, None);
        assert!(
            cfg.warnings[0].contains("symlink escapes"),
            "{cfg:?}"
        );
    }
}
