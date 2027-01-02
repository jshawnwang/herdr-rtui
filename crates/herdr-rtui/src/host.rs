//! Host bridge: mouse selection, copy/notify effects
//! and the mod host-request dispatcher (hc/worktree/llm).
//!
//! Principle: Mods fit the layout (primary), Honesty (secondary).
//! Class: generic-adoptable.
//! Boundary: mod host bridge with upstream trust shape; effects are gesture-bound and exec is bounded, no invented capability grants.
//! Stock upstream: works — upstream-shaped host API; unsupported calls reject honestly.

use crate::{config, hc};
use crate::{Args, CM_HANDOVER, Modifier, Stdout, Terminal, graphics, report_issue_url, report_markdown};
use std::path::{PathBuf};
use std::io::Write as _;

/// Mouse text selection over the rendered frame. `anchor` is
/// where the left button went down, `head` where it is now (or
/// was released). A press+release on the same cell is a click
/// (button dispatch, as before); any movement is a drag-select
/// and must not trigger the button under the press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) anchor: (u16, u16),
    pub(crate) head: (u16, u16),
    /// Interior of the pane the drag started in (#60):
    /// highlight/copy never cross its border. None = whole
    /// frame (unit tests / legacy paths).
    pub(crate) bounds: Option<ratatui::layout::Rect>,
    /// Press started in the terminal output area: copy may
    /// use the full-width-row wrap heuristic there (never
    /// in sidebar/mod/chrome, where a full row is a label).
    pub(crate) terminal: bool,
    /// Shift held at press inside the output area: bounds
    /// span all split panes (#350). Plain press stays in
    /// the starting pane (#304); mode latches at press.
    pub(crate) cross_pane: bool,
}

impl Selection {
    pub(crate) fn is_drag(&self) -> bool {
        // A real mouse often drifts a cell between press and
        // release; that is still a click, not a text drag.
        // Only movement beyond one cell selects text (#59).
        self.anchor.0.abs_diff(self.head.0) > 1
            || self.anchor.1.abs_diff(self.head.1) > 1
    }
    fn clamp_point(&self, pt: (u16, u16)) -> (u16, u16) {
        match self.bounds {
            Some(b) if b.width > 0 && b.height > 0 => (
                pt.0.clamp(b.x, b.x + b.width - 1),
                pt.1.clamp(b.y, b.y + b.height - 1),
            ),
            _ => pt,
        }
    }
    /// (start, end) in reading order, so dragging up/left
    /// works; both ends clamped to the starting pane (#60).
    pub(crate) fn ordered(&self) -> ((u16, u16), (u16, u16)) {
        let anchor = self.clamp_point(self.anchor);
        let head = self.clamp_point(self.head);
        if (anchor.1, anchor.0) <= (head.1, head.0) {
            (anchor, head)
        } else {
            (head, anchor)
        }
    }
    /// Inclusive x-range selected on row `y` of a `width`-wide
    /// frame, or None if the row is outside the selection.
    /// First/last rows are partial; middle rows are full width.
    pub(crate) fn row_range(&self, y: u16, width: u16) -> Option<(u16, u16)> {
        if width == 0 {
            return None;
        }
        let ((sx, sy), (ex, ey)) = self.ordered();
        if y < sy || y > ey {
            return None;
        }
        // Middle rows span the starting pane's interior,
        // not the whole frame (#60).
        let (lo, hi) = match self.bounds {
            Some(b) if b.width > 0 => (b.x, (b.x + b.width - 1).min(width - 1)),
            _ => (0, width - 1),
        };
        Some(match (y == sy, y == ey) {
            (true, true) => (sx.clamp(lo, hi), ex.clamp(lo, hi)),
            (true, false) => (sx.clamp(lo, hi), hi),
            (false, true) => (lo, ex.clamp(lo, hi)),
            (false, false) => (lo, hi),
        })
    }
}

/// Soft-wrap map for the attached pane interior, captured
/// in draw() from the same frame copy extracts from: which
/// visual rows continue onto the next row with no hard line
/// break between them. The frame buffer alone cannot tell a
/// wrapped logical line from separate lines, so without this
/// a wrapped line copies with inserted newlines that were
/// not in the original content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectionWrap {
    pub(crate) area: ratatui::layout::Rect,
    /// One flag per row of `area`, top to bottom.
    pub(crate) wrapped: Vec<bool>,
}

impl SelectionWrap {
    /// Row `y` (selected through `x1`, next row selected from
    /// `next_x0`) continues onto the next row: the grid says
    /// it wraps, and the selection covers the seam. One cell
    /// of tolerance each side: selection bounds inset every
    /// border, while draw drops borderless outer edges, so
    /// bounds and grid area can differ by a column at the
    /// screen edge (and in zoom) without any grid cell
    /// between the selected spans going unselected. A
    /// selection in another pane/dock is further away than
    /// that and never joins.
    fn continues(&self, y: u16, x1: u16, next_x0: u16) -> bool {
        self.area.width > 0
            && y >= self.area.y
            && y < self.area.y + self.area.height
            && self
                .wrapped
                .get((y - self.area.y) as usize)
                .copied()
                .unwrap_or(false)
            && x1 + 1 >= self.area.x + self.area.width - 1
            && next_x0 <= self.area.x + 1
    }
}

/// Extract the selected text from a rendered buffer: symbols in
/// reading order, trailing spaces trimmed per hard line, hard
/// lines joined with `\n`. Rows the attached grid marks as
/// soft-wrapped join with no newline and no trimming, so a
/// wrapped logical line copies as the original single line.
/// The grid only knows wraps it streamed itself — attach
/// repaint and split-resize reflow lose the flags — so in a
/// terminal pane a row filled to the pane's right edge with
/// non-space, followed by a row starting non-space at the
/// left edge, also joins (the usual terminal heuristic; a
/// hard line exactly filling the pane width joins too, the
/// documented tradeoff). Sidebar/mod/chrome keep one newline
/// per visual row. Wide-char continuation cells (skip)
/// contribute nothing, so no space is invented after a wide
/// glyph.
pub(crate) fn selection_text(
    buffer: &ratatui::buffer::Buffer,
    sel: &Selection,
    wrap: Option<&SelectionWrap>,
    interiors: Option<&[ratatui::layout::Rect]>,
) -> String {
    let area = buffer.area;
    let ((_, sy), (_, ey)) = sel.ordered();
    // (row, x0, x1, raw text) per selected visual row.
    let mut rows: Vec<(u16, u16, u16, String)> = Vec::new();
    for y in sy..=ey.min(area.height.saturating_sub(1)) {
        let Some((x0, x1)) = sel.row_range(y, area.width) else {
            continue;
        };
        let mut line = String::new();
        if sel.cross_pane {
            // Cross-pane (#350): only pane-interior cells
            // copy — internal border columns and pane title
            // rows are not clipboard noise. Segments on one
            // visual row join with a single space; a row
            // with no selected interior cells adds nothing.
            let Some(interiors) = interiors else {
                continue;
            };
            let mut segment = String::new();
            let mut prev_x: Option<u16> = None;
            for x in x0..=x1 {
                let inside = interiors.iter().any(|r| {
                    x >= r.x && x < r.x + r.width
                        && y >= r.y && y < r.y + r.height
                });
                if !inside {
                    continue;
                }
                if prev_x.is_some_and(|px| x > px + 1) {
                    let seg = segment.trim_end();
                    if !seg.is_empty() {
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(seg);
                    }
                    segment.clear();
                }
                let cell = &buffer[(area.x + x, area.y + y)];
                if !cell.skip {
                    segment.push_str(cell.symbol());
                }
                prev_x = Some(x);
            }
            if prev_x.is_none() {
                continue;
            }
            let seg = segment.trim_end();
            if !seg.is_empty() {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(seg);
            }
        } else {
            for x in x0..=x1 {
                let cell = &buffer[(area.x + x, area.y + y)];
                if !cell.skip {
                    line.push_str(cell.symbol());
                }
            }
        }
        rows.push((y, x0, x1, line));
    }
    // Trailing blank rows are frame padding, not content;
    // a blank row in the middle is an original empty line.
    while rows
        .last()
        .is_some_and(|(_, _, _, l)| l.trim_end().is_empty())
    {
        rows.pop();
    }
    let mut text = String::new();
    for (i, (y, x0, x1, line)) in rows.iter().enumerate() {
        let next = rows.get(i + 1);
        let continues = next.is_some_and(|(ny, nx0, nx1, nline)| {
            *ny == y + 1
                && ((wrap.is_some_and(|w| w.continues(*y, *x1, *nx0))
                        && (!sel.cross_pane
                            || wrap.is_some_and(|w| {
                                *x0 >= w.area.x
                                    && *x1 < w.area.x + w.area.width
                                    && *nx0 >= w.area.x
                                    && *nx1 < w.area.x + w.area.width
                            })))
                    || (!sel.cross_pane
                        && sel.terminal
                        && sel.bounds.is_some_and(|b| {
                            b.width > 0
                                && *x1 == b.x + b.width - 1
                                && *nx0 == b.x
                        })
                        && line.chars().last().is_some_and(|c| c != ' ')
                        && nline.chars().next().is_some_and(|c| c != ' ')))
        });
        if continues {
            // Wrapped row: keep every cell exactly as drawn,
            // join straight onto the next row.
            text.push_str(line);
        } else {
            text.push_str(line.trim_end());
            if next.is_some() {
                text.push('\n');
            }
        }
    }
    text
}

/// Highlight the selection in-place (reversed video) after the
/// frame is drawn; symbols are untouched, so extraction from
/// the same buffer still yields the plain text.
pub(crate) fn highlight_selection(buffer: &mut ratatui::buffer::Buffer, sel: &Selection) {
    let area = buffer.area;
    let ((_, sy), (_, ey)) = sel.ordered();
    for y in sy..=ey.min(area.height.saturating_sub(1)) {
        let Some((x0, x1)) = sel.row_range(y, area.width) else {
            continue;
        };
        for x in x0..=x1 {
            buffer[(area.x + x, area.y + y)].modifier.insert(Modifier::REVERSED);
        }
    }
}

/// OSC 52 clipboard-set escape. Terminal support varies (some
/// terminals disable it, tmux needs `set-clipboard on`); the
/// status bar reports the copy, Shift+drag is the fallback.
pub(crate) fn osc52_copy(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", graphics::base64_encode(text.as_bytes()))
}

/// Copy the selection from the last rendered frame to the
/// clipboard via OSC 52. Returns the status-bar message.
/// Takes the frame buffer captured inside the draw closure:
/// after `Terminal::draw` returns, ratatui has swapped buffers
/// and `current_buffer_mut()` is the reset next frame, not the
/// one on screen.
pub(crate) fn copy_selection(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<Stdout>>,
    frame: Option<&ratatui::buffer::Buffer>,
    wrap: Option<&SelectionWrap>,
    interiors: Option<&[ratatui::layout::Rect]>,
    sel: &Selection,
) -> String {
    let text = frame
        .map(|b| selection_text(b, sel, wrap, interiors))
        .unwrap_or_default();
    let chars = text.chars().count();
    let backend = terminal.backend_mut();
    let _ = backend.write_all(osc52_copy(&text).as_bytes());
    let _ = backend.flush();
    format!("copied {chars} chars (OSC 52)")
}

/// Open an https URL in the default browser (validated by
/// ratatui-shell). `$HERDR_RTUI_OPEN_CMD` overrides the opener
/// (tests / headless); never goes through a shell — Windows
/// uses rundll32/FileProtocolHandler, not `cmd /C start`
/// (#87, see ratatui_shell::open_url_command).
pub(crate) fn open_url(url: &str) -> Result<(), String> {
    ratatui_shell::validate_open_url(url)?;
    let override_cmd = std::env::var("HERDR_RTUI_OPEN_CMD").ok();
    let (prog, args) = ratatui_shell::open_url_command(
        std::env::consts::OS,
        url,
        override_cmd.as_deref(),
    );
    let mut cmd = std::process::Command::new(prog);
    cmd.args(args);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("open browser failed: {e}"))
}

/// Copy + open the prefilled report-issue URL for this
/// session (diagnostics included, home redacted). Shared by
/// the ≡ menu item and any mod button with action
/// `report_issue` (tab-bar button removed, refs #398).
pub(crate) fn report_issue_effects(
    args: &Args,
    snap: &hc::Snapshot,
) -> Vec<ratatui_shell::HostEffect> {
    let home = std::env::var("HOME").ok();
    let url = report_issue_url(&report_markdown(args, snap, home.as_deref()));
    vec![
        ratatui_shell::HostEffect::CopyText(url.clone()),
        ratatui_shell::HostEffect::OpenUrl(url),
    ]
}

/// Rate limit + coalescing for `herdr.notify`: at most one
/// shown notification per window; extras are counted and
/// reported on the next admitted one, never queued to spam
/// later. Pure (clock injected) for tests.
#[derive(Default)]
pub(crate) struct NotifyLimiter {
    last_shown: Option<std::time::Instant>,
    coalesced: u32,
}

pub(crate) const NOTIFY_WINDOW: std::time::Duration = std::time::Duration::from_secs(2);

impl NotifyLimiter {
    /// Some(status) if this notification is shown now.
    pub(crate) fn admit(
        &mut self,
        title: &str,
        body: &str,
        now: std::time::Instant,
    ) -> Option<String> {
        if let Some(last) = self.last_shown {
            if now.duration_since(last) < NOTIFY_WINDOW {
                self.coalesced = self.coalesced.saturating_add(1);
                return None;
            }
        }
        self.last_shown = Some(now);
        let text = match (title.is_empty(), body.is_empty()) {
            (false, false) => format!("{title} — {body}"),
            (false, true) => title.to_string(),
            _ => body.to_string(),
        };
        let extra = if self.coalesced > 0 {
            format!(" (+{} coalesced)", self.coalesced)
        } else {
            String::new()
        };
        self.coalesced = 0;
        Some(format!("notify: {text}{extra}"))
    }
}

/// Bell + OSC 9 desktop notification. Mod text is stripped
/// of control characters so it cannot inject escapes.
pub(crate) fn osc9_notify(title: &str, body: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_string()
    };
    let (title, body) = (clean(title), clean(body));
    let text = match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}: {body}"),
        (false, true) => title,
        _ => body,
    };
    format!("\x07\x1b]9;{text}\x07")
}

/// Execute host effects queued by a mod: copy via OSC 52,
/// open https URLs, notify via status + bell/OSC 9
/// (rate-limited). Returns (status message, quit requested):
/// a mod `cx.quit()` must reach the loop at every call site,
/// never be swallowed as a status line.
pub(crate) fn execute_effects(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<Stdout>>,
    effects: Vec<ratatui_shell::HostEffect>,
    notify_limiter: &mut NotifyLimiter,
) -> (Option<String>, bool) {
    let mut msgs = Vec::new();
    let mut quit = false;
    for effect in effects {
        match effect {
            ratatui_shell::HostEffect::CopyText(text) => {
                let chars = text.chars().count();
                let backend = terminal.backend_mut();
                let _ = backend.write_all(osc52_copy(&text).as_bytes());
                let _ = backend.flush();
                msgs.push(format!("copied {chars} chars (OSC 52)"));
            }
            ratatui_shell::HostEffect::OpenUrl(url) => match open_url(&url) {
                Ok(()) => msgs.push("opened issue page in browser".into()),
                Err(e) => msgs.push(e),
            },
            ratatui_shell::HostEffect::Notify { title, body } => {
                if let Some(msg) = notify_limiter.admit(
                    &title,
                    &body,
                    std::time::Instant::now(),
                ) {
                    let backend = terminal.backend_mut();
                    let _ = backend
                        .write_all(osc9_notify(&title, &body).as_bytes());
                    let _ = backend.flush();
                    msgs.push(msg);
                }
            }
            // Overlay effects (#192) need the stack + mod data;
            // the TUI loop intercepts them before this runs.
            ratatui_shell::HostEffect::OpenOverlay { .. }
            | ratatui_shell::HostEffect::CloseOverlay(_) => {
                msgs.push("overlay effect outside TUI loop (dropped)".into());
            }
            ratatui_shell::HostEffect::HandoverState(state) => {
                CM_HANDOVER.store(
                    match state.as_str() {
                        "running" => 1,
                        "waiting" => 2,
                        "error" => 3,
                        _ => 0,
                    },
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
            ratatui_shell::HostEffect::Quit => quit = true,
            // CloseSelf needs the issuing session (dock vs
            // overlay id); the TUI loop intercepts it.
            ratatui_shell::HostEffect::CloseSelf => {
                msgs.push("close effect outside TUI loop (dropped)".into());
            }
            // SetBadge needs the issuing session as owner
            // (#355); the TUI loop intercepts it.
            ratatui_shell::HostEffect::SetBadge(_) => {
                msgs.push("badge effect outside TUI loop (dropped)".into());
            }
            ratatui_shell::HostEffect::RunCommand { name, .. } => {
                msgs.push(format!("{name} failed: run outside TUI loop (dropped)"));
            }
            // Capture needs loop state (rect/selection/probe);
            // the TUI loop intercepts it (refs #468).
            ratatui_shell::HostEffect::XWindowCapture { .. }
            | ratatui_shell::HostEffect::XWindowStop => {
                msgs.push("x-window capture outside TUI loop (dropped)".into());
            }
        }
    }
    (
        if msgs.is_empty() { None } else { Some(msgs.join("; ")) },
        quit,
    )
}


/// Which mod session issued a host request. Deliveries are
/// dropped when the generation no longer matches (hot
/// reload / mod switch) or the overlay closed — settling a
/// fresh session's promise with an old session's result
/// would be wrong, and the dead session's promise simply
/// never settles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RequestTarget {
    Dock { generation: u64 },
    Overlay { id: String, generation: u64 },
    /// Backend panel instance (refs #686 async slice):
    /// one per mod name in the headless panel host.
    Panel { name: String, generation: u64 },
}

#[derive(Clone)]
pub(crate) struct HostRequestJob {
    pub(crate) target: RequestTarget,
    pub(crate) request: ratatui_shell::HostRequest,
    pub(crate) socket: Option<PathBuf>,
    pub(crate) live: bool,
    /// Workdir captured at submit (selected terminal cwd,
    /// else process cwd): `herdr.worktree` derives its repo
    /// from this, never from mod-supplied params.
    pub(crate) workdir: Option<PathBuf>,
    /// Host worktree root (settings `worktrees.directory`,
    /// else `<rtui_home>/worktrees`; empty = unconfigured).
    pub(crate) worktree_root: PathBuf,
    /// herdr-cm config path (host-derived): llmComplete
    /// reads providers/budgets + api_key_env refs from it.
    pub(crate) llm_config_path: PathBuf,
    /// Discovered hc binary for the upstream argv form
    /// `hc(args[])` (pure B, refs #417): the same binary
    /// rtui discovery resolved, never mod-supplied.
    pub(crate) hc_binary: Option<PathBuf>,
    /// True for `--check` jobs: upstream check loads the
    /// mod for real, `hc(args)` included.
    pub(crate) checking: bool,
    /// Web publish bridge context (refs #794): daemon
    /// target + version + brain-stamped source
    /// (`mod:<name>`, host-derived, never mod-supplied).
    /// None = web ops reject by name.
    pub(crate) web: Option<WebJobContext>,
}

#[derive(Clone)]
pub(crate) struct WebJobContext {
    pub(crate) target: crate::web::DaemonTarget,
    pub(crate) version: String,
    pub(crate) source: String,
}

/// Worktree root for `herdr.worktree`: settings
/// `worktrees.directory` wins, else `<rtui_home>/worktrees`
/// (empty when there is no rtui home — the op then errors
/// clearly instead of writing somewhere cwd-relative).
pub(crate) fn worktree_root(cfg: &config::Config) -> PathBuf {
    if let Some(dir) = &cfg.worktrees_directory {
        return dir.clone();
    }
    if cfg.rtui_home.as_os_str().is_empty() {
        PathBuf::new()
    } else {
        cfg.rtui_home.join("worktrees")
    }
}

/// herdr-cm config path: $HERDR_CM_HOME, else
/// $XDG_CONFIG_HOME/herdr-cm, else ~/.config/herdr-cm.
pub(crate) fn llm_config_path() -> PathBuf {
    if let Some(home) = std::env::var_os("HERDR_CM_HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join("config.toml");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("herdr-cm/config.toml");
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(home).join(".config/herdr-cm/config.toml")
}

pub(crate) struct HostRequestDone {
    pub(crate) target: RequestTarget,
    pub(crate) id: u64,
    pub(crate) result: Result<String, String>,
}

/// Bounded worker pool for async host requests
/// (`herdr.hc` / `herdr.worktree` / `herdr.llmComplete` /
/// `herdr.exec`):
/// 8 workers, at most 64 submitted-not-done; excess is
/// rejected immediately (delivered as an error), never
/// queued without bound. Results return on mpsc and are
/// delivered on the TUI thread (JS is single-threaded).
pub(crate) struct HostRequestDispatcher {
    job_tx: std::sync::mpsc::Sender<HostRequestJob>,
    done_rx: std::sync::mpsc::Receiver<HostRequestDone>,
    pub(crate) outstanding: usize,
}

pub(crate) const HOST_REQUEST_WORKERS: usize = 8;
pub(crate) const HOST_REQUEST_MAX_OUTSTANDING: usize = 64;
/// Serialized hc result cap before delivery to JS.
pub(crate) const HC_RESULT_CAP: usize = 256 * 1024;

impl HostRequestDispatcher {
    pub(crate) fn new() -> Self {
        let (job_tx, job_rx) =
            std::sync::mpsc::channel::<HostRequestJob>();
        let (done_tx, done_rx) =
            std::sync::mpsc::channel::<HostRequestDone>();
        let job_rx = std::sync::Arc::new(std::sync::Mutex::new(job_rx));
        for _ in 0..HOST_REQUEST_WORKERS {
            let job_rx = job_rx.clone();
            let done_tx = done_tx.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let rx = match job_rx.lock() {
                        Ok(rx) => rx,
                        Err(_) => return,
                    };
                    match rx.recv() {
                        Ok(job) => job,
                        Err(_) => return,
                    }
                };
                let result = execute_host_request(&job);
                let _ = done_tx.send(HostRequestDone {
                    target: job.target,
                    id: job.request.id,
                    result,
                });
            });
        }
        HostRequestDispatcher {
            job_tx,
            done_rx,
            outstanding: 0,
        }
    }

    /// Queue one request. Err(done) = rejected immediately
    /// (over cap); the caller delivers it right away.
    pub(crate) fn submit(
        &mut self,
        target: RequestTarget,
        request: ratatui_shell::HostRequest,
        socket: Option<PathBuf>,
        live: bool,
        workdir: Option<PathBuf>,
        worktree_root: PathBuf,
        llm_config_path: PathBuf,
        hc_binary: Option<PathBuf>,
        web: Option<WebJobContext>,
    ) -> Result<(), HostRequestDone> {
        if self.outstanding >= HOST_REQUEST_MAX_OUTSTANDING {
            return Err(HostRequestDone {
                target,
                id: request.id,
                result: Err(format!(
                    "herdr.{}: too many host requests outstanding (max {HOST_REQUEST_MAX_OUTSTANDING})",
                    request.op
                )),
            });
        }
        let job = HostRequestJob {
            target: target.clone(),
            request,
            socket,
            live,
            workdir,
            worktree_root,
            llm_config_path,
            hc_binary,
            checking: false,
            web,
        };
        let id = job.request.id;
        match self.job_tx.send(job) {
            Ok(()) => {
                self.outstanding += 1;
                Ok(())
            }
            Err(_) => Err(HostRequestDone {
                target,
                id,
                result: Err("herdr.hc: host request dispatcher stopped".into()),
            }),
        }
    }

    pub(crate) fn drain_done(&mut self) -> Vec<HostRequestDone> {
        let mut out = Vec::new();
        while let Ok(done) = self.done_rx.try_recv() {
            self.outstanding = self.outstanding.saturating_sub(1);
            out.push(done);
        }
        out
    }
}

/// Per-method timeout caps (ms): (default, max). A mod may
/// ask for less via opts.timeoutMs; asking for more is
/// clamped to the cap, never honoured past it.
pub(crate) fn hc_timeout_cap(method: &str) -> Option<(u64, u64)> {
    match method {
        "terminal.list" => Some((5_000, 5_000)),
        "terminal.read" => Some((2_000, 5_000)),
        "terminal.run" => Some((15_000, 15_000)),
        // Wait is the long pole (worker completion); the cap
        // matches herdr-cm's default total script budget.
        "terminal.wait" => Some((60_000, 300_000)),
        _ => None,
    }
}

/// Validate a typed hc request: allowlisted method only,
/// per-method param shape, unknown fields rejected (never
/// forwarded on a guess). Generic exec/run and unverified
/// methods (#71 machine.exec, network.invite.*,
/// terminal.run --on/machine) stay rejected.
pub(crate) fn validate_hc_request(
    params_json: &str,
) -> Result<(String, serde_json::Value, u64), String> {
    let v: serde_json::Value = serde_json::from_str(params_json)
        .map_err(|e| format!("herdr.hc: bad request params: {e}"))?;
    let method = v
        .get("method")
        .and_then(|m| m.as_str())
        .ok_or("herdr.hc: method is required")?
        .to_string();
    let (default_timeout, max_timeout) = hc_timeout_cap(&method)
        .ok_or_else(|| {
            format!(
                "herdr.hc({method:?}) is not allowed in herdr-rtui: typed allowlist is terminal.run, terminal.wait, terminal.read, terminal.list (unverified methods are not sent, #71)"
            )
        })?;
    let timeout_ms = v
        .get("timeout_ms")
        .and_then(|t| t.as_u64())
        .map(|t| t.clamp(1, max_timeout))
        .unwrap_or(default_timeout);
    let params = v
        .get("params")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let obj = params
        .as_object()
        .ok_or("herdr.hc: params must be an object")?;
    let reject_unknown = |allowed: &[&str]| -> Result<(), String> {
        for key in obj.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(format!(
                    "herdr.hc({method}): unknown param {key:?} rejected (allowed: {})",
                    allowed.join(", ")
                ));
            }
        }
        Ok(())
    };
    let terminal = |obj: &serde_json::Map<String, serde_json::Value>| {
        obj.get("terminal")
            .and_then(|t| t.as_str())
            .filter(|t| !t.is_empty() && t.len() <= 256)
            .map(str::to_string)
            .ok_or_else(|| {
                format!("herdr.hc({method}): params.terminal (non-empty string) is required")
            })
    };
    let string_map = |name: &str,
                      value: &serde_json::Value|
     -> Result<(), String> {
        let map = value.as_object().ok_or_else(|| {
            format!("herdr.hc({method}): params.{name} must be an object of strings")
        })?;
        if map.len() > 64 {
            return Err(format!(
                "herdr.hc({method}): params.{name} over 64 entries"
            ));
        }
        for (k, val) in map {
            if k.is_empty()
                || k.len() > 128
                || val.as_str().is_none_or(|s| s.len() > 4096)
            {
                return Err(format!(
                    "herdr.hc({method}): params.{name} entries must be short strings"
                ));
            }
        }
        Ok(())
    };
    match method.as_str() {
        "terminal.list" => reject_unknown(&[])?,
        "terminal.read" => {
            reject_unknown(&["terminal", "lines"])?;
            terminal(obj)?;
            if let Some(lines) = obj.get("lines") {
                if lines.as_u64().is_none_or(|n| n > 1000) {
                    return Err(
                        "herdr.hc(terminal.read): params.lines must be an integer 0..=1000"
                            .into(),
                    );
                }
            }
        }
        "terminal.wait" => {
            reject_unknown(&["terminal"])?;
            terminal(obj)?;
        }
        "terminal.run" => {
            // Verified shape: argv xor line, cwd/env/labels/
            // parent. `machine` (--on) is unverified (#71)
            // and rejected like any unknown field.
            reject_unknown(&["argv", "line", "cwd", "env", "labels", "parent"])?;
            match (obj.get("argv"), obj.get("line")) {
                (Some(argv), None) => {
                    let argv = argv.as_array().ok_or(
                        "herdr.hc(terminal.run): params.argv must be an array of strings",
                    )?;
                    if argv.is_empty() || argv.len() > 64 {
                        return Err(
                            "herdr.hc(terminal.run): params.argv must have 1..=64 entries"
                                .into(),
                        );
                    }
                    for arg in argv {
                        if arg.as_str().is_none_or(|s| s.len() > 4096) {
                            return Err(
                                "herdr.hc(terminal.run): params.argv entries must be strings up to 4096 chars"
                                    .into(),
                            );
                        }
                    }
                }
                (None, Some(line)) => {
                    if line.as_str().is_none_or(|s| s.is_empty() || s.len() > 8192) {
                        return Err(
                            "herdr.hc(terminal.run): params.line must be a non-empty string up to 8192 chars"
                                .into(),
                        );
                    }
                }
                _ => {
                    return Err(
                        "herdr.hc(terminal.run): exactly one of params.argv / params.line is required"
                            .into(),
                    );
                }
            }
            if let Some(cwd) = obj.get("cwd") {
                if cwd.as_str().is_none_or(|s| s.is_empty() || s.len() > 4096) {
                    return Err(
                        "herdr.hc(terminal.run): params.cwd must be a non-empty string"
                            .into(),
                    );
                }
            }
            if let Some(env) = obj.get("env") {
                string_map("env", env)?;
            }
            if let Some(labels) = obj.get("labels") {
                string_map("labels", labels)?;
            }
            if let Some(parent) = obj.get("parent") {
                if parent.as_str().is_none_or(|s| s.is_empty() || s.len() > 256) {
                    return Err(
                        "herdr.hc(terminal.run): params.parent must be a non-empty string"
                            .into(),
                    );
                }
            }
        }
        _ => unreachable!("allowlist checked above"),
    }
    Ok((method, params, timeout_ms))
}

/// Cap a serialized host-request result before delivery to
/// JS (256 KiB, hc and worktree alike). Oversize rejects,
/// never silently truncates.
pub(crate) fn cap_host_result(
    op: &str,
    value: &serde_json::Value,
) -> Result<String, String> {
    let json = value.to_string();
    if json.len() > HC_RESULT_CAP {
        return Err(format!(
            "herdr.{op}: result over {} KiB cap ({} bytes) — narrow the request (e.g. fewer read lines)",
            HC_RESULT_CAP / 1024,
            json.len()
        ));
    }
    Ok(json)
}

pub(crate) fn cap_hc_result(value: &serde_json::Value) -> Result<String, String> {
    cap_host_result("hc", value)
}

/// Owner string for `herdr.child` sessions (refs #812),
/// derived host-side from the mod session target — never
/// mod-supplied. Hosts sweep stale owners each drain so
/// reload/switch/close kills the process group.
pub(crate) fn child_owner(target: &RequestTarget) -> String {
    match target {
        RequestTarget::Dock { generation } => {
            format!("dock:{generation}")
        }
        RequestTarget::Overlay { id, generation } => {
            format!("overlay:{id}:{generation}")
        }
        RequestTarget::Panel { name, generation } => {
            format!("panel:{name}:{generation}")
        }
    }
}

/// Execute one host request on a worker thread. Demo / no
/// socket rejects clearly; nothing is faked.
pub(crate) fn execute_host_request(job: &HostRequestJob) -> Result<String, String> {
    if job.request.op.starts_with("child") {
        // Child sessions (refs #812): spawn/write/close/
        // kill ack here; lines/exit stream back through
        // ratatui_shell::child::drain_events on the host
        // thread. Same demo/live gate as exec.
        if !job.live {
            return Err(
                "herdr.child is not available in demo (no live hc); \
                 demo/snapshot/check never spawn"
                    .into(),
            );
        }
        let owner = child_owner(&job.target);
        let params = &job.request.params;
        return match job.request.op.as_str() {
            "childSpawn" => {
                let workdir = job
                    .workdir
                    .clone()
                    .or_else(|| std::env::current_dir().ok())
                    .unwrap_or_else(|| PathBuf::from("."));
                let ctx = ratatui_shell::child::ChildContext {
                    workdir,
                    live: job.live,
                };
                ratatui_shell::child::spawn(&owner, params, &ctx)
            }
            "childWrite" => {
                ratatui_shell::child::write(&owner, params)
            }
            "childClose" => {
                ratatui_shell::child::close(&owner, params)
            }
            "childKill" => {
                ratatui_shell::child::kill(&owner, params)
            }
            other => Err(format!("herdr.{other}: unknown host request op")),
        };
    }
    if job.request.op == "exec" {
        // Same demo/live gate as hc (also enforced in JS
        // and in exec::execute): demo never spawns. The
        // result is not put through the 256 KiB hc cap —
        // exec has its own upstream 8 MiB/stream cap.
        if !job.live {
            return Err(
                "herdr.exec is not available in demo (no live hc)"
                    .into(),
            );
        }
        let workdir = job
            .workdir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let ctx = ratatui_shell::exec::ExecContext {
            workdir,
            live: job.live,
        };
        let result =
            ratatui_shell::exec::execute(&job.request.params, &ctx)?;
        return Ok(result.to_string());
    }
    if job.request.op == "worktree" {
        // Same demo/live gate as hc (also enforced in JS and
        // in worktree::execute): demo never touches git.
        if !job.live {
            return Err(
                "herdr.worktree is not available in demo (no live hc)"
                    .into(),
            );
        }
        let workdir = job
            .workdir
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let ctx = ratatui_shell::worktree::WorktreeContext {
            workdir,
            root: job.worktree_root.clone(),
            live: job.live,
        };
        let result = ratatui_shell::worktree::execute(
            &job.request.params,
            &ctx,
        )?;
        return cap_host_result("worktree", &result);
    }
    if job.request.op == "llmComplete" {
        if !job.live {
            return Err(
                "herdr.llmComplete is not available in demo (no live hc)"
                    .into(),
            );
        }
        let ctx = ratatui_shell::llm::LlmContext {
            config_path: job.llm_config_path.clone(),
            live: job.live,
        };
        let result =
            ratatui_shell::llm::execute(&job.request.params, &ctx)?;
        return cap_host_result("llmComplete", &result);
    }
    if job.request.op == "bundle" {
        // Same demo/live gate as exec (also enforced in JS
        // and in bundle::execute): demo never fetches or
        // writes a bundle. No 256 KiB result cap — bundle
        // read has its own 8 MiB hard cap host-side.
        if !job.live {
            return Err(
                "herdr.bundle is not available in demo (no live hc)"
                    .into(),
            );
        }
        let ctx = ratatui_shell::bundle::BundleContext {
            live: job.live,
        };
        let result =
            ratatui_shell::bundle::execute(&job.request.params, &ctx)?;
        return Ok(result.to_string());
    }
    if job.request.op == "httpGet" {
        // GET-only forge/board fetch (refs #795): token
        // by env-var name, host-side Authorization.
        if !job.live {
            return Err(
                "herdr.httpGet is not available in demo (no live hc)".into(),
            );
        }
        let ctx = ratatui_shell::http_get::HttpGetContext { live: job.live };
        let result =
            ratatui_shell::http_get::execute(&job.request.params, &ctx)?;
        return Ok(result.to_string());
    }
    if matches!(
        job.request.op.as_str(),
        "webPublish" | "webWaitAction" | "webAckAction"
    ) {
        // Mod -> web bridge (refs #794): forward to the
        // daemon brain over the owner-only headless
        // socket; source is host-stamped from the mod
        // identity. wait-action blocks this worker until
        // a click / expiry / timeout (capped), the same
        // contract as the publish-card CLI --wait.
        if !job.live {
            return Err(format!(
                "herdr.{} is not available in demo (no live hc)",
                job.request.op
            ));
        }
        let web = job.web.as_ref().ok_or_else(|| {
            format!(
                "herdr.{}: no daemon brain context (web disabled?)",
                job.request.op
            )
        })?;
        crate::web::ensure_daemon(&web.target, &web.version)?;
        let params: serde_json::Value =
            serde_json::from_str(&job.request.params).map_err(|e| {
                format!("herdr.{}: bad params: {e}", job.request.op)
            })?;
        let req = match job.request.op.as_str() {
            "webPublish" => serde_json::json!({
                "id": 1, "type": "publish-plan",
                "items": params.get("items").cloned().unwrap_or_default(),
                "ttl_secs": params.get("ttl_secs").cloned().unwrap_or_default(),
                "note": params.get("note").cloned().unwrap_or_default(),
            }),
            "webWaitAction" => serde_json::json!({
                "id": 1, "type": "wait-action",
                "card": params.get("card").cloned().unwrap_or_default(),
                "timeout_ms": params.get("timeout_ms")
                    .and_then(|v| v.as_u64()).unwrap_or(120_000).min(600_000),
            }),
            _ => serde_json::json!({
                "id": 1, "type": "ack-action",
                "card": params.get("card").cloned().unwrap_or_default(),
            }),
        };
        let wait_secs = if job.request.op == "webWaitAction" {
            params
                .get("timeout_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(120_000)
                .min(600_000)
                / 1000
                + 10
        } else {
            10
        };
        let reply = crate::web::daemon_request_timeout(
            &web.target,
            &web.source,
            req,
            wait_secs,
        )?;
        if reply.get("type").and_then(|v| v.as_str()) == Some("error") {
            return Err(reply
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("daemon error")
                .to_string());
        }
        return cap_host_result(&job.request.op, &reply);
    }
    if job.request.op != "hc" {
        return Err(format!(
            "herdr.{}: unknown host request op",
            job.request.op
        ));
    }
    // Upstream argv form (pure B, refs #417): exec the
    // discovered hc binary like herdr-app; every
    // command/flag passes through. Live TUI or --check
    // (upstream check runs real); demo/snapshot never
    // reach here (JS gate + no dispatcher there).
    let argv_form = serde_json::from_str::<serde_json::Value>(
        &job.request.params,
    )
    .ok()
    .and_then(|v| v.get("argv").cloned());
    if let Some(argv) = argv_form {
        if !job.live && !job.checking {
            return Err(
                "herdr.hc is not available in demo (no live hc)".into(),
            );
        }
        let items = argv.as_array().ok_or(
            "herdr.hc(args): args must be an array of strings",
        )?;
        if items.len() > 256 {
            return Err(
                "herdr.hc(args): args over 256 entries".into(),
            );
        }
        let mut args = Vec::new();
        for item in items {
            // Upstream strings() drops non-strings; the JS
            // binding already did, host repeats it.
            if let Some(s) = item.as_str() {
                if s.len() > 16_384 || s.contains('\0') {
                    return Err(
                        "herdr.hc(args): arg over 16384 chars or contains NUL"
                            .into(),
                    );
                }
                args.push(s.to_string());
            }
        }
        let program = job.hc_binary.as_ref().ok_or(
            "cannot run hc: no hc binary found (checked hc_path, $HC_BIN, core setting, PATH + usual install dirs, beside herdr-rtui, login-shell PATH) — install hc or set hc_path/core; herdr-rtui --debug shows the trace",
        )?;
        let result = ratatui_shell::exec::execute_hc(
            program,
            &args,
            &config::user_home(),
            job.socket.as_deref(),
        )?;
        // No 256 KiB typed cap: upstream 8 MiB/stream
        // already bounded it inside execute_hc.
        return Ok(result.to_string());
    }
    let (method, params, timeout_ms) =
        validate_hc_request(&job.request.params)?;
    if !job.live {
        return Err("herdr.hc is not available in demo (no live hc)".into());
    }
    let socket = job
        .socket
        .as_ref()
        .ok_or("herdr.hc: no hc socket (demo)")?;
    #[cfg(any(unix, windows))]
    {
        let result = hc::rpc_call(socket, &method, params, timeout_ms)?;
        cap_hc_result(&result)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (method, params, timeout_ms, socket);
        Err("herdr.hc: no hc transport on this platform".into())
    }
}
