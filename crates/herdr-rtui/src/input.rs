//! Input: hotkey/program key dispatch, alt-direction,
//! input row, text width, prefix labels, mod input
//! cycling, refusal hints, event-refresh timing and
//! key-dispatch resolution.
//!
//! Principle: Input.
//! Class: identity.
//! Boundary: mode is a kind of focus; plain typing is never stolen in TYPE and COMMAND keys never leak to the pane; prefix/help come from real config.
//! Stock upstream: works — configurable prefix, only prefix+q quits.

use crate::{config, hc, App};
use crate::{Frame, KeyCode, KeyModifiers, Line, Modifier, Paragraph, Span, SplitDir, Style, blocked_indices, color, cycle_stack, leave_space_stack, stack_active, stack_indices};
use std::time::Duration;

/// Registered hotkey spec as the user presses it:
/// `prefix+.` -> `Ctrl+B .` (configured prefix named).
pub(crate) fn pretty_mod_hotkey(spec: &str, cfg: &config::Config) -> String {
    match spec.strip_prefix("prefix+") {
        Some(rest) => format!("{} {rest}", prefix_label(&cfg.prefix)),
        None => spec.to_string(),
    }
}

/// hc `terminal.keys` name for a key event, when one exists.
/// Recovery keys (enter/esc/tab/arrows/ctrl+c) and, in locked
/// mode, plain chars go to the program through this — a
/// paste-guard TUI that swallows the Enter after a
/// `terminal.send` paste can still be submitted/interrupted.
pub(crate) fn hc_key_name(key: &crossterm::event::KeyEvent) -> Option<String> {
    use crossterm::event::{KeyCode, KeyModifiers};
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    // Modifiers are part of the name (refs #452): an
    // Alt+Up pass-through must not reach the program as
    // plain `up`. Shift on a char is already in the glyph.
    let named = |base: &str| {
        let mut s = String::new();
        if ctrl {
            s.push_str("ctrl+");
        }
        if alt {
            s.push_str("alt+");
        }
        if shift {
            s.push_str("shift+");
        }
        s.push_str(base);
        s
    };
    Some(match key.code {
        KeyCode::Enter => named("enter"),
        KeyCode::Esc => named("esc"),
        KeyCode::Tab => named("tab"),
        KeyCode::BackTab => "shift+tab".into(),
        KeyCode::Backspace => named("backspace"),
        KeyCode::Delete => named("delete"),
        KeyCode::Up => named("up"),
        KeyCode::Down => named("down"),
        KeyCode::Left => named("left"),
        KeyCode::Right => named("right"),
        KeyCode::Home => named("home"),
        KeyCode::End => named("end"),
        KeyCode::PageUp => named("pageup"),
        KeyCode::PageDown => named("pagedown"),
        KeyCode::Char(' ') if !ctrl && !alt => "space".into(),
        KeyCode::Char(c) if ctrl || alt => {
            let mut s = String::new();
            if ctrl {
                s.push_str("ctrl+");
            }
            if alt {
                s.push_str("alt+");
            }
            s.push(c.to_ascii_lowercase());
            s
        }
        KeyCode::Char(c) => c.to_string(),
        _ => return None,
    })
}

/// Send named keys to the selected terminal off-thread;
/// returns the status-bar feedback. Demo/no-socket is honest:
/// keys are not delivered and the feedback says so.
pub(crate) fn dispatch_program_keys(
    snap: &hc::Snapshot,
    app: &App,
    keys: Vec<String>,
    tx: &std::sync::mpsc::Sender<String>,
) -> String {
    if let Some(pin) = app.pin_unavailable(snap) {
        return format!(
            "{}\u{b7}{} unavailable \u{2014} {} not delivered",
            pin.machine,
            pin.name,
            keys.join("+")
        );
    }
    if !snap.live {
        return format!("{} not delivered (demo)", keys.join("+"));
    }
    if app
        .selected_address(snap)
        .is_some_and(|a| hc::is_pending_address(&a))
    {
        return format!("{} not delivered (starting shell\u{2026})", keys.join("+"));
    }
    let (Some(socket), Some(address)) = (snap.socket.clone(), app.selected_address(snap)) else {
        return format!("{} not delivered (no hc socket)", keys.join("+"));
    };
    let label = keys.join("+");
    let sent_label = label.clone();
    let tx = tx.clone();
    std::thread::spawn(move || {
        let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        let msg = match hc::send_keys(&socket, &address, &refs) {
            Ok(()) => format!("sent {sent_label} to {address}"),
            Err(e) => format!("keys failed: {e}"),
        };
        let _ = tx.send(msg);
    });
    format!("sending {label}…")
}


/// Display label for a chord (`Alt+Shift+↓`, `prefix+n`).
pub(crate) fn chord_label(chord: &config::Chord) -> String {
    let mut s = String::new();
    if chord.prefix {
        s.push_str("prefix+");
    }
    if chord.ctrl {
        s.push_str("Ctrl+");
    }
    if chord.alt {
        s.push_str("Alt+");
    }
    if chord.shift {
        s.push_str("Shift+");
    }
    if chord.cmd {
        s.push_str("Cmd+");
    }
    s.push_str(match chord.key.as_str() {
        "up" => "\u{2191}",
        "down" => "\u{2193}",
        "left" => "\u{2190}",
        "right" => "\u{2192}",
        "pageup" => "PgUp",
        "pagedown" => "PgDn",
        "esc" => "Esc",
        "enter" => "Enter",
        "tab" => "Tab",
        " " => "Space",
        other => other,
    });
    s
}


/// Jump: next/prev blocked index from `selected`,
/// wrapping; None when nobody is blocked.
/// Alt+Shift+1..9 digit: terminals send shifted symbol
/// (!@#...) or digit+SHIFT; accept both.
/// Alt+1..9 (no shift): switch tab by displayed
/// number; pins left, other tabs, main unnumbered
/// anchored right beside the live/demo marker.
/// Alt+PgUp/PgDn: not built in (refs #452 follow-up) —
/// the program's chord, delivered as-is from Pane focus.
pub(crate) fn alt_page(key: &crossterm::event::KeyEvent) -> bool {
    key.modifiers == KeyModifiers::ALT
        && matches!(
            key.code,
            crossterm::event::KeyCode::PageUp | crossterm::event::KeyCode::PageDown
        )
}

pub(crate) fn alt_digit(key: &crossterm::event::KeyEvent) -> Option<usize> {
    if !key.modifiers.contains(KeyModifiers::ALT)
        || key.modifiers.contains(KeyModifiers::SHIFT) {
        return None;
    }
    let crossterm::event::KeyCode::Char(c) = key.code else { return None };
    ('1'..='9').contains(&c).then(|| c as usize - '1' as usize)
}

pub(crate) fn alt_shift_digit(key: &crossterm::event::KeyEvent) -> Option<usize> {
    if !key.modifiers.contains(KeyModifiers::ALT) {
        return None;
    }
    let crossterm::event::KeyCode::Char(c) = key.code else { return None };
    if let Some(i) = "!@#$%^&*(".find(c) {
        return Some(i);
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) && ('1'..='9').contains(&c) {
        return Some(c as usize - '1' as usize);
    }
    None
}

pub(crate) fn blocked_jump(snap: &hc::Snapshot, selected: usize, dir: i32) -> Option<usize> {
    let blocked = blocked_indices(snap);
    if blocked.is_empty() {
        return None;
    }
    if dir > 0 {
        Some(
            *blocked
                .iter()
                .find(|&&i| i > selected)
                .unwrap_or(&blocked[0]),
        )
    } else {
        Some(
            *blocked
                .iter()
                .rev()
                .find(|&&i| i < selected)
                .unwrap_or(blocked.last().unwrap()),
        )
    }
}

/// Built-in Alt direction chords (refs #452): one scheme
/// per layer — Alt+Up/Down stacked pane, Alt+Left/Right
/// tab, Alt+Shift+Up/Down space (within machine),
/// Alt+Shift+Left/Right machine. Alt+PgUp/PgDn removed
/// (some terminals send only ESC for it); blocked jump
/// is Ctrl+j + strip click. Exact modifier matching:
/// Alt-only and Alt+Shift are distinct; Ctrl/Super/Meta
/// combos are never stolen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AltDir {
    StackNext,
    StackPrev,
    TabNext,
    TabPrev,
    SpaceNext,
    SpacePrev,
    MachineNext,
    MachinePrev,
}

pub(crate) fn alt_direction(key: &crossterm::event::KeyEvent) -> Option<AltDir> {
    use crossterm::event::KeyCode;
    let alt_only = key.modifiers == KeyModifiers::ALT;
    let alt_shift = key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT);
    Some(match (key.code, alt_only, alt_shift) {
        (KeyCode::Down, true, _) => AltDir::StackNext,
        (KeyCode::Up, true, _) => AltDir::StackPrev,
        (KeyCode::Right, true, _) => AltDir::TabNext,
        (KeyCode::Left, true, _) => AltDir::TabPrev,
        (KeyCode::Down, _, true) => AltDir::SpaceNext,
        (KeyCode::Up, _, true) => AltDir::SpacePrev,
        (KeyCode::Right, _, true) => AltDir::MachineNext,
        (KeyCode::Left, _, true) => AltDir::MachinePrev,
        _ => return None,
    })
}

pub(crate) fn alt_direction_action(dir: AltDir) -> config::Action {
    match dir {
        AltDir::StackNext => config::Action::StackNext,
        AltDir::StackPrev => config::Action::StackPrev,
        AltDir::TabNext => config::Action::TabNext,
        AltDir::TabPrev => config::Action::TabPrev,
        AltDir::SpaceNext => config::Action::SpaceNext,
        AltDir::SpacePrev => config::Action::SpacePrev,
        AltDir::MachineNext => config::Action::MachineNext,
        AltDir::MachinePrev => config::Action::MachinePrev,
    }
}

/// Is there anything for this chord to switch to? When
/// not, the chord passes to the program untouched
/// (stack off / 1 pane, 1 tab, 1 space, 1 machine)
/// instead of being stolen for a no-op (refs #452).
pub(crate) fn alt_direction_can_switch(dir: AltDir, app: &App, snap: &hc::Snapshot) -> bool {
    match dir {
        AltDir::StackNext | AltDir::StackPrev => {
            stack_active(app, snap)
                && stack_indices(app, snap).is_some_and(|v| v.len() >= 2)
        }
        AltDir::TabNext | AltDir::TabPrev => app.tabs.len() >= 2,
        AltDir::SpaceNext | AltDir::SpacePrev => {
            app.spaces_in_machine(snap, &app.current_machine(snap)).len() >= 2
        }
        AltDir::MachineNext | AltDir::MachinePrev => {
            app.machines_with_spaces(snap).len() >= 2
        }
    }
}

/// What an Alt direction chord does in this state.
/// Pass-through only reaches the program from Pane focus
/// (the typing target); from Sidebar/Mod the chord is
/// consumed with a hint, never run as its plain key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AltOutcome {
    Switch,
    PassToProgram,
    NothingToSwitch,
}

/// Why an Alt direction chord has nothing to switch to,
/// named in the pass-through status hint so a silent
/// pass-through is never indistinguishable from a
/// broken chord (refs #452 follow-up).
pub(crate) fn alt_pass_reason(dir: AltDir, app: &App, snap: &hc::Snapshot) -> &'static str {
    match dir {
        AltDir::StackNext | AltDir::StackPrev => {
            if app.zoom.is_some() {
                "zoomed"
            } else if stack_indices(app, snap).is_none() {
                "no focused stack"
            } else {
                "1 pane"
            }
        }
        AltDir::TabNext | AltDir::TabPrev => "1 tab",
        AltDir::SpaceNext | AltDir::SpacePrev => "1 space",
        AltDir::MachineNext | AltDir::MachinePrev => "1 machine",
    }
}

pub(crate) fn alt_pass_hint(
    dir: AltDir,
    key: &crossterm::event::KeyEvent,
    app: &App,
    snap: &hc::Snapshot,
) -> String {
    let label = chord_for_key(key)
        .map(|c| chord_label(&c))
        .unwrap_or_default();
    format!("{label} \u{2192} program ({})", alt_pass_reason(dir, app, snap))
}

pub(crate) fn alt_direction_outcome(
    dir: AltDir,
    app: &App,
    snap: &hc::Snapshot,
) -> AltOutcome {
    if alt_direction_can_switch(dir, app, snap) {
        AltOutcome::Switch
    } else if app.typing(snap) {
        AltOutcome::PassToProgram
    } else {
        AltOutcome::NothingToSwitch
    }
}

/// Modal landing after an action (refs #525 slice 1).
/// Spawn/picker/rename landings are set at their sites
/// (a refused spawn must not TYPE); this covers the
/// sticky COMMAND categories: navigation, close, focus
/// cycle/spatial, overlays, and chrome/view toggles.
/// ModeType/ModeCommand/Focus/LockedToggle/SendPrefix/
/// Draft/Mod/RunCommand/Unsupported/Disabled/Quit and
/// the spawn family keep the mode their handler set.
pub(crate) fn mode_after_action(action: &config::Action, app: &mut App, snap: &hc::Snapshot) {
    use config::Action as A;
    match action {
        A::SelectNext
        | A::SelectPrev
        | A::SelectIndex(_)
        | A::SpaceNext
        | A::SpacePrev
        | A::MachineNext
        | A::MachinePrev
        | A::StackNext
        | A::StackPrev
        | A::BlockedNext
        | A::BlockedPrev
        | A::SpaceSelect(_)
        | A::Unfocus
        | A::FocusNext
        | A::FocusPrev
        | A::FocusLeft
        | A::FocusDown
        | A::FocusUp
        | A::FocusRight
        | A::TabNext
        | A::TabPrev
        | A::TabSelect(_)
        | A::CloseTab
        | A::CloseTabOnly
        | A::CloseTabKill(_)
        | A::KillPane(_)
        | A::Help
        | A::Menu
        | A::ModPicker
        | A::PanePicker
        | A::MovePicker
        | A::CloseMod
        | A::ZoomToggle
        | A::StackToggle
        | A::FloatToggle
        | A::DebugToggle
        | A::PinToggle
        | A::BookmarkToggle
        | A::ToggleSidebar
        | A::LayoutSwitch(_)
        | A::Refresh
        | A::Redraw
        | A::ReloadConfig
        | A::ReportIssue => app.enter_command(snap),
        _ => {}
    }
}

/// Unknown COMMAND key hint (refs #525): the key is
/// consumed, never leaked to the pane, and the hint
/// names the TYPE route + help.
pub(crate) fn unknown_command_hint(
    key: &crossterm::event::KeyEvent,
    cfg: &config::Config,
) -> String {
    let label = chord_for_key(key)
        .map(|c| chord_label(&c))
        .unwrap_or_else(|| match key.code {
            KeyCode::Char(c) => c.to_string(),
            other => format!("{other:?}").to_lowercase(),
        });
    format!(
        "COMMAND: no binding for {label} \u{2014} i type \u{b7} ?ask \u{b7} /commands \u{b7} {} ? help",
        prefix_label(&cfg.prefix)
    )
}

/// Run a direction action (Alt default, keys.json, mod
/// hotkey, or herdr.run all land the same way): focus
/// lands in the pane, zoom exits, status names the
/// target. None when there is nothing to switch to —
/// the Alt route passes the chord to the program then;
/// an explicitly bound action reports it honestly.
pub(crate) fn apply_direction_action(
    action: &config::Action,
    app: &mut App,
    snap: &hc::Snapshot,
) -> Option<String> {
    match action {
        config::Action::StackNext => cycle_stack(app, snap, true),
        config::Action::StackPrev => cycle_stack(app, snap, false),
        config::Action::TabNext | config::Action::TabPrev => {
            // switch_tab exits a space stack (refs
            // #644); a failed cycle (1 tab) keeps it.
            if !app.cycle_tab(*action == config::Action::TabNext, snap) {
                return None;
            }
            app.zoom = None;
            app.land_command(snap);
            Some(app.tab_label())
        }
        config::Action::SpaceNext | config::Action::SpacePrev => {
            let id = app.cycle_space(snap, *action == config::Action::SpaceNext)?;
            // A landed cycle leaves a space stack; a
            // failed one (1 space) keeps it (refs #644).
            leave_space_stack(app);
            // Landing outside a pin tab leaves it, like
            // the blocked jump (refs #452).
            app.force_leave_pin_tab(snap);
            app.zoom = None;
            app.land_command(snap);
            // Always machine·space: a machine change is
            // never silent.
            Some(format!("space {}\u{b7}{}", id.machine, id.name))
        }
        config::Action::MachineNext | config::Action::MachinePrev => {
            let id = app.cycle_machine_direction(
                snap,
                *action == config::Action::MachineNext,
            )?;
            leave_space_stack(app);
            app.force_leave_pin_tab(snap);
            app.zoom = None;
            app.land_command(snap);
            Some(format!("space {}\u{b7}{}", id.machine, id.name))
        }
        config::Action::BlockedNext | config::Action::BlockedPrev => {
            let dir = if *action == config::Action::BlockedNext { 1 } else { -1 };
            let idx = blocked_jump(snap, app.selected, dir)?;
            app.selected = idx;
            app.force_leave_pin_tab(snap);
            app.zoom = None;
            app.land_command(snap);
            Some(format!("needs you: {}", snap.terminals[idx].label))
        }
        _ => None,
    }
}


/// Row for the input line inside the output pane: directly
/// under the last output line, never separated by blank rows
/// (#58 follow-up). When output fills the pane, the last
/// interior row is reserved for input and output scrolls.
pub(crate) fn input_row_y(inner: ratatui::layout::Rect, output_len: usize) -> Option<u16> {
    if inner.height == 0 {
        return None;
    }
    let shown = output_len.min(inner.height.saturating_sub(1) as usize);
    Some(inner.y + shown as u16)
}


/// Longest prompt line we recognize (#284). hc screens are
/// 200 cells wide, so a prompt can legitimately run to that
/// (user@host plus a deep/versioned directory easily passes
/// the old 80-char cap, which left the real prompt in the
/// output and put a synthetic `$ ` row — and the cursor —
/// on a new line below it). The character/token guards below
/// still reject prices, history lines, and sentences.
pub(crate) const MAX_PROMPT_CHARS: usize = 200;

/// Parse a prompt-only last output line as PS1 (#96):
/// `$`, `#`, `~ #`, `user@host:~$`, `[user@host dir]$`,
/// `bash-5.2$`. Returns it with one trailing space. A normal
/// shell prompt is the input row — no placeholder text.
pub(crate) fn parse_shell_prompt(line: &str) -> Option<String> {
    let s = line.trim_end();
    let last = s.chars().last()?;
    if !matches!(last, '$' | '#' | '%') || s.chars().count() > MAX_PROMPT_CHARS {
        return None;
    }
    if s.len() == 1 {
        return Some(format!("{s} "));
    }
    // Prompt-ish characters only; reject sentences/prices.
    if !s.chars().all(|c| c.is_alphanumeric()
        || matches!(c, ' ' | '_' | '-' | '.' | '/' | '~' | ':' | '@' | '[' | ']' | '(' | ')' | '$' | '#' | '%'))
    {
        return None;
    }
    let body = s[..s.len() - last.len_utf8()].trim_end();
    if body.is_empty() || body.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let tokens: Vec<&str> = body.split_whitespace().collect();
    if tokens.last().is_some_and(|t| t.chars().all(|c| c.is_ascii_digit())) {
        return None; // "total 100$" is a price, not PS1
    }
    let promptish = body.contains('@') || body.contains('~')
        || body.contains('/') || body.contains(':')
        || body.starts_with('[') || tokens.len() <= 2;
    if !promptish || tokens.len() > 3 {
        return None;
    }
    Some(format!("{s} "))
}

/// Prompt for the selected terminal plus how many output
/// lines to display above it. When the terminal's last
/// non-blank line is its shell prompt (real hc shell:
/// `~ #`), that line *becomes* the input row instead of
/// being duplicated above it. Otherwise fall back to `$ `,
/// or `# ` when this process runs as root.
pub(crate) fn shell_prompt(output: &[String]) -> (String, usize) {
    if let Some(i) = output.iter().rposition(|l| !l.trim().is_empty()) {
        if let Some(prompt) = parse_shell_prompt(&output[i]) {
            return (prompt, i);
        }
    }
    let root = ["USER", "LOGNAME"].iter()
        .any(|k| std::env::var(k).is_ok_and(|v| v == "root"));
    (if root { "# ".into() } else { "$ ".into() }, output.len())
}

/// Cells the prompt may take in an input row of `width`
/// (#284): everything except a minimum typing room (typed
/// text scrolls horizontally past that, cursor always
/// visible), with a half-width floor so very narrow panes
/// still show the prompt tail beside some typing room.
/// The old half-pane cap truncated even prompts that fit
/// in full, leaving the cursor short of the prompt's end.
pub(crate) fn prompt_budget(width: u16) -> usize {
    const MIN_TYPING_CELLS: usize = 12;
    let width = width as usize;
    width
        .saturating_sub(MIN_TYPING_CELLS)
        .max(width / 2)
        .max(2)
}

/// The terminal input line, drawn *inside* the
/// terminal/output pane directly under the output (#58) —
/// PS1 prompt ($ / # / user@host:~$), typed text, cursor —
/// never in the bottom status bar.
/// Long lines scroll horizontally to keep the cursor visible.
/// Returns the cursor cell (for the real terminal cursor)
/// when the pane is focused.
pub(crate) fn draw_input_row(
    f: &mut Frame,
    area: ratatui::layout::Rect,
    app: &App,
    cfg: &config::Config,
    prompt: &str,
    typing: bool,
) -> Option<(u16, u16)> {
    if area.width < 3 || area.height == 0 {
        return None;
    }
    // Cursor/accent only in TYPE (refs #525); in COMMAND
    // the draft stays visible but dim, no cursor.
    let focused = typing;
    let accent = color(&cfg.palette.accent);
    let fg = color(&cfg.palette.foreground);
    // Shell-like (#287): no whole-line highlight — a plain
    // shell paints prompt + typed text + cursor on the normal
    // background, and a full-width selection fill reads as
    // selected text (worst at wide browser-terminal sizes).
    // Focus shows as the accent prompt + reversed cursor cell
    // only; the fallback/demo row matches the live row.
    let bg = color(&cfg.palette.background);
    let prompt_style = if focused {
        Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(color(&cfg.palette.dim)).bg(bg)
    };
    let text_style = Style::default().fg(fg).bg(bg);
    let chars: Vec<char> = app.input.chars().collect();
    let cursor = app.input_cursor.min(chars.len());
    // PS1 prompt (#96, #284): show it in full, cursor at its
    // end, whenever it fits leaving typing room — like the
    // shell itself. Left-truncate (…@host:~$) only when the
    // prompt would crowd typing out on a narrow pane.
    let max_prompt = prompt_budget(area.width);
    let shown_prompt: String = if display_width(prompt) > max_prompt {
        // Tail kept within max_prompt cells (#108).
        truncate_left(prompt, max_prompt)
    } else {
        prompt.to_string()
    };
    let prompt_width = display_width(&shown_prompt);
    // Cells available for text+cursor after the prompt.
    let avail = (area.width as usize).saturating_sub(prompt_width).max(1);
    let mut start = cursor;
    let mut before_width = 0;
    while start > 0 {
        let w = char_width(chars[start - 1]);
        if before_width + w >= avail {
            break;
        }
        before_width += w;
        start -= 1;
    }
    let mut spans = vec![Span::styled(shown_prompt, prompt_style)];
    if chars.is_empty() {
        // Normal shell: prompt + cursor, no placeholder (#96).
        if focused {
            spans.push(Span::styled(
                " ",
                text_style.add_modifier(Modifier::REVERSED),
            ));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(bg)),
            area,
        );
        return focused.then_some((area.x + prompt_width as u16, area.y));
    }
    let before: String = chars[start..cursor].iter().collect();
    if !before.is_empty() {
        spans.push(Span::styled(before, text_style));
    }
    let cursor_char = chars.get(cursor).copied().unwrap_or(' ');
    spans.push(Span::styled(
        cursor_char.to_string(),
        if focused {
            text_style.add_modifier(Modifier::REVERSED)
        } else {
            Style::default().fg(color(&cfg.palette.dim)).bg(bg)
        },
    ));
    let mut after_end = (cursor + 1).min(chars.len());
    let mut used_width = before_width + char_width(cursor_char);
    while after_end < chars.len() {
        let w = char_width(chars[after_end]);
        if used_width + w > avail {
            break;
        }
        used_width += w;
        after_end += 1;
    }
    if cursor + 1 < after_end {
        let after: String = chars[cursor + 1..after_end].iter().collect();
        spans.push(Span::styled(after, text_style));
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(bg)),
        area,
    );
    focused.then_some((area.x + prompt_width as u16 + before_width as u16, area.y))
}

/// Short mod name for pane titles (#75): the mod directory
/// name for `mods/<name>/mod.js|main.js`, else the file stem
/// — never the full path (the path is in `--check`).
pub(crate) fn mod_short_name(path: &std::path::Path) -> String {
    let embedded = path.to_string_lossy().contains("(embedded)");
    let name = path.parent()
        .and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty() && n != "mods" && n != "." && n != "..")
        .unwrap_or_else(|| path.file_stem()
            .map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "mod".into()));
    if embedded {
        format!("{name} (embedded)")
    } else {
        name
    }
}

/// Terminal cell width of one char (#108): CJK/fullwidth glyphs take
/// two cells, combining/zero-width marks and controls take none.
pub(crate) fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7f..0xa0).contains(&cp) {
        return 0;
    }
    if matches!(
        cp,
        0x0300..=0x036f
            | 0x0483..=0x0489
            | 0x0591..=0x05bd
            | 0x0610..=0x061a
            | 0x064b..=0x065f
            | 0x0670
            | 0x06d6..=0x06dc
            | 0x0e31
            | 0x0e34..=0x0e3a
            | 0x0e47..=0x0e4e
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x200b..=0x200f
            | 0x20d0..=0x20f0
            | 0xfe00..=0xfe0f
            | 0xfe20..=0xfe2f
            | 0xfeff
    ) {
        return 0;
    }
    if matches!(
        cp,
        0x1100..=0x115f
            | 0x2e80..=0x303e
            | 0x3041..=0x33ff
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xa000..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe10..=0xfe19
            | 0xfe30..=0xfe6f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300..=0x1f64f
            | 0x1f900..=0x1f9ff
            | 0x20000..=0x2fffd
            | 0x30000..=0x3fffd
    ) {
        return 2;
    }
    1
}

pub(crate) fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// Keep the tail of `text` within `width` cells, prefixing an ellipsis (#108).
pub(crate) fn truncate_left(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let w = char_width(c);
        if used + w > width - 1 {
            break;
        }
        kept.push(c);
        used += w;
    }
    kept.reverse();
    std::iter::once('…').chain(kept).collect()
}

/// Truncate to `width` cells with a trailing ellipsis, so text
/// never jams mid-word against a border (self-review nonsense).
pub(crate) fn ellipsize(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = char_width(c);
        if used + w > width - 1 {
            break;
        }
        out.push(c);
        used += w;
    }
    out + "…"
}

/// Display name for the configured prefix chord (#152):
/// ctrl-b -> Ctrl+B, ctrl-shift-p -> Ctrl+Shift+P. The prefix
/// is configurable (`"prefix"` in settings.json, default
/// ctrl+b), so hints/help must name the configured chord,
/// never a hard-coded Ctrl+B.
/// Config-form prefix spec (`ctrl+b`), as written in
/// settings.json — `describe()` spells it `ctrl-b`, which is
/// display text, not a settings value mods can compare.
pub(crate) fn prefix_spec(prefix: &config::Chord) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if prefix.ctrl {
        parts.push("ctrl");
    }
    if prefix.alt {
        parts.push("alt");
    }
    if prefix.shift {
        parts.push("shift");
    }
    if prefix.cmd {
        parts.push("cmd");
    }
    parts.push(&prefix.key);
    parts.join("+")
}

pub(crate) fn prefix_label(prefix: &config::Chord) -> String {
    prefix
        .describe()
        .split('-')
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Short prefix for space-expensive status/hover hints
/// (refs #398): plain Ctrl+`<char>` reads `^B` (so help is
/// `^B?`, 3 cells saved vs `Ctrl+B ?`); any other chord
/// keeps the full `prefix_label` so it stays honest.
/// Guide/menu/help-overlay notation stays `Ctrl+B`.
pub(crate) fn prefix_short_label(prefix: &config::Chord) -> String {
    let mut chars = prefix.key.chars();
    if prefix.ctrl && !prefix.alt && !prefix.shift && !prefix.cmd {
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return format!("^{}", c.to_uppercase());
        }
    }
    prefix_label(prefix)
}


/// Mod `input` key mapping (#413): one key -> one
/// `ModWatcher::input` op, matching the pane input line
/// (Ctrl+A/E/U/K/W). Esc (blur to pane) and Tab/Shift+Tab
/// (cycle fields) are host-handled, not ops. `None` =
/// swallow the key: while a field has keyboard, plain
/// typing is the field's, never sidebar/mod plain keys.
pub(crate) fn mod_input_op(
    key: &crossterm::event::KeyEvent,
    multiline: bool,
) -> Option<(&'static str, String)> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let op = |name: &'static str| Some((name, String::new()));
    match key.code {
        // Textarea: Enter is a newline; Ctrl+Enter submits,
        // Alt+Enter fallback (legacy terminals send Ctrl+J
        // for Ctrl+Enter, handled in the ctrl-char arm).
        KeyCode::Enter if multiline && (ctrl || alt) => op("submit"),
        KeyCode::Enter if multiline => op("newline"),
        KeyCode::Enter => op("submit"),
        KeyCode::Up if multiline => op("up"),
        KeyCode::Down if multiline => op("down"),
        KeyCode::Backspace => op("backspace"),
        KeyCode::Delete => op("delete"),
        KeyCode::Left => op("left"),
        KeyCode::Right => op("right"),
        KeyCode::Home => op("home"),
        KeyCode::End => op("end"),
        KeyCode::Char(c) if ctrl && !alt => match c.to_ascii_lowercase() {
            'a' => op("home"),
            'e' => op("end"),
            'u' => op("kill_line"),
            'k' => op("kill_to_end"),
            'w' => op("delete_word"),
            'j' if multiline => op("submit"),
            _ => None,
        },
        KeyCode::Char(c)
            if !key.modifiers.intersects(
                KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
            ) =>
        {
            Some(("insert", c.to_string()))
        }
        _ => None,
    }
}

/// Next/prev mod `input` field id in render order (#413),
/// wrapping. `None` when the mod renders no fields.
pub(crate) fn mod_input_cycle(
    node: &ratatui_shell::UiNode,
    current: &str,
    forward: bool,
) -> Option<String> {
    let ids = node.input_ids();
    if ids.is_empty() {
        return None;
    }
    let pos = ids.iter().position(|id| id == current).unwrap_or(0);
    let next = if forward {
        (pos + 1) % ids.len()
    } else {
        (pos + ids.len() - 1) % ids.len()
    };
    Some(ids[next].clone())
}

/// Status hint when `prefix+x`/`prefix+shift+x` can close
/// nothing (last tab, no split). Semantics are unchanged —
/// x closes the split pane, else the tab, never the mod
/// dock — so with a mod shown the hint must say that and
/// name the way to close the mod (picker None row), or the
/// key reads as dead. `prefix` is the configured chord's
/// display name (`Ctrl+B` by default), never hard-coded.
pub(crate) fn close_nothing_hint(mod_shown: bool, prefix: &str) -> String {
    if mod_shown {
        format!("last tab · x won't close mod — {prefix} m → None")
    } else {
        format!("last tab — {prefix} c opens another")
    }
}

/// Refusal feedback for `prefix+v`/`prefix+-` when the
/// split cannot happen honestly (#293). There is no
/// pane-count limit and nothing is ever evicted; a
/// target outside the active tab's tree is not refused
/// — the split follows the visible pane to its own
/// tab (refs #630, see `prepare_split`), and the size
/// check runs against that landing tree. A split is
/// refused before anything spawns only when a
/// resulting pane would be smaller than 8x4 cells at
/// the current size. `output`
/// is the current terminal-pane area (None when a mod
/// fills the main area); `prefix` is the configured
/// chord's display name, never hard-coded.
/// Space stack is view-only (refs #556): explicit
/// split beside/below (keys, menu, chrome buttons,
/// drag edge, pane picker, mod pane.split) is refused
/// with feedback naming the `~` exit — never a silent
/// tab split-tree mutation. `prefix+c` stays the spawn
/// door (joins the stack expanded, tree untouched).
pub(crate) fn space_stack_view_only_refusal() -> String {
    "split refused \u{2014} space stack view-only; ~ exits, then split"
        .into()
}

pub(crate) fn split_refusal(
    app: &App,
    target: &str,
    dir: SplitDir,
    output: Option<ratatui::layout::Rect>,
    bordered: bool,
    prefix: &str,
) -> Option<String> {
    if app.space_stack.is_some() {
        return Some(space_stack_view_only_refusal());
    }
    let (mut tree, stacked) = app.split_landing(target);
    let output = match output {
        Some(output) => output,
        None => {
            return Some(
                "split refused \u{2014} no terminal pane area (mod fills main); close the mod first, nothing spawned"
                    .into(),
            )
        }
    };
    if !tree.split(target, dir, "\u{0}new-pane") {
        return Some("split refused \u{2014} target pane not in this tab".into());
    }
    // Visible geometry after the split (refs #723):
    // plain leaves + each stack's expanded pane. A
    // stack slot loses its capped title block, so the
    // expanded height is what must stay usable;
    // collapsed panes are never 1-row rects.
    let _ = stacked; // landing tree already migrated
    // Only panes this split creates/shrinks decide
    // refusal (refs #723): pre-existing tiny leaves
    // elsewhere (home/main column, unavailable slots)
    // must not block splitting a huge visible pane.
    // Collapsed stack target: its slot rect is the
    // stack's active pane rect — include it so the
    // title-block height check still applies.
    let slot = tree.stack_for(target).map(|(_, active)| active.to_string());
    for (address, r) in tree.rects(output, bordered)
        .into_iter()
        .filter(|(a, _)| a == target || a == "\u{0}new-pane"
            || slot.as_deref() == Some(a.as_str())) {
        let title_block = match tree.stack_for(&address) {
            Some((panes, _)) => {
                let n = panes.len().saturating_sub(1);
                let cap = ((r.height / 2) as usize).max(1).min(n);
                if n <= cap { n } else { cap }
            }
            None => 0,
        };
        if r.width < 8 || r.height.saturating_sub(title_block as u16) < 4 {
            return Some(format!(
                "pane too small to split here \u{2014} each pane needs 8x4 cells; widen the terminal or close a pane ({prefix} x), nothing spawned"
            ));
        }
    }
    None
}


/// Foreground-only hc events coalesce to at most one
/// re-snapshot per this interval (refs #564): hc emits
/// them ~2/s while things change, and a root-shell `cd`
/// (a foreground change) must still move its pane
/// promptly, so the interval stays at the cd budget.
/// Other event kinds refresh at once.
pub(crate) const EVENT_REFRESH_MIN: Duration = Duration::from_millis(500);

pub(crate) fn event_refresh_now(
    last_refresh: Option<std::time::Instant>,
    now: std::time::Instant,
    foreground_only: bool,
) -> bool {
    if !foreground_only {
        return true;
    }
    last_refresh
        .is_none_or(|last| now.duration_since(last) >= EVENT_REFRESH_MIN)
}

/// Two snapshots show the same thing (refs #564): an
/// event re-snapshot that changed nothing must not
/// re-read outputs, rebuild mod data, or redraw.
/// Diagnostics/stale are bookkeeping, not display.
pub(crate) fn snapshot_same(a: &hc::Snapshot, b: &hc::Snapshot) -> bool {
    a.live == b.live
        && a.source == b.source
        && a.socket == b.socket
        && a.terminals == b.terminals
        && a.machines == b.machines
}




pub(crate) fn chord_for_key(key: &crossterm::event::KeyEvent) -> Option<config::Chord> {
    // Normalize like parse_chord (#83): uppercase implies
    // shift, a shifted glyph (`}`, `?`) is base+shift whether
    // or not the terminal reported SHIFT with it.
    let mut implied_shift = false;
    let name = match key.code {
        KeyCode::Char(c) => {
            if c.is_uppercase() {
                implied_shift = true;
                c.to_lowercase().collect()
            } else if let Some(base) = config::shifted_symbol_base(c) {
                implied_shift = true;
                base.to_string()
            } else {
                c.to_string()
            }
        }
        KeyCode::Esc => "esc".into(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::BackTab => "tab".into(),
        KeyCode::Backspace => "backspace".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pageup".into(),
        KeyCode::PageDown => "pagedown".into(),
        KeyCode::F(n) => format!("f{n}"),
        _ => return None,
    };
    Some(config::Chord {
        prefix: false,
        ctrl: key.modifiers.contains(KeyModifiers::CONTROL),
        alt: key.modifiers.contains(KeyModifiers::ALT),
        shift: implied_shift
            || key.modifiers.contains(KeyModifiers::SHIFT)
            || matches!(key.code, KeyCode::BackTab),
        cmd: key.modifiers.contains(KeyModifiers::SUPER)
            || key.modifiers.contains(KeyModifiers::META),
        key: name,
    })
}

/// What one keypress means (#83): a dispatched binding always
/// consumes the key — it must never also run the built-in
/// handler or the selection keys.
#[derive(Debug, PartialEq)]
pub(crate) enum KeyDispatch {
    /// Run this action; skip every other handler.
    Action(config::Action),
    /// The prefix key: wait for the next key, swallow this one.
    Prefix,
    /// Prefix sequence with no binding: swallow, report it.
    Consumed(config::Chord),
    /// Prefix pending + Esc with no unfocus binding: cancel.
    PrefixCancel,
    /// No binding claimed the key: selection keys, Ctrl+C and
    /// the built-in handler may run.
    Fallthrough,
}

pub(crate) fn resolve_key_dispatch(
    chord: &config::Chord,
    prefix_pending: bool,
    focused: bool,
    prefix_chord: &config::Chord,
    has_prefix_bindings: bool,
    lookup: impl Fn(&config::Chord) -> Option<config::Action>,
) -> KeyDispatch {
    if prefix_pending {
        // prefix+prefix: literal prefix for the Pane,
        // reserved until raw attach (honest status, the
        // action handler must not fake delivery). A user
        // binding for the sequence still wins.
        if chord == prefix_chord {
            let mut pc = chord.clone();
            pc.prefix = true;
            if let Some(action) = lookup(&pc) {
                return KeyDispatch::Action(action);
            }
            return KeyDispatch::Action(config::Action::SendPrefix);
        }
        let mut pc = chord.clone();
        pc.prefix = true;
        return match lookup(&pc) {
            Some(action) => KeyDispatch::Action(action),
            // Esc cancels a pending prefix when no unfocus
            // binding claims it (core prefix+Esc unfocuses;
            // in Sidebar that is effectively a cancel).
            None if chord.key == "esc" && !chord.ctrl && !chord.alt && !chord.cmd => {
                KeyDispatch::PrefixCancel
            }
            None => KeyDispatch::Consumed(pc),
        };
    }
    if has_prefix_bindings && chord == prefix_chord {
        // An explicit binding for the prefix chord itself wins
        // over entering prefix mode (keys.json/mod choice).
        return match lookup(chord) {
            Some(action) => KeyDispatch::Action(action),
            None => KeyDispatch::Prefix,
        };
    }
    // While the pane is focused, plain typing is never stolen:
    // only the prefix key (above) and ctrl/alt/cmd chords are
    // intercepted.
    if !focused || chord.ctrl || chord.alt || chord.cmd {
        if let Some(action) = lookup(chord) {
            return KeyDispatch::Action(action);
        }
    }
    KeyDispatch::Fallthrough
}
