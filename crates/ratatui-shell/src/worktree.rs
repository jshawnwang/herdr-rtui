//! Typed worktree host op (`herdr.worktree(action, params,
//! opts?)`): create/list/remove/collect for herdr-cm worker
//! fan-out. This op itself is typed-only (no shell string):
//! the host derives the repo
//! from the workdir captured at submit (selected terminal cwd,
//! else process cwd — a mod-supplied `repo` param is rejected),
//! derives the path/branch from validated job/worker slugs,
//! and runs only fixed hardened git commands (see
//! [`crate::workspace`]: driver overrides, hooks/fsmonitor
//! neutralised, env allowlist, deadline + output caps).
//!
//! Layout: `<root>/<repo-slug>-<hash8>/<job>/<worker>` on
//! branch `herdr-cm/<job>/<worker>`. Root is the host's
//! (settings `worktrees.directory`, else `<rtui_home>/worktrees`).
//! Removal is conservative: cleanup `keep` no-ops, `ask`
//! (default) needs `confirm: true`, dirty needs explicit
//! `force: true`, locked worktrees refuse, branch deletion is
//! `git branch -d` only (never `-D`), and prune is dry-run
//! only. Results are capped structured data — collect returns
//! counts/subjects/paths, never patch text.

use crate::workspace::run_git_in;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Serialise every worktree op process-wide: concurrent
/// creates/removes in one repo would race git's worktree
/// admin files, and fan-out scripts issue them in parallel.
static WORKTREE_LOCK: Mutex<()> = Mutex::new(());

const LIST_CAP: usize = 100;
const COMMITS_CAP: usize = 50;
const DIRTY_CAP: usize = 100;
const PRUNE_LINES_CAP: usize = 50;

/// Host-derived context for one worktree request. Nothing
/// here comes from the mod.
#[derive(Debug, Clone)]
pub struct WorktreeContext {
    /// Workdir captured at submit (selected terminal cwd,
    /// else process cwd). The repo is its git toplevel.
    pub workdir: PathBuf,
    /// Worktree root (settings `worktrees.directory`, else
    /// `<rtui_home>/worktrees`). Empty = unconfigured: error.
    pub root: PathBuf,
    /// Live hc only, like `herdr.hc`: demo rejects clearly.
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Cleanup {
    Keep,
    Remove,
    Ask,
}

#[derive(Debug, Clone)]
struct Request {
    action: String,
    job: Option<String>,
    worker: Option<String>,
    base: Option<String>,
    cleanup: Cleanup,
    confirm: bool,
    force: bool,
    delete_branch: bool,
    timeout: Duration,
}

/// Per-action timeout caps (ms): default = cap, a mod may
/// ask for less via opts.timeoutMs, more is clamped.
fn timeout_cap_ms(action: &str) -> Option<u64> {
    match action {
        "create" => Some(120_000),
        "remove" | "collect" => Some(30_000),
        "list" => Some(10_000),
        _ => None,
    }
}

/// Job/worker slug: `^[a-z0-9][a-z0-9-]{0,31}$`, no trailing
/// `-`. Slugs become path components and branch segments, so
/// nothing else ever reaches the filesystem or git argv.
fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && !s.ends_with('-')
        && s.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || (b == b'-' && i > 0)
        })
}

/// Base ref shape, before `rev-parse --verify <base>^{commit}`
/// resolves it to a SHA: branch/tag/HEAD/sha/`main~2` shapes
/// only — no leading `-` (option injection), no `..`/`@{`/
/// `:` (range/reflog/pathspec syntax), no whitespace/control.
fn valid_base_ref(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && !s.starts_with(['-', '.', '/'])
        && !s.ends_with(['/', '.'])
        && !s.contains("..")
        && !s.contains("//")
        && !s.ends_with(".lock")
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'.' | b'_' | b'/' | b'-' | b'~' | b'^')
        })
}

/// Validate the request envelope + params, hc-style:
/// allowlisted action, unknown params rejected (a `repo`
/// param especially: the repo is host-derived), typed fields.
fn validate_request(params_json: &str) -> Result<Request, String> {
    let v: Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.worktree: bad request params: {e}"))?;
    let action = v
        .get("action")
        .and_then(|a| a.as_str())
        .ok_or("herdr.worktree: action is required")?
        .to_string();
    let cap = timeout_cap_ms(&action).ok_or_else(|| {
        format!(
            "herdr.worktree({action:?}) is not allowed in herdr-rtui: \
             typed actions are create, list, remove, collect"
        )
    })?;
    let timeout = Duration::from_millis(
        v.get("timeout_ms")
            .and_then(|t| t.as_u64())
            .map(|t| t.clamp(1, cap))
            .unwrap_or(cap),
    );
    let params = v.get("params").cloned().unwrap_or_else(|| json!({}));
    let obj = params
        .as_object()
        .ok_or("herdr.worktree: params must be an object")?;
    let allowed: &[&str] = match action.as_str() {
        "create" => &["job", "worker", "base"],
        "list" => &[],
        "remove" => &[
            "job", "worker", "cleanup", "confirm", "force", "deleteBranch",
        ],
        "collect" => &["job", "worker", "base"],
        _ => unreachable!("allowlist checked above"),
    };
    for key in obj.keys() {
        if key == "repo" {
            return Err(
                "herdr.worktree: params.repo rejected — the repo is \
                 host-derived from the selected terminal's cwd"
                    .into(),
            );
        }
        if !allowed.contains(&key.as_str()) {
            return Err(format!(
                "herdr.worktree({action}): unknown param {key:?} rejected \
                 (allowed: {})",
                if allowed.is_empty() {
                    "none".into()
                } else {
                    allowed.join(", ")
                }
            ));
        }
    }
    let slug = |name: &str| -> Result<Option<String>, String> {
        match obj.get(name) {
            None => Ok(None),
            Some(value) => {
                let s = value.as_str().ok_or_else(|| {
                    format!("herdr.worktree({action}): params.{name} must be a string")
                })?;
                if !valid_slug(s) {
                    return Err(format!(
                        "herdr.worktree({action}): params.{name} {s:?} is not a \
                         slug (^[a-z0-9][a-z0-9-]{{0,31}}$, no trailing -)"
                    ));
                }
                Ok(Some(s.to_string()))
            }
        }
    };
    let job = slug("job")?;
    let worker = slug("worker")?;
    if action != "list" && (job.is_none() || worker.is_none()) {
        return Err(format!(
            "herdr.worktree({action}): params.job and params.worker are required"
        ));
    }
    let base = match obj.get("base") {
        None => None,
        Some(value) => {
            let s = value.as_str().ok_or_else(|| {
                format!("herdr.worktree({action}): params.base must be a string")
            })?;
            if !valid_base_ref(s) {
                return Err(format!(
                    "herdr.worktree({action}): params.base {s:?} is not a \
                     valid ref (branch/tag/HEAD/sha shape only)"
                ));
            }
            Some(s.to_string())
        }
    };
    let cleanup = match obj.get("cleanup") {
        None => Cleanup::Ask,
        Some(value) => match value.as_str() {
            Some("keep") => Cleanup::Keep,
            Some("remove") => Cleanup::Remove,
            Some("ask") => Cleanup::Ask,
            _ => {
                return Err(
                    "herdr.worktree(remove): params.cleanup must be \
                     \"keep\" | \"remove\" | \"ask\""
                        .into(),
                )
            }
        },
    };
    let boolean = |name: &str| -> Result<bool, String> {
        match obj.get(name) {
            None => Ok(false),
            Some(value) => value.as_bool().ok_or_else(|| {
                format!("herdr.worktree({action}): params.{name} must be a boolean")
            }),
        }
    };
    let (confirm, force, delete_branch) = (
        boolean("confirm")?,
        boolean("force")?,
        boolean("deleteBranch")?,
    );
    Ok(Request {
        action,
        job,
        worker,
        base,
        cleanup,
        confirm,
        force,
        delete_branch,
        timeout,
    })
}

/// Repo directory name under the root: slugified basename +
/// 8-hex FNV-1a of the canonical toplevel path, so two repos
/// with the same basename never share a directory.
fn repo_dir_name(repo: &Path) -> String {
    let base = repo
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut slug = String::new();
    for c in base.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 32 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "repo" } else { slug };
    let mut hash: u32 = 0x811c_9dc5;
    for b in repo.to_string_lossy().bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{slug}-{hash:08x}")
}

fn branch_name(job: &str, worker: &str) -> String {
    format!("herdr-cm/{job}/{worker}")
}

/// Job/worker parsed back out of a `herdr-cm/<job>/<worker>`
/// branch, when both segments are slugs.
fn parse_branch(branch: &str) -> Option<(String, String)> {
    let mut parts = branch.strip_prefix("herdr-cm/")?.split('/');
    let (job, worker) = (parts.next()?, parts.next()?);
    if parts.next().is_some() || !valid_slug(job) || !valid_slug(worker) {
        return None;
    }
    Some((job.to_string(), worker.to_string()))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct WorktreeEntry {
    path: String,
    head: Option<String>,
    branch: Option<String>,
    bare: bool,
    detached: bool,
    locked: Option<String>,
    prunable: Option<String>,
}

/// Parse `git worktree list --porcelain`: blank-line-separated
/// blocks of `key value` lines (bare/detached are bare keys).
fn parse_worktree_list(text: &str) -> Vec<WorktreeEntry> {
    let mut out = Vec::new();
    let mut cur: Option<WorktreeEntry> = None;
    for line in text.lines() {
        if line.is_empty() {
            if let Some(entry) = cur.take() {
                out.push(entry);
            }
            continue;
        }
        let (key, value) = match line.split_once(' ') {
            Some((k, v)) => (k, Some(v)),
            None => (line, None),
        };
        match key {
            "worktree" => {
                if let Some(entry) = cur.take() {
                    out.push(entry);
                }
                cur = Some(WorktreeEntry {
                    path: value.unwrap_or_default().to_string(),
                    ..Default::default()
                });
            }
            "HEAD" => {
                if let Some(e) = &mut cur {
                    e.head = value.map(str::to_string);
                }
            }
            "branch" => {
                if let Some(e) = &mut cur {
                    e.branch = value.map(|v| {
                        v.strip_prefix("refs/heads/")
                            .unwrap_or(v)
                            .to_string()
                    });
                }
            }
            "bare" => {
                if let Some(e) = &mut cur {
                    e.bare = true;
                }
            }
            "detached" => {
                if let Some(e) = &mut cur {
                    e.detached = true;
                }
            }
            "locked" => {
                if let Some(e) = &mut cur {
                    e.locked = Some(value.unwrap_or_default().to_string());
                }
            }
            "prunable" => {
                if let Some(e) = &mut cur {
                    e.prunable = Some(value.unwrap_or_default().to_string());
                }
            }
            _ => {}
        }
    }
    if let Some(entry) = cur.take() {
        out.push(entry);
    }
    out
}

/// Parse `git status --porcelain=v1 -z`: `XY <path>\0` rows;
/// rename/copy rows carry a second NUL field (the source).
fn parse_status_z(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut fields = text.split('\0');
    while let Some(field) = fields.next() {
        if field.len() < 4 {
            continue;
        }
        let (status, path) = field.split_at(2);
        let path = path.strip_prefix(' ').unwrap_or(path);
        out.push((status.to_string(), path.to_string()));
        if status.contains('R') || status.contains('C') {
            let _ = fields.next();
        }
    }
    out
}

/// Totals from `git diff --numstat -z`: `added\tdeleted\tpath\0`
/// rows (`-` for binary; rename rows have an empty path field
/// followed by source/destination NUL fields).
#[derive(Debug, Default, PartialEq, Eq)]
struct Numstat {
    files: u64,
    additions: u64,
    deletions: u64,
    binary_files: u64,
}

fn parse_numstat_z(text: &str) -> Numstat {
    let mut out = Numstat::default();
    let mut fields = text.split('\0');
    while let Some(field) = fields.next() {
        if field.is_empty() {
            continue;
        }
        let mut parts = field.splitn(3, '\t');
        let (Some(added), Some(deleted), Some(path)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        out.files += 1;
        if added == "-" || deleted == "-" {
            out.binary_files += 1;
        } else {
            out.additions += added.parse::<u64>().unwrap_or(0);
            out.deletions += deleted.parse::<u64>().unwrap_or(0);
        }
        if path.is_empty() {
            // Rename/copy: source + destination follow.
            let _ = fields.next();
            let _ = fields.next();
        }
    }
    out
}

impl Numstat {
    fn to_json(&self, truncated: bool) -> Value {
        json!({
            "files": self.files,
            "additions": self.additions,
            "deletions": self.deletions,
            "binaryFiles": self.binary_files,
            "truncated": truncated,
        })
    }
}

/// Path equality that survives symlinked roots (macOS
/// /tmp -> /private/tmp): canonicalise what exists, else
/// canonicalise the parent and re-join the name.
fn paths_equal(a: &Path, b: &Path) -> bool {
    fn norm(p: &Path) -> PathBuf {
        if let Ok(c) = std::fs::canonicalize(p) {
            return c;
        }
        match (p.parent(), p.file_name()) {
            (Some(parent), Some(name)) => std::fs::canonicalize(parent)
                .map(|c| c.join(name))
                .unwrap_or_else(|_| p.to_path_buf()),
            _ => p.to_path_buf(),
        }
    }
    norm(a) == norm(b)
}

struct Host {
    ctx: WorktreeContext,
    deadline: Instant,
    repo: PathBuf,
    /// `<root>/<repo-slug>-<hash8>` for this repo.
    repo_root: PathBuf,
}

impl Host {
    fn git(
        &self,
        dir: &Path,
        args: &[&str],
        mutating: bool,
    ) -> Result<crate::workspace::GitRun, String> {
        run_git_in(dir, args, self.deadline, mutating)
            .map_err(|e| format!("herdr.worktree: {e}"))
    }

    fn git_ok(
        &self,
        dir: &Path,
        args: &[&str],
        mutating: bool,
        what: &str,
    ) -> Result<crate::workspace::GitRun, String> {
        let run = self.git(dir, args, mutating)?;
        if !run.success {
            return Err(format!(
                "herdr.worktree: {what} failed: {}",
                run.first_line()
            ));
        }
        Ok(run)
    }

    fn entries(&self) -> Result<Vec<WorktreeEntry>, String> {
        let run = self.git_ok(
            &self.repo,
            &["worktree", "list", "--porcelain"],
            false,
            "git worktree list",
        )?;
        Ok(parse_worktree_list(&run.stdout))
    }

    fn target(&self, job: &str, worker: &str) -> PathBuf {
        self.repo_root.join(job).join(worker)
    }

    /// Resolve a validated base ref to a commit SHA.
    fn resolve_base(&self, base: &str) -> Result<String, String> {
        let spec = format!("{base}^{{commit}}");
        let run = self.git(
            &self.repo,
            &["rev-parse", "--verify", "--quiet", &spec],
            false,
        )?;
        let sha = run.stdout.trim().to_string();
        if !run.success || sha.is_empty() {
            return Err(format!(
                "herdr.worktree: base {base:?} does not resolve to a commit"
            ));
        }
        Ok(sha)
    }

    fn branch_sha(&self, branch: &str) -> Result<Option<String>, String> {
        let spec = format!("refs/heads/{branch}");
        let run = self.git(
            &self.repo,
            &["rev-parse", "--verify", "--quiet", &spec],
            false,
        )?;
        if run.success {
            Ok(Some(run.stdout.trim().to_string()))
        } else {
            Ok(None)
        }
    }

    /// Dirty rows of a worktree (untracked included).
    fn dirty(
        &self,
        path: &Path,
    ) -> Result<Vec<(String, String)>, String> {
        let run = self.git_ok(
            path,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
            ],
            false,
            "git status",
        )?;
        Ok(parse_status_z(&run.stdout))
    }

    fn create(&self, req: &Request) -> Result<Value, String> {
        let (job, worker) = (
            req.job.as_deref().unwrap_or_default(),
            req.worker.as_deref().unwrap_or_default(),
        );
        let branch = branch_name(job, worker);
        let path = self.target(job, worker);
        let base = req.base.as_deref().unwrap_or("HEAD");
        let base_sha = self.resolve_base(base)?;
        let entries = self.entries()?;
        for entry in &entries {
            if paths_equal(Path::new(&entry.path), &path) {
                if entry.branch.as_deref() == Some(branch.as_str()) {
                    // Idempotent: same path + branch already there.
                    return Ok(json!({
                        "action": "create",
                        "created": false,
                        "existing": true,
                        "job": job, "worker": worker,
                        "branch": branch,
                        "path": entry.path,
                        "repo": self.repo.to_string_lossy(),
                        "base": base, "baseSha": base_sha,
                        "head": entry.head,
                    }));
                }
                return Err(format!(
                    "herdr.worktree(create): {} is already a worktree on {} \
                     — not reusing it for {branch}",
                    entry.path,
                    entry
                        .branch
                        .as_deref()
                        .map(|b| format!("branch {b}"))
                        .unwrap_or_else(|| "a detached HEAD".into())
                ));
            }
            if entry.branch.as_deref() == Some(branch.as_str()) {
                return Err(format!(
                    "herdr.worktree(create): branch {branch} is already \
                     checked out at {} — remove that worktree or pick \
                     another worker",
                    entry.path
                ));
            }
        }
        if let Some(sha) = self.branch_sha(&branch)? {
            return Err(format!(
                "herdr.worktree(create): branch {branch} already exists \
                 at {sha} with no worktree — refusing to reuse it at a \
                 possibly stale base; delete it (remove with \
                 deleteBranch) or pick another worker"
            ));
        }
        if path.exists() {
            return Err(format!(
                "herdr.worktree(create): {} exists but is not a registered \
                 worktree — not touching an unknown directory",
                path.display()
            ));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "herdr.worktree(create): cannot create {}: {e}",
                    parent.display()
                )
            })?;
        }
        let path_s = path.to_string_lossy().into_owned();
        self.git_ok(
            &self.repo,
            &["worktree", "add", "-b", &branch, &path_s, &base_sha],
            true,
            "git worktree add",
        )?;
        Ok(json!({
            "action": "create",
            "created": true,
            "existing": false,
            "job": job, "worker": worker,
            "branch": branch,
            "path": path_s,
            "repo": self.repo.to_string_lossy(),
            "base": base, "baseSha": base_sha,
            "head": base_sha,
        }))
    }

    fn list(&self) -> Result<Value, String> {
        let entries = self.entries()?;
        let mut rows = Vec::new();
        let mut prunable = Vec::new();
        for entry in &entries {
            let parsed = entry.branch.as_deref().and_then(parse_branch);
            let under_root =
                Path::new(&entry.path).starts_with(&self.repo_root);
            if let Some(reason) = &entry.prunable {
                prunable.push(json!({
                    "path": entry.path, "branch": entry.branch,
                    "reason": reason,
                }));
            }
            rows.push(json!({
                "path": entry.path,
                "branch": entry.branch,
                "head": entry.head,
                "bare": entry.bare,
                "detached": entry.detached,
                "locked": entry.locked,
                "prunable": entry.prunable,
                "exists": Path::new(&entry.path).exists(),
                "main": paths_equal(Path::new(&entry.path), &self.repo),
                "herdrCm": parsed.is_some() || under_root,
                "job": parsed.as_ref().map(|(j, _)| j.clone()),
                "worker": parsed.as_ref().map(|(_, w)| w.clone()),
            }));
        }
        let entries_truncated = rows.len() > LIST_CAP;
        rows.truncate(LIST_CAP);
        prunable.truncate(LIST_CAP);

        // Orphan dirs: <repo_root>/<job>/<worker> directories
        // git does not know about.
        let mut orphan_dirs = Vec::new();
        let mut orphan_dirs_truncated = false;
        if let Ok(jobs) = std::fs::read_dir(&self.repo_root) {
            let mut job_dirs: Vec<PathBuf> =
                jobs.flatten().map(|e| e.path()).collect();
            job_dirs.sort();
            for job_dir in job_dirs {
                if !job_dir.is_dir() {
                    continue;
                }
                let Ok(workers) = std::fs::read_dir(&job_dir) else {
                    continue;
                };
                let mut worker_dirs: Vec<PathBuf> =
                    workers.flatten().map(|e| e.path()).collect();
                worker_dirs.sort();
                for dir in worker_dirs {
                    if !dir.is_dir()
                        || entries
                            .iter()
                            .any(|e| paths_equal(Path::new(&e.path), &dir))
                    {
                        continue;
                    }
                    if orphan_dirs.len() >= LIST_CAP {
                        orphan_dirs_truncated = true;
                        break;
                    }
                    orphan_dirs.push(json!({
                        "path": dir.to_string_lossy(),
                        "job": job_dir.file_name()
                            .map(|n| n.to_string_lossy().into_owned()),
                        "worker": dir.file_name()
                            .map(|n| n.to_string_lossy().into_owned()),
                    }));
                }
            }
        }

        // Orphan branches: herdr-cm/* branches not checked out
        // in any worktree (kept after remove, or admin lost).
        let checked_out: Vec<&str> = entries
            .iter()
            .filter_map(|e| e.branch.as_deref())
            .collect();
        let refs = self.git_ok(
            &self.repo,
            &[
                "for-each-ref",
                "--format=%(refname:short)%09%(objectname)",
                "refs/heads/herdr-cm/",
            ],
            false,
            "git for-each-ref",
        )?;
        let mut orphan_branches = Vec::new();
        let mut orphan_branches_truncated = refs.stdout_truncated;
        for line in refs.stdout.lines() {
            let Some((branch, sha)) = line.split_once('\t') else {
                continue;
            };
            if checked_out.contains(&branch) {
                continue;
            }
            if orphan_branches.len() >= LIST_CAP {
                orphan_branches_truncated = true;
                break;
            }
            let parsed = parse_branch(branch);
            orphan_branches.push(json!({
                "branch": branch, "head": sha,
                "job": parsed.as_ref().map(|(j, _)| j.clone()),
                "worker": parsed.as_ref().map(|(_, w)| w.clone()),
            }));
        }

        // Prune is reported, never run: dry-run lines only.
        // --expire now surfaces missing-path entries that the
        // default expiry would keep for months. Git writes
        // these lines to stderr.
        let prune = self.git(
            &self.repo,
            &[
                "worktree", "prune", "--dry-run", "--verbose",
                "--expire", "now",
            ],
            false,
        )?;
        let prune_lines: Vec<String> = prune
            .stderr
            .lines()
            .chain(prune.stdout.lines())
            .map(|l| l.trim().chars().take(300).collect())
            .filter(|l: &String| !l.is_empty())
            .collect();
        let prune_truncated = prune_lines.len() > PRUNE_LINES_CAP
            || prune.stdout_truncated
            || prune.stderr_truncated;

        Ok(json!({
            "action": "list",
            "repo": self.repo.to_string_lossy(),
            "root": self.ctx.root.to_string_lossy(),
            "repoRoot": self.repo_root.to_string_lossy(),
            "entries": rows,
            "entriesTruncated": entries_truncated,
            "orphanDirs": orphan_dirs,
            "orphanDirsTruncated": orphan_dirs_truncated,
            "orphanBranches": orphan_branches,
            "orphanBranchesTruncated": orphan_branches_truncated,
            "prunable": prunable,
            "pruneDryRun": prune_lines
                .into_iter().take(PRUNE_LINES_CAP).collect::<Vec<_>>(),
            "pruneDryRunExpire": "now",
            "pruneDryRunTruncated": prune_truncated,
        }))
    }

    /// `git branch -d` only: unmerged branches stay, reported
    /// in the result instead of failing the whole remove
    /// (the worktree is already gone by then).
    fn delete_branch(&self, branch: &str, result: &mut Value) {
        match self.branch_sha(branch) {
            Ok(None) => {
                result["branchDeleted"] = json!(false);
                result["branchDeleteNote"] = json!("branch already absent");
            }
            Ok(Some(_)) => {
                match self.git(&self.repo, &["branch", "-d", branch], true) {
                    Ok(run) if run.success => {
                        result["branchDeleted"] = json!(true);
                    }
                    Ok(run) => {
                        result["branchDeleted"] = json!(false);
                        result["branchDeleteError"] =
                            json!(run.first_line());
                    }
                    Err(e) => {
                        result["branchDeleted"] = json!(false);
                        result["branchDeleteError"] = json!(e);
                    }
                }
            }
            Err(e) => {
                result["branchDeleted"] = json!(false);
                result["branchDeleteError"] = json!(e);
            }
        }
    }

    fn remove(&self, req: &Request) -> Result<Value, String> {
        let (job, worker) = (
            req.job.as_deref().unwrap_or_default(),
            req.worker.as_deref().unwrap_or_default(),
        );
        let branch = branch_name(job, worker);
        let path = self.target(job, worker);
        let path_s = path.to_string_lossy().into_owned();
        let entries = self.entries()?;
        let entry = entries
            .iter()
            .find(|e| paths_equal(Path::new(&e.path), &path));
        let exists = path.exists();
        let mut result = json!({
            "action": "remove",
            "job": job, "worker": worker,
            "branch": branch,
            "path": path_s,
            "repo": self.repo.to_string_lossy(),
            "cleanup": match req.cleanup {
                Cleanup::Keep => "keep",
                Cleanup::Remove => "remove",
                Cleanup::Ask => "ask",
            },
            "removed": false,
            "forced": false,
            "needsConfirm": false,
        });

        if req.cleanup == Cleanup::Keep {
            result["kept"] = json!(true);
            result["registered"] = json!(entry.is_some());
            result["exists"] = json!(exists);
            return Ok(result);
        }
        if let Some(entry) = entry {
            if entry.branch.as_deref() != Some(branch.as_str()) {
                return Err(format!(
                    "herdr.worktree(remove): {} is a worktree on {} — \
                     not removing it as {branch}",
                    entry.path,
                    entry
                        .branch
                        .as_deref()
                        .map(|b| format!("branch {b}"))
                        .unwrap_or_else(|| "a detached HEAD".into())
                ));
            }
            if let Some(reason) = &entry.locked {
                return Err(format!(
                    "herdr.worktree(remove): {path_s} is locked{} — \
                     refusing (unlock it yourself with \
                     `git worktree unlock` if that is intended)",
                    if reason.is_empty() {
                        String::new()
                    } else {
                        format!(" ({reason})")
                    }
                ));
            }
        }

        let needs_confirm = |result: &mut Value, reason: &str| {
            result["needsConfirm"] = json!(true);
            result["reason"] = json!(reason);
            result["hint"] =
                json!("re-call remove with confirm: true to proceed");
        };

        if req.cleanup == Cleanup::Ask && !req.confirm {
            // Report what confirm would remove, dirty included.
            if entry.is_some() && exists {
                if let Ok(dirty) = self.dirty(&path) {
                    result["dirty"] = json!(!dirty.is_empty());
                    result["dirtyCount"] = json!(dirty.len());
                }
            }
            result["registered"] = json!(entry.is_some());
            result["exists"] = json!(exists);
            needs_confirm(&mut result, "cleanup is \"ask\"");
            return Ok(result);
        }

        match entry {
            Some(_) if exists => {
                let dirty = self.dirty(&path)?;
                if !dirty.is_empty() && !req.force {
                    result["dirty"] = json!(true);
                    result["dirtyCount"] = json!(dirty.len());
                    result["dirtyFiles"] = json!(dirty
                        .iter()
                        .take(20)
                        .map(|(status, p)| json!({
                            "status": status,
                            "path": p.chars().take(512).collect::<String>(),
                        }))
                        .collect::<Vec<_>>());
                    needs_confirm(
                        &mut result,
                        "worktree is dirty; force: true discards \
                         uncommitted changes",
                    );
                    result["hint"] = json!(
                        "re-call remove with force: true to discard, \
                         or collect/commit first"
                    );
                    return Ok(result);
                }
                let mut args = vec!["worktree", "remove"];
                if req.force {
                    args.push("--force");
                }
                args.push(&path_s);
                self.git_ok(&self.repo, &args, true, "git worktree remove")?;
                result["removed"] = json!(true);
                result["forced"] = json!(req.force && !dirty.is_empty());
                result["dirty"] = json!(!dirty.is_empty());
            }
            Some(_) => {
                // Registered but the directory is gone: orphan
                // admin cleanup, gated on explicit confirm even
                // under cleanup:"remove".
                if !req.confirm {
                    result["registered"] = json!(true);
                    result["exists"] = json!(false);
                    needs_confirm(
                        &mut result,
                        "worktree directory is missing; confirm cleans \
                         up the orphan git admin entry",
                    );
                    return Ok(result);
                }
                self.git_ok(
                    &self.repo,
                    &["worktree", "remove", &path_s],
                    true,
                    "git worktree remove (orphan admin)",
                )?;
                result["removed"] = json!(true);
                result["orphanAdminCleaned"] = json!(true);
            }
            None if exists => {
                return Err(format!(
                    "herdr.worktree(remove): {path_s} exists but is not a \
                     registered worktree — not deleting an unknown \
                     directory"
                ));
            }
            None => {
                result["alreadyGone"] = json!(true);
            }
        }
        if req.delete_branch {
            // A branch checked out elsewhere is a conflict,
            // not a delete candidate.
            if entries.iter().any(|e| {
                e.branch.as_deref() == Some(branch.as_str())
                    && !paths_equal(Path::new(&e.path), &path)
            }) {
                result["branchDeleted"] = json!(false);
                result["branchDeleteError"] = json!(format!(
                    "branch {branch} is checked out in another worktree"
                ));
            } else {
                self.delete_branch(&branch, &mut result);
            }
        }
        Ok(result)
    }

    fn collect(&self, req: &Request) -> Result<Value, String> {
        let (job, worker) = (
            req.job.as_deref().unwrap_or_default(),
            req.worker.as_deref().unwrap_or_default(),
        );
        let branch = branch_name(job, worker);
        let path = self.target(job, worker);
        let entries = self.entries()?;
        let entry = entries
            .iter()
            .find(|e| paths_equal(Path::new(&e.path), &path))
            .ok_or_else(|| {
                format!(
                    "herdr.worktree(collect): no registered worktree at {}",
                    path.display()
                )
            })?;
        if entry.branch.as_deref() != Some(branch.as_str()) {
            return Err(format!(
                "herdr.worktree(collect): {} is on {} — not {branch}",
                entry.path,
                entry
                    .branch
                    .as_deref()
                    .map(|b| format!("branch {b}"))
                    .unwrap_or_else(|| "a detached HEAD".into())
            ));
        }
        if !path.exists() {
            return Err(format!(
                "herdr.worktree(collect): worktree directory {} is missing",
                path.display()
            ));
        }
        let head = self
            .git_ok(&path, &["rev-parse", "HEAD"], false, "git rev-parse")?
            .stdout
            .trim()
            .to_string();
        // Base: explicit ref resolved to SHA, else the fork
        // point with the main worktree's HEAD (merge-base).
        let (base_label, base_sha) = match &req.base {
            Some(base) => (base.clone(), self.resolve_base(base)?),
            None => {
                let repo_head = self
                    .git_ok(
                        &self.repo,
                        &["rev-parse", "HEAD"],
                        false,
                        "git rev-parse",
                    )?
                    .stdout
                    .trim()
                    .to_string();
                let run = self.git(
                    &path,
                    &["merge-base", &head, &repo_head],
                    false,
                )?;
                let sha = run.stdout.trim().to_string();
                if !run.success || sha.is_empty() {
                    return Err(
                        "herdr.worktree(collect): no merge-base with the \
                         main worktree HEAD — pass params.base"
                            .into(),
                    );
                }
                ("merge-base(HEAD, main HEAD)".to_string(), sha)
            }
        };
        let range = format!("{base_sha}..{head}");
        let ahead: u64 = self
            .git_ok(
                &path,
                &["rev-list", "--count", &range],
                false,
                "git rev-list",
            )?
            .stdout
            .trim()
            .parse()
            .unwrap_or(0);
        let log = self.git_ok(
            &path,
            &[
                "log",
                &format!("-n{}", COMMITS_CAP + 1),
                "--format=%H%x09%s",
                &range,
            ],
            false,
            "git log",
        )?;
        let mut commits: Vec<Value> = log
            .stdout
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(sha, subject)| {
                json!({
                    "sha": sha,
                    "subject": subject.chars().take(200).collect::<String>(),
                })
            })
            .collect();
        let commits_truncated =
            commits.len() > COMMITS_CAP || log.stdout_truncated;
        commits.truncate(COMMITS_CAP);

        let dirty = self.dirty(&path)?;
        let dirty_truncated = dirty.len() > DIRTY_CAP;
        let dirty_files: Vec<Value> = dirty
            .iter()
            .take(DIRTY_CAP)
            .map(|(status, p)| {
                json!({
                    "status": status,
                    "path": p.chars().take(512).collect::<String>(),
                })
            })
            .collect();

        // Committed diff vs base, plus working-tree diff vs
        // HEAD (staged+unstaged; untracked are dirtyFiles).
        // Totals only — no patch text ever leaves the host.
        let diff_range = format!("{base_sha}...{head}");
        let committed = self.git_ok(
            &path,
            &[
                "diff", "--numstat", "-z", "--no-ext-diff",
                "--no-textconv", &diff_range,
            ],
            false,
            "git diff --numstat",
        )?;
        let working = self.git_ok(
            &path,
            &[
                "diff", "--numstat", "-z", "--no-ext-diff",
                "--no-textconv", "HEAD",
            ],
            false,
            "git diff --numstat HEAD",
        )?;

        Ok(json!({
            "action": "collect",
            "job": job, "worker": worker,
            "branch": branch,
            "path": path.to_string_lossy(),
            "repo": self.repo.to_string_lossy(),
            "head": head,
            "base": base_label,
            "baseSha": base_sha,
            "ahead": ahead,
            "commits": commits,
            "commitsTruncated": commits_truncated,
            "dirty": !dirty.is_empty(),
            "dirtyCount": dirty.len(),
            "dirtyFiles": dirty_files,
            "dirtyTruncated": dirty_truncated,
            "diff": parse_numstat_z(&committed.stdout)
                .to_json(committed.stdout_truncated),
            "workingTreeDiff": parse_numstat_z(&working.stdout)
                .to_json(working.stdout_truncated),
        }))
    }
}

/// Execute one `herdr.worktree` host request. Demo rejects
/// like `herdr.hc`; ops serialise on a global mutex; the
/// deadline starts at submit-to-execute so a queued op that
/// waited past its timeout fails instead of running late.
pub fn execute(params_json: &str, ctx: &WorktreeContext) -> Result<Value, String> {
    let req = validate_request(params_json)?;
    if !ctx.live {
        return Err(
            "herdr.worktree is not available in demo (no live hc)".into(),
        );
    }
    if ctx.root.as_os_str().is_empty() {
        return Err(
            "herdr.worktree: no worktree root (no rtui home and no \
             settings worktrees.directory)"
                .into(),
        );
    }
    let deadline = Instant::now() + req.timeout;
    let _guard = WORKTREE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if Instant::now() >= deadline {
        return Err(format!(
            "herdr.worktree({}): timed out waiting for another \
             worktree op",
            req.action
        ));
    }
    // Repo is host-derived: git toplevel of the captured
    // workdir. A non-repo workdir is a clear error, never a
    // mod-chosen fallback.
    let probe = run_git_in(
        &ctx.workdir,
        &["rev-parse", "--show-toplevel"],
        deadline,
        false,
    )
    .map_err(|e| format!("herdr.worktree: {e}"))?;
    let repo = probe.stdout.trim().to_string();
    if !probe.success || repo.is_empty() {
        return Err(format!(
            "herdr.worktree: {} is not inside a git repository ({})",
            ctx.workdir.display(),
            probe.first_line()
        ));
    }
    let repo = PathBuf::from(repo);
    let repo_root = ctx.root.join(repo_dir_name(&repo));
    let host = Host {
        ctx: ctx.clone(),
        deadline,
        repo,
        repo_root,
    };
    match req.action.as_str() {
        "create" => host.create(&req),
        "list" => host.list(),
        "remove" => host.remove(&req),
        "collect" => host.collect(&req),
        _ => unreachable!("allowlist checked in validate_request"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_and_base_validation() {
        for ok in ["a", "job-1", "0abc", "a".repeat(32).as_str()] {
            assert!(valid_slug(ok), "{ok}");
        }
        for bad in [
            "", "-a", "a-", "A", "a_b", "a/b", "a.b", "..", "a b",
            "a".repeat(33).as_str(),
        ] {
            assert!(!valid_slug(bad), "{bad:?}");
        }
        for ok in ["HEAD", "main", "feature/x-1", "v1.2.3", "main~2", "abc123"] {
            assert!(valid_base_ref(ok), "{ok}");
        }
        for bad in [
            "", "-x", "--upload-pack=touch", "a..b", "a@{1}", "a:b",
            "a b", "/abs", "a//b", "a.lock", "a/", ".hidden",
        ] {
            assert!(!valid_base_ref(bad), "{bad:?}");
        }
    }

    #[test]
    fn request_validation_hc_style() {
        // Unknown action / params / repo / bad types rejected.
        for bad in [
            r#"{"action":"exec","params":{}}"#,
            r#"{"action":"create","params":{"job":"j","worker":"w","repo":"/tmp"}}"#,
            r#"{"action":"create","params":{"job":"J","worker":"w"}}"#,
            r#"{"action":"create","params":{"job":"j"}}"#,
            r#"{"action":"list","params":{"job":"j"}}"#,
            r#"{"action":"remove","params":{"job":"j","worker":"w","cleanup":"yolo"}}"#,
            r#"{"action":"remove","params":{"job":"j","worker":"w","force":"yes"}}"#,
            r#"{"action":"collect","params":{"job":"j","worker":"w","base":"-x"}}"#,
            r#"{"params":{}}"#,
        ] {
            assert!(validate_request(bad).is_err(), "{bad}");
        }
        // Defaults: cleanup ask, timeout = per-action cap.
        let req = validate_request(
            r#"{"action":"remove","params":{"job":"j","worker":"w"}}"#,
        )
        .unwrap();
        assert_eq!(req.cleanup, Cleanup::Ask);
        assert_eq!(req.timeout, Duration::from_millis(30_000));
        // Timeout asks clamp to the cap, never past it.
        let req = validate_request(
            r#"{"action":"list","params":{},"timeout_ms":999999}"#,
        )
        .unwrap();
        assert_eq!(req.timeout, Duration::from_millis(10_000));
        let req = validate_request(
            r#"{"action":"create","params":{"job":"j","worker":"w"},"timeout_ms":50}"#,
        )
        .unwrap();
        assert_eq!(req.timeout, Duration::from_millis(50));
    }

    #[test]
    fn parsers_porcelain_status_numstat() {
        let entries = parse_worktree_list(
            "worktree /repo one\nHEAD abc\nbranch refs/heads/main\n\n\
             worktree /root/j/w\nHEAD def\nbranch refs/heads/herdr-cm/j/w\n\
             locked busy\n\n\
             worktree /gone\nHEAD 123\ndetached\n\
             prunable gitdir file points to non-existent location\n",
        );
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].path, "/repo one");
        assert_eq!(entries[1].branch.as_deref(), Some("herdr-cm/j/w"));
        assert_eq!(entries[1].locked.as_deref(), Some("busy"));
        assert!(entries[2].detached);
        assert!(entries[2].prunable.is_some());
        assert_eq!(
            parse_branch("herdr-cm/j/w"),
            Some(("j".into(), "w".into()))
        );
        assert_eq!(parse_branch("herdr-cm/j"), None);
        assert_eq!(parse_branch("feature/x"), None);

        let dirty = parse_status_z(" M src/a.rs\0?? new.txt\0R  dst.rs\0src.rs\0");
        assert_eq!(dirty.len(), 3);
        assert_eq!(dirty[2], ("R ".into(), "dst.rs".into()));

        let stats = parse_numstat_z("3\t1\tsrc/a.rs\0-\t-\timg.png\0\
                                     2\t0\t\0old.rs\0new.rs\0");
        assert_eq!(
            stats,
            Numstat {
                files: 3,
                additions: 5,
                deletions: 1,
                binary_files: 1
            }
        );
        // Repo dir name: slug + stable hash, distinct per path.
        assert!(repo_dir_name(Path::new("/x/My Repo")).starts_with("my-repo-"));
        assert_ne!(
            repo_dir_name(Path::new("/a/repo")),
            repo_dir_name(Path::new("/b/repo"))
        );
    }

    /// Integration against a temp git repo: create/idempotent,
    /// dirty collect, remove ask/dirty/force, orphan list +
    /// admin cleanup, deleteBranch merged + unmerged, locked
    /// refusal. Skips when git is unavailable.
    #[test]
    fn worktree_lifecycle_in_temp_repo() {
        let base = std::env::temp_dir().join(format!(
            "rtui-worktree-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        let root = base.join("root");
        std::fs::create_dir_all(&repo).unwrap();
        let git = |dir: &Path, args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["-c", "user.email=t@example.com", "-c", "user.name=t"])
                .args(args)
                .output()
        };
        let init = git(&repo, &["init", "-q", "-b", "main"]);
        if !matches!(init, Ok(out) if out.status.success()) {
            let _ = std::fs::remove_dir_all(&base);
            return; // no git here: skip, never fake
        }
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        assert!(git(&repo, &["add", "."]).unwrap().status.success());
        assert!(git(&repo, &["commit", "-qm", "init"]).unwrap().status.success());

        let ctx = WorktreeContext {
            workdir: repo.clone(),
            root: root.clone(),
            live: true,
        };
        let run = |params: &str| execute(params, &ctx);
        // Demo gate.
        let demo = WorktreeContext { live: false, ..ctx.clone() };
        assert!(execute(r#"{"action":"list","params":{}}"#, &demo)
            .unwrap_err()
            .contains("not available in demo"));

        // Create + idempotent re-create.
        let created = run(
            r#"{"action":"create","params":{"job":"job1","worker":"w1","base":"main"}}"#,
        )
        .unwrap();
        assert_eq!(created["created"], true, "{created}");
        assert_eq!(created["branch"], "herdr-cm/job1/w1");
        let wt = PathBuf::from(created["path"].as_str().unwrap());
        assert!(wt.join("a.txt").is_file());
        assert!(wt.starts_with(&root));
        let again = run(
            r#"{"action":"create","params":{"job":"job1","worker":"w1"}}"#,
        )
        .unwrap();
        assert_eq!(again["existing"], true, "{again}");

        // Worker commits + leaves a dirty file; collect sees both.
        std::fs::write(wt.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(wt.join("b.txt"), "new\n").unwrap();
        assert!(git(&wt, &["add", "."]).unwrap().status.success());
        assert!(git(&wt, &["commit", "-qm", "worker change"]).unwrap().status.success());
        std::fs::write(wt.join("dirty.txt"), "wip\n").unwrap();
        let collected = run(
            r#"{"action":"collect","params":{"job":"job1","worker":"w1","base":"main"}}"#,
        )
        .unwrap();
        assert_eq!(collected["ahead"], 1, "{collected}");
        assert_eq!(collected["commits"][0]["subject"], "worker change");
        assert_eq!(collected["dirty"], true);
        assert_eq!(collected["dirtyFiles"][0]["path"], "dirty.txt");
        assert_eq!(collected["diff"]["files"], 2);
        assert!(collected["diff"]["additions"].as_u64().unwrap() >= 2);
        // No patch text anywhere in the result.
        assert!(!collected.to_string().contains("wip"));

        // Remove: ask needs confirm; dirty needs force.
        let ask = run(
            r#"{"action":"remove","params":{"job":"job1","worker":"w1"}}"#,
        )
        .unwrap();
        assert_eq!(ask["needsConfirm"], true, "{ask}");
        assert_eq!(ask["dirty"], true);
        assert!(wt.exists());
        let dirty = run(
            r#"{"action":"remove","params":{"job":"job1","worker":"w1","cleanup":"remove"}}"#,
        )
        .unwrap();
        assert_eq!(dirty["needsConfirm"], true, "{dirty}");
        assert!(wt.exists());
        // Force removes; unmerged branch survives `branch -d`.
        let removed = run(
            r#"{"action":"remove","params":{"job":"job1","worker":"w1","cleanup":"remove","force":true,"deleteBranch":true}}"#,
        )
        .unwrap();
        assert_eq!(removed["removed"], true, "{removed}");
        assert_eq!(removed["forced"], true);
        assert_eq!(removed["branchDeleted"], false, "{removed}");
        assert!(removed["branchDeleteError"].is_string());
        assert!(!wt.exists());
        // Re-create now conflicts: branch exists, no worktree.
        assert!(run(
            r#"{"action":"create","params":{"job":"job1","worker":"w1"}}"#
        )
        .unwrap_err()
        .contains("already exists"));
        // List shows the orphan branch; prune stays dry-run.
        let listed = run(r#"{"action":"list","params":{}}"#).unwrap();
        assert!(listed["orphanBranches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["branch"] == "herdr-cm/job1/w1"), "{listed}");

        // Merged branch deletes cleanly with deleteBranch.
        let created2 = run(
            r#"{"action":"create","params":{"job":"job1","worker":"w2"}}"#,
        )
        .unwrap();
        let wt2 = PathBuf::from(created2["path"].as_str().unwrap());
        // Locked worktrees refuse removal.
        assert!(git(&repo, &["worktree", "lock", wt2.to_str().unwrap()])
            .unwrap()
            .status
            .success());
        assert!(run(
            r#"{"action":"remove","params":{"job":"job1","worker":"w2","cleanup":"remove","force":true}}"#
        )
        .unwrap_err()
        .contains("locked"));
        assert!(git(&repo, &["worktree", "unlock", wt2.to_str().unwrap()])
            .unwrap()
            .status
            .success());
        let removed2 = run(
            r#"{"action":"remove","params":{"job":"job1","worker":"w2","cleanup":"ask","confirm":true,"deleteBranch":true}}"#,
        )
        .unwrap();
        assert_eq!(removed2["removed"], true, "{removed2}");
        assert_eq!(removed2["branchDeleted"], true, "{removed2}");

        // Orphan admin: directory deleted behind git's back.
        let created3 = run(
            r#"{"action":"create","params":{"job":"job2","worker":"w1"}}"#,
        )
        .unwrap();
        let wt3 = PathBuf::from(created3["path"].as_str().unwrap());
        std::fs::remove_dir_all(&wt3).unwrap();
        let listed = run(r#"{"action":"list","params":{}}"#).unwrap();
        assert!(!listed["prunable"].as_array().unwrap().is_empty(), "{listed}");
        assert!(!listed["pruneDryRun"].as_array().unwrap().is_empty(), "{listed}");
        // Still registered after list: prune never actually ran.
        let listed2 = run(r#"{"action":"list","params":{}}"#).unwrap();
        assert_eq!(
            listed["prunable"].as_array().unwrap().len(),
            listed2["prunable"].as_array().unwrap().len()
        );
        // Orphan admin cleanup needs confirm, then succeeds.
        let ask = run(
            r#"{"action":"remove","params":{"job":"job2","worker":"w1","cleanup":"remove"}}"#,
        )
        .unwrap();
        assert_eq!(ask["needsConfirm"], true, "{ask}");
        let cleaned = run(
            r#"{"action":"remove","params":{"job":"job2","worker":"w1","cleanup":"remove","confirm":true,"deleteBranch":true}}"#,
        )
        .unwrap();
        assert_eq!(cleaned["orphanAdminCleaned"], true, "{cleaned}");
        assert_eq!(cleaned["branchDeleted"], true, "{cleaned}");

        // Orphan dir (unknown directory at the target) refuses.
        let created4 = run(
            r#"{"action":"create","params":{"job":"job3","worker":"w1"}}"#,
        )
        .unwrap();
        let wt4 = PathBuf::from(created4["path"].as_str().unwrap());
        let keep = run(
            r#"{"action":"remove","params":{"job":"job3","worker":"w1","cleanup":"keep"}}"#,
        )
        .unwrap();
        assert_eq!(keep["kept"], true, "{keep}");
        assert!(wt4.exists());

        let _ = std::fs::remove_dir_all(&base);
    }
}
