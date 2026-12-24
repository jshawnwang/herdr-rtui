//! Agent detection: known agent program names and
//! process-tree matching that enriches a snapshot.
//!
//! Principle: Input (primary), Agent communication (secondary).
//! Class: identity.
//! Boundary: local process/title evidence only; remote agents are not scanned and unknown programs are never guessed.
//! Stock upstream: works — unknown stays a plain pane.

use crate::hc;
use std::time::Duration;

/// Built-in known agent program names (refs #526/#533).
/// Settings `knownAgents` adds more; detection never
/// guesses beyond these names.
pub(crate) const KNOWN_AGENTS: &[&str] = &[
    "claude", "codex", "opencode", "gemini", "aider", "cursor",
    "copilot", "bronco", "amp", "goose", "crush", "agent",
];

/// Normalize a program token to a matchable basename:
/// strip path, login `-`, script extension, lowercase.
pub(crate) fn agent_program_base(token: &str) -> String {
    let base = token.rsplit('/').next().unwrap_or(token)
        .trim().trim_start_matches('-').to_lowercase();
    for ext in [".js", ".mjs", ".cjs", ".py", ".sh", ".exe"] {
        if let Some(stripped) = base.strip_suffix(ext) {
            return stripped.to_string();
        }
    }
    base
}

/// Does a program basename name a known agent (built-in
/// or `knownAgents`)? Exact, or `<agent>-…` variant.
pub(crate) fn agent_name_matches(base: &str, known: &[String]) -> Option<String> {
    if base.is_empty() {
        return None;
    }
    for a in KNOWN_AGENTS {
        if base == *a || base.starts_with(&format!("{a}-")) {
            return Some(base.to_string());
        }
    }
    for a in known {
        if base == a || base.starts_with(&format!("{a}-")) {
            return Some(base.to_string());
        }
    }
    None
}

/// Agent named by one process cmdline (refs #533), if
/// any. Only argv0, an `env`/runner prefix target, or an
/// interpreter's script argument counts — an agent name
/// appearing as a plain argument (`grep claude`) never
/// matches. Wrapper interpreters (node/python/sh/…)
/// running an agent script match by the script basename.
pub(crate) fn agent_from_cmdline(argv: &[String], known: &[String]) -> Option<String> {
    let mut i = 0;
    // Skip `env [flags] [VAR=value …]` prefixes.
    while argv.get(i).map(|a| agent_program_base(a)).as_deref() == Some("env") {
        i += 1;
        while argv.get(i).is_some_and(|a| {
            a.starts_with('-') || (a.contains('=') && !a.starts_with('/'))
        }) {
            i += 1;
        }
    }
    let argv0 = agent_program_base(argv.get(i)?);
    if let Some(found) = agent_name_matches(&argv0, known) {
        return Some(found);
    }
    const INTERPRETERS: &[&str] = &[
        "node", "deno", "bun", "python", "python3", "sh", "bash",
        "zsh", "tcsh", "csh", "fish", "perl", "ruby",
    ];
    const RUNNERS: &[&str] = &["npx", "bunx", "pnpx"];
    if INTERPRETERS.contains(&argv0.as_str()) || RUNNERS.contains(&argv0.as_str()) {
        // First non-flag argument is the script/package.
        for arg in &argv[i + 1..] {
            if arg.starts_with('-') {
                continue;
            }
            // Package specs may carry @version; compare the
            // name part (scoped @scope/name keeps its name).
            let spec = arg.rsplit('/').next().unwrap_or(arg);
            let spec = spec.split('@').next().unwrap_or(spec);
            return agent_name_matches(&agent_program_base(spec), known);
        }
    }
    None
}

/// One local process: parent pid + comm basename.
#[derive(Debug, Clone)]
pub(crate) struct ProcInfo {
    pub(crate) ppid: u64,
    pub(crate) comm: String,
}

/// Local process table (pid -> info). Linux reads /proc
/// stat files (comm + ppid only; cmdline is read later
/// for descendants only). Other Unix falls back to `ps`.
/// Empty on failure: detection then finds nothing and
/// never guesses.
pub(crate) fn local_process_table() -> std::collections::HashMap<u64, ProcInfo> {
    let mut table = std::collections::HashMap::new();
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(pid) = name.to_str().and_then(|n| n.parse::<u64>().ok())
                else { continue };
                let Ok(stat) = std::fs::read_to_string(entry.path().join("stat"))
                else { continue };
                // stat: pid (comm) state ppid …; comm may
                // contain spaces/parens, so split at last ')'.
                let Some(open) = stat.find('(') else { continue };
                let Some(close) = stat.rfind(')') else { continue };
                let comm = stat[open + 1..close].to_string();
                let mut fields = stat[close + 1..].split_whitespace();
                let _state = fields.next();
                let Some(ppid) = fields.next().and_then(|f| f.parse::<u64>().ok())
                else { continue };
                table.insert(pid, ProcInfo { ppid, comm });
            }
        }
        return table;
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        if let Ok(out) = std::process::Command::new("ps")
            .args(["-axo", "pid=,ppid=,comm="])
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let mut parts = line.split_whitespace();
                let (Some(pid), Some(ppid), Some(comm)) = (
                    parts.next().and_then(|p| p.parse::<u64>().ok()),
                    parts.next().and_then(|p| p.parse::<u64>().ok()),
                    parts.next(),
                ) else { continue };
                table.insert(pid, ProcInfo {
                    ppid,
                    comm: agent_program_base(comm),
                });
            }
        }
        return table;
    }
    #[allow(unreachable_code)]
    table
}

/// Cmdline argv for one pid (Linux /proc; else empty —
/// comm matching still applies on other platforms).
pub(crate) fn process_cmdline(pid: u64) -> Vec<String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) {
            return raw.split(|b| *b == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect();
        }
    }
    let _ = pid;
    Vec::new()
}

/// Known agent in the process subtree rooted at `roots`
/// (refs #533): the root/foreground process itself, or
/// any descendant behind a wrapper (shell/script/node/
/// python/…). Breadth-first, depth- and count-capped.
/// Plain shell and unknown children find nothing.
#[cfg(test)]
pub(crate) fn agent_in_subtree(
    table: &std::collections::HashMap<u64, ProcInfo>,
    roots: &[u64],
    known: &[String],
    cmdline: &dyn Fn(u64) -> Vec<String>,
) -> Option<String> {
    let children = proc_children(table);
    agent_in_subtree_with(table, &children, roots, known, cmdline)
}

/// Parent -> children index over a process table, built
/// once per snapshot enrich (refs #564: rebuilding it per
/// terminal made idle refresh O(terminals x processes)).
pub(crate) fn proc_children(
    table: &std::collections::HashMap<u64, ProcInfo>,
) -> std::collections::HashMap<u64, Vec<u64>> {
    let mut children: std::collections::HashMap<u64, Vec<u64>> =
        std::collections::HashMap::new();
    for (pid, info) in table {
        children.entry(info.ppid).or_default().push(*pid);
    }
    children
}

pub(crate) fn agent_in_subtree_with(
    table: &std::collections::HashMap<u64, ProcInfo>,
    children: &std::collections::HashMap<u64, Vec<u64>>,
    roots: &[u64],
    known: &[String],
    cmdline: &dyn Fn(u64) -> Vec<String>,
) -> Option<String> {
    let mut queue: std::collections::VecDeque<(u64, usize)> =
        roots.iter().map(|r| (*r, 0)).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some((pid, depth)) = queue.pop_front() {
        if !seen.insert(pid) || seen.len() > 512 {
            continue;
        }
        if let Some(info) = table.get(&pid) {
            if let Some(found) =
                agent_name_matches(&agent_program_base(&info.comm), known)
            {
                return Some(found);
            }
        }
        if let Some(found) = agent_from_cmdline(&cmdline(pid), known) {
            return Some(found);
        }
        if depth < 12 {
            if let Some(kids) = children.get(&pid) {
                for kid in kids {
                    queue.push_back((*kid, depth + 1));
                }
            }
        }
    }
    None
}

/// Fill `agent_name` for local panes by walking each
/// pane root/foreground process subtree (refs #533).
/// Remote panes are skipped: their pids are not local,
/// so cross-machine wrapper detection stays UNVERIFIED
/// rather than guessed.
pub(crate) fn enrich_agent_detection(snap: &mut hc::Snapshot, known: &[String]) {
    if !snap.live {
        return;
    }
    let roots: Vec<(usize, Vec<u64>)> = snap.terminals.iter().enumerate()
        .filter(|(_, t)| {
            t.machine.as_deref().is_none_or(|m| m == "local")
                && !t.address.contains('/')
        })
        .filter_map(|(i, t)| {
            let mut pids = Vec::new();
            if let Some(pid) = t.root_pid { pids.push(pid); }
            if let Some(pid) = t.foreground_pid {
                if !pids.contains(&pid) { pids.push(pid); }
            }
            (!pids.is_empty()).then_some((i, pids))
        })
        .collect();
    if roots.is_empty() {
        return;
    }
    // Cache per (root, foreground) pid pair for 1 s
    // (refs #564): idle foreground events re-snapshot
    // ~2/s, and each enrich walked /proc + every pane
    // subtree. A new foreground pid (agent launched from
    // the shell) is a new key, detected at once; an agent
    // appearing under a running wrapper is picked up
    // within the TTL. knownAgents changes clear it.
    type AgentCache = std::collections::HashMap<
        (u64, u64),
        (std::time::Instant, Option<String>),
    >;
    static CACHE: std::sync::Mutex<Option<(Vec<String>, AgentCache)>> =
        std::sync::Mutex::new(None);
    const TTL: Duration = Duration::from_secs(1);
    let now = std::time::Instant::now();
    let mut misses: Vec<(usize, Vec<u64>, (u64, u64))> = Vec::new();
    if let Ok(mut guard) = CACHE.lock() {
        let (cached_known, cache) =
            guard.get_or_insert_with(|| (known.to_vec(), AgentCache::new()));
        if cached_known != known {
            *cached_known = known.to_vec();
            cache.clear();
        }
        if cache.len() > 1024 {
            cache.retain(|_, (at, _)| now.duration_since(*at) < TTL);
        }
        for (i, pids) in &roots {
            let key = (
                pids.first().copied().unwrap_or(0),
                pids.get(1).copied().unwrap_or(0),
            );
            match cache.get(&key) {
                Some((at, found)) if now.duration_since(*at) < TTL => {
                    snap.terminals[*i].agent_name = found.clone();
                }
                _ => misses.push((*i, pids.clone(), key)),
            }
        }
    } else {
        misses = roots
            .iter()
            .map(|(i, pids)| {
                (
                    *i,
                    pids.clone(),
                    (
                        pids.first().copied().unwrap_or(0),
                        pids.get(1).copied().unwrap_or(0),
                    ),
                )
            })
            .collect();
    }
    if misses.is_empty() {
        return;
    }
    // Process table cached 900 ms (refs #566 reopen):
    // reading /proc for every process cost ~7 ms per
    // snapshot refresh at 80 panes; agent detection
    // already tolerates its 1 s result TTL.
    let table = {
        type TableCache = Option<(
            std::time::Instant,
            std::collections::HashMap<u64, ProcInfo>,
        )>;
        static TABLE: std::sync::Mutex<TableCache> =
            std::sync::Mutex::new(None);
        let now = std::time::Instant::now();
        let hit = TABLE.lock().ok().and_then(|guard| {
            guard.as_ref().and_then(|(at, table)| {
                (now.duration_since(*at) < Duration::from_millis(900))
                    .then(|| table.clone())
            })
        });
        match hit {
            Some(table) => table,
            None => {
                let table = local_process_table();
                if let Ok(mut guard) = TABLE.lock() {
                    *guard = Some((now, table.clone()));
                }
                table
            }
        }
    };
    if table.is_empty() {
        return;
    }
    let children = proc_children(&table);
    let mut found_now: Vec<((u64, u64), Option<String>)> = Vec::new();
    for (i, pids, key) in misses {
        let found = agent_in_subtree_with(
            &table,
            &children,
            &pids,
            known,
            &process_cmdline,
        );
        snap.terminals[i].agent_name = found.clone();
        found_now.push((key, found));
    }
    if let Ok(mut guard) = CACHE.lock() {
        if let Some((_, cache)) = guard.as_mut() {
            for (key, found) in found_now {
                cache.insert(key, (now, found));
            }
        }
    }
}
