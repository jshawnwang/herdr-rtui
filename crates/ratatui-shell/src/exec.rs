//! `herdr.exec(command, args?, options?)` host op (refs #353):
//! the upstream herdr-app binding, matched to the generated
//! `herdr.d.ts` shape —
//! `exec(command: string, args?: string[], options?: {cwd?,
//! on?, timeout?}): Promise<{code, stdout, stderr}>`, running
//! with the user's real environment, 8 MiB output, `timeout`
//! in milliseconds (default 30_000, capped at 600_000),
//! rejecting when it cannot start.
//!
//! Trust model, stated plainly: an installed mod is trusted
//! code (upstream's model, #119). Once `exec` exists,
//! env-scrubbing or cwd-pinning would be theatre — a mod can
//! run `sh -c …` itself — so the child inherits the real
//! environment and `options.cwd` is honoured as given. The
//! bounds that remain are about accidents, not adversaries:
//! argv only (the host never shell-interpolates; metachars
//! are literal args), type/count/length validation, stdin
//! closed, timeout kill, output cap, a small concurrency
//! cap, and clear rejection in demo/`--snapshot`/`--check`
//! (divergence: upstream `herdr-app check` runs `init()` for
//! real, exec included; rtui check/snapshot stay side-effect
//! free and deterministic). `options.on` (run on another
//! machine through herdr-core) is rejected in v1: its params
//! are unverified here (#71). `child_process` stays
//! unsupported; this binding is the supported route.
//!
//! Result divergences from upstream, both additive/honest:
//! an extra `truncated: boolean` field (upstream mods ignore
//! it), and a signal-killed process reports `code` as
//! `128 + signal` (shell convention) since `ExecResult.code`
//! is a plain number upstream.

use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Upstream output cap: 8 MiB. Applied per stream (stdout
/// and stderr each); excess is drained and discarded so the
/// process finishes naturally, and `truncated` says so.
pub const OUTPUT_CAP: usize = 8 * 1024 * 1024;
/// Upstream timeout default / cap (milliseconds).
pub const TIMEOUT_DEFAULT_MS: u64 = 30_000;
pub const TIMEOUT_CAP_MS: u64 = 600_000;
/// At most this many exec children at once, process-wide.
/// The host dispatcher has 8 workers; capping exec at 4
/// keeps half of them free for `hc`/`worktree`/`llmComplete`
/// even when mods park long-running commands. Excess
/// rejects immediately, never queues.
pub const MAX_CONCURRENT: usize = 4;

const MAX_ARGS: usize = 256;
const MAX_COMMAND_LEN: usize = 4096;
const MAX_ARG_LEN: usize = 16_384;
const MAX_ARGV_BYTES: usize = 128 * 1024;
const MAX_CWD_LEN: usize = 4096;

/// Host-derived context for one exec request. Nothing here
/// comes from the mod.
#[derive(Debug, Clone)]
pub struct ExecContext {
    /// Default cwd: selected terminal's cwd captured at
    /// submit, else the process cwd (same capture the
    /// worktree op uses). A relative `options.cwd` resolves
    /// against this.
    pub workdir: PathBuf,
    /// Live hc only, like `herdr.hc`: demo rejects clearly
    /// and never spawns.
    pub live: bool,
}

#[derive(Debug, Clone)]
struct Request {
    command: String,
    args: Vec<String>,
    cwd: Option<String>,
    timeout: Duration,
}

/// Counting semaphore on an atomic: `acquire` returns a
/// guard or `None` at the cap (reject, never queue).
struct Slots {
    used: AtomicUsize,
    max: usize,
}

struct SlotGuard<'a>(&'a Slots);

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        self.0.used.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Slots {
    const fn new(max: usize) -> Self {
        Slots { used: AtomicUsize::new(0), max }
    }
    fn acquire(&self) -> Option<SlotGuard<'_>> {
        let mut cur = self.used.load(Ordering::SeqCst);
        loop {
            if cur >= self.max {
                return None;
            }
            match self.used.compare_exchange_weak(
                cur,
                cur + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return Some(SlotGuard(self)),
                Err(next) => cur = next,
            }
        }
    }
}

static EXEC_SLOTS: Slots = Slots::new(MAX_CONCURRENT);

fn check_str(what: &str, s: &str, max: usize) -> Result<(), String> {
    if s.len() > max {
        return Err(format!(
            "herdr.exec: {what} over {max} chars"
        ));
    }
    if s.contains('\0') {
        return Err(format!("herdr.exec: {what} contains NUL"));
    }
    Ok(())
}

/// Validate the request envelope the JS binding sends:
/// `{command, args, options}` with typed fields and unknown
/// keys rejected (never forwarded on a guess). The JS side
/// validates too; this is the authoritative check.
fn validate_request(params_json: &str) -> Result<Request, String> {
    let v: Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.exec: bad request params: {e}"))?;
    let obj = v
        .as_object()
        .ok_or("herdr.exec: request must be an object")?;
    for key in obj.keys() {
        if !["command", "args", "options"].contains(&key.as_str()) {
            return Err(format!(
                "herdr.exec: unknown field {key:?} rejected"
            ));
        }
    }
    let command = obj
        .get("command")
        .and_then(|c| c.as_str())
        .ok_or("herdr.exec(command, args?, options?): command must be a string")?
        .to_string();
    if command.is_empty() {
        return Err("herdr.exec: command must not be empty".into());
    }
    check_str("command", &command, MAX_COMMAND_LEN)?;
    let mut args = Vec::new();
    if let Some(raw) = obj.get("args") {
        if !raw.is_null() {
            let arr = raw.as_array().ok_or(
                "herdr.exec: args must be an array of strings",
            )?;
            if arr.len() > MAX_ARGS {
                return Err(format!(
                    "herdr.exec: args over {MAX_ARGS} entries"
                ));
            }
            let mut total = command.len();
            for arg in arr {
                let arg = arg.as_str().ok_or(
                    "herdr.exec: args must be an array of strings",
                )?;
                check_str("arg", arg, MAX_ARG_LEN)?;
                total += arg.len();
                if total > MAX_ARGV_BYTES {
                    return Err(format!(
                        "herdr.exec: command + args over {MAX_ARGV_BYTES} bytes"
                    ));
                }
                args.push(arg.to_string());
            }
        }
    }
    let mut cwd = None;
    let mut timeout = Duration::from_millis(TIMEOUT_DEFAULT_MS);
    if let Some(opts) = obj.get("options") {
        if !opts.is_null() {
            let opts = opts.as_object().ok_or(
                "herdr.exec: options must be an object",
            )?;
            for key in opts.keys() {
                if !["cwd", "on", "timeout"].contains(&key.as_str()) {
                    return Err(format!(
                        "herdr.exec: unknown option {key:?} rejected \
                         (allowed: cwd, on, timeout)"
                    ));
                }
            }
            // `on` runs on another machine through herdr-core
            // upstream; unverified here, rejected clearly
            // rather than invented (#71).
            if let Some(on) = opts.get("on") {
                if !on.is_null() {
                    return Err(
                        "herdr.exec: options.on (run on another machine) \
                         is not supported in herdr-rtui yet — its \
                         herdr-core params are unverified (#71)"
                            .into(),
                    );
                }
            }
            if let Some(raw) = opts.get("cwd") {
                if !raw.is_null() {
                    let raw = raw.as_str().ok_or(
                        "herdr.exec: options.cwd must be a string",
                    )?;
                    if raw.is_empty() {
                        return Err(
                            "herdr.exec: options.cwd must not be empty"
                                .into(),
                        );
                    }
                    check_str("options.cwd", raw, MAX_CWD_LEN)?;
                    cwd = Some(raw.to_string());
                }
            }
            if let Some(raw) = opts.get("timeout") {
                if !raw.is_null() {
                    let ms = raw.as_f64().ok_or(
                        "herdr.exec: options.timeout must be a number \
                         of milliseconds",
                    )?;
                    if !ms.is_finite() || ms <= 0.0 {
                        return Err(
                            "herdr.exec: options.timeout must be a \
                             positive number of milliseconds"
                                .into(),
                        );
                    }
                    // Upstream: capped at 600_000. Over-cap
                    // clamps (like hc timeoutMs), never
                    // honoured past the cap.
                    timeout = Duration::from_millis(
                        (ms.floor() as u64).clamp(1, TIMEOUT_CAP_MS),
                    );
                }
            }
        }
    }
    Ok(Request { command, args, cwd, timeout })
}

/// Resolve the effective cwd: explicit `options.cwd` as
/// given (relative resolves against the default workdir),
/// else the default workdir. A folder that does not exist
/// rejects before spawn, per upstream ("no such folder").
fn resolve_cwd(req: &Request, ctx: &ExecContext) -> Result<PathBuf, String> {
    let dir = match &req.cwd {
        Some(cwd) => {
            let p = Path::new(cwd);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                ctx.workdir.join(p)
            }
        }
        None => ctx.workdir.clone(),
    };
    if !dir.is_dir() {
        return Err(format!(
            "herdr.exec: no such folder: {}",
            dir.display()
        ));
    }
    Ok(dir)
}

/// Drain one pipe on a thread, storing at most `cap` bytes;
/// excess is discarded (the child never blocks on a full
/// pipe) and reported via the truncated flag.
fn drain(
    pipe: Option<Box<dyn Read + Send>>,
    cap: usize,
) -> std::thread::JoinHandle<(Vec<u8>, bool)> {
    std::thread::spawn(move || {
        let mut stored = Vec::new();
        let mut truncated = false;
        if let Some(mut pipe) = pipe {
            let mut buf = [0u8; 8192];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let room = cap.saturating_sub(stored.len());
                        if room > 0 {
                            stored.extend_from_slice(&buf[..n.min(room)]);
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
}

/// Kill the child and, on Unix, its whole process group
/// (the child is spawned as group leader), so a timed-out
/// `sh -c 'sleep … & wait'` does not leave grandchildren
/// running. Non-Unix kills the child only.
fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        let pid = child.id() as libc::pid_t;
        // Negative pid = process group. ESRCH (already gone)
        // is fine; fall through to the direct kill + wait.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn run(req: &Request, cwd: &Path, cap: usize) -> Result<Value, String> {
    let mut cmd = Command::new(&req.command);
    cmd.args(&req.args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Real user environment inherited as-is (upstream
    // semantics; see module doc). No env clearing/scrubbing.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "herdr.exec: cannot start {:?}: {e}",
            req.command
        )
    })?;
    let out_reader = drain(
        child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        cap,
    );
    let err_reader = drain(
        child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        cap,
    );
    let deadline = Instant::now() + req.timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() >= deadline => {
                kill_tree(&mut child);
                let _ = out_reader.join();
                let _ = err_reader.join();
                return Err(format!(
                    "herdr.exec: {:?} timed out after {} ms (killed)",
                    req.command,
                    req.timeout.as_millis()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => {
                kill_tree(&mut child);
                let _ = out_reader.join();
                let _ = err_reader.join();
                return Err(format!(
                    "herdr.exec: waiting on {:?} failed: {e}",
                    req.command
                ));
            }
        }
    };
    let (out, out_truncated) = out_reader.join().unwrap_or_default();
    let (err, err_truncated) = err_reader.join().unwrap_or_default();
    let code = match status.code() {
        Some(code) => code,
        None => {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                status.signal().map(|s| 128 + s).unwrap_or(-1)
            }
            #[cfg(not(unix))]
            {
                -1
            }
        }
    };
    // Non-zero exits resolve with the code (upstream);
    // only cannot-start / timeout / validation reject.
    Ok(json!({
        "code": code,
        "stdout": String::from_utf8_lossy(&out),
        "stderr": String::from_utf8_lossy(&err),
        "truncated": out_truncated || err_truncated,
    }))
}

/// Upstream `herdr.hc(args[])` (refs #417, pure B): exec
/// the discovered hc binary exactly like herdr-app
/// `src/mods.rs` `run_blocking("hc", …)` — cwd = user
/// home, 30 s limit, stdin closed, environment inherited,
/// 8 MiB per stream with excess drained and dropped
/// (silently truncated, no extra field), nonzero exit
/// resolves as `code` (signal death is -1 upstream),
/// rejects only on spawn failure ("cannot run hc: …")
/// or timeout ("hc took longer than 30 s and was
/// stopped", child killed — never its process group:
/// terminals hc started belong to the core). Every
/// command/flag passes through untouched.
///
/// rtui host plumbing, documented divergence: `program`
/// is the binary rtui's own discovery resolved
/// (hc_path/$HC_BIN/core/PATH/…; upstream core_bin::path
/// + PATH prepend, mirrored here by prepending the
/// binary's folder to the child's PATH), and when rtui
/// is connected to a known socket the child gets
/// `HC_SOCKET` for that exact core (upstream inherits
/// the environment only; rtui may be on a non-default
/// session/socket the environment does not name).
pub fn execute_hc(
    program: &Path,
    args: &[String],
    home: &Path,
    socket: Option<&Path>,
) -> Result<Value, String> {
    execute_hc_with_limit(
        program,
        args,
        home,
        socket,
        Duration::from_millis(TIMEOUT_DEFAULT_MS),
    )
}

fn execute_hc_with_limit(
    program: &Path,
    args: &[String],
    home: &Path,
    socket: Option<&Path>,
    limit: Duration,
) -> Result<Value, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(socket) = socket {
        cmd.env("HC_SOCKET", socket);
    }
    if let Some(dir) = program.parent().filter(|d| d.is_absolute()) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![dir.to_path_buf()];
        dirs.extend(std::env::split_paths(&path));
        if let Ok(joined) = std::env::join_paths(dirs) {
            cmd.env("PATH", joined);
        }
    }
    // Upstream detached_command: own session on Unix so a
    // captured command cannot stop the host's process
    // group (e.g. /dev/tty opens).
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is async-signal-safe, child only.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot run hc: {e}"))?;
    let out_reader = drain(
        child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        OUTPUT_CAP,
    );
    let err_reader = drain(
        child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        OUTPUT_CAP,
    );
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_reader.join();
                let _ = err_reader.join();
                return Err(format!(
                    "hc took longer than {} s and was stopped",
                    limit.as_secs_f64()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    };
    let (out, _) = out_reader.join().unwrap_or_default();
    let (err, _) = err_reader.join().unwrap_or_default();
    Ok(json!({
        "code": status.code().unwrap_or(-1),
        "stdout": String::from_utf8_lossy(&out),
        "stderr": String::from_utf8_lossy(&err),
    }))
}

/// Execute one `herdr.exec` host request. Demo rejects
/// clearly and never spawns; nothing is faked.
pub fn execute(params_json: &str, ctx: &ExecContext) -> Result<Value, String> {
    if !ctx.live {
        return Err(
            "herdr.exec is not available in demo (no live hc)".into(),
        );
    }
    let req = validate_request(params_json)?;
    let cwd = resolve_cwd(&req, ctx)?;
    let _slot = EXEC_SLOTS.acquire().ok_or_else(|| {
        format!(
            "herdr.exec: too many exec calls running at once \
             (max {MAX_CONCURRENT}) — retry when one finishes"
        )
    })?;
    run(&req, &cwd, OUTPUT_CAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> ExecContext {
        ExecContext {
            workdir: std::env::temp_dir(),
            live: true,
        }
    }

    fn exec_json(v: Value) -> Result<Value, String> {
        execute(&v.to_string(), &ctx())
    }

    #[test]
    fn caps_match_upstream() {
        assert_eq!(OUTPUT_CAP, 8 * 1024 * 1024);
        assert_eq!(TIMEOUT_DEFAULT_MS, 30_000);
        assert_eq!(TIMEOUT_CAP_MS, 600_000);
    }

    #[cfg(unix)]
    #[test]
    fn argv_echo_and_metachars_are_literal() {
        // No shell: metachars reach echo as literal argv.
        let r = exec_json(json!({
            "command": "echo",
            "args": ["a; rm -rf /", "$(whoami)", "*", "x|y", "a b"],
        }))
        .unwrap();
        assert_eq!(r["code"], 0);
        assert_eq!(
            r["stdout"].as_str().unwrap().trim_end(),
            "a; rm -rf / $(whoami) * x|y a b"
        );
        assert_eq!(r["truncated"], false);
    }

    #[cfg(unix)]
    #[test]
    fn nonzero_exit_resolves_with_code_and_streams() {
        let r = exec_json(json!({
            "command": "sh",
            "args": ["-c", "echo out; echo err >&2; exit 3"],
        }))
        .unwrap();
        assert_eq!(r["code"], 3);
        assert_eq!(r["stdout"], "out\n");
        assert_eq!(r["stderr"], "err\n");
    }

    #[test]
    fn spawn_failure_rejects() {
        let e = exec_json(json!({
            "command": "herdr-rtui-no-such-program-353",
            "args": [],
        }))
        .unwrap_err();
        assert!(e.contains("cannot start"), "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn stdin_is_closed() {
        // cat with stdin /dev/null exits at once, code 0,
        // instead of waiting for input until the timeout.
        let r = exec_json(json!({
            "command": "cat",
            "args": [],
            "options": {"timeout": 5000},
        }))
        .unwrap();
        assert_eq!(r["code"], 0);
        assert_eq!(r["stdout"], "");
    }

    #[cfg(unix)]
    #[test]
    fn real_environment_is_inherited() {
        // Presence/shape only — never assert on values.
        let r = exec_json(json!({
            "command": "sh",
            "args": ["-c", "echo \"path=${PATH:+set} home=${HOME:+set}\""],
        }))
        .unwrap();
        let out = r["stdout"].as_str().unwrap();
        assert!(out.contains("path=set"), "{out}");
        if std::env::var_os("HOME").is_some() {
            assert!(out.contains("home=set"), "{out}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn timeout_kills_and_rejects() {
        let start = Instant::now();
        let e = exec_json(json!({
            "command": "sh",
            "args": ["-c", "sleep 30"],
            "options": {"timeout": 150},
        }))
        .unwrap_err();
        assert!(e.contains("timed out"), "{e}");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn timeout_kills_whole_process_group() {
        // Background grandchild must die with the group,
        // not outlive the timeout as an orphan sleep.
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-exec-group-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pid_file = dir.join("pid");
        let script = format!(
            "sleep 30 & echo $! > {}; wait",
            pid_file.display()
        );
        let e = exec_json(json!({
            "command": "sh",
            "args": ["-c", script],
            "options": {"timeout": 500},
        }))
        .unwrap_err();
        assert!(e.contains("timed out"), "{e}");
        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // Dead = gone, or zombie awaiting reap (container
        // init may not reap orphans; /proc entry lingers).
        let alive = |pid: i32| {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .map(|s| {
                    s.rsplit_once(") ")
                        .map(|(_, rest)| !rest.starts_with('Z'))
                        .unwrap_or(true)
                })
                .unwrap_or(false)
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while alive(pid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            !alive(pid),
            "grandchild {pid} survived the timeout kill"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn output_cap_truncates_and_flags() {
        // Small injected cap: the drain logic is the same
        // code path as the 8 MiB production cap.
        let req = validate_request(
            &json!({
                "command": "sh",
                "args": ["-c", "yes x | head -c 5000; yes y | head -c 5000 >&2"],
            })
            .to_string(),
        )
        .unwrap();
        let r = run(&req, &std::env::temp_dir(), 1024).unwrap();
        assert_eq!(r["code"], 0);
        assert_eq!(r["stdout"].as_str().unwrap().len(), 1024);
        assert_eq!(r["stderr"].as_str().unwrap().len(), 1024);
        assert_eq!(r["truncated"], true);
    }

    #[cfg(unix)]
    #[test]
    fn cwd_honoured_relative_and_missing_rejects() {
        let base = std::env::temp_dir().join(format!(
            "herdr-rtui-exec-cwd-{}",
            std::process::id()
        ));
        let sub = base.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let ctx = ExecContext { workdir: base.clone(), live: true };
        // Default cwd = context workdir.
        let r = execute(
            &json!({"command": "pwd", "args": []}).to_string(),
            &ctx,
        )
        .unwrap();
        assert_eq!(
            std::fs::canonicalize(r["stdout"].as_str().unwrap().trim())
                .unwrap(),
            std::fs::canonicalize(&base).unwrap()
        );
        // Relative options.cwd resolves against the default.
        let r = execute(
            &json!({
                "command": "pwd", "args": [],
                "options": {"cwd": "sub"},
            })
            .to_string(),
            &ctx,
        )
        .unwrap();
        assert_eq!(
            std::fs::canonicalize(r["stdout"].as_str().unwrap().trim())
                .unwrap(),
            std::fs::canonicalize(&sub).unwrap()
        );
        // Absolute cwd honoured as given, even outside the
        // workdir (trusted-mod model; no root pinning).
        let r = execute(
            &json!({
                "command": "pwd", "args": [],
                "options": {"cwd": "/"},
            })
            .to_string(),
            &ctx,
        )
        .unwrap();
        assert_eq!(r["stdout"].as_str().unwrap().trim(), "/");
        // Missing folder rejects before spawn.
        let e = execute(
            &json!({
                "command": "pwd", "args": [],
                "options": {"cwd": "no-such-folder-353"},
            })
            .to_string(),
            &ctx,
        )
        .unwrap_err();
        assert!(e.contains("no such folder"), "{e}");
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn bad_args_and_options_reject() {
        for (v, needle) in [
            (json!({"command": 3}), "command must be a string"),
            (json!({"command": ""}), "must not be empty"),
            (json!({"command": "echo", "args": "x"}), "array of strings"),
            (json!({"command": "echo", "args": [1]}), "array of strings"),
            (
                json!({"command": "echo", "args": ["a\u{0}b"]}),
                "contains NUL",
            ),
            (
                json!({"command": "echo", "args": vec!["x"; MAX_ARGS + 1]}),
                "over 256 entries",
            ),
            (
                json!({"command": "echo", "options": {"on": "box"}}),
                "options.on",
            ),
            (
                json!({"command": "echo", "options": {"timeout": 0}}),
                "positive number",
            ),
            (
                json!({"command": "echo", "options": {"timeout": -5}}),
                "positive number",
            ),
            (
                json!({"command": "echo", "options": {"timeout": "5"}}),
                "must be a number",
            ),
            (
                json!({"command": "echo", "options": {"shell": true}}),
                "unknown option",
            ),
            (
                json!({"command": "echo", "env": {}}),
                "unknown field",
            ),
            (
                json!({"command": "echo", "options": {"cwd": 3}}),
                "options.cwd must be a string",
            ),
        ] {
            let e = exec_json(v).unwrap_err();
            assert!(e.contains(needle), "{e} should contain {needle:?}");
        }
        // on: null is the upstream default and is accepted.
        let req = validate_request(
            &json!({"command": "echo", "options": {"on": null}})
                .to_string(),
        )
        .unwrap();
        assert_eq!(req.timeout, Duration::from_millis(30_000));
        // Over-cap timeout clamps to 600 s, fractional floors.
        let req = validate_request(
            &json!({"command": "echo", "options": {"timeout": 99999999}})
                .to_string(),
        )
        .unwrap();
        assert_eq!(req.timeout, Duration::from_millis(600_000));
        let req = validate_request(
            &json!({"command": "echo", "options": {"timeout": 1500.9}})
                .to_string(),
        )
        .unwrap();
        assert_eq!(req.timeout, Duration::from_millis(1500));
    }

    #[test]
    fn demo_rejects_and_never_spawns() {
        let demo = ExecContext {
            workdir: std::env::temp_dir(),
            live: false,
        };
        let e = execute(
            &json!({"command": "echo", "args": ["hi"]}).to_string(),
            &demo,
        )
        .unwrap_err();
        assert!(e.contains("not available in demo"), "{e}");
    }

    #[test]
    fn concurrency_slots_reject_at_cap() {
        let slots = Slots::new(2);
        let a = slots.acquire().unwrap();
        let _b = slots.acquire().unwrap();
        assert!(slots.acquire().is_none(), "at cap rejects");
        drop(a);
        assert!(slots.acquire().is_some(), "freed slot reusable");
    }

    #[cfg(unix)]
    #[test]
    fn signal_death_reports_128_plus_signal() {
        let r = exec_json(json!({
            "command": "sh",
            "args": ["-c", "kill -TERM $$"],
        }))
        .unwrap();
        assert_eq!(r["code"], 128 + 15);
    }

    #[cfg(unix)]
    #[test]
    fn hc_argv_pure_b_semantics() {
        // Pure B (#417): cwd=home, HC_SOCKET for the exact
        // core, nonzero resolves, exact ExecResult shape
        // (no truncated field), signal death is -1.
        let home = std::env::temp_dir();
        let r = execute_hc(
            Path::new("sh"),
            &["-c".into(), "pwd; echo sock=$HC_SOCKET; echo err >&2; exit 3".into()],
            &home,
            Some(Path::new("/tmp/core.sock")),
        )
        .unwrap();
        assert_eq!(r["code"], 3);
        assert!(r["stdout"].as_str().unwrap().contains("sock=/tmp/core.sock"), "{r}");
        assert_eq!(r["stderr"], "err\n");
        assert!(r.get("truncated").is_none(), "{r}");
        let r = execute_hc(
            Path::new("sh"),
            &["-c".into(), "kill -TERM $$".into()],
            &home,
            None,
        )
        .unwrap();
        assert_eq!(r["code"], -1);
        // Spawn failure + timeout reject, upstream wording.
        let e = execute_hc(
            Path::new("herdr-rtui-no-such-hc-417"),
            &[],
            &home,
            None,
        )
        .unwrap_err();
        assert!(e.starts_with("cannot run hc: "), "{e}");
        let e = execute_hc_with_limit(
            Path::new("sh"),
            &["-c".into(), "sleep 5".into()],
            &home,
            None,
            Duration::from_millis(50),
        )
        .unwrap_err();
        assert!(e.contains("took longer than"), "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn hc_argv_output_truncates_silently_at_8mib() {
        let home = std::env::temp_dir();
        let r = execute_hc(
            Path::new("sh"),
            &["-c".into(), "head -c 9000000 /dev/zero | tr '\\0' x".into()],
            &home,
            None,
        )
        .unwrap();
        assert_eq!(r["code"], 0);
        assert_eq!(r["stdout"].as_str().unwrap().len(), OUTPUT_CAP);
        assert!(r.get("truncated").is_none());
    }
}
