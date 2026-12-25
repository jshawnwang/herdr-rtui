//! Ask / command line: `?` ask line, `/` agent-action
//! command picker, `@` grouped picker, chips and verb
//! dispatch. The `/config` panel (refs #636) lives here too.
//!
//! Principle: Input (primary), Agent communication (secondary).
//! Class: identity.
//! Boundary: ?ask never takes over, /commands and @ addressing resolve before Enter; unknown or ambiguous @ sends nothing.
//! Stock upstream: works locally; agent delivery needs a live hc/agent and says so.

use crate::draw::ellipsize_middle;
use crate::{config, hc, App, RenameReturn, Block, Borders, Clear, FocusPane, Frame, InputMode, Line, Modifier, Paragraph, PathBuf, Span, Style, agent_marker, agent_name_matches, agent_program_base, color, display_width, ellipsize, help_lines, local_home, machine_nodes, pane_short_id, pane_title_name, terminal_dir, terminal_git, terminal_space_id};

/// Ask/commands line (refs #526): in COMMAND, `?` asks an
/// agent (answer only, never takeover), `/` opens the
/// agent-action commands picker (Agent group first, rtui
/// second; `:` is free). `@` opens an inline grouped picker
/// (Files/Agents/Spaces/Panes/Machines); picking inserts a
/// chip token and records its identity, so Enter can
/// validate every `@` instead of guessing. File chips are
/// path references only — no content is read or uploaded
/// in this slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskKind {
    Ask,
    Command,
}

impl AskKind {
    pub(crate) fn sigil(self) -> char {
        match self {
            AskKind::Ask => '?',
            AskKind::Command => '/',
        }
    }
    pub(crate) fn thing(self) -> &'static str {
        match self {
            AskKind::Ask => "ask",
            AskKind::Command => "commands",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskChipKind {
    File,
    Agent,
    Space,
    Pane,
    Machine,
    VerbAgent,
    VerbRtui,
}

impl AskChipKind {
    fn group(self) -> &'static str {
        match self {
            AskChipKind::File => "Files",
            AskChipKind::Agent => "Agents",
            AskChipKind::Space => "Spaces",
            AskChipKind::Pane => "Panes",
            AskChipKind::Machine => "Machines",
            AskChipKind::VerbAgent => "Agent",
            AskChipKind::VerbRtui => "rtui",
        }
    }
    fn label(self) -> &'static str {
        match self {
            AskChipKind::File => "file",
            AskChipKind::Agent => "agent",
            AskChipKind::Space => "space",
            AskChipKind::Pane => "pane",
            AskChipKind::Machine => "machine",
            AskChipKind::VerbAgent => "agent action",
            AskChipKind::VerbRtui => "rtui",
        }
    }
}

/// One picked `@` reference. `token` is the exact text in
/// the line (`@claude`, `@src/main.rs`); `identity` is the
/// compact chip shown before Enter (`claude · agent ·
/// herdr-rtui`, `main.rs · file · herdr-rtui`); `target`
/// is the terminal address for agent/pane chips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskChip {
    pub(crate) kind: AskChipKind,
    pub(crate) token: String,
    pub(crate) identity: String,
    pub(crate) target: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct AskLine {
    pub(crate) kind: AskKind,
    pub(crate) text: String,
    /// Cursor in chars.
    pub(crate) cursor: usize,
    pub(crate) chips: Vec<AskChip>,
    pub(crate) picker_sel: usize,
    pub(crate) picker_dismissed: bool,
    pub(crate) picker_cache: Vec<AskChip>,
    pub(crate) picker_query: Option<String>,
    pub(crate) history_idx: Option<usize>,
    pub(crate) history_draft: String,
    return_focus: FocusPane,
    return_selected: usize,
    return_mode: InputMode,
}

impl AskLine {
    pub(crate) fn new(
        kind: AskKind,
        return_focus: FocusPane,
        return_selected: usize,
        return_mode: InputMode,
    ) -> Self {
        AskLine {
            kind,
            text: String::new(),
            cursor: 0,
            chips: Vec::new(),
            picker_sel: 0,
            picker_dismissed: false,
            picker_cache: Vec::new(),
            picker_query: None,
            history_idx: None,
            history_draft: String::new(),
            return_focus,
            return_selected,
            return_mode,
        }
    }
    pub(crate) fn insert(&mut self, c: char) {
        if self.text.chars().count() >= 512 || c.is_control() {
            return;
        }
        let mut chars: Vec<char> = self.text.chars().collect();
        chars.insert(self.cursor.min(chars.len()), c);
        self.cursor += 1;
        self.text = chars.into_iter().collect();
        self.picker_dismissed = false;
        self.picker_sel = 0;
        self.history_idx = None;
    }
    pub(crate) fn insert_str(&mut self, s: &str) {
        for c in s.chars() {
            if c == '\n' || c == '\r' || c == '\t' {
                self.insert(' ');
            } else {
                self.insert(c);
            }
        }
    }
    pub(crate) fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let mut chars: Vec<char> = self.text.chars().collect();
        chars.remove(self.cursor - 1);
        self.cursor -= 1;
        self.text = chars.into_iter().collect();
        self.picker_dismissed = false;
        self.picker_sel = 0;
        self.history_idx = None;
    }
    pub(crate) fn delete(&mut self) {
        let mut chars: Vec<char> = self.text.chars().collect();
        if self.cursor < chars.len() {
            chars.remove(self.cursor);
            self.text = chars.into_iter().collect();
            self.picker_dismissed = false;
            self.picker_sel = 0;
        }
    }
    /// The `@token` ending at the cursor, as (start char
    /// index, token incl `@`). A token starts at line
    /// start or after whitespace.
    pub(crate) fn at_token(&self) -> Option<(usize, String)> {
        let chars: Vec<char> = self.text.chars().collect();
        let cur = self.cursor.min(chars.len());
        let mut start = cur;
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        if start < cur && chars[start] == '@' {
            Some((start, chars[start..cur].iter().collect()))
        } else {
            None
        }
    }
    pub(crate) fn replace_at_token(&mut self, chip: AskChip) {
        let Some((start, _)) = self.at_token() else {
            return;
        };
        let chars: Vec<char> = self.text.chars().collect();
        let cur = self.cursor.min(chars.len());
        let mut next: String = chars[..start].iter().collect();
        next.push_str(&chip.token);
        next.push(' ');
        let tail: String = chars[cur..].iter().collect();
        let tail = tail.strip_prefix(' ').unwrap_or(&tail);
        next.push_str(tail);
        self.cursor = start + chip.token.chars().count() + 1;
        self.text = next;
        if !self.chips.iter().any(|c| c.token == chip.token) {
            self.chips.push(chip);
        }
        self.picker_dismissed = false;
        self.picker_sel = 0;
        self.history_idx = None;
    }
}

/// Fuzzy subsequence score: None = no match. Exact/prefix
/// and word-boundary hits rank first; shorter wins ties.
pub(crate) fn ask_fuzzy(query: &str, candidate: &str) -> Option<i64> {
    let q = query.to_lowercase();
    let c = candidate.to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    if c == q {
        return Some(10_000);
    }
    if c.starts_with(&q) {
        return Some(8_000 - c.len() as i64);
    }
    if let Some(pos) = c.find(&q) {
        return Some(6_000 - pos as i64 * 10 - c.len() as i64);
    }
    let mut score: i64 = 0;
    let mut qi = q.chars();
    let mut want = qi.next();
    let mut prev_boundary = true;
    for ch in c.chars() {
        if Some(ch) == want {
            score += if prev_boundary { 120 } else { 40 };
            want = qi.next();
            if want.is_none() {
                return Some(score - c.len() as i64);
            }
        }
        prev_boundary = matches!(ch, '/' | '-' | '_' | '.' | ' ');
    }
    None
}

/// Is this terminal an agent pane (vs a plain shell)?
/// No master registry: a detected agent behind a
/// wrapper (refs #533), a known agent program name
/// (pane title or foreground), or a working/blocked
/// status on a non-shell name. Documented honestly;
/// unknown wrappers are never guessed.
pub(crate) fn ask_is_agent(t: &hc::Entry) -> bool {
    if t.agent_name.is_some() {
        return true;
    }
    if let Some(fg) = t.foreground_name.as_deref() {
        if agent_name_matches(&agent_program_base(fg), &[]).is_some() {
            return true;
        }
    }
    let name = pane_title_name(t).to_lowercase();
    let first = name.split_whitespace().next().unwrap_or("");
    if agent_name_matches(first, &[]).is_some() {
        return true;
    }
    const SHELLS: &[&str] = &[
        "shell", "sh", "bash", "zsh", "tcsh", "csh", "fish", "nu",
        "powershell", "cmd", "",
    ];
    !SHELLS.contains(&first)
        && matches!(t.status.as_deref(), Some("working") | Some("blocked"))
}

/// Agent display label: the detected agent program when
/// the pane title is a wrapper/shell/address, else the
/// pane title the user already knows.
pub(crate) fn ask_agent_label(t: &hc::Entry) -> String {
    if let Some(agent) = t.agent_name.as_deref() {
        let title = pane_title_name(t);
        let first = title.split_whitespace().next().unwrap_or("")
            .to_lowercase();
        const WRAPPERS: &[&str] = &[
            "shell", "sh", "bash", "zsh", "tcsh", "csh", "fish",
            "nu", "node", "python", "python3", "terminal", "",
        ];
        if WRAPPERS.contains(&first.as_str()) || title == t.address {
            return agent.to_string();
        }
    }
    pane_title_name(t).to_string()
}

pub(crate) fn ask_agent_identity(snap: &hc::Snapshot, t: &hc::Entry) -> String {
    format!(
        "{} \u{b7} agent \u{b7} {}",
        ask_agent_label(t),
        terminal_space_id(snap, t).label()
    )
}

/// Space master for this slice: one master per repo
/// space (refs #553) — an agent in the main worktree
/// group wins (selected first, then snapshot order);
/// only when no main-group agent exists does another
/// worktree's agent answer, so a helper never silently
/// becomes master while a master is present. An agent in
/// an agent-made worktree (provenance marker, refs #553)
/// is a helper and is never master candidacy: if only
/// helpers exist, there is no master and the ask is
/// refused honestly. Non-repo space: selected agent, else
/// first agent. None = no agent there; the ask is
/// refused, never broadcast.
pub(crate) fn ask_master<'a>(
    app: &App,
    snap: &'a hc::Snapshot,
) -> Option<&'a hc::Entry> {
    let shown = app.shown_space(snap)?;
    let in_space = |t: &hc::Entry| terminal_space_id(snap, t) == shown;
    let in_main_group = |t: &hc::Entry| {
        terminal_git(snap, t).is_some_and(|git| git.main_worktree)
    };
    if shown.repo.is_some() {
        let is_helper = |t: &hc::Entry| {
            terminal_git(snap, t).is_some_and(|git| git.agent_made)
        };
        if let Some(t) = snap.terminals.get(app.selected) {
            if in_space(t) && ask_is_agent(t) && in_main_group(t) {
                return Some(t);
            }
        }
        if let Some(t) = snap
            .terminals
            .iter()
            .find(|t| in_space(t) && ask_is_agent(t) && in_main_group(t))
        {
            return Some(t);
        }
        // No main-group master: a human/unknown worktree
        // agent may answer, an agent-made helper never does.
        if let Some(t) = snap.terminals.get(app.selected) {
            if in_space(t) && ask_is_agent(t) && !is_helper(t) {
                return Some(t);
            }
        }
        return snap
            .terminals
            .iter()
            .find(|t| in_space(t) && ask_is_agent(t) && !is_helper(t));
    }
    if let Some(t) = snap.terminals.get(app.selected) {
        if in_space(t) && ask_is_agent(t) {
            return Some(t);
        }
    }
    snap.terminals.iter().find(|t| in_space(t) && ask_is_agent(t))
}

/// Origin group label for ask identity (refs #553):
/// the worktree branch group the source pane sits in,
/// when it is in a repo space.
pub(crate) fn ask_origin_group(snap: &hc::Snapshot, t: &hc::Entry) -> Option<String> {
    terminal_git(snap, t).map(|git| git.group_label)
}

/// Pane display name for identity text (refs #551):
/// custom name wins, else the pane title name, else the
/// address. Never the agent program label — identity is
/// the pane the user sees in the sidebar (`shell34`),
/// even when a wrapper hides the agent behind it.
pub(crate) fn pane_display_name(t: &hc::Entry) -> String {
    if let Some(custom) = t.name_override.as_deref() {
        let custom = custom.trim();
        if !custom.is_empty() {
            return custom.to_string();
        }
    }
    let title = pane_title_name(t).trim();
    if !title.is_empty() {
        return title.to_string();
    }
    t.address.clone()
}

/// `shell34·t9`: display name + short pane id, the one
/// pane identity ask shows for origin/target (refs #551).
/// No duplicated id when the name already is the id.
pub(crate) fn pane_identity(t: &hc::Entry) -> String {
    let name = pane_display_name(t);
    let short = pane_short_id(&t.address);
    if short.is_empty() || name == short {
        name
    } else {
        format!("{name}\u{b7}{short}")
    }
}

/// Ask source pane: where `?` was opened
/// (`AskLine.return_selected`, refs #551).
pub(crate) fn ask_source<'a>(line: &AskLine, snap: &'a hc::Snapshot) -> Option<&'a hc::Entry> {
    snap.terminals.get(line.return_selected)
}

/// Ask target pane before Enter (refs #551): the first
/// `@agent` token in the line (picked chip, or a typed
/// token naming exactly one agent pane — the same
/// resolution submit uses), else the default space
/// agent (`ask_master`). None = no agent in this space.
pub(crate) fn ask_target<'a>(
    app: &App,
    snap: &'a hc::Snapshot,
    line: &AskLine,
) -> Option<&'a hc::Entry> {
    for token in ask_at_tokens(&line.text) {
        if let Some(chip) = line.chips.iter().find(|c| c.token == token) {
            if chip.kind == AskChipKind::Agent {
                if let Some(addr) = chip.target.as_deref() {
                    if let Some(t) =
                        snap.terminals.iter().find(|t| t.address == addr)
                    {
                        return Some(t);
                    }
                }
            }
            continue;
        }
        // Typed token, not chipped: an exact, unambiguous
        // agent name routes there on submit, so the
        // overlay names it too. Ambiguous/unknown/file
        // tokens never claim a target here.
        let query = token.trim_start_matches('@');
        let mut matches = snap.terminals.iter().filter(|t| {
            ask_is_agent(t)
                && (ask_agent_label(t).eq_ignore_ascii_case(query)
                    || pane_title_name(t).eq_ignore_ascii_case(query)
                    || t.agent_name
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(query)))
        });
        if let (Some(t), None) = (matches.next(), matches.next()) {
            return Some(t);
        }
    }
    ask_master(app, snap)
}

/// `?ask` overlay title (refs #551): source → target
/// before Enter, e.g. `?ask shell12 → ◆shell34·t9 ·
/// @ pick · Enter send`; no agent says so. Hints yield
/// before identity at narrow widths; names cap only
/// when identity alone still cannot fit.
pub(crate) fn ask_overlay_title(
    app: &App,
    snap: &hc::Snapshot,
    line: &AskLine,
    cfg: &config::Config,
    width: usize,
) -> String {
    // Origin identity includes its worktree group when
    // in a repo space (refs #553): `shell12/fix-x`.
    let source = ask_source(line, snap)
        .map(|t| match ask_origin_group(snap, t) {
            Some(group) => format!("{}/{group}", pane_display_name(t)),
            None => pane_display_name(t),
        })
        .unwrap_or_else(|| "pane".into());
    let Some(target) = ask_target(app, snap, line) else {
        return format!(
            " ?ask {source} \u{2192} no agent in this space "
        );
    };
    let marker = agent_marker(cfg.icons);
    let target_id = pane_identity(target);
    let full = format!(
        " ?ask {source} \u{2192} {marker}{target_id} \u{b7} @ pick \u{b7} Enter send "
    );
    if display_width(&full) <= width {
        return full;
    }
    let plain = format!(" ?ask {source} \u{2192} {marker}{target_id} ");
    if display_width(&plain) <= width {
        return plain;
    }
    // Cap both names so the short id survives.
    let short = pane_short_id(&target.address);
    let fixed = display_width(" ?ask  \u{2192}  ")
        + display_width(marker)
        + if short.is_empty() {
            0
        } else {
            1 + display_width(short)
        };
    let cap = width.saturating_sub(fixed) / 2;
    let source = ellipsize(&source, cap.max(1));
    let target_name = ellipsize(&pane_display_name(target), cap.max(1));
    if short.is_empty() || target_name == short {
        format!(" ?ask {source} \u{2192} {marker}{target_name} ")
    } else {
        format!(
            " ?ask {source} \u{2192} {marker}{target_name}\u{b7}{short} "
        )
    }
}

/// Delivered ask text (refs #551, amended): origin
/// only, e.g. `[ask · shell12·t4 · ~/proj · human]
/// <question>` — the receiving agent is the dest and
/// is answering, so no `→ target` in the delivered
/// text. Dest stays in the overlay + sent toast. When
/// the origin is in a worktree, the space segment gains
/// its branch group (refs #553): `~/proj/fix-x`.
pub(crate) fn ask_delivered_text(
    snap: &hc::Snapshot,
    source: Option<&hc::Entry>,
    space_label: &str,
    question: &str,
) -> String {
    let source_id = source
        .map(pane_identity)
        .unwrap_or_else(|| "pane".into());
    let space_label = match source.and_then(|t| ask_origin_group(snap, t)) {
        Some(group) => format!("{space_label}/{group}"),
        None => space_label.to_string(),
    };
    format!(
        "[ask \u{b7} {source_id} \u{b7} {space_label} \u{b7} human] {question}"
    )
}

/// Sent toast (refs #551): `ask sent shell12 → shell34`
/// — pane names, not only an address.
pub(crate) fn ask_sent_toast(
    source: Option<&hc::Entry>,
    target: Option<&hc::Entry>,
    target_address: &str,
) -> String {
    let source = source
        .map(pane_display_name)
        .unwrap_or_else(|| "pane".into());
    let target = target
        .map(pane_display_name)
        .unwrap_or_else(|| target_address.to_string());
    format!("ask sent {source} \u{2192} {target}")
}

/// HANDOVER writer label: selected agent, else space
/// master heuristic, else honest pane name. No registry.
pub(crate) fn handover_writer_label(app: &App, snap: &hc::Snapshot) -> String {
    if let Some(t) = snap.terminals.get(app.selected) {
        if ask_is_agent(t) {
            return t.agent_name.clone().unwrap_or_else(|| ask_agent_label(t));
        }
    }
    if let Some(t) = ask_master(app, snap) {
        return t.agent_name.clone().unwrap_or_else(|| ask_agent_label(t));
    }
    snap.terminals.get(app.selected)
        .map(|t| pane_title_name(t).to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "agent".into())
}

/// Directory file references resolve against: selected
/// pane root cwd, else its cwd, else process cwd.
pub(crate) fn ask_base_dir(app: &App, snap: &hc::Snapshot) -> std::path::PathBuf {
    if let Some(t) = snap.terminals.get(app.selected) {
        for dir in [&t.root_cwd, &t.cwd] {
            if let Some(d) = dir.as_deref().filter(|d| !d.is_empty()) {
                return std::path::PathBuf::from(d);
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
}

/// Expand an `@` file query to a filesystem path:
/// `@~/x`, `@/abs`, `@./x`, `@../x`, `@.`/`@..`/`@~`
/// short dirs, else relative to the space dir.
pub(crate) fn ask_expand_path(query: &str, base: &std::path::Path) -> std::path::PathBuf {
    let home = local_home().unwrap_or_default();
    match query {
        "." => base.to_path_buf(),
        ".." => base
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| base.to_path_buf()),
        "~" => std::path::PathBuf::from(home),
        _ if query.starts_with("~/") => {
            std::path::PathBuf::from(home).join(&query[2..])
        }
        _ if query.starts_with('/') => std::path::PathBuf::from(query),
        _ => base.join(query),
    }
}

/// Bounded recursive file listing for the picker: depth
/// 4, 2000 entries, VCS/build dirs skipped. Large-repo
/// performance is UNVERIFIED; the cap keeps it honest.
pub(crate) fn ask_list_files(base: &std::path::Path) -> Vec<String> {
    const SKIP: &[&str] = &[".git", "target", "node_modules", ".hg", ".svn"];
    let mut out: Vec<String> = Vec::new();
    let mut stack: Vec<(std::path::PathBuf, usize)> = vec![(base.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if out.len() >= 2000 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if out.len() >= 2000 {
                break;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if SKIP.contains(&name.as_str()) {
                continue;
            }
            let path = e.path();
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            if path.is_dir() {
                if depth < 4 {
                    stack.push((path, depth + 1));
                }
            } else {
                out.push(rel);
            }
        }
    }
    out.sort();
    out
}

/// Picker entries for the current `@query`, grouped
/// Files/Agents/Spaces/Panes/Machines, best fuzzy first
/// inside a group, recent chips boosted, max 8 rows
/// total (group headers are drawn separately and do not
/// count as selectable rows).
pub(crate) fn ask_picker_entries(
    app: &App,
    snap: &hc::Snapshot,
    query: &str,
) -> Vec<AskChip> {
    let recent = &app.ask_recent;
    let mut scored: Vec<(AskChipKind, i64, AskChip)> = Vec::new();
    let mut push = |chip: AskChip, hay: &str| {
        if let Some(mut score) = ask_fuzzy(query, hay) {
            if recent.iter().any(|r| r == &chip.token) {
                score += 500;
            }
            scored.push((chip.kind, score, chip));
        }
    };
    // Files: path-like queries list that directory;
    // plain queries fuzzy over the space dir listing.
    let base = ask_base_dir(app, snap);
    let space_label = app
        .shown_space(snap)
        .map(|id| id.label())
        .unwrap_or_else(|| "main".into());
    let path_like = query.contains('/')
        || matches!(query, "." | ".." | "~");
    if path_like {
        let expanded = ask_expand_path(query, &base);
        let (dir, prefix) = if expanded.is_dir() {
            (expanded.clone(), String::new())
        } else {
            (
                expanded
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| base.clone()),
                expanded
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        };
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let mut names: Vec<String> = rd
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            for name in names.into_iter().take(200) {
                if !prefix.is_empty()
                    && ask_fuzzy(&prefix, &name).is_none()
                {
                    continue;
                }
                let shown = if query.ends_with('/') || matches!(query, "." | ".." | "~") {
                    format!("{query}/{name}")
                } else if let Some(pos) = query.rfind('/') {
                    format!("{}/{name}", &query[..pos])
                } else {
                    name.clone()
                };
                push(
                    AskChip {
                        kind: AskChipKind::File,
                        token: format!("@{shown}"),
                        identity: format!("{name} \u{b7} file \u{b7} {space_label}"),
                        target: None,
                    },
                    &shown,
                );
            }
        }
        // The exact path itself is always a valid chip
        // when it exists (file or dir reference).
        if expanded.exists() && !query.is_empty() {
            let name = expanded
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| query.to_string());
            push(
                AskChip {
                    kind: AskChipKind::File,
                    token: format!("@{query}"),
                    identity: format!("{name} \u{b7} file \u{b7} {space_label}"),
                    target: None,
                },
                query,
            );
        }
    } else {
        for rel in ask_list_files(&base) {
            let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
            push(
                AskChip {
                    kind: AskChipKind::File,
                    token: format!("@{rel}"),
                    identity: format!("{name} \u{b7} file \u{b7} {space_label}"),
                    target: None,
                },
                &rel,
            );
        }
    }
    for t in &snap.terminals {
        if ask_is_agent(t) {
            push(
                AskChip {
                    kind: AskChipKind::Agent,
                    token: format!("@{}", pane_title_name(t)),
                    identity: ask_agent_identity(snap, t),
                    target: Some(t.address.clone()),
                },
                &format!("{} {}", ask_agent_label(t),
                    t.agent_name.as_deref().unwrap_or("")),
            );
        }
    }
    for sp in app.spaces(snap) {
        push(
            AskChip {
                kind: AskChipKind::Space,
                token: format!("@{}", sp.name),
                identity: format!("{} \u{b7} space \u{b7} {}", sp.name, sp.id.machine),
                target: None,
            },
            &sp.name,
        );
    }
    for t in &snap.terminals {
        push(
            AskChip {
                kind: AskChipKind::Pane,
                token: format!("@{}", t.address),
                identity: format!(
                    "{} \u{b7} pane \u{b7} {}",
                    pane_title_name(t),
                    terminal_space_id(snap, t).label()
                ),
                target: Some(t.address.clone()),
            },
            &format!("{} {}", t.address, pane_title_name(t)),
        );
    }
    for node in machine_nodes(snap) {
        push(
            AskChip {
                kind: AskChipKind::Machine,
                token: format!("@{}", node.label),
                identity: format!("{} \u{b7} machine", node.label),
                target: None,
            },
            &node.label,
        );
    }
    let order = [
        AskChipKind::File,
        AskChipKind::Agent,
        AskChipKind::Space,
        AskChipKind::Pane,
        AskChipKind::Machine,
    ];
    let mut out: Vec<AskChip> = Vec::new();
    // Round-robin by group so every group with a match
    // shows at least its best row inside the 8-row cap.
    let mut by_group: Vec<Vec<(i64, AskChip)>> = order
        .iter()
        .map(|kind| {
            let mut rows: Vec<(i64, AskChip)> = scored
                .iter()
                .filter(|(k, _, _)| k == kind)
                .map(|(_, s, c)| (*s, c.clone()))
                .collect();
            rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.token.cmp(&b.1.token)));
            rows.dedup_by(|a, b| a.1.token == b.1.token);
            rows
        })
        .collect();
    while out.len() < 8 {
        let mut progressed = false;
        for rows in by_group.iter_mut() {
            if out.len() >= 8 {
                break;
            }
            if !rows.is_empty() {
                out.push(rows.remove(0).1);
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    // Present grouped, not round-robin interleaved.
    out.sort_by_key(|c| {
        order.iter().position(|k| *k == c.kind).unwrap_or(9)
    });
    out
}

/// Every `@token` in a line, in order.
pub(crate) fn ask_at_tokens(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|w| w.starts_with('@') && w.len() > 1)
        .map(|w| {
            w.trim_end_matches(|c: char| matches!(c, ',' | ';' | '?' | '!'))
                .to_string()
        })
        .collect()
}

/// Resolve one `@token` without a recorded chip: exact
/// agent name, pane address, space, machine, or an
/// existing file path. Ambiguous agent names error.
pub(crate) fn ask_resolve_token(
    app: &App,
    snap: &hc::Snapshot,
    token: &str,
) -> Result<AskChip, String> {
    let query = token.trim_start_matches('@');
    // Optional :line or :start-end suffix on files.
    let (path_part, _range) = match query.rsplit_once(':') {
        Some((p, r))
            if !p.is_empty()
                && r.chars().all(|c| c.is_ascii_digit() || c == '-') =>
        {
            (p, Some(r))
        }
        _ => (query, None),
    };
    let agents: Vec<&hc::Entry> = snap
        .terminals
        .iter()
        .filter(|t| {
            ask_is_agent(t)
                && (ask_agent_label(t).eq_ignore_ascii_case(query)
                    || pane_title_name(t).eq_ignore_ascii_case(query)
                    || t.agent_name.as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(query)))
        })
        .collect();
    if agents.len() > 1 {
        return Err(format!(
            "@{query} ambiguous: {} agent panes — pick from the @ list",
            agents.len()
        ));
    }
    if let Some(t) = agents.first() {
        return Ok(AskChip {
            kind: AskChipKind::Agent,
            token: token.to_string(),
            identity: ask_agent_identity(snap, t),
            target: Some(t.address.clone()),
        });
    }
    if let Some(t) = snap.terminals.iter().find(|t| t.address == query) {
        return Ok(AskChip {
            kind: AskChipKind::Pane,
            token: token.to_string(),
            identity: format!(
                "{} \u{b7} pane \u{b7} {}",
                pane_title_name(t),
                terminal_space_id(snap, t).label()
            ),
            target: Some(t.address.clone()),
        });
    }
    if let Some(sp) = app
        .spaces(snap)
        .into_iter()
        .find(|sp| sp.name.eq_ignore_ascii_case(query))
    {
        return Ok(AskChip {
            kind: AskChipKind::Space,
            token: token.to_string(),
            identity: format!("{} \u{b7} space \u{b7} {}", sp.name, sp.id.machine),
            target: None,
        });
    }
    if let Some(node) = machine_nodes(snap)
        .into_iter()
        .find(|n| n.label.eq_ignore_ascii_case(query) || n.id == query)
    {
        return Ok(AskChip {
            kind: AskChipKind::Machine,
            token: token.to_string(),
            identity: format!("{} \u{b7} machine", node.label),
            target: None,
        });
    }
    let base = ask_base_dir(app, snap);
    if ask_expand_path(path_part, &base).exists() {
        let name = path_part.rsplit('/').next().unwrap_or(path_part);
        let space_label = app
            .shown_space(snap)
            .map(|id| id.label())
            .unwrap_or_else(|| "main".into());
        return Ok(AskChip {
            kind: AskChipKind::File,
            token: token.to_string(),
            identity: format!("{name} \u{b7} file \u{b7} {space_label}"),
            target: None,
        });
    }
    Err(format!(
        "unknown @{query} — pick from the @ list, nothing sent"
    ))
}

/// `/` commands picker verbs (refs #526): Agent group
/// first (handover is real), rtui second. No `/space`;
/// delegate/review are not real yet, so they are omitted
/// rather than faked.
pub(crate) const ASK_VERBS: &[(&str, AskChipKind, &str)] = &[
    ("handover", AskChipKind::VerbAgent, "HANDOVER toggle agent writer (prefix+o)"),
    ("helper", AskChipKind::VerbAgent, "spawn helper agent in agent worktree (/helper <name>)"),
    ("split", AskChipKind::VerbRtui, "split pane beside (lands TYPE)"),
    ("name", AskChipKind::VerbRtui, "name focused thing"),
    ("help", AskChipKind::VerbRtui, "keyboard help (/help, prefix+?, menu)"),
    ("config", AskChipKind::VerbRtui, "settings + keys panel (/config key value)"),
];

/// `/` picker entries: fuzzy over verbs, Agent group
/// before rtui, max 8 rows. Token is `/verb`.
pub(crate) fn command_picker_entries(query: &str) -> Vec<AskChip> {
    let mut scored: Vec<(usize, i64, AskChip)> = ASK_VERBS
        .iter()
        .enumerate()
        .filter_map(|(i, (verb, kind, what))| {
            ask_fuzzy(query, verb).map(|score| {
                (
                    i,
                    score,
                    AskChip {
                        kind: *kind,
                        token: format!("/{verb}"),
                        identity: format!("{verb} \u{b7} {} \u{b7} {what}", kind.label()),
                        target: None,
                    },
                )
            })
        })
        .collect();
    // Exact typed verb wins (refs #553: `/help` must not
    // run `/helper`); otherwise group order wins over
    // score: Agent first, then rtui; inside a group best
    // fuzzy, then table order.
    let exact = query.trim().split_whitespace().next().unwrap_or("");
    scored.sort_by(|a, b| {
        let ea = usize::from(a.2.token.trim_start_matches('/') != exact);
        let eb = usize::from(b.2.token.trim_start_matches('/') != exact);
        let ga = usize::from(a.2.kind == AskChipKind::VerbRtui);
        let gb = usize::from(b.2.kind == AskChipKind::VerbRtui);
        ea.cmp(&eb)
            .then(ga.cmp(&gb))
            .then(b.1.cmp(&a.1))
            .then(a.0.cmp(&b.0))
    });
    scored.into_iter().take(8).map(|(_, _, c)| c).collect()
}

/// Refresh the `@` picker cache when the token query
/// changes (file listing is bounded but not free).
pub(crate) fn ask_refresh_picker(app: &mut App, snap: &hc::Snapshot) {
    let Some(line) = &app.ask_line else { return };
    // `?` line: picker follows the `@token` at cursor.
    // `/` line: picker follows the verb query while it is
    // one token (opens immediately, Agent first); a space
    // means args phase, picker closes.
    let query = if line.picker_dismissed {
        None
    } else {
        match line.kind {
            AskKind::Ask => line
                .at_token()
                .map(|(_, t)| t.trim_start_matches('@').to_string()),
            AskKind::Command => {
                let text = line.text.trim_start();
                if text.contains(char::is_whitespace) {
                    None
                } else {
                    Some(text.to_string())
                }
            }
        }
    };
    if line.picker_query == query {
        return;
    }
    let kind = line.kind;
    let entries = match &query {
        Some(q) if kind == AskKind::Command => command_picker_entries(q),
        Some(q) => ask_picker_entries(app, snap, q),
        None => Vec::new(),
    };
    if let Some(line) = &mut app.ask_line {
        line.picker_cache = entries;
        line.picker_query = query;
        if line.picker_sel >= line.picker_cache.len() {
            line.picker_sel = line.picker_cache.len().saturating_sub(1);
        }
    }
}

/// Rows drawn under the line: group headers (None) and
/// selectable chips, in cache order.
pub(crate) fn ask_picker_rows(line: &AskLine) -> Vec<Option<AskChip>> {
    let mut rows: Vec<Option<AskChip>> = Vec::new();
    let mut last_group: Option<&str> = None;
    for chip in &line.picker_cache {
        if last_group != Some(chip.kind.group()) {
            rows.push(None);
            last_group = Some(chip.kind.group());
        }
        rows.push(Some(chip.clone()));
    }
    rows
}

pub(crate) fn ask_line_rect(frame: ratatui::layout::Rect, line: &AskLine) -> ratatui::layout::Rect {
    let picker_rows = ask_picker_rows(line).len();
    let chips_row = usize::from(!line.chips.is_empty());
    let height = (2 + 1 + chips_row + picker_rows) as u16;
    let height = height.min(frame.height.saturating_sub(1)).max(3);
    let width = 72.min(frame.width.saturating_sub(2)).max(16);
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width) / 2,
        y: frame.y + frame.height.saturating_sub(height + 1),
        width,
        height,
    }
}

/// Ask/command line overlay (refs #526): line, chip
/// identities, then the grouped `@` picker (max 8
/// selectable rows). Bottom-anchored above the status
/// bar so the pill stays visible at 60/80/100 cols.
pub(crate) fn draw_ask_line(
    f: &mut Frame,
    cfg: &config::Config,
    app: &App,
    snap: &hc::Snapshot,
) {
    let Some(line) = &app.ask_line else { return };
    let rect = ask_line_rect(f.area(), line);
    if rect.width < 16 || rect.height < 3 {
        return;
    }
    let accent = color(&cfg.palette.accent);
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let normal = Style::default().fg(color(&cfg.palette.foreground));
    let sel_style = Style::default()
        .fg(accent)
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let inner_w = rect.width.saturating_sub(2) as usize;
    let before: String = line.text.chars().take(line.cursor).collect();
    let after: String = line.text.chars().skip(line.cursor).collect();
    // No underline, no space after sigil on ?ask /
    // /commands lines (refs #526): /handover and
    // ?question render glued, colour + block cursor only.
    let mut lines: Vec<Line> = vec![Line::from(vec![
        Span::styled(
            line.kind.sigil().to_string(),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            ellipsize(&format!("{before}\u{2588}{after}"), inner_w.saturating_sub(1)),
            normal,
        ),
    ])];
    if !line.chips.is_empty() {
        let chips = line
            .chips
            .iter()
            .map(|c| format!("[{}]", c.identity))
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(Line::from(Span::styled(
            ellipsize(&format!(" {chips}"), inner_w),
            dim,
        )));
    }
    let mut sel_idx = 0usize;
    let mut last_group: Option<&str> = None;
    for row in ask_picker_rows(line) {
        match row {
            None => {
                // Header for the next chip's group.
                let group = line
                    .picker_cache
                    .get(sel_idx)
                    .map(|c| c.kind.group())
                    .unwrap_or("");
                if last_group != Some(group) {
                    lines.push(Line::from(Span::styled(
                        format!(" {group}"),
                        dim.add_modifier(Modifier::BOLD),
                    )));
                    last_group = Some(group);
                }
            }
            Some(chip) => {
                let style = if sel_idx == line.picker_sel {
                    sel_style
                } else {
                    normal
                };
                let text = format!(
                    " {} {} \u{b7} {}",
                    if sel_idx == line.picker_sel { ">" } else { " " },
                    chip.token,
                    chip.identity
                );
                lines.push(Line::from(Span::styled(
                    ellipsize(&text, inner_w),
                    style,
                )));
                sel_idx += 1;
            }
        }
    }
    // Ask title names source → target before Enter
    // (refs #551); commands keep their hint title.
    let title = match line.kind {
        AskKind::Ask => ask_overlay_title(app, snap, line, cfg, inner_w),
        AskKind::Command => {
            " /commands \u{b7} Up/Down \u{b7} Tab complete \u{b7} Enter run \u{b7} Esc cancel "
                .to_string()
        }
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(ellipsize(&title, inner_w))
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Close the line and return to the previous focus/mode
/// (refs #526). TYPE return only if that pane still
/// exists; otherwise COMMAND on the clamped selection.
pub(crate) fn ask_close_return(app: &mut App, snap: &hc::Snapshot) {
    let Some(line) = app.ask_line.take() else { return };
    if !snap.terminals.is_empty() {
        app.selected = line.return_selected.min(snap.terminals.len() - 1);
    }
    app.focus_pane = line.return_focus;
    if line.return_mode == InputMode::Type && app.enter_type(snap) {
        // enter_type focuses the pane.
    } else {
        app.enter_command(snap);
        if line.return_focus != FocusPane::Pane {
            app.focus_pane = line.return_focus;
        }
    }
}

pub(crate) fn ask_open(app: &mut App, snap: &hc::Snapshot, kind: AskKind) {
    let mode = app.mode(snap);
    app.ask_line = Some(AskLine::new(kind, app.focus_pane, app.selected, mode));
    app.enter_command(snap);
    ask_refresh_picker(app, snap);
}

/// Run one `/` verb (refs #526): shared by Enter on the
/// typed/selected verb and click on a picker row.
/// Returns (close_msg, keep_msg, pending action).
pub(crate) fn run_command_verb(
    app: &mut App,
    snap: &hc::Snapshot,
    cfg: &config::Config,
    mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
    line: &AskLine,
    verb: &str,
) -> (Option<String>, Option<String>, Option<config::Action>) {
    match verb {
        "split" => (
            Some("/split".into()),
            None,
            Some(config::Action::SplitVertical),
        ),
        "name" => {
            app.rename_return = Some(RenameReturn {
                focus: line.return_focus,
                selected: line.return_selected,
                mode: line.return_mode,
            });
            (Some(app.start_focused_rename(snap)), None, None)
        }
        "help" => {
            app.help = Some(help_lines(cfg, mod_bindings));
            app.help_scroll = 0;
            (Some("keyboard shortcuts (Esc/q close)".into()), None, None)
        }
        "handover" => (Some(app.toggle_handover(snap)), None, None),
        "helper" => {
            // `/helper <name>` (refs #553): create an
            // agent-made worktree and spawn a helper agent
            // (same program as the repo master) labelled
            // helper-<name>, never master. The main loop
            // does the git + spawn work off-thread.
            let name = line
                .text
                .trim()
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .to_lowercase();
            let slug_ok = !name.is_empty()
                && name.len() <= 32
                && !name.ends_with('-')
                && name.bytes().enumerate().all(|(i, b)| {
                    b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || (b == b'-' && i > 0)
                });
            if !slug_ok {
                return (
                    None,
                    Some("usage: /helper <name> (slug a-z0-9-)".into()),
                    None,
                );
            }
            let Some(master) = ask_master(app, snap) else {
                return (
                    None,
                    Some(
                        "helper: no master agent in this space to copy"
                            .into(),
                    ),
                    None,
                );
            };
            let agent = master
                .agent_name
                .clone()
                .unwrap_or_else(|| ask_agent_label(master));
            let workdir = terminal_dir(master)
                .map(PathBuf::from)
                .unwrap_or_else(|| ask_base_dir(app, snap));
            if !snap.live {
                return (
                    None,
                    Some("helper: not available in demo (no live hc)".into()),
                    None,
                );
            }
            app.helper_spawn = Some((name.clone(), agent, workdir));
            (
                Some(format!("helper-{name}: creating agent worktree\u{2026}")),
                None,
                None,
            )
        }
        "config" => {
            // `/config` hub (refs #636, D+K1): no args =
            // panel, one arg = panel at that row, two =
            // direct set (save + live reload). Unknown /
            // invalid saves nothing and hints.
            let args: Vec<&str> = line.text.trim().split_whitespace().skip(1).collect();
            match args.as_slice() {
                [] => {
                    app.config_panel = Some(ConfigPanel::new(
                        cfg,
                        mod_bindings,
                        line,
                        String::new(),
                    ));
                    (Some("/config \u{b7} Settings | Keys \u{b7} Tab page \u{b7} Esc close".into()), None, None)
                }
                [key] => {
                    let rows = cfg.config_rows();
                    if rows.iter().any(|r| r.key == *key) {
                        app.config_panel = Some(ConfigPanel::new(
                            cfg,
                            mod_bindings,
                            line,
                            (*key).to_string(),
                        ));
                        (Some(format!("/config {key}")), None, None)
                    } else {
                        let close = config::closest_config_keys(&rows, key);
                        (
                            None,
                            Some(if close.is_empty() {
                                format!("unknown key {key} \u{b7} /config lists keys")
                            } else {
                                format!("unknown key {key} \u{b7} closest: {}", close.join(" "))
                            }),
                            None,
                        )
                    }
                }
                [key, value] => match config_apply_change(app, cfg, key, value) {
                    Ok(toast) => (
                        Some(toast),
                        None,
                        Some(config::Action::ReloadConfig),
                    ),
                    Err(e) => (None, Some(e), None),
                },
                _ => (
                    None,
                    Some("usage: /config [key [value]]".into()),
                    None,
                ),
            }
        }
        "" => (
            None,
            Some("commands: handover helper split name help config".into()),
            None,
        ),
        other => (
            None,
            Some(format!(
                "unknown verb /{other} \u{b7} handover helper split name help config"
            )),
            None,
        ),
    }
}

/// `/config` hub panel (refs #636, K1): Settings page
/// editable live, Keys page read-only effective table.
/// Modal like help: typing filters, never leaks to pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfigPage {
    Settings,
    Keys,
}

#[derive(Debug, Clone)]
pub(crate) struct ConfigPanel {
    pub(crate) page: ConfigPage,
    pub(crate) filter: String,
    pub(crate) sel: usize,
    pub(crate) note: Option<String>,
    pub(crate) return_focus: FocusPane,
    pub(crate) return_selected: usize,
    pub(crate) return_mode: InputMode,
    /// Effective key table lines at open (same data as
    /// `--check`), headers included.
    pub(crate) keys_lines: Vec<String>,
}

impl ConfigPanel {
    pub(crate) fn new(
        cfg: &config::Config,
        mod_bindings: &std::collections::BTreeMap<config::Chord, config::Action>,
        line: &AskLine,
        filter: String,
    ) -> Self {
        let keys_lines = cfg
            .effective_key_table(mod_bindings, &[])
            .lines()
            .map(|l| l.trim_end().to_string())
            .filter(|l| !l.trim().is_empty())
            .collect();
        let mut panel = ConfigPanel {
            page: ConfigPage::Settings,
            filter,
            sel: 0,
            note: cfg.config_read_only_reason(),
            return_focus: line.return_focus,
            return_selected: line.return_selected,
            return_mode: line.return_mode,
            keys_lines,
        };
        // `/config <key>` lands on that exact row.
        if !panel.filter.is_empty() {
            let rows = panel.filtered_settings(cfg);
            if let Some(i) = rows.iter().position(|r| r.key == panel.filter) {
                panel.sel = i;
            }
        }
        panel
    }

    pub(crate) fn filtered_settings(&self, cfg: &config::Config) -> Vec<config::ConfigRow> {
        let f = self.filter.to_lowercase();
        cfg.config_rows()
            .into_iter()
            .filter(|r| {
                f.is_empty()
                    || r.key.to_lowercase().contains(&f)
                    || r.value.to_lowercase().contains(&f)
            })
            .collect()
    }

    pub(crate) fn filtered_keys(&self) -> Vec<String> {
        let f = self.filter.to_lowercase();
        self.keys_lines
            .iter()
            .filter(|l| f.is_empty() || l.to_lowercase().contains(&f))
            .cloned()
            .collect()
    }

    pub(crate) fn row_count(&self, cfg: &config::Config) -> usize {
        match self.page {
            ConfigPage::Settings => self.filtered_settings(cfg).len(),
            ConfigPage::Keys => self.filtered_keys().len(),
        }
    }

    pub(crate) fn clamp_sel(&mut self, cfg: &config::Config) {
        let n = self.row_count(cfg);
        self.sel = if n == 0 { 0 } else { self.sel.min(n - 1) };
    }

    pub(crate) fn move_sel(&mut self, cfg: &config::Config, delta: i32) {
        let n = self.row_count(cfg);
        if n == 0 {
            self.sel = 0;
            return;
        }
        let cur = self.sel.min(n - 1) as i32;
        self.sel = (cur + delta).rem_euclid(n as i32) as usize;
    }
}

/// Next/previous allowed value for a row (wrap).
pub(crate) fn config_cycle_value(row: &config::ConfigRow, dir: i32) -> Option<String> {
    if !row.editable || row.values.is_empty() {
        return None;
    }
    let idx = row.values.iter().position(|v| v == &row.value);
    let next = match idx {
        Some(i) => (i as i32 + dir).rem_euclid(row.values.len() as i32) as usize,
        None if dir >= 0 => 0,
        None => row.values.len() - 1,
    };
    Some(row.values[next].clone())
}

pub(crate) fn config_panel_rect(frame: ratatui::layout::Rect) -> ratatui::layout::Rect {
    let width = 84.min(frame.width.saturating_sub(4)).max(20.min(frame.width));
    let height = 22.min(frame.height.saturating_sub(2)).max(6.min(frame.height));
    ratatui::layout::Rect {
        x: frame.x + frame.width.saturating_sub(width) / 2,
        y: frame.y + frame.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

/// Visible row window: (start, count) keeping sel visible.
pub(crate) fn config_panel_window(sel: usize, total: usize, inner_h: usize) -> (usize, usize) {
    // Inner: filter line + footer line + rows.
    let rows_h = inner_h.saturating_sub(2).max(1);
    if total <= rows_h {
        return (0, total);
    }
    let start = sel.saturating_sub(rows_h - 1).min(total - rows_h);
    (start, rows_h)
}

pub(crate) fn draw_config_panel(f: &mut Frame, cfg: &config::Config, app: &App) {
    let Some(panel) = &app.config_panel else { return };
    let area = f.area();
    if area.width < 20 || area.height < 6 {
        return;
    }
    let rect = config_panel_rect(area);
    let inner_w = rect.width.saturating_sub(2) as usize;
    let inner_h = rect.height.saturating_sub(2) as usize;
    let accent = color(&cfg.palette.accent);
    let dim = Style::default().fg(color(&cfg.palette.dim));
    let normal = Style::default().fg(color(&cfg.palette.foreground));
    let sel_style = Style::default()
        .fg(accent)
        .bg(color(&cfg.palette.selection))
        .add_modifier(Modifier::BOLD);
    let (page_label, path) = match panel.page {
        ConfigPage::Settings => (
            "Settings | Keys",
            cfg.persist_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "settings.json".into()),
        ),
        ConfigPage::Keys => (
            "Settings | Keys",
            cfg.keys_path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "keys.json".into()),
        ),
    };
    let _ = page_label;
    let title = format!(
        " /config \u{b7} {} \u{b7} {} \u{b7} Esc close ",
        match panel.page {
            ConfigPage::Settings => "[Settings] Keys",
            ConfigPage::Keys => "Settings [Keys]",
        },
        ellipsize_middle(&path, inner_w.saturating_sub(38).max(10), cfg.icons == config::IconSet::Ascii)
    );
    let mut lines: Vec<Line> = Vec::new();
    let filter_text = if panel.filter.is_empty() {
        " filter: type to filter".to_string()
    } else {
        format!(" filter: {}\u{2588}", panel.filter)
    };
    lines.push(Line::from(Span::styled(
        ellipsize(&filter_text, inner_w),
        dim,
    )));
    match panel.page {
        ConfigPage::Settings => {
            let rows = panel.filtered_settings(cfg);
            let (start, count) = config_panel_window(panel.sel, rows.len(), inner_h);
            for (i, row) in rows.iter().enumerate().skip(start).take(count) {
                let marker = if i == panel.sel { ">" } else { " " };
                let edit = if row.editable { "\u{2190}/\u{2192}" } else { "  " };
                let text = format!(
                    " {marker} {:<18} {:<12} {:<8} {edit} {}",
                    row.key, row.value, row.source, row.hint
                );
                lines.push(Line::from(Span::styled(
                    ellipsize(&text, inner_w),
                    if i == panel.sel { sel_style } else { normal },
                )));
            }
            if rows.is_empty() {
                lines.push(Line::from(Span::styled(
                    "  no key matches filter",
                    dim,
                )));
            }
        }
        ConfigPage::Keys => {
            let rows = panel.filtered_keys();
            let (start, count) = config_panel_window(panel.sel, rows.len(), inner_h);
            for (i, row) in rows.iter().enumerate().skip(start).take(count) {
                let marker = if i == panel.sel { ">" } else { " " };
                let header = row.trim_start().starts_with('[')
                    || row.starts_with("keys effective");
                let style = if i == panel.sel {
                    sel_style
                } else if header {
                    dim.add_modifier(Modifier::BOLD)
                } else {
                    normal
                };
                lines.push(Line::from(Span::styled(
                    ellipsize(&format!(" {marker} {}", row.trim()), inner_w),
                    style,
                )));
            }
            if rows.is_empty() {
                lines.push(Line::from(Span::styled(
                    "  no binding matches filter",
                    dim,
                )));
            }
        }
    }
    // Footer: note/error wins, else page hints.
    let footer = match &panel.note {
        Some(note) => format!(" {note}"),
        None => match panel.page {
            ConfigPage::Settings => {
                " Tab Keys \u{b7} \u{2191}/\u{2193} move \u{b7} \u{2190}/\u{2192}/Enter change \u{b7} Esc/q close".into()
            }
            ConfigPage::Keys => {
                " Tab Settings \u{b7} read-only \u{b7} edit keys.json \u{b7} Esc/q close".into()
            }
        },
    };
    while lines.len() + 1 < inner_h {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(ellipsize(&footer, inner_w), dim)));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent))
        .title(ellipsize(&title, inner_w))
        .style(
            Style::default()
                .fg(color(&cfg.palette.foreground))
                .bg(color(&cfg.palette.chrome)),
        );
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(block), rect);
}

/// Close the panel, restoring previous focus/mode.
pub(crate) fn config_panel_close(app: &mut App, snap: &hc::Snapshot) {
    let Some(panel) = app.config_panel.take() else { return };
    if !snap.terminals.is_empty() {
        app.selected = panel.return_selected.min(snap.terminals.len() - 1);
    }
    app.focus_pane = panel.return_focus;
    if panel.return_mode == InputMode::Type && app.enter_type(snap) {
    } else {
        app.enter_command(snap);
        if panel.return_focus != FocusPane::Pane {
            app.focus_pane = panel.return_focus;
        }
    }
}

/// Persist one `/config` change + queue the live reload
/// (refs #636). Returns the toast/note text. The reload
/// itself runs through Action::ReloadConfig so its
/// reconciliations are exactly prefix+Shift+r's.
pub(crate) fn config_apply_change(
    app: &mut App,
    cfg: &config::Config,
    key: &str,
    value: &str,
) -> Result<String, String> {
    if let Some(reason) = cfg.config_read_only_reason() {
        return Err(reason);
    }
    let json = cfg.validate_config_value(key, value)?;
    cfg.persist_setting(key, json)?;
    let row = cfg.config_rows().into_iter().find(|r| r.key == key);
    let cli = row.as_ref().is_some_and(|r| r.source == "CLI");
    let restart = row.as_ref().is_some_and(|r| r.restart);
    let toast = if cli {
        format!("{key}={value} \u{b7} saved \u{b7} CLI wins this run")
    } else if restart {
        format!("{key}={value} \u{b7} saved \u{b7} restart to apply")
    } else {
        format!("{key}={value} \u{b7} saved")
    };
    app.config_toast = Some(toast.clone());
    app.config_apply_key = Some(key.to_string());
    Ok(toast)
}
