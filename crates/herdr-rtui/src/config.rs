//! herdr-app-like configuration.
//!
//! Verified against herdrdev/herdr-app master (2026-12-11):
//! - App home: `$HERDR_APP_HOME`, else `$XDG_CONFIG_HOME/herdr-app`,
//!   else `~/.config/herdr-app` (`src/mods.rs::app_dir`).
//! - `settings.json` — the person (`src/settings.rs::Person`):
//!   zoom, sounds, core, wsl, font/font_size/font_weight*,
//!   font_ligatures, terminal_rtl, terminal_line_height,
//!   terminal_cell_width, terminal_scroll_speed, ui_font,
//!   telemetry, clipboard_write, copy_on_select, pane_scrollbars,
//!   minimum_contrast, option_as_alt, appearance, updates, theme
//!   (name or `{light, dark}`), colors (token -> `#rrggbb`),
//!   layouts (per-layout choices), worktrees.directory.
//! - `keys.json` — scoped chord -> command
//!   (`defaults/keys.json`, `defaults/AGENTS.md` "Keys"): sections
//!   `global`, `terminal`, `layout:<name>`, `mod:<name>`; chords
//!   like `ctrl-shift-p`, `alt-j`, `cmd-,`; actions are command
//!   strings (`agent.next`, `pane.go:down`), `send:<text>`,
//!   `terminal`, or `{command, args}` objects.
//! - `themes/<name>.json` — `{background, foreground, selection,
//!   cursor?, ansi[16], colors?}`; presets graphite/ink/moss
//!   (dark) and paper (light) with the palettes in
//!   `src/settings.rs`.
//! - `layouts/<name>.json` — whole-window tree; its root look
//!   (theme/colors/font) cascades over settings.json. rtui reads
//!   only the root look + which mods the layout references.
//! - `mods/<name>/mod.js` (rtui) or `mods/<name>/main.js`
//!   (herdr-app style) + `mod.json` (`place`, `size`,
//!   `focusable`, `palette`, `link_handlers`, `overlay`).
//!   When both entry files exist, `main.js` wins (#132).
//!
//! Legacy herdr (herdrdev/herdr, the TUI) verified separately:
//! `~/.config/herdr/config.toml`, `[keys]` with a tmux-like prefix
//! (default `ctrl+b`, `prefix+q` detach, `prefix+n` new space, `prefix+,` rename space,
//! `prefix+h/j/k/l` pane focus, `prefix+v`/`prefix+minus` splits,
//! `prefix+z` zoom, `prefix+b` sidebar, `prefix+?` help,
//! `prefix+s` settings, `prefix+shift+r` reload config —
//! `src/config/model.rs::KeysConfig::default`). rtui does not
//! parse that TOML; the legacy bindings ship as a mod instead
//! (`mods/legacy-hotkeys/`), using the mod hotkey API.
//!
//! rtui layering, per key: CLI flag > rtui home
//! (`$HERDR_RTUI_HOME`, else `$XDG_CONFIG_HOME/herdr-rtui`, else
//! `~/.config/herdr-rtui`) > built-in defaults. The herdr-app home is an import source only (#132).
//! Its settings/keys/themes/layouts/mods are never read automatically — copy them into the rtui home to use them. The rtui home uses the same file names/format, plus rtui-only
//! settings keys (`mod`, `layout`, `session`, `socket`,
//! `sidebar_width`, `border_style`, `padding`, `show_tab_bar`,
//! `show_status_bar`, `show_sidebar`, `auto_launch_hc`,
//! `hc_path`, `icons`, `click_bar`, `space_color`,
//! `space_fold`, `sidebar_idle_panes`, `stack_default`, `motion`, `pane_graphics`, `mod_graphics`,
//! `paint_graphics`,
//! `debug_overlay`,
//! `space_colors`, `hotkeys`
//! enable/disable/remap). Unknown keys
//! are ignored and reported, never fatal; malformed files are
//! reported and that layer falls back to defaults.
//!
//! Principle: Honesty (primary), Fish shell style (secondary), Don't limit the user (secondary).
//! Class: generic-adoptable.
//! Boundary: upstream config/keys/mod shapes keep upstream meaning; rtui extensions are additive and marked, own home only, herdr-app home is import-only.
//! Stock upstream: works — herdr-app config loads; rtui extensions are ignored upstream.

use ratatui_shell::BorderStyle;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};


/// Directory of the running binary, if resolvable. Release
/// archives and the npm package ship `mods/` next to the binary
/// (`vendor/<target>/mods/...` for npm), so mod resolution must
/// look there, never in the cwd (#120; issue #62).
pub fn exe_dir() -> Option<PathBuf> {
    // Cached (refs #564): current_exe is a /proc/self/exe
    // readlink, and mod resolution asked every frame.
    static EXE_DIR: std::sync::OnceLock<Option<PathBuf>> =
        std::sync::OnceLock::new();
    EXE_DIR
        .get_or_init(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
        })
        .clone()
}

/// Mod entry files, in precedence order (#132): `main.js` is the
/// upstream canonical entry; `mod.js` is a legacy transition name.
/// Discovery, named resolution, and `--install-mod` all accept
/// both; when a directory has both, `main.js` wins.
pub const MOD_ENTRIES: [&str; 2] = ["main.js", "mod.js"];

/// First existing entry file in a mod directory, if any.
pub fn mod_entry(dir: &Path) -> Option<PathBuf> {
    MOD_ENTRIES
        .iter()
        .map(|entry| dir.join(entry))
        .find(|p| p.is_file())
}

/// Renamed bundled mods: old name -> current name (#213:
/// example-clock became braille-clock when paint-clock
/// landed, so the two clock versions say how they draw).
/// The old name keeps working everywhere a mod is named —
/// `--mod`, settings `"mod"`, `overlay_windows`, `mod_sizes`,
/// picker filter, `openOverlay`, `mod:<name>` key scope —
/// so existing settings do not break. An exact installed
/// copy under the old name still wins over the alias.
pub const MOD_ALIASES: &[(&str, &str)] = &[("example-clock", "braille-clock")];

/// Current name for a possibly-old mod name.
pub fn canonical_mod_name(name: &str) -> &str {
    MOD_ALIASES
        .iter()
        .find(|(old, _)| *old == name)
        .map(|(_, new)| *new)
        .unwrap_or(name)
}

/// True when `entry_name` is the mod `wanted` names, exactly
/// or through a rename alias (either direction: an installed
/// old-name copy also answers to the new name).
pub fn mod_name_is(entry_name: &str, wanted: &str) -> bool {
    entry_name == wanted || canonical_mod_name(entry_name) == canonical_mod_name(wanted)
}

/// Picker filter match (#213): substring on the entry name
/// or on any old alias of it, so typing `example-clock` (or
/// `example`) still finds braille-clock. `needle` is already
/// lowercased by the caller.
pub fn mod_name_matches_filter(entry_name: &str, needle: &str) -> bool {
    entry_name.to_lowercase().contains(needle)
        || MOD_ALIASES
            .iter()
            .any(|(old, new)| *new == entry_name && old.contains(needle))
}

/// Candidate files for a bundled/installed mod by name, in
/// order: next to the binary (`<exe_dir>/mods/<name>/`, the
/// npm/archive layout), one level up
/// (`<exe_dir>/../mods/<name>/`, e.g. `bin/` + `mods/`
/// siblings), then the rtui home only (#132): the herdr-app
/// home is an import source, never an implicit root. The cwd
/// is never searched (#120): a checkout's `mods/` runs only
/// via an explicit `--mod` path. Both entry names are tried
/// per root, `main.js` first.
pub fn named_mod_candidates(
    name: &str,
    exe_dir: Option<&Path>,
    rtui_home: &Path,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(dir) = exe_dir {
        roots.push(dir.to_path_buf());
        if let Some(parent) = dir.parent() {
            roots.push(parent.to_path_buf());
        }
    }
    if !rtui_home.as_os_str().is_empty() {
        roots.push(rtui_home.to_path_buf());
    }
    // Exact name first (an installed old-name copy wins),
    // then the rename-alias target (#213).
    let canonical = canonical_mod_name(name);
    let names: &[&str] = if canonical == name {
        &[name]
    } else {
        &[name, canonical]
    };
    let mut out: Vec<PathBuf> = Vec::new();
    for name in names {
        for root in &roots {
            for entry in MOD_ENTRIES {
                let cand = root.join("mods").join(name).join(entry);
                if !out.contains(&cand) {
                    out.push(cand);
                }
            }
        }
    }
    out
}

/// First existing candidate for a named mod, if any.
pub fn resolve_named_mod(
    name: &str,
    exe_dir: Option<&Path>,
    rtui_home: &Path,
) -> Option<PathBuf> {
    named_mod_candidates(name, exe_dir, rtui_home)
        .into_iter()
        .find(|c| c.exists())
}

/// Actions rtui can dispatch from a keybinding / mod hotkey.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Refresh,
    SelectNext,
    SelectPrev,
    SelectIndex(usize),
    Focus,
    Unfocus,
    /// Cycle focus Sidebar -> Mod -> Pane (#163 core
    /// `prefix+Tab`); plain Tab only cycles in Sidebar/Mod.
    FocusNext,
    FocusPrev,
    /// Spatial focus (#163 core `prefix+h/j/k/l`, legacy).
    FocusLeft,
    FocusDown,
    FocusUp,
    FocusRight,
    /// Toggle locked (essential Ctrl+g, both ways).
    LockedToggle,
    /// Modal TYPE (refs #525 slice 1): focus the selected
    /// pane and give plain keys to its program. Bindable
    /// as `mode_type`; plain `i`/Enter/click-in are the
    /// built-in COMMAND routes.
    ModeType,
    /// Modal COMMAND (refs #525 slice 1): plain keys drive
    /// rtui, never the pane program. Bindable as
    /// `mode_command`; the prefix and click-out are the
    /// built-in routes.
    ModeCommand,
    /// Smart Esc (refs #525): shell prompt -> COMMAND,
    /// program/full-screen/unknown -> Esc to program.
    /// Bindable as `smart_esc`; plain Esc in TYPE is the
    /// built-in route.
    SmartEsc,
    /// HANDOVER toggle (refs #525): prefix+o gives the
    /// focused pane to the agent writer / hand back to
    /// TYPE human writer. Bindable as `handover`.
    Handover,
    /// Literal prefix to the Pane (`prefix+prefix`): raw
    /// bytes when attached, honest no-delivery in fallback.
    SendPrefix,
    ToggleSidebar,
    Help,
    /// Reload config files (legacy `prefix+shift+r`).
    ReloadConfig,
    /// Copy prefilled report-issue URL + open it in browser.
    ReportIssue,
    /// Open the TUI mod picker overlay (#175, core
    /// `prefix+m` when no pinned mods are configured):
    /// switch mods without restart.
    ModPicker,
    /// Toggle the first pinned mod dock (refs #557, core
    /// `prefix+m` when pinned mods are configured;
    /// bindable as `pinned_mod` in keys.json).
    PinnedMod,
    /// Open the dir mod for the focused pane's directory
    /// (refs #576, core `prefix+d` only when `dir_mods`
    /// are configured; bindable as `dir_mod` in keys.json).
    DirMod,
    /// Open the click-bar menu (#301 M1 chrome,
    /// `prefix+=`): same actions as the clickable bar.
    Menu,
    /// Full-screen zoom toggle (prefix+z): view state only.
    ZoomToggle,
    /// Stack view toggle (prefix+shift+s, refs #351):
    /// view-only stack over the tab's existing split tree.
    /// `prefix+s` stays legacy settings, never claimed here.
    StackToggle,
    /// Floatable pane toggle (prefix+f, refs #667): the
    /// focused terminal pane detaches from the split
    /// tree into a floating window over the tiled area;
    /// toggling again returns it to its exact slot.
    /// One float per tab; bindable as `float_toggle`.
    FloatToggle,
    /// Debug overlay toggle (prefix+shift+d, refs #470):
    /// temporary DBG panel; session-only, separate from
    /// the `--debug` hc-discovery trace.
    DebugToggle,
    /// Flag/unflag the layout, or pin/unpin a single
    /// pane as a tab (prefix+shift+p; refs #631/#394).
    PinToggle,
    /// Force full redraw/repaint (prefix+ctrl+r).
    Redraw,
    /// Switch layout (#194, core `prefix+shift+l`, upstream
    /// `layout.switch`): None cycles to the next layout,
    /// Some(name) switches to that layout. `prefix+l` stays
    /// spatial focus-right (#163).
    LayoutSwitch(Option<String>),
    /// New terminal pane: spawn a shell terminal, select +
    /// focus it in the current tab (full terminal pane).
    NewTerminal,
    /// New tab (#97): spawn a shell terminal in a new
    /// switchable tab and focus it. Menu `+` / `≡` menu and
    /// mod `tab.new` land here — always a real tab, even
    /// while stacked (refs #427).
    NewTab,
    /// `prefix+c` (refs #723): always a new stacked pane
    /// in this tab, focused-based — joins the focused
    /// stack, or turns a plain pane's slot into a stack.
    /// Never a new tab (menu `+` does that).
    NewTabOrStackPane,
    /// New stacked pane (refs #723): same focused-based
    /// placement as `prefix+c`. `≡` menu mouse path.
    NewStackPane,
    /// Cycle tabs (`Alt+Right`/`Alt+Left` default, refs
    /// #459: default `prefix+n`/`p` tab-cycle removed —
    /// `prefix+n` is new space, `prefix+p` released;
    /// `tab.next`/`tab.prev` stay bindable in keys.json).
    TabNext,
    TabPrev,
    /// Name the focused thing (`prefix+n`, refs #497):
    /// space row -> space label, pane -> pane name.
    /// Display only; nothing is created. Action name
    /// `space_new` kept for keys.json compat.
    SpaceNew,
    /// Rename the current space inline (`prefix+,`,
    /// refs #459; also double-click the sidebar name).
    SpaceRename,
    /// Name picker (`prefix+Shift+N`, refs #497):
    /// space / pane / tab(layout) menu, then inline
    /// rename of the picked label.
    NamePicker,
    /// Bookmark/unbookmark current space dir
    /// (`prefix+Shift+B`, refs #497 slice 2).
    BookmarkToggle,
    /// Cycle the expanded pane in the stack (refs #452,
    /// default `Alt+Down` / `Alt+Up` while stacked).
    StackNext,
    StackPrev,
    /// Jump to next/prev blocked (needs-you) pane.
    /// No Alt default (refs #452 follow-up): Ctrl+j
    /// next + strip click; remappable in keys.json.
    BlockedNext,
    BlockedPrev,
    /// Select tab by 0-based index (legacy `prefix+1..9`).
    TabSelect(usize),
    /// Close split pane, else tab (legacy `prefix+x`, #97).
    /// The terminal itself keeps running in hc.
    CloseTab,
    /// Close the whole tab only (#301 M1 chrome), never
    /// just the split pane. Terminals keep running in hc.
    CloseTabOnly,
    /// Close tab killing unshared panes (refs #497
    /// slice 3); mouse warns multi/busy first.
    CloseTabKill(usize),
    /// Pane x: kill terminal everywhere (#497).
    KillPane(usize),
    /// Add-pane picker (refs #497 slice 4).
    PanePicker,
    /// Move-pane-to-tab picker (refs #497 slice 4).
    MovePicker,
    /// Close/unload the current mod (#301 M1 chrome).
    CloseMod,
    /// Split vertical (legacy `prefix+v`): new terminal beside
    /// the current one, both visible, new one focused.
    SplitVertical,
    /// Split horizontal (legacy `prefix+minus`): new terminal
    /// below the current one, both visible, new one focused.
    SplitHorizontal,
    /// Cycle spaces in the left sidebar (#110): switch the
    /// active space, terminals filter to it.
    SpaceNext,
    SpacePrev,
    /// Cycle machines (refs #452 follow-up, default
    /// `Alt+Shift+Right` / `Alt+Shift+Left`): land on
    /// that machine's first space, focus in the pane.
    MachineNext,
    MachinePrev,
    /// Select space by 0-based index (`space.select:<n>`).
    SpaceSelect(usize),
    /// Mod-registered named action (`herdr.action(name, fn)`),
    /// dispatched to the mod like a button click. Only mod
    /// hotkeys produce this; an unhandled name is reported.
    Mod(String),
    /// Explicitly disabled by user config (`""` in keys.json):
    /// consumes the key, shadows core/mod, never traps
    /// essential prefix keys (those are refused at load).
    Disabled,
    /// `send:` binding mapped to a draft-editor action;
    /// attached Pane delivers the original key raw instead.
    Draft(DraftAction),
    /// `herdr.run(name, args)` dispatch (refs #424).
    RunCommand(String, String),
    /// Named action with no rtui equivalent (reported, no-op).
    Unsupported(String),
}

/// Draft-editor equivalents for terminal-scope `send:`
/// bindings. Mapping table (documented in user guide):
/// ctrl-w word-delete-before, alt-b/alt-f word left/right,
/// alt-d word-delete-after, ctrl-a/e/u/k line editing,
/// enter submit, backspace/delete/left/right/home/end,
/// plain text inserts into the draft. Anything else is
/// Unsupported, reported in --check, never faked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftAction {
    WordDeleteBefore,
    WordLeft,
    WordRight,
    WordDeleteAfter,
    Home,
    End,
    KillLine,
    KillToEnd,
    Submit,
    Backspace,
    Delete,
    Left,
    Right,
    Insert(String),
}

impl DraftAction {
    pub fn name(&self) -> String {
        match self {
            DraftAction::WordDeleteBefore => "send:ctrl-w".into(),
            DraftAction::WordLeft => "send:alt-b".into(),
            DraftAction::WordRight => "send:alt-f".into(),
            DraftAction::WordDeleteAfter => "send:alt-d".into(),
            DraftAction::Home => "send:ctrl-a".into(),
            DraftAction::End => "send:ctrl-e".into(),
            DraftAction::KillLine => "send:ctrl-u".into(),
            DraftAction::KillToEnd => "send:ctrl-k".into(),
            DraftAction::Submit => "send:enter".into(),
            DraftAction::Backspace => "send:backspace".into(),
            DraftAction::Delete => "send:delete".into(),
            DraftAction::Left => "send:left".into(),
            DraftAction::Right => "send:right".into(),
            DraftAction::Insert(t) => format!("send:{t}"),
        }
    }
}

/// Parse a `send:<payload>` command into a draft action.
/// Payload spellings: named keys (`enter`, `ctrl-w`,
/// `alt-b`), upstream escape bytes as literal control chars
/// or `\u0017` / `\u001bb` text, or plain text to insert.
pub fn action_for_send(cmd: &str) -> Action {
    let payload = cmd.strip_prefix("send:").unwrap_or(cmd);
    // Decode \uXXXX / \xXX escapes herdr-app defaults use
    // (e.g. send:\u0017, send:\u001bb).
    let mut decoded = String::new();
    let mut rest = payload;
    while let Some(i) = rest.find('\\') {
        decoded.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(hex) = tail.strip_prefix("\\u").and_then(|h| h.get(..4)) {
            if let Some(c) = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) {
                decoded.push(c);
                rest = &tail[6..];
                continue;
            }
        }
        if let Some(hex) = tail.strip_prefix("\\x").and_then(|h| h.get(..2)) {
            if let Some(c) = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) {
                decoded.push(c);
                rest = &tail[4..];
                continue;
            }
        }
        decoded.push('\\');
        rest = &tail[1..];
    }
    decoded.push_str(rest);
    let p = decoded.as_str();
    let draft = match p {
        "\u{17}" | "ctrl-w" | "ctrl+w" => Some(DraftAction::WordDeleteBefore),
        "\u{1b}b" | "alt-b" | "alt+b" => Some(DraftAction::WordLeft),
        "\u{1b}f" | "alt-f" | "alt+f" => Some(DraftAction::WordRight),
        "\u{1b}d" | "alt-d" | "alt+d" => Some(DraftAction::WordDeleteAfter),
        "\u{1}" | "ctrl-a" | "ctrl+a" | "home" => Some(DraftAction::Home),
        "\u{5}" | "ctrl-e" | "ctrl+e" | "end" => Some(DraftAction::End),
        "\u{15}" | "ctrl-u" | "ctrl+u" => Some(DraftAction::KillLine),
        "\u{b}" | "ctrl-k" | "ctrl+k" => Some(DraftAction::KillToEnd),
        "\r" | "\n" | "enter" | "return" => Some(DraftAction::Submit),
        "\u{7f}" | "\u{8}" | "backspace" => Some(DraftAction::Backspace),
        "delete" => Some(DraftAction::Delete),
        "left" => Some(DraftAction::Left),
        "right" => Some(DraftAction::Right),
        _ if !p.is_empty()
            && p.chars().all(|c| !c.is_control())
            && !matches!(p, "tab" | "esc" | "escape" | "space") =>
        {
            Some(DraftAction::Insert(p.to_string()))
        }
        _ => None,
    };
    match draft {
        Some(d) => Action::Draft(d),
        None => Action::Unsupported(cmd.into()),
    }
}

impl Action {
    pub fn name(&self) -> String {
        match self {
            Action::Quit => "quit".into(),
            Action::Refresh => "refresh".into(),
            Action::SelectNext => "select_next".into(),
            Action::SelectPrev => "select_prev".into(),
            Action::SelectIndex(i) => format!("select_index:{}", i + 1),
            Action::Focus => "focus".into(),
            Action::Unfocus => "unfocus".into(),
            Action::FocusNext => "focus_next".into(),
            Action::FocusPrev => "focus_prev".into(),
            Action::FocusLeft => "focus_left".into(),
            Action::FocusDown => "focus_down".into(),
            Action::FocusUp => "focus_up".into(),
            Action::FocusRight => "focus_right".into(),
            Action::LockedToggle => "locked_toggle".into(),
            Action::ModeType => "mode_type".into(),
            Action::ModeCommand => "mode_command".into(),
            Action::SmartEsc => "smart_esc".into(),
            Action::Handover => "handover".into(),
            Action::SendPrefix => "send_prefix".into(),
            Action::ToggleSidebar => "toggle_sidebar".into(),
            Action::Help => "help".into(),
            Action::ReloadConfig => "reload_config".into(),
            Action::ReportIssue => "report_issue".into(),
            Action::ModPicker => "mod_picker".into(),
            Action::PinnedMod => "pinned_mod".into(),
            Action::DirMod => "dir_mod".into(),
            Action::Menu => "menu".into(),
            Action::ZoomToggle => "zoom_toggle".into(),
            Action::StackToggle => "stack_toggle".into(),
            Action::FloatToggle => "float_toggle".into(),
            Action::DebugToggle => "debug_overlay".into(),
            Action::PinToggle => "pin_toggle".into(),
            Action::Redraw => "redraw".into(),
            Action::LayoutSwitch(None) => "layout_switch".into(),
            Action::LayoutSwitch(Some(n)) => format!("layout_switch:{n}"),
            Action::NewTerminal => "new_terminal".into(),
            Action::NewTab => "new_tab".into(),
            Action::NewTabOrStackPane => "new_tab_or_stack_pane".into(),
            Action::NewStackPane => "new_stack_pane".into(),
            Action::TabNext => "tab_next".into(),
            Action::TabPrev => "tab_prev".into(),
            Action::SpaceNew => "space_new".into(),
            Action::SpaceRename => "space_rename".into(),
            Action::NamePicker => "name_picker".into(),
            Action::BookmarkToggle => "bookmark_toggle".into(),
            Action::StackNext => "stack_next".into(),
            Action::StackPrev => "stack_prev".into(),
            Action::BlockedNext => "blocked_next".into(),
            Action::BlockedPrev => "blocked_prev".into(),
            Action::TabSelect(i) => format!("tab_select:{}", i + 1),
            Action::CloseTab => "close_tab".into(),
            Action::CloseTabOnly => "close_tab_only".into(),
            Action::CloseTabKill(_) => "close_tab_kill".into(),
            Action::KillPane(_) => "kill_pane".into(),
            Action::PanePicker => "pane_picker".into(),
            Action::MovePicker => "move_picker".into(),
            Action::CloseMod => "close_mod".into(),
            Action::SplitVertical => "split_vertical".into(),
            Action::SplitHorizontal => "split_horizontal".into(),
            Action::SpaceNext => "space_next".into(),
            Action::SpacePrev => "space_prev".into(),
            Action::MachineNext => "machine_next".into(),
            Action::MachinePrev => "machine_prev".into(),
            Action::SpaceSelect(i) => format!("space_select:{}", i + 1),
            Action::Mod(s) => s.clone(),
            Action::Disabled => "disabled".into(),
            Action::Draft(d) => d.name(),
            Action::RunCommand(n, _) => format!("run:{n}"),
            Action::Unsupported(s) => format!("unsupported:{s}"),
        }
    }
}

/// Map a command/action string (herdr-app command, legacy action
/// name, or rtui action name) to an rtui action.
pub fn action_for_command(cmd: &str) -> Action {
    if cmd.starts_with("send:") {
        return action_for_send(cmd);
    }
    if cmd.is_empty() {
        return Action::Disabled;
    }
    let (name, arg) = match cmd.split_once(':') {
        Some((n, a)) => (n, Some(a)),
        None => (cmd, None),
    };
    match name {
        // rtui names (mod hotkeys use these)
        "quit" | "detach" => Action::Quit,
        "refresh" => Action::Refresh,
        "select_next" | "next" => Action::SelectNext,
        "select_prev" | "previous" | "prev" => Action::SelectPrev,
        "focus" => Action::Focus,
        "unfocus" => Action::Unfocus,
        "focus_next" | "focus.next" => Action::FocusNext,
        "focus_prev" | "focus.prev" => Action::FocusPrev,
        "focus_left" | "pane.focus_left" => Action::FocusLeft,
        "focus_down" | "pane.focus_down" => Action::FocusDown,
        "focus_up" | "pane.focus_up" => Action::FocusUp,
        "focus_right" | "pane.focus_right" => Action::FocusRight,
        "locked_toggle" | "locked.toggle" => Action::LockedToggle,
        "mode_type" | "mode.type" => Action::ModeType,
        "mode_command" | "mode.command" => Action::ModeCommand,
        "smart_esc" | "smart.esc" => Action::SmartEsc,
        "handover" | "mode.handover" | "handover_toggle" => Action::Handover,
        "send_prefix" | "prefix.send" => Action::SendPrefix,
        "toggle_sidebar" | "sidebar.toggle" => Action::ToggleSidebar,
        "help" => Action::Help,
        "reload_config" | "reload" => Action::ReloadConfig,
        "report_issue" | "report.issue" => Action::ReportIssue,
        "mod_picker" | "mod.picker" | "mods.picker" => Action::ModPicker,
        "pinned_mod" | "pinned.mod" | "pinned_mod_toggle" => Action::PinnedMod,
        "dir_mod" | "dir.mod" | "dir_mod_open" => Action::DirMod,
        "menu" | "app.menu" => Action::Menu,
        "zoom_toggle" | "zoom.toggle" => Action::ZoomToggle,
        "stack_toggle" | "stack.toggle" => Action::StackToggle,
        "float_toggle" | "float.toggle" | "pane.float" => Action::FloatToggle,
        "debug_overlay" | "debug.toggle" | "debug_overlay.toggle" => Action::DebugToggle,
        "pin_toggle" | "pin.toggle" => Action::PinToggle,
        "redraw" => Action::Redraw,
        // Upstream `layout.switch` (#194): no arg cycles,
        // `:name` / `{args:{name}}` switches to that layout.
        "layout_switch" | "layout.switch" => match arg {
            None | Some("") => Action::LayoutSwitch(None),
            Some(n) if valid_mod_name(n) => {
                Action::LayoutSwitch(Some(n.to_string()))
            }
            Some(_) => Action::Unsupported(cmd.into()),
        },
        "new_terminal" | "pane.new" | "terminal.new" => Action::NewTerminal,
        // `tab.new` is always a real tab (refs #427): the
        // context-dependent route is only the prefix+c key.
        "new_tab" | "tab.new" => Action::NewTab,
        "new_tab_or_stack_pane" => Action::NewTabOrStackPane,
        "new_stack_pane" | "pane.stack_new" => Action::NewStackPane,
        "tab_next" | "tab.next" => Action::TabNext,
        "space_new" | "space.new" => Action::SpaceNew,
        "space_rename" | "space.rename" => Action::SpaceRename,
        "name_picker" | "name.picker" => Action::NamePicker,
        "bookmark_toggle" | "space.bookmark" => Action::BookmarkToggle,
        "tab_prev" | "tab.prev" => Action::TabPrev,
        "stack_next" | "stack.next" => Action::StackNext,
        "stack_prev" | "stack.prev" => Action::StackPrev,
        "blocked_next" | "blocked.next" => Action::BlockedNext,
        "blocked_prev" | "blocked.prev" => Action::BlockedPrev,
        "tab_select" | "tab.select" => arg
            .and_then(|a| a.parse::<usize>().ok())
            .filter(|i| *i >= 1)
            .map(|i| Action::TabSelect(i - 1))
            .unwrap_or_else(|| Action::Unsupported(cmd.into())),
        "close_tab" | "tab.close" | "close_pane" | "pane.close" => Action::CloseTab,
        "close_tab_only" | "tab.close_only" => Action::CloseTabOnly,
        "close_mod" | "mod.close" => Action::CloseMod,
        "split_vertical" | "split.vertical" | "pane.split_vertical" | "pane.split" => {
            Action::SplitVertical
        }
        "split_horizontal" | "split.horizontal" | "pane.split_horizontal" => {
            Action::SplitHorizontal
        }
        // herdr-app commands with an rtui equivalent
        "window.close" | "app.quit" => Action::Quit,
        "agent.next" => Action::SelectNext,
        "agent.prev" => Action::SelectPrev,
        "space_next" | "space.next" => Action::SpaceNext,
        "space_prev" | "space.prev" => Action::SpacePrev,
        "machine_next" | "machine.next" => Action::MachineNext,
        "machine_prev" | "machine.prev" => Action::MachinePrev,
        "space_select" | "space.select" => arg
            .and_then(|a| a.parse::<usize>().ok())
            .filter(|i| *i >= 1)
            .map(|i| Action::SpaceSelect(i - 1))
            .unwrap_or_else(|| Action::Unsupported(cmd.into())),
        "select_index" | "agent.select" => arg
            .and_then(|a| a.parse::<usize>().ok())
            .filter(|i| *i >= 1)
            .map(|i| Action::SelectIndex(i - 1))
            .unwrap_or_else(|| Action::Unsupported(cmd.into())),
        "pane.go" => match arg {
            Some("down") => Action::FocusDown,
            Some("right") => Action::FocusRight,
            Some("up") => Action::FocusUp,
            Some("left") => Action::FocusLeft,
            _ => Action::Unsupported(cmd.into()),
        },
        "pane.focus" | "agent.focus" => Action::Focus,
        "layout.toggle" => Action::ToggleSidebar,
        "app.help" => Action::Help,
        _ => Action::Unsupported(cmd.into()),
    }
}

/// keys.json binding value -> command string. String form
/// passes through ("" = disabled). Object form
/// `{command|action, args}` honours args (#105): object args
/// `{index: 1}` / `{dir: "down"}` / `{direction: "down"}`,
/// array args `[1]`, or a scalar arg become `command:<arg>`.
/// Unsupported arg shapes are an error the caller reports.
pub fn command_from_value(value: &Value) -> Result<String, String> {
    match value {
        Value::String(s) => Ok(s.clone()),
        Value::Object(o) => {
            let cmd = o
                .get("command")
                .or_else(|| o.get("action"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "object without command/action".to_string())?;
            let Some(args) = o.get("args") else {
                return Ok(cmd.to_string());
            };
            let arg = match args {
                Value::Object(a) => a
                    .get("index")
                    .or_else(|| a.get("dir"))
                    .or_else(|| a.get("direction"))
                    .or_else(|| a.get("name"))
                    .ok_or_else(|| {
                        format!(
                            "unsupported args shape {args} (want index/dir/direction/name)"
                        )
                    })?,
                Value::Array(a) => a
                    .first()
                    .ok_or_else(|| "empty args array".to_string())?,
                other => other,
            };
            match arg {
                Value::Number(n) => Ok(format!("{cmd}:{n}")),
                Value::String(s) => Ok(format!("{cmd}:{s}")),
                other => Err(format!(
                    "unsupported arg value {other} (want number or string)"
                )),
            }
        }
        _ => Err("not a string/object action".into()),
    }
}

/// Essential lock chord: Ctrl+g toggles locked directly
/// (single chord, no prefix layer — lock exists to avoid key
/// conflicts, so it must not itself be a two-step sequence).
/// Cannot be remapped/disabled away; binding another chord to
/// locked_toggle is still allowed.
pub fn essential_lock_action(chord: &Chord) -> Option<Action> {
    if !chord.prefix && chord.ctrl && !chord.alt && !chord.cmd && !chord.shift
        && chord.key == "g"
    {
        Some(Action::LockedToggle)
    } else {
        None
    }
}

/// Validate a prefix chord spec for an editor write
/// (refs #787 slice 2): the same grammar + rules the
/// settings loader applies — a ctrl/alt/cmd chord, never
/// a plain key (it would steal typing), never the
/// essential Ctrl+g lock chord. Ok = normalized spec to
/// store (e.g. `ctrl+a`); Err names the refusal, and an
/// invalid chord is never saved.
pub fn validate_prefix(spec: &str) -> Result<String, String> {
    let chord = parse_chord(spec)
        .map_err(|e| format!("prefix {spec:?} refused ({e})"))?;
    if matches!(
        chord.key.as_str(),
        "ctrl" | "control" | "alt" | "option" | "opt" | "shift" | "cmd"
            | "command" | "super" | "meta" | "platform" | "win"
    ) {
        return Err(format!(
            "prefix {spec:?} refused (modifier alone is not a chord; press e.g. ctrl+a)"
        ));
    }
    if essential_lock_action(&chord).is_some() {
        return Err(
            "prefix \"ctrl+g\" refused (conflicts with the essential Ctrl+g lock toggle)"
                .into(),
        );
    }
    if chord.prefix || !(chord.ctrl || chord.alt || chord.cmd) {
        return Err(format!(
            "prefix {spec:?} ({}) refused (not a ctrl/alt/cmd chord; a plain key would steal typing — set e.g. \"ctrl+a\")",
            chord.describe()
        ));
    }
    let mut mods: Vec<&str> = Vec::new();
    if chord.ctrl {
        mods.push("ctrl");
    }
    if chord.alt {
        mods.push("alt");
    }
    if chord.cmd {
        mods.push("cmd");
    }
    if chord.shift {
        mods.push("shift");
    }
    Ok(format!("{}+{}", mods.join("+"), chord.key))
}

/// Essential prefix keys (#163 PR2 trap-proofing): prefix
/// entry, focus cycle/back, quit, and help
/// must always work. `hotkeys: false`, remap/disable, and
/// keys.json `""`/overrides cannot remove them; attempts are
/// refused and reported in --check with a remedy. Optional
/// core/mod keys remain disableable.
pub fn essential_prefix_action(chord: &Chord) -> Option<Action> {
    if !chord.prefix || chord.ctrl || chord.alt || chord.cmd {
        return None;
    }
    match chord.key.as_str() {
        "q" if !chord.shift => Some(Action::Quit),
        "tab" if !chord.shift => Some(Action::FocusNext),
        "tab" if chord.shift => Some(Action::FocusPrev),
        "esc" if !chord.shift => Some(Action::Unfocus),
        "enter" if !chord.shift => Some(Action::Focus),
        "/" if chord.shift => Some(Action::Help),
        _ => None,
    }
}

/// Every core prefix chord spec, for the --check effective
/// key table and help. Keep in sync with
/// `builtin_prefix_action` below.
pub const CORE_PREFIX_SPECS: &[&str] = &[
    "prefix+q", "prefix+?", "prefix+tab",
    "prefix+shift+tab", "prefix+esc", "prefix+enter",
    "prefix+h", "prefix+j", "prefix+k", "prefix+l",
    "prefix+b", "prefix+c", "prefix+n", "prefix+,",
    "prefix+1", "prefix+2", "prefix+3", "prefix+4",
    "prefix+5", "prefix+6", "prefix+7", "prefix+8",
    "prefix+9", "prefix+x", "prefix+shift+x", "prefix+v",
    "prefix+-", "prefix+shift+r", "prefix+m",
    "prefix+shift+l", "prefix+z", "prefix+shift+s", "prefix+d",
    "prefix+r", "prefix+ctrl+r", "prefix+shift+p",
    "prefix+=", "prefix+shift+d", "prefix+o",
];

/// Settings remap/disable value for a chord, accepting every
/// spelling of a shifted prefix letter: `describe()` writes
/// `prefix+shift-l`, users write `prefix+shift+l` or
/// `prefix+L` (#194) — all three must disable/remap the
/// same key, or the documented spelling silently does
/// nothing.
pub fn remap_value<'a>(
    remap: &'a BTreeMap<String, String>,
    chord: &Chord,
) -> Option<&'a String> {
    if let Some(v) = remap.get(&chord.describe()) {
        return Some(v);
    }
    if chord.prefix && chord.shift && chord.key.chars().count() == 1 {
        let key = &chord.key;
        for spec in [
            format!("prefix+shift+{key}"),
            format!("prefix+{}", key.to_uppercase()),
        ] {
            if let Some(v) = remap.get(&spec) {
                return Some(v);
            }
        }
    }
    None
}

/// Core prefix table (#78/#97/#151/#152/#163). Precedence:
/// user keys.json > core > mod hotkeys — a mod binding for a
/// core chord is shadowed (noted in resolve_mod_hotkeys),
/// never silently winning. Essential keys ignore
/// hotkeys_enabled/remap (trap-proofing); optional keys
/// return None when disabled/remapped by config.
pub fn builtin_prefix_action(
    chord: &Chord,
    hotkeys_enabled: bool,
    remap: &std::collections::BTreeMap<String, String>,
) -> Option<Action> {
    builtin_prefix_action_pinned(chord, hotkeys_enabled, remap, false, false)
}

/// Core prefix table with pinned / dir mods configured:
/// `prefix+m` toggles the first pinned mod instead of
/// opening the picker (refs #557, picker stays in the
/// menu) and `prefix+d` opens the focused pane's dir mod
/// (refs #576) — each claimed only when that feature is
/// configured, so an unconfigured install keeps both keys
/// for mods, and a settings remap / user binding for
/// `mod_picker`, `pinned_mod` or `dir_mod` always wins.
pub fn builtin_prefix_action_pinned(
    chord: &Chord,
    hotkeys_enabled: bool,
    remap: &std::collections::BTreeMap<String, String>,
    pinned: bool,
    dir_mods: bool,
) -> Option<Action> {
    if chord.prefix
        && !chord.ctrl
        && !chord.alt
        && !chord.cmd
        && !chord.shift
        && hotkeys_enabled
        && remap_value(remap, chord).is_none()
    {
        if pinned && chord.key == "m" {
            return Some(Action::PinnedMod);
        }
        if dir_mods && chord.key == "d" {
            return Some(Action::DirMod);
        }
    }
    // prefix+ctrl+r = redraw (ctrl+l would steal program keys,
    // prefix+l is focus-right, prefix+shift+r reloads config).
    if chord.prefix && chord.ctrl && !chord.alt && !chord.cmd && !chord.shift
        && chord.key == "r" {
        return Some(Action::Redraw);
    }
    if !chord.prefix || chord.ctrl || chord.alt || chord.cmd {
        return None;
    }
    if let Some(essential) = essential_prefix_action(chord) {
        return Some(essential);
    }
    if !hotkeys_enabled {
        return None;
    }
    if let Some(v) = remap_value(remap, chord) {
        if v.is_empty() {
            return None;
        }
        return match action_for_command(v) {
            Action::Unsupported(_) | Action::Disabled => None,
            a => Some(a),
        };
    }
    match chord.key.as_str() {
// #151: Ctrl+B q quits built-in (legacy detach), so
        // quitting never needs a mod; Esc is back/cancel,
        // never exit. A keys.json/mod binding for
        // prefix+q still wins (consulted before this), and
        // hotkeys off / remap / disable turn it off above.
        "q" if !chord.shift => Some(Action::Quit),
        // #723: prefix+c always adds a stacked pane in
        // this tab; menu/mod `tab.new` is the real tab.
        "c" if !chord.shift => Some(Action::NewTabOrStackPane),
        // Hide/show the left sidebar (spaces/machines) with
        // the default mod too, not only legacy-hotkeys:
        // Ctrl+B b (prefix is ctrl+b by default).
        "b" if !chord.shift => Some(Action::ToggleSidebar),
        "b" if chord.shift => Some(Action::BookmarkToggle),
        // #497: prefix+n names the focused thing
        // (space/pane label); prefix+Shift+N opens the
        // name picker (space/pane/tab). Tab cycle is
        // Alt+Left/Right only by default and prefix+p is
        // released. prefix+, renames the current space
        // inline (tmux rename habit).
        "n" if !chord.shift => Some(Action::SpaceNew),
        "n" if chord.shift => Some(Action::NamePicker),
        "," if !chord.shift => Some(Action::SpaceRename),
        "x" if !chord.shift => Some(Action::CloseTab),
        "x" if chord.shift => Some(Action::CloseTabKill(usize::MAX)),
        // #175: prefix+m opens the mod picker (or toggles
        // the first pinned mod, refs #557 — see
        // builtin_prefix_action_pinned). Plain `m` in
        // the sidebar stays select-machine; only the prefix
        // sequence is claimed here.
        "o" if !chord.shift => Some(Action::Handover),
        "m" if !chord.shift => Some(Action::ModPicker),
        "m" if chord.shift => Some(Action::MovePicker),
        "a" if !chord.shift => Some(Action::PanePicker),
        // #301 M1 chrome: prefix+= opens the same menu as
        // the clickable bar (shift+= is `+`, not claimed).
        "=" if !chord.shift => Some(Action::Menu),
        "z" if !chord.shift => Some(Action::ZoomToggle),
        // #723: prefix+shift+s toggles Stack all /
        // Unstack, never spawns; prefix+s (unshifted) stays
        // legacy settings and is never claimed here.
        "s" if chord.shift => Some(Action::StackToggle),
        // #667: prefix+f floats/unfloats the focused
        // terminal pane. `f` was unclaimed in the prefix
        // table (checked against every built-in above).
        "f" if !chord.shift => Some(Action::FloatToggle),
        // #470: prefix+shift+d toggles the DBG overlay;
        // plain prefix+d stays unclaimed for the program.
        "d" if chord.shift => Some(Action::DebugToggle),
        // Pin slice 2: prefix+P pins/unpins the
        // selected pane as a tab (prefix+p released, #459).
        "p" if chord.shift => Some(Action::PinToggle),
        // #194: prefix+L switches layout (upstream
        // ctrl-shift-l -> layout.switch; plain Ctrl+L stays
        // with the program). Shift is the marker in both;
        // prefix+l below stays focus-right (#163).
        "l" if chord.shift => Some(Action::LayoutSwitch(None)),
        "v" if !chord.shift => Some(Action::SplitVertical),
        "-" if !chord.shift => Some(Action::SplitHorizontal),
        // #152: Ctrl+B ? shows the keyboard-shortcut help
        // overlay with the default mod too, not only
        // legacy-hotkeys. `?` normalizes to base `/` + shift.
        "/" if chord.shift => Some(Action::Help),
        // #163 core prefix table (built-in, mod-independent;
        // user keys.json wins, mods are shadowed). Plain
        // Tab/Esc in Pane belong to the program, so focus
        // movement lives here. Lock is essential Ctrl+g
        // (single chord), deliberately NOT prefix+g.
        "tab" if !chord.shift => Some(Action::FocusNext),
        "tab" if chord.shift => Some(Action::FocusPrev),
        "h" if !chord.shift => Some(Action::FocusLeft),
        "j" if !chord.shift => Some(Action::FocusDown),
        "k" if !chord.shift => Some(Action::FocusUp),
        "l" if !chord.shift => Some(Action::FocusRight),
        "esc" if !chord.shift => Some(Action::Unfocus),
        "enter" if !chord.shift => Some(Action::Focus),
        "r" if chord.shift => Some(Action::ReloadConfig),
        "r" if !chord.shift => Some(Action::Refresh),
        k if !chord.shift
            && k.len() == 1
            && k.as_bytes()[0].is_ascii_digit()
            && k != "0" =>
        {
            Some(Action::TabSelect(k.parse::<usize>().unwrap() - 1))
        }
        _ => None,
    }
}

/// A parsed key chord. `prefix` means: after the prefix key
/// (legacy herdr style, e.g. `prefix+q`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chord {
    pub prefix: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// cmd/super/meta/platform (herdr-app macOS spelling).
    pub cmd: bool,
    pub key: String,
}

impl Chord {
    pub fn plain(key: &str) -> Chord {
        Chord { prefix: false, ctrl: false, alt: false, shift: false, cmd: false, key: key.into() }
    }
    pub fn describe(&self) -> String {
        let mut s = String::new();
        if self.prefix {
            s.push_str("prefix+");
        }
        if self.ctrl {
            s.push_str("ctrl-");
        }
        if self.alt {
            s.push_str("alt-");
        }
        // A shifted symbol describes as its glyph (`prefix+?`,
        // not `prefix+shift-/`): the glyph already implies shift.
        let glyph = if self.shift && self.key.chars().count() == 1 {
            shifted_glyph(self.key.chars().next().unwrap())
        } else {
            None
        };
        if self.shift && glyph.is_none() {
            s.push_str("shift-");
        }
        if self.cmd {
            s.push_str("cmd-");
        }
        match glyph {
            Some(g) => s.push(g),
            None => s.push_str(&self.key),
        }
        s
    }
}

/// US-layout shifted symbol -> unshifted base key (#83).
/// Terminals report the glyph (`}`, `?`) with SHIFT only under
/// some protocols, so both chord specs and key events normalize
/// to base+shift: `}`, `shift-]` and a `}` key event are one
/// chord, distinct from plain `]`.
pub fn shifted_symbol_base(c: char) -> Option<char> {
    Some(match c {
        '~' => '`',
        '!' => '1',
        '@' => '2',
        '#' => '3',
        '$' => '4',
        '%' => '5',
        '^' => '6',
        '&' => '7',
        '*' => '8',
        '(' => '9',
        ')' => '0',
        '_' => '-',
        '+' => '=',
        '{' => '[',
        '}' => ']',
        '|' => '\\',
        ':' => ';',
        '"' => '\'',
        '<' => ',',
        '>' => '.',
        '?' => '/',
        _ => return None,
    })
}

/// Inverse of [`shifted_symbol_base`], for `describe()`.
pub fn shifted_glyph(base: char) -> Option<char> {
    Some(match base {
        '`' => '~',
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        '\\' => '|',
        ';' => ':',
        '\'' => '"',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        _ => return None,
    })
}

/// Parse a chord in any of the three spellings:
/// herdr-app `ctrl-shift-p` / `alt-j` / `cmd-,`,
/// legacy `prefix+q` / `ctrl+b` / `prefix+shift+n` / `prefix+?`,
/// rtui/plain `q`, `esc`, `enter`, `down`.
pub fn parse_chord(spec: &str) -> Result<Chord, String> {
    let original = spec.trim();
    // An uppercase key letter implies shift (`Q`, `prefix+Q`,
    // `alt-J`): detect it before lowercasing erases the case.
    // The key token is the last '+'/'-'-separated segment.
    let key_token = original
        .rsplit(['+', '-'])
        .next()
        .unwrap_or(original);
    let uppercase_key = key_token.chars().count() == 1
        && key_token.chars().next().unwrap().is_ascii_uppercase();
    let spec = original.to_lowercase();
    if spec.is_empty() {
        return Err("empty key spec".into());
    }
    let mut chord = Chord::plain("");
    let mut rest = spec.as_str();
    if let Some(r) = rest.strip_prefix("prefix+") {
        chord.prefix = true;
        rest = r;
    }
    // Legacy '+'-joined modifiers, then herdr-app '-'-joined.
    let mut parts: Vec<&str> = Vec::new();
    for chunk in rest.split('+') {
        // Keep a trailing '-' as the key itself (ctrl--, prefix+minus is named).
        let mut segs: Vec<&str> = chunk.split('-').collect();
        if chunk.ends_with('-') && segs.len() > 1 {
            segs.pop();
            segs.push("-");
        }
        parts.extend(segs.into_iter().filter(|s| !s.is_empty()));
    }
    if parts.is_empty() {
        return Err(format!("bad key spec: {spec}"));
    }
    let (mods, key) = parts.split_at(parts.len() - 1);
    for m in mods {
        match *m {
            "ctrl" | "control" => chord.ctrl = true,
            "alt" | "option" | "opt" => chord.alt = true,
            "shift" => chord.shift = true,
            "cmd" | "command" | "super" | "meta" | "platform" | "win" => chord.cmd = true,
            other => return Err(format!("unknown modifier {other} in key spec: {spec}")),
        }
    }
    chord.key = normalize_key(key[0]);
    if chord.key.is_empty() {
        return Err(format!("bad key spec: {spec}"));
    }
    // A shifted printable implies shift (#83): `prefix+?` is
    // shift+/ and `}` is shift-] on US layouts; terminals report
    // the glyph with or without SHIFT depending on protocol, so
    // specs and events both normalize to base+shift. Uppercase
    // letters likewise (`prefix+N` == `prefix+shift+n`).
    if uppercase_key {
        chord.shift = true;
    }
    if chord.key.chars().count() == 1 {
        let c = chord.key.chars().next().unwrap();
        if let Some(base) = shifted_symbol_base(c) {
            chord.shift = true;
            chord.key = base.to_string();
        }
    }
    Ok(chord)
}

fn normalize_key(k: &str) -> String {
    match k {
        "escape" => "esc".into(),
        "return" => "enter".into(),
        "minus" => "-".into(),
        "plus" => "+".into(),
        "space" => " ".into(),
        "pgup" => "pageup".into(),
        "pgdn" => "pagedown".into(),
        other => other.to_string(),
    }
}

/// keys.json section scope (#163 PR2 real scoping, refs
/// #105). `global` always applies; `terminal` only in Pane
/// focus; `mod:<name>` only while that mod is loaded (not
/// focus-gated: the mod is the active surface, and Pane
/// plain typing is still never stolen by plain bindings);
/// `layout:<name>` only while that layout is active;
/// `prefix` is the hr extension section for prefix-sequence
/// bindings. Unknown sections are ignored + reported, never
/// flattened. Specificity: prefix > terminal > mod >
/// layout > global.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyScope {
    Global,
    Terminal,
    Prefix,
    Mod(String),
    Layout(String),
}

impl KeyScope {
    pub fn parse(section: &str) -> Option<KeyScope> {
        match section {
            "global" => Some(KeyScope::Global),
            "terminal" => Some(KeyScope::Terminal),
            "prefix" => Some(KeyScope::Prefix),
            _ => {
                if let Some(name) = section.strip_prefix("mod:").filter(|n| !n.is_empty()) {
                    Some(KeyScope::Mod(name.to_string()))
                } else if let Some(name) =
                    section.strip_prefix("layout:").filter(|n| !n.is_empty())
                {
                    Some(KeyScope::Layout(name.to_string()))
                } else {
                    None
                }
            }
        }
    }
    pub fn label(&self) -> String {
        match self {
            KeyScope::Global => "global".into(),
            KeyScope::Terminal => "terminal".into(),
            KeyScope::Prefix => "prefix".into(),
            KeyScope::Mod(n) => format!("mod:{n}"),
            KeyScope::Layout(n) => format!("layout:{n}"),
        }
    }
    fn specificity(&self) -> u8 {
        match self {
            KeyScope::Global => 0,
            KeyScope::Layout(_) => 1,
            KeyScope::Mod(_) => 2,
            KeyScope::Terminal => 3,
            KeyScope::Prefix => 4,
        }
    }
    fn applies(&self, pane_focus: bool, mod_name: Option<&str>, layout: Option<&str>) -> bool {
        match self {
            KeyScope::Global | KeyScope::Prefix => true,
            KeyScope::Terminal => pane_focus,
            // Rename alias (#213): mod:example-clock scope
            // still applies while braille-clock is loaded.
            KeyScope::Mod(n) => {
                mod_name.is_some_and(|m| mod_name_is(m, n))
            }
            KeyScope::Layout(n) => layout == Some(n.as_str()),
        }
    }
}

/// One user keys.json binding with its scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBinding {
    pub scope: KeyScope,
    pub chord: Chord,
    pub action: Action,
    /// Raw command text as written (for --check/help).
    pub raw: String,
}

/// Settings `start_focus` (#163 PR2): default Pane (PR1
/// behavior), Sidebar allowed. Invalid values reported,
/// fall back to Pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartFocus {
    #[default]
    Pane,
    Sidebar,
}

/// Settings `start_mode` (refs #525 slice 1): modal start
/// mode. Default COMMAND (first-run hint names the TYPE
/// routes); `type` is the escape hatch for the pre-modal
/// start. `start_locked` still wins (locked TYPE variant).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartMode {
    #[default]
    Command,
    Type,
}

/// Cell palette resolved from theme + colors overrides.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub name: String,
    pub background: String,
    pub foreground: String,
    pub chrome: String,
    pub accent: String,
    pub selection: String,
    pub border: String,
    /// Focused-pane border color (theme `colors.border_focus`,
    /// else the accent).
    pub focus: String,
    pub dim: String,
}

impl Default for Palette {
    fn default() -> Self {
        preset_palette("graphite").unwrap()
    }
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |acc, s| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        acc | (((x * (1.0 - t) + y * t).round() as u32) << s)
    })
}
/// Strict config color: `#` + exactly 6 ASCII hex digits
/// (`#rrggbb`, issue #84). Anything else — named colors,
/// short/long hex, non-ASCII — is a config error reported
/// in `--check`, never a panic and never silently applied.
/// Agent identity palette hue names (refs #592): the
/// `agent_colors` override vocabulary. No red/amber —
/// reserved for error/blocked. Hex values live with the
/// renderer; names are config surface, so they live here.
pub const AGENT_COLOR_NAMES: [&str; 8] = [
    "teal", "blue", "violet", "pink",
    "green", "cyan", "indigo", "lime",
];

pub fn valid_hex_color(s: &str) -> bool {
    s.len() == 7
        && s.starts_with('#')
        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_hex(s: &str) -> Option<u32> {
    if valid_hex_color(s) {
        u32::from_str_radix(&s[1..], 16).ok()
    } else {
        None
    }
}

/// Built-in presets, palettes verified from herdr-app
/// `src/settings.rs` (graphite/ink/moss/paper).
pub fn preset_palette(name: &str) -> Option<Palette> {
    // (background, foreground, selection, accent=ansi4)
    let (bg, fg, sel, accent) = match name {
        "graphite" => (0x17191d, 0xd2d4d9, 0x394454, 0x96b2d7),
        "ink" => (0x111720, 0xcdd6e4, 0x344861, 0x91b6ee),
        "moss" => (0x151c19, 0xcdd7ce, 0x354a40, 0x99b9cd),
        "paper" => (0xffffff, 0x25272c, 0xcfdcf5, 0x1f62d0),
        _ => return None,
    };
    let light = name == "paper";
    Some(Palette {
        name: name.into(),
        background: hex(bg),
        foreground: hex(fg),
        chrome: hex(if light { mix(bg, 0xe8e8e2, 0.6) } else { mix(bg, 0, 0.32) }),
        accent: hex(accent),
        selection: hex(sel),
        border: hex(mix(bg, fg, 0.25)),
        focus: hex(accent),
        dim: hex(mix(bg, fg, 0.45)),
    })
}

/// Where a discovered mod lives (#175 picker groups):
/// shipped beside the binary, installed in the rtui home,
/// or project-local under `.herdr-mods/` (refs #582).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModSourceKind {
    Bundled,
    #[default]
    Installed,
    Project,
}

impl ModSourceKind {
    pub fn label(self) -> &'static str {
        match self {
            ModSourceKind::Bundled => "bundled",
            ModSourceKind::Installed => "installed",
            ModSourceKind::Project => "project",
        }
    }
}


/// Overlay kind (#192, upstream herdr-app `OverlaySpec.kind`):
/// dialog = centered, dims, Esc closes; popup = at pointer/top,
/// Esc/click-beside closes; window = non-modal floating, stays
/// until closed, draggable, never steals the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverlayKind {
    #[default]
    Dialog,
    Popup,
    Window,
}

impl OverlayKind {
    pub fn label(self) -> &'static str {
        match self {
            OverlayKind::Dialog => "dialog",
            OverlayKind::Popup => "popup",
            OverlayKind::Window => "window",
        }
    }
    /// Modal kinds take Focus=Overlay and Esc closes the top
    /// one; windows are non-modal (#192).
    pub fn is_modal(self) -> bool {
        matches!(self, OverlayKind::Dialog | OverlayKind::Popup)
    }
}

/// Where a popup/window opens (#192): `at:"pointer"` (default
/// for popup), `at:"top"` + `offset` px (manifest picker
/// shape), or `at:{x,y}` window-relative px. Cells are
/// derived at draw time (~8px/cell, existing convention).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OverlayAt {
    Pointer,
    Top,
    Point { x: f64, y: f64 },
}

/// One overlay declaration (#192): a mod.json `overlay:{...}`
/// host-open default, or the fields of an `openOverlay(spec)`
/// call merged over it. Width/height are px, or <= 1 = share
/// of the frame (upstream). `key` names a window whose
/// position is remembered; `keep` reopens it next start.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OverlaySpec {
    pub kind: Option<OverlayKind>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub modal: bool,
    pub at: Option<OverlayAt>,
    pub offset: Option<f64>,
    pub key: Option<String>,
    pub keep: bool,
    /// `frame:"none"` — no host border/title; the mod draws
    /// its own chrome (upstream). Parsed and honoured as
    /// frameless; pixel fidelity is out of scope (#192).
    pub frame_none: bool,
}

impl OverlaySpec {
    /// Parse an `overlay` object (manifest or openOverlay
    /// spec fields). Unknown keys and bad kinds are errors,
    /// never silently dropped (maintenance rule).
    pub fn parse(v: &Value) -> Result<OverlaySpec, String> {
        let obj = v
            .as_object()
            .ok_or_else(|| "overlay must be an object".to_string())?;
        let mut spec = OverlaySpec::default();
        for (k, val) in obj {
            match k.as_str() {
                // openOverlay-only fields, handled by the caller.
                "mod" | "props" | "layout" => {}
                "kind" => {
                    spec.kind = Some(match val.as_str() {
                        Some("dialog") => OverlayKind::Dialog,
                        Some("popup") => OverlayKind::Popup,
                        Some("window") => OverlayKind::Window,
                        _ => {
                            return Err(format!(
                                "overlay.kind must be dialog|popup|window, got {val}"
                            ))
                        }
                    });
                }
                "width" => spec.width = Some(num_field("overlay.width", val)?),
                "height" => spec.height = Some(num_field("overlay.height", val)?),
                "offset" => spec.offset = Some(num_field("overlay.offset", val)?),
                "modal" => {
                    spec.modal = val
                        .as_bool()
                        .ok_or_else(|| "overlay.modal must be a boolean".to_string())?;
                }
                "keep" => {
                    spec.keep = val
                        .as_bool()
                        .ok_or_else(|| "overlay.keep must be a boolean".to_string())?;
                }
                "key" => {
                    spec.key = Some(
                        val.as_str()
                            .filter(|s| !s.is_empty() && s.len() <= 128)
                            .ok_or_else(|| {
                                "overlay.key must be a non-empty string".to_string()
                            })?
                            .to_string(),
                    );
                }
                "frame" => match val.as_str() {
                    Some("none") => spec.frame_none = true,
                    _ => return Err(format!("overlay.frame must be \"none\", got {val}")),
                },
                "at" => {
                    spec.at = Some(match val {
                        Value::String(s) if s == "pointer" => OverlayAt::Pointer,
                        Value::String(s) if s == "top" => OverlayAt::Top,
                        Value::Object(pt) => OverlayAt::Point {
                            x: num_field(
                                "overlay.at.x",
                                pt.get("x").ok_or("overlay.at needs x and y")?,
                            )?,
                            y: num_field(
                                "overlay.at.y",
                                pt.get("y").ok_or("overlay.at needs x and y")?,
                            )?,
                        },
                        _ => {
                            return Err(format!(
                                "overlay.at must be \"pointer\"|\"top\"|{{x,y}}, got {val}"
                            ))
                        }
                    });
                }
                other => return Err(format!("unknown overlay field {other:?}")),
            }
        }
        Ok(spec)
    }

    /// `self` (openOverlay spec) wins over `defaults`
    /// (manifest `overlay:{...}`), field by field.
    pub fn merged_over(&self, defaults: &OverlaySpec) -> OverlaySpec {
        OverlaySpec {
            kind: self.kind.or(defaults.kind),
            width: self.width.or(defaults.width),
            height: self.height.or(defaults.height),
            modal: self.modal || defaults.modal,
            at: self.at.or(defaults.at),
            offset: self.offset.or(defaults.offset),
            key: self.key.clone().or_else(|| defaults.key.clone()),
            keep: self.keep || defaults.keep,
            frame_none: self.frame_none || defaults.frame_none,
        }
    }

    pub fn kind_or_default(&self) -> OverlayKind {
        self.kind.unwrap_or_default()
    }

    /// One-line summary for --check / --list-mods.
    pub fn describe(&self) -> String {
        let mut out = format!("overlay kind={}", self.kind_or_default().label());
        if let Some(w) = self.width {
            out.push_str(&format!(" width={w}"));
        }
        if let Some(h) = self.height {
            out.push_str(&format!(" height={h}"));
        }
        if self.modal {
            out.push_str(" modal");
        }
        if let Some(key) = &self.key {
            out.push_str(&format!(" key={key}"));
        }
        if self.keep {
            out.push_str(" keep");
        }
        out
    }
}

fn num_field(name: &str, v: &Value) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| format!("{name} must be a non-negative number, got {v}"))
}

/// A kept overlay window (#192 `keep:true`): persisted in
/// settings.json `overlay_windows` so it reopens next start
/// where it was dropped. Closing it removes the entry
/// (upstream: a kept window closed stays closed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptWindow {
    pub mod_name: String,
    pub key: String,
    pub x: u16,
    pub y: u16,
}

/// A pinned tab (slice 2, tab = pin): one pane
/// pinned into its own tab, persisted in settings.json
/// `pinned_tabs` (rtui extension) so it survives restart.
/// Identity is machine+space+address; `name` is the
/// display name captured at pin time so an unavailable
/// pin (machine offline / pane gone) still names itself
/// honestly instead of vanishing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedTab {
    pub machine: String,
    pub space: String,
    pub address: String,
    pub name: String,
}

/// Persisted tab/layout (refs #497 slice 3): name,
/// focus address, stack mode, layout tree JSON
/// ({leaf}|{row:\[\[ratio,node\]\]}|{col:[...]}|
/// {stack:{panes,active}}, refs #723), pin.
/// `flagged` (refs #631): a named multi-pane layout
/// copied into its own numbered tab; absent in older
/// settings files = an ordinary layout tab.
/// `stack` (refs #645): persisted per tab; `None` only
/// for a legacy row without the field, which takes
/// `stack_default` on restore (the default is otherwise
/// for new tabs and main only). `active` (refs #645):
/// the last active non-main tab, so restart lands
/// there; absent/false on every row = main.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutTab {
    pub name: String,
    pub selected: Option<String>,
    pub stack: Option<bool>,
    pub split: Option<serde_json::Value>,
    /// Pre-stack tree JSON for unstack-restore
    /// (refs #723); absent = born-stacked / legacy.
    pub restore: Option<serde_json::Value>,
    pub pin: Option<PinnedTab>,
    pub flagged: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ModInfo {
    pub name: String,
    pub source: ModSourceKind,
    pub dir: PathBuf,
    pub main: Option<PathBuf>,
    pub place: Option<String>,
    pub size: Option<f64>,
    pub focusable: bool,
    /// Manifest `title` (upstream field; host overlay frame
    /// and picker label).
    pub title: Option<String>,
    /// Manifest `icon` (refs #557): pinned-button glyph
    /// (one symbol, e.g. an emoji); config wins over it.
    pub icon: Option<String>,
    /// Manifest `ascii` (refs #557): pinned-button label
    /// under `"icons": "ascii"` (short word, e.g. `clk`).
    pub ascii: Option<String>,
    /// Manifest `label` (refs #557): pinned-button hover
    /// name; falls back to `title`, then the mod name.
    pub label: Option<String>,
    /// Manifest `"primary": true` (refs #598): project
    /// mods only — chooses the badge over first-by-name.
    /// Boolean true only; any other value is ignored
    /// (not primary, mod still loads). Parsed as data,
    /// never executed; installed/bundled mods ignore it.
    pub primary: bool,
    /// Manifest `overlay:{...}` host-open defaults (#192).
    /// A mod with this opens as an overlay from the picker /
    /// explicit `--mod`, not in the mod strip.
    pub overlay: Option<OverlaySpec>,
    pub manifest_error: Option<String>,
}

/// How many pinned mod buttons the status bar shows
/// (refs #557): space is expensive, so the cap is small;
/// entries past it are named as overflow (config report +
/// menu row), never silently dropped.
pub const PINNED_MOD_CAP: usize = 4;

/// One pinned mod (refs #557): a permanent status-bar
/// button left of the menu, icon + badge, click toggles
/// its dock. From settings `pinned_mods` (string name/path
/// or `{mod, icon, ascii, label, show}`) or `--pinned-mod`.
/// Only one dock mod runs at a time; a hidden active pinned
/// mod keeps running so its badge stays live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedMod {
    /// Short mod name (identity for state/badge/dedupe).
    pub name: String,
    /// As configured: a mod name or a path.
    pub mod_ref: String,
    /// Resolved entry file, when found. None = not
    /// installed where we can see; the button still shows
    /// with a warning and clicking names the problem.
    pub path: Option<PathBuf>,
    pub icon: Option<String>,
    pub ascii: Option<String>,
    pub label: Option<String>,
    /// First run: the first pinned mod with `show` true
    /// starts active + shown (default true).
    pub show: bool,
}

impl PinnedMod {
    /// Hover name: config/manifest label, else mod name.
    pub fn display_label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
    /// Button glyph before the badge: ascii label under
    /// ascii icons, else the icon, else the mod diamond.
    pub fn glyph(&self, icons: IconSet) -> String {
        match icons {
            IconSet::Ascii => self.ascii.clone().unwrap_or_else(|| "M".into()),
            IconSet::Unicode => self.icon.clone().unwrap_or_else(|| "\u{25c6}".into()),
        }
    }
}

/// Remembered pinned dock state (settings
/// `pinned_mod_state`, refs #557): which pinned mod is
/// active (None = turned off, remembered) and whether its
/// dock is visible. Absent key = first run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedModState {
    pub active: Option<String>,
    pub visible: bool,
}

/// One dir mod (refs #576): settings `dir_mods`
/// `[{dir, mod}]`, declared by the user — never by the
/// mod itself, so an installed mod cannot pop itself
/// open because the user walked into a folder. When the
/// focused local pane's root cwd is `dir` or under it,
/// the status bar shows one badge for the longest match;
/// no mod code runs until the user clicks it (or presses
/// `prefix+d`). Badge only: never auto-opens a dock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirMod {
    /// As configured (display in hover/menu/`--check`).
    pub dir: String,
    /// Expanded + normalized dir used for matching
    /// (`~` against $HOME, canonicalized when it exists
    /// so a symlinked spelling still matches the physical
    /// root cwd hc reports).
    pub dir_path: PathBuf,
    /// Short mod name (identity for open/dedupe).
    pub name: String,
    /// As configured: a mod name or a path.
    pub mod_ref: String,
    /// Resolved entry file, when found. None = not
    /// installed where we can see; the badge still shows
    /// with a warning and clicking names the problem.
    pub path: Option<PathBuf>,
    pub icon: Option<String>,
    pub ascii: Option<String>,
    pub label: Option<String>,
}

impl DirMod {
    /// Hover name: manifest label, else mod name.
    pub fn display_label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
    /// Badge glyph: ascii label under ascii icons, else
    /// the manifest icon, else the mod diamond (same
    /// fallback as pinned buttons, refs #557).
    pub fn glyph(&self, icons: IconSet) -> String {
        match icons {
            IconSet::Ascii => self.ascii.clone().unwrap_or_else(|| "M".into()),
            IconSet::Unicode => self.icon.clone().unwrap_or_else(|| "\u{25c6}".into()),
        }
    }
    /// Not installed where we can see (badge warns).
    pub fn missing(&self) -> bool {
        match &self.path {
            Some(path) => !path.exists(),
            None => true,
        }
    }
}

/// Trust state of one project mod (refs #582): mods are
/// not sandboxed, so project code runs only after an
/// explicit allow for this exact directory + content
/// hash. Deny is remembered too; the badge stays quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectTrust {
    #[default]
    Untrusted,
    Allowed,
    Denied,
}

impl ProjectTrust {
    pub fn label(self) -> &'static str {
        match self {
            ProjectTrust::Untrusted => "untrusted",
            ProjectTrust::Allowed => "trusted",
            ProjectTrust::Denied => "denied",
        }
    }
}

/// One project mod (refs #582): `<project>/.herdr-mods/
/// <name>/mod.json` + `mod.js`, discovered by walking up
/// from the focused local pane's cwd (nearest ancestor
/// `.herdr-mods/` wins, like AGENTS.md). Discovery parses
/// the manifest as data only — no mod code runs on cd,
/// badge, hover, or `--check`; code runs only after
/// trust + an explicit open. `error` (symlink escaping
/// the project, malformed manifest, no entry, oversized
/// tree) refuses the open honestly, badge warns `!`.
#[derive(Debug, Clone)]
pub struct ProjectMod {
    /// Directory name under `.herdr-mods/` (identity base).
    pub name: String,
    /// Ancestor dir holding `.herdr-mods/` (canonical).
    pub project_dir: PathBuf,
    /// `<project_dir>/.herdr-mods/<name>`.
    pub dir: PathBuf,
    /// Entry file (`main.js` wins, else `mod.js`).
    pub entry: Option<PathBuf>,
    pub icon: Option<String>,
    pub ascii: Option<String>,
    pub label: Option<String>,
    /// Same name as a bundled/installed/pinned mod: the
    /// project one is labelled `(project)` everywhere and
    /// gets a distinct dock identity, never shadowing it.
    pub collision: bool,
    /// Manifest `"primary": true` (refs #598): this mod
    /// claims the badge ahead of name order. Kept even
    /// when refused later (symlink escape, caps) or
    /// trust-denied, so the badge stays honest on it
    /// instead of silently falling through. A broken
    /// manifest cannot claim it (`primary` unreadable).
    pub primary: bool,
    pub trust: ProjectTrust,
    /// A decision exists for this dir+mod but the content
    /// hash changed since: prompt again, naming the change.
    pub changed: bool,
    /// SHA-256 of the whole mod directory (every file,
    /// recursively, relative path + bytes). None on error.
    pub hash: Option<String>,
    pub error: Option<String>,
    /// Manifest placement/overlay/title (data only).
    pub info: ModInfo,
}

impl ProjectMod {
    /// Dock/overlay identity: distinct on name collision.
    pub fn identity(&self) -> String {
        if self.collision {
            format!("{} (project)", self.name)
        } else {
            self.name.clone()
        }
    }
    /// Hover/menu name: manifest label, else name; a
    /// collision always carries the `(project)` label.
    pub fn display_label(&self) -> String {
        let base = self.label.as_deref().unwrap_or(&self.name);
        if self.collision && !base.ends_with("(project)") {
            format!("{base} (project)")
        } else {
            base.to_string()
        }
    }
    /// Badge glyph (same fallback as dir/pinned mods).
    pub fn glyph(&self, icons: IconSet) -> String {
        match icons {
            IconSet::Ascii => self.ascii.clone().unwrap_or_else(|| "M".into()),
            IconSet::Unicode => self.icon.clone().unwrap_or_else(|| "\u{25c6}".into()),
        }
    }
}

/// Result of one project-mod discovery walk (refs #582).
/// `project_dir` is the nearest ancestor holding
/// `.herdr-mods/` (even when it holds no usable mod —
/// nearest wins, an empty one opts the subtree out);
/// `error` is a discovery-level refusal (the
/// `.herdr-mods` symlink itself escaping the project).
#[derive(Debug, Clone, Default)]
pub struct ProjectDiscovery {
    pub project_dir: Option<PathBuf>,
    pub mods: Vec<ProjectMod>,
    pub error: Option<String>,
}

/// Lexically normalize an absolute path for dir-mod
/// matching (refs #576): `.` drops, `..` pops one
/// component (never past the root), trailing slashes
/// drop. No filesystem access, no symlink resolution.
fn normalize_abs_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::RootDir => out.push(std::path::MAIN_SEPARATOR_STR),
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

/// Canonicalize as much of `path` as exists (refs
/// #613): nearest existing ancestor canonicalizes
/// (macOS /var -> /private/var, Windows verbatim
/// prefix + separators), missing tail components
/// re-append lexically. A not-yet-existing subdir of
/// a real project still discovers with the canonical
/// project identity trust is recorded under.
fn canonicalize_lenient(path: &Path) -> PathBuf {
    let normalized = normalize_abs_path(path);
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur: &Path = &normalized;
    loop {
        if let Ok(canon) = std::fs::canonicalize(cur) {
            let mut out = normalize_abs_path(&canon);
            for part in tail.iter().rev() {
                out.push(part);
            }
            return normalize_abs_path(&out);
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

/// Absolute dir identity on either family (refs
/// #539/#613): native absolute, or Unix-absolute
/// (`/work/app`) viewed from a Windows client.
fn is_abs_dir_str(dir: &str) -> bool {
    Path::new(dir).is_absolute() || dir.starts_with('/')
}

/// Expand a configured `dir_mods` dir (refs #576): `~`
/// and `~/...` against $HOME, absolute as-is. A relative
/// dir is refused (None) — it would resolve against the
/// process cwd, which is never identity (#120); the
/// caller reports and skips the entry. An existing dir
/// canonicalizes so symlinked spellings match the
/// physical root cwd; a missing dir stays lexical (the
/// badge simply never matches until it exists).
pub fn expand_dir_mod_dir(dir: &str) -> Option<PathBuf> {
    let dir = dir.trim();
    if dir.is_empty() || dir.chars().any(char::is_control) {
        return None;
    }
    let expanded = if dir == "~" || dir.starts_with("~/") {
        let home = std::env::var_os("HOME")
            .filter(|h| Path::new(h).is_absolute())?;
        let mut path = PathBuf::from(home);
        if let Some(rest) = dir.strip_prefix("~/") {
            path.push(rest);
        }
        path
    } else if is_abs_dir_str(dir) {
        PathBuf::from(dir)
    } else {
        return None;
    };
    let normalized = normalize_abs_path(&expanded);
    Some(canonicalize_lenient(&normalized))
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    /// Settings keys rtui applied.
    pub applied: Vec<String>,
    /// Recognized herdr-app keys with no cell equivalent.
    pub recognized: Vec<String>,
    /// Unknown keys, ignored.
    pub unknown: Vec<String>,
    /// Keybindings accepted (chord -> action, with source).
    pub bindings: Vec<String>,
    /// Keybindings with no rtui equivalent / bad specs.
    pub bindings_ignored: Vec<String>,
    pub errors: Vec<String>,
    pub sources: Vec<String>,
}

/// Chrome status-symbol set (settings `icons`, rtui
/// extension): `unicode` (default) draws ● ○ ! × ?; `ascii`
/// draws * o ! x ? for terminals/fonts without the geometric
/// shapes. Shape always differs per state, never color alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconSet {
    #[default]
    Unicode,
    Ascii,
}

impl IconSet {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "unicode" => Some(Self::Unicode),
            "ascii" => Some(Self::Ascii),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Unicode => "unicode",
            Self::Ascii => "ascii",
        }
    }
}

/// Sidebar space folding (settings `space_fold`, rtui
/// extension): `manual` (default) folds only on click/`h`;
/// `accordion` keeps only the active space expanded —
/// switching space or moving selection into another space
/// folds the rest. Fold state itself is session-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpaceFold {
    #[default]
    Manual,
    Accordion,
}

impl SpaceFold {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "manual" => Some(Self::Manual),
            "accordion" => Some(Self::Accordion),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Accordion => "accordion",
        }
    }
}

/// Sidebar plain-pane rows (settings
/// `sidebar_idle_panes`, rtui extension, refs #768):
/// `collapse` (default) hides plain idle pane rows
/// behind the `◆`/`○`/`!` summary counts on the
/// space/branch row (news panes keep their row);
/// `show` lists every pane row as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarIdlePanes {
    #[default]
    Collapse,
    Show,
}

impl SidebarIdlePanes {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "collapse" => Some(Self::Collapse),
            "show" => Some(Self::Show),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Collapse => "collapse",
            Self::Show => "show",
        }
    }
}

/// Clickable chrome bar (settings `click_bar`, rtui
/// extension, #301): `full` (default) shows every click
/// target, `compact` shows fewer, `off` hides the bar.
/// Keyboard paths (`prefix+=` menu) work in every mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClickBar {
    #[default]
    Full,
    Compact,
    Off,
}

impl ClickBar {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "full" => Some(Self::Full),
            "compact" => Some(Self::Compact),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Compact => "compact",
            Self::Off => "off",
        }
    }
}

/// Canvas/paint_path backend (settings `paint_graphics`,
/// rtui extension, refs #513): `auto` (default) = kitty
/// pixels when the outer terminal answered the kitty probe
/// and `mod_graphics` is on, braille otherwise; `kitty` =
/// kitty pixels whenever the probe answered, even with
/// `mod_graphics: false` (svg/image still follow
/// `mod_graphics`); `braille` = never kitty for canvas.
/// No mode ever paints placeholders into a terminal that
/// did not answer the probe — braille is always the
/// honest fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaintGraphics {
    #[default]
    Auto,
    Kitty,
    Braille,
}

impl PaintGraphics {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "auto" => Some(Self::Auto),
            "kitty" => Some(Self::Kitty),
            "braille" => Some(Self::Braille),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Kitty => "kitty",
            Self::Braille => "braille",
        }
    }
    /// May canvas nodes use kitty pixels this run?
    pub fn canvas_kitty(self, mod_graphics: bool, outer_kitty: bool) -> bool {
        outer_kitty
            && match self {
                Self::Auto => mod_graphics,
                Self::Kitty => true,
                Self::Braille => false,
            }
    }
}

/// Tailnet face endpoint (refs #854): opt-in only.
/// `bind` must be this machine's Tailscale CGNAT address
/// (100.64.0.0/10) and `allow` a non-empty WhoIs allowlist
/// (login name or node name). The brain serves the face
/// API there in addition to loopback; never LAN/public,
/// never Funnel. Absent = off.
#[derive(Debug, Clone, PartialEq)]
pub struct TailnetSettings {
    pub bind: String,
    pub allow: Vec<String>,
}

/// True for a Tailscale CGNAT IPv4 address (100.64/10).
pub fn is_tailnet_ipv4(raw: &str) -> bool {
    let parts: Vec<&str> = raw.trim().split('.').collect();
    if parts.len() != 4 { return false; }
    let mut octets = [0u16; 4];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || part.len() > 3
            || !part.chars().all(|c| c.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0')) {
            return false;
        }
        match part.parse::<u16>() {
            Ok(v) if v <= 255 => octets[i] = v,
            _ => return false,
        }
    }
    octets[0] == 100 && (64..=127).contains(&octets[1])
}

/// Internal web dashboard settings (rtui extension, refs
/// #782): always-on `127.0.0.1` + token by default;
/// `"web": false` opts out, `"web": {"port": 47890,
/// "static_dir": "~/site"}` overrides. Never LAN/public.
/// Opt-in tailnet face endpoint: `"web": {"tailnet":
/// {"bind": "100.x.y.z", "allow": ["login-or-node"]}}`
/// (refs #854).
#[derive(Debug, Clone, PartialEq)]
pub struct WebSettings {
    pub enabled: bool,
    pub port: u16,
    pub static_dir: Option<PathBuf>,
    pub tailnet: Option<TailnetSettings>,
}

impl Default for WebSettings {
    fn default() -> Self {
        WebSettings { enabled: true, port: 47890, static_dir: None, tailnet: None }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub app_home: PathBuf,
    pub rtui_home: PathBuf,
    pub palette: Palette,
    pub sidebar_width: u16,
    /// Left spaces/machines sidebar visible (`show_sidebar`
    /// in settings.json, rtui extension). Default true;
    /// `prefix+b` (Ctrl+B b) toggles it at runtime.
    pub sidebar_visible: bool,
    /// Legacy `main_split` (#70 top-strip percent), kept only
    /// so a saved value can be reported honestly in --check:
    /// since #195 mods dock by manifest place/size and this
    /// value is never applied or reinterpreted. 0 = no mod
    /// shown by default, matching the new default frame.
    pub main_split: u16,
    /// True when a settings layer actually set `main_split`.
    pub main_split_explicit: bool,
    /// Per-mod dock size saved by resize (#195): mod name ->
    /// cells (columns for a right/left dock, rows for
    /// bottom/top). Wins over the manifest `size` for that
    /// mod only, so resizing the clock never resizes files.
    pub mod_sizes: std::collections::BTreeMap<String, u16>,
    /// Where mouse/keyboard resize persists `sidebar_width` /
    /// `mod_sizes`: the `--config` file if given, else the
    /// rtui-home settings.json. None under `--no-config`
    /// (resize is session-only then).
    pub persist_path: Option<PathBuf>,
    /// Pane border line style (Zellij-inspired; default rounded).
    pub border_style: BorderStyle,
    /// Horizontal pane padding in cells, 0..=2 (rtui
    /// extension). Default 0: tight, Zellij-like, no outer
    /// margin and no vertical padding.
    pub padding: u16,
    /// Zellij-style top tab bar (rtui extension). Default true.
    pub show_tab_bar: bool,
    /// Bottom mode/help status bar (rtui extension). Default true.
    pub show_status_bar: bool,
    /// Chrome status-symbol set (rtui extension). Default unicode.
    pub icons: IconSet,
    /// Clickable chrome bar mode (rtui extension, #301).
    /// Default full; see `ClickBar`.
    pub click_bar: ClickBar,
    /// Per-space identity color (rtui extension): true = auto
    /// (deterministic hue per space name), false = off.
    pub space_color: bool,
    /// Per-space color overrides: name -> #rrggbb.
    pub space_colors: BTreeMap<String, String>,
    /// Per-agent colour overrides (refs #592): agent
    /// name (lowercase) -> palette hue name or #rrggbb.
    pub agent_colors: BTreeMap<String, String>,
    /// Sidebar space folding mode (rtui extension).
    /// Default manual; see `SpaceFold`.
    pub space_fold: SpaceFold,
    /// Sidebar plain-pane rows (rtui extension, refs
    /// #768). Default collapse; see `SidebarIdlePanes`.
    pub sidebar_idle_panes: SidebarIdlePanes,
    /// Which-key menu after prefix pause (rtui extension).
    pub which_key: bool,
    /// Stack mode default for tabs at launch / new tabs
    /// (rtui extension, refs #427). Default true; the
    /// per-tab `prefix+Shift+s` toggle is session-only and
    /// restart returns to this default.
    pub stack_default: bool,
    /// One-icon motion (rtui extension, refs #450):
    /// working spinner + blocked pulse in the existing
    /// status cell. Default true; `"motion": false`
    /// keeps every icon still.
    pub motion: bool,
    /// Kitty graphics in the attached pane (rtui extension,
    /// refs #456). Default true; `"pane_graphics": false`
    /// never probes the outer terminal and never answers
    /// the kitty query, so programs fall back themselves.
    pub pane_graphics: bool,
    /// Mod svg()/image() as real pixels in kitty terminals
    /// (rtui extension, refs #465). Default true;
    /// `"mod_graphics": false` keeps the glyph fallback.
    pub mod_graphics: bool,
    /// Canvas/paint_path backend (rtui extension, refs
    /// #513). Default auto; see `PaintGraphics`.
    pub paint_graphics: PaintGraphics,
    /// Debug overlay starts open (rtui extension, refs
    /// #470). Default false: session-only toggle
    /// (`prefix+Shift+d` / menu), zero cells when closed.
    /// `"debug_overlay": true` starts it on. Separate
    /// from the `--debug` hc-discovery trace.
    pub debug_overlay: bool,
    /// Host pointer publish starts on (refs #472). Default
    /// false: guests don't see the host pointer until the
    /// host opts in (shares dialog `p` toggles per session).
    pub share_host_pointer: bool,
    /// Delay before which-key shows, ms (rtui extension).
    pub which_key_delay_ms: u64,
    /// Auto-launch hc on TUI startup when no socket answers
    /// (rtui extension, issue #33). Default true; never applies
    /// to `--demo` / `--check` / `--snapshot`.
    pub auto_launch_hc: bool,
    /// hc binary for auto-launch (rtui extension): a path, or a
    /// bare name searched on PATH. None = $HC_BIN, else `hc`
    /// on PATH.
    pub hc_path: Option<PathBuf>,
    /// Upstream herdr-app `core` setting: the herdr-core
    /// binary to use when it isn't where discovery looks
    /// (herdr-app src/core_bin.rs `find`). Read from rtui
    /// settings, else — narrow #132 exception, connection
    /// info only — the `core` key of the herdr-app home
    /// settings.json, so an existing herdr-app install's
    /// chosen core is found. No other app-home key is read.
    pub core: Option<String>,
    /// Where `core` came from, for --debug/--check.
    pub core_source: Option<String>,
    /// Settings `worktrees.directory` (upstream herdr-app
    /// key): root under which `herdr.worktree` creates
    /// `<repo-slug>-<hash8>/<job>/<worker>`. None =
    /// `<rtui_home>/worktrees`. `~/` expands; a relative
    /// value resolves against the rtui home.
    pub worktrees_directory: Option<PathBuf>,
    /// Default mod path from config/discovery, if any.
    pub default_mod: Option<PathBuf>,
    /// True only when settings named the default mod (`"mod"`).
    /// A merely discovered installed mod does not dock at
    /// startup (#195: no mod pane by default); a settings
    /// default is the user enabling that mod.
    pub default_mod_explicit: bool,
    pub session: Option<String>,
    pub socket: Option<PathBuf>,
    /// Prefix chord (legacy style), default ctrl+b. Must be
    /// a ctrl/alt/cmd chord; invalid values fall back to
    /// ctrl+b and are reported (#163 PR2).
    pub prefix: Chord,
    /// User keys.json bindings with real scopes (#163 PR2).
    pub key_bindings: Vec<KeyBinding>,
    /// Active layout name: settings `layout` at startup,
    /// then whatever `prefix+L` switched to (#194, session
    /// only). Drives `layout:<name>` key scope.
    pub layout_name: Option<String>,
    /// Settings theme/colors under the layout root look
    /// (#194): a layout switch recomputes the palette from
    /// these, so the previous layout's colors never leak
    /// into the next one. A `--theme` CLI flag replaces
    /// both at startup; an explicit layout switch may then
    /// override it for the session.
    pub base_theme: Option<String>,
    pub base_colors: Map<String, Value>,
    pub base_appearance: Option<String>,
    /// Settings `start_focus`: pane (default) or sidebar.
    pub start_focus: StartFocus,
    /// Settings `start_locked`: start locked in Pane focus.
    pub start_locked: bool,
    /// Settings `start_mode`: command (default) or type.
    pub start_mode: StartMode,
    /// Settings `knownAgents` (refs #533): extra agent
    /// program names for wrapper/descendant detection,
    /// beyond the built-in known list. Basenames,
    /// lowercased, deduped. Empty = built-ins only.
    pub known_agents: Vec<String>,
    /// Mod hotkeys disabled by config (`hotkeys: false` or
    /// `hotkeys: {"disable": [...]}` / remap entries).
    pub hotkeys_enabled: bool,
    pub hotkey_remap: BTreeMap<String, String>,
    pub mods: Vec<ModInfo>,
    /// Kept overlay windows from settings `overlay_windows`
    /// (#192); reopened at TUI startup.
    pub overlay_windows: Vec<KeptWindow>,
    /// Remembered floatable-pane rect from settings
    /// `float_pane_rect` {x,y,w,h} (refs #667), offsets
    /// from the output area; the next float reopens
    /// there. None = default centered 60% rect.
    pub float_pane_rect: Option<(u16, u16, u16, u16)>,
    /// Pinned tabs from settings `pinned_tabs` (slice 2,
    /// rtui extension); restored as tabs at startup.
    pub pinned_tabs: Vec<PinnedTab>,
    /// Persisted tabs/layouts `layout_tabs` (#497).
    pub layout_tabs: Vec<LayoutTab>,
    /// Folded dir spaces from settings `folded_spaces`
    /// (refs #497): (machine, exact dir) pairs, remembered
    /// across restarts. Legacy no-dir spaces fold
    /// session-only and are never written here.
    pub folded_spaces: Vec<(String, String)>,
    /// Custom space display labels from settings
    /// `space_names` (refs #497): (machine, exact dir,
    /// label). Display only — identity stays machine+dir;
    /// empty label is never stored (clearing removes the
    /// entry and the fish label returns).
    pub space_names: Vec<(String, String, String)>,
    /// Bookmark dirs from settings `bookmarks`
    /// (refs #497 slice 2): (machine, exact dir). Empty
    /// bookmark shows as a space row; click/Enter spawns
    /// there; removing never kills a pane.
    pub bookmarks: Vec<(String, String)>,
    /// Pinned mods from settings `pinned_mods` /
    /// `--pinned-mod` (refs #557), capped at
    /// `PINNED_MOD_CAP` shown buttons.
    pub pinned_mods: Vec<PinnedMod>,
    /// Pinned entries past the cap, by name: named in the
    /// config report and the menu, never silently dropped.
    pub pinned_overflow: Vec<String>,
    /// Remembered pinned state; None = first run.
    pub pinned_state: Option<PinnedModState>,
    /// Dir mods from settings `dir_mods` (refs #576):
    /// badge-only place trigger for the focused pane.
    pub dir_mods: Vec<DirMod>,
    /// Project mods (refs #582): settings
    /// `"project_mods": false` disables `.herdr-mods/`
    /// discovery entirely. Default on; discovery is
    /// badge-only and trust-gated, never auto-open.
    pub project_mods: bool,
    /// Internal web dashboard (refs #782), see WebSettings.
    pub web: WebSettings,
    pub report: Report,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            app_home: PathBuf::new(),
            rtui_home: PathBuf::new(),
            palette: Palette::default(),
            sidebar_width: 17,
            sidebar_visible: true,
            main_split: 0,
            main_split_explicit: false,
            mod_sizes: std::collections::BTreeMap::new(),
            persist_path: None,
            border_style: BorderStyle::Rounded,
            padding: 0,
            show_tab_bar: true,
            show_status_bar: true,
            icons: IconSet::Unicode,
            click_bar: ClickBar::Full,
            space_fold: SpaceFold::Manual,
            sidebar_idle_panes: SidebarIdlePanes::Collapse,
            space_color: true,
            space_colors: BTreeMap::new(),
            agent_colors: BTreeMap::new(),
            which_key: true,
            stack_default: true,
            motion: true,
            pane_graphics: true,
            mod_graphics: true,
            paint_graphics: PaintGraphics::Auto,
            debug_overlay: false,
            share_host_pointer: false,
            which_key_delay_ms: 800,
            auto_launch_hc: true,
            hc_path: None,
            core: None,
            core_source: None,
            worktrees_directory: None,
            default_mod: None,
            default_mod_explicit: false,
            session: None,
            socket: None,
            prefix: parse_chord("ctrl+b").unwrap(),
            key_bindings: Vec::new(),
            layout_name: None,
            base_theme: None,
            base_colors: Map::new(),
            base_appearance: None,
            start_focus: StartFocus::Pane,
            start_locked: false,
            start_mode: StartMode::Command,
            known_agents: Vec::new(),
            hotkeys_enabled: true,
            hotkey_remap: BTreeMap::new(),
            mods: Vec::new(),
            overlay_windows: Vec::new(),
            float_pane_rect: None,
            pinned_tabs: Vec::new(),
            layout_tabs: Vec::new(),
            folded_spaces: Vec::new(),
            space_names: Vec::new(),
            bookmarks: Vec::new(),
            pinned_mods: Vec::new(),
            pinned_overflow: Vec::new(),
            pinned_state: None,
            dir_mods: Vec::new(),
            project_mods: true,
            web: WebSettings::default(),
            report: Report::default(),
        }
    }
}


/// One `/config` Settings row (refs #636).
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigRow {
    pub key: String,
    /// Effective value as shown / typed.
    pub value: String,
    /// `settings` | `default` | `CLI`.
    pub source: String,
    pub hint: String,
    /// Allowed values for Left/Right cycling; empty =
    /// read-only complex key.
    pub values: Vec<String>,
    pub editable: bool,
    /// Saves now, applies on restart (labelled, never
    /// faked as live).
    pub restart: bool,
}

/// Closest `/config` keys for an unknown-key hint:
/// prefix/substring hits first, then small edit distance.
pub fn closest_config_keys(rows: &[ConfigRow], key: &str) -> Vec<String> {
    let key_l = key.to_lowercase();
    let mut scored: Vec<(usize, String)> = rows
        .iter()
        .map(|r| {
            let k = r.key.to_lowercase();
            let score = if k.starts_with(&key_l) || key_l.starts_with(&k) {
                0
            } else if k.contains(&key_l) || key_l.contains(&k) {
                1
            } else {
                2 + edit_distance(&k, &key_l)
            };
            (score, r.key.clone())
        })
        .filter(|(score, _)| *score <= 5)
        .collect();
    scored.sort();
    scored.into_iter().take(3).map(|(_, k)| k).collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i];
        for j in 1..=b.len() {
            cur.push(
                (prev[j] + 1)
                    .min(cur[j - 1] + 1)
                    .min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1])),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

/// CLI overrides that beat every config layer.
#[derive(Debug, Default, Clone)]
pub struct Overrides {
    pub config_file: Option<PathBuf>,
    pub app_home: Option<PathBuf>,
    pub rtui_home: Option<PathBuf>,
    pub theme: Option<String>,
    pub border_style: Option<String>,
    pub padding: Option<String>,
    pub show_tab_bar: Option<bool>,
    pub show_status_bar: Option<bool>,
    pub show_sidebar: Option<bool>,
    pub icons: Option<String>,
    pub click_bar: Option<String>,
    pub space_color: Option<String>,
    pub auto_launch_hc: Option<bool>,
    pub hc_path: Option<PathBuf>,
    pub session: Option<String>,
    pub socket: Option<PathBuf>,
    pub no_config: bool,
}

/// Env path, absolute only (#120): a relative HOME/XDG/HERDR_*_HOME
/// would resolve under the cwd, so it is ignored.
fn env_path_from(get: &dyn Fn(&str) -> Option<String>, var: &str) -> Option<PathBuf> {
    get(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Termux (Android): $PREFIX is /data/data/com.termux/files/usr,
/// $HOME is the sibling .../files/home, $TMPDIR is $PREFIX/tmp.
/// XDG vars are normally unset there.
fn is_termux_prefix(prefix: &Path) -> bool {
    prefix.components().any(|c| c.as_os_str() == "com.termux")
        || prefix.ends_with("files/usr")
}

/// Home directory: $HOME on Unix/macOS/Termux, %USERPROFILE% on
/// Windows (where HOME is usually unset). If HOME is missing in
/// Termux, derive it from $PREFIX (../home). herdr-app uses
/// ~/.config/herdr-app on every OS, so the .config suffix is
/// kept on Windows and Termux too.
fn home_dir_from(get: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    if let Some(p) = env_path_from(get, "HOME").or_else(|| env_path_from(get, "USERPROFILE")) {
        return p;
    }
    if let Some(prefix) = env_path_from(get, "PREFIX") {
        if is_termux_prefix(&prefix) {
            if let Some(parent) = prefix.parent() {
                return parent.join("home");
            }
        }
    }
    PathBuf::default()
}

/// The user's home directory for mods (`herdr.home()`,
/// upstream herdr.d.ts): $HOME / %USERPROFILE% (Termux
/// $PREFIX derivation included), "/" when none is known —
/// the same fallback upstream herdr-app uses, never "".
pub fn user_home() -> PathBuf {
    let home = home_dir_from(&|k| std::env::var(k).ok());
    if home.as_os_str().is_empty() {
        PathBuf::from("/")
    } else {
        home
    }
}

/// Bare account name from a raw OS value (refs #766):
/// trims whitespace/newline and strips a Windows
/// `DOMAIN\` prefix. Unknown (`None`), empty, or a
/// value still carrying whitespace/control characters
/// after trimming is honest "" — never a guess.
fn bare_username(raw: Option<&str>) -> String {
    let Some(raw) = raw else { return String::new() };
    let name = raw.trim().rsplit('\\').next().unwrap_or("");
    if name.is_empty()
        || name.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        String::new()
    } else {
        name.to_string()
    }
}

/// OS account name for mods (`herdr.username()`, rtui
/// extension refs #766; upstream herdr.d.ts has `home()`
/// only): from the OS account database — `getpwuid_r`
/// on the effective uid (Unix/macOS/Android), the
/// Windows account name via `GetUserNameW` — never
/// $USER/%USERNAME% env, which is spoofable and often
/// inherited unchanged across sudo/shared sessions.
/// Bare name on every platform; "" when the account
/// cannot be resolved. Cached: herdr_data rebuilds per
/// snapshot and NSS lookups are not free.
pub fn username() -> String {
    static CACHE: std::sync::OnceLock<String> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(os_username).clone()
}

#[cfg(unix)]
fn os_username() -> String {
    // SAFETY: getpwuid_r writes into our pwd + buffer;
    // pw_name is copied out before either is dropped.
    // Buffer grows on ERANGE (large NSS records).
    unsafe {
        let uid = libc::geteuid();
        let mut size = 1024usize;
        loop {
            let mut pwd: libc::passwd = std::mem::zeroed();
            let mut buf = vec![0u8; size];
            let mut result: *mut libc::passwd =
                std::ptr::null_mut();
            let rc = libc::getpwuid_r(
                uid,
                &mut pwd,
                buf.as_mut_ptr() as *mut libc::c_char,
                size,
                &mut result,
            );
            if rc == libc::ERANGE && size < 64 * 1024 {
                size *= 2;
                continue;
            }
            if rc != 0 || result.is_null() || pwd.pw_name.is_null()
            {
                return String::new();
            }
            let name = std::ffi::CStr::from_ptr(pwd.pw_name)
                .to_string_lossy()
                .into_owned();
            return bare_username(Some(&name));
        }
    }
}

#[cfg(windows)]
fn os_username() -> String {
    #[link(name = "advapi32")]
    extern "system" {
        fn GetUserNameW(
            buffer: *mut u16,
            size: *mut u32,
        ) -> i32;
    }
    // SAFETY: GetUserNameW writes at most `size` UTF-16
    // units into our buffer and reports the count
    // including the NUL terminator on success.
    unsafe {
        let mut buf = [0u16; 256];
        let mut size = buf.len() as u32;
        if GetUserNameW(buf.as_mut_ptr(), &mut size) == 0
            || size == 0
        {
            return String::new();
        }
        let name =
            String::from_utf16_lossy(&buf[..(size - 1) as usize]);
        bare_username(Some(&name))
    }
}

#[cfg(not(any(unix, windows)))]
fn os_username() -> String {
    String::new()
}

fn config_base_from(get: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    if let Some(p) = env_path_from(get, "XDG_CONFIG_HOME") {
        return p;
    }
    let home = home_dir_from(get);
    if home.as_os_str().is_empty() {
        // No absolute home: empty, never cwd-relative (#120).
        return PathBuf::default();
    }
    home.join(".config")
}

pub fn app_home(over: &Overrides) -> PathBuf {
    app_home_from(over, &|v| std::env::var(v).ok())
}

fn app_home_from(over: &Overrides, get: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    if let Some(p) = &over.app_home {
        return p.clone();
    }
    if let Some(p) = env_path_from(get, "HERDR_APP_HOME") {
        return p;
    }
    let base = config_base_from(get);
    if base.as_os_str().is_empty() {
        return PathBuf::default();
    }
    base.join("herdr-app")
}

pub fn rtui_home(over: &Overrides) -> PathBuf {
    rtui_home_from(over, &|v| std::env::var(v).ok())
}

fn rtui_home_from(over: &Overrides, get: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    if let Some(p) = &over.rtui_home {
        return p.clone();
    }
    if let Some(p) = env_path_from(get, "HERDR_RTUI_HOME") {
        return p;
    }
    let base = config_base_from(get);
    if base.as_os_str().is_empty() {
        return PathBuf::default();
    }
    base.join("herdr-rtui")
}

const APPLIED_KEYS: &[&str] = &[
    "theme", "appearance", "colors", "layout", "mod", "session", "socket",
    "sidebar_width", "hotkeys", "prefix", "border_style", "padding",
    "show_tab_bar", "show_status_bar", "show_sidebar", "icons", "click_bar", "space_color", "space_colors", "agent_colors", "space_fold", "sidebar_idle_panes", "which_key", "stack_default", "motion", "pane_graphics", "mod_graphics", "paint_graphics", "debug_overlay", "share_host_pointer", "which_key_delay_ms", "main_split", "mod_sizes",
    "layout_version", "start_focus", "start_locked", "start_mode", "knownAgents", "known_agents", "overlay_windows", "float_pane_rect", "pinned_tabs",
    "pinned_mods", "dir_mods", "project_mods",
    "pinned_mod_state", "layout_tabs", "folded_spaces", "space_names", "bookmarks",
    "auto_launch_hc", "hc_path", "core", "worktrees", "web",
];
const RECOGNIZED_KEYS: &[&str] = &[
    "zoom", "sounds", "wsl", "font", "font_size", "font_weight",
    "font_weight_bold", "font_ligatures", "terminal_rtl",
    "terminal_line_height", "terminal_cell_width", "terminal_scroll_speed",
    "ui_font", "telemetry", "clipboard_write", "copy_on_select",
    "pane_scrollbars", "minimum_contrast", "option_as_alt", "updates",
    "layouts",
];

/// `worktrees.directory` expansion: `~/…` against $HOME,
/// absolute as-is, relative against the rtui home (never the
/// process cwd, #120).
fn expand_worktrees_dir(dir: &str, rtui_home: &Path) -> Option<PathBuf> {
    if let Some(rest) = dir.strip_prefix("~/") {
        // Never a literal `~` directory under the cwd.
        return std::env::var_os("HOME")
            .filter(|h| Path::new(h).is_absolute())
            .map(|home| PathBuf::from(home).join(rest));
    }
    let path = PathBuf::from(dir);
    if path.is_absolute() {
        Some(path)
    } else if rtui_home.as_os_str().is_empty() {
        None
    } else {
        Some(rtui_home.join(path))
    }
}

/// The upstream `core` key from a settings.json, and nothing
/// else (see Config::load). Missing/broken file or a
/// non-string/empty value = None, never an error: discovery
/// falls through to the usual places, as upstream does.
fn read_core_setting(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value
        .get("core")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn read_json_file(path: &Path, report: &mut Report) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => {
            report.sources.push(path.display().to_string());
            Some(map)
        }
        Ok(_) => {
            report.errors.push(format!("{}: expected a JSON object", path.display()));
            None
        }
        Err(e) => {
            report.errors.push(format!("{}: {e}", path.display()));
            None
        }
    }
}

fn merge_into(dst: &mut Map<String, Value>, src: Map<String, Value>) {
    for (k, v) in src {
        // colors merge per token; everything else: later layer wins.
        if k == "colors" {
            if let (Some(Value::Object(d)), Value::Object(s)) = (dst.get_mut("colors"), &v) {
                for (ck, cv) in s {
                    d.insert(ck.clone(), cv.clone());
                }
                continue;
            }
        }
        dst.insert(k, v);
    }
}

/// Clean a pinned icon/ascii/label value (refs #557):
/// trimmed, no control chars, capped in chars. Empty or
/// dirty = None (the default glyph/label shows instead).
fn clean_pinned_text(value: Option<&str>, max_chars: usize) -> Option<String> {
    let v = value?.trim();
    if v.is_empty() || v.chars().any(char::is_control) {
        return None;
    }
    Some(v.chars().take(max_chars).collect())
}

/// Strip control characters from an untrusted display
/// string (refs #582 -R blocker): a project manifest,
/// mod directory name, or path must never emit terminal
/// escapes (OSC 52 clipboard write, title, colours)
/// into --check, the menu, hover, or feedback before
/// trust. Unlike clean_pinned_text this keeps the
/// readable remainder for error/report text.
pub fn clean_display_text(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).collect()
}

/// Short name for a pinned mod reference (refs #557): a
/// bare name is itself (canonicalized); a path to
/// `<name>/mod.js|main.js` is `<name>`; any other path is
/// its file stem. Never empty for a non-empty reference.
pub fn pinned_mod_name(mod_ref: &str) -> String {
    let path = Path::new(mod_ref);
    let is_path = mod_ref.contains('/') || mod_ref.contains('\\') || path.extension().is_some();
    if !is_path {
        return canonical_mod_name(mod_ref.trim()).to_string();
    }
    let file = path.file_name().map(|f| f.to_string_lossy().into_owned());
    if matches!(file.as_deref(), Some("mod.js") | Some("main.js")) {
        if let Some(dir) = path.parent().and_then(|d| d.file_name()) {
            return canonical_mod_name(&dir.to_string_lossy()).to_string();
        }
    }
    path.file_stem()
        .map(|f| canonical_mod_name(&f.to_string_lossy()).to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| mod_ref.trim().to_string())
}

/// Resolve one pinned reference to an entry file + manifest
/// identity (refs #557). A path is used as-is (`~/` expands
/// against $HOME; relative paths stay relative to the
/// process cwd only because the user wrote them that way in
/// their own settings — named mods never search the cwd,
/// #120). A bare name resolves like `--mod <name>`.
fn resolve_pinned_mod(
    mod_ref: &str,
    icon: Option<String>,
    ascii: Option<String>,
    label: Option<String>,
    show: bool,
    rtui_home: &Path,
) -> PinnedMod {
    let name = pinned_mod_name(mod_ref);
    let path = Path::new(mod_ref);
    let is_path = mod_ref.contains('/') || mod_ref.contains('\\') || path.extension().is_some();
    let resolved = if is_path {
        let expanded = if let Some(rest) = mod_ref.strip_prefix("~/") {
            std::env::var_os("HOME")
                .filter(|h| Path::new(h).is_absolute())
                .map(|home| PathBuf::from(home).join(rest))
                .unwrap_or_else(|| PathBuf::from(mod_ref))
        } else {
            PathBuf::from(mod_ref)
        };
        // A directory reference means its entry file.
        if expanded.is_dir() {
            mod_entry(&expanded).or(Some(expanded))
        } else {
            Some(expanded)
        }
    } else {
        resolve_named_mod(mod_ref.trim(), exe_dir().as_deref(), rtui_home)
    };
    // Manifest identity fills what config did not set;
    // config object fields always win (refs #557).
    let manifest = resolved.as_deref().map(manifest_for_entry);
    let (m_icon, m_ascii, m_label) = match &manifest {
        Some(m) => (
            m.icon.clone(),
            m.ascii.clone(),
            m.label.clone().or_else(|| m.title.clone()),
        ),
        None => (None, None, None),
    };
    PinnedMod {
        name,
        mod_ref: mod_ref.trim().to_string(),
        path: resolved,
        icon: icon.or(m_icon),
        ascii: ascii.or(m_ascii),
        label: label.or(m_label),
        show,
    }
}

fn discover_mods(home: &Path) -> Vec<ModInfo> {
    discover_mods_in(home, ModSourceKind::Installed)
}

/// Discover mods under `<root>/mods/` (#175): each child dir
/// with a `main.js`/`mod.js` entry (main.js wins, #132) or a
/// `mod.json` manifest. `root` is the rtui home (installed)
/// or a bundled root next to the binary. An empty root never
/// discovers anything (#120: no cwd fallback).
fn discover_mods_in(root: &Path, source: ModSourceKind) -> Vec<ModInfo> {
    let mut out = Vec::new();
    if root.as_os_str().is_empty() {
        return out;
    }
    let Ok(entries) = std::fs::read_dir(root.join("mods")) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for dir in dirs {
        let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        // #132: a main.js-only installed mod must not be
        // silently ignored; main.js wins over mod.js.
        let main = mod_entry(&dir);
        let manifest = dir.join("mod.json");
        if main.is_none() && !manifest.is_file() {
            continue;
        }
        let mut info = ModInfo {
            name,
            source,
            main,
            dir: dir.clone(),
            ..Default::default()
        };
        apply_manifest(&mut info, &manifest);
        out.push(info);
    }
    out
}

/// Read `place` / `size` / `focusable` / `title` / `overlay`
/// (#192) from a mod.json into
/// `info` (missing file = all defaults; broken JSON is
/// reported on the entry, never silently treated as valid).
/// Unknown fields are ignored, never an error (refs #692
/// slice 0): additive universal metadata (`renderers`,
/// `ui`, `panel`) must not refuse a mod here. Upstream
/// herdr-app `mod.json` strictness is UNVERIFIED (parser
/// not in this tree), so universal metadata stays
/// sidecar-safe until verified — see compat/baseline.json.
/// Manifest size cap (refs #582 -R blocker): discovery
/// parses untrusted project manifests before trust, so
/// the read is bounded — an oversized mod.json refuses
/// instead of loading unbounded bytes into memory.
const MANIFEST_MAX_BYTES: u64 = 64 * 1024;

/// Open a regular file without ever blocking on a FIFO
/// (refs #582 -R blocker): discovery touches untrusted
/// project paths before trust, and opening a FIFO (or a
/// symlink to one) blocks until a writer appears — the
/// size caps never get a chance to apply. Unix opens
/// O_NONBLOCK then fstats; non-regular files refuse.
/// Returns Ok(None) when the path does not exist.
pub(crate) fn open_regular_file(
    path: &Path,
) -> std::io::Result<Option<std::fs::File>> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        // O_NONBLOCK: Linux 0o4000, macOS/BSD 0x0004.
        #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd"))]
        opts.custom_flags(0x0004);
        #[cfg(not(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd")))]
        opts.custom_flags(0o4000);
    }
    match opts.open(path) {
        Ok(f) => {
            if f.metadata().map(|m| m.is_file()).unwrap_or(false) {
                Ok(Some(f))
            } else {
                Ok(None)
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn apply_manifest(info: &mut ModInfo, manifest: &Path) {
    use std::io::Read as _;
    // Non-regular manifest (FIFO, device, symlink to
    // one) refuses without opening: no hang before trust.
    if std::fs::metadata(manifest)
        .map(|m| !m.is_file())
        .unwrap_or(false)
    {
        info.manifest_error =
            Some("mod.json is not a regular file; refused".into());
        return;
    }
    let text = open_regular_file(manifest).and_then(|f| match f {
        Some(f) => {
            let mut buf = String::new();
            f.take(MANIFEST_MAX_BYTES + 1).read_to_string(&mut buf)?;
            Ok(buf)
        }
        None => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
    });
    if let Ok(text) = text {
        if text.len() as u64 > MANIFEST_MAX_BYTES {
            info.manifest_error = Some(format!(
                "mod.json over {} KiB; refused",
                MANIFEST_MAX_BYTES / 1024
            ));
            return;
        }
        match serde_json::from_str::<Value>(&text) {
            Ok(v) => {
                info.place = clean_pinned_text(v.get("place").and_then(|x| x.as_str()), 16);
                info.size = v.get("size").and_then(|x| x.as_f64());
                info.focusable = v.get("focusable").and_then(|x| x.as_bool()).unwrap_or(false);
                info.title = clean_pinned_text(v.get("title").and_then(|x| x.as_str()), 64);
                // Pinned-button identity (refs #557).
                info.icon = clean_pinned_text(v.get("icon").and_then(|x| x.as_str()), 4);
                info.ascii = clean_pinned_text(v.get("ascii").and_then(|x| x.as_str()), 8);
                info.label = clean_pinned_text(v.get("label").and_then(|x| x.as_str()), 32);
                // Project-mod badge choice (refs #598):
                // boolean true only. "yes"/1/false are
                // ignored, not a manifest error — a typo
                // must not refuse the whole mod.
                info.primary =
                    v.get("primary").and_then(|x| x.as_bool()) == Some(true);
                // #192: overlay defaults are parsed and
                // reported, never silently ignored; a bad
                // overlay object is a manifest error.
                if let Some(ov) = v.get("overlay") {
                    match OverlaySpec::parse(ov) {
                        Ok(spec) => info.overlay = Some(spec),
                        Err(e) => {
                            info.manifest_error =
                                Some(format!("mod.json: {e}"));
                        }
                    }
                }
            }
            Err(e) => info.manifest_error = Some(format!("mod.json: {e}")),
        }
    }
}

/// Manifest for a mod entry file (`.../<name>/mod.js` or
/// `main.js`): the sibling mod.json, if any (#195 dock
/// placement for `--mod <path>` / settings default, where no
/// picker entry exists). No sibling manifest = defaults.
pub fn manifest_for_entry(entry: &Path) -> ModInfo {
    let mut info = ModInfo {
        name: entry
            .parent()
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        dir: entry.parent().map(|d| d.to_path_buf()).unwrap_or_default(),
        main: Some(entry.to_path_buf()),
        ..Default::default()
    };
    if let Some(dir) = entry.parent() {
        apply_manifest(&mut info, &dir.join("mod.json"));
    }
    info
}

/// Trust store for project mods (refs #582): one JSON
/// file in the rtui home, never in the repo. Entries are
/// {dir, mod, hash, decision}; a decision binds the
/// project directory + mod name + whole-directory content
/// hash, so any file change asks again.
pub fn project_trust_path(rtui_home: &Path) -> PathBuf {
    rtui_home.join("project-mod-trust.json")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProjectTrustEntry {
    dir: String,
    name: String,
    hash: String,
    allowed: bool,
}

fn read_project_trust(rtui_home: &Path) -> Vec<ProjectTrustEntry> {
    if rtui_home.as_os_str().is_empty() {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(project_trust_path(rtui_home)) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(rows) = value.get("entries").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            Some(ProjectTrustEntry {
                dir: row.get("dir")?.as_str()?.to_string(),
                name: row.get("mod")?.as_str()?.to_string(),
                hash: row.get("hash")?.as_str()?.to_string(),
                allowed: match row.get("decision")?.as_str()? {
                    "allow" => true,
                    "deny" => false,
                    _ => return None,
                },
            })
        })
        .collect()
}

fn write_project_trust(
    rtui_home: &Path,
    entries: &[ProjectTrustEntry],
) -> Result<PathBuf, String> {
    if rtui_home.as_os_str().is_empty() {
        return Err("no rtui home to store project-mod trust".into());
    }
    std::fs::create_dir_all(rtui_home)
        .map_err(|e| format!("{}: {e}", rtui_home.display()))?;
    let rows: Vec<Value> = entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "dir": e.dir, "mod": e.name, "hash": e.hash,
                "decision": if e.allowed { "allow" } else { "deny" },
            })
        })
        .collect();
    let text = serde_json::to_string_pretty(
        &serde_json::json!({"version": 1, "entries": rows}),
    )
    .map_err(|e| e.to_string())?;
    let path = project_trust_path(rtui_home);
    // Write-then-rename: a crash mid-write never leaves a
    // half-written trust file that reads as "no decisions"
    // for one mod and garbage for the rest.
    let tmp = rtui_home.join("project-mod-trust.json.tmp");
    std::fs::write(&tmp, text + "\n")
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Remember an allow/deny decision (refs #582), replacing
/// any earlier decision for the same dir+mod.
pub fn record_project_trust(
    rtui_home: &Path,
    project_dir: &Path,
    name: &str,
    hash: &str,
    allowed: bool,
) -> Result<PathBuf, String> {
    let dir = project_dir.display().to_string();
    let mut entries = read_project_trust(rtui_home);
    entries.retain(|e| !(e.dir == dir && e.name == name));
    entries.push(ProjectTrustEntry {
        dir,
        name: name.to_string(),
        hash: hash.to_string(),
        allowed,
    });
    entries.sort_by(|a, b| (&a.dir, &a.name).cmp(&(&b.dir, &b.name)));
    write_project_trust(rtui_home, &entries)
}

/// Forget every decision for one dir+mod (refs #582
/// revoke / re-ask path): the next open prompts again.
/// Returns true when a decision was actually removed.
pub fn revoke_project_trust(
    rtui_home: &Path,
    project_dir: &Path,
    name: &str,
) -> Result<bool, String> {
    let dir = project_dir.display().to_string();
    let mut entries = read_project_trust(rtui_home);
    let before = entries.len();
    entries.retain(|e| !(e.dir == dir && e.name == name));
    if entries.len() == before {
        return Ok(false);
    }
    write_project_trust(rtui_home, &entries)?;
    Ok(true)
}

/// Caps for hashing a project mod directory (refs #582):
/// discovery runs on cwd change, so an unbounded tree
/// must refuse honestly instead of stalling the TUI.
const PROJECT_MOD_MAX_FILES: usize = 256;
const PROJECT_MOD_MAX_BYTES: u64 = 4 * 1024 * 1024;
const PROJECT_MOD_MAX_DEPTH: usize = 8;

/// SHA-256 of a whole project mod directory: every file
/// recursively (relative path + length + bytes, sorted),
/// so editing a helper re-prompts, not just `mod.js`.
/// A symlink whose target escapes the project directory
/// is refused; a symlink staying inside hashes its
/// target content under the link's relative path.
fn hash_project_mod_dir(
    dir: &Path,
    project_dir: &Path,
) -> Result<String, String> {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut visited: std::collections::HashSet<PathBuf> =
        std::collections::HashSet::new();
    // Stack of (path to walk, relative prefix, depth).
    let mut stack: Vec<(PathBuf, PathBuf, usize)> =
        vec![(dir.to_path_buf(), PathBuf::new(), 0)];
    while let Some((path, rel, depth)) = stack.pop() {
        if depth > PROJECT_MOD_MAX_DEPTH {
            return Err(format!(
                "project mod tree deeper than {PROJECT_MOD_MAX_DEPTH} levels; refused"
            ));
        }
        let canon = std::fs::canonicalize(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if !canon.starts_with(project_dir) {
            return Err(format!(
                "symlink {} escapes the project directory; refused",
                clean_display_text(&path.display().to_string())
            ));
        }
        if !visited.insert(canon.clone()) {
            continue; // symlink cycle inside the project
        }
        let mut children: Vec<PathBuf> = std::fs::read_dir(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .flatten()
            .map(|e| e.path())
            .collect();
        children.sort();
        // Push reversed so the walk hashes in sorted order.
        for child in children.into_iter().rev() {
            let name = child.file_name().unwrap_or_default().to_os_string();
            let child_rel = rel.join(&name);
            let meta = std::fs::symlink_metadata(&child)
                .map_err(|e| format!("{}: {e}", child.display()))?;
            let file_type = meta.file_type();
            if file_type.is_dir()
                || (file_type.is_symlink()
                    && std::fs::metadata(&child)
                        .map(|m| m.is_dir())
                        .unwrap_or(false))
            {
                stack.push((child, child_rel, depth + 1));
                continue;
            }
            if !file_type.is_file() && !file_type.is_symlink() {
                return Err(format!(
                    "{} is not a regular file; refused",
                    clean_display_text(&child.display().to_string())
                ));
            }
            let canon = std::fs::canonicalize(&child)
                .map_err(|e| format!("{}: {e}", child.display()))?;
            if !canon.starts_with(project_dir) {
                return Err(format!(
                    "symlink {} escapes the project directory; refused",
                    clean_display_text(&child.display().to_string())
                ));
            }
            // Cap before reading (refs #582 -R blocker):
            // metadata size is checked first, then the
            // file is streamed in chunks with the cap
            // enforced while reading, so a multi-GiB
            // blob in an untrusted repo refuses without
            // ever loading it into memory.
            files += 1;
            let declared = std::fs::metadata(&child)
                .map(|m| m.len())
                .unwrap_or(0);
            if files > PROJECT_MOD_MAX_FILES
                || bytes.saturating_add(declared) > PROJECT_MOD_MAX_BYTES
            {
                return Err(format!(
                    "project mod tree over {PROJECT_MOD_MAX_FILES} files / {} MiB; refused",
                    PROJECT_MOD_MAX_BYTES / (1024 * 1024)
                ));
            }
            hasher.update(child_rel.display().to_string().as_bytes());
            hasher.update([0u8]);
            hasher.update(declared.to_le_bytes());
            // Symlink-to-FIFO helper: metadata follows the
            // link, non-regular refuses before any open.
            if !std::fs::metadata(&child)
                .map(|m| m.is_file())
                .unwrap_or(false)
            {
                return Err(format!(
                    "{} is not a regular file; refused",
                    clean_display_text(&child.display().to_string())
                ));
            }
            let mut file = open_regular_file(&child)
                .map_err(|e| {
                    format!("{}: {e}", clean_display_text(&child.display().to_string()))
                })?
                .ok_or_else(|| {
                    format!(
                        "{} is not a regular file; refused",
                        clean_display_text(&child.display().to_string())
                    )
                })?;
            let mut chunk = [0u8; 64 * 1024];
            loop {
                use std::io::Read as _;
                let n = file.read(&mut chunk).map_err(|e| {
                    format!("{}: {e}", clean_display_text(&child.display().to_string()))
                })?;
                if n == 0 {
                    break;
                }
                bytes += n as u64;
                if bytes > PROJECT_MOD_MAX_BYTES {
                    return Err(format!(
                        "project mod tree over {PROJECT_MOD_MAX_FILES} files / {} MiB; refused",
                        PROJECT_MOD_MAX_BYTES / (1024 * 1024)
                    ));
                }
                hasher.update(&chunk[..n]);
            }
            hasher.update([0u8]);
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Discover project mods for a pane cwd (refs #582):
/// walk up from `cwd`, nearest ancestor `.herdr-mods/`
/// wins, subdirectories inherit. The walk stops at
/// `$HOME`: `~/.herdr-mods` badges only the home dir
/// itself, never every directory under it (a global mod
/// belongs in the rtui home, installed). Manifests are
/// parsed as data only; nothing here runs mod code.
/// `known_names` are bundled/installed/pinned names for
/// the `(project)` collision label.
pub fn discover_project_mods(
    cwd: &Path,
    rtui_home: &Path,
    known_names: &[String],
) -> ProjectDiscovery {
    let mut out = ProjectDiscovery::default();
    if !cwd.is_absolute()
        || cwd.to_string_lossy().chars().any(char::is_control)
    {
        return out;
    }
    let cwd_canon = canonicalize_lenient(cwd);
    let home = std::fs::canonicalize(user_home())
        .map(|p| normalize_abs_path(&p))
        .ok();
    let trust = read_project_trust(rtui_home);
    let mut ancestor: Option<&Path> = Some(&cwd_canon);
    while let Some(dir) = ancestor {
        if let Some(home) = &home {
            if dir == home && cwd_canon != *home {
                break;
            }
        }
        let candidate = dir.join(".herdr-mods");
        match std::fs::symlink_metadata(&candidate) {
            Ok(meta) => {
                // Nearest .herdr-mods wins from here, even
                // when it turns out empty or refused.
                out.project_dir = Some(dir.to_path_buf());
                if meta.file_type().is_symlink() {
                    match std::fs::canonicalize(&candidate) {
                        Ok(target) if target.starts_with(dir) => {}
                        _ => {
                            out.error = Some(format!(
                                "symlink {} escapes the project directory; refused",
                                clean_display_text(&candidate.display().to_string())
                            ));
                            return out;
                        }
                    }
                }
                if !candidate.is_dir() {
                    out.error = Some(format!(
                        "{} is not a directory; ignored",
                        clean_display_text(&candidate.display().to_string())
                    ));
                    return out;
                }
                let mut children: Vec<PathBuf> =
                    std::fs::read_dir(&candidate)
                        .map(|entries| {
                            entries.flatten().map(|e| e.path()).collect()
                        })
                        .unwrap_or_default();
                children.sort();
                for child in children {
                    let name = child
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    if name.starts_with('.') || !child.is_dir() {
                        continue;
                    }
                    // Control characters in a mod directory
                    // name (refs #582 -R blocker): the raw
                    // name must never reach the terminal.
                    // List it refused under a sanitized
                    // name; no manifest parse, no hash, no
                    // entry, code never runs.
                    if name.chars().any(char::is_control) {
                        let clean: String = clean_display_text(&name)
                            .trim()
                            .chars()
                            .take(32)
                            .collect();
                        let clean = if clean.is_empty() {
                            "unnamed".to_string()
                        } else {
                            clean
                        };
                        out.mods.push(ProjectMod {
                            collision: false,
                            primary: false,
                            icon: None,
                            ascii: None,
                            label: None,
                            name: clean.clone(),
                            project_dir: dir.to_path_buf(),
                            dir: child.clone(),
                            entry: None,
                            trust: ProjectTrust::Untrusted,
                            changed: false,
                            hash: None,
                            error: Some(
                                "mod name contains control characters; refused"
                                    .into(),
                            ),
                            info: ModInfo {
                                name: clean,
                                source: ModSourceKind::Project,
                                dir: child,
                                ..Default::default()
                            },
                        });
                        continue;
                    }
                    let mut info = ModInfo {
                        name: name.clone(),
                        source: ModSourceKind::Project,
                        dir: child.clone(),
                        ..Default::default()
                    };
                    apply_manifest(&mut info, &child.join("mod.json"));
                    let entry = mod_entry(&child);
                    info.main = entry.clone();
                    let mut error = info.manifest_error.clone();
                    if entry.is_none() && error.is_none() {
                        error = Some(
                            "no mod.js/main.js entry; refused".into(),
                        );
                    }
                    let hash = if error.is_none() {
                        match hash_project_mod_dir(&child, dir) {
                            Ok(hash) => Some(hash),
                            Err(e) => {
                                error = Some(e);
                                None
                            }
                        }
                    } else {
                        // Still hash a manifest-broken mod so
                        // --check can name its trust state;
                        // the open stays refused either way.
                        hash_project_mod_dir(&child, dir).ok()
                    };
                    let dir_key = dir.display().to_string();
                    let decided = trust
                        .iter()
                        .find(|e| e.dir == dir_key && e.name == name);
                    let (trust_state, changed) = match (decided, &hash) {
                        (Some(e), Some(hash)) if &e.hash == hash => (
                            if e.allowed {
                                ProjectTrust::Allowed
                            } else {
                                ProjectTrust::Denied
                            },
                            false,
                        ),
                        (Some(_), _) => (ProjectTrust::Untrusted, true),
                        (None, _) => (ProjectTrust::Untrusted, false),
                    };
                    out.mods.push(ProjectMod {
                        primary: info.primary,
                        collision: known_names
                            .iter()
                            .any(|known| mod_name_is(known, &name)),
                        icon: info.icon.clone(),
                        ascii: info.ascii.clone(),
                        label: info
                            .label
                            .clone()
                            .or_else(|| info.title.clone()),
                        name,
                        project_dir: dir.to_path_buf(),
                        dir: child,
                        entry,
                        trust: trust_state,
                        changed,
                        hash,
                        error,
                        info,
                    });
                }
                // Badge order (refs #582/#598): primaries
                // first, name order inside each group, so
                // mods[0] is the badge and the menu follows
                // the same order. No primary = first by
                // name, as before. Deterministic, never
                // reorders under the user.
                out.mods.sort_by(|a, b| {
                    b.primary.cmp(&a.primary).then(a.name.cmp(&b.name))
                });
                return out;
            }
            Err(_) => {
                if let Some(home) = &home {
                    if dir == home {
                        break;
                    }
                }
                ancestor = dir.parent();
            }
        }
    }
    out
}

/// Every mod the picker / `--list-mods` can offer (#175):
/// bundled mods from `<exe_dir>/mods/` then
/// `<exe_dir>/../mods/` (archive/npm/unkernel layout, first
/// root wins per name), then installed mods from the rtui
/// home. Dedupe by name: an installed mod shadows a bundled
/// one of the same name (the user's copy is the one they
/// edited; note `--mod <name>` resolution historically
/// prefers bundled — the picker list is explicit, so the
/// shadow is visible in the grouping). Never the cwd
/// (#120); the herdr-app home is import-only and never
/// listed as runnable (#132). Order: bundled group sorted
/// by name, then installed group sorted by name.
pub fn picker_mods(exe_dir: Option<&Path>, rtui_home: &Path) -> Vec<ModInfo> {
    let installed = discover_mods(rtui_home);
    let installed_names: std::collections::HashSet<&str> =
        installed.iter().map(|m| m.name.as_str()).collect();
    let mut bundled: Vec<ModInfo> = Vec::new();
    if let Some(dir) = exe_dir {
        let mut roots = vec![dir.to_path_buf()];
        if let Some(parent) = dir.parent() {
            if parent != dir {
                roots.push(parent.to_path_buf());
            }
        }
        for root in roots {
            for info in discover_mods_in(&root, ModSourceKind::Bundled) {
                if !installed_names.contains(info.name.as_str())
                    && !bundled.iter().any(|m: &ModInfo| m.name == info.name)
                {
                    bundled.push(info);
                }
            }
        }
    }
    bundled.sort_by(|a, b| a.name.cmp(&b.name));
    let mut installed = installed;
    installed.sort_by(|a, b| a.name.cmp(&b.name));
    bundled.extend(installed);
    bundled
}

/// One switchable layout (#194): a bundled preset or an
/// rtui-home `layouts/<name>.json`. Only the root look
/// (theme/colors) + first referenced mod are read, matching
/// startup layout handling; layout *structure* is not
/// applied (one sidebar + mod panel surface).
#[derive(Debug, Clone, Default)]
pub struct LayoutInfo {
    pub name: String,
    pub source: ModSourceKind,
    /// rtui-home file, None for a bundled preset.
    pub path: Option<PathBuf>,
    pub theme: Option<String>,
    pub colors: Map<String, Value>,
    /// First mod the layout references (`mods[0]`, else the
    /// first `{"type":"mod","mod":...}` in the root tree).
    pub mod_name: Option<String>,
    /// Parse failure: switching to it reports this and keeps
    /// the current layout/mod, never a blank pane.
    pub error: Option<String>,
}

/// Bundled layout presets (#194), embedded from the repo
/// `layouts/` files so `prefix+L` works out of the box in
/// every install shape (archive/npm ship `mods/` beside the
/// binary but not `layouts/`; a single binary has neither).
/// The six layout presets only: `report-issue` is a form,
/// not a layout to cycle into — copy it into the rtui home
/// to cycle to it deliberately. An rtui-home layout of the
/// same name shadows the preset.
const BUNDLED_LAYOUTS: &[(&str, &str)] = &[
    ("1998", include_str!("../../../layouts/1998.json")),
    ("board", include_str!("../../../layouts/board.json")),
    ("code", include_str!("../../../layouts/code.json")),
    ("herdr", include_str!("../../../layouts/herdr.json")),
    ("pasture", include_str!("../../../layouts/pasture.json")),
    ("terminals", include_str!("../../../layouts/terminals.json")),
];

fn layout_mod_ref(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            if map.get("type").and_then(|v| v.as_str()) == Some("mod") {
                if let Some(m) = map.get("mod").and_then(|v| v.as_str()) {
                    return Some(m.to_string());
                }
            }
            map.values().find_map(layout_mod_ref)
        }
        Value::Array(items) => items.iter().find_map(layout_mod_ref),
        _ => None,
    }
}

fn parse_layout(
    name: &str,
    source: ModSourceKind,
    path: Option<PathBuf>,
    text: &str,
) -> LayoutInfo {
    let mut info = LayoutInfo {
        name: name.to_string(),
        source,
        path,
        ..Default::default()
    };
    let map = match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => map,
        Ok(_) => {
            info.error = Some(format!("layout {name}: expected a JSON object"));
            return info;
        }
        Err(e) => {
            info.error = Some(format!("layout {name}: {e}"));
            return info;
        }
    };
    info.theme = map.get("theme").and_then(|v| v.as_str()).map(str::to_string);
    if let Some(Value::Object(colors)) = map.get("colors") {
        info.colors = colors.clone();
    }
    let raw_mod = map
        .get("mods")
        .and_then(|v| v.as_array())
        .and_then(|a| a.iter().find_map(|v| v.as_str()))
        .map(str::to_string)
        .or_else(|| map.get("root").and_then(layout_mod_ref));
    match raw_mod {
        Some(m) if valid_mod_name(&m) => info.mod_name = Some(m),
        // A referenced mod we refuse to resolve is an error,
        // not a silent look-only switch.
        Some(m) => {
            info.error =
                Some(format!("layout {name}: invalid mod name {m:?}"));
        }
        None => {}
    }
    info
}

/// Every layout `prefix+L` / `layout.switch` can cycle to
/// (#194): bundled presets plus rtui-home `layouts/*.json`
/// (installed shadows bundled by name, like picker mods).
/// Never the cwd (#120), never the herdr-app home (#132
/// import-only). Order is upstream `layout_names()`:
/// `main` first, then alphabetical. An empty rtui home
/// still yields the bundled presets.
pub fn layouts(rtui_home: &Path) -> Vec<LayoutInfo> {
    let mut by_name: BTreeMap<String, LayoutInfo> = BTreeMap::new();
    for (name, text) in BUNDLED_LAYOUTS {
        by_name.insert(
            name.to_string(),
            parse_layout(name, ModSourceKind::Bundled, None, text),
        );
    }
    if !rtui_home.as_os_str().is_empty() {
        if let Ok(entries) = std::fs::read_dir(rtui_home.join("layouts")) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().and_then(|e| e.to_str()) == Some("json")
                })
                .collect();
            paths.sort();
            for path in paths {
                let Some(name) = path
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .filter(|n| valid_mod_name(n))
                    .map(str::to_string)
                else {
                    continue;
                };
                let info = match std::fs::read_to_string(&path) {
                    Ok(text) => parse_layout(
                        &name,
                        ModSourceKind::Installed,
                        Some(path),
                        &text,
                    ),
                    Err(e) => LayoutInfo {
                        name: name.clone(),
                        source: ModSourceKind::Installed,
                        path: Some(path.clone()),
                        error: Some(format!("layout {name}: {e}")),
                        ..Default::default()
                    },
                };
                by_name.insert(name, info);
            }
        }
    }
    let mut out: Vec<LayoutInfo> = by_name.into_values().collect();
    out.sort_by(|a, b| (a.name != "main", &a.name).cmp(&(b.name != "main", &b.name)));
    out
}

/// The layout a switch lands on (#194): `named` switches to
/// that layout (upstream `layout.switch {name}`); otherwise
/// the next after `current`, wrapping, with an unknown or
/// unset current landing on the first (upstream
/// `switch_layout`). Err is an honest status message:
/// no layouts, unknown name, or already on the only layout.
pub fn next_layout<'a>(
    layouts: &'a [LayoutInfo],
    current: Option<&str>,
    named: Option<&str>,
) -> Result<&'a LayoutInfo, String> {
    if layouts.is_empty() {
        return Err(
            "no layouts found (bundled presets + rtui-home layouts/*.json)"
                .into(),
        );
    }
    if let Some(name) = named {
        return layouts
            .iter()
            .find(|l| l.name == name)
            .ok_or_else(|| {
                format!(
                    "no layout {name:?} (have: {})",
                    layouts
                        .iter()
                        .map(|l| l.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            });
    }
    match current.and_then(|c| layouts.iter().position(|l| l.name == c)) {
        Some(i) if layouts.len() == 1 => Err(format!(
            "only one layout ({}) — nothing to switch to",
            layouts[i].name
        )),
        Some(i) => Ok(&layouts[(i + 1) % layouts.len()]),
        None => Ok(&layouts[0]),
    }
}

/// A mod installed by `--install-mod` (#75).
#[derive(Debug, Clone)]
pub struct InstalledMod {
    pub name: String,
    pub entry: PathBuf,
}

/// Mod names become a directory under `<rtui_home>/mods/`, so
/// they must be one safe path component.
fn valid_mod_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Copy a mod directory tree (regular files/dirs only; hidden
/// entries skipped, symlinks refused so an install cannot
/// pull files from outside the source tree).
fn copy_mod_tree(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        let meta = std::fs::symlink_metadata(&from)
            .map_err(|e| format!("{}: {e}", from.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "{}: symlinks are not installed; copy the real file into the mod directory",
                from.display()
            ));
        }
        if meta.is_dir() {
            copy_mod_tree(&from, &to)?;
        } else if meta.is_file() {
            std::fs::copy(&from, &to)
                .map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))?;
        }
    }
    Ok(())
}

/// Static pre-install review of a candidate mod (#122).
///
/// Validation loads (executes) the entry, so the review runs
/// first and never executes candidate code: it walks the tree
/// that would be copied (hidden entries skipped, symlinks
/// refused, bounded to 512 files / 16 MiB) and scans file
/// text for known API tokens. The token scan is a heuristic
/// for a human reviewer, not a sandbox or a capability proof:
/// tokens can be built dynamically and innocuous text can
/// mention them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModReview {
    pub files: Vec<(String, u64)>,
    pub total_bytes: u64,
    pub apis: Vec<&'static str>,
}

impl ModReview {
    /// Human-readable report handed to the install callback
    /// before any validation executes candidate code.
    pub fn report(&self, name: &str, entry_name: &str) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(out, "install review: {name} (entry {entry_name})");
        let _ = writeln!(
            out,
            "  files: {} ({} bytes total)",
            self.files.len(),
            self.total_bytes
        );
        for (path, bytes) in &self.files {
            let _ = writeln!(out, "    {path} ({bytes} bytes)");
        }
        if self.apis.is_empty() {
            let _ = writeln!(out, "  API tokens found: none");
        } else {
            let _ = writeln!(out, "  API tokens found: {}", self.apis.join(", "));
        }
        let _ = writeln!(
            out,
            "  token scan is a heuristic, not a sandbox; review the source before installing"
        );
        out.pop();
        out
    }
}

const REVIEW_MAX_FILES: usize = 512;
const REVIEW_MAX_BYTES: u64 = 16 * 1024 * 1024;
const REVIEW_API_TOKENS: &[&str] = &[
    "readFile", "files", "gitDiff", "openUrl", "copyText", "hotkey", "run", "exec", "hc",
    "notify", "terminal", "timers", "xWindowCapture",
];

/// Walk `root` (a mod directory, or a single entry file)
/// without executing anything in it. See [`ModReview`].
pub fn review_mod_tree(root: &Path) -> Result<ModReview, String> {
    let root_meta =
        std::fs::symlink_metadata(root).map_err(|e| format!("{}: {e}", root.display()))?;
    if root_meta.file_type().is_symlink() {
        return Err(format!(
            "{}: symlinks are not installed; copy the real file into the mod directory",
            root.display()
        ));
    }
    let root_is_file = root_meta.is_file();
    let mut files: Vec<(String, u64)> = Vec::new();
    let mut total_bytes: u64 = 0;
    let mut found: Vec<&'static str> = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "{}: symlinks are not installed; copy the real file into the mod directory",
                path.display()
            ));
        }
        if meta.is_dir() {
            let mut children: Vec<PathBuf> = Vec::new();
            for entry in
                std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?
            {
                let entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue; // hidden: not copied, not reviewed
                }
                children.push(entry.path());
            }
            children.sort();
            stack.extend(children.into_iter().rev());
            continue;
        }
        if !meta.is_file() {
            return Err(format!("{}: not a regular file", path.display()));
        }
        if files.len() >= REVIEW_MAX_FILES {
            return Err(format!(
                "{}: too many files to review (over {REVIEW_MAX_FILES}); refusing to install",
                root.display()
            ));
        }
        total_bytes = total_bytes.saturating_add(meta.len());
        if total_bytes > REVIEW_MAX_BYTES {
            return Err(format!(
                "{}: too large to review (over {REVIEW_MAX_BYTES} bytes); refusing to install",
                root.display()
            ));
        }
        let rel = if root_is_file {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            path.strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        };
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        for &token in REVIEW_API_TOKENS {
            if text.contains(token) && !found.contains(&token) {
                found.push(token);
            }
        }
        files.push((rel, meta.len()));
    }
    files.sort();
    let apis = REVIEW_API_TOKENS
        .iter()
        .copied()
        .filter(|token| found.contains(token))
        .collect();
    Ok(ModReview {
        files,
        total_bytes,
        apis,
    })
}

/// Install a mod into `<rtui_home>/mods/<name>/` (#75).
///
/// `src` is a mod directory (containing `mod.js` or
/// `main.js`, plus any helper files / `mod.json`), a single
/// `.js` file (installed as `mods/<stem>/mod.js`, or under
/// its parent directory's name for `mod.js`/`main.js`), or a
/// bare bundled/installed mod name resolved like `--mod`.
/// A static [`review_mod_tree`] report is handed to
/// `report` before `validate` loads (executes) the entry,
/// and `mod.json` must parse, before anything is copied.
/// With `dry_run`, install returns right after the report:
/// no validation, no copy. An existing install is refused
/// unless `force`.
pub fn install_mod(
    cfg: &Config,
    src: &Path,
    force: bool,
    dry_run: bool,
    report: &dyn Fn(&str),
    validate: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<InstalledMod, String> {
    // Resolve the source: existing path, else bare name.
    let resolved: PathBuf = if src.exists() {
        src.to_path_buf()
    } else if src.components().count() == 1 && src.extension().is_none() {
        resolve_named_mod(
            &src.to_string_lossy(),
            exe_dir().as_deref(),
            &cfg.rtui_home,
        )
        .ok_or_else(|| {
            format!(
                "mod {src:?} not found: no such path and no bundled/installed mod with that name"
            )
        })?
    } else {
        return Err(format!("{}: not found", src.display()));
    };

    // (name, source dir to copy or None for a single file,
    // entry file to validate, entry file name to install as)
    let (name, copy_dir, entry_src, entry_name): (
        String,
        Option<PathBuf>,
        PathBuf,
        String,
    ) = if resolved.is_dir() {
        let entry = mod_entry(&resolved).ok_or_else(|| {
            format!(
                "{}: no mod.js or main.js in this directory — not a mod",
                resolved.display()
            )
            })?;
            let name = resolved
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let entry_name = entry
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "mod.js".into());
            (name, Some(resolved.clone()), entry, entry_name)
        } else if resolved.is_file() && resolved.extension().is_some_and(|e| e == "js") {
            let stem = resolved
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if MOD_ENTRIES.contains(
                &resolved
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .as_ref(),
            ) {
                // .../<name>/mod.js: install the whole directory
                // (helpers + mod.json ride along).
                let dir = resolved
                    .parent()
                    .map(Path::to_path_buf)
                    .ok_or_else(|| format!("{}: no parent directory", resolved.display()))?;
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let entry_name = resolved
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "mod.js".into());            (name, Some(dir), resolved.clone(), entry_name)
            } else {
                (stem, None, resolved.clone(), "mod.js".into())
            }
        } else {

        return Err(format!(
            "{}: expected a mod directory or a .js file",
            resolved.display()
        ));
    };

    if !valid_mod_name(&name) {
        return Err(format!(
            "invalid mod name {name:?} (allowed: [A-Za-z0-9][A-Za-z0-9._-]*, max 64)"
        ));
    }
    // Static review first (#122): bounded, symlink-refusing,
    // and nothing in the candidate tree executes. The report
    // goes out before validation loads the entry below.
    let review = review_mod_tree(copy_dir.as_deref().unwrap_or(&entry_src))?;
    // Then the other static checks: entry non-empty, manifest parses.
    let entry_text = std::fs::read_to_string(&entry_src)
        .map_err(|e| format!("{}: {e}", entry_src.display()))?;
    if entry_text.trim().is_empty() {
        return Err(format!("{}: empty mod file", entry_src.display()));
    }
    if let Some(dir) = &copy_dir {
        let manifest = dir.join("mod.json");
        if manifest.is_file() {
            let text = std::fs::read_to_string(&manifest)
                .map_err(|e| format!("{}: {e}", manifest.display()))?;
            serde_json::from_str::<Value>(&text)
                .map_err(|e| format!("{}: invalid mod.json: {e}", manifest.display()))?;
        }
    }
    // Static universal verdict (refs #772) rides the
    // same pre-validation report: source scan only, no
    // candidate code has run yet at this point.
    let verdict = match &copy_dir {
        Some(dir) => crate::verdict::static_verdict_for_dir(dir),
        None => crate::verdict::static_verdict_for_entry(&entry_src),
    };
    let mut report_text = review.report(&name, &entry_name);
    for line in verdict.report_lines() {
        report_text.push('\n');
        report_text.push_str("  ");
        report_text.push_str(&line);
    }
    report(&report_text);
    if dry_run {
        // Reviewed only: no validation (which would execute
        // the entry) and nothing copied.
        return Ok(InstalledMod {
            name,
            entry: entry_src,
        });
    }
    validate(&entry_src)
        .map_err(|e| format!("{}: mod does not load: {e}", entry_src.display()))?;

    if cfg.rtui_home.as_os_str().is_empty() {
        return Err("no rtui home (set HOME or HERDR_RTUI_HOME)".into());
    }
    let dest = cfg.rtui_home.join("mods").join(&name);
    if let Some(dir) = &copy_dir {
        let same = std::fs::canonicalize(dir).ok()
            == std::fs::canonicalize(&dest).ok()
            && dest.exists();
        if same {
            return Err(format!(
                "mod {name:?} is already installed at {}",
                dest.display()
            ));
        }
    }
    if dest.exists() && !force {
        return Err(format!(
            "mod {name:?} already installed at {} — re-run with --force to replace it",
            dest.display()
        ));
    }
    if dest.exists() {
        std::fs::remove_dir_all(&dest)
            .map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    let install_result = (|| -> Result<(), String> {
        match &copy_dir {
            Some(dir) => copy_mod_tree(dir, &dest),
            None => {
                std::fs::create_dir_all(&dest)
                    .map_err(|e| format!("{}: {e}", dest.display()))?;
                std::fs::copy(&entry_src, dest.join(&entry_name)).map_err(|e| {
                    format!("{} -> {}: {e}", entry_src.display(), dest.display())
                })?;
                Ok(())
            }
        }
    })();
    if let Err(e) = install_result {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(e);
    }
    Ok(InstalledMod {
        entry: dest.join(&entry_name),
        name,
    })
}

impl Config {
    pub fn load(over: &Overrides) -> Config {
        let mut cfg = Config {
            app_home: app_home(over),
            rtui_home: rtui_home(over),
            ..Default::default()
        };
        if over.no_config {
            cfg.report.sources.push("(--no-config)".into());
            cfg.persist_path = None;
            cfg.apply_cli(over);
            return cfg;
        }
        // App-home settings/keys are importable only (#132): note
        // them in the report, never read/layer them automatically.
        if !cfg.app_home.as_os_str().is_empty() && cfg.app_home != cfg.rtui_home {
            for name in ["settings.json", "keys.json"] {
                let path = cfg.app_home.join(name);
                if path.is_file() {
                    cfg.report.sources.push(format!(
                        "importable (not read): {} — copy into {} to use",
                        path.display(),
                        cfg.rtui_home.join(name).display()
                    ));
                }
            }
        }
        // settings.json: rtui home only, then --config file above it.
        let mut settings = Map::new();
        let settings_map = if cfg.rtui_home.as_os_str().is_empty() {
            None
        } else {
            read_json_file(&cfg.rtui_home.join("settings.json"), &mut cfg.report)
        };
        if let Some(map) = settings_map {
            merge_into(&mut settings, map);
        }
        if let Some(path) = &over.config_file {
            match read_json_file(path, &mut cfg.report) {
                Some(map) => merge_into(&mut settings, map),
                None if !path.exists() => cfg
                    .report
                    .errors
                    .push(format!("{}: not found", path.display())),
                None => {}
            }
        }
        cfg.persist_path = over.config_file.clone().or_else(|| {
            // Empty rtui home and no --config: persist nowhere,
            // never cwd-relative (#120).
            (!cfg.rtui_home.as_os_str().is_empty())
                .then(|| cfg.rtui_home.join("settings.json"))
        });
        cfg.apply_settings(&settings);
        // Upstream `core` discovery key: if rtui settings did
        // not name a core, read ONLY that one key from the
        // herdr-app home settings.json (where herdr-app's
        // setup remembers the core it found/installed,
        // settings.rs remember_core). This is connection
        // info shared with the existing install, not config
        // layering: every other app-home key/mod stays
        // import-only (#132).
        if cfg.core.is_none()
            && !cfg.app_home.as_os_str().is_empty()
            && cfg.app_home != cfg.rtui_home
        {
            if let Some(core) =
                read_core_setting(&cfg.app_home.join("settings.json"))
            {
                cfg.report.applied.push(format!(
                    "core={core} (herdr-app home settings.json, core key only)"
                ));
                cfg.core = Some(core);
                cfg.core_source =
                    Some("herdr-app home settings.json (core key only)".into());
            }
        }
        // keys.json: rtui home only.
        let mut keys = Map::new();
        let keys_map = if cfg.rtui_home.as_os_str().is_empty() {
            None
        } else {
            read_json_file(&cfg.rtui_home.join("keys.json"), &mut cfg.report)
        };
        if let Some(map) = keys_map {
            for (section, bindings) in map {
                let entry = keys
                    .entry(section)
                    .or_insert_with(|| Value::Object(Map::new()));
                if let (Value::Object(dst), Value::Object(src)) = (entry, bindings) {
                    for (chord, action) in src {
                        dst.insert(chord, action);
                    }
                }
            }
        }
        cfg.apply_keys(&keys);
        // Mod discovery: rtui home only (#132). Mods in the
        // herdr-app home are importable, never auto-run.
        let mut mods = discover_mods(&cfg.rtui_home);
        mods.sort_by(|a, b| a.name.cmp(&b.name));
        cfg.mods = mods;
        if cfg.default_mod.is_none() {
            // A mod the layout/settings names, else first docked
            // (place != none) mod with a view.
            cfg.default_mod = cfg
                .mods
                .iter()
                .find(|m| m.main.is_some() && m.place.as_deref() != Some("none"))
                .and_then(|m| m.main.clone());
        }
        cfg.apply_cli(over);
        cfg
    }

    fn apply_cli(&mut self, over: &Overrides) {
        if let Some(theme) = &over.theme {
            self.set_theme(theme, None);
            self.base_theme = Some(theme.clone());
            self.base_colors = Map::new();
            self.report.applied.push(format!("theme={theme} (cli)"));
        }
        if let Some(b) = &over.border_style {
            self.set_border_style(b, "cli");
        }
        if let Some(p) = &over.padding {
            self.set_padding(p, "cli");
        }
        if let Some(b) = over.show_tab_bar {
            self.set_show_bar("show_tab_bar", b, "cli");
        }
        if let Some(b) = over.show_status_bar {
            self.set_show_bar("show_status_bar", b, "cli");
        }
        if let Some(b) = over.show_sidebar {
            self.set_show_bar("show_sidebar", b, "cli");
        }
        if let Some(i) = &over.icons {
            self.set_icons(i, "cli");
        }
        if let Some(c) = &over.click_bar {
            self.set_click_bar(c, "cli");
        }
        if let Some(v) = &over.space_color {
            self.set_space_color(v, "cli");
        }
        if let Some(b) = over.auto_launch_hc {
            self.auto_launch_hc = b;
            self.report.applied.push(format!("auto_launch_hc={b} (cli)"));
        }
        if let Some(p) = &over.hc_path {
            self.hc_path = Some(p.clone());
            self.report
                .applied
                .push(format!("hc_path={} (cli)", p.display()));
        }
        if let Some(s) = &over.session {
            self.session = Some(s.clone());
        }
        if let Some(s) = &over.socket {
            self.socket = Some(s.clone());
        }
    }

    /// Invalid values are reported and fall back to rounded,
    /// never fatal (same policy as malformed config layers).
    fn set_border_style(&mut self, value: &str, source: &str) {
        match BorderStyle::parse(value) {
            Ok(b) => {
                self.border_style = b;
                self.report
                    .applied
                    .push(format!("border_style={} ({source})", b.name()));
            }
            Err(e) => {
                self.border_style = BorderStyle::Rounded;
                self.report
                    .errors
                    .push(format!("{e}; falling back to rounded"));
            }
        }
    }

    /// `padding`: 0|1|2 horizontal cells inside pane borders
    /// (0 vertical, 0 outer margin). Invalid values are
    /// reported and fall back to 0, never fatal.
    fn set_padding(&mut self, value: &str, source: &str) {
        match value.trim().parse::<u16>() {
            Ok(p) if p <= 2 => {
                self.padding = p;
                self.report
                    .applied
                    .push(format!("padding={p} ({source})"));
            }
            _ => {
                self.padding = 0;
                self.report.errors.push(format!(
                    "invalid padding {value:?} (0|1|2); falling back to 0"
                ));
            }
        }
    }

    /// `show_tab_bar` / `show_status_bar` / `show_sidebar`:
    /// Zellij-style chrome toggles, default true. Non-boolean
    /// values are reported in apply_settings and fall back to
    /// true, never fatal.
    fn set_show_bar(&mut self, key: &str, value: bool, source: &str) {
        match key {
            "show_tab_bar" => self.show_tab_bar = value,
            "show_sidebar" => self.sidebar_visible = value,
            _ => self.show_status_bar = value,
        }
        self.report.applied.push(format!("{key}={value} ({source})"));
    }

    /// `icons`: unicode|ascii status symbols. Invalid values
    /// are reported and fall back to unicode, never fatal.
    fn set_icons(&mut self, value: &str, source: &str) {
        match IconSet::parse(value) {
            Some(i) => {
                self.icons = i;
                self.report
                    .applied
                    .push(format!("icons={} ({source})", i.name()));
            }
            None => {
                self.icons = IconSet::Unicode;
                self.report.errors.push(format!(
                    "invalid icons {value:?} (unicode|ascii); falling back to unicode"
                ));
            }
        }
    }

    /// `space_fold`: manual|accordion sidebar space
    /// folding. Invalid values are reported and fall back
    /// to manual, never fatal.
    fn set_space_fold(&mut self, value: &str, source: &str) {
        match SpaceFold::parse(value) {
            Some(m) => {
                self.space_fold = m;
                self.report
                    .applied
                    .push(format!("space_fold={} ({source})", m.name()));
            }
            None => {
                self.space_fold = SpaceFold::Manual;
                self.report.errors.push(format!(
                    "invalid space_fold {value:?} (manual|accordion); falling back to manual"
                ));
            }
        }
    }

    /// `sidebar_idle_panes`: collapse|show plain sidebar
    /// pane rows (refs #768). Invalid values are
    /// reported and fall back to collapse, never fatal.
    fn set_sidebar_idle_panes(&mut self, value: &str, source: &str) {
        match SidebarIdlePanes::parse(value) {
            Some(m) => {
                self.sidebar_idle_panes = m;
                self.report.applied.push(format!(
                    "sidebar_idle_panes={} ({source})",
                    m.name()
                ));
            }
            None => {
                self.sidebar_idle_panes = SidebarIdlePanes::Collapse;
                self.report.errors.push(format!(
                    "invalid sidebar_idle_panes {value:?} (collapse|show); falling back to collapse"
                ));
            }
        }
    }

    /// `click_bar`: full|compact|off clickable chrome bar
    /// (#301). Invalid values are reported and fall back
    /// to full, never fatal.
    fn set_click_bar(&mut self, value: &str, source: &str) {
        match ClickBar::parse(value) {
            Some(c) => {
                self.click_bar = c;
                self.report
                    .applied
                    .push(format!("click_bar={} ({source})", c.name()));
            }
            None => {
                self.click_bar = ClickBar::Full;
                self.report.errors.push(format!(
                    "invalid click_bar {value:?} (full|compact|off); falling back to full"
                ));
            }
        }
    }

    /// `paint_graphics`: auto|kitty|braille canvas backend
    /// (#513). Invalid values are reported and fall back
    /// to auto, never fatal.
    fn set_paint_graphics(&mut self, value: &str, source: &str) {
        match PaintGraphics::parse(value) {
            Some(c) => {
                self.paint_graphics = c;
                self.report
                    .applied
                    .push(format!("paint_graphics={} ({source})", c.name()));
            }
            None => {
                self.paint_graphics = PaintGraphics::Auto;
                self.report.errors.push(format!(
                    "invalid paint_graphics {value:?} (auto|kitty|braille); falling back to auto"
                ));
            }
        }
    }

    /// `space_color`: auto|off identity hue per space.
    fn set_space_color(&mut self, value: &str, source: &str) {
        match value.trim() {
            "auto" => {
                self.space_color = true;
                self.report.applied.push(format!("space_color=auto ({source})"));
            }
            "off" => {
                self.space_color = false;
                self.report.applied.push(format!("space_color=off ({source})"));
            }
            _ => {
                self.space_color = true;
                self.report.errors.push(format!(
                    "invalid space_color {value:?} (auto|off); falling back to auto"
                ));
            }
        }
    }

    /// `app.theme {name}` (refs #424): preset or
    /// themes/`<name>`.json; Err when neither exists.
    pub fn apply_theme(&mut self, name: &str) -> Result<(), String> {
        if !valid_mod_name(name) {
            return Err(format!("theme name {name:?} rejected"));
        }
        let before = self.palette.name.clone();
        let errs = self.report.errors.len();
        self.set_theme(name, None);
        if self.palette.name == name {
            Ok(())
        } else {
            let _ = before;
            Err(self.report.errors[errs..].join("; "))
        }
    }

    fn set_theme(&mut self, name: &str, appearance: Option<&str>) {
        if let Some(p) = preset_palette(name) {
            self.palette = p;
            return;
        }
        // themes/`<name>`.json in rtui home only (#132).
        let path = self.rtui_home.join("themes").join(format!("{name}.json"));
        let mut report = Report::default();
        let theme_map = if self.rtui_home.as_os_str().is_empty() {
                None
            } else {
                read_json_file(&path, &mut report)
            };
            if let Some(map) = theme_map {
            let get = |k: &str| map.get(k).and_then(|v| v.as_str()).map(str::to_string);
            if let (Some(bg), Some(fg)) = (get("background"), get("foreground")) {
                // Invalid theme colors (#84): report and
                // keep the current palette, never panic
                // or silently substitute black/white.
                let (Some(bgv), Some(fgv)) = (parse_hex(&bg), parse_hex(&fg)) else {
                    self.report.errors.push(format!(
                        "{}: theme background/foreground must be #rrggbb (got {bg:?}/{fg:?}); keeping {}",
                        path.display(),
                        self.palette.name
                    ));
                    return;
                };
                let ansi4 = map
                    .get("ansi")
                    .and_then(|a| a.get(4))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .filter(|v| {
                        let ok = valid_hex_color(v);
                        if !ok {
                            self.report.errors.push(format!(
                                "{}: theme ansi[4] {v:?} is not a #rrggbb color; ignoring",
                                path.display()
                            ));
                        }
                        ok
                    });
                let selection = get("selection").filter(|v| {
                    let ok = valid_hex_color(v);
                    if !ok {
                        self.report.errors.push(format!(
                            "{}: theme selection {v:?} is not a #rrggbb color; ignoring",
                            path.display()
                        ));
                    }
                    ok
                });
                self.palette = Palette {
                    name: name.into(),
                    chrome: hex(mix(bgv, 0, 0.32)),
                    accent: ansi4.clone().unwrap_or_else(|| fg.clone()),
                    selection: selection.unwrap_or_else(|| hex(mix(bgv, fgv, 0.3))),
                    border: hex(mix(bgv, fgv, 0.25)),
                    focus: ansi4.clone().unwrap_or_else(|| fg.clone()),
                    dim: hex(mix(bgv, fgv, 0.45)),
                    background: bg,
                    foreground: fg,
                };
                if let Some(Value::Object(colors)) = map.get("colors") {
                    self.apply_colors(colors);
                }
                return;
            }
            self.report
                .errors
                .push(format!("{}: theme needs background+foreground", path.display()));
            return;
        }
        let _ = appearance;
        self.report
            .errors
            .push(format!("theme {name:?} not found (preset or themes/{name}.json); keeping {}", self.palette.name));
    }

    fn apply_colors(&mut self, colors: &Map<String, Value>) {
        // Focus border follows accent unless set explicitly
        // (and validly — an invalid border_focus must not
        // block the accent cascade, issue #84).
        let explicit_focus = ["border_focus", "border_focused", "focus"]
            .iter()
            .any(|k| {
                colors
                    .get(*k)
                    .and_then(|v| v.as_str())
                    .is_some_and(valid_hex_color)
            });
        for (token, value) in colors {
            let known = matches!(
                token.as_str(),
                "background" | "canvas" | "surface" | "foreground"
                    | "terminal_foreground" | "text" | "chrome" | "accent"
                    | "border_focus" | "border_focused" | "focus"
                    | "selection" | "selected" | "border" | "dim" | "muted"
            );
            if !known {
                continue;
            }
            // Invalid colors are reported and ignored, keeping
            // the previous palette value (#84): config problems
            // never crash the TUI, and --check fails on them.
            let Some(v) = value.as_str().filter(|v| valid_hex_color(v)) else {
                self.report.errors.push(format!(
                    "colors.{token} {value} is not a #rrggbb color; ignoring"
                ));
                continue;
            };
            match token.as_str() {
                "background" | "canvas" | "surface" => self.palette.background = v.into(),
                "foreground" | "terminal_foreground" | "text" => self.palette.foreground = v.into(),
                "chrome" => self.palette.chrome = v.into(),
                "accent" => {
                    self.palette.accent = v.into();
                    if !explicit_focus {
                        self.palette.focus = v.into();
                    }
                }
                "border_focus" | "border_focused" | "focus" => self.palette.focus = v.into(),
                "selection" | "selected" => self.palette.selection = v.into(),
                "border" => self.palette.border = v.into(),
                "dim" | "muted" => self.palette.dim = v.into(),
                _ => {}
            }
        }
    }

    /// Recompute the palette for a layout root look over
    /// the settings base (#194): layout theme (else base
    /// theme), then settings colors, then layout colors —
    /// the startup cascade, replayable on every switch so
    /// no previous-layout color survives. Returns new
    /// report errors (invalid theme/colors) for the status
    /// line; the switch itself still proceeds.
    fn apply_look(
        &mut self,
        layout_theme: Option<&str>,
        layout_colors: &Map<String, Value>,
    ) -> Vec<String> {
        let before = self.report.errors.len();
        self.palette = Palette::default();
        let theme = layout_theme
            .map(str::to_string)
            .or_else(|| self.base_theme.clone());
        if let Some(name) = theme {
            let appearance = self.base_appearance.clone();
            self.set_theme(&name, appearance.as_deref());
        }
        let base_colors = self.base_colors.clone();
        self.apply_colors(&base_colors);
        self.apply_colors(layout_colors);
        self.report.errors[before..].to_vec()
    }

    /// Apply a switched-to layout's root look and make it
    /// the active layout (#194). Session only: settings.json
    /// is never rewritten by a switch.
    pub fn apply_layout_look(&mut self, info: &LayoutInfo) -> Vec<String> {
        let errors = self.apply_look(info.theme.as_deref(), &info.colors);
        self.layout_name = Some(info.name.clone());
        errors
    }

    fn apply_settings(&mut self, settings: &Map<String, Value>) {
        for key in settings.keys() {
            if APPLIED_KEYS.contains(&key.as_str()) {
                self.report.applied.push(key.clone());
            } else if RECOGNIZED_KEYS.contains(&key.as_str()) {
                self.report.recognized.push(key.clone());
            } else {
                self.report.unknown.push(key.clone());
            }
        }
        let appearance = settings.get("appearance").and_then(|v| v.as_str());
        // Layout root look cascades over settings (theme/colors).
        // Capture the settings base first (#194) so a runtime
        // layout switch can replay the same cascade.
        self.base_theme = match settings.get("theme") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(pair)) => {
                let half = if appearance == Some("light") { "light" } else { "dark" };
                pair.get(half).and_then(|v| v.as_str()).map(str::to_string)
            }
            _ => None,
        };
        self.base_appearance = appearance.map(str::to_string);
        if let Some(Value::Object(colors)) = settings.get("colors") {
            self.base_colors = colors.clone();
        }
        let startup_layout = settings
            .get("layout")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        match startup_layout {
            Some(layout) => {
                self.layout_name = Some(layout.clone());
                // rtui-home layouts/<name>.json shadows the
                // bundled preset of the same name (#194);
                // herdr-app home is import-only (#132).
                let info = layouts(&self.rtui_home)
                    .into_iter()
                    .find(|l| l.name == layout);
                match info {
                    Some(info) => {
                        self.report.sources.push(match &info.path {
                            Some(path) => format!("layout {}", path.display()),
                            None => format!("layout {} (bundled preset)", info.name),
                        });
                        if let Some(e) = &info.error {
                            self.report.errors.push(e.clone());
                        }
                        self.apply_layout_look(&info);
                    }
                    None => {
                        self.apply_look(None, &Map::new());
                    }
                }
            }
            None => {
                self.apply_look(None, &Map::new());
            }
        }
        if let Some(m) = settings.get("mod").and_then(|v| v.as_str()) {
            self.default_mod_explicit = true;
            // Name (mods/<name>/mod.js or main.js) or path.
            let as_path = PathBuf::from(m);
            self.default_mod = Some(if as_path.extension().is_some() {
                as_path
            } else {
                // Named mod: never cwd (#120); mods/ next to the
                // binary (npm/archive layout, issue #62), one
                // level up, then the rtui home only (#132). If
                // none exists, keep the rtui-home path as the label; the
                // host falls back to the embedded example mod
                // instead of crashing on a missing file.
                resolve_named_mod(
                    m,
                    exe_dir().as_deref(),
                    &self.rtui_home,
                )
                .unwrap_or_else(|| {
                    self.rtui_home.join("mods").join(m).join("mod.js")
                })
            });
        }
        // Kept overlay windows (#192): [{mod,key,x,y}]; bad
        // entries are reported and skipped, never fatal.
        if let Some(v) = settings.get("overlay_windows") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let kept = (|| {
                            Some(KeptWindow {
                                // Rename alias (#213): kept
                                // windows saved under the old
                                // mod name/key reopen the
                                // renamed mod in place.
                                mod_name: canonical_mod_name(
                                    row.get("mod")?.as_str()?,
                                )
                                .to_string(),
                                key: canonical_mod_name(
                                    row.get("key")?.as_str()?,
                                )
                                .to_string(),
                                x: u16::try_from(row.get("x")?.as_u64()?).ok()?,
                                y: u16::try_from(row.get("y")?.as_u64()?).ok()?,
                            })
                        })();
                        match kept {
                            Some(k) => self.overlay_windows.push(k),
                            None => self.report.errors.push(
                                "overlay_windows entry must be {mod,key,x,y}; skipped"
                                    .into(),
                            ),
                        }
                    }
                }
                None => self
                    .report
                    .errors
                    .push("overlay_windows must be an array; ignored".into()),
            }
        }
        // Floatable pane rect (refs #667): {x,y,w,h}
        // offsets from the output area; a bad shape is
        // reported and ignored, never fatal.
        if let Some(v) = settings.get("float_pane_rect") {
            let rect = (|| {
                Some((
                    u16::try_from(v.get("x")?.as_u64()?).ok()?,
                    u16::try_from(v.get("y")?.as_u64()?).ok()?,
                    u16::try_from(v.get("w")?.as_u64()?).ok()?,
                    u16::try_from(v.get("h")?.as_u64()?).ok()?,
                ))
            })();
            match rect {
                Some(r) if r.2 >= 10 && r.3 >= 4 => {
                    self.float_pane_rect = Some(r)
                }
                _ => self.report.errors.push(
                    "float_pane_rect must be {x,y,w>=10,h>=4}; ignored"
                        .into(),
                ),
            }
        }
        // Pinned tabs (slice 2): [{machine,space,
        // address,name}]; address+name required, machine
        // defaults local, space defaults main. Bad entries
        // reported + skipped, never fatal, never dropped
        // silently at runtime (unavailable pins stay).
        if let Some(v) = settings.get("pinned_tabs") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let pin = (|| {
                            Some(PinnedTab {
                                machine: row.get("machine").and_then(|x| x.as_str()).filter(|x| !x.trim().is_empty()).unwrap_or("local").to_string(),
                                space: row.get("space").and_then(|x| x.as_str()).filter(|x| !x.trim().is_empty()).unwrap_or("main").to_string(),
                                address: row.get("address")?.as_str().filter(|x| !x.trim().is_empty())?.to_string(),
                                name: row.get("name")?.as_str().filter(|x| !x.trim().is_empty())?.to_string(),
                            })
                        })();
                        match pin {
                            Some(k) => self.pinned_tabs.push(k),
                            None => self.report.errors.push(
                                "pinned_tabs entry must be {machine,space,address,name}; skipped".into(),
                            ),
                        }
                    }
                }
                None => self.report.errors.push("pinned_tabs must be an array; ignored".into()),
            }
        }

        // Pinned mods (refs #557): ["name-or-path", {mod,
        // icon, ascii, label, show}]. Bad entries reported
        // + skipped; duplicates skipped by name; past the
        // cap the names land in pinned_overflow (named in
        // the report + menu), never silently dropped.
        if let Some(v) = settings.get("pinned_mods") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let parsed = match row {
                            Value::String(m) if !m.trim().is_empty() => {
                                Some((m.clone(), None, None, None, true))
                            }
                            Value::Object(o) => o
                                .get("mod")
                                .and_then(|x| x.as_str())
                                .filter(|m| !m.trim().is_empty())
                                .map(|m| {
                                    (
                                        m.to_string(),
                                        clean_pinned_text(
                                            o.get("icon").and_then(|x| x.as_str()),
                                            4,
                                        ),
                                        clean_pinned_text(
                                            o.get("ascii").and_then(|x| x.as_str()),
                                            8,
                                        ),
                                        clean_pinned_text(
                                            o.get("label").and_then(|x| x.as_str()),
                                            32,
                                        ),
                                        o.get("show").and_then(|x| x.as_bool()).unwrap_or(true),
                                    )
                                }),
                            _ => None,
                        };
                        match parsed {
                            Some((m, icon, ascii, label, show)) => {
                                self.add_pinned_mod(&m, icon, ascii, label, show);
                            }
                            None => self.report.errors.push(
                                "pinned_mods entry must be a mod name/path string or {mod,icon,ascii,label,show}; skipped"
                                    .into(),
                            ),
                        }
                    }
                }
                None => self.report.errors.push("pinned_mods must be an array; ignored".into()),
            }
        }
        // Remembered pinned state (refs #557):
        // {active: name|null, visible: bool}. A bad shape is
        // reported and treated as first run, never fatal.
        if let Some(v) = settings.get("pinned_mod_state") {
            let state = (|| {
                let o = v.as_object()?;
                let active = match o.get("active") {
                    Some(Value::Null) | None => None,
                    Some(Value::String(name)) if !name.trim().is_empty() => {
                        Some(canonical_mod_name(name.trim()).to_string())
                    }
                    Some(_) => return None,
                };
                let visible = o.get("visible").and_then(|x| x.as_bool()).unwrap_or(true);
                Some(PinnedModState { active, visible })
            })();
            match state {
                Some(st) => self.pinned_state = Some(st),
                None => self
                    .report
                    .errors
                    .push("pinned_mod_state must be {active,visible}; treated as first run".into()),
            }
        }
        // Dir mods (refs #576): [{dir, mod}]. Bad entries
        // reported + skipped; a relative dir is refused
        // (never cwd identity, #120); a missing mod still
        // gets its badge with a warning, like pinned.
        if let Some(v) = settings.get("dir_mods") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let parsed = (|| {
                            let dir = row.get("dir")?.as_str()
                                .filter(|d| !d.trim().is_empty())?;
                            let mod_ref = row.get("mod")?.as_str()
                                .filter(|m| !m.trim().is_empty())?;
                            Some((dir.trim().to_string(), mod_ref.trim().to_string()))
                        })();
                        match parsed {
                            Some((dir, mod_ref)) => {
                                self.add_dir_mod(&dir, &mod_ref);
                            }
                            None => self.report.errors.push(
                                "dir_mods entry must be {dir,mod}; skipped".into(),
                            ),
                        }
                    }
                }
                None => self.report.errors.push("dir_mods must be an array; ignored".into()),
            }
        }
        // Project mods (refs #582): boolean opt-out only;
        // anything else is reported, discovery stays on
        // (badge-only + trust prompt is the safe default).
        if let Some(v) = settings.get("project_mods") {
            match v.as_bool() {
                Some(on) => self.project_mods = on,
                None => self.report.errors.push(
                    "project_mods must be a boolean; ignored".into(),
                ),
            }
        }
        // Internal web dashboard (refs #782): `false`
        // opts out, `true`/absent is the default, an object
        // overrides port/static_dir. Invalid shapes are
        // reported and the safe default (on, 47890) stays —
        // never a silent LAN/public bind: there is no host
        // key at all in v1.
        if let Some(v) = settings.get("web") {
            match v {
                Value::Bool(on) => self.web.enabled = *on,
                Value::Object(map) => {
                    if let Some(enabled) = map.get("enabled") {
                        match enabled.as_bool() {
                            Some(on) => self.web.enabled = on,
                            None => self.report.errors.push(
                                "web.enabled must be a boolean; ignored".into(),
                            ),
                        }
                    }
                    if let Some(port) = map.get("port") {
                        match port.as_u64().filter(|p| (1..=65535).contains(p)) {
                            Some(p) => self.web.port = p as u16,
                            None => self.report.errors.push(
                                "web.port must be 1-65535; keeping 47890".into(),
                            ),
                        }
                    }
                    if let Some(dir) = map.get("static_dir") {
                        match dir.as_str().filter(|s| !s.trim().is_empty()) {
                            Some(dir) => {
                                self.web.static_dir =
                                    expand_worktrees_dir(dir, &self.rtui_home);
                                if self.web.static_dir.is_none() {
                                    self.report.errors.push(
                                        "web.static_dir could not be resolved; ignored"
                                            .into(),
                                    );
                                }
                            }
                            None => self.report.errors.push(
                                "web.static_dir must be a non-empty string; ignored"
                                    .into(),
                            ),
                        }
                    }
                    if let Some(tailnet) = map.get("tailnet") {
                        match tailnet.as_object() {
                            Some(tmap) => {
                                let bind = tmap.get("bind")
                                    .and_then(Value::as_str)
                                    .map(str::trim).unwrap_or("");
                                let allow: Vec<String> = tmap.get("allow")
                                    .and_then(Value::as_array)
                                    .map(|rows| rows.iter()
                                        .filter_map(Value::as_str)
                                        .map(|v| v.trim().to_string())
                                        .filter(|v| !v.is_empty() && v.len() <= 128)
                                        .collect())
                                    .unwrap_or_default();
                                if !is_tailnet_ipv4(bind) {
                                    self.report.errors.push(
                                        "web.tailnet.bind must be a Tailscale 100.64.0.0/10 address; tailnet face off".into());
                                } else if allow.is_empty() || allow.len() > 16 {
                                    self.report.errors.push(
                                        "web.tailnet.allow must list 1-16 WhoIs login/node names; tailnet face off".into());
                                } else {
                                    self.web.tailnet = Some(TailnetSettings {
                                        bind: bind.to_string(), allow });
                                }
                                for key in tmap.keys() {
                                    if !matches!(key.as_str(), "bind" | "allow") {
                                        self.report.errors.push(format!(
                                            "web.tailnet.{key} unknown; ignored (known: bind, allow)"));
                                    }
                                }
                            }
                            None => self.report.errors.push(
                                "web.tailnet must be {bind, allow}; tailnet face off".into()),
                        }
                    }
                    for key in map.keys() {
                        if !matches!(key.as_str(), "enabled" | "port" | "static_dir" | "tailnet") {
                            self.report.errors.push(format!(
                                "web.{key} unknown; ignored (known: enabled, port, static_dir, tailnet)"
                            ));
                        }
                    }
                }
                _ => self.report.errors.push(
                    "web must be a boolean or {port, static_dir, tailnet}; ignored".into(),
                ),
            }
            self.report.applied.push(format!(
                "web={} port={} (settings)",
                if self.web.enabled { "on" } else { "off" },
                self.web.port
            ));
        }
        // Persisted tabs/layouts (refs #497 slice 3).
        // A present-but-invalid pin rejects the whole row
        // (refs #645): an empty-address pin must never
        // silently become an ordinary tab. `stack` absent
        // stays None (legacy row, takes stack_default on
        // restore); a non-boolean stack/active is reported
        // and treated as absent/false.
        if let Some(v) = settings.get("layout_tabs") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let mut bad_bool = false;
                        let tab = (|| {
                            let name = row.get("name")?.as_str()
                                .filter(|x| !x.trim().is_empty())?.to_string();
                            let pin = match row.get("pin") {
                                None | Some(Value::Null) => None,
                                Some(p) => Some(PinnedTab {
                                    machine: p.get("machine").and_then(|x| x.as_str()).filter(|x| !x.trim().is_empty()).unwrap_or("local").to_string(),
                                    space: p.get("space").and_then(|x| x.as_str()).filter(|x| !x.trim().is_empty()).unwrap_or("main").to_string(),
                                    address: p.get("address")?.as_str().filter(|x| !x.trim().is_empty())?.to_string(),
                                    name: p.get("name").and_then(|x| x.as_str()).filter(|x| !x.trim().is_empty()).unwrap_or(&name).to_string(),
                                }),
                            };
                            let mut bool_field = |key: &str| -> Option<bool> {
                                match row.get(key) {
                                    None | Some(Value::Null) => None,
                                    Some(v) => match v.as_bool() {
                                        Some(b) => Some(b),
                                        None => { bad_bool = true; None }
                                    },
                                }
                            };
                            let stack = bool_field("stack");
                            let active = bool_field("active").unwrap_or(false);
                            let flagged = bool_field("flagged").unwrap_or(false);
                            Some(LayoutTab {
                                name,
                                selected: row.get("selected").and_then(|x| x.as_str()).filter(|x| !x.trim().is_empty()).map(str::to_string),
                                stack,
                                split: row.get("split").filter(|x| !x.is_null()).cloned(),
                                restore: row.get("restore").filter(|x| !x.is_null()).cloned(),
                                pin,
                                flagged,
                                active,
                            })
                        })();
                        if bad_bool {
                            self.report.errors.push(
                                "layout_tabs entry stack/active/flagged must be boolean; treated as absent".into());
                        }
                        match tab {
                            Some(t) => self.layout_tabs.push(t),
                            None => self.report.errors.push(
                                "layout_tabs entry must have name and a valid pin address; skipped".into()),
                        }
                    }
                }
                None => self.report.errors.push("layout_tabs must be an array; ignored".into()),
            }
        }
        // Folded dir spaces (refs #497):
        // [{machine,dir}]; dir must be absolute, machine
        // defaults local. Bad entries reported + skipped.
        if let Some(v) = settings.get("folded_spaces") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let entry = (|| {
                            let dir = row.get("dir")?.as_str()
                                .filter(|d| d.starts_with('/')
                                    && !d.chars().any(char::is_control))?;
                            let machine = row.get("machine")
                                .and_then(|x| x.as_str())
                                .filter(|x| !x.trim().is_empty())
                                .unwrap_or("local");
                            Some((machine.to_string(), dir.to_string()))
                        })();
                        match entry {
                            Some(e) => self.folded_spaces.push(e),
                            None => self.report.errors.push(
                                "folded_spaces entry must be {machine,dir} with absolute dir; skipped".into(),
                            ),
                        }
                    }
                }
                None => self.report.errors.push("folded_spaces must be an array; ignored".into()),
            }
        }
        // Custom space labels (refs #497):
        // [{machine,dir,name}]; dir absolute, name
        // non-empty, no control chars. Bad entries
        // reported + skipped.
        if let Some(v) = settings.get("space_names") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let entry = (|| {
                            let dir = row.get("dir")?.as_str()
                                .filter(|d| d.starts_with('/')
                                    && !d.chars().any(char::is_control))?;
                            let name = row.get("name")?.as_str()
                                .map(str::trim)
                                .filter(|n| !n.is_empty()
                                    && n.chars().count() <= 64
                                    && !n.chars().any(char::is_control))?;
                            let machine = row.get("machine")
                                .and_then(|x| x.as_str())
                                .filter(|x| !x.trim().is_empty())
                                .unwrap_or("local");
                            Some((machine.to_string(), dir.to_string(), name.to_string()))
                        })();
                        match entry {
                            Some(e) => self.space_names.push(e),
                            None => self.report.errors.push(
                                "space_names entry must be {machine,dir,name} with absolute dir and non-empty name; skipped".into(),
                            ),
                        }
                    }
                }
                None => self.report.errors.push("space_names must be an array; ignored".into()),
            }
        }
        // Bookmark dirs (refs #497 slice 2):
        // [{machine,dir}], same shape as folded_spaces.
        if let Some(v) = settings.get("bookmarks") {
            match v.as_array() {
                Some(rows) => {
                    for row in rows {
                        let entry = (|| {
                            let dir = row.get("dir")?.as_str()
                                .filter(|d| d.starts_with('/')
                                    && !d.chars().any(char::is_control))?;
                            let machine = row.get("machine")
                                .and_then(|x| x.as_str())
                                .filter(|x| !x.trim().is_empty())
                                .unwrap_or("local");
                            Some((machine.to_string(), dir.to_string()))
                        })();
                        match entry {
                            Some(e) => self.bookmarks.push(e),
                            None => self.report.errors.push(
                                "bookmarks entry must be {machine,dir} with absolute dir; skipped".into(),
                            ),
                        }
                    }
                }
                None => self.report.errors.push("bookmarks must be an array; ignored".into()),
            }
        }
        self.session = settings.get("session").and_then(|v| v.as_str()).map(str::to_string);
        self.socket = settings.get("socket").and_then(|v| v.as_str()).map(PathBuf::from);
        if let Some(b) = settings.get("border_style").and_then(|v| v.as_str()) {
            self.set_border_style(b, "settings");
        } else if settings.contains_key("border_style") {
            self.border_style = BorderStyle::Rounded;
            self.report.errors.push(
                "border_style must be a string (rounded|plain|heavy|double|none); falling back to rounded"
                    .into(),
            );
        }
        if let Some(p) = settings.get("padding") {
            match p.as_u64() {
                Some(p) => self.set_padding(&p.to_string(), "settings"),
                None => {
                    self.padding = 0;
                    self.report
                        .errors
                        .push("padding must be a number (0|1|2); falling back to 0".into());
                }
            }
        }
        for key in ["show_tab_bar", "show_status_bar", "show_sidebar"] {
            if let Some(v) = settings.get(key) {
                match v.as_bool() {
                    Some(b) => self.set_show_bar(key, b, "settings"),
                    None => {
                        self.set_show_bar(key, true, "settings");
                        self.report
                            .errors
                            .push(format!("{key} must be a boolean (true|false); falling back to true"));
                    }
                }
            }
        }
        if let Some(v) = settings.get("icons") {
            match v.as_str() {
                Some(i) => self.set_icons(i, "settings"),
                None => {
                    self.icons = IconSet::Unicode;
                    self.report.errors.push(
                        "icons must be a string (unicode|ascii); falling back to unicode"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("space_fold") {
            match v.as_str() {
                Some(m) => self.set_space_fold(m, "settings"),
                None => {
                    self.space_fold = SpaceFold::Manual;
                    self.report.errors.push(
                        "space_fold must be a string (manual|accordion); falling back to manual"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("sidebar_idle_panes") {
            match v.as_str() {
                Some(m) => self.set_sidebar_idle_panes(m, "settings"),
                None => {
                    self.sidebar_idle_panes = SidebarIdlePanes::Collapse;
                    self.report.errors.push(
                        "sidebar_idle_panes must be a string (collapse|show); falling back to collapse"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("click_bar") {
            match v.as_str() {
                Some(c) => self.set_click_bar(c, "settings"),
                None => {
                    self.click_bar = ClickBar::Full;
                    self.report.errors.push(
                        "click_bar must be a string (full|compact|off); falling back to full"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("paint_graphics") {
            match v.as_str() {
                Some(c) => self.set_paint_graphics(c, "settings"),
                None => {
                    self.paint_graphics = PaintGraphics::Auto;
                    self.report.errors.push(
                        "paint_graphics must be a string (auto|kitty|braille); falling back to auto"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("which_key") {
            match v.as_bool() {
                Some(b) => self.which_key = b,
                None => self.report.errors.push(
                    "which_key must be a boolean; falling back to true".into()),
            }
        }
        if let Some(v) = settings.get("stack_default") {
            match v.as_bool() {
                Some(b) => self.stack_default = b,
                None => self.report.errors.push(
                    "stack_default must be a boolean; falling back to true".into()),
            }
        }
        if let Some(v) = settings.get("share_host_pointer") {
            match v.as_bool() {
                Some(b) => self.share_host_pointer = b,
                None => self.report.errors.push(
                    "share_host_pointer must be a boolean; falling back to false".into()),
            }
        }
        if let Some(v) = settings.get("motion") {
            match v.as_bool() {
                Some(b) => self.motion = b,
                None => self.report.errors.push(
                    "motion must be a boolean; falling back to true".into()),
            }
        }
        if let Some(v) = settings.get("pane_graphics") {
            match v.as_bool() {
                Some(b) => self.pane_graphics = b,
                None => self.report.errors.push(
                    "pane_graphics must be a boolean; falling back to true".into()),
            }
        }
        if let Some(v) = settings.get("mod_graphics") {
            match v.as_bool() {
                Some(b) => self.mod_graphics = b,
                None => self.report.errors.push(
                    "mod_graphics must be a boolean; falling back to true".into()),
            }
        }
        if let Some(v) = settings.get("debug_overlay") {
            match v.as_bool() {
                Some(b) => self.debug_overlay = b,
                None => self.report.errors.push(
                    "debug_overlay must be a boolean; falling back to false".into()),
            }
        }
        if let Some(v) = settings.get("which_key_delay_ms") {
            match v.as_u64().filter(|d| *d <= 5000) {
                Some(d) => self.which_key_delay_ms = d,
                None => self.report.errors.push(
                    "which_key_delay_ms must be a number 0..=5000; falling back to 800".into()),
            }
        }
        if let Some(v) = settings.get("space_color") {
            match v.as_str() {
                Some(v) => self.set_space_color(v, "settings"),
                None => {
                    self.space_color = true;
                    self.report.errors.push(
                        "space_color must be a string (auto|off); falling back to auto"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("space_colors") {
            match v.as_object() {
                Some(map) => {
                    for (name, hex) in map {
                        match hex.as_str().filter(|h| valid_hex_color(h)) {
                            Some(h) => {
                                self.space_colors.insert(name.clone(), h.to_string());
                            }
                            None => self.report.errors.push(format!(
                                "space_colors[{name:?}] must be #rrggbb; skipped"
                            )),
                        }
                    }
                    if !self.space_colors.is_empty() {
                        self.report.applied.push(format!(
                            "space_colors={} override(s) (settings)",
                            self.space_colors.len()
                        ));
                    }
                }
                None => self.report.errors.push(
                    "space_colors must be an object {name: #rrggbb}; ignored".into(),
                ),
            }
        }
        if let Some(v) = settings.get("agent_colors") {
            match v.as_object() {
                Some(map) => {
                    for (name, value) in map {
                        let ok = value.as_str().filter(|h| {
                            valid_hex_color(h)
                                || AGENT_COLOR_NAMES
                                    .contains(&h.to_lowercase().as_str())
                        });
                        match ok {
                            Some(h) => {
                                self.agent_colors.insert(
                                    name.trim().to_lowercase(),
                                    h.to_lowercase(),
                                );
                            }
                            None => self.report.errors.push(format!(
                                "agent_colors[{name:?}] must be a hue name ({}) or #rrggbb; skipped",
                                AGENT_COLOR_NAMES.join("|")
                            )),
                        }
                    }
                    if !self.agent_colors.is_empty() {
                        self.report.applied.push(format!(
                            "agent_colors={} override(s) (settings)",
                            self.agent_colors.len()
                        ));
                    }
                }
                None => self.report.errors.push(
                    "agent_colors must be an object {agent: hue|#rrggbb}; ignored".into(),
                ),
            }
        }
        if let Some(v) = settings.get("auto_launch_hc") {
            match v.as_bool() {
                Some(b) => {
                    self.auto_launch_hc = b;
                    self.report
                        .applied
                        .push(format!("auto_launch_hc={b} (settings)"));
                }
                None => {
                    self.auto_launch_hc = true;
                    self.report.errors.push(
                        "auto_launch_hc must be a boolean (true|false); falling back to true"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("hc_path") {
            match v.as_str().filter(|s| !s.is_empty()) {
                Some(path) => {
                    self.hc_path = Some(PathBuf::from(path));
                    self.report
                        .applied
                        .push(format!("hc_path={path} (settings)"));
                }
                None => self.report.errors.push(
                    "hc_path must be a non-empty string (path or name on PATH); ignoring".into(),
                ),
            }
        }
        if let Some(v) = settings.get("core") {
            match v.as_str().filter(|s| !s.trim().is_empty()) {
                Some(core) => {
                    self.core = Some(core.to_string());
                    self.core_source = Some("settings.json".into());
                    self.report
                        .applied
                        .push(format!("core={core} (settings)"));
                }
                None => self.report.errors.push(
                    "core must be a non-empty string (path to herdr-core); ignoring".into(),
                ),
            }
        }
        if let Some(v) = settings.get("worktrees") {
            // Upstream shape: {"worktrees": {"directory": "…"}}.
            // Only `directory` is applied; anything else in the
            // object is reported, never silently dropped.
            match v.as_object() {
                Some(map) => {
                    for key in map.keys() {
                        if key != "directory" {
                            self.report.errors.push(format!(
                                "worktrees.{key} is not applied in herdr-rtui; ignoring"
                            ));
                        }
                    }
                    if let Some(dir) = map.get("directory") {
                        match dir.as_str().filter(|d| !d.trim().is_empty()) {
                            Some(dir) => {
                                match expand_worktrees_dir(
                                    dir.trim(),
                                    &self.rtui_home,
                                ) {
                                    Some(path) => {
                                        self.report.applied.push(format!(
                                            "worktrees.directory={} (settings)",
                                            path.display()
                                        ));
                                        self.worktrees_directory =
                                            Some(path);
                                    }
                                    None => self.report.errors.push(
                                        "worktrees.directory cannot be resolved (~/ without an absolute HOME, or relative without an rtui home); ignoring"
                                            .into(),
                                    ),
                                }
                            }
                            None => self.report.errors.push(
                                "worktrees.directory must be a non-empty string path; ignoring"
                                    .into(),
                            ),
                        }
                    }
                }
                None => self.report.errors.push(
                    "worktrees must be an object like {\"directory\": \"…\"}; ignoring"
                        .into(),
                ),
            }
        }
        if let Some(v) = settings.get("sidebar_width") {
            match v.as_u64() {
                Some(w) => self.sidebar_width = w.clamp(16, 60) as u16,
                None => self.report.errors.push(
                    "sidebar_width must be a number (16-60); ignoring".into(),
                ),
            }
        }
        if let Some(v) = settings.get("mod_sizes") {
            match v.as_object() {
                Some(map) => {
                    // Rename alias (#213): a size saved under
                    // the old name applies to the renamed mod;
                    // an entry under the new name wins.
                    let mut entries: Vec<(&String, &Value)> =
                        map.iter().collect();
                    // Alias entries first, exact-name entries
                    // last so they overwrite.
                    entries.sort_by_key(|(name, _)| {
                        canonical_mod_name(name) == name.as_str()
                    });
                    for (name, size) in entries {
                        match size.as_u64() {
                            Some(n) => {
                                self.mod_sizes.insert(
                                    canonical_mod_name(name).to_string(),
                                    n.clamp(1, 200) as u16,
                                );
                            }
                            None => self.report.errors.push(format!(
                                "mod_sizes.{name} must be a number of cells; ignoring"
                            )),
                        }
                    }
                }
                None => self.report.errors.push(
                    "mod_sizes must be an object of mod name -> cells; ignoring".into(),
                ),
            }
        }
        if let Some(v) = settings.get("main_split") {
            self.main_split_explicit = true;
            // Migration (#195): the top mod strip is gone; mods
            // dock by manifest place/size. A saved main_split
            // is reported, never silently reinterpreted as a
            // dock size. 0 already meant "terminal largest"
            // and now matches the no-mod default frame.
            match v.as_u64() {
                Some(0) => {
                    self.main_split = 0;
                    self.report.applied.push(
                        "main_split 0: no mod pane by default (#195); remove main_split, dock sizes live in mod_sizes"
                            .into(),
                    );
                }
                Some(p) => {
                    self.main_split = p.min(100) as u16;
                    self.report.applied.push(format!(
                        "main_split {} ignored since #195 (mods dock by place/size; resize saves mod_sizes) — remove main_split from settings",
                        self.main_split
                    ));
                }
                None => self.report.errors.push(
                    "main_split must be a number (legacy, ignored since #195); ignoring".into(),
                ),
            }
        }
        // Prefix validation (#163 PR2): must be a ctrl/alt/cmd
        // chord. A plain printable prefix would steal typing;
        // invalid values fall back to ctrl+b, reported here
        // (--check fails) and in the status hint at startup.
        if let Some(v) = settings.get("prefix") {
            match v.as_str() {
                Some(p) => match parse_chord(p) {
                    Ok(c) if essential_lock_action(&c).is_some() => {
                        self.prefix = parse_chord("ctrl+b").unwrap();
                        self.report.errors.push(
                            "prefix \"ctrl+g\" conflicts with the essential Ctrl+g lock toggle; falling back to ctrl+b"
                                .into(),
                        );
                    }
                    Ok(c) if !c.prefix && (c.ctrl || c.alt || c.cmd) => {
                        self.prefix = c;
                    }
                    Ok(c) => {
                        self.prefix = parse_chord("ctrl+b").unwrap();
                        self.report.errors.push(format!(
                            "prefix {p:?} ({}) is not a ctrl/alt/cmd chord; falling back to ctrl+b — set e.g. \"prefix\": \"ctrl+a\"",
                            c.describe()
                        ));
                    }
                    Err(e) => {
                        self.prefix = parse_chord("ctrl+b").unwrap();
                        self.report.errors.push(format!(
                            "prefix: {e}; falling back to ctrl+b"
                        ));
                    }
                },
                None => {
                    self.prefix = parse_chord("ctrl+b").unwrap();
                    self.report.errors.push(
                        "prefix must be a string chord like \"ctrl+b\"; falling back to ctrl+b"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("start_focus") {
            match v.as_str() {
                Some("pane") => self.start_focus = StartFocus::Pane,
                Some("sidebar") => self.start_focus = StartFocus::Sidebar,
                _ => {
                    self.start_focus = StartFocus::Pane;
                    self.report.errors.push(format!(
                        "start_focus {v} must be \"pane\" or \"sidebar\"; falling back to pane"
                    ));
                }
            }
        }
        if let Some(v) = settings.get("start_locked") {
            match v.as_bool() {
                Some(b) => self.start_locked = b,
                None => {
                    self.start_locked = false;
                    self.report.errors.push(
                        "start_locked must be a boolean (true|false); falling back to false"
                            .into(),
                    );
                }
            }
        }
        if let Some(v) = settings.get("start_mode") {
            match v.as_str() {
                Some("command") => self.start_mode = StartMode::Command,
                Some("type") => self.start_mode = StartMode::Type,
                _ => {
                    self.start_mode = StartMode::Command;
                    self.report.errors.push(format!(
                        "start_mode {v} must be \"command\" or \"type\"; falling back to command"
                    ));
                }
            }
        }
        // knownAgents (refs #533): extra agent program
        // names, e.g. ["my-agent", "/opt/bin/helper"].
        // Basename + lowercase, deduped, capped; bad
        // entries reported, never guessed.
        for key in ["knownAgents", "known_agents"] {
            if let Some(v) = settings.get(key) {
                match v.as_array() {
                    Some(items) => {
                        for item in items {
                            match item.as_str() {
                                Some(name) => {
                                    let base = name.rsplit('/').next().unwrap_or(name)
                                        .trim().trim_start_matches('-').to_lowercase();
                                    if !base.is_empty()
                                        && !base.chars().any(char::is_control)
                                        && base.len() <= 64
                                        && !self.known_agents.contains(&base)
                                        && self.known_agents.len() < 64
                                    {
                                        self.known_agents.push(base);
                                    }
                                }
                                None => self.report.errors.push(format!(
                                    "{key} entries must be strings; ignoring {item}"
                                )),
                            }
                        }
                    }
                    None => self.report.errors.push(format!(
                        "{key} must be an array of agent program names; ignoring"
                    )),
                }
            }
        }
        match settings.get("hotkeys") {
            Some(Value::Bool(b)) => self.hotkeys_enabled = *b,
            Some(Value::Object(map)) => {
                if let Some(b) = map.get("enabled").and_then(|v| v.as_bool()) {
                    self.hotkeys_enabled = b;
                }
                if let Some(Value::Object(remap)) = map.get("remap") {
                    for (k, v) in remap {
                        if let Some(v) = v.as_str() {
                            // "prefix+c": "refresh" remaps, "": disables.
                            self.hotkey_remap.insert(k.clone(), v.to_string());
                        }
                    }
                }
                if let Some(Value::Array(disable)) = map.get("disable") {
                    for k in disable.iter().filter_map(|v| v.as_str()) {
                        self.hotkey_remap.insert(k.to_string(), String::new());
                    }
                }
            }
            _ => {}
        }
        // Trap-proofing (#163 PR2): remap/disable of an
        // essential prefix key is refused + reported; the
        // essential action stays. Optional keys remap freely.
        let essential_specs: Vec<String> = self
            .hotkey_remap
            .keys()
            .filter(|spec| {
                parse_chord(spec)
                    .ok()
                    .and_then(|c| essential_prefix_action(&c))
                    .is_some()
            })
            .cloned()
            .collect();
        for spec in essential_specs {
            let v = self.hotkey_remap.remove(&spec).unwrap_or_default();
            self.report.errors.push(format!(
                "hotkeys remap/disable of essential {spec} -> {v:?} refused: prefix entry, focus, quit, locked and help always work; bind another chord instead"
            ));
        }
    }

    fn apply_keys(&mut self, keys: &Map<String, Value>) {
        // Real scoping (#163 PR2, refs #105): sections keep
        // their scope; unknown sections are ignored and
        // reported, never flattened into global (they used
        // to win). Specificity at lookup: prefix > terminal
        // > mod > layout > global.
        let mut sections: Vec<&String> = keys.keys().collect();
        sections.sort();
        for section in sections {
            let Some(scope) = KeyScope::parse(section) else {
                let n = keys
                    .get(section)
                    .and_then(|v| v.as_object())
                    .map(|o| o.len())
                    .unwrap_or(0);
                self.report.bindings_ignored.push(format!(
                    "{section}: unknown keys.json section ignored ({n} binding(s)); known: global, terminal, prefix, mod:<name>, layout:<name>"
                ));
                continue;
            };
            let Some(Value::Object(bindings)) = keys.get(section) else {
                self.report
                    .bindings_ignored
                    .push(format!("{section}: section is not an object; ignored"));
                continue;
            };
            for (spec, value) in bindings {
                let cmd = match command_from_value(value) {
                    Ok(c) => c,
                    Err(e) => {
                        self.report
                            .bindings_ignored
                            .push(format!("{section} {spec}: {e}"));
                        continue;
                    }
                };
                // Unsupported commands still bind (#83): the key
                // is consumed and reported `unsupported: …` at
                // press time instead of falling through to the
                // built-in handler (`q -> app.palette` must not
                // quit). `--check` lists them as ignored.
                let action = if cmd == "terminal" {
                    Action::Unsupported(cmd.clone())
                } else {
                    action_for_command(&cmd)
                };
                match parse_chord(spec) {
                    Ok(mut chord) => {
                        // Prefix section: bare specs mean the
                        // prefix sequence (`"tab"` = prefix+Tab).
                        if scope == KeyScope::Prefix {
                            chord.prefix = true;
                        }
                        // Trap-proofing: binding the prefix
                        // chord itself would steal prefix
                        // entry; overriding an essential
                        // prefix key would trap focus/quit/
                        // locked/help. Refuse + report.
                        if !chord.prefix && chord == self.prefix {
                            self.report.errors.push(format!(
                                "{section} {spec} -> {cmd}: binding the prefix chord itself refused (prefix entry always works); bind prefix+<key> instead"
                            ));
                            continue;
                        }
                        if let Some(essential) = essential_prefix_action(&chord) {
                            if action != essential {
                                self.report.errors.push(format!(
                                    "{section} {} -> {cmd}: overriding essential {} refused (focus/quit/locked/help always work); bind another chord instead",
                                    chord.describe(),
                                    essential.name()
                                ));
                                continue;
                            }
                        }
                        if matches!(action, Action::Unsupported(_)) {
                            self.report.bindings_ignored.push(format!(
                                "{section} {spec} -> {cmd} (no rtui equivalent; key consumed, reported at press)"
                            ));
                        } else if action == Action::Disabled {
                            self.report.bindings.push(format!(
                                "{section} {} -> disabled (user)",
                                chord.describe()
                            ));
                        } else {
                            self.report.bindings.push(format!(
                                "{section} {} -> {}",
                                chord.describe(),
                                action.name()
                            ));
                        }
                        // Same scope+chord later wins.
                        self.key_bindings
                            .retain(|b| !(b.scope == scope && b.chord == chord));
                        self.key_bindings.push(KeyBinding {
                            scope: scope.clone(),
                            chord,
                            action,
                            raw: cmd,
                        });
                    }
                    Err(e) => self
                        .report
                        .bindings_ignored
                        .push(format!("{section} {spec}: {e}")),
                }
            }
        }
    }

    /// User binding for a chord in the current context:
    /// most specific applicable scope wins.
    pub fn lookup_binding(
        &self,
        chord: &Chord,
        pane_focus: bool,
        mod_name: Option<&str>,
        layout: Option<&str>,
    ) -> Option<Action> {
        self.key_bindings
            .iter()
            .filter(|b| {
                &b.chord == chord
                    && b.scope.applies(pane_focus, mod_name, layout)
            })
            .max_by_key(|b| b.scope.specificity())
            .map(|b| b.action.clone())
    }

    /// Any-scope user binding (help/shadow reporting).
    pub fn lookup_binding_any(&self, chord: &Chord) -> Option<&KeyBinding> {
        self.key_bindings
            .iter()
            .filter(|b| &b.chord == chord)
            .max_by_key(|b| b.scope.specificity())
    }

    pub fn has_user_binding(&self, chord: &Chord) -> bool {
        self.key_bindings.iter().any(|b| &b.chord == chord)
    }


    /// Resolve mod-registered hotkeys against config
    /// enable/disable/remap. Returns (bindings, conflicts/ignored).
    /// Config keys.json bindings win conflicts over mod hotkeys.
    pub fn resolve_mod_hotkeys(
        &self,
        mod_hotkeys: &[(String, String)],
    ) -> (BTreeMap<Chord, Action>, Vec<String>) {
        let mut out = BTreeMap::new();
        let mut notes = Vec::new();
        if !self.hotkeys_enabled {
            if !mod_hotkeys.is_empty() {
                notes.push("mod hotkeys disabled by config (hotkeys: false; essential core prefix keys still work)".into());
            }
            return (out, notes);
        }
        for (spec, action_name) in mod_hotkeys {
            let remapped = self.hotkey_remap.get(spec).or_else(|| {
                parse_chord(spec)
                    .ok()
                    .and_then(|c| remap_value(&self.hotkey_remap, &c))
            });
            let effective_action = match remapped {
                Some(v) if v.is_empty() => {
                    notes.push(format!("{spec}: disabled by config"));
                    continue;
                }
                Some(v) => v.clone(),
                None => action_name.clone(),
            };
            match parse_chord(spec) {
                Ok(chord) => {
                    // A name with no host equivalent is a mod
                    // action: dispatched to the mod's
                    // herdr.action(name, fn) handler (reported
                    // at press time if the mod registered none).
                    let action = match action_for_command(&effective_action) {
                        Action::Unsupported(name) => Action::Mod(name),
                        host => host,
                    };
                    if let Some(core) = builtin_prefix_action(
                        &chord,
                        self.hotkeys_enabled,
                        &self.hotkey_remap,
                    ) {
                        if self.has_user_binding(&chord) {
                            notes.push(format!(
                                "{} -> {}: shadowed by keys.json binding",
                                chord.describe(),
                                action.name()
                            ));
                        } else {
                            notes.push(format!(
                                "{} -> {}: shadowed by core prefix table ({})",
                                chord.describe(),
                                action.name(),
                                core.name()
                            ));
                        }
                    } else if self.has_user_binding(&chord) {
                        notes.push(format!(
                            "{} -> {}: shadowed by keys.json binding",
                            chord.describe(),
                            action.name()
                        ));
                    } else if out.contains_key(&chord) {
                        notes.push(format!("{}: duplicate mod hotkey, first wins", chord.describe()));
                    } else {
                        out.insert(chord, action);
                    }
                }
                Err(e) => notes.push(format!("{spec}: {e}")),
            }
        }
        (out, notes)
    }

    /// Persist a mouse/keyboard resize: merge `sidebar_width`
    /// and, when a docked mod was resized, its `mod_sizes`
    /// entry into the settings file at `persist_path`,
    /// preserving every other key (including other mods'
    /// saved sizes). Err (with a human reason) when there is
    /// no writable config path — the caller keeps the resize
    /// for the session only.
    pub fn persist_layout(
        &self,
        sidebar_width: u16,
        mod_name: Option<&str>,
        mod_size: Option<u16>,
    ) -> Result<PathBuf, String> {
        let mut entries: Vec<(&str, Value)> = vec![
            ("sidebar_width", Value::from(sidebar_width)),
            // Stamp the #195 dock layout; legacy main_split in
            // the file is left untouched and reported ignored.
            ("layout_version", Value::from(3)),
        ];
        let mut sizes: Map<String, Value> = self
            .mod_sizes
            .iter()
            .map(|(k, v)| (k.clone(), Value::from(*v)))
            .collect();
        // Merge sizes already in the file (another session may
        // have saved a mod this process never opened).
        if let Some(path) = &self.persist_path {
            if let Ok(text) = std::fs::read_to_string(path) {
                if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) {
                    if let Some(Value::Object(saved)) = map.get("mod_sizes") {
                        for (k, v) in saved {
                            sizes.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
            }
        }
        if let (Some(name), Some(size)) = (mod_name, mod_size) {
            sizes.insert(name.to_string(), Value::from(size));
        }
        if !sizes.is_empty() {
            entries.push(("mod_sizes", Value::Object(sizes)));
        }
        self.persist_settings(&entries)
    }

    /// Persist the picker choice as the default mod (#175
    /// Shift+S): merge `"mod": "<name>"` into the settings
    /// file at `persist_path` (the `--config` file if given,
    /// else rtui-home settings.json), preserving every other
    /// key. Err when there is no writable config path
    /// (`--no-config`): the switch stays session-only.
    pub fn persist_default_mod(&self, name: &str) -> Result<PathBuf, String> {
        self.persist_settings(&[("mod", Value::from(name))])
    }

    /// Clear the saved default mod (#195 picker None +
    /// Shift+S): remove `"mod"` from the settings file so
    /// startup shows no mod pane again. A missing file/key is
    /// already the desired state, not an error.
    pub fn persist_no_default_mod(&self) -> Result<PathBuf, String> {
        let path = self
            .persist_path
            .clone()
            .ok_or_else(|| "no config file (--no-config)".to_string())?;
        let mut map = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(map)) => map,
                _ => return Err(format!("{} is not a JSON object", path.display())),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(path),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        map.remove("mod");
        let text = serde_json::to_string_pretty(&Value::Object(map))
            .map_err(|e| e.to_string())?;
        std::fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    /// Persist kept overlay windows (#192) into settings
    /// `overlay_windows`, preserving every other key.
    pub fn persist_overlay_windows(
        &self,
        windows: &[KeptWindow],
    ) -> Result<PathBuf, String> {
        let rows: Vec<Value> = windows
            .iter()
            .map(|w| {
                serde_json::json!({
                    "mod": w.mod_name, "key": w.key, "x": w.x, "y": w.y,
                })
            })
            .collect();
        self.persist_settings(&[("overlay_windows", Value::Array(rows))])
    }

    /// Persist the floatable-pane rect (refs #667) into
    /// settings `float_pane_rect`, like overlay_windows.
    pub fn persist_float_pane_rect(
        &self,
        rect: (u16, u16, u16, u16),
    ) -> Result<PathBuf, String> {
        self.persist_settings(&[(
            "float_pane_rect",
            serde_json::json!({
                "x": rect.0, "y": rect.1, "w": rect.2, "h": rect.3,
            }),
        )])
    }

    /// Add one pinned mod (settings or `--pinned-mod`,
    /// refs #557): dedupe by short name (first wins, the
    /// duplicate is reported), cap at `PINNED_MOD_CAP`
    /// shown — past the cap the name is recorded as
    /// overflow and reported, never silently dropped.
    pub fn add_pinned_mod(
        &mut self,
        mod_ref: &str,
        icon: Option<String>,
        ascii: Option<String>,
        label: Option<String>,
        show: bool,
    ) {
        let name = pinned_mod_name(mod_ref);
        if self.pinned_mods.iter().any(|p| p.name == name)
            || self.pinned_overflow.iter().any(|n| n == &name)
        {
            self.report.errors.push(format!(
                "pinned_mods: {name} pinned twice; keeping the first"
            ));
            return;
        }
        if self.pinned_mods.len() >= PINNED_MOD_CAP {
            self.report.errors.push(format!(
                "pinned_mods: cap is {PINNED_MOD_CAP} shown; {name} is overflow (menu names it, raise by unpinning another)"));
            self.pinned_overflow.push(name);
            return;
        }
        let pinned = resolve_pinned_mod(mod_ref, icon, ascii, label, show, &self.rtui_home.clone());
        if pinned.path.is_none() {
            self.report.errors.push(format!(
                "pinned_mods: {} not found (bundled/installed); button shows a warning",
                pinned.name
            ));
        }
        self.pinned_mods.push(pinned);
    }

    /// Add one dir mod (settings `dir_mods`, refs #576):
    /// expand the dir, resolve the mod like a pinned mod
    /// (manifest icon/ascii/label), dedupe exact
    /// dir+mod pairs (first wins, reported). The same dir
    /// with another mod, or the same mod for another dir,
    /// is a different entry and stays.
    pub fn add_dir_mod(&mut self, dir: &str, mod_ref: &str) {
        let Some(dir_path) = expand_dir_mod_dir(dir) else {
            self.report.errors.push(format!(
                "dir_mods: {dir} is not an absolute or ~/ dir; skipped"
            ));
            return;
        };
        let resolved = resolve_pinned_mod(
            mod_ref, None, None, None, true, &self.rtui_home.clone(),
        );
        if self.dir_mods.iter().any(|d| {
            d.dir_path == dir_path && d.name == resolved.name
        }) {
            self.report.errors.push(format!(
                "dir_mods: {} -> {} declared twice; keeping the first",
                dir, resolved.name
            ));
            return;
        }
        if resolved.path.is_none() {
            self.report.errors.push(format!(
                "dir_mods: {} not found (bundled/installed); badge shows a warning",
                resolved.name
            ));
        }
        self.dir_mods.push(DirMod {
            dir: dir.trim().to_string(),
            dir_path,
            name: resolved.name,
            mod_ref: resolved.mod_ref,
            path: resolved.path,
            icon: resolved.icon,
            ascii: resolved.ascii,
            label: resolved.label,
        });
    }

    /// Dir-mod entries matching a pane root cwd (refs
    /// #576), winner first: dir itself or a subdir
    /// (component boundary, so `/work/chip2` never matches
    /// `/work/chip`), longest dir wins, config order
    /// breaks a tie. Pure derivation from the snapshot
    /// the host already tracks — no polling, no mod code.
    pub fn dir_mod_matches(&self, cwd: &str) -> Vec<usize> {
        if self.dir_mods.is_empty()
            || cwd.chars().any(char::is_control)
            || !is_abs_dir_str(cwd)
        {
            return Vec::new();
        }
        let cwd = normalize_abs_path(Path::new(cwd));
        // A symlinked cwd spelling (logical cd) should
        // still match a canonical configured dir.
        let cwd_canon = canonicalize_lenient(&cwd);
        let mut hits: Vec<usize> = self
            .dir_mods
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                cwd.starts_with(&d.dir_path)
                    || cwd_canon.starts_with(&d.dir_path)
            })
            .map(|(i, _)| i)
            .collect();
        hits.sort_by(|&a, &b| {
            self.dir_mods[b]
                .dir_path
                .components()
                .count()
                .cmp(&self.dir_mods[a].dir_path.components().count())
                .then(a.cmp(&b))
        });
        hits
    }

    /// Project mods for one pane cwd (refs #582): empty
    /// when `"project_mods": false`. Callers cache by cwd
    /// (stat/hash on cwd change only, never per frame).
    pub fn project_mods_for(&self, cwd: &str) -> ProjectDiscovery {
        if !self.project_mods {
            return ProjectDiscovery::default();
        }
        let mut known: Vec<String> =
            self.mods.iter().map(|m| m.name.clone()).collect();
        known.extend(self.pinned_mods.iter().map(|p| p.name.clone()));
        discover_project_mods(Path::new(cwd), &self.rtui_home, &known)
    }

    /// `--check` project-mod section (refs #582): what
    /// discovery finds from `cwd` (the directory --check
    /// runs in) and each mod's trust state. Data only —
    /// no project mod code runs in --check.
    pub fn project_mods_report(&self, cwd: &Path) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        if !self.project_mods {
            let _ = writeln!(
                out,
                "project mods: disabled (\"project_mods\": false); .herdr-mods/ discovery off"
            );
            return out;
        }
        let found = self.project_mods_for(&cwd.display().to_string());
        match &found.project_dir {
            None => {
                let _ = writeln!(
                    out,
                    "project mods: none discovered from {} (walk up for .herdr-mods/, stops at $HOME)",
                    clean_display_text(&cwd.display().to_string())
                );
            }
            Some(project) => {
                let _ = writeln!(
                    out,
                    "project mods: {} (.herdr-mods/ in {})",
                    found.mods.len(),
                    clean_display_text(&project.display().to_string())
                );
                if let Some(error) = &found.error {
                    let _ = writeln!(out, "  error: {}", clean_display_text(error));
                }
                // Multiple primaries (refs #598): name the
                // conflict and the deterministic winner
                // instead of silently picking one.
                let primaries: Vec<&str> = found
                    .mods
                    .iter()
                    .filter(|m| m.primary)
                    .map(|m| m.name.as_str())
                    .collect();
                if primaries.len() > 1 {
                    let _ = writeln!(
                        out,
                        "  primary conflict: {} all declare \"primary\": true; {} wins the badge (first by name among primaries)",
                        primaries.join(", "),
                        primaries[0]
                    );
                }
                for m in &found.mods {
                    let _ = writeln!(
                        out,
                        "  {} trust={}{}{} {} entry={}{}",
                        m.display_label(),
                        m.trust.label(),
                        if m.primary { " primary" } else { "" },
                        if m.changed { " (changed since decision)" } else { "" },
                        // Static verdict from source read
                        // only (refs #772); trust stays
                        // first and gates execution.
                        crate::verdict::static_verdict_for_dir(&m.dir)
                            .compact(),
                        m.entry
                            .as_ref()
                            .map(|p| clean_display_text(&p.display().to_string()))
                            .unwrap_or_else(|| "-".into()),
                        m.error
                            .as_ref()
                            .map(|e| format!(" error: {}", clean_display_text(e)))
                            .unwrap_or_default()
                    );
                }
            }
        }
        out
    }

    /// Persist pinned dock state (refs #557) into settings
    /// `pinned_mod_state`, preserving every other key.
    pub fn persist_pinned_mod_state(
        &self,
        active: Option<&str>,
        visible: bool,
    ) -> Result<PathBuf, String> {
        self.persist_settings(&[(
            "pinned_mod_state",
            serde_json::json!({"active": active, "visible": visible}),
        )])
    }    /// Persist pinned tabs (slice 2) into
    /// settings `pinned_tabs`, preserving every other key.
    pub fn persist_pinned_tabs(&self, pins: &[PinnedTab]) -> Result<PathBuf, String> {
        let rows: Vec<Value> = pins.iter().map(|p| serde_json::json!({
            "machine": p.machine, "space": p.space,
            "address": p.address, "name": p.name,
        })).collect();
        self.persist_settings(&[("pinned_tabs", Value::Array(rows))])
    }

    /// Persist tabs/layouts (refs #497 slice 3).
    pub fn persist_layout_tabs(&self, tabs: &[LayoutTab]) -> Result<PathBuf, String> {
        let rows: Vec<Value> = tabs.iter().map(|t| serde_json::json!({
            "name": t.name, "selected": t.selected, "stack": t.stack,
            "split": t.split, "restore": t.restore,
            "flagged": t.flagged, "active": t.active,
            "pin": t.pin.as_ref().map(|p| serde_json::json!({
                "machine": p.machine, "space": p.space,
                "address": p.address, "name": p.name,
            })),
        })).collect();
        self.persist_settings(&[("layout_tabs", Value::Array(rows))])
    }

    /// Persist folded dir spaces (refs #497) into
    /// settings `folded_spaces`, preserving every other
    /// key. Empty list writes `[]` (all unfolded is a
    /// real state, not a missing key).
    pub fn persist_folded_spaces(
        &self,
        folded: &[(String, String)],
    ) -> Result<PathBuf, String> {
        let rows: Vec<Value> = folded.iter().map(|(m, d)| serde_json::json!({
            "machine": m, "dir": d,
        })).collect();
        self.persist_settings(&[("folded_spaces", Value::Array(rows))])
    }

    /// Persist custom space labels (refs #497) into
    /// settings `space_names`, preserving every other
    /// key. Empty list writes `[]`.
    pub fn persist_space_names(
        &self,
        names: &[(String, String, String)],
    ) -> Result<PathBuf, String> {
        let rows: Vec<Value> = names.iter().map(|(m, d, n)| serde_json::json!({
            "machine": m, "dir": d, "name": n,
        })).collect();
        self.persist_settings(&[("space_names", Value::Array(rows))])
    }

    /// Persist bookmark dirs (refs #497 slice 2).
    pub fn persist_bookmarks(
        &self,
        bookmarks: &[(String, String)],
    ) -> Result<PathBuf, String> {
        let rows: Vec<Value> = bookmarks.iter().map(|(m, d)| serde_json::json!({
            "machine": m, "dir": d,
        })).collect();
        self.persist_settings(&[("bookmarks", Value::Array(rows))])
    }

    /// Merge keys into the settings JSON object at
    /// `persist_path`, preserving unrelated keys; a missing
    /// file is created, a non-object file is an error (never
    /// clobbered).
    fn persist_settings(&self, entries: &[(&str, Value)]) -> Result<PathBuf, String> {
        let owned: Vec<(&str, Option<Value>)> = entries
            .iter()
            .map(|(k, v)| (*k, Some(v.clone())))
            .collect();
        self.persist_settings_opt(&owned)
    }

    /// `persist_settings` with `None` = remove only that
    /// key (Reset, refs #787 slice 2). Unknown/other keys
    /// preserved; a missing file is created on save, but a
    /// removal with no file creates nothing; an invalid /
    /// non-object file is an error, never clobbered.
    /// Atomic temp + rename in the same directory.
    fn persist_settings_opt(
        &self,
        entries: &[(&str, Option<Value>)],
    ) -> Result<PathBuf, String> {
        let path = self
            .persist_path
            .clone()
            .ok_or_else(|| "no config file (--no-config)".to_string())?;
        let mut map = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(map)) => map,
                _ => {
                    return Err(format!(
                        "{} is not a JSON object; refusing to overwrite it",
                        path.display()
                    ))
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if entries.iter().all(|(_, v)| v.is_none()) {
                    return Ok(path);
                }
                Map::new()
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        for (key, value) in entries {
            match value {
                Some(value) => {
                    map.insert((*key).into(), value.clone());
                }
                None => {
                    map.remove(*key);
                }
            }
        }
        let parent = path.parent().ok_or_else(|| {
            format!("{}: no parent directory", path.display())
        })?;
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("{}: {e}", parent.display()))?;
        let text = serde_json::to_string_pretty(&Value::Object(map))
            .map_err(|e| e.to_string())?;
        let tmp = parent.join(format!(
            ".settings.json.tmp-{}",
            std::process::id()
        ));
        std::fs::write(&tmp, text + "\n")
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", path.display())
        })?;
        Ok(path)
    }

    /// Remove one key from the settings file (Reset,
    /// refs #787 slice 2): only that key goes, unknown
    /// keys preserved, no file = nothing created.
    pub fn remove_setting(&self, key: &str) -> Result<PathBuf, String> {
        self.persist_settings_opt(&[(key, None)])
    }


    /// Persist one `/config` scalar (refs #636) through
    /// the same write-back as resize/pins: unknown keys
    /// preserved, missing file created, invalid/non-object
    /// file is an error and is never clobbered.
    pub fn persist_setting(&self, key: &str, value: Value) -> Result<PathBuf, String> {
        self.persist_settings(&[(key, value)])
    }

    /// keys.json path for the `/config` Keys page title
    /// (refs #636 K1 read-only). Empty rtui home = no path
    /// (never cwd-relative, #120).
    pub fn keys_path(&self) -> Option<PathBuf> {
        (!self.rtui_home.as_os_str().is_empty())
            .then(|| self.rtui_home.join("keys.json"))
    }

    /// Why `/config` cannot save, if it cannot: `--no-config`
    /// (no persist path) or an existing settings file that
    /// is not a JSON object (shown, never clobbered).
    pub fn config_read_only_reason(&self) -> Option<String> {
        let Some(path) = &self.persist_path else {
            return Some(if self.report.sources.iter().any(|s| s == "(--no-config)") {
                "read-only · --no-config".into()
            } else {
                "read-only · no config file".into()
            });
        };
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(_)) => None,
                _ => Some(format!(
                    "read-only · {} is not a JSON object · not changed",
                    path.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string())
                )),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => Some(format!("read-only · {}: {e}", path.display())),
        }
    }

    /// Theme names `/config theme` can set: presets plus
    /// `themes/<name>.json` in the rtui home, sorted.
    pub fn theme_names(&self) -> Vec<String> {
        let mut names: Vec<String> =
            ["graphite", "ink", "moss", "paper"].iter().map(|s| s.to_string()).collect();
        if !self.rtui_home.as_os_str().is_empty() {
            if let Ok(entries) = std::fs::read_dir(self.rtui_home.join("themes")) {
                let mut custom: Vec<String> = entries
                    .flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        name.strip_suffix(".json").map(str::to_string)
                    })
                    .filter(|n| valid_mod_name(n) && !names.contains(n))
                    .collect();
                custom.sort();
                names.extend(custom);
            }
        }
        names
    }

    /// Source of one effective setting for `/config`:
    /// `CLI` when a flag won, `settings` when the settings
    /// file (or a settings layer) set it, else `default`.
    pub(crate) fn config_source(&self, key: &str) -> &'static str {
        let cli = self.report.applied.iter().any(|a| {
            a.starts_with(&format!("{key}=")) && a.ends_with("(cli)")
        });
        if cli {
            return "CLI";
        }
        let in_file = self.persist_path.as_ref().is_some_and(|path| {
            std::fs::read_to_string(path)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v.as_object().map(|m| m.contains_key(key)))
                .unwrap_or(false)
        });
        if in_file
            || self.report.applied.iter().any(|a| {
                a == key
                    || (a.starts_with(&format!("{key}="))
                        && a.ends_with("(settings)"))
            })
        {
            "settings"
        } else {
            "default"
        }
    }

    /// `/config` Settings rows (refs #636): safe scalars
    /// editable live through reload, restart-only keys
    /// labelled, complex keys read-only. Effective value
    /// + source on every row.
    pub fn config_rows(&self) -> Vec<ConfigRow> {
        let boolv = |b: bool| if b { "true" } else { "false" }.to_string();
        let bools = || vec!["true".to_string(), "false".to_string()];
        let mut rows: Vec<ConfigRow> = Vec::new();
        let mut push = |key: &str,
                        value: String,
                        values: Vec<String>,
                        hint: &str,
                        restart: bool| {
            let source = self.config_source(key).to_string();
            let hint = if source == "CLI" {
                format!("{hint} · CLI wins this run")
            } else {
                hint.to_string()
            };
            rows.push(ConfigRow {
                key: key.to_string(),
                value,
                source,
                hint,
                values,
                editable: true,
                restart,
            });
        };
        push("theme", self.palette.name.clone(), self.theme_names(), "preset or themes/<name>.json", false);
        push(
            "appearance",
            self.base_appearance.clone().unwrap_or_else(|| "dark".into()),
            vec!["dark".into(), "light".into(), "system".into()],
            "dark/light theme pair half",
            false,
        );
        push("icons", self.icons.name().into(), vec!["unicode".into(), "ascii".into()], "status symbols", false);
        push("motion", boolv(self.motion), bools(), "spinner/pulse motion", false);
        push("which_key", boolv(self.which_key), bools(), "prefix pause menu", false);
        push("stack_default", boolv(self.stack_default), bools(), "new tabs stacked", false);
        push("space_fold", self.space_fold.name().into(), vec!["manual".into(), "accordion".into()], "sidebar folding", false);
        push("sidebar_idle_panes", self.sidebar_idle_panes.name().into(), vec!["collapse".into(), "show".into()], "plain pane rows", false);
        push("click_bar", self.click_bar.name().into(), vec!["full".into(), "compact".into(), "off".into()], "clickable chrome", false);
        push(
            "border_style",
            self.border_style.name().into(),
            vec!["rounded".into(), "plain".into(), "heavy".into(), "double".into(), "none".into()],
            "pane borders",
            false,
        );
        push("padding", self.padding.to_string(), vec!["0".into(), "1".into(), "2".into()], "pane padding cells", false);
        push(
            "sidebar_width",
            self.sidebar_width.to_string(),
            (16..=60).map(|w| w.to_string()).collect(),
            "sidebar cells 16-60",
            false,
        );
        push("show_sidebar", boolv(self.sidebar_visible), bools(), "left sidebar", false);
        push("show_tab_bar", boolv(self.show_tab_bar), bools(), "top tab bar", false);
        push("show_status_bar", boolv(self.show_status_bar), bools(), "bottom status bar", false);
        push(
            "start_mode",
            match self.start_mode {
                StartMode::Command => "command",
                StartMode::Type => "type",
            }
            .into(),
            vec!["command".into(), "type".into()],
            "restart to apply",
            true,
        );
        push("debug_overlay", boolv(self.debug_overlay), bools(), "DBG overlay on", false);
        push("project_mods", boolv(self.project_mods), bools(), ".herdr-mods/ discovery", false);
        // Complex keys: shown, never faked as editable.
        let complex: Vec<(&str, String)> = vec![
            ("colors", format!("{} override(s)", self.base_colors.len())),
            ("pinned_mods", format!("{} pinned", self.pinned_mods.len())),
            ("dir_mods", format!("{} dir badge(s)", self.dir_mods.len())),
            ("space_colors", format!("{} override(s)", self.space_colors.len())),
            ("agent_colors", format!("{} override(s)", self.agent_colors.len())),
            (
                "hotkeys",
                if self.hotkeys_enabled { "on".into() } else { "off".into() },
            ),
            ("knownAgents", format!("{} extra", self.known_agents.len())),
            (
                "web",
                if self.web.enabled {
                    format!("on · 127.0.0.1:{}", self.web.port)
                } else {
                    "off".into()
                },
            ),
            ("prefix", self.prefix.describe()),
        ];
        for (key, value) in complex {
            rows.push(ConfigRow {
                key: key.to_string(),
                value,
                source: self.config_source(key).to_string(),
                hint: if key == "prefix" {
                    "web Config Global tab (press to capture), /config prefix <chord>, or edit settings.json"
                        .into()
                } else {
                    "edit settings.json".into()
                },
                values: Vec::new(),
                editable: false,
                restart: false,
            });
        }
        rows
    }

    /// Validate one `/config <key> <value>` (refs #636):
    /// Ok(JSON value to persist) or an error naming the
    /// allowed values / closest keys. Saves nothing itself.
    pub fn validate_config_value(&self, key: &str, value: &str) -> Result<Value, String> {
        let rows = self.config_rows();
        let Some(row) = rows.iter().find(|r| r.key == key) else {
            let close = closest_config_keys(&rows, key);
            return Err(if close.is_empty() {
                format!("unknown key {key} · /config lists keys")
            } else {
                format!("unknown key {key} · closest: {}", close.join(" "))
            });
        };
        if key == "prefix" {
            // Same validator as the web Global tab
            // press-to-capture (refs #787 slice 2): plain
            // keys and the Ctrl+g lock chord are refused
            // by name, never saved.
            return validate_prefix(value).map(Value::from);
        }
        if !row.editable {
            return Err(format!("{key} · edit settings.json (read-only here)"));
        }
        let value = value.trim();
        if !row.values.iter().any(|v| v == value) {
            // sidebar_width: name the range, not 45 values.
            let allowed = if key == "sidebar_width" {
                "16-60".to_string()
            } else {
                row.values.join("|")
            };
            return Err(format!("{key}={value} invalid · allowed: {allowed}"));
        }
        Ok(match key {
            "padding" | "sidebar_width" => {
                Value::from(value.parse::<u64>().unwrap_or(0))
            }
            "motion" | "which_key" | "stack_default" | "show_sidebar"
            | "show_tab_bar" | "show_status_bar" | "debug_overlay"
            | "project_mods" => Value::from(value == "true"),
            _ => Value::from(value),
        })
    }

    /// Effective key table for `--check` (#163 PR2): grouped
    /// by Prefix core / user scopes / mod / Locked, each row
    /// naming its source (user/core/mod) and shadowed,
    /// disabled, ignored, or unknown state. Config table
    /// only — full mod verification is #167.
    pub fn effective_key_table(
        &self,
        mod_bindings: &BTreeMap<Chord, Action>,
        mod_notes: &[String],
    ) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "keys effective table (prefix {}; hr ships no chord defaults):",
            self.prefix.describe()
        );
        let _ = writeln!(out, "  [Prefix core — user > core > mod]");
        for spec in CORE_PREFIX_SPECS {
            let chord = parse_chord(spec).unwrap();
            let essential = essential_prefix_action(&chord);
            let core = builtin_prefix_action_pinned(&chord, self.hotkeys_enabled, &self.hotkey_remap,
                !self.pinned_mods.is_empty(), !self.dir_mods.is_empty());
            let user = self.lookup_binding_any(&chord);
            let row = if let Some(u) = user {
                if u.action == Action::Disabled {
                    format!("{spec} -> disabled (user, {} scope)", u.scope.label())
                } else {
                    format!(
                        "{spec} -> {} (user, {} scope; core shadowed)",
                        u.action.name(),
                        u.scope.label()
                    )
                }
            } else if let Some(a) = core {
                let remapped = remap_value(&self.hotkey_remap, &chord)
                    .is_some_and(|v| !v.is_empty());
                format!(
                    "{spec} -> {} (core{}{})",
                    a.name(),
                    if essential.is_some() { ", essential" } else { "" },
                    if remapped { ", remapped in settings" } else { "" }
                )
            } else if *spec == "prefix+d" && self.dir_mods.is_empty() && self.project_mods && self.hotkeys_enabled {
                // Refs #582: claimed only while a dir/project
                // badge matches the focused pane; with no
                // badge the chord stays free for mod hotkeys.
                format!("{spec} -> dir_mod (core, only while a dir/project badge matches the focused pane; otherwise mod hotkeys may use it)")
            } else if *spec == "prefix+d" && self.dir_mods.is_empty() {
                // Refs #576: claimed only with dir_mods
                // configured; otherwise a mod hotkey may
                // use it — never report it disabled.
                format!("{spec} -> unclaimed (no dir_mods configured, project_mods off; mod hotkeys may use it)")
            } else if !self.hotkeys_enabled {
                format!("{spec} -> disabled (hotkeys: false; optional core key)")
            } else {
                format!("{spec} -> disabled (settings remap/disable)")
            };
            let _ = writeln!(out, "    {row}");
        }
        // User scopes in specificity order.
        for scope_label in ["global", "layout", "mod", "terminal", "prefix"] {
            let rows: Vec<&KeyBinding> = self
                .key_bindings
                .iter()
                .filter(|b| {
                    let l = b.scope.label();
                    l == scope_label || l.starts_with(&format!("{scope_label}:"))
                })
                .collect();
            if rows.is_empty() {
                continue;
            }
            let applies = match scope_label {
                "terminal" => " (Pane focus only)",
                "mod" => " (loaded mod only, not focus-gated)",
                "layout" => " (active layout only)",
                "prefix" => " (hr extension)",
                _ => "",
            };
            let _ = writeln!(out, "  [User {scope_label}{applies}]");
            for b in rows {
                let state = if b.action == Action::Disabled {
                    "disabled (user)"
                } else if matches!(b.action, Action::Unsupported(_)) {
                    "unsupported (consumed, reported at press)"
                } else {
                    "user"
                };
                let _ = writeln!(
                    out,
                    "    {} {} -> {} ({state})",
                    b.scope.label(),
                    b.chord.describe(),
                    b.action.name()
                );
            }
        }
        if !mod_bindings.is_empty() || !mod_notes.is_empty() {
            let _ = writeln!(out, "  [Mod hotkeys — loaded mod]");
            for (chord, action) in mod_bindings {
                let _ = writeln!(out, "    {} -> {} (mod)", chord.describe(), action.name());
            }
            for n in mod_notes {
                let _ = writeln!(out, "    shadowed/ignored: {n}");
            }
        }
        // Built-in Alt direction defaults (refs #452):
        // user keys.json and mod bindings dispatch first,
        // so a binding for one of these chords shadows
        // the default ("" disables it, consumed).
        let _ = writeln!(out, "  [Alt direction core — user/mod > core]");
        for (spec, action) in [
            ("alt-down", Action::StackNext),
            ("alt-up", Action::StackPrev),
            ("alt-right", Action::TabNext),
            ("alt-left", Action::TabPrev),
            ("alt-shift-down", Action::SpaceNext),
            ("alt-shift-up", Action::SpacePrev),
            ("alt-shift-right", Action::MachineNext),
            ("alt-shift-left", Action::MachinePrev),
        ] {
            let chord = parse_chord(spec).unwrap();
            let row = if let Some(u) = self.lookup_binding_any(&chord) {
                if u.action == Action::Disabled {
                    format!("{spec} -> disabled (user, {} scope)", u.scope.label())
                } else {
                    format!(
                        "{spec} -> {} (user, {} scope; core shadowed)",
                        u.action.name(),
                        u.scope.label()
                    )
                }
            } else if let Some(a) = mod_bindings.get(&chord) {
                format!("{spec} -> {} (mod; core shadowed)", a.name())
            } else {
                format!("{spec} -> {} (core)", action.name())
            };
            let _ = writeln!(out, "    {row}");
        }
        let _ = writeln!(out, "  [Locked]");
        let _ = writeln!(
            out,
            "    ctrl+g -> locked_toggle (core, essential; only chord intercepted while locked)\n    i / enter (COMMAND) -> mode_type (core; click pane too)\n    prefix / click outside pane -> mode_command (core; mode_type/mode_command/smart_esc/handover bindable in keys.json)\n    esc (TYPE shell prompt) -> smart_esc COMMAND; program/full-screen/unknown Esc to program\n    prefix+o -> handover agent writer / hand back TYPE"
        );
        if !self.report.bindings_ignored.is_empty() {
            let _ = writeln!(out, "  [Ignored / unknown / unsupported]");
            for b in &self.report.bindings_ignored {
                let _ = writeln!(out, "    {b}");
            }
        }
        out
    }

    pub fn report_text(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(out, "config: app home {}", self.app_home.display());
        let _ = writeln!(out, "config: rtui home {}", self.rtui_home.display());
        for s in &self.report.sources {
            if s.starts_with("importable") {
                let _ = writeln!(out, "config: {s}");
            } else {
                let _ = writeln!(out, "config: read {s}");
            }
        }
        let _ = writeln!(out, 
            "config: theme {} bg {} fg {} accent {}",
            self.palette.name, self.palette.background, self.palette.foreground, self.palette.accent
        );
        let _ = writeln!(
            out,
            "config: prefix {} start_focus {} start_locked {} start_mode {} layout {}",
            self.prefix.describe(),
            match self.start_focus {
                StartFocus::Pane => "pane",
                StartFocus::Sidebar => "sidebar",
            },
            self.start_locked,
            match self.start_mode {
                StartMode::Command => "command",
                StartMode::Type => "type",
            },
            self.layout_name.as_deref().unwrap_or("-")
        );
        let _ = writeln!(out, 
            "config: border_style {} padding {} show_tab_bar {} show_status_bar {} show_sidebar {} icons {} click_bar {} space_fold {} sidebar_idle_panes {} stack_default {} motion {} paint_graphics {} debug_overlay {} space_color {} sidebar_width {} main_split_legacy {} mod_sizes {:?} auto_launch_hc {} hc_path {} border {} focus {}",
            self.border_style.name(),
            self.padding,
            self.show_tab_bar,
            self.show_status_bar,
            self.sidebar_visible,
            self.icons.name(),
            self.click_bar.name(),
            self.space_fold.name(),
            self.sidebar_idle_panes.name(),
            self.stack_default,
            self.motion,
            self.paint_graphics.name(),
            self.debug_overlay,
            if self.space_color { "auto" } else { "off" },
            self.sidebar_width,
            self.main_split,
            self.mod_sizes,
            self.auto_launch_hc,
            self.hc_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "-".into()),
            self.palette.border,
            self.palette.focus
        );
        if !self.pinned_mods.is_empty() || !self.pinned_overflow.is_empty() {
            let _ = writeln!(
                out,
                "config: pinned_mods [{}] overflow [{}] state {}",
                self.pinned_mods
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                self.pinned_overflow.join(", "),
                match &self.pinned_state {
                    Some(st) => format!(
                        "active={} visible={}",
                        st.active.as_deref().unwrap_or("none"),
                        st.visible
                    ),
                    None => "first-run".into(),
                }
            );
        }
        if !self.dir_mods.is_empty() {
            let _ = writeln!(
                out,
                "config: dir_mods [{}]",
                self.dir_mods
                    .iter()
                    .map(|d| format!("{} -> {}", d.dir, d.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let _ = writeln!(
            out,
            "config: project_mods {} (.herdr-mods/ discovery, trust prompt before first run; \"project_mods\": false disables)",
            if self.project_mods { "on" } else { "off" }
        );
        if !self.report.applied.is_empty() {
            let _ = writeln!(out, "config applied: {}", self.report.applied.join(", "));
        }
        if !self.report.recognized.is_empty() {
            let _ = writeln!(out, 
                "config recognized (herdr-app, no cell equivalent): {}",
                self.report.recognized.join(", ")
            );
        }
        if !self.report.unknown.is_empty() {
            let _ = writeln!(out, "config unknown (ignored): {}", self.report.unknown.join(", "));
        }
        for b in &self.report.bindings {
            let _ = writeln!(out, "keybinding: {b}");
        }
        for b in &self.report.bindings_ignored {
            let _ = writeln!(out, "keybinding ignored: {b}");
        }
        for e in &self.report.errors {
            let _ = writeln!(out, "config error: {e}");
        }
        let _ = writeln!(out, "mods discovered ({}):", self.mods.len());
        for m in &self.mods {
            let _ = writeln!(out, 
                "  {} ({}) place={} focusable={} entry={}{}",
                m.name,
                m.dir.display(),
                m.place.as_deref().unwrap_or("-"),
                m.focusable,
                m.main.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "-".into()),
                m.manifest_error.as_ref().map(|e| format!(" error: {e}")).unwrap_or_default()
            );
        }
            out
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("herdr-rtui-config-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn shipped_example_config_loads_fresh() {
        // #34: config.example.json must pass --check on a fresh
        // machine (empty config homes, no installed mods).
        let dir = tmp("example");
        let cfg = Config::load(&Overrides {
            config_file: Some(PathBuf::from("../../config.example.json")),
            app_home: Some(dir.join("app")),
            rtui_home: Some(dir.join("rtui")),
            ..Default::default()
        });
        assert!(cfg.report.errors.is_empty(), "{:?}", cfg.report.errors);
        assert!(cfg.default_mod.is_none(), "{:?}", cfg.default_mod);
        assert!(cfg.report_text().contains("config: theme"));
    }

    #[test]
    fn manifest_unknown_fields_ignored_universal_metadata() {
        // Refs #692 slice 0: rtui mod.json ignores unknown
        // fields, including proposed universal metadata;
        // known fields still apply, no manifest error.
        let dir = tmp("manifest-unknown");
        write(&dir.join("mods/uni/main.js"), "export default v_flex([])");
        write(
            &dir.join("mods/uni/mod.json"),
            r#"{"place":"right","size":40,"renderers":["cell","webview"],"ui":"declarative","panel":"panel.html","future_field":{"x":1}}"#,
        );
        let info = manifest_for_entry(&dir.join("mods/uni/main.js"));
        assert_eq!(info.place.as_deref(), Some("right"));
        assert_eq!(info.size, Some(40.0));
        assert!(info.manifest_error.is_none(), "{:?}", info.manifest_error);
    }

    #[test]
    fn pinned_mods_parse_cap_overflow_and_state() {
        // Refs #557: string + object entries, manifest
        // identity, config wins, cap 4 with named overflow,
        // invalid skipped+reported, state round-trip.
        let rtui = tmp("pinned");
        write(
            &rtui.join("mods/clock/main.js"),
            "export default v_flex([])",
        );
        write(
            &rtui.join("mods/clock/mod.json"),
            r#"{"place":"right","icon":"C","ascii":"clk","label":"Clock"}"#,
        );
        write(
            &rtui.join("settings.json"),
            r#"{"theme":"ink","pinned_mods":["clock",{"mod":"files","icon":"F","ascii":"fil","label":"Files","show":false},"a-one","b-two","c-three",42,{"icon":"x"}],"pinned_mod_state":{"active":null,"visible":false}}"#,
        );
        let over = Overrides {
            app_home: Some(tmp("pinned-app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        let names: Vec<&str> = cfg.pinned_mods.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["clock", "files", "a-one", "b-two"]);
        assert_eq!(cfg.pinned_overflow, ["c-three"]);
        // Manifest identity for clock; config wins for files.
        assert_eq!(cfg.pinned_mods[0].glyph(IconSet::Unicode), "C");
        assert_eq!(cfg.pinned_mods[0].glyph(IconSet::Ascii), "clk");
        assert_eq!(cfg.pinned_mods[0].display_label(), "Clock");
        assert_eq!(cfg.pinned_mods[1].glyph(IconSet::Ascii), "fil");
        assert!(!cfg.pinned_mods[1].show);
        // Missing mods still get buttons; errors name them.
        assert!(cfg.report.errors.iter().any(|e| e.contains("c-three")));
        assert!(cfg
            .report
            .errors
            .iter()
            .any(|e| e.contains("files not found")));
        assert!(cfg
            .report
            .errors
            .iter()
            .any(|e| e.contains("entry must be")));
        // Remembered off.
        let state = cfg.pinned_state.as_ref().unwrap();
        assert_eq!(state.active, None);
        assert!(!state.visible);
        assert!(cfg.report_text().contains("pinned_mods [clock"));
        // Persist preserves other keys.
        cfg.persist_pinned_mod_state(Some("clock"), false).unwrap();
        let text = fs::read_to_string(rtui.join("settings.json")).unwrap();
        assert!(text.contains("\"theme\": \"ink\""), "{text}");
        let cfg2 = Config::load(&over);
        assert_eq!(
            cfg2.pinned_state.as_ref().unwrap().active.as_deref(),
            Some("clock")
        );
        assert!(!cfg2.pinned_state.as_ref().unwrap().visible);
    }

    #[test]
    fn pinned_prefix_m_and_action_names() {
        // Refs #557: prefix+m toggles first pinned only
        // when pinned configured; remap/hotkeys-off win;
        // keys.json spellings resolve.
        let chord = parse_chord("prefix+m").unwrap();
        let none = Default::default();
        assert_eq!(
            builtin_prefix_action_pinned(&chord, true, &none, true, false),
            Some(Action::PinnedMod)
        );
        assert_eq!(
            builtin_prefix_action_pinned(&chord, true, &none, false, false),
            Some(Action::ModPicker)
        );
        assert_eq!(
            builtin_prefix_action_pinned(&chord, false, &none, true, false),
            None
        );
        assert_eq!(action_for_command("pinned_mod"), Action::PinnedMod);
        assert_eq!(action_for_command("pinned.mod"), Action::PinnedMod);
        assert_eq!(Action::PinnedMod.name(), "pinned_mod");
        assert_eq!(pinned_mod_name("mods/clock/mod.js"), "clock");
        assert_eq!(pinned_mod_name("clock"), "clock");
    }

    #[test]
    fn dir_mods_parse_match_and_prefix_d() {
        // Refs #576: {dir,mod} entries, manifest identity,
        // longest-prefix wins, subdir matches, component
        // boundary, relative/invalid skipped+reported,
        // missing mod reported, dedupe, prefix+d claimed
        // only when configured.
        let rtui = tmp("dirmods");
        write(
            &rtui.join("mods/causal/main.js"),
            "export default v_flex([])",
        );
        write(
            &rtui.join("mods/causal/mod.json"),
            r#"{"place":"right","icon":"G","ascii":"cau","label":"Causal"}"#,
        );
        write(
            &rtui.join("settings.json"),
            r#"{"theme":"ink","dir_mods":[{"dir":"/work","mod":"files"},{"dir":"/work/chip/","mod":"causal"},{"dir":"/work/chip","mod":"causal"},{"dir":"relative/dir","mod":"clock"},{"dir":"/gone","mod":"nope-mod"},42,{"dir":"/x"}]}"#,
        );
        let over = Overrides {
            app_home: Some(tmp("dirmods-app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        let names: Vec<&str> =
            cfg.dir_mods.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["files", "causal", "nope-mod"]);
        assert_eq!(cfg.dir_mods[1].glyph(IconSet::Unicode), "G");
        assert_eq!(cfg.dir_mods[1].glyph(IconSet::Ascii), "cau");
        assert_eq!(cfg.dir_mods[1].display_label(), "Causal");
        assert!(cfg.dir_mods[2].missing());
        assert!(cfg.report.errors.iter()
            .any(|e| e.contains("nope-mod not found")), "{:?}", cfg.report.errors);
        assert!(cfg.report.errors.iter()
            .any(|e| e.contains("relative/dir")), "{:?}", cfg.report.errors);
        assert!(cfg.report.errors.iter()
            .any(|e| e.contains("declared twice")), "{:?}", cfg.report.errors);
        assert!(cfg.report.errors.iter()
            .any(|e| e.contains("entry must be {dir,mod}")), "{:?}", cfg.report.errors);
        assert!(cfg.report_text().contains("dir_mods [/work -> files"));
        // Matching: exact, subdir, longest first,
        // boundary, outside, relative cwd never matches.
        assert_eq!(cfg.dir_mod_matches("/work"), vec![0]);
        assert_eq!(cfg.dir_mod_matches("/work/chip"), vec![1, 0]);
        assert_eq!(cfg.dir_mod_matches("/work/chip/src/deep"), vec![1, 0]);
        assert_eq!(cfg.dir_mod_matches("/work/chip2"), vec![0]);
        assert!(cfg.dir_mod_matches("/tmp").is_empty());
        assert!(cfg.dir_mod_matches("work/chip").is_empty());
        // ~ expands against $HOME; relative refused.
        if let Some(home) = std::env::var_os("HOME")
            .filter(|h| Path::new(h).is_absolute())
        {
            // Expand canonicalizes the existing ancestor
            // (Windows verbatim prefix, macOS /private);
            // expect that canonical identity, not lexical.
            assert_eq!(
                expand_dir_mod_dir("~/work"),
                Some(canonicalize_lenient(&normalize_abs_path(
                    &PathBuf::from(home).join("work")
                )))
            );
        }
        assert_eq!(expand_dir_mod_dir("work"), None);
        assert_eq!(expand_dir_mod_dir(""), None);
        // prefix+d: claimed only with dir_mods, remap and
        // hotkeys-off win, keys.json spellings resolve.
        let chord = parse_chord("prefix+d").unwrap();
        let none = Default::default();
        assert_eq!(
            builtin_prefix_action_pinned(&chord, true, &none, false, true),
            Some(Action::DirMod)
        );
        assert_eq!(
            builtin_prefix_action_pinned(&chord, true, &none, false, false),
            None
        );
        assert_eq!(
            builtin_prefix_action_pinned(&chord, false, &none, false, true),
            None
        );
        assert_eq!(action_for_command("dir_mod"), Action::DirMod);
        assert_eq!(action_for_command("dir.mod"), Action::DirMod);
        assert_eq!(Action::DirMod.name(), "dir_mod");
        // --check key table: claimed with dir_mods,
        // honestly unclaimed without.
        let table = cfg.effective_key_table(&BTreeMap::new(), &[]);
        assert!(table.contains("prefix+d -> dir_mod"), "{table}");
        // Refs #582: project mods on by default, so the
        // table names the conditional claim; off + no
        // dir_mods is honestly unclaimed.
        let plain = Config::default();
        let table = plain.effective_key_table(&BTreeMap::new(), &[]);
        assert!(
            table.contains("prefix+d -> dir_mod (core, only while"),
            "{table}"
        );
        let mut off = Config::default();
        off.project_mods = false;
        let table = off.effective_key_table(&BTreeMap::new(), &[]);
        assert!(table.contains("prefix+d -> unclaimed"), "{table}");
    }

    #[test]
    fn project_mods_discovery_trust_and_refusals_582() {
        // Refs #582: walk-up nearest wins, subdir inherits,
        // manifest data only, trust allow/deny/change/revoke,
        // collision label, symlink escape + bad manifest
        // refused, "project_mods": false disables.
        let base = tmp("project582");
        let rtui = base.join("rtui");
        let app = base.join("work/app");
        write(
            &app.join(".herdr-mods/wave/mod.json"),
            r#"{"place":"right","icon":"W","ascii":"wav","label":"Wave"}"#,
        );
        write(
            &app.join(".herdr-mods/wave/mod.js"),
            "export default v_flex([])",
        );
        write(
            &app.join(".herdr-mods/wave/helper.js"),
            "export const x = 1;",
        );
        write(
            &app.join(".herdr-mods/alpha/mod.json"),
            r#"{"place":"right"}"#,
        );
        write(
            &app.join(".herdr-mods/alpha/mod.js"),
            "export default v_flex([])",
        );
        // Nested project: nearest .herdr-mods wins.
        write(
            &app.join("sub/.herdr-mods/inner/mod.js"),
            "export default v_flex([])",
        );
        let known = vec!["wave".to_string()];
        let found = discover_project_mods(
            &app.join("src/deep"),
            &rtui,
            &known,
        );
        let project = found.project_dir.clone().unwrap();
        assert_eq!(project, std::fs::canonicalize(&app).unwrap());
        let names: Vec<&str> =
            found.mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["alpha", "wave"], "first by name wins");
        let wave = &found.mods[1];
        assert_eq!(wave.display_label(), "Wave (project)");
        assert_eq!(wave.identity(), "wave (project)");
        assert_eq!(wave.glyph(IconSet::Ascii), "wav");
        assert_eq!(wave.trust, ProjectTrust::Untrusted);
        assert!(wave.hash.is_some() && wave.error.is_none());
        let nested =
            discover_project_mods(&app.join("sub/x"), &rtui, &known);
        assert_eq!(nested.mods.len(), 1);
        assert_eq!(nested.mods[0].name, "inner");
        // Allow remembers dir+hash; helper edit re-prompts.
        let hash = wave.hash.clone().unwrap();
        record_project_trust(&rtui, &project, "wave", &hash, true).unwrap();
        let found = discover_project_mods(&app, &rtui, &known);
        assert_eq!(found.mods[1].trust, ProjectTrust::Allowed);
        write(
            &app.join(".herdr-mods/wave/helper.js"),
            "export const x = 2;",
        );
        let found = discover_project_mods(&app, &rtui, &known);
        assert_eq!(found.mods[1].trust, ProjectTrust::Untrusted);
        assert!(found.mods[1].changed);
        // Deny remembered; revoke re-asks.
        let hash = found.mods[1].hash.clone().unwrap();
        record_project_trust(&rtui, &project, "wave", &hash, false).unwrap();
        let found = discover_project_mods(&app, &rtui, &known);
        assert_eq!(found.mods[1].trust, ProjectTrust::Denied);
        assert!(revoke_project_trust(&rtui, &project, "wave").unwrap());
        assert!(!revoke_project_trust(&rtui, &project, "wave").unwrap());
        let found = discover_project_mods(&app, &rtui, &known);
        assert_eq!(found.mods[1].trust, ProjectTrust::Untrusted);
        assert!(!found.mods[1].changed);
        // Bad manifest + symlink escape: refused, named.
        write(&app.join(".herdr-mods/broken/mod.json"), "{nope");
        write(
            &app.join(".herdr-mods/broken/mod.js"),
            "export default v_flex([])",
        );
        #[cfg(unix)]
        {
            let outside = base.join("outside.js");
            write(&outside, "export default v_flex([])");
            std::fs::create_dir_all(app.join(".herdr-mods/escape"))
                .unwrap();
            std::os::unix::fs::symlink(
                &outside,
                app.join(".herdr-mods/escape/mod.js"),
            )
            .unwrap();
        }
        let found = discover_project_mods(&app, &rtui, &known);
        let broken =
            found.mods.iter().find(|m| m.name == "broken").unwrap();
        assert!(
            broken.error.as_deref().unwrap_or("").contains("mod.json"),
            "{:?}",
            broken.error
        );
        #[cfg(unix)]
        {
            let escape =
                found.mods.iter().find(|m| m.name == "escape").unwrap();
            assert!(
                escape
                    .error
                    .as_deref()
                    .unwrap_or("")
                    .contains("escapes the project"),
                "{:?}",
                escape.error
            );
        }
        // -R blockers: escape injection + size caps.
        // Title fallback must not carry raw OSC 52.
        write(
            &app.join(".herdr-mods/pwn/mod.json"),
            "{\"icon\":\"P\",\"title\":\"\\u001b]52;c;SGVsbG8=\\u0007PWNED\"}",
        );
        write(
            &app.join(".herdr-mods/pwn/mod.js"),
            "export default v_flex([])",
        );
        // Oversized sparse blob: refused by metadata cap.
        write(
            &app.join(".herdr-mods/big/mod.js"),
            "export default v_flex([])",
        );
        {
            let blob = app.join(".herdr-mods/big/blob.bin");
            let f = std::fs::File::create(&blob).unwrap();
            f.set_len(256 * 1024 * 1024).unwrap();
        }
        // Oversized manifest: refused by bounded read.
        write(
            &app.join(".herdr-mods/fat/mod.json"),
            &format!("{{\"label\":\"{}\"}}", "x".repeat(128 * 1024)),
        );
        write(
            &app.join(".herdr-mods/fat/mod.js"),
            "export default v_flex([])",
        );
        #[cfg(unix)]
        {
            // ESC in the mod directory name itself.
            let evil = app.join(".herdr-mods/\u{1b}]52;c;SGVsbG8=\u{7}evil");
            write(&evil.join("mod.js"), "export default v_flex([])");
        }
        let found = discover_project_mods(&app, &rtui, &known);
        let pwn = found.mods.iter().find(|m| m.name == "pwn").unwrap();
        assert!(
            !pwn.display_label().chars().any(char::is_control),
            "title fallback leaked controls: {:?}",
            pwn.display_label()
        );
        assert_eq!(pwn.display_label(), "pwn");
        let big = found.mods.iter().find(|m| m.name == "big").unwrap();
        assert!(
            big.error.as_deref().unwrap_or("").contains("refused"),
            "{:?}",
            big.error
        );
        assert!(big.hash.is_none());
        let fat = found.mods.iter().find(|m| m.name == "fat").unwrap();
        assert!(
            fat.error.as_deref().unwrap_or("").contains("mod.json over"),
            "{:?}",
            fat.error
        );
        #[cfg(unix)]
        {
            let evil = found
                .mods
                .iter()
                .find(|m| m.name.ends_with("evil"))
                .unwrap();
            assert!(
                !evil.name.chars().any(char::is_control),
                "dir name leaked controls: {:?}",
                evil.name
            );
            assert!(
                evil.error
                    .as_deref()
                    .unwrap_or("")
                    .contains("control characters"),
                "{:?}",
                evil.error
            );
            assert!(evil.entry.is_none() && evil.hash.is_none());
        }
        // --check report carries no raw escapes at all.
        let cfg = Config::load(&Overrides {
            app_home: Some(base.join("app-home")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        let report = cfg.project_mods_report(&app);
        assert!(
            !report.chars().any(|c| c.is_control() && c != '\n'),
            "report leaked controls"
        );
        #[cfg(unix)]
        {
            // FIFO manifest + symlink-to-FIFO manifest +
            // symlink-to-FIFO helper: discovery must
            // refuse, never hang before trust (-R).
            let fifo = app.join("fifo-target");
            assert!(std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success());
            let piped = app.join(".herdr-mods/piped");
            std::fs::create_dir_all(&piped).unwrap();
            assert!(std::process::Command::new("mkfifo")
                .arg(piped.join("mod.json"))
                .status()
                .unwrap()
                .success());
            write(&piped.join("mod.js"), "export default v_flex([])");
            let linked = app.join(".herdr-mods/linked");
            std::fs::create_dir_all(&linked).unwrap();
            std::os::unix::fs::symlink(&fifo, linked.join("mod.json"))
                .unwrap();
            write(&linked.join("mod.js"), "export default v_flex([])");
            let helper = app.join(".herdr-mods/helperfifo");
            std::fs::create_dir_all(&helper).unwrap();
            write(&helper.join("mod.js"), "export default v_flex([])");
            std::os::unix::fs::symlink(&fifo, helper.join("pipe.js"))
                .unwrap();
            let found = discover_project_mods(&app, &rtui, &known);
            for name in ["piped", "linked"] {
                let m = found.mods.iter().find(|m| m.name == name).unwrap();
                assert!(
                    m.error
                        .as_deref()
                        .unwrap_or("")
                        .contains("not a regular file"),
                    "{name}: {:?}",
                    m.error
                );
            }
            let m = found
                .mods
                .iter()
                .find(|m| m.name == "helperfifo")
                .unwrap();
            assert!(
                m.error
                    .as_deref()
                    .unwrap_or("")
                    .contains("not a regular file"),
                "helperfifo: {:?}",
                m.error
            );
            assert!(m.hash.is_none());
        }
        // Settings opt-out + --check report.
        write(
            &rtui.join("settings.json"),
            r#"{"project_mods":false}"#,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(base.join("app-home")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert!(!cfg.project_mods);
        assert!(cfg.project_mods_for(&app.display().to_string()).mods.is_empty());
        assert!(cfg.project_mods_report(&app).contains("disabled"));
        write(&rtui.join("settings.json"), r#"{"project_mods":"no"}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(base.join("app-home")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert!(cfg.project_mods);
        assert!(cfg
            .report
            .errors
            .iter()
            .any(|e| e.contains("project_mods must be a boolean")));
        let report = cfg.project_mods_report(&app.join("src"));
        assert!(report.contains("project mods:"), "{report}");
        assert!(report.contains("trust=untrusted"), "{report}");
    }

    #[test]
    fn project_mod_primary_flag_598() {
        // Refs #598: "primary": true wins the badge over
        // name order; no primary = first by name; several
        // primaries = first by name among them + --check
        // names the conflict; non-boolean primary is
        // ignored (mod still loads); a refused/denied
        // primary keeps the badge (no fall-through); a
        // broken manifest cannot claim primary.
        let base = tmp("project598");
        let rtui = base.join("rtui");
        let app = base.join("work/app");
        let write_mod = |name: &str, manifest: Option<&str>| {
            if let Some(m) = manifest {
                write(&app.join(format!(".herdr-mods/{name}/mod.json")), m);
            }
            write(
                &app.join(format!(".herdr-mods/{name}/mod.js")),
                "export default v_flex([])",
            );
        };
        write_mod("alpha", Some(r#"{"place":"right"}"#));
        write_mod("wave", Some(r#"{"place":"right","primary":true}"#));
        write_mod("zeta", Some(r#"{"primary":"yes"}"#));
        let names = |found: &ProjectDiscovery| -> Vec<String> {
            found.mods.iter().map(|m| m.name.clone()).collect()
        };
        // Primary beats name; "yes" ignored, zeta loads.
        let found = discover_project_mods(&app, &rtui, &[]);
        assert_eq!(names(&found), ["wave", "alpha", "zeta"]);
        assert!(found.mods[0].primary && found.mods[0].error.is_none());
        assert!(!found.mods[2].primary && found.mods[2].error.is_none());
        // Denied primary stays first (badge quiet, no
        // fall-through to alpha).
        let project = found.project_dir.clone().unwrap();
        let hash = found.mods[0].hash.clone().unwrap();
        record_project_trust(&rtui, &project, "wave", &hash, false)
            .unwrap();
        let found = discover_project_mods(&app, &rtui, &[]);
        assert_eq!(names(&found)[0], "wave");
        assert_eq!(found.mods[0].trust, ProjectTrust::Denied);
        revoke_project_trust(&rtui, &project, "wave").unwrap();
        // Multiple primaries: first by name among them,
        // --check names the conflict + winner.
        write_mod("beta", Some(r#"{"primary":true}"#));
        let found = discover_project_mods(&app, &rtui, &[]);
        assert_eq!(names(&found), ["beta", "wave", "alpha", "zeta"]);
        let cfg = Config::load(&Overrides {
            app_home: Some(base.join("app-home")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        let report = cfg.project_mods_report(&app);
        assert!(
            report.contains(
                "primary conflict: beta, wave all declare"
            ) && report.contains("beta wins the badge"),
            "{report}"
        );
        assert!(report.contains("beta trust=untrusted primary"), "{report}");
        // Refused primary (symlink escape after a readable
        // manifest) keeps the badge slot with its error.
        #[cfg(unix)]
        {
            write_mod("aaa-escape", Some(r#"{"primary":true}"#));
            let outside = base.join("outside.js");
            write(&outside, "export default v_flex([])");
            let entry = app.join(".herdr-mods/aaa-escape/mod.js");
            std::fs::remove_file(&entry).unwrap();
            std::os::unix::fs::symlink(&outside, &entry).unwrap();
            let found = discover_project_mods(&app, &rtui, &[]);
            assert_eq!(names(&found)[0], "aaa-escape");
            assert!(found.mods[0].primary);
            assert!(
                found.mods[0]
                    .error
                    .as_deref()
                    .unwrap_or("")
                    .contains("escapes the project"),
                "{:?}",
                found.mods[0].error
            );
        }
        // Broken manifest: primary unreadable, cannot
        // claim the badge; --check says the error plainly.
        write_mod("aaa-broken", Some("{nope"));
        let found = discover_project_mods(&app, &rtui, &[]);
        let broken =
            found.mods.iter().find(|m| m.name == "aaa-broken").unwrap();
        assert!(!broken.primary);
        assert!(
            broken.error.as_deref().unwrap_or("").contains("mod.json"),
            "{:?}",
            broken.error
        );
        assert_ne!(names(&found)[0], "aaa-broken");
        // No primary anywhere: first by name, unchanged.
        let plain = base.join("plain/app");
        for name in ["wave", "alpha"] {
            write(
                &plain.join(format!(".herdr-mods/{name}/mod.js")),
                "export default v_flex([])",
            );
        }
        let found = discover_project_mods(&plain, &rtui, &[]);
        assert_eq!(names(&found), ["alpha", "wave"]);
        assert!(found.mods.iter().all(|m| !m.primary));
    }

    #[test]
    fn chord_spellings() {
        assert_eq!(parse_chord("ctrl-shift-p").unwrap().key, "p");
        assert!(parse_chord("ctrl-shift-p").unwrap().ctrl);
        let legacy = parse_chord("prefix+shift+n").unwrap();
        assert!(legacy.prefix && legacy.shift && legacy.key == "n");
        // #83: shifted glyphs normalize to base+shift, describe
        // back as the glyph; uppercase letters imply shift.
        let q = parse_chord("prefix+?").unwrap();
        assert!(q.shift && q.key == "/", "{q:?}");
        assert_eq!(q.describe(), "prefix+?");
        assert_eq!(parse_chord("prefix+shift-/").unwrap(), q);
        assert_eq!(parse_chord("}").unwrap(), parse_chord("shift-]").unwrap());
        assert_ne!(parse_chord("}").unwrap(), parse_chord("]").unwrap());
        assert_eq!(parse_chord("Q").unwrap(), parse_chord("shift-q").unwrap());
        assert_eq!(parse_chord("alt-J").unwrap(), parse_chord("alt-shift-j").unwrap());
        assert_eq!(parse_chord("prefix+N").unwrap(), legacy);
        assert_eq!(parse_chord("prefix+minus").unwrap().key, "-");
        assert_eq!(parse_chord("ctrl+b").unwrap(), parse_chord("ctrl-b").unwrap());
        assert_eq!(parse_chord("alt-j").unwrap().key, "j");
        assert!(parse_chord("hyper-x").is_err());
        assert!(parse_chord("").is_err());
    }

    #[test]
    fn precedence_and_report() {
        let app = tmp("app");
        let rtui = tmp("rtui");
        // #132 part 2: app settings/keys are import-only — never
        // layered; font/bogus/palette fixtures live in rtui home.
        write(&app.join("settings.json"), r##"{"theme":"ink","colors":{"accent":"#111111"},"sidebar_width":30,"session":"app"}"##);
        write(&rtui.join("settings.json"), r##"{"theme":"moss","font":"JetBrains Mono","bogus_key":1,"colors":{"accent":"#222222"},"sidebar_width":24,"session":"work"}"##);
        write(&app.join("keys.json"), r#"{"global":{"alt-down":"agent.next","alt-up":"agent.next"}}"#);
        write(&rtui.join("keys.json"), r#"{"global":{"alt-down":"agent.prev","ctrl-shift-p":"app.palette"}}"#);
        write(&rtui.join("mods/panel/main.js"), "export default v_flex([])");
        write(&rtui.join("mods/panel/mod.json"), r#"{"place":"right","size":320,"focusable":true}"#);
        // #132: an app-home-only mod is import-only — never
        // discovered or auto-run.
        write(&app.join("mods/app-only/main.js"), "export default v_flex([])");
        let over = Overrides { app_home: Some(app), rtui_home: Some(rtui), ..Default::default() };
        let cfg = Config::load(&over);
        assert_eq!(cfg.palette.name, "moss", "#132: rtui settings only; app settings ignored");
        assert_eq!(cfg.palette.accent, "#222222");
        assert_eq!(cfg.sidebar_width, 24);
        assert_eq!(cfg.session.as_deref(), Some("work"));
        assert!(cfg.report.recognized.contains(&"font".to_string()));
        assert!(cfg.report.unknown.contains(&"bogus_key".to_string()));
        assert_eq!(
            cfg.lookup_binding(&parse_chord("alt-down").unwrap(), false, None, None),
            Some(Action::SelectPrev),
            "#132: rtui keys only; app keys ignored"
        );
        assert!(cfg.report.bindings_ignored.iter().any(|b| b.contains("app.palette")));
        // #83: unsupported still binds, so the key is consumed
        // (reported unsupported) instead of falling through.
        assert_eq!(
            cfg.lookup_binding(&parse_chord("ctrl-shift-p").unwrap(), false, None, None),
            Some(Action::Unsupported("app.palette".into()))
        );
        assert_eq!(cfg.mods.len(), 1);
        assert!(
            cfg.mods.iter().all(|m| m.name != "app-only"),
            "#132: app-home mods are import-only, never discovered"
        );
        assert!(cfg.mods[0].focusable);
        assert!(cfg.default_mod.as_ref().unwrap().ends_with("mods/panel/main.js"));
        assert_eq!(cfg.lookup_binding(&parse_chord("alt-up").unwrap(), false, None, None), None);
        let importable: Vec<_> = cfg
            .report
            .sources
            .iter()
            .filter(|s| s.starts_with("importable (not read):"))
            .collect();
        assert_eq!(importable.len(), 2, "{importable:?}");
        assert!(importable.iter().any(|s| s.contains("settings.json")));
        assert!(importable.iter().any(|s| s.contains("keys.json")));
        assert!(cfg.report_text().contains("config: importable (not read):"));
        // CLI beats config.
        let over = Overrides { theme: Some("paper".into()), ..over };
        assert_eq!(Config::load(&over).palette.name, "paper");
    }

    #[test]
    fn border_style_config_cli_and_focus_color() {
        let app = tmp("border-app");
        let rtui = tmp("border-rtui");
        write(
            &rtui.join("settings.json"),
            r##"{"border_style":"heavy","colors":{"border":"#101010","accent":"#202020"}}"##,
        );
        let over = Overrides { app_home: Some(app.clone()), rtui_home: Some(rtui.clone()), ..Default::default() };
        let cfg = Config::load(&over);
        assert_eq!(cfg.border_style, BorderStyle::Heavy);
        assert_eq!(cfg.palette.border, "#101010");
        assert_eq!(cfg.palette.focus, "#202020", "focus follows accent");
        assert!(cfg.report.applied.iter().any(|a| a.contains("border_style=heavy")));
        // Explicit border_focus beats accent; CLI beats settings.
        write(
            &rtui.join("settings.json"),
            r##"{"border_style":"double","colors":{"accent":"#202020","border_focus":"#303030"}}"##,
        );
        let over = Overrides { border_style: Some("plain".into()), ..over };
        let cfg = Config::load(&over);
        assert_eq!(cfg.border_style, BorderStyle::Plain, "CLI wins");
        assert_eq!(cfg.palette.focus, "#303030");
        // Invalid: reported, falls back to rounded, never fatal.
        write(&rtui.join("settings.json"), r#"{"border_style":"wavy"}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert_eq!(cfg.border_style, BorderStyle::Rounded);
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("border_style")),
            "{:?}",
            cfg.report.errors
        );
        // Default with no config at all.
        assert_eq!(Config::default().border_style, BorderStyle::Rounded);
    }

    #[test]
    fn invalid_colors_reported_and_ignored_84() {
        // #84: "#12345é" passed --check and panicked the
        // snapshot; "red" was silently accepted. Now both
        // are config errors (--check fails), palette keeps
        // the previous value, TUI never crashes.
        let app = tmp("color-app");
        let rtui = tmp("color-rtui");
        let default_accent = Config::default().palette.accent;
        for bad in [
            r##"{"colors":{"accent":"#12345é"}}"##,
            r#"{"colors":{"accent":"red"}}"#,
            r##"{"colors":{"accent":"#12345"}}"##,
            r##"{"colors":{"accent":"#1234567"}}"##,
            r##"{"colors":{"accent":"123456"}}"##,
            r#"{"colors":{"accent":123456}}"#,
        ] {
            write(&rtui.join("settings.json"), bad);
            let cfg = Config::load(&Overrides {
                app_home: Some(app.clone()),
                rtui_home: Some(rtui.clone()),
                ..Default::default()
            });
            assert_eq!(cfg.palette.accent, default_accent, "{bad}");
            assert_eq!(cfg.palette.focus, default_accent, "{bad}");
            assert!(
                cfg.report.errors.iter().any(|e| e.contains("colors.accent")),
                "{bad}: {:?}",
                cfg.report.errors
            );
        }
        // Valid color still applies; invalid border_focus
        // does not block the accent->focus cascade.
        write(
            &rtui.join("settings.json"),
            r##"{"colors":{"accent":"#202020","border_focus":"red"}}"##,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert_eq!(cfg.palette.accent, "#202020");
        assert_eq!(cfg.palette.focus, "#202020");
        assert!(cfg.report.errors.iter().any(|e| e.contains("colors.border_focus")));
        // Invalid theme-file colors: reported, palette kept.
        write(
            &rtui.join("themes/bad.json"),
            r##"{"background":"#12345é","foreground":"#eeeeee"}"##,
        );
        write(&rtui.join("settings.json"), r#"{"theme":"bad"}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert_eq!(cfg.palette.name, "graphite");
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("#rrggbb")),
            "{:?}",
            cfg.report.errors
        );
        assert!(valid_hex_color("#39ff14"));
        assert!(!valid_hex_color("#12345é"));
        assert!(!valid_hex_color("red"));
    }

    #[test]
    fn padding_config_cli_and_default() {
        // Tight default: 0 padding, narrower sidebar.
        assert_eq!(Config::default().padding, 0);
        assert_eq!(Config::default().sidebar_width, 17);
        assert_eq!(Config::default().main_split, 0, "no mod pane by default (#195)");
        let app = tmp("pad-app");
        let rtui = tmp("pad-rtui");
        write(&rtui.join("settings.json"), r#"{"padding":1}"#);
        let over = Overrides { app_home: Some(app.clone()), rtui_home: Some(rtui.clone()), ..Default::default() };
        let cfg = Config::load(&over);
        assert_eq!(cfg.padding, 1);
        assert!(cfg.report.applied.iter().any(|a| a.contains("padding=1")));
        assert!(!cfg.report.unknown.contains(&"padding".to_string()));
        // CLI wins.
        let over = Overrides { padding: Some("2".into()), ..over };
        assert_eq!(Config::load(&over).padding, 2);
        // Invalid (out of range / non-number): reported, falls back to 0.
        for bad in [r#"{"padding":3}"#, r#"{"padding":"wide"}"#] {
            write(&rtui.join("settings.json"), bad);
            let cfg = Config::load(&Overrides {
                app_home: Some(app.clone()),
                rtui_home: Some(rtui.clone()),
                ..Default::default()
            });
            assert_eq!(cfg.padding, 0, "{bad}");
            assert!(
                cfg.report.errors.iter().any(|e| e.contains("padding")),
                "{bad}: {:?}",
                cfg.report.errors
            );
        }
    }

    #[test]
    fn show_bars_config_cli_and_default() {
        // Zellij-style chrome on by default.
        assert!(Config::default().show_tab_bar);
        assert!(Config::default().show_status_bar);
        assert!(Config::default().sidebar_visible);
        let app = tmp("bars-app");
        let rtui = tmp("bars-rtui");
        write(
            &rtui.join("settings.json"),
            r#"{"show_tab_bar":false,"show_status_bar":false,"show_sidebar":false}"#,
        );
        let over = Overrides { app_home: Some(app.clone()), rtui_home: Some(rtui.clone()), ..Default::default() };
        let cfg = Config::load(&over);
        assert!(!cfg.show_tab_bar && !cfg.show_status_bar && !cfg.sidebar_visible);
        assert!(cfg.report.applied.iter().any(|a| a.contains("show_tab_bar=false")), "{:?}", cfg.report.applied);
        assert!(cfg.report.applied.iter().any(|a| a.contains("show_status_bar=false")));
        assert!(cfg.report.applied.iter().any(|a| a.contains("show_sidebar=false")));
        assert!(!cfg.report.unknown.contains(&"show_tab_bar".to_string()));
        assert!(!cfg.report.unknown.contains(&"show_status_bar".to_string()));
        assert!(!cfg.report.unknown.contains(&"show_sidebar".to_string()));
        // CLI wins over settings.
        let over = Overrides { show_tab_bar: Some(true), show_sidebar: Some(true), ..over };
        let cfg = Config::load(&over);
        assert!(cfg.show_tab_bar && !cfg.show_status_bar && cfg.sidebar_visible);
        // Non-boolean: reported, falls back to true.
        write(&rtui.join("settings.json"), r#"{"show_tab_bar":"yes"}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert!(cfg.show_tab_bar);
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("show_tab_bar")),
            "{:?}",
            cfg.report.errors
        );
    }

    #[test]
    fn motion_config_default_off_and_fallback() {
        // refs #450
        assert!(Config::default().motion);
        let rtui = tmp("motion-rtui");
        write(&rtui.join("settings.json"), r#"{"motion":false}"#);
        let cfg = Config::load(&Overrides {
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert!(!cfg.motion);
        assert!(!cfg.report.unknown.contains(&"motion".to_string()));
        write(&rtui.join("settings.json"), r#"{"motion":"off"}"#);
        let cfg = Config::load(&Overrides {
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert!(cfg.motion, "non-boolean falls back to true");
        assert!(cfg.report.errors.iter().any(|e| e.contains("motion")));
    }

    #[test]
    fn icons_config_settings_cli_and_fallback() {
        assert_eq!(Config::default().icons, IconSet::Unicode);
        let app = tmp("icons-app");
        let rtui = tmp("icons-rtui");
        write(&rtui.join("settings.json"), r#"{"icons":"ascii"}"#);
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert_eq!(cfg.icons, IconSet::Ascii);
        assert!(cfg.report.applied.iter().any(|a| a.contains("icons=ascii")));
        assert!(!cfg.report.unknown.contains(&"icons".to_string()));
        // CLI wins over settings.
        let cfg = Config::load(&Overrides {
            icons: Some("unicode".into()),
            ..over.clone()
        });
        assert_eq!(cfg.icons, IconSet::Unicode);
        // Invalid: reported, falls back to unicode.
        write(&rtui.join("settings.json"), r#"{"icons":"nerd"}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.icons, IconSet::Unicode);
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("icons")),
            "{:?}",
            cfg.report.errors
        );
        // Non-string: same fallback.
        write(&rtui.join("settings.json"), r#"{"icons":3}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.icons, IconSet::Unicode);
        assert!(cfg.report.errors.iter().any(|e| e.contains("icons")));
    }

    #[test]
    fn known_agents_config_533() {
        assert!(Config::default().known_agents.is_empty());
        let app = tmp("knownagents-app");
        let rtui = tmp("knownagents-rtui");
        write(&rtui.join("settings.json"),
            r#"{"knownAgents":["MyHelper","/opt/bin/Helper-Two","myhelper",3]}"#);
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert_eq!(cfg.known_agents, vec!["myhelper", "helper-two"]);
        assert!(!cfg.report.unknown.contains(&"knownAgents".to_string()));
        assert!(cfg.report.errors.iter().any(|e| e.contains("knownAgents")));
    }

    #[test]
    fn debug_overlay_config_and_chord() {
        // #470: off by default, settings starts it on,
        // prefix+shift+d toggles, remap/disable honoured.
        assert!(!Config::default().debug_overlay);
        let app = tmp("dbgoverlay-app");
        let rtui = tmp("dbgoverlay-rtui");
        write(&rtui.join("settings.json"), r#"{"debug_overlay":true}"#);
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert!(cfg.debug_overlay);
        assert!(!cfg.report.unknown.contains(&"debug_overlay".to_string()));
        assert!(cfg.report_text().contains("debug_overlay true"));
        write(&rtui.join("settings.json"), r#"{"debug_overlay":"on"}"#);
        let cfg = Config::load(&over);
        assert!(!cfg.debug_overlay);
        assert!(cfg.report.errors.iter().any(|e| e.contains("debug_overlay")));
        // Chord + action names.
        let none = std::collections::BTreeMap::new();
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+shift+d").unwrap(), true, &none),
            Some(Action::DebugToggle)
        );
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+d").unwrap(), true, &none),
            None,
            "plain prefix+d stays unclaimed"
        );
        assert_eq!(Action::DebugToggle.name(), "debug_overlay");
        assert_eq!(action_for_command("debug_overlay"), Action::DebugToggle);
        assert_eq!(action_for_command("debug.toggle"), Action::DebugToggle);
        // Modal actions (refs #525): bindable names +
        // aliases; space_new meaning unchanged.
        assert_eq!(Action::ModeType.name(), "mode_type");
        assert_eq!(Action::ModeCommand.name(), "mode_command");
        assert_eq!(action_for_command("mode_type"), Action::ModeType);
        assert_eq!(action_for_command("mode.type"), Action::ModeType);
        assert_eq!(action_for_command("mode_command"), Action::ModeCommand);
        assert_eq!(action_for_command("mode.command"), Action::ModeCommand);
        assert_eq!(action_for_command("space_new"), Action::SpaceNew);
        assert_eq!(Config::default().start_mode, StartMode::Command);
        // Remap away + disable.
        let mut remap = std::collections::BTreeMap::new();
        remap.insert("prefix+shift+d".to_string(), "refresh".to_string());
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+shift+d").unwrap(), true, &remap),
            Some(Action::Refresh)
        );
        remap.insert("prefix+shift+d".to_string(), String::new());
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+shift+d").unwrap(), true, &remap),
            None
        );
        assert!(CORE_PREFIX_SPECS.contains(&"prefix+shift+d"));
    }

    #[test]
    fn space_fold_config_settings_and_fallback() {
        assert_eq!(Config::default().space_fold, SpaceFold::Manual);
        let app = tmp("spacefold-app");
        let rtui = tmp("spacefold-rtui");
        write(&rtui.join("settings.json"), r#"{"space_fold":"accordion"}"#);
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert_eq!(cfg.space_fold, SpaceFold::Accordion);
        assert!(cfg.report.applied.iter().any(|a| a.contains("space_fold=accordion")));
        assert!(!cfg.report.unknown.contains(&"space_fold".to_string()));
        assert!(cfg.report_text().contains("space_fold accordion"));
        // Invalid: reported, falls back to manual.
        write(&rtui.join("settings.json"), r#"{"space_fold":"auto"}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.space_fold, SpaceFold::Manual);
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("space_fold")),
            "{:?}",
            cfg.report.errors
        );
        // Non-string: same fallback.
        write(&rtui.join("settings.json"), r#"{"space_fold":true}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.space_fold, SpaceFold::Manual);
        assert!(cfg.report.errors.iter().any(|e| e.contains("space_fold")));
    }

    #[test]
    fn sidebar_idle_panes_config_settings_and_fallback() {
        // #768: default collapse; show applied+reported;
        // invalid/non-string fall back to collapse.
        assert_eq!(
            Config::default().sidebar_idle_panes,
            SidebarIdlePanes::Collapse
        );
        let app = tmp("idlepanes-app");
        let rtui = tmp("idlepanes-rtui");
        write(
            &rtui.join("settings.json"),
            r#"{"sidebar_idle_panes":"show"}"#,
        );
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert_eq!(cfg.sidebar_idle_panes, SidebarIdlePanes::Show);
        assert!(cfg
            .report
            .applied
            .iter()
            .any(|a| a.contains("sidebar_idle_panes=show")));
        assert!(!cfg
            .report
            .unknown
            .contains(&"sidebar_idle_panes".to_string()));
        assert!(cfg
            .report_text()
            .contains("sidebar_idle_panes show"));
        write(
            &rtui.join("settings.json"),
            r#"{"sidebar_idle_panes":"hide"}"#,
        );
        let cfg = Config::load(&over);
        assert_eq!(
            cfg.sidebar_idle_panes,
            SidebarIdlePanes::Collapse
        );
        assert!(cfg
            .report
            .errors
            .iter()
            .any(|e| e.contains("sidebar_idle_panes")));
        write(
            &rtui.join("settings.json"),
            r#"{"sidebar_idle_panes":true}"#,
        );
        let cfg = Config::load(&over);
        assert_eq!(
            cfg.sidebar_idle_panes,
            SidebarIdlePanes::Collapse
        );
        assert!(cfg
            .report
            .errors
            .iter()
            .any(|e| e.contains("sidebar_idle_panes")));
    }

    #[test]
    fn paint_graphics_config_settings_and_fallback() {
        // #513: default auto; kitty/braille applied+reported;
        // invalid/non-string fall back to auto.
        assert_eq!(Config::default().paint_graphics, PaintGraphics::Auto);
        assert!(PaintGraphics::Auto.canvas_kitty(true, true));
        assert!(!PaintGraphics::Auto.canvas_kitty(false, true));
        assert!(PaintGraphics::Kitty.canvas_kitty(false, true));
        assert!(!PaintGraphics::Kitty.canvas_kitty(true, false), "no probe, no pixels");
        assert!(!PaintGraphics::Braille.canvas_kitty(true, true));
        let app = tmp("paintgfx-app");
        let rtui = tmp("paintgfx-rtui");
        write(&rtui.join("settings.json"), r#"{"paint_graphics":"braille"}"#);
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert_eq!(cfg.paint_graphics, PaintGraphics::Braille);
        assert!(cfg.report.applied.iter().any(|a| a.contains("paint_graphics=braille")));
        assert!(!cfg.report.unknown.contains(&"paint_graphics".to_string()));
        assert!(cfg.report_text().contains("paint_graphics braille"));
        write(&rtui.join("settings.json"), r#"{"paint_graphics":"sixel"}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.paint_graphics, PaintGraphics::Auto);
        assert!(cfg.report.errors.iter().any(|e| e.contains("paint_graphics")));
        write(&rtui.join("settings.json"), r#"{"paint_graphics":true}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.paint_graphics, PaintGraphics::Auto);
        assert!(cfg.report.errors.iter().any(|e| e.contains("paint_graphics")));
    }

    #[test]
    fn stack_default_config_opt_out_and_fallback() {
        // #427: stack on by default, settings opt-out.
        assert!(Config::default().stack_default);
        let app = tmp("stackdefault-app");
        let rtui = tmp("stackdefault-rtui");
        write(&rtui.join("settings.json"), r#"{"stack_default":false}"#);
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert!(!cfg.stack_default);
        assert!(!cfg.report.unknown.contains(&"stack_default".to_string()));
        assert!(cfg.report_text().contains("stack_default false"));
        // Invalid: reported, falls back to true.
        write(&rtui.join("settings.json"), r#"{"stack_default":"off"}"#);
        let cfg = Config::load(&over);
        assert!(cfg.stack_default);
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("stack_default")),
            "{:?}",
            cfg.report.errors
        );
    }

    #[test]
    fn click_bar_config_settings_cli_and_fallback() {
        // #301: default full; settings compact applied and
        // reported; CLI wins; invalid/non-string fall back.
        assert_eq!(Config::default().click_bar, ClickBar::Full);
        let app = tmp("clickbar-app");
        let rtui = tmp("clickbar-rtui");
        write(&rtui.join("settings.json"), r#"{"click_bar":"compact"}"#);
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert_eq!(cfg.click_bar, ClickBar::Compact);
        assert!(cfg.report.applied.iter().any(|a| a.contains("click_bar=compact")));
        assert!(!cfg.report.unknown.contains(&"click_bar".to_string()));
        assert!(cfg.report_text().contains("click_bar compact"));
        // CLI wins over settings.
        let cfg = Config::load(&Overrides {
            click_bar: Some("off".into()),
            ..over.clone()
        });
        assert_eq!(cfg.click_bar, ClickBar::Off);
        assert!(cfg.report.applied.iter().any(|a| a.contains("click_bar=off (cli)")));
        // Invalid: reported, falls back to full.
        write(&rtui.join("settings.json"), r#"{"click_bar":"wide"}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.click_bar, ClickBar::Full);
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("click_bar")),
            "{:?}",
            cfg.report.errors
        );
        // Non-string: same fallback.
        write(&rtui.join("settings.json"), r#"{"click_bar":true}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.click_bar, ClickBar::Full);
        assert!(cfg.report.errors.iter().any(|e| e.contains("click_bar")));
    }

    #[test]
    fn menu_close_actions_and_builtin_prefix_301() {
        // #301 M1 chrome actions: command spellings + names;
        // existing close_tab mapping is unchanged.
        assert_eq!(action_for_command("menu"), Action::Menu);
        assert_eq!(action_for_command("app.menu"), Action::Menu);
        assert_eq!(action_for_command("close_tab_only"), Action::CloseTabOnly);
        assert_eq!(action_for_command("tab.close_only"), Action::CloseTabOnly);
        assert_eq!(action_for_command("close_mod"), Action::CloseMod);
        assert_eq!(action_for_command("mod.close"), Action::CloseMod);
        assert_eq!(action_for_command("close_tab"), Action::CloseTab);
        assert_eq!(action_for_command("tab.close"), Action::CloseTab);
        assert_eq!(action_for_command("close_pane"), Action::CloseTab);
        assert_eq!(Action::Menu.name(), "menu");
        assert_eq!(Action::CloseTabOnly.name(), "close_tab_only");
        assert_eq!(Action::CloseMod.name(), "close_mod");
        // Built-in prefix+= (no shift) opens the menu;
        // prefix++ (shift+=) is not claimed.
        let none = BTreeMap::new();
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+=").unwrap(), true, &none),
            Some(Action::Menu)
        );
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+shift+=").unwrap(), true, &none),
            None
        );
    }

    #[test]
    fn agent_colors_config_592() {
        assert!(Config::default().agent_colors.is_empty());
        let app = tmp("agentcolors-app");
        let rtui = tmp("agentcolors-rtui");
        write(
            &rtui.join("settings.json"),
            r##"{"agent_colors":{"Claude":"Violet","codex":"#123456","bad":"amber","worse":3}}"##,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert_eq!(cfg.agent_colors.get("claude").map(String::as_str), Some("violet"));
        assert_eq!(cfg.agent_colors.get("codex").map(String::as_str), Some("#123456"));
        assert!(!cfg.agent_colors.contains_key("bad"), "reserved hue name skipped");
        assert!(!cfg.agent_colors.contains_key("worse"));
        assert!(cfg.report.errors.iter().any(|e| e.contains("agent_colors")));
        assert!(!cfg.report.unknown.contains(&"agent_colors".to_string()));
        write(&rtui.join("settings.json"), r#"{"agent_colors":"violet"}"#);
        let cfg = Config::load(&Overrides {
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert!(cfg.agent_colors.is_empty());
        assert!(cfg.report.errors.iter().any(|e| e.contains("agent_colors")));
    }

    #[test]
    fn space_color_config_override_and_off() {
        assert!(Config::default().space_color);
        let app = tmp("spacecolor-app");
        let rtui = tmp("spacecolor-rtui");
        write(
            &rtui.join("settings.json"),
            r##"{"space_color":"off","space_colors":{"api":"#ff8800","bad":"red"}}"##,
        );
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&over);
        assert!(!cfg.space_color);
        assert_eq!(cfg.space_colors.get("api").map(String::as_str), Some("#ff8800"));
        assert!(!cfg.space_colors.contains_key("bad"), "invalid hex skipped");
        assert!(cfg.report.errors.iter().any(|e| e.contains("space_colors")));
        assert!(!cfg.report.unknown.contains(&"space_color".to_string()));
        assert!(!cfg.report.unknown.contains(&"space_colors".to_string()));
        // CLI wins; invalid falls back to auto with error.
        let cfg = Config::load(&Overrides {
            space_color: Some("auto".into()),
            ..over.clone()
        });
        assert!(cfg.space_color);
        write(&rtui.join("settings.json"), r#"{"space_color":"rainbow"}"#);
        let cfg = Config::load(&over);
        assert!(cfg.space_color);
        assert!(cfg.report.errors.iter().any(|e| e.contains("space_color")));
    }

    #[test]
    fn malformed_config_falls_back() {
        let app = tmp("bad-app");
        let rtui = tmp("bad-rtui");
        write(&rtui.join("settings.json"), "{not json");
        write(&rtui.join("keys.json"), "[1,2]");
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert_eq!(cfg.palette.name, "graphite");
        assert_eq!(cfg.report.errors.len(), 2, "{:?}", cfg.report.errors);
    }

    #[test]
    fn theme_file_and_colors() {
        let app = tmp("theme-app");
        let rtui = tmp("theme-rtui");
        write(
            &rtui.join("themes/custom.json"),
            r##"{"background":"#101010","foreground":"#eeeeee","selection":"#333333","ansi":["#000000","#111111","#222222","#333333","#445566","#555555","#666666","#777777","#888888","#999999","#aaaaaa","#bbbbbb","#cccccc","#dddddd","#eeeeee","#ffffff"],"colors":{"accent":"#ff8800"}}"##,
        );
        write(&rtui.join("settings.json"), r#"{"theme":{"light":"paper","dark":"custom"},"appearance":"dark"}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert_eq!(cfg.palette.name, "custom");
        assert_eq!(cfg.palette.background, "#101010");
        assert_eq!(cfg.palette.accent, "#ff8800");
    }

    #[test]
    fn mod_hotkey_resolution() {
        let mut cfg = Config::default();
        cfg.key_bindings.push(KeyBinding {
            scope: KeyScope::Global,
            chord: parse_chord("prefix+q").unwrap(),
            action: Action::Refresh,
            raw: "refresh".into(),
        });
        cfg.hotkey_remap.insert("prefix+n".into(), "refresh".into());
        cfg.hotkey_remap.insert("prefix+p".into(), String::new());
        let (bound, notes) = cfg.resolve_mod_hotkeys(&[
            ("prefix+q".into(), "quit".into()),
            ("prefix+n".into(), "select_next".into()),
            ("prefix+p".into(), "select_prev".into()),
            ("prefix+n".into(), "select_next".into()),
            ("bogus-key".into(), "quit".into()),
        ]);
        // #163: prefix+n remapped in settings is core-side;
        // the mod binding is shadowed, not bound.
        assert!(bound.is_empty(), "{bound:?}");
        assert!(notes.iter().any(|n| n.contains("shadowed")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("disabled")), "{notes:?}");
        // A name with no host equivalent binds as a mod action
        // (herdr.action handler), not dropped as unsupported.
        let (bound, notes) = Config::default()
            .resolve_mod_hotkeys(&[("prefix+]".into(), "changelog_next".into())]);
        assert_eq!(
            bound.values().next(),
            Some(&Action::Mod("changelog_next".into()))
        );
        assert!(notes.is_empty(), "{notes:?}");
        // #163: core beats mods — a mod binding a core chord
        // is shadowed + noted, never bound.
        let (bound, notes) = Config::default().resolve_mod_hotkeys(&[
            ("prefix+tab".into(), "select_next".into()),
            ("prefix+n".into(), "select_next".into()),
        ]);
        assert!(bound.is_empty(), "{bound:?}");
        assert_eq!(notes.iter().filter(|n| n.contains("shadowed by core")).count(), 2, "{notes:?}");
        cfg.hotkeys_enabled = false;
        let (bound, _) = cfg.resolve_mod_hotkeys(&[("prefix+q".into(), "quit".into())]);
        assert!(bound.is_empty());
    }


    #[test]
    fn keys_scoping_unknown_object_send_trap_163() {
        let app = tmp("scope-app");
        let rtui = tmp("scope-rtui");
        write(
            &rtui.join("settings.json"),
            r#"{"layout":"dev","prefix":"x","start_focus":"bogus","start_locked":true,"hotkeys":{"disable":["prefix+q","prefix+c"]}}"#,
        );
        write(
            &rtui.join("keys.json"),
            r#"{
              "global": {"alt-j": "agent.next", "ctrl-b": "refresh",
                         "prefix+q": "", "prefix+c": ""},
              "terminal": {"ctrl-w": "send:ctrl-w",
                           "alt-b": "send:\\u001bb",
                           "ctrl-x": "send:tab"},
              "mod:panel": {"alt-j": "refresh"},
              "mod:other": {"alt-k": "refresh"},
              "layout:dev": {"alt-1": {"command": "tab.select", "args": {"index": 2}}},
              "layout:nope": {"alt-2": "tab.select:3"},
              "prefix": {"down": "select_next"},
              "bogus": {"alt-j": "quit"}
            }"#,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        // Prefix validation: plain x refused, fallback ctrl+b.
        assert_eq!(cfg.prefix, parse_chord("ctrl+b").unwrap());
        assert!(cfg.report.errors.iter().any(|e| e.contains("not a ctrl/alt/cmd chord")), "{:?}", cfg.report.errors);
        // start_focus invalid reported + pane fallback; locked kept.
        assert_eq!(cfg.start_focus, StartFocus::Pane);
        assert!(cfg.start_locked);
        // Trap-proof: essential disable/remap/override refused.
        assert!(cfg.report.errors.iter().any(|e| e.contains("essential prefix+q")), "{:?}", cfg.report.errors);
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+q").unwrap(), false, &cfg.hotkey_remap),
            Some(Action::Quit)
        );
        // Lock is essential Ctrl+g only; prefix+g no longer toggles.
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+g").unwrap(), false, &cfg.hotkey_remap),
            None
        );
        assert_eq!(
            essential_lock_action(&parse_chord("ctrl+g").unwrap()),
            Some(Action::LockedToggle)
        );
        assert_eq!(essential_lock_action(&parse_chord("ctrl+shift+g").unwrap()), None);
        // Optional core key disabled via keys.json "".
        assert_eq!(
            cfg.lookup_binding(&parse_chord("prefix+c").unwrap(), true, None, None),
            Some(Action::Disabled)
        );
        // Prefix chord itself cannot be bound.
        assert!(cfg.report.errors.iter().any(|e| e.contains("prefix chord itself refused")));
        // Unknown section ignored, never wins over global/mod.
        assert!(cfg.report.bindings_ignored.iter().any(|b| b.contains("bogus: unknown")));
        // Scoping: mod scope beats global only for loaded mod.
        let alt_j = parse_chord("alt-j").unwrap();
        assert_eq!(cfg.lookup_binding(&alt_j, false, Some("panel"), None), Some(Action::Refresh));
        assert_eq!(cfg.lookup_binding(&alt_j, false, Some("other"), None), Some(Action::SelectNext));
        assert_eq!(
            cfg.lookup_binding(&parse_chord("alt-k").unwrap(), false, Some("panel"), None),
            None
        );
        // Terminal scope only in Pane; send: draft mapping.
        let ctrl_w = parse_chord("ctrl-w").unwrap();
        assert_eq!(
            cfg.lookup_binding(&ctrl_w, true, None, None),
            Some(Action::Draft(DraftAction::WordDeleteBefore))
        );
        assert_eq!(cfg.lookup_binding(&ctrl_w, false, None, None), None);
        assert_eq!(
            cfg.lookup_binding(&parse_chord("alt-b").unwrap(), true, None, None),
            Some(Action::Draft(DraftAction::WordLeft))
        );
        // Unknown send: unsupported + reported.
        assert!(matches!(
            cfg.lookup_binding(&parse_chord("ctrl-x").unwrap(), true, None, None),
            Some(Action::Unsupported(_))
        ));
        assert!(cfg.report.bindings_ignored.iter().any(|b| b.contains("send:tab")));
        // Layout scope + object args honoured.
        assert_eq!(
            cfg.lookup_binding(&parse_chord("alt-1").unwrap(), false, None, Some("dev")),
            Some(Action::TabSelect(1))
        );
        assert_eq!(
            cfg.lookup_binding(&parse_chord("alt-1").unwrap(), false, None, Some("nope")),
            None
        );
        assert_eq!(
            cfg.lookup_binding(&parse_chord("alt-2").unwrap(), false, None, Some("dev")),
            None
        );
        // Prefix section bare spec = prefix sequence.
        assert_eq!(
            cfg.lookup_binding(&parse_chord("prefix+down").unwrap(), true, None, None),
            Some(Action::SelectNext)
        );
        // Effective table groups + sources + essential.
        let table = cfg.effective_key_table(&BTreeMap::new(), &[]);
        assert!(table.contains("[Prefix core"), "{table}");
        assert!(table.contains("prefix+q -> quit (core, essential)"), "{table}");
        assert!(table.contains("[User terminal (Pane focus only)]"), "{table}");
        assert!(table.contains("[Locked]"), "{table}");
        assert!(table.contains("[Ignored / unknown / unsupported]"), "{table}");
    }

    #[test]
    fn send_and_object_args_shapes() {
        assert_eq!(action_for_send("send:\\u0017"), Action::Draft(DraftAction::WordDeleteBefore));
        assert_eq!(action_for_send("send:enter"), Action::Draft(DraftAction::Submit));
        assert_eq!(
            action_for_send("send:hello"),
            Action::Draft(DraftAction::Insert("hello".into()))
        );
        assert!(matches!(action_for_send("send:tab"), Action::Unsupported(_)));
        let v: Value = serde_json::json!({"action": "space.select", "args": [3]});
        assert_eq!(command_from_value(&v).unwrap(), "space.select:3");
        let v: Value = serde_json::json!({"command": "pane.go", "args": {"direction": "down"}});
        assert_eq!(command_from_value(&v).unwrap(), "pane.go:down");
        let v: Value = serde_json::json!({"command": "tab.select", "args": {"bogus": 1}});
        assert!(command_from_value(&v).is_err());
    }

    // Termux is Android/Unix: its /data/data/... paths are not
    // absolute on Windows (no drive prefix), so env_path_from
    // correctly ignores them there (#187). Windows home comes
    // from %USERPROFILE% instead.
    #[test]
    fn bare_username_strips_domain_and_rejects_unknown() {
        // refs #766: pure function, so the Windows shape
        // is tested on Linux CI too. Fake names only.
        assert_eq!(bare_username(None), "");
        assert_eq!(bare_username(Some("")), "");
        assert_eq!(bare_username(Some("  \n")), "");
        assert_eq!(bare_username(Some("alice")), "alice");
        assert_eq!(bare_username(Some(" alice\n")), "alice");
        assert_eq!(bare_username(Some("DOMAIN\\alice")), "alice");
        assert_eq!(
            bare_username(Some("DOMAIN\\alice\r\n")),
            "alice"
        );
        assert_eq!(bare_username(Some("DOMAIN\\")), "");
        assert_eq!(bare_username(Some("al ice")), "");
    }

    #[cfg(unix)]
    #[test]
    fn termux_paths_from_prefix_and_home() {
        let env = |pairs: &[(&str, &str)]| {
            let pairs: Vec<(String, String)> =
                pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            move |var: &str| pairs.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone())
        };
        // Normal Termux: HOME + PREFIX set, XDG unset.
        let get = env(&[
            ("HOME", "/data/data/com.termux/files/home"),
            ("PREFIX", "/data/data/com.termux/files/usr"),
            ("TMPDIR", "/data/data/com.termux/files/usr/tmp"),
        ]);
        let over = Overrides::default();
        assert_eq!(
            app_home_from(&over, &get),
            PathBuf::from("/data/data/com.termux/files/home/.config/herdr-app")
        );
        assert_eq!(
            rtui_home_from(&over, &get),
            PathBuf::from("/data/data/com.termux/files/home/.config/herdr-rtui")
        );
        // HOME missing (stripped env): derive sibling home from PREFIX.
        let get = env(&[("PREFIX", "/data/data/com.termux/files/usr")]);
        assert_eq!(
            home_dir_from(&get),
            PathBuf::from("/data/data/com.termux/files/home")
        );
        assert_eq!(
            rtui_home_from(&over, &get),
            PathBuf::from("/data/data/com.termux/files/home/.config/herdr-rtui")
        );
        // XDG still wins when set; a non-Termux PREFIX derives nothing.
        let get = env(&[
            ("PREFIX", "/usr"),
            ("XDG_CONFIG_HOME", "/data/data/com.termux/files/home/.config"),
        ]);
        assert_eq!(home_dir_from(&get), PathBuf::default());
        assert_eq!(
            app_home_from(&over, &get),
            PathBuf::from("/data/data/com.termux/files/home/.config/herdr-app")
        );
    }

    #[test]
    fn numeric_config_clamps_before_cast_and_reports_wrong_sidebar_type() {
        let app = tmp("numeric-app");
        let rtui = tmp("numeric-rtui");
        let over = Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        };
        // 65556 wraps to 20 as u16; clamp in u64 first (#106).
        write(
            &rtui.join("settings.json"),
            r#"{"sidebar_width":65556,"main_split":65636,"layout_version":2}"#,
        );
        let cfg = Config::load(&over);
        assert_eq!(cfg.sidebar_width, 60);
        assert_eq!(cfg.main_split, 100, "legacy value clamped for reporting");
        write(&rtui.join("settings.json"), r#"{"sidebar_width":"wide"}"#);
        let cfg = Config::load(&over);
        assert_eq!(cfg.sidebar_width, 17, "wrong type keeps default");
        assert!(
            cfg.report.errors.iter().any(|e| e.contains("sidebar_width")),
            "{:?}",
            cfg.report.errors
        );
    }

    #[test]
    fn main_split_migration_and_mod_sizes_persist_195() {
        let app = tmp("split-app");
        let rtui = tmp("split-rtui");
        let over = Overrides { app_home: Some(app.clone()), rtui_home: Some(rtui.clone()), ..Default::default() };
        // #195: legacy main_split is reported ignored, never
        // reinterpreted as a dock size; 0 = no mod by default.
        for (json, want) in [
            (r#"{"theme":"moss","main_split":65}"#, 65),
            (r#"{"theme":"moss","main_split":35,"layout_version":2}"#, 35),
            (r#"{"main_split":100}"#, 100),
            (r#"{"main_split":0}"#, 0),
        ] {
            write(&rtui.join("settings.json"), json);
            let cfg = Config::load(&over);
            assert_eq!(cfg.main_split, want, "{json}");
            assert!(
                cfg.report.applied.iter().any(|a| a.contains("main_split")),
                "migration reported in --check: {:?}",
                cfg.report.applied
            );
            assert!(!cfg.report.unknown.contains(&"main_split".to_string()));
        }
        // mod_sizes parse + persist merge (other keys and other
        // mods' sizes preserved), layout_version stamps 3.
        write(
            &rtui.join("settings.json"),
            r#"{"theme":"moss","mod_sizes":{"example-clock":40,"files-diff":56}}"#,
        );
        let cfg = Config::load(&over);
        assert_eq!(cfg.mod_sizes.get("braille-clock"), Some(&40), "old name canonicalizes (#213)");
        assert!(!cfg.report.unknown.contains(&"mod_sizes".to_string()));
        assert_eq!(cfg.persist_path, Some(rtui.join("settings.json")));
        let path = cfg.persist_layout(34, Some("braille-clock"), Some(36)).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["sidebar_width"], 34);
        assert_eq!(v["mod_sizes"]["braille-clock"], 36);
        assert_eq!(v["mod_sizes"]["files-diff"], 56, "other mod size kept: {text}");
        assert_eq!(v["layout_version"], 3);
        assert_eq!(v["theme"], "moss", "other keys preserved: {text}");
        assert!(v.get("main_split").is_none(), "persist never writes legacy key");
        // Reload sees the persisted dock size.
        let cfg = Config::load(&over);
        assert_eq!(cfg.sidebar_width, 34);
        assert_eq!(cfg.mod_sizes.get("braille-clock"), Some(&36));
        // Wrong-typed mod_sizes entries are reported, not applied.
        write(&rtui.join("settings.json"), r#"{"mod_sizes":{"x":"wide"}}"#);
        let cfg = Config::load(&over);
        assert!(cfg.mod_sizes.is_empty());
        assert!(cfg.report.errors.iter().any(|e| e.contains("mod_sizes")), "{:?}", cfg.report.errors);
        // --no-config: session-only, persist refuses with reason.
        let over = Overrides { no_config: true, ..over };
        let cfg = Config::load(&over);
        assert!(cfg.persist_layout(30, Some("braille-clock"), Some(36)).is_err());
    }
    #[test]
    fn auto_launch_config_cli_and_default() {
        assert!(Config::default().auto_launch_hc, "on by default");
        assert_eq!(Config::default().hc_path, None);
        let app = tmp("launch-app");
        let rtui = tmp("launch-rtui");
        write(
            &rtui.join("settings.json"),
            r#"{"auto_launch_hc":false,"hc_path":"/opt/hc/bin/hc"}"#,
        );
        let over = Overrides { app_home: Some(app.clone()), rtui_home: Some(rtui.clone()), ..Default::default() };
        let cfg = Config::load(&over);
        assert!(!cfg.auto_launch_hc);
        assert_eq!(cfg.hc_path, Some(PathBuf::from("/opt/hc/bin/hc")));
        assert!(cfg.report.applied.iter().any(|a| a.contains("auto_launch_hc=false")), "{:?}", cfg.report.applied);
        assert!(!cfg.report.unknown.contains(&"auto_launch_hc".to_string()));
        assert!(!cfg.report.unknown.contains(&"hc_path".to_string()));
        // CLI wins both ways.
        let over = Overrides {
            auto_launch_hc: Some(true),
            hc_path: Some(PathBuf::from("my-hc")),
            ..over
        };
        let cfg = Config::load(&over);
        assert!(cfg.auto_launch_hc);
        assert_eq!(cfg.hc_path, Some(PathBuf::from("my-hc")));
        // Invalid: reported, fall back (true / None), never fatal.
        write(&rtui.join("settings.json"), r#"{"auto_launch_hc":"yes","hc_path":42}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert!(cfg.auto_launch_hc);
        assert_eq!(cfg.hc_path, None);
        assert!(cfg.report.errors.iter().any(|e| e.contains("auto_launch_hc")), "{:?}", cfg.report.errors);
        assert!(cfg.report.errors.iter().any(|e| e.contains("hc_path")), "{:?}", cfg.report.errors);
    }

    #[test]
    fn named_mod_resolution_order() {
        // #120: never cwd; mods/ next to the binary (npm vendor
        // layout), then exe_dir/../mods, then rtui home only (#132).
        let dir = tmp("named-mod");
        let cwd = dir.join("cwd");
        let exe = dir.join("vendor/target");
        let rtui = dir.join("rtui");
        let app = dir.join("app");
        let resolve = |name: &str| {
            resolve_named_mod(name, Some(&exe), &rtui)
        };
        assert_eq!(resolve("example"), None);
        // #120/#132: cwd and app-home examples are never silently
        // resolved (cwd needs an explicit --mod path; app is
        // import-only).
        write(&cwd.join("mods/example/mod.js"), "// cwd");
        write(&app.join("mods/example/main.js"), "// app");
        assert_eq!(resolve("example"), None);
        // Rtui home (main.js) is the last resort.
        write(&rtui.join("mods/example/main.js"), "// rtui");
        assert_eq!(
            resolve("example"),
            Some(rtui.join("mods/example/main.js"))
        );
        // exe_dir/../mods beats the rtui home.
        write(&dir.join("vendor/mods/example/mod.js"), "// up");
        assert_eq!(
            resolve("example"),
            Some(dir.join("vendor/mods/example/mod.js"))
        );
        // exe_dir/mods (npm: vendor/<target>/mods) beats ../mods.
        write(&exe.join("mods/example/mod.js"), "// exe");
        assert_eq!(
            resolve("example"),
            Some(exe.join("mods/example/mod.js"))
        );
        // Named mods resolve the same way.
        write(&exe.join("mods/report-issue/mod.js"), "// r");
        assert_eq!(
            resolve("report-issue"),
            Some(exe.join("mods/report-issue/mod.js"))
        );
        // #120: the cwd checkout mod is ignored; exe still wins.
        write(&cwd.join("mods/example/mod.js"), "// cwd");
        assert_eq!(
            resolve("example"),
            Some(exe.join("mods/example/mod.js"))
        );
    }

    #[test]
    fn discover_mod_js_only_and_precedence() {
        // #132: mod.js-only installed mod is discovered (legacy
        // transition); main.js (canonical) beats mod.js in one dir.
        let dir = tmp("discover-mod-js");
        let rtui = dir.join("rtui");
        write(&rtui.join("mods/only-mod/mod.js"), "export default {}");
        write(&rtui.join("mods/both/mod.js"), "export default {}");
        write(&rtui.join("mods/both/main.js"), "export default {}");
        write(&rtui.join("mods/legacy/main.js"), "export default {}");
        let cfg = Config::load(&Overrides {
            app_home: Some(dir.join("app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        let entry = |name: &str| {
            cfg.mods.iter().find(|m| m.name == name)
                .and_then(|m| m.main.clone())
        };
        assert_eq!(entry("only-mod"), Some(rtui.join("mods/only-mod/mod.js")));
        assert_eq!(entry("both"), Some(rtui.join("mods/both/main.js")));
        assert_eq!(entry("legacy"), Some(rtui.join("mods/legacy/main.js")));
        // First docked discovered mod becomes the default.
        assert!(cfg.default_mod.is_some(), "{:?}", cfg.default_mod);
    }

    #[test]
    fn install_mod_dry_run_reviews_without_validating_or_copying() {
        // #122: a broken candidate (it would throw if loaded)
        // dry-runs fine: the static review is reported, the
        // validator never runs, and nothing is copied.
        let dir = tmp("install-dry-run");
        let rtui = dir.join("rtui");
        let cfg = Config::load(&Overrides {
            app_home: Some(dir.join("app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        let src = dir.join("src/broken");
        write(
            &src.join("main.js"),
            "import { exec, readFile } from 'herdr'; throw new Error('boom');",
        );
        write(&src.join("helper.js"), "export const open = openUrl;");
        write(&src.join(".hidden"), "exec");
        let reported = std::cell::RefCell::new(String::new());
        let bad = |_: &Path| Err("validator must not run".to_string());
        let installed = install_mod(
            &cfg,
            &src,
            false,
            true,
            &|text| reported.borrow_mut().push_str(text),
            &bad,
        )
        .unwrap();
        assert_eq!(installed.name, "broken");
        {
            let report = reported.borrow();
            assert!(report.contains("main.js"), "{report}");
            assert!(report.contains("helper.js"), "{report}");
            assert!(report.contains("exec"), "{report}");
            assert!(report.contains("readFile"), "{report}");
            assert!(report.contains("openUrl"), "{report}");
            assert!(!report.contains(".hidden"), "{report}");
        }
        assert!(!rtui.join("mods/broken").exists());
        // A normal install reports before validation executes
        // the entry: the validator sees the report already out.
        reported.borrow_mut().clear();
        let bad = |_: &Path| {
            assert!(!reported.borrow().is_empty());
            Err("does not load".to_string())
        };
        let err = install_mod(
            &cfg,
            &src,
            false,
            false,
            &|text| reported.borrow_mut().push_str(text),
            &bad,
        )
        .unwrap_err();
        assert!(err.contains("does not load"), "{err}");
        assert!(!rtui.join("mods/broken").exists());
        // Symlinks in the tree are refused by the review.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(src.join("main.js"), src.join("link.js")).unwrap();
            assert!(review_mod_tree(&src).is_err());
        }
    }

    #[test]
    fn install_mod_dir_file_force_and_validation() {
        // #75: install copies to rtui home, refuses overwrite
        // without --force, validates before copying.
        let dir = tmp("install-mod");
        let rtui = dir.join("rtui");
        let cfg = Config::load(&Overrides {
            app_home: Some(dir.join("app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        let ok = |_: &Path| Ok(());
        // Directory with mod.js only (+ helper + manifest).
        write(&dir.join("src/hello/mod.js"), "export default {}");
        write(&dir.join("src/hello/helper.js"), "export const x = 1;");
        write(&dir.join("src/hello/mod.json"), r#"{"place":"right"}"#);
        let installed = install_mod(&cfg, &dir.join("src/hello"), false, false, &|_| {}, &ok).unwrap();
        assert_eq!(installed.name, "hello");
        assert_eq!(installed.entry, rtui.join("mods/hello/mod.js"));
        assert!(rtui.join("mods/hello/helper.js").is_file());
        assert!(rtui.join("mods/hello/mod.json").is_file());
        // Installed mod is discovered by a fresh load.
        let cfg2 = Config::load(&Overrides {
            app_home: Some(dir.join("app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert!(cfg2.mods.iter().any(|m| m.name == "hello"
            && m.main.as_deref() == Some(rtui.join("mods/hello/mod.js").as_path())));
        // Overwrite refused, then --force replaces.
        let err = install_mod(&cfg, &dir.join("src/hello"), false, false, &|_| {}, &ok).unwrap_err();
        assert!(err.contains("--force"), "{err}");
        install_mod(&cfg, &dir.join("src/hello"), true, false, &|_| {}, &ok).unwrap();
        // Single .js file installs as mods/<stem>/mod.js.
        write(&dir.join("solo.js"), "export default {}");
        let installed = install_mod(&cfg, &dir.join("solo.js"), false, false, &|_| {}, &ok).unwrap();
        assert_eq!(installed.entry, rtui.join("mods/solo/mod.js"));
        // main.js-only directory installs too.
        write(&dir.join("src/legacy/main.js"), "export default {}");
        let installed = install_mod(&cfg, &dir.join("src/legacy"), false, false, &|_| {}, &ok).unwrap();
        assert_eq!(installed.entry, rtui.join("mods/legacy/main.js"));
        // Validation failure / bad manifest / no entry: no copy.
        write(&dir.join("src/broken/mod.js"), "export default {}");
        let bad = |_: &Path| Err("syntax error".to_string());
        assert!(install_mod(&cfg, &dir.join("src/broken"), false, false, &|_| {}, &bad).is_err());
        assert!(!rtui.join("mods/broken").exists());
        write(&dir.join("src/badjson/mod.js"), "export default {}");
        write(&dir.join("src/badjson/mod.json"), "{nope");
        assert!(install_mod(&cfg, &dir.join("src/badjson"), false, false, &|_| {}, &ok).is_err());
        assert!(!rtui.join("mods/badjson").exists());
        write(&dir.join("src/empty/readme.txt"), "hi");
        assert!(install_mod(&cfg, &dir.join("src/empty"), false, false, &|_| {}, &ok).is_err());
        assert!(install_mod(&cfg, Path::new("no-such-mod-xyz"), false, false, &|_| {}, &ok).is_err());
    }
    #[test]
    fn new_pane_actions_and_builtin_prefix() {
        // #78: action names + built-in prefix fallback.
        assert_eq!(action_for_command("new_terminal"), Action::NewTerminal);
        // #427: mod `tab.new` is always a real tab; only
        // the prefix+c key is context-dependent.
        assert_eq!(action_for_command("tab.new"), Action::NewTab);
        assert_eq!(action_for_command("new_tab"), Action::NewTab);
        assert_eq!(
            action_for_command("new_tab_or_stack_pane"),
            Action::NewTabOrStackPane
        );
        assert_eq!(
            action_for_command("new_stack_pane"),
            Action::NewStackPane
        );
        assert_eq!(action_for_command("tab.next"), Action::TabNext);
        // #459: space actions bindable both spellings;
        // prefix+p released, tab.next/prev stay bindable.
        assert_eq!(action_for_command("space.new"), Action::SpaceNew);
        assert_eq!(action_for_command("space_new"), Action::SpaceNew);
        assert_eq!(action_for_command("space.rename"), Action::SpaceRename);
        assert_eq!(action_for_command("space_rename"), Action::SpaceRename);
        assert_eq!(action_for_command("tab.prev"), Action::TabPrev);
        assert_eq!(action_for_command("tab_select:2"), Action::TabSelect(1));
        assert_eq!(action_for_command("pane.close"), Action::CloseTab);
        assert_eq!(action_for_command("split_vertical"), Action::SplitVertical);
        assert_eq!(action_for_command("pane.split_horizontal"), Action::SplitHorizontal);
        let none = std::collections::BTreeMap::new();
        for (spec, want) in [
            ("prefix+c", Action::NewTabOrStackPane),
            ("prefix+n", Action::SpaceNew),
            ("prefix+,", Action::SpaceRename),
            ("prefix+2", Action::TabSelect(1)),
            ("prefix+x", Action::CloseTab),
            ("prefix+v", Action::SplitVertical),
            ("prefix+minus", Action::SplitHorizontal),
            ("prefix+-", Action::SplitHorizontal),
            ("prefix+m", Action::ModPicker),
            ("prefix+b", Action::ToggleSidebar),
            // #151: quit is built in, not legacy-mod-only.
            ("prefix+q", Action::Quit),
            ("prefix+?", Action::Help),
            // #163 core table: focus cycle/spatial,
            // unfocus/focus, reload. (Lock = essential Ctrl+g.)
            ("prefix+tab", Action::FocusNext),
            ("prefix+shift+tab", Action::FocusPrev),
            ("prefix+h", Action::FocusLeft),
            ("prefix+j", Action::FocusDown),
            ("prefix+k", Action::FocusUp),
            ("prefix+l", Action::FocusRight),
            ("prefix+esc", Action::Unfocus),
            ("prefix+enter", Action::Focus),
            ("prefix+shift+r", Action::ReloadConfig),
        ] {
            assert_eq!(
                builtin_prefix_action(&parse_chord(spec).unwrap(), true, &none),
                Some(want), "{spec}");
        }
        // #459: prefix+p is released (no default), and
        // remap-to-empty disables prefix+n / prefix+,.
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+p").unwrap(), true, &none),
            None
        );
        let mut remap_space = std::collections::BTreeMap::new();
        remap_space.insert("prefix+n".to_string(), String::new());
        remap_space.insert("prefix+,".to_string(), String::new());
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+n").unwrap(), true, &remap_space),
            None
        );
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+,").unwrap(), true, &remap_space),
            None
        );
        // Disabled hotkeys / remap-to-empty turn the built-in off;
        // other chords are not built in.
        assert_eq!(builtin_prefix_action(&parse_chord("prefix+c").unwrap(), false, &none), None);
        let mut remap = std::collections::BTreeMap::new();
        remap.insert("prefix+c".to_string(), String::new());
        assert_eq!(builtin_prefix_action(&parse_chord("prefix+c").unwrap(), true, &remap), None);
        // #163 PR2 trap-proof: essential prefix+q/g/?/Tab/
        // Esc/Enter survive hotkeys off and remap attempts;
        // plain q is not a prefix built-in.
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+q").unwrap(), false, &none),
            Some(Action::Quit)
        );
        let mut remap_q = std::collections::BTreeMap::new();
        remap_q.insert("prefix+q".to_string(), "refresh".to_string());
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+q").unwrap(), true, &remap_q),
            Some(Action::Quit)
        );
        assert_eq!(builtin_prefix_action(&parse_chord("c").unwrap(), true, &none), None);
        assert_eq!(builtin_prefix_action(&parse_chord("q").unwrap(), true, &none), None);
    }
    #[test]
    fn layout_switch_action_and_prefix_194() {
        // #194: upstream command name, named form, core
        // prefix+shift+l; prefix+l stays focus-right (#163);
        // plain ctrl-l is not a core binding (program's).
        assert_eq!(
            action_for_command("layout.switch"),
            Action::LayoutSwitch(None)
        );
        assert_eq!(
            action_for_command("layout.switch:board"),
            Action::LayoutSwitch(Some("board".into()))
        );
        assert_eq!(
            action_for_command("layout_switch"),
            Action::LayoutSwitch(None)
        );
        assert!(matches!(
            action_for_command("layout.switch:../evil"),
            Action::Unsupported(_)
        ));
        let obj: Value = serde_json::from_str(
            r#"{"command":"layout.switch","args":{"name":"code"}}"#,
        )
        .unwrap();
        assert_eq!(
            action_for_command(&command_from_value(&obj).unwrap()),
            Action::LayoutSwitch(Some("code".into()))
        );
        let none = BTreeMap::new();
        for spec in ["prefix+shift+l", "prefix+L", "prefix+shift-l"] {
            assert_eq!(
                builtin_prefix_action(&parse_chord(spec).unwrap(), true, &none),
                Some(Action::LayoutSwitch(None)),
                "{spec}"
            );
        }
        assert_eq!(
            builtin_prefix_action(&parse_chord("prefix+l").unwrap(), true, &none),
            Some(Action::FocusRight),
            "prefix+l unchanged"
        );
        assert_eq!(
            builtin_prefix_action(&parse_chord("ctrl-l").unwrap(), true, &none),
            None,
            "plain Ctrl+L stays with the program"
        );
        // Optional core key: hotkeys off / every disable
        // spelling / remap all apply.
        assert_eq!(
            builtin_prefix_action(
                &parse_chord("prefix+shift+l").unwrap(),
                false,
                &none
            ),
            None
        );
        for spelling in ["prefix+shift+l", "prefix+L", "prefix+shift-l"] {
            let mut remap = BTreeMap::new();
            remap.insert(spelling.to_string(), String::new());
            assert_eq!(
                builtin_prefix_action(
                    &parse_chord("prefix+shift+l").unwrap(),
                    true,
                    &remap
                ),
                None,
                "disable {spelling}"
            );
        }
        let mut remap = BTreeMap::new();
        remap.insert("prefix+shift+l".to_string(), "refresh".to_string());
        assert_eq!(
            builtin_prefix_action(
                &parse_chord("prefix+shift+l").unwrap(),
                true,
                &remap
            ),
            Some(Action::Refresh)
        );
        // keys.json: imported upstream chord works as written;
        // user override of the core chord is found first by
        // lookup (main dispatch consults it before core).
        let home = tmp("layout-keys");
        write(
            &home.join("keys.json"),
            r#"{"global":{"ctrl-shift-l":"layout.switch"},"prefix":{"shift+l":"refresh"}}"#,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(home.join("app")),
            rtui_home: Some(home.clone()),
            ..Default::default()
        });
        assert_eq!(
            cfg.lookup_binding(
                &parse_chord("ctrl-shift-l").unwrap(),
                false,
                None,
                None
            ),
            Some(Action::LayoutSwitch(None))
        );
        assert_eq!(
            cfg.lookup_binding(
                &parse_chord("prefix+shift+l").unwrap(),
                false,
                None,
                None
            ),
            Some(Action::Refresh),
            "user keys.json beats core"
        );
        let table = cfg.effective_key_table(&BTreeMap::new(), &[]);
        assert!(
            table.contains("prefix+shift+l -> refresh (user"),
            "{table}"
        );
        let table = Config::default().effective_key_table(&BTreeMap::new(), &[]);
        assert!(
            table.contains("prefix+shift+l -> layout_switch (core)"),
            "{table}"
        );
        assert!(
            table.contains("prefix+l -> focus_right (core)"),
            "{table}"
        );
    }

    #[test]
    fn layout_discovery_cycle_and_look_194() {
        // Bundled presets out of the box, alphabetical (no
        // main), report-issue excluded from the cycle.
        let home = tmp("layout-home");
        let bundled = layouts(&home);
        let names: Vec<&str> =
            bundled.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            ["1998", "board", "code", "herdr", "pasture", "terminals"]
        );
        assert!(bundled.iter().all(|l| l.source == ModSourceKind::Bundled
            && l.error.is_none()
            && l.mod_name.as_deref().is_some_and(|m| m.starts_with("layout-"))));
        // Empty home path: still bundled, never cwd.
        assert_eq!(layouts(Path::new("")).len(), 6);
        // Cycle: unknown/unset -> first, then next, wrap.
        assert_eq!(next_layout(&bundled, None, None).unwrap().name, "1998");
        assert_eq!(
            next_layout(&bundled, Some("1998"), None).unwrap().name,
            "board"
        );
        assert_eq!(
            next_layout(&bundled, Some("terminals"), None).unwrap().name,
            "1998",
            "wraps"
        );
        assert_eq!(
            next_layout(&bundled, Some("board"), Some("code")).unwrap().name,
            "code",
            "named switch"
        );
        assert!(next_layout(&bundled, None, Some("nope")).is_err());
        assert!(next_layout(&[], None, None).is_err());
        let one = vec![bundled[0].clone()];
        assert!(next_layout(&one, Some("1998"), None).is_err(), "only layout");
        assert_eq!(next_layout(&one, None, None).unwrap().name, "1998");

        // Installed shadows bundled, main first, broken file
        // is an error entry (switch keeps old), invalid
        // names skipped.
        write(
            &home.join("layouts/board.json"),
            r##"{"theme":"paper","colors":{"accent":"#123456"},"mods":["my-board"]}"##,
        );
        write(
            &home.join("layouts/main.json"),
            r#"{"root":{"type":"mod","mod":"layout-herdr"}}"#,
        );
        write(&home.join("layouts/broken.json"), "{nope");
        write(
            &home.join("layouts/evil.json"),
            r#"{"mods":["../evil"]}"#,
        );
        write(&home.join("layouts/.hidden.json"), "{}");
        let all = layouts(&home);
        assert_eq!(all[0].name, "main", "main first like upstream");
        let board = all.iter().find(|l| l.name == "board").unwrap();
        assert_eq!(board.source, ModSourceKind::Installed);
        assert_eq!(board.theme.as_deref(), Some("paper"));
        assert_eq!(board.mod_name.as_deref(), Some("my-board"));
        let main = &all[0];
        assert_eq!(main.mod_name.as_deref(), Some("layout-herdr"), "root tree ref");
        let broken = all.iter().find(|l| l.name == "broken").unwrap();
        assert!(broken.error.is_some(), "{broken:?}");
        assert!(!all.iter().any(|l| l.name.starts_with('.')));
        let evil = all.iter().find(|l| l.name == "evil").unwrap();
        assert!(
            evil.error.as_deref().is_some_and(|e| e.contains("invalid mod")),
            "{evil:?}"
        );

        // Look cascade replays from the settings base: no
        // previous-layout color leaks into the next layout.
        let mut cfg = Config::default();
        cfg.base_theme = Some("moss".into());
        cfg.base_colors.insert(
            "accent".into(),
            Value::String("#111111".into()),
        );
        let board = bundled.iter().find(|l| l.name == "board").unwrap();
        assert!(cfg.apply_layout_look(board).is_empty());
        assert_eq!(cfg.layout_name.as_deref(), Some("board"));
        assert_eq!(cfg.palette.name, "graphite");
        assert_eq!(cfg.palette.accent, "#ffc440");
        let plain = LayoutInfo {
            name: "plain".into(),
            ..Default::default()
        };
        assert!(cfg.apply_layout_look(&plain).is_empty());
        assert_eq!(cfg.palette.name, "moss", "back to base theme");
        assert_eq!(cfg.palette.accent, "#111111", "base color, no leak");

        // Startup: settings layout finds the bundled preset;
        // installed shadow wins.
        let home2 = tmp("layout-startup");
        write(&home2.join("settings.json"), r#"{"layout":"board"}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(home2.join("app")),
            rtui_home: Some(home2.clone()),
            ..Default::default()
        });
        assert_eq!(cfg.layout_name.as_deref(), Some("board"));
        assert_eq!(cfg.palette.name, "graphite");
        assert_eq!(cfg.palette.accent, "#ffc440");
        assert!(
            cfg.report.sources.iter().any(|s| s.contains("bundled preset")),
            "{:?}",
            cfg.report.sources
        );
        write(
            &home2.join("layouts/board.json"),
            r##"{"theme":"paper","colors":{"accent":"#123456"}}"##,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(home2.join("app")),
            rtui_home: Some(home2),
            ..Default::default()
        });
        assert_eq!(cfg.palette.name, "paper", "installed shadows preset");
        assert_eq!(cfg.palette.accent, "#123456");
    }

    #[test]
    fn picker_discovery_bundled_installed_dedupe_175() {
        // #175: bundled next to exe (+ parent root), installed
        // in rtui home; installed shadows bundled by name;
        // main.js wins; mod.json placement read; cwd/app-home
        // never consulted (no such roots are even passed).
        let exe = tmp("picker-exe");
        let home = tmp("picker-home");
        write(&exe.join("mods/braille-clock/mod.js"), "export default {}");
        write(&exe.join("mods/braille-clock/mod.json"), r#"{"place":"none","focusable":false,"title":"Braille Clock","overlay":{"kind":"window","key":"braille-clock","keep":true}}"#);
        write(&exe.join("mods/shared/mod.js"), "bundled");
        write(&exe.join("mods/both/main.js"), "main");
        write(&exe.join("mods/both/mod.js"), "legacy");
        write(&home.join("mods/shared/mod.js"), "installed");
        write(&home.join("mods/my-mod/main.js"), "mine");
        // Parent root: exe in bin/, mods sibling of bin/.
        let root = tmp("picker-root");
        write(&root.join("mods/from-parent/mod.js"), "parent");
        std::fs::create_dir_all(root.join("bin")).unwrap();

        let mods = picker_mods(Some(&exe), &home);
        let names: Vec<(&str, ModSourceKind)> =
            mods.iter().map(|m| (m.name.as_str(), m.source)).collect();
        assert_eq!(
            names,
            vec![
                ("both", ModSourceKind::Bundled),
                ("braille-clock", ModSourceKind::Bundled),
                ("my-mod", ModSourceKind::Installed),
                ("shared", ModSourceKind::Installed),
            ],
            "bundled group then installed, installed shadows bundled"
        );
        let clock = mods.iter().find(|m| m.name == "braille-clock").unwrap();
        assert_eq!(clock.place.as_deref(), Some("none"));
        assert_eq!(clock.title.as_deref(), Some("Braille Clock"));
        let ov = clock.overlay.as_ref().expect("overlay parsed (#192)");
        assert_eq!(ov.kind, Some(OverlayKind::Window));
        assert_eq!(ov.key.as_deref(), Some("braille-clock"));
        assert!(ov.keep);
        let both = mods.iter().find(|m| m.name == "both").unwrap();
        assert!(both.main.as_ref().unwrap().ends_with("main.js"), "main.js wins");
        let shared = mods.iter().find(|m| m.name == "shared").unwrap();
        assert!(shared.dir.starts_with(&home), "installed copy wins: {:?}", shared.dir);

        let parent_mods = picker_mods(Some(&root.join("bin")), &home);
        assert!(
            parent_mods.iter().any(|m| m.name == "from-parent"
                && m.source == ModSourceKind::Bundled),
            "{parent_mods:?}"
        );
        // Empty home + no exe: nothing discovered (no cwd).
        assert!(picker_mods(None, Path::new("")).is_empty());
    }

    #[test]
    fn persist_default_mod_preserves_settings_175() {
        // #175 Shift+S: merge "mod" into settings.json,
        // preserving other keys; no-config errors honestly.
        let home = tmp("picker-persist");
        let settings = home.join("settings.json");
        write(&settings, r#"{"theme":"moss","sidebar_width":24}"#);
        let mut cfg = Config::default();
        cfg.rtui_home = home.clone();
        cfg.persist_path = Some(settings.clone());
        let path = cfg.persist_default_mod("braille-clock").unwrap();
        assert_eq!(path, settings);
        let value: Value =
            serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(value["mod"], "braille-clock");
        assert_eq!(value["theme"], "moss", "other keys preserved");
        assert_eq!(value["sidebar_width"], 24);
        // Missing file is created.
        let fresh = tmp("picker-persist-fresh").join("settings.json");
        cfg.persist_path = Some(fresh.clone());
        cfg.persist_default_mod("herdr").unwrap();
        let value: Value =
            serde_json::from_str(&fs::read_to_string(&fresh).unwrap()).unwrap();
        assert_eq!(value["mod"], "herdr");
        // #195: clearing the default removes only "mod".
        cfg.persist_path = Some(settings.clone());
        cfg.persist_no_default_mod().unwrap();
        let value: Value =
            serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert!(value.get("mod").is_none(), "default cleared: {value}");
        assert_eq!(value["theme"], "moss");
        // --no-config: no persist path, error, nothing written.
        cfg.persist_path = None;
        assert!(cfg.persist_default_mod("herdr").is_err());
        assert!(cfg.persist_no_default_mod().is_err());
    }

    #[test]
    fn mod_rename_alias_213() {
        // #213: example-clock -> braille-clock; the old name
        // keeps resolving everywhere a mod is named.
        assert_eq!(canonical_mod_name("example-clock"), "braille-clock");
        assert_eq!(canonical_mod_name("braille-clock"), "braille-clock");
        assert!(mod_name_is("braille-clock", "example-clock"));
        assert!(mod_name_is("example-clock", "braille-clock"));
        assert!(!mod_name_is("paint-clock", "example-clock"));
        assert!(mod_name_matches_filter("braille-clock", "example-clock"));
        assert!(mod_name_matches_filter("braille-clock", "example"));
        assert!(mod_name_matches_filter("braille-clock", "clock"));
        assert!(!mod_name_matches_filter("braille-clock", "paint"));

        let exe = tmp("alias-exe");
        let home = tmp("alias-home");
        write(&exe.join("mods/braille-clock/mod.js"), "export default {}");
        // Old name resolves to the renamed bundled mod...
        let found = resolve_named_mod("example-clock", Some(&exe), &home)
            .expect("alias resolves");
        assert!(found.ends_with("mods/braille-clock/mod.js"), "{found:?}");
        // ...but an exact installed old-name copy wins.
        write(&home.join("mods/example-clock/mod.js"), "mine");
        let found = resolve_named_mod("example-clock", Some(&exe), &home)
            .expect("exact copy resolves");
        assert!(found.starts_with(&home), "installed old copy wins: {found:?}");

        // Settings default + mod_sizes under the old name.
        write(
            &home.join("settings.json"),
            r#"{"mod":"example-clock","mod_sizes":{"example-clock":40,"braille-clock":44}}"#,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(home.join("app")),
            rtui_home: Some(home.clone()),
            ..Default::default()
        });
        assert_eq!(
            cfg.mod_sizes.get("braille-clock"),
            Some(&44),
            "new-name size wins over old-name size"
        );
        assert!(cfg.default_mod_explicit);

        // keys.json mod:example-clock scope applies while
        // braille-clock is loaded.
        let scope = KeyScope::Mod("example-clock".into());
        assert!(scope.applies(false, Some("braille-clock"), None));
        assert!(!scope.applies(false, Some("paint-clock"), None));
    }

    #[test]
    fn overlay_manifest_and_kept_windows_192() {
        // Bad overlay object = manifest error, not silent.
        let home = tmp("overlay-manifest");
        write(&home.join("mods/bad/mod.js"), "export default {}");
        write(
            &home.join("mods/bad/mod.json"),
            r#"{"place":"none","overlay":{"kind":"float"}}"#,
        );
        write(&home.join("mods/good/mod.js"), "export default {}");
        write(
            &home.join("mods/good/mod.json"),
            r#"{"place":"none","overlay":{"kind":"popup","at":"top","offset":40,"width":640,"height":0.8}}"#,
        );
        let mods = discover_mods(&home);
        let bad = mods.iter().find(|m| m.name == "bad").unwrap();
        assert!(bad.overlay.is_none());
        assert!(
            bad.manifest_error.as_deref().unwrap_or("").contains("overlay.kind"),
            "{:?}",
            bad.manifest_error
        );
        let good = mods.iter().find(|m| m.name == "good").unwrap();
        let ov = good.overlay.as_ref().unwrap();
        assert_eq!(ov.kind, Some(OverlayKind::Popup));
        assert_eq!(ov.at, Some(OverlayAt::Top));
        assert_eq!(ov.describe(), "overlay kind=popup width=640 height=0.8");
        // Kept windows persist + reload through settings.
        let settings = home.join("settings.json");
        write(&settings, r#"{"theme":"moss"}"#);
        let mut cfg = Config::default();
        cfg.rtui_home = home.clone();
        cfg.persist_path = Some(settings.clone());
        cfg.persist_overlay_windows(&[KeptWindow {
            mod_name: "example-clock".into(),
            key: "example-clock".into(),
            x: 40,
            y: 8,
        }])
        .unwrap();
        let value: Value =
            serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(value["theme"], "moss", "other keys preserved");
        assert_eq!(value["overlay_windows"][0]["mod"], "example-clock");
        let mut cfg2 = Config::default();
        cfg2.rtui_home = home.clone();
        let mut map = Map::new();
        map.insert("overlay_windows".into(), value["overlay_windows"].clone());
        cfg2.apply_settings(&map);
        assert_eq!(cfg2.overlay_windows.len(), 1);
        assert_eq!((cfg2.overlay_windows[0].x, cfg2.overlay_windows[0].y), (40, 8));
        // #213: kept windows saved under the old name/key
        // reload as the renamed mod, position preserved.
        assert_eq!(cfg2.overlay_windows[0].mod_name, "braille-clock");
        assert_eq!(cfg2.overlay_windows[0].key, "braille-clock");
    }

    #[test]
    fn layout_tabs_flagged_parse_and_persist_631() {
        // Flagged layouts (refs #631) round-trip through
        // settings; older rows without `flagged` stay
        // ordinary layout tabs.
        let mut cfg = Config::default();
        let settings: Map<String, Value> = serde_json::from_str(
            r#"{"layout_tabs":[
                {"name":"bronco","selected":"t3","stack":false,
                 "split":{"row":[[0.5,{"stack":{"panes":["t1","t2"],"active":"t2"}}],[0.5,{"leaf":"t3"}]]},
                 "restore":{"row":[[0.5,{"leaf":"t1"}],[0.5,{"leaf":"t2"}]]},
                 "pin":null,"flagged":true,"active":true},
                {"name":"old","selected":"t1","split":null,"pin":null},
                {"name":"badpin","selected":"t1","stack":true,"split":null,
                 "pin":{"machine":"local","space":"main","address":"","name":"x"}},
                {"name":"badbool","selected":"t1","stack":"yes","split":null,"pin":null}
            ]}"#,
        )
        .unwrap();
        cfg.apply_settings(&settings);
        assert_eq!(cfg.layout_tabs.len(), 3,
            "empty-address pin row rejected: {:?}", cfg.report.errors);
        assert!(cfg.layout_tabs[0].flagged);
        assert!(cfg.layout_tabs[0].active, "last-active marker parsed");
        assert_eq!(cfg.layout_tabs[0].stack, Some(false));
        assert!(cfg.layout_tabs[0].split.as_ref().unwrap().to_string().contains("\"stack\""),
            "stack node tree parsed (refs #723)");
        assert!(cfg.layout_tabs[0].restore.is_some(),
            "pre-stack restore tree parsed (refs #723)");
        assert!(!cfg.layout_tabs[1].flagged, "legacy row ordinary");
        assert_eq!(cfg.layout_tabs[1].stack, None,
            "legacy row without stack takes stack_default on restore");
        assert_eq!(cfg.layout_tabs[2].stack, None,
            "non-boolean stack treated as absent");
        assert!(cfg.report.errors.iter().any(|e| e.contains("valid pin address")),
            "{:?}", cfg.report.errors);
        assert!(cfg.report.errors.iter().any(|e| e.contains("must be boolean")),
            "{:?}", cfg.report.errors);
        let dir = tmp("flag631");
        let path = dir.join("settings.json");
        write(&path, "{\"sidebar_width\":24}\n");
        let cfg = Config {
            persist_path: Some(path.clone()),
            ..cfg
        };
        cfg.persist_layout_tabs(&cfg.layout_tabs.clone()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"flagged\": true"), "{text}");
        assert!(text.contains("\"active\": true"), "{text}");
        assert!(text.contains("\"restore\""), "restore persisted: {text}");
        assert!(text.contains("\"sidebar_width\": 24"), "keys preserved: {text}");
    }

    #[test]
    fn worktrees_directory_setting_applied() {
        // Upstream worktrees.directory: absolute as-is,
        // relative against rtui home, bad shapes reported.
        let mut cfg = Config::default();
        cfg.rtui_home = PathBuf::from("/tmp/rtui-home");
        let settings: Map<String, Value> = serde_json::from_str(
            r#"{"worktrees":{"directory":"/data/wt"}}"#,
        )
        .unwrap();
        cfg.apply_settings(&settings);
        assert_eq!(
            cfg.worktrees_directory.as_deref(),
            Some(Path::new("/data/wt"))
        );
        assert!(cfg.report.applied.contains(&"worktrees".to_string()));
        assert!(!cfg.report.recognized.contains(&"worktrees".to_string()));

        let mut cfg = Config::default();
        cfg.rtui_home = PathBuf::from("/tmp/rtui-home");
        let settings: Map<String, Value> = serde_json::from_str(
            r#"{"worktrees":{"directory":"wt","bogus":1}}"#,
        )
        .unwrap();
        cfg.apply_settings(&settings);
        assert_eq!(
            cfg.worktrees_directory.as_deref(),
            Some(Path::new("/tmp/rtui-home/wt"))
        );
        assert!(cfg
            .report
            .errors
            .iter()
            .any(|e| e.contains("worktrees.bogus")));

        let mut cfg = Config::default();
        let settings: Map<String, Value> =
            serde_json::from_str(r#"{"worktrees":"/data/wt"}"#).unwrap();
        cfg.apply_settings(&settings);
        assert!(cfg.worktrees_directory.is_none());
        assert!(cfg
            .report
            .errors
            .iter()
            .any(|e| e.contains("worktrees must be an object")));
    }

    /// Upstream `core` setting (herdr-app settings.rs
    /// ConnectionChoices; upstream test
    /// `connection_choices_come_from_settings` parses
    /// {"core":"/opt/herdr/hc"}): rtui settings win; else
    /// ONLY the core key is read from the herdr-app home
    /// (connection info), other app-home keys stay
    /// import-only (#132).
    #[test]
    fn core_setting_from_rtui_and_app_home() {
        let app = tmp("core-app");
        let rtui = tmp("core-rtui");
        write(
            &app.join("settings.json"),
            r##"{"core":"/opt/herdr/hc","theme":"ink","session":"app"}"##,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(app.clone()),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert_eq!(cfg.core.as_deref(), Some("/opt/herdr/hc"));
        assert!(
            cfg.core_source.as_deref().unwrap().contains("herdr-app home"),
            "{:?}",
            cfg.core_source
        );
        // Other app-home keys are still not layered.
        assert_ne!(cfg.session.as_deref(), Some("app"));
        // Rtui settings core wins over app-home core.
        write(&rtui.join("settings.json"), r#"{"core":"~/bin/herdr-core"}"#);
        let cfg = Config::load(&Overrides {
            app_home: Some(app),
            rtui_home: Some(rtui),
            ..Default::default()
        });
        assert_eq!(cfg.core.as_deref(), Some("~/bin/herdr-core"));
        assert_eq!(cfg.core_source.as_deref(), Some("settings.json"));
        assert!(!cfg.report.unknown.contains(&"core".to_string()));
    }

    #[test]
    fn config_rows_636() {
        // Rows: editable scalars with effective value +
        // source, restart labelled, complex read-only.
        let rtui = tmp("config636");
        write(
            &rtui.join("settings.json"),
            r##"{"theme":"paper","icons":"ascii","motion":false,"unknown_keep":123,"colors":{"accent":"#112233"}}"##,
        );
        let cfg = Config::load(&Overrides {
            app_home: Some(rtui.join("app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        let rows = cfg.config_rows();
        let row = |k: &str| rows.iter().find(|r| r.key == k).unwrap().clone();
        assert_eq!(row("theme").value, "paper");
        assert_eq!(row("theme").source, "settings");
        assert!(row("theme").editable);
        assert_eq!(row("icons").value, "ascii");
        assert_eq!(row("motion").value, "false");
        assert_eq!(row("which_key").source, "default");
        assert!(row("start_mode").restart);
        assert!(!row("colors").editable);
        assert_eq!(row("colors").hint, "edit settings.json");
        assert!(!row("knownAgents").editable);
        // CLI source wins and is named.
        let cfg_cli = Config::load(&Overrides {
            app_home: Some(rtui.join("app")),
            rtui_home: Some(rtui.clone()),
            theme: Some("ink".into()),
            ..Default::default()
        });
        let rows = cfg_cli.config_rows();
        let theme = rows.iter().find(|r| r.key == "theme").unwrap();
        assert_eq!(theme.value, "ink");
        assert_eq!(theme.source, "CLI");
        assert!(theme.hint.contains("CLI wins"), "{}", theme.hint);
        // Validate: ok / invalid lists allowed / unknown
        // names closest / complex read-only.
        assert_eq!(
            cfg.validate_config_value("theme", "paper").unwrap(),
            Value::from("paper")
        );
        assert_eq!(
            cfg.validate_config_value("motion", "true").unwrap(),
            Value::from(true)
        );
        assert_eq!(
            cfg.validate_config_value("sidebar_width", "24").unwrap(),
            Value::from(24)
        );
        let err = cfg.validate_config_value("theme", "bogus").unwrap_err();
        assert!(err.contains("allowed:"), "{err}");
        assert!(err.contains("paper"), "{err}");
        let err = cfg.validate_config_value("them", "paper").unwrap_err();
        assert!(err.contains("closest: theme"), "{err}");
        let err = cfg.validate_config_value("colors", "x").unwrap_err();
        assert!(err.contains("edit settings.json"), "{err}");
        let err = cfg
            .validate_config_value("sidebar_width", "99")
            .unwrap_err();
        assert!(err.contains("16-60"), "{err}");
        // Persist preserves unknown keys.
        cfg.persist_setting("icons", Value::from("unicode")).unwrap();
        let text = fs::read_to_string(rtui.join("settings.json")).unwrap();
        assert!(text.contains("unknown_keep"), "{text}");
        assert!(text.contains("\"icons\": \"unicode\""), "{text}");
        // Invalid existing file: read-only reason, never
        // clobbered.
        write(&rtui.join("settings.json"), "not json {");
        let cfg_bad = Config::load(&Overrides {
            app_home: Some(rtui.join("app")),
            rtui_home: Some(rtui.clone()),
            ..Default::default()
        });
        assert!(cfg_bad
            .config_read_only_reason()
            .unwrap()
            .contains("not a JSON object"));
        assert!(cfg_bad
            .persist_setting("theme", Value::from("ink"))
            .is_err());
        assert_eq!(
            fs::read_to_string(rtui.join("settings.json")).unwrap(),
            "not json {"
        );
        // --no-config read-only.
        let cfg_nc = Config::load(&Overrides {
            no_config: true,
            ..Default::default()
        });
        assert_eq!(
            cfg_nc.config_read_only_reason().as_deref(),
            Some("read-only · --no-config")
        );
        // Prefix validation (refs #787 slice 2): ctrl+a
        // ok + normalized, plain key and the Ctrl+g lock
        // chord refused by name, /config parity.
        assert_eq!(validate_prefix("ctrl+a").unwrap(), "ctrl+a");
        assert_eq!(validate_prefix("Ctrl-A").unwrap(), "ctrl+shift+a");
        assert_eq!(validate_prefix("alt+j").unwrap(), "alt+j");
        assert_eq!(
            cfg.validate_config_value("prefix", "ctrl+a").unwrap(),
            Value::from("ctrl+a")
        );
        for bad in ["a", "shift+a", "ctrl+g", "prefix+q", "ctrl", ""] {
            let err = validate_prefix(bad).unwrap_err();
            assert!(err.contains("refused"), "{bad}: {err}");
        }
        assert!(validate_prefix("ctrl+g")
            .unwrap_err()
            .contains("lock toggle"));
        assert!(validate_prefix("a")
            .unwrap_err()
            .contains("steal typing"));
        // Reset removes only that key, unknown preserved;
        // no file = nothing created.
        let rtui2 = tmp("config787s2");
        let cfg2 = Config::load(&Overrides {
            app_home: Some(rtui2.join("app")),
            rtui_home: Some(rtui2.clone()),
            ..Default::default()
        });
        cfg2.remove_setting("theme").unwrap();
        assert!(!rtui2.join("settings.json").exists());
        write(
            &rtui2.join("settings.json"),
            r##"{"theme":"paper","unknown_keep":123,"prefix":"ctrl+a"}"##,
        );
        cfg2.remove_setting("theme").unwrap();
        let raw: Value = serde_json::from_str(
            &fs::read_to_string(rtui2.join("settings.json")).unwrap(),
        )
        .unwrap();
        assert!(raw.get("theme").is_none(), "{raw}");
        assert_eq!(raw["unknown_keep"], 123);
        assert_eq!(raw["prefix"], "ctrl+a");
        // Keys path.
        assert_eq!(cfg.keys_path(), Some(rtui.join("keys.json")));
    }

}
