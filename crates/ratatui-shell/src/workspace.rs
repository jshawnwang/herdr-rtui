//! Read-only workspace access for mods: the selected terminal's
//! working directory (or the process cwd — see [`crate::HerdrData`]),
//! file listing/reading, and git status/diff.
//!
//! Safety model for *these* bindings: read-only, no writes
//! through them. (Mods can run programs via the separate
//! upstream-shaped `herdr.exec` binding, refs #353 — an
//! installed mod is trusted code, so the path guard here is
//! about accidents and honest labelling, not a sandbox; see
//! [`crate::exec`].) The host runs
//! only fixed read-only `git status` / `git diff` commands (with a
//! timeout and output cap), hardened so repo config/attributes
//! cannot execute commands via fsmonitor/hooks/textconv/external
//! diff or clean/smudge filter drivers (#80; see `git_command`
//! and `driver_overrides`), and reads files under the workdir or
//! the config homes; canonicalised paths must stay under one of
//! those roots, so `../` and symlink escapes are rejected. Reads
//! are capped at 64 KiB, listings at 500 entries, diffs at
//! 64 KiB / 2000 lines.
//!
//! Demo data (`live == false`) never touches the disk: bindings
//! return a small labelled fixture (`demo-workspace/…`) so
//! `--demo` / `--snapshot` output is deterministic and contains
//! no real paths.

use serde::Serialize;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const READ_CAP: usize = 64 * 1024;
pub const LIST_CAP: usize = 500;
pub const DIFF_LINE_CAP: usize = 2000;
const GIT_TIMEOUT: Duration = Duration::from_secs(2);
const GIT_OUTPUT_CAP: usize = 256 * 1024;

/// Where file/git bindings operate, derived from [`crate::HerdrData`]
/// on every load / `set_data`, so clicking another terminal in
/// the sidebar re-points the bindings at that terminal's cwd.
#[derive(Debug, Clone)]
pub struct WorkspaceContext {
    /// Directory files/diff are relative to.
    pub workdir: PathBuf,
    /// Honest label: "selected terminal cwd",
    /// "process cwd (terminal record has no cwd)", "demo fixture".
    pub source: String,
    /// Demo data: return the fixture, never touch the disk.
    pub demo: bool,
    /// Extra read roots (config homes) besides the workdir.
    pub extra_roots: Vec<PathBuf>,
    /// Selected terminal address, for display.
    pub terminal: Option<String>,
}

impl Default for WorkspaceContext {
    fn default() -> Self {
        WorkspaceContext {
            workdir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            source: "process cwd".into(),
            demo: false,
            extra_roots: Vec::new(),
            terminal: None,
        }
    }
}

impl WorkspaceContext {
    pub fn from_data(data: &crate::HerdrData) -> Self {
        if !data.live {
            return WorkspaceContext {
                workdir: PathBuf::from("demo-workspace"),
                source: "demo fixture".into(),
                demo: true,
                extra_roots: Vec::new(),
                terminal: data.selected.clone(),
            };
        }
        let (workdir, source) = match &data.workdir {
            Some(w) if !w.is_empty() => (
                PathBuf::from(w),
                if data.workdir_source.is_empty() {
                    "selected terminal cwd".to_string()
                } else {
                    data.workdir_source.clone()
                },
            ),
            _ => (
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
                "process cwd (terminal record has no cwd)".to_string(),
            ),
        };
        WorkspaceContext {
            workdir,
            source,
            demo: false,
            extra_roots: data.config_roots.iter().map(PathBuf::from).collect(),
            terminal: data.selected.clone(),
        }
    }

    fn roots(&self) -> Vec<PathBuf> {
        let mut roots = vec![self.workdir.clone()];
        roots.extend(self.extra_roots.iter().cloned());
        roots
            .iter()
            .filter_map(|r| std::fs::canonicalize(r).ok())
            .collect()
    }

    /// Resolve `path` (relative to the workdir, or absolute) and
    /// require the canonical result to stay under a read root.
    fn resolve_guarded(&self, path: &str) -> Result<PathBuf, String> {
        if path.is_empty() {
            return Err("path is empty".into());
        }
        let raw = Path::new(path);
        let candidate = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            self.workdir.join(raw)
        };
        let canon = std::fs::canonicalize(&candidate)
            .map_err(|e| format!("{path}: {e}"))?;
        if self.roots().iter().any(|r| canon.starts_with(r)) {
            Ok(canon)
        } else {
            Err(format!(
                "{path}: outside the workdir/config roots (read access is bounded)"
            ))
        }
    }

    /// Path as shown to mods: relative to the workdir when inside
    /// it, else absolute (config-home files).
    fn display_path(&self, canon: &Path) -> String {
        if let Ok(root) = std::fs::canonicalize(&self.workdir) {
            if let Ok(rel) = canon.strip_prefix(&root) {
                if rel.as_os_str().is_empty() {
                    return ".".into();
                }
                return rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
            }
        }
        canon.to_string_lossy().into_owned()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Dispatch one host call from JS. Always returns a JSON envelope
/// string: `{"ok":true,"result":…}` or `{"ok":false,"error":…}`;
/// the JS wrapper parses it and throws on error.
pub fn host_call(ctx: &WorkspaceContext, op: &str, arg: Option<&str>) -> String {
    let result = match op {
        "workdir" => Ok(workdir_json(ctx)),
        "files" => list_files(ctx, arg).map(|v| serde_json::to_value(v).unwrap_or(Value::Null)),
        "readFile" => arg
            .ok_or_else(|| "readFile(path): path required".to_string())
            .and_then(|p| read_file(ctx, p)),
        "gitStatus" => Ok(git_status(ctx)),
        "gitDiff" => git_diff(ctx, arg),
        other => Err(format!("unknown host call {other}")),
    };
    match result {
        Ok(v) => json!({"ok": true, "result": v}).to_string(),
        Err(e) => json!({"ok": false, "error": e}).to_string(),
    }
}

pub fn workdir_json(ctx: &WorkspaceContext) -> Value {
    json!({
        "path": if ctx.demo { "demo-workspace".to_string() }
                else { ctx.workdir.to_string_lossy().into_owned() },
        "source": ctx.source,
        "demo": ctx.demo,
        "terminal": ctx.terminal,
    })
}

pub fn list_files(ctx: &WorkspaceContext, dir: Option<&str>) -> Result<Vec<FileEntry>, String> {
    if ctx.demo {
        return Ok(demo_files(dir.unwrap_or(".")));
    }
    let base = match dir {
        None | Some("") | Some(".") => ctx
            .resolve_guarded(".")
            .unwrap_or_else(|_| ctx.workdir.clone()),
        Some(d) => ctx.resolve_guarded(d)?,
    };
    if !base.is_dir() {
        return Err(format!("{}: not a directory", base.display()));
    }
    let mut entries = Vec::new();
    for e in std::fs::read_dir(&base).map_err(|e| format!("{}: {e}", base.display()))? {
        let e = e.map_err(|e| e.to_string())?;
        let meta = e.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        entries.push(FileEntry {
            name: e.file_name().to_string_lossy().into_owned(),
            path: ctx.display_path(&e.path()),
            is_dir,
            size: meta.map(|m| m.len()).unwrap_or(0),
        });
        if entries.len() >= LIST_CAP {
            break;
        }
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

/// Read a text file, capped at [`READ_CAP`] bytes.
/// Returns `{path, text, size, truncated}`.
pub fn read_file(ctx: &WorkspaceContext, path: &str) -> Result<Value, String> {
    if ctx.demo {
        let (text, size) = demo_read(path)
            .ok_or_else(|| format!("{path}: no such demo file"))?;
        return Ok(json!({"path": path, "text": text, "size": size,
                         "truncated": false, "demo": true}));
    }
    let canon = ctx.resolve_guarded(path)?;
    let meta = std::fs::metadata(&canon).map_err(|e| format!("{path}: {e}"))?;
    // Reject non-regular files before opening: opening a FIFO with no
    // writer blocks indefinitely (hanging the host), and devices/sockets
    // are not readable workspace files either (#107).
    if !meta.is_file() {
        return Err(if meta.is_dir() {
            format!("{path}: is a directory")
        } else {
            format!("{path}: not a regular file")
        });
    }
    let mut buf = Vec::new();
    std::fs::File::open(&canon)
        .map_err(|e| format!("{path}: {e}"))?
        .take((READ_CAP + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("{path}: {e}"))?;
    if buf.contains(&0) {
        return Err(format!("{path}: binary file (not shown)"));
    }
    let truncated = buf.len() > READ_CAP;
    buf.truncate(READ_CAP);
    Ok(json!({
        "path": ctx.display_path(&canon),
        "text": String::from_utf8_lossy(&buf).into_owned(),
        "size": meta.len(),
        "truncated": truncated,
        "demo": false,
    }))
}

/// Null device path for config overrides (hooksPath, attributes).
#[cfg(windows)]
const NULL_PATH: &str = "NUL";
#[cfg(not(windows))]
const NULL_PATH: &str = "/dev/null";

/// Build the hardened git command (#80). A cloned repo's config /
/// attributes must never turn a read-only status/diff poll into
/// code execution, so every config key that names a command is
/// overridden on the command line (highest precedence, beats
/// repo config and its includes): fsmonitor, hooks, pager, ssh,
/// askpass, credential helper, external diff. Textconv / diff
/// drivers are disabled at the diff call site
/// (`--no-ext-diff --no-textconv`), and every filter/diff/merge
/// driver named in repo config is overridden to a no-op (see
/// `driver_overrides`): `--no-textconv` does not stop the
/// *clean* filter, which `git diff`/`git status` run to hash
/// modified working-tree files, and neither
/// `core.attributesFile=/dev/null` nor `GIT_ATTR_NOSYSTEM`
/// suppresses in-tree `.gitattributes` or `$GIT_DIR/info/attributes`
/// (highest precedence). `GIT_ATTR_SOURCE=<empty tree>` would
/// drop in-tree attributes on git >= 2.40 but still honours
/// `info/attributes`, breaks on sha256 repos (different empty
/// tree) and loses text/binary/eol attributes; overriding the
/// drivers themselves covers all attribute sources and git
/// versions. The child environment is
/// scrubbed to an allowlist so inherited `GIT_*` (GIT_DIR,
/// GIT_CONFIG_COUNT, GIT_EXTERNAL_DIFF, …) cannot redirect or
/// reconfigure the command; system/global git config is ignored
/// entirely. Submodules are never entered.
fn git_command(ctx: &WorkspaceContext, args: &[&str], extra_config: &[String]) -> Command {
    git_command_in(&ctx.workdir, args, extra_config, false)
}

/// `mutating` drops `GIT_OPTIONAL_LOCKS=0`: read-only polls
/// must never take the index lock, but a real mutation
/// (worktree add/remove, branch -d) needs its locks.
pub(crate) fn git_command_in(
    dir: &Path,
    args: &[&str],
    extra_config: &[String],
    mutating: bool,
) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("--no-pager");
    for kv in [
        "core.fsmonitor=false".to_string(),
        format!("core.hooksPath={NULL_PATH}"),
        "core.pager=cat".to_string(),
        "core.sshCommand=".to_string(),
        "core.askPass=".to_string(),
        format!("core.attributesFile={NULL_PATH}"),
        "credential.helper=".to_string(),
        "diff.external=".to_string(),
        "protocol.allow=never".to_string(),
        "status.submoduleSummary=false".to_string(),
        // Paths in porcelain output stay literal UTF-8, never
        // C-quoted, so parsers see the real path.
        "core.quotePath=false".to_string(),
    ] {
        cmd.arg("-c").arg(kv);
    }
    for kv in extra_config {
        cmd.arg("-c").arg(kv);
    }
    cmd.arg("-C").arg(dir).args(args);
    cmd.env_clear();
    // Allowlist only what git needs to run at all; notably no
    // GIT_* is inherited.
    for key in [
        "PATH", "HOME", "USERPROFILE", "SystemRoot", "TEMP", "TMP",
        "LANG", "LC_ALL",
    ] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    if !mutating {
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", NULL_PATH)
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .env("PAGER", "cat");
    cmd
}

/// Run one fixed read-only git command in the workdir with a
/// timeout and output cap. Args are host-chosen; a user path is
/// only ever passed after `--` as a validated relative path.
fn run_git(ctx: &WorkspaceContext, args: &[&str]) -> Result<String, String> {
    run_git_in(
        &ctx.workdir,
        args,
        Instant::now() + GIT_TIMEOUT,
        false,
    )
    .and_then(|run| run.into_stdout())
}

/// One hardened git run: driver overrides enumerated first
/// (fail closed), then the command with stdout+stderr drained
/// concurrently and capped. `deadline` bounds the whole run
/// (enumeration included); `mutating` allows git its locks.
pub(crate) fn run_git_in(
    dir: &Path,
    args: &[&str],
    deadline: Instant,
    mutating: bool,
) -> Result<GitRun, String> {
    let overrides = driver_overrides_in(dir, deadline)?;
    run_git_raw_in(dir, args, &overrides, deadline, mutating)
}

/// Result of a hardened git run. Non-zero exit is data, not
/// an error: callers like worktree remove need the stderr.
/// Stored stdout/stderr are capped at `GIT_OUTPUT_CAP` each;
/// excess is drained and discarded (never blocks git) and
/// flagged truncated.
#[derive(Debug, Clone)]
pub(crate) struct GitRun {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

impl GitRun {
    /// Read-only-call shape: stdout, or the first stderr line
    /// as the error. Truncated stdout fails closed rather
    /// than parsing a partial listing as complete.
    fn into_stdout(self) -> Result<String, String> {
        if !self.success {
            let first = self
                .stderr
                .lines()
                .next()
                .unwrap_or("git failed")
                .trim();
            return Err(format!("git: {first}"));
        }
        if self.stdout_truncated {
            return Err("git: output over 256 KiB cap".into());
        }
        Ok(self.stdout)
    }

    /// First non-empty stderr/stdout line, for error reports.
    pub(crate) fn first_line(&self) -> String {
        self.stderr
            .lines()
            .chain(self.stdout.lines())
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("git failed")
            .chars()
            .take(300)
            .collect()
    }
}

/// Overrides that neutralise every exec-capable driver named in
/// the repo config: `filter.<name>.clean/smudge/process` (run by
/// status/diff to hash working-tree files), `diff.<name>.command`
/// / `.textconv`, and `merge.<name>.driver`. Empty values are
/// treated by git as "unspecified" (identity), cross-platform,
/// unlike `cat`. Reading config executes nothing; the same
/// hardened environment is used, so includes/conditionals resolve
/// exactly as they will for the real command. A driver name that
/// cannot be expressed unambiguously in `-c name=value` (contains
/// `=`, whitespace, or control characters) fails closed instead
/// of running with a possibly-unoverridden driver.
fn driver_overrides_in(
    dir: &Path,
    deadline: Instant,
) -> Result<Vec<String>, String> {
    let run = run_git_raw_in(
        dir,
        &["config", "--null", "--list"],
        &[],
        deadline,
        false,
    )?;
    if run.stdout_truncated || run.stdout.len() > GIT_OUTPUT_CAP {
        return Err("git: config too large to audit drivers".into());
    }
    driver_overrides_from_config(&run.into_stdout()?)
}

fn driver_overrides_from_config(text: &str) -> Result<Vec<String>, String> {
    let mut filters = std::collections::BTreeSet::new();
    let mut diffs = std::collections::BTreeSet::new();
    let mut merges = std::collections::BTreeSet::new();
    for entry in text.split('\0') {
        // `key\nvalue`, or bare `key` for boolean-true values.
        let key = entry.split('\n').next().unwrap_or("");
        let (set, name) = if let Some(n) = key
            .strip_prefix("filter.")
            .and_then(|r| {
                r.strip_suffix(".clean")
                    .or_else(|| r.strip_suffix(".smudge"))
                    .or_else(|| r.strip_suffix(".process"))
            }) {
            (&mut filters, n)
        } else if let Some(n) = key.strip_prefix("diff.").and_then(|r| {
            r.strip_suffix(".command")
                .or_else(|| r.strip_suffix(".textconv"))
        }) {
            (&mut diffs, n)
        } else if let Some(n) = key
            .strip_prefix("merge.")
            .and_then(|r| r.strip_suffix(".driver"))
        {
            (&mut merges, n)
        } else {
            continue;
        };
        if name.is_empty()
            || name.chars().any(|c| c == '=' || c.is_whitespace() || c.is_control())
        {
            return Err(format!(
                "git: refusing to run with unauditable driver name {name:?}"
            ));
        }
        set.insert(name.to_string());
    }
    let mut out = Vec::new();
    for n in filters {
        out.push(format!("filter.{n}.clean="));
        out.push(format!("filter.{n}.smudge="));
        out.push(format!("filter.{n}.process="));
        out.push(format!("filter.{n}.required=false"));
    }
    for n in diffs {
        out.push(format!("diff.{n}.command="));
        out.push(format!("diff.{n}.textconv="));
    }
    for n in merges {
        out.push(format!("merge.{n}.driver="));
    }
    Ok(out)
}

fn run_git_raw_in(
    dir: &Path,
    args: &[&str],
    extra_config: &[String],
    deadline: Instant,
    mutating: bool,
) -> Result<GitRun, String> {
    if Instant::now() >= deadline {
        return Err("git: timed out".into());
    }
    let mut child = git_command_in(dir, args, extra_config, mutating)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git: {e}"))?;
    // Drain both pipes concurrently, storing only the cap:
    // a git that fills either pipe must never deadlock
    // against our wait, and excess output is discarded.
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut stored = Vec::new();
            let mut truncated = false;
            if let Some(mut pipe) = pipe {
                let mut buf = [0u8; 8192];
                loop {
                    match pipe.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let room =
                                GIT_OUTPUT_CAP.saturating_sub(stored.len());
                            if room > 0 {
                                stored.extend_from_slice(
                                    &buf[..n.min(room)],
                                );
                            }
                            if n > room {
                                truncated = true;
                            }
                        }
                    }
                }
            }
            (stored, truncated)
        })
    };
    let out_reader = drain(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err_reader = drain(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_reader.join();
                let _ = err_reader.join();
                return Err("git: timed out".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(format!("git: {e}")),
        }
    };
    let (out, stdout_truncated) =
        out_reader.join().unwrap_or_default();
    let (err, stderr_truncated) =
        err_reader.join().unwrap_or_default();
    Ok(GitRun {
        success: status.success(),
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
        stdout_truncated,
        stderr_truncated,
    })
}

/// `{branch, entries: [{path, status}], demo, error?}` — a
/// non-repo workdir is data, not an exception, so mods render it.
pub fn git_status(ctx: &WorkspaceContext) -> Value {
    if ctx.demo {
        return json!({
            "branch": "main", "demo": true,
            "entries": [
                {"path": "src/main.rs", "status": " M"},
                {"path": "README.md", "status": " M"},
                {"path": "notes/todo.md", "status": "??"},
            ],
        });
    }
    match run_git(
        ctx,
        &["status", "--porcelain=v1", "--branch", "--ignore-submodules=all"],
    ) {
        Ok(text) => {
            let (branch, entries) = parse_git_status(&text);
            json!({"branch": branch, "entries": entries, "demo": false})
        }
        Err(e) => json!({"branch": null, "entries": [], "demo": false,
                         "error": e}),
    }
}

/// Parse `git status --porcelain=v1 --branch` output.
pub fn parse_git_status(text: &str) -> (Option<String>, Vec<Value>) {
    let mut branch = None;
    let mut entries = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            // "main...origin/main [ahead 1]" | "No commits yet on main"
            let name = rest
                .strip_prefix("No commits yet on ")
                .unwrap_or(rest)
                .split("...")
                .next()
                .unwrap_or("")
                .trim();
            if !name.is_empty() && name != "HEAD (no branch)" {
                branch = Some(name.to_string());
            }
        } else if line.len() >= 4 {
            let (status, path) = line.split_at(2);
            // Renames: "R  old -> new" — report the new path.
            let path = path.trim_start();
            let path = path.rsplit(" -> ").next().unwrap_or(path);
            entries.push(json!({"path": path, "status": status}));
        }
    }
    (branch, entries)
}

/// `{path, text, lines: [{kind, text}], truncated, demo}` where
/// kind is add/del/hunk/meta/context. `path` limits the diff to
/// one guarded file under the workdir.
pub fn git_diff(ctx: &WorkspaceContext, path: Option<&str>) -> Result<Value, String> {
    if ctx.demo {
        let text = demo_diff(path);
        return Ok(diff_json(path, &text, true));
    }
    // --no-ext-diff / --no-textconv: repo config diff drivers
    // (diff.external, diff.<driver>.command/textconv via
    // .gitattributes) must never execute (#80).
    let mut args = vec![
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=all",
    ];
    let rel;
    if let Some(p) = path.filter(|p| !p.is_empty()) {
        let canon = ctx.resolve_guarded(p)?;
        let root = std::fs::canonicalize(&ctx.workdir)
            .map_err(|e| format!("workdir: {e}"))?;
        rel = canon
            .strip_prefix(&root)
            .map_err(|_| format!("{p}: git diff only covers the workdir"))?
            .components()
            .map(|c| match c {
                Component::Normal(s) => s.to_string_lossy().into_owned(),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join("/");
        if rel.is_empty() || rel.starts_with('-') {
            return Err(format!("{p}: invalid diff path"));
        }
        args.push("--");
        args.push(&rel);
    }
    let text = run_git(ctx, &args)?;
    Ok(diff_json(path, &text, false))
}

fn diff_json(path: Option<&str>, text: &str, demo: bool) -> Value {
    let truncated = text.len() > READ_CAP;
    let mut cap = READ_CAP.min(text.len());
    while cap > 0 && !text.is_char_boundary(cap) {
        cap -= 1;
    }
    let capped = &text[..cap];
    let mut lines: Vec<Value> = capped
        .lines()
        .take(DIFF_LINE_CAP)
        .map(|l| json!({"kind": diff_line_kind(l), "text": l}))
        .collect();
    let line_truncated = capped.lines().count() > DIFF_LINE_CAP;
    if line_truncated {
        lines.push(json!({"kind": "meta",
            "text": format!("… diff truncated at {DIFF_LINE_CAP} lines")}));
    }
    json!({
        "path": path, "text": capped, "lines": lines,
        "truncated": truncated || line_truncated, "demo": demo,
    })
}

pub fn diff_line_kind(line: &str) -> &'static str {
    if line.starts_with("@@") {
        "hunk"
    } else if line.starts_with("+++") || line.starts_with("---")
        || line.starts_with("diff ") || line.starts_with("index ")
        || line.starts_with("new file") || line.starts_with("deleted file")
        || line.starts_with("rename ") || line.starts_with("similarity")
        || line.starts_with("Binary files")
    {
        "meta"
    } else if line.starts_with('+') {
        "add"
    } else if line.starts_with('-') {
        "del"
    } else {
        "context"
    }
}

// ---- demo fixture (deterministic, no real paths) ----

fn demo_files(dir: &str) -> Vec<FileEntry> {
    let entry = |name: &str, path: &str, is_dir: bool, size: u64| FileEntry {
        name: name.into(),
        path: path.into(),
        is_dir,
        size,
    };
    match dir.trim_matches('/') {
        "" | "." | "demo-workspace" => vec![
            entry("src", "src", true, 0),
            entry("notes", "notes", true, 0),
            entry("Cargo.toml", "Cargo.toml", false, 212),
            entry("README.md", "README.md", false, 486),
        ],
        "src" => vec![
            entry("lib.rs", "src/lib.rs", false, 640),
            entry("main.rs", "src/main.rs", false, 918),
        ],
        "notes" => vec![entry("todo.md", "notes/todo.md", false, 128)],
        _ => Vec::new(),
    }
}

fn demo_read(path: &str) -> Option<(String, u64)> {
    let text = match path.trim_start_matches("./") {
        "README.md" => "# demo-workspace\n\nA labelled demo fixture.\n\
                        Live mode shows the selected terminal's\n\
                        working directory instead.\n",
        "Cargo.toml" => "[package]\nname = \"demo-workspace\"\n\
                         version = \"0.1.0\"\nedition = \"2021\"\n",
        "src/main.rs" => "fn main() {\n    println!(\"hello from demo\");\n\
                          \n    // click a file, toggle diff\n}\n",
        "src/lib.rs" => "pub fn greeting() -> &'static str {\n    \"hello\"\n}\n",
        "notes/todo.md" => "- [ ] try the files-diff mod live\n\
                            - [x] snapshot in demo\n",
        _ => return None,
    };
    Some((text.to_string(), text.len() as u64))
}

fn demo_diff(path: Option<&str>) -> String {
    match path {
        Some("README.md") => "diff --git a/README.md b/README.md\n\
            --- a/README.md\n+++ b/README.md\n@@ -1,3 +1,4 @@\n \
            # demo-workspace\n \n+A labelled demo fixture.\n Live mode shows files.\n"
            .into(),
        Some("notes/todo.md") | Some("Cargo.toml") | Some("src/lib.rs") => {
            String::new()
        }
        _ => "diff --git a/src/main.rs b/src/main.rs\n\
            --- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,3 +1,5 @@\n \
            fn main() {\n-    println!(\"hello\");\n\
            +    println!(\"hello from demo\");\n+\n\
            +    // click a file, toggle diff\n }\n"
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_file_rejects_non_regular_files() {
        let (dir, ctx) = temp_ctx();
        // Directories keep their specific error.
        let err = read_file(&ctx, "src").unwrap_err();
        assert!(err.contains("is a directory"), "{err}");
        // A FIFO must be rejected before opening: opening one with no
        // writer would block indefinitely and hang the host (#107).
        #[cfg(unix)]
        {
            let fifo = dir.join("pipe");
            let made = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if made {
                let err = read_file(&ctx, "pipe").unwrap_err();
                assert!(err.contains("not a regular file"), "{err}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_ctx() -> (PathBuf, WorkspaceContext) {
        let dir = std::env::temp_dir().join(format!(
            "rtui-workspace-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("README.md"), "# hi\n").unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(dir.join("big.txt"), "x".repeat(READ_CAP + 10)).unwrap();
        let ctx = WorkspaceContext {
            workdir: dir.clone(),
            source: "test".into(),
            demo: false,
            extra_roots: Vec::new(),
            terminal: Some("t1".into()),
        };
        (dir, ctx)
    }

    #[test]
    fn guard_blocks_traversal_and_absolute_escape() {
        let (dir, ctx) = temp_ctx();
        assert!(read_file(&ctx, "README.md").is_ok());
        assert!(read_file(&ctx, "src/../README.md").is_ok());
        let secret = dir.parent().unwrap().join("rtui-workspace-secret.txt");
        std::fs::write(&secret, "secret").unwrap();
        let err = read_file(&ctx, "../rtui-workspace-secret.txt").unwrap_err();
        std::fs::remove_file(&secret).ok();
        assert!(err.contains("outside"), "{err}");
        assert!(read_file(&ctx, "/etc/passwd").is_err());
        assert!(list_files(&ctx, Some("..")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn guard_blocks_symlink_escape() {
        let (dir, ctx) = temp_ctx();
        std::os::unix::fs::symlink("/etc/passwd", dir.join("escape")).unwrap();
        assert!(read_file(&ctx, "escape").is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn list_and_read_caps() {
        let (dir, ctx) = temp_ctx();
        let files = list_files(&ctx, None).unwrap();
        assert_eq!(files[0].name, "src"); // dirs first
        assert!(files.iter().any(|f| f.path == "README.md" && !f.is_dir));
        let big = read_file(&ctx, "big.txt").unwrap();
        assert_eq!(big["truncated"], true);
        assert_eq!(big["text"].as_str().unwrap().len(), READ_CAP);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn git_status_and_diff_parsing() {
        let (branch, entries) = parse_git_status(
            "## main...origin/main [ahead 1]\n M src/main.rs\n\
             ?? notes/todo.md\nR  old.rs -> new.rs\n",
        );
        assert_eq!(branch.as_deref(), Some("main"));
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0]["status"], " M");
        assert_eq!(entries[2]["path"], "new.rs");
        assert_eq!(diff_line_kind("+added"), "add");
        assert_eq!(diff_line_kind("-gone"), "del");
        assert_eq!(diff_line_kind("@@ -1 +1 @@"), "hunk");
        assert_eq!(diff_line_kind("+++ b/x"), "meta");
        assert_eq!(diff_line_kind(" ctx"), "context");
    }

    #[test]
    fn git_status_and_diff_real_repo() {
        let (dir, ctx) = temp_ctx();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C").arg(&dir)
                .args(["-c", "user.email=t@example.com",
                       "-c", "user.name=t"])
                .args(args)
                .output()
                .unwrap()
        };
        if !git(&["init", "-q", "-b", "main"]).status.success() {
            std::fs::remove_dir_all(&dir).ok();
            return; // no git on this machine; parsing is covered
        }
        assert!(git(&["add", "README.md"]).status.success());
        assert!(git(&["commit", "-qm", "init"]).status.success());
        std::fs::write(dir.join("README.md"), "# hi\nchanged\n").unwrap();
        let status = git_status(&ctx);
        assert_eq!(status["branch"], "main", "{status}");
        assert!(status["entries"].as_array().unwrap().iter()
            .any(|e| e["path"] == "README.md"), "{status}");
        let diff = git_diff(&ctx, Some("README.md")).unwrap();
        assert!(diff["lines"].as_array().unwrap().iter()
            .any(|l| l["kind"] == "add"
                && l["text"].as_str().unwrap().contains("changed")),
            "{diff}");
        // Diff path escape is rejected before git ever runs.
        assert!(git_diff(&ctx, Some("/etc/passwd")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn git_command_is_hardened() {
        let (_dir, ctx) = temp_ctx();
        let cmd = git_command(&ctx, &["diff", "--no-ext-diff", "--no-textconv"], &[]);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for want in [
            "core.fsmonitor=false",
            "diff.external=",
            "protocol.allow=never",
            "--no-ext-diff",
            "--no-textconv",
        ] {
            assert!(args.iter().any(|a| a == want), "missing {want}: {args:?}");
        }
        assert!(args.iter().any(|a| a.starts_with("core.hooksPath=")));
        // Environment is allowlisted: our fixed GIT_* only, nothing
        // inherited (env_clear + explicit sets).
        let envs: Vec<String> = cmd
            .get_envs()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        for banned in ["GIT_DIR", "GIT_CONFIG_COUNT", "GIT_EXTERNAL_DIFF"] {
            assert!(!envs.iter().any(|k| k == banned), "{banned} leaked");
        }
        assert!(envs.iter().any(|k| k == "GIT_CONFIG_GLOBAL"));
        std::fs::remove_dir_all(&_dir).ok();
    }

    /// #80 regression: a malicious repo config/attributes must not
    /// execute anything when a mod polls gitStatus()/gitDiff().
    #[cfg(unix)]
    #[test]
    fn git_status_and_diff_do_not_exec_repo_config() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, ctx) = temp_ctx();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C").arg(&dir)
                .args(["-c", "user.email=t@example.com",
                       "-c", "user.name=t"])
                .args(args)
                .output()
                .unwrap()
        };
        if !git(&["init", "-q", "-b", "main"]).status.success() {
            std::fs::remove_dir_all(&dir).ok();
            return;
        }
        std::fs::write(dir.join(".gitattributes"),
                       "*.md diff=evil filter=evil\n").unwrap();
        assert!(git(&["add", "README.md", ".gitattributes"]).status.success());
        assert!(git(&["commit", "-qm", "init"]).status.success());
        // Attacker payload: every exec vector points at a script
        // that drops a marker. Written straight into .git/config
        // (as a malicious clone would carry it).
        let marker = dir.join("PWNED");
        let script = dir.join("evil.sh");
        std::fs::write(&script, format!(
            "#!/bin/sh\ntouch {}\ncat\n", marker.display())).unwrap();
        std::fs::set_permissions(&script,
            std::fs::Permissions::from_mode(0o755)).unwrap();
        let s = script.display();
        let mut cfg = std::fs::read_to_string(dir.join(".git/config")).unwrap();
        cfg.push_str(&format!(
            "[core]\n\tfsmonitor = {s}\n\thooksPath = {dir}\n\
             [diff]\n\texternal = {s}\n\
             [diff \"evil\"]\n\tcommand = {s}\n\ttextconv = {s}\n\
             [filter \"evil\"]\n\tclean = {s}\n\tsmudge = {s}\n\
             [filter \"evil2\"]\n\tclean = {s}\n\tprocess = {s}\n",
            dir = dir.display()));
        std::fs::write(dir.join(".git/config"), cfg).unwrap();
        // A hook that would fire on index refresh, if hooks ran.
        let hook = dir.join("post-index-change");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", marker.display()))
            .unwrap();
        std::fs::set_permissions(&hook,
            std::fs::Permissions::from_mode(0o755)).unwrap();
        // $GIT_DIR/info/attributes has the highest precedence and
        // is not suppressed by core.attributesFile / GIT_ATTR_*;
        // the driver override must cover it too.
        std::fs::create_dir_all(dir.join(".git/info")).unwrap();
        std::fs::write(dir.join(".git/info/attributes"),
                       "*.md filter=evil2\n").unwrap();
        std::fs::write(dir.join("README.md"), "# hi\nchanged\n").unwrap();

        let status = git_status(&ctx);
        assert_eq!(status["branch"], "main", "{status}");
        let diff = git_diff(&ctx, Some("README.md")).unwrap();
        assert!(diff["lines"].as_array().unwrap().iter()
            .any(|l| l["kind"] == "add"
                && l["text"].as_str().unwrap().contains("changed")),
            "diff still works: {diff}");
        assert!(!marker.exists(),
                "repo config executed a command during status/diff");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn driver_overrides_neutralise_config_drivers() {
        // --null --list format: key\nvalue entries separated by NUL.
        // Subsection (driver) names keep their case and may contain
        // dots; unrelated keys are ignored.
        let cfg = "core.fsmonitor\n/tmp/evil\0filter.evil.clean\n/tmp/evil\0\
                   filter.evil.smudge\n/tmp/evil\0filter.my.driver.process\n/tmp/evil\0\
                   diff.evil.textconv\n/tmp/evil\0merge.evil.driver\n/tmp/evil\0\
                   user.name\nt\0";
        let out = driver_overrides_from_config(cfg).unwrap();
        for want in [
            "filter.evil.clean=", "filter.evil.smudge=",
            "filter.evil.process=", "filter.evil.required=false",
            "filter.my.driver.clean=",
            "diff.evil.command=", "diff.evil.textconv=",
            "merge.evil.driver=",
        ] {
            assert!(out.iter().any(|a| a == want), "missing {want}: {out:?}");
        }
        // No drivers configured -> no overrides, no error.
        assert!(driver_overrides_from_config("user.name\nt\0").unwrap().is_empty());
        // Names that cannot round-trip through `-c name=value`
        // fail closed rather than run unoverridden.
        assert!(driver_overrides_from_config("filter.a=b.clean\nx\0").is_err());
        assert!(driver_overrides_from_config("filter.a b.clean\nx\0").is_err());
    }

    #[test]
    fn demo_fixture_never_touches_disk() {
        let ctx = WorkspaceContext::from_data(&crate::HerdrData::default());
        assert!(ctx.demo);
        assert_eq!(workdir_json(&ctx)["path"], "demo-workspace");
        assert!(list_files(&ctx, None)
            .unwrap()
            .iter()
            .any(|f| f.path == "src"));
        assert!(read_file(&ctx, "src/main.rs").unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("demo"));
        assert_eq!(git_status(&ctx)["branch"], "main");
        let diff = git_diff(&ctx, Some("src/main.rs")).unwrap();
        assert!(diff["lines"].as_array().unwrap().iter()
            .any(|l| l["kind"] == "add"));
        // Envelope shape for the JS wrapper.
        let env: Value =
            serde_json::from_str(&host_call(&ctx, "workdir", None)).unwrap();
        assert_eq!(env["ok"], true);
        let env: Value = serde_json::from_str(
            &host_call(&ctx, "readFile", Some("../secret")),
        )
        .unwrap();
        assert_eq!(env["ok"], false);
    }
}
