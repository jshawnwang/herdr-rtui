//! convert-mod: convert a herdr-app mod (gpui-kit / gpui-base
//! fluent style) into a ratatui-shell mod for herdr-rtui, with
//! a report listing what is Supported / Converted /
//! Approximated / Not supported — each with line numbers and a
//! suggested replacement where one exists. Nothing is silently
//! dropped: unsupported chain links are removed or commented
//! out with a `TODO(convert-mod)` marker, and every finding is
//! in the report.
//!
//! This is a masked-source scanner, not a full JS parser: a
//! lexer blanks string/comment/regex/template-literal
//! contents (state carried across lines, template `${}` code
//! visible), then imports, fluent method calls, and known
//! herdr / cx API calls are classified and removed by exact
//! byte span — unrelated code on the line survives, local
//! functions are never deleted, and `-o`/`--report` refuse
//! to overwrite the input or each other (atomic writes). The runtime compat layer (ratatui-shell)
//! already runs most herdr-app-style mods as-is; this tool is
//! for auditing a mod before porting it, and for rewriting
//! gpui imports to `ratatui-shell`.
//!
//! Usage:
//!
//! ```text
//! convert-mod <input.js> [-o <output.js>] [--report <file>] [--json]
//! ```
//! Without `-o`, converted source goes to stdout and the report
//! to stderr. With `-o`, the report goes to stdout (or
//! `--report`). Exit code: 0 = nothing unsupported,
//! 2 = unsupported findings present, 1 = usage / IO error.//!
//! Principle: Honesty.
//! Class: generic-adoptable.
//! Boundary: converter reports supported/converted/approximated/not-supported with line numbers; nothing is silently dropped.
//! Stock upstream: works — audits herdr-app mods against the rtui surface.

use std::collections::BTreeMap;
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    Supported,
    Converted,
    Approximated,
    NotSupported,
}

impl Category {
    fn title(self) -> &'static str {
        match self {
            Category::Supported => "Supported",
            Category::Converted => "Converted",
            Category::Approximated => "Approximated",
            Category::NotSupported => "Not supported",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Category::Supported => "supported",
            Category::Converted => "converted",
            Category::Approximated => "approximated",
            Category::NotSupported => "not_supported",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Finding {
    category: Category,
    item: String,
    lines: Vec<usize>,
    note: String,
}

struct Report {
    findings: Vec<Finding>,
}

impl Report {
    fn add(&mut self, category: Category, item: &str, line: usize, note: &str) {
        if let Some(f) = self
            .findings
            .iter_mut()
            .find(|f| f.category == category && f.item == item)
        {
            if !f.lines.contains(&line) {
                f.lines.push(line);
            }
            return;
        }
        self.findings.push(Finding {
            category,
            item: item.to_string(),
            lines: vec![line],
            note: note.to_string(),
        });
    }
    fn count(&self, category: Category) -> usize {
        self.findings.iter().filter(|f| f.category == category).count()
    }
    /// Computed universal verdict note (refs #692 slice 4):
    /// converter-scan scope only; the earned verdict comes
    /// from verify (registry + vocabulary + trace), never
    /// from the author or this note alone.
    fn verdict_note(&self) -> &'static str {
        if self.count(Category::NotSupported) > 0 {
            "Partial cap (not-supported findings; computed by verify, converter-scan scope)"
        } else if self.count(Category::Approximated) > 0 {
            "Compatible (approximated findings; computed by verify, converter-scan scope)"
        } else {
            "Full in converter-scan scope (computed by verify)"
        }
    }
    /// Universal sidecar (herdr.universal.json, schema
    /// compat/manifest-schema.json): declarative renderer,
    /// no panel.html, no author-declared verdict.
    fn sidecar_json(&self) -> String {
        "{\"version\": 1, \"renderers\": [\"declarative\", \"tui\"], \"ui\": {\"vocabulary\": 1}}\n"
            .to_string()
    }
    fn render_text(&self, input_name: &str) -> String {
        let mut out = format!("convert-mod report for {input_name}\n");
        for cat in [
            Category::Supported,
            Category::Converted,
            Category::Approximated,
            Category::NotSupported,
        ] {
            let items: Vec<&Finding> =
                self.findings.iter().filter(|f| f.category == cat).collect();
            out.push_str(&format!("\n{} ({})\n", cat.title(), items.len()));
            if items.is_empty() {
                out.push_str("  (none)\n");
            }
            for f in items {
                let lines: Vec<String> =
                    f.lines.iter().take(8).map(|l| l.to_string()).collect();
                let more = if f.lines.len() > 8 {
                    format!(" +{} more", f.lines.len() - 8)
                } else {
                    String::new()
                };
                out.push_str(&format!(
                    "  line {}{}: {} — {}\n",
                    lines.join(", "),
                    more,
                    f.item,
                    f.note
                ));
            }
        }
        out.push_str(&format!(
            "\nsummary: {} supported, {} converted, {} approximated, {} not supported\n",
            self.count(Category::Supported),
            self.count(Category::Converted),
            self.count(Category::Approximated),
            self.count(Category::NotSupported),
        ));
        out.push_str(&format!(
            "universal verdict note: {}\n",
            self.verdict_note()
        ));
        out
    }
    fn render_json(&self, input_name: &str) -> String {
        fn esc(s: &str) -> String {
            let mut out = String::new();
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '"' => out.push_str("\\\""),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if (c as u32) < 0x20 => {
                        out.push_str(&format!("\\u{:04x}", c as u32))
                    }
                    c => out.push(c),
                }
            }
            out
        }
        let mut by_cat: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for f in &self.findings {
            let lines: Vec<String> = f.lines.iter().map(|l| l.to_string()).collect();
            by_cat.entry(f.category.key()).or_default().push(format!(
                "{{\"item\":\"{}\",\"lines\":[{}],\"note\":\"{}\"}}",
                esc(&f.item),
                lines.join(","),
                esc(&f.note)
            ));
        }
        let mut parts = Vec::new();
        for cat in [
            Category::Supported,
            Category::Converted,
            Category::Approximated,
            Category::NotSupported,
        ] {
            let items = by_cat.get(cat.key()).cloned().unwrap_or_default();
            parts.push(format!("\"{}\":[{}]", cat.key(), items.join(",")));
        }
        format!(
            "{{\"input\":\"{}\",{},\"universal_verdict_note\":\"{}\"}}",
            esc(input_name),
            parts.join(","),
            esc(self.verdict_note())
        )
    }
}

/// Fluent methods that work as-is in cells.
const SUPPORTED_METHODS: &[&str] = &[
    "child", "children", "when", "content", "header", "footer",
    "panel", "trigger", "fallback", "on_click", "id",
];
/// Style methods approximated as cells / weights / colors.
const APPROX_METHODS: &[(&str, &str)] = &[
    ("gap", "pixels -> cells (~8px/cell)"),
    ("p", "pixels -> cell padding"),
    ("px", "pixels -> cell padding"),
    ("py", "pixels -> at most 1 cell row"),
    ("pt", "pixels -> at most 1 cell row"),
    ("pb", "pixels -> at most 1 cell row"),
    ("pl", "pixels -> cell padding"),
    ("pr", "pixels -> cell padding"),
    ("m", "margin ignored in cell layout"),
    ("mt", "margin ignored in cell layout"),
    ("mb", "margin ignored in cell layout"),
    ("ml", "margin ignored in cell layout"),
    ("mr", "margin ignored in cell layout"),
    ("flex", "flex container; direction from v_flex/h_flex"),
    ("border_t", "cell border box"),
    ("border_b", "cell border box"),
    ("border_l", "cell border box"),
    ("border_r", "cell border box"),
    ("overflow_y_scrollbar", "cells clip; no scrollbar"),
    ("overflow_x_scrollbar", "cells clip; no scrollbar"),
    ("overflow_scroll", "cells clip"),
    ("spin", "no animation in cells; static"),
    ("paint_path", "PathBuilder path captured to canvas (kitty pixels / braille fallback); uniform-scale letterbox, gradients degrade to first color"),
    ("move_to", "path command captured for canvas"),
    ("line_to", "path command captured for canvas"),
    ("curve_to", "quadratic curve flattened to canvas"),
    ("quad_to", "quadratic curve flattened to canvas"),
    ("quadratic_curve_to", "quadratic curve flattened to canvas"),
    ("cubic_to", "cubic curve flattened to canvas"),
    ("cubic_bezier_to", "cubic curve flattened to canvas"),
    ("cubic_curve_to", "cubic curve flattened to canvas"),
    ("bezier_to", "cubic curve flattened to canvas"),
    ("add_polygon", "polygon captured for canvas"),
    ("add_circle", "circle approximated as canvas polygon"),
    ("add_ellipse", "ellipse approximated as canvas polygon"),
    ("add_rect", "rect captured for canvas"),
    ("linear_gradient", "gradient degrades to first stop color in cells"),
    ("checkerboard", "checkerboard degrades to first color in cells"),
    ("mx", "margin ignored in cell layout"),
    ("my", "margin ignored in cell layout"),
    ("flex_1", "flex weight 3"),
    ("flex_grow", "flex weight"),
    ("flex_none", "weight 1 (no fixed size)"),
    ("flex_auto", "weight 1"),
    ("flex_shrink", "ignored; cells clip"),
    ("flex_col", "div becomes v_flex"),
    ("flex_row", "div becomes h_flex"),
    ("w", "width -> flex weight"),
    ("h", "height -> flex weight"),
    ("size", "size -> flex weight"),
    ("w_full", "weight 5"),
    ("h_full", "weight 5"),
    ("size_full", "weight 5"),
    ("min_w", "ignored"),
    ("min_h", "ignored"),
    ("max_w", "ignored"),
    ("max_h", "ignored"),
    ("bg", "hex background color on cells"),
    ("text_color", "hex foreground color on cells"),
    ("border_color", "foreground color"),
    ("border", "cell border box"),
    ("font_bold", "bold cells"),
    ("font_semibold", "bold cells"),
    ("font_extrabold", "bold cells"),
    ("font_black", "bold cells"),
    ("font_light", "dim cells"),
    ("font_thin", "dim cells"),
    ("font_medium", "normal weight"),
    ("font_family", "ignored; terminal font"),
    ("font_weight", ">=600 bold"),
    ("italic", "italic cells"),
    ("underline", "underlined cells"),
    ("text_size", ">=16 bold, <=11 dim"),
    ("truncate", "cells clip"),
    ("overflow_hidden", "cells clip"),
    ("items_center", "alignment ignored"),
    ("items_start", "alignment ignored"),
    ("items_end", "alignment ignored"),
    ("justify_center", "alignment ignored"),
    ("justify_start", "alignment ignored"),
    ("justify_end", "alignment ignored"),
    ("justify_between", "alignment ignored"),
    ("selected", "bold when selected"),
    ("checked", "bold when checked"),
    ("disabled", "dim when disabled"),
    ("accessibility_label", "ignored; no a11y tree in cells"),
    ("role", "ignored; no a11y tree in cells"),
    ("rounded", "╭╮╰╯ border corners; borderless unchanged"),
    ("opacity", "fg blend toward bg/backdrop, dim fallback"),
    ("hover", "style closure captured, painted pointer-over"),
    ("cursor_pointer", "hover highlight affordance in cells"),
];
/// Methods with no cell equivalent. Removed/commented in output.
const UNSUPPORTED_METHODS: &[(&str, &str)] = &[
    ("active", "no active state in cells"),
    ("on_mouse_down", "only on_click is dispatched; use on_click"),
    ("on_mouse_up", "only on_click is dispatched; use on_click"),
    ("on_mouse_down_out", "only on_click is dispatched"),
    ("on_mouse_move", "no mouse-move events in cells"),
    ("on_key_down", "host owns keys (j/k/Enter/Esc/q/r)"),
    ("on_key_up", "host owns keys"),
    ("on_scroll_wheel", "no scroll events; use pty_pane scroll"),
    ("on_hover", "no hover events in cells"),
    ("tooltip", "no tooltips in cells; put text inline"),
    ("shadow", "no shadows in cells"),
    ("shadow_sm", "no shadows in cells"),
    ("shadow_md", "no shadows in cells"),
    ("shadow_lg", "no shadows in cells"),
    ("absolute", "no absolute positioning; use flex layout"),
    ("relative", "no relative positioning; use flex layout"),
    ("inset_0", "no absolute positioning; use flex layout"),
    ("track_focus", "host owns focus"),
    ("tab_index", "host owns focus order"),
];
/// herdr module functions: (name, category, note).
const HERDR_APIS: &[(&str, Category, &str)] = &[
    ("terminals", Category::Supported, "label/detail/address/output + name/title/status aliases"),
    ("machines", Category::Approximated, "label/detail plus name/layout fields"),
    ("agents", Category::Approximated, "derived from terminals; pane/space/tab synthesized"),
    ("spaces", Category::Approximated, "one synthetic space; terminals as tabs"),
    ("panes", Category::Approximated, "derived from terminals; cwd/branch null"),
    ("props", Category::Approximated, "overlay spec props + overlay id for overlay mods; {} for the strip mod"),
    ("theme", Category::Approximated, "fixed rtui palette, same token names"),
    ("platform", Category::Supported, "returns \"rtui\"; branch on it"),
    ("capabilities", Category::Supported, "surface + registry/vocabulary capability map (refs #692); verdict computed by verify"),
    ("focused", Category::Approximated, "bool in rtui, object|null in herdr-app"),
    ("selected", Category::Supported, "selected terminal address"),
    ("source", Category::Supported, "snapshot source label"),
    ("live", Category::Supported, "live vs demo data"),
    ("changelog", Category::Supported, "embedded changelog entries, newest first"),
    ("action", Category::Supported, "named mod action for buttons/hotkeys"),
    ("hotkey", Category::Supported, "register a mod hotkey"),
    ("shared", Category::Approximated, "in-memory, not persisted"),
    ("setShared", Category::Approximated, "in-memory, re-renders this mod"),
    ("checking", Category::Supported, "always false"),
    ("run", Category::NotSupported, "app commands do not exist in rtui; use on_click actions refresh/quit"),
    ("exec", Category::Approximated, "upstream shape: argv only, real env, {code,stdout,stderr} + truncated flag, 8 MiB/stream cap, timeout 30s default/600s cap, max 4 concurrent; options.on rejected (#71), demo/snapshot/check reject (#353)"),
    ("hc", Category::Supported, "argv form execs discovered hc like upstream (30s, 8MiB/stream, check runs real; demo/snapshot reject); typed form is an rtui extension"),
    ("worktree", Category::Approximated, "typed create/list/remove/collect only; repo host-derived from selected terminal cwd, path/branch from job/worker slugs, per-action timeout + 256 KiB result caps, rejects in demo/snapshot"),
    ("bundle", Category::Supported, "rtui-only typed bundle self-upgrade primitives (#537): fetch https-only + sha256 + extract tar.gz jail + flip/swap, paths jailed to params.root, rejects in demo/snapshot/check; no upstream equivalent"),
    ("llmComplete", Category::Approximated, "typed configured provider/model only (OpenAI-compatible/Anthropic/mock), keys host-side via api_key_env, budgets + allowlist, structured value + usage/cost, rejects in demo/snapshot; no generic fetch, non-streaming (#222)"),
    ("webPublish", Category::Supported, "rtui-only: publish plan items to daemon brain / web Plan page, replace-by-source stable id, caps + ttl stale, rejects in demo/snapshot/check; no upstream equivalent (#794)"),
    ("webWaitAction", Category::Supported, "rtui-only: wait for declared plan action click from web, one click wins; no upstream equivalent (#794)"),
    ("httpGet", Category::Supported, "rtui-only: GET-only JSON fetch, token by env-var name host-side, https/http-loopback, no redirects, 2MiB cap, rejects in demo/snapshot/check; no upstream equivalent (#795)"),
    ("webAckAction", Category::Supported, "rtui-only: ack delivered plan action; no upstream equivalent (#794)"),
    ("readTextFile", Category::Approximated, "guarded read under workdir/config roots, 64 KiB cap, promise of text"),
    ("workdir", Category::Supported, "selected terminal cwd (or labelled process cwd; demo fixture)"),
    ("files", Category::Supported, "list workdir entries {name,path,is_dir,size}, read-only, capped"),
    ("readFile", Category::Supported, "guarded text read {path,text,size,truncated}, 64 KiB cap"),
    ("gitStatus", Category::Supported, "branch + porcelain entries for the workdir"),
    ("gitDiff", Category::Supported, "unstaged diff lines {kind,text}, capped"),
    ("writeTextFile", Category::NotSupported, "no file access from rtui mods"),
    ("knownAgents", Category::NotSupported, "use agents()"),
    ("pickFolder", Category::NotSupported, "no file picker in a terminal client"),
    ("pickFiles", Category::NotSupported, "no file picker in a terminal client"),
    ("openOverlay", Category::Approximated, "dialog/popup/window overlays in cells (#192); gesture-bound (click/hotkey handler), px sizes map ~8px/cell, spec.layout not supported yet"),
    ("closeOverlay", Category::Supported, "closes by id; mods close themselves via closeOverlay(props().overlay)"),
    ("notify", Category::Approximated, "status bar + bell/OSC 9, rate-limited/coalesced (1 per 2 s), no gesture needed; not an OS toast"),
    ("playSound", Category::Approximated, "no-op"),
    ("nextCommand", Category::NotSupported, "host owns keys"),
    ("watchFolder", Category::NotSupported, "use setInterval polling of snapshot data"),
    ("terminalRows", Category::NotSupported, "use pty_pane / terminal output lines"),
    ("setWindowTitle", Category::Approximated, "no-op"),
    ("setBadge", Category::Approximated, "status-bar badge slot, not a dock icon (refs #355): text capped at 4 cells, control chars stripped, last call wins, owner close clears (pinned mods retain their badge on the pinned button across hide/switch/off, refs #557), click opens/focuses the owning mod, semantic glyphs coloured (! amber, × red, ●/✓ green, ○ dim)"),
    ("setAgentOrder", Category::Approximated, "no-op; sidebar order is host-owned"),
    ("window", Category::Approximated, "always null"),
    ("layouts", Category::Approximated, "always []"),
    ("layout", Category::Approximated, "always null"),
    ("commands", Category::Approximated, "always []"),
    ("keys", Category::Approximated, "always []"),
    ("fonts", Category::Approximated, "always []"),
    ("settings", Category::Approximated, "only {prefix} in rtui"),
    ("home", Category::Supported, "user home directory (real in demo/check/snapshot too)"),
    ("username", Category::Supported, "rtui extension (refs #766): bare OS account name from the OS account database, never env; real in demo/check/snapshot/headless too, empty when unknown; no upstream equivalent"),
    ("exeDir", Category::Supported, "rtui extension (refs #796): directory of the running herdr-rtui binary; real in demo/check/snapshot/headless too, empty when unknown; no upstream equivalent"),
    ("appHome", Category::Approximated, "always empty string"),
];
/// JS builtins / common methods never classified.
const BUILTIN_METHODS: &[&str] = &[
    "map", "filter", "forEach", "find", "findIndex", "some", "every",
    "reduce", "slice", "splice", "join", "split", "trim", "replace",
    "replaceAll", "includes", "indexOf", "startsWith", "endsWith",
    "toString", "toLowerCase", "toUpperCase", "push", "pop", "shift",
    "unshift", "sort", "reverse", "keys", "values", "entries", "then",
    "catch", "finally", "test", "exec", "match", "padStart", "padEnd",
    "repeat", "charAt", "substring", "concat", "flat", "flatMap",
    "fill", "at", "log", "warn", "error", "stringify", "parse",
    "now", "random", "floor", "ceil", "round", "min", "max", "abs",
    "get", "set", "has", "delete", "add", "clear", "notify", "spawn",
    "sleep", "timer", "after", "every", "render", "init", "update",
    "close", "focus", "release", "set_props", "cancel", "is_done",
    "stop_propagation", "focus_handle", "isArray", "on", "value",
    "set_value", "set_selected_range", "blur", "getItem", "setItem",
    "removeItem", "scroll_to_item", "scroll_to", "offset",
    "viewport_size", "vertical", "horizontal",
    "build", "fill", "stroke",
];

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '$'
}
fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// Blank out string/comment contents for detection, preserving
/// byte length and line structure (indices into the scrubbed
/// line are used to edit the original, so a multi-byte char in
/// a string must blank to the same number of bytes).
/// Strip line terminators / control chars from a label echoed
/// into a `//` header comment or report, so a filename like
/// "x.js\nprocess.exit();//" cannot inject JS (#85).
fn sanitize_label(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
            '?'
        } else {
            c
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Prev {
    Start,
    Operand,
    Operator,
}

enum Frame {
    /// Code; Some(depth) when inside a template `${ ... }`.
    Code(Option<usize>),
    BlockComment,
    LineComment,
    Str(char),
    Template,
    Regex(bool), // in character class
}

/// Mask string/comment/regex/template-literal contents with
/// spaces, preserving byte length and newlines, carrying
/// state across lines (#85: the old per-line scrub edited
/// lines inside multi-line strings/comments and let escaped
/// quotes end paren spans early). Code inside template
/// `${ ... }` stays visible. Delimiters stay visible.
/// Indices into the masked text are valid in the original.
fn mask_source(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars: Vec<(usize, char)> = src.char_indices().collect();
    chars.push((src.len(), '\0'));
    let mut i = 0usize;
    let mut stack: Vec<Frame> = vec![Frame::Code(None)];
    let mut prev = Prev::Start;
    let blank = |out: &mut String, c: char| {
        if c == '\n' {
            out.push('\n');
        } else {
            out.extend(std::iter::repeat_n(' ', c.len_utf8()));
        }
    };
    // Shebang.
    if src.starts_with("#!") {
        while i < chars.len() - 1 && chars[i].1 != '\n' {
            blank(&mut out, chars[i].1);
            i += 1;
        }
    }
    while i < chars.len() - 1 {
        let c = chars[i].1;
        let next = chars[i + 1].1;
        match stack.last_mut().unwrap() {
            Frame::LineComment => {
                if c == '\n' {
                    stack.pop();
                    out.push('\n');
                } else {
                    blank(&mut out, c);
                }
                i += 1;
            }
            Frame::BlockComment => {
                if c == '*' && next == '/' {
                    out.push_str("*/");
                    stack.pop();
                    i += 2;
                } else {
                    blank(&mut out, c);
                    i += 1;
                }
            }
            Frame::Str(q) => {
                let q = *q;
                if c == '\\' && next != '\0' {
                    blank(&mut out, c);
                    blank(&mut out, next);
                    i += 2;
                } else if c == q {
                    out.push(c);
                    stack.pop();
                    prev = Prev::Operand;
                    i += 1;
                } else if c == '\n' {
                    // Unterminated string: reset at EOL rather
                    // than masking the rest of the file.
                    stack.pop();
                    out.push('\n');
                    prev = Prev::Operator;
                    i += 1;
                } else {
                    blank(&mut out, c);
                    i += 1;
                }
            }
            Frame::Template => {
                if c == '\\' && next != '\0' {
                    blank(&mut out, c);
                    blank(&mut out, next);
                    i += 2;
                } else if c == '`' {
                    out.push(c);
                    stack.pop();
                    prev = Prev::Operand;
                    i += 1;
                } else if c == '$' && next == '{' {
                    out.push_str("${");
                    stack.push(Frame::Code(Some(0)));
                    prev = Prev::Start;
                    i += 2;
                } else {
                    blank(&mut out, c);
                    i += 1;
                }
            }
            Frame::Regex(in_class) => {
                let in_class = *in_class;
                if c == '\\' && next != '\0' {
                    blank(&mut out, c);
                    blank(&mut out, next);
                    i += 2;
                } else if c == '[' && !in_class {
                    if let Some(Frame::Regex(ic)) = stack.last_mut() {
                        *ic = true;
                    }
                    blank(&mut out, c);
                    i += 1;
                } else if c == ']' && in_class {
                    if let Some(Frame::Regex(ic)) = stack.last_mut() {
                        *ic = false;
                    }
                    blank(&mut out, c);
                    i += 1;
                } else if c == '/' && !in_class {
                    out.push(c);
                    stack.pop();
                    i += 1;
                    // Flags.
                    while i < chars.len() - 1 && is_ident(chars[i].1) {
                        out.push(chars[i].1);
                        i += 1;
                    }
                    prev = Prev::Operand;
                } else if c == '\n' {
                    stack.pop();
                    out.push('\n');
                    prev = Prev::Operator;
                    i += 1;
                } else {
                    blank(&mut out, c);
                    i += 1;
                }
            }
            Frame::Code(tpl_depth) => {
                let tpl_depth = *tpl_depth;
                if c == '/' && next == '/' {
                    out.push_str("//");
                    stack.push(Frame::LineComment);
                    i += 2;
                } else if c == '/' && next == '*' {
                    out.push_str("/*");
                    stack.push(Frame::BlockComment);
                    i += 2;
                } else if c == '"' || c == '\'' {
                    out.push(c);
                    stack.push(Frame::Str(c));
                    i += 1;
                } else if c == '`' {
                    out.push(c);
                    stack.push(Frame::Template);
                    i += 1;
                } else if c == '/' && prev != Prev::Operand {
                    out.push(c);
                    stack.push(Frame::Regex(false));
                    i += 1;
                } else if is_ident_start(c) {
                    let start = i;
                    while i < chars.len() - 1 && is_ident(chars[i].1) {
                        out.push(chars[i].1);
                        i += 1;
                    }
                    let word: String =
                        chars[start..i].iter().map(|(_, ch)| *ch).collect();
                    prev = if matches!(
                        word.as_str(),
                        "return" | "typeof" | "case" | "delete" | "void"
                            | "in" | "instanceof" | "new" | "throw" | "else"
                            | "do" | "yield" | "await" | "of"
                    ) {
                        Prev::Operator
                    } else {
                        Prev::Operand
                    };
                } else if c.is_ascii_digit() {
                    while i < chars.len() - 1 {
                        let ch = chars[i].1;
                        if ch.is_ascii_alphanumeric() || ch == '_' {
                            out.push(ch);
                            i += 1;
                        } else if ch == '.'
                            && chars[i + 1].1.is_ascii_digit()
                        {
                            out.push(ch);
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    prev = Prev::Operand;
                } else {
                    out.push(c);
                    i += 1;
                    match c {
                        '{' => {
                            if let Some(Frame::Code(Some(d))) =
                                stack.last_mut()
                            {
                                *d += 1;
                            }
                            prev = Prev::Operator;
                        }
                        '}' => {
                            if tpl_depth == Some(0) {
                                stack.pop();
                                prev = Prev::Operator;
                            } else {
                                if let Some(Frame::Code(Some(d))) =
                                    stack.last_mut()
                                {
                                    *d = d.saturating_sub(1);
                                }
                                prev = Prev::Operand;
                            }
                        }
                        ')' | ']' => prev = Prev::Operand,
                        c if c.is_whitespace() => {}
                        '+' | '-' if next == c => {
                            // ++/--: consume second char too.
                            out.push(next);
                            i += 1;
                            prev = Prev::Operand;
                        }
                        _ => prev = Prev::Operator,
                    }
                }
            }
        }
    }
    debug_assert_eq!(out.len(), src.len());
    out
}

fn skip_ws(masked: &str, mut pos: usize) -> usize {
    while pos < masked.len() && masked.as_bytes()[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

fn prev_nonspace(masked: &str, pos: usize) -> Option<usize> {
    let b = masked.as_bytes();
    let mut i = pos;
    while i > 0 {
        i -= 1;
        if !b[i].is_ascii_whitespace() {
            return Some(i);
        }
    }
    None
}

/// Matching delimiter in masked source (strings/comments/
/// regex already blanked). Returns end index (exclusive).
fn matching(masked: &str, open: usize, oc: u8, cc: u8) -> Option<usize> {
    let b = masked.as_bytes();
    let mut depth = 0i32;
    let mut i = open;
    while i < b.len() {
        if b[i] == oc {
            depth += 1;
        } else if b[i] == cc {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

fn ident_at(masked: &str, pos: usize) -> Option<(String, usize)> {
    let rest = &masked[pos..];
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    if !is_ident_start(first) {
        return None;
    }
    let mut end = first.len_utf8();
    for (i, c) in chars {
        if is_ident(c) {
            end = i + c.len_utf8();
        } else {
            break;
        }
    }
    Some((rest[..end].to_string(), pos + end))
}

/// Ident ending at or before `pos` (exclusive): (name, start).
fn ident_before(masked: &str, pos: usize) -> Option<(String, usize)> {
    let end = prev_nonspace(masked, pos)? + 1;
    let b = masked.as_bytes();
    let mut start = end;
    while start > 0 {
        let c = masked[..start].chars().next_back()?;
        if is_ident(c) {
            start -= c.len_utf8();
        } else {
            break;
        }
    }
    if start == end || !is_ident_start(masked[start..].chars().next()?) {
        return None;
    }
    let _ = b;
    Some((masked[start..end].to_string(), start))
}

struct Call {
    name: String,
    name_start: usize,
    /// Byte index of '.' (or '?' of '?.') for member calls.
    dot_start: Option<usize>,
    receiver: Option<(String, usize)>,
    close_end: usize,
}

/// All `name(...)` / `.name(...)` / `?.name(...)` calls in
/// masked source, including multi-line argument lists.
fn scan_calls(masked: &str) -> Vec<Call> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < masked.len() {
        let c = masked[pos..].chars().next().unwrap();
        if !is_ident_start(c) {
            pos += c.len_utf8();
            continue;
        }
        let (name, name_end) = ident_at(masked, pos).unwrap();
        let after = skip_ws(masked, name_end);
        let b = masked.as_bytes();
        let open = if after < b.len() && b[after] == b'(' {
            Some(after)
        } else if after + 2 < b.len()
            && &masked[after..after + 3] == "?.("
        {
            Some(after + 2)
        } else {
            None
        };
        if let Some(open) = open {
            if let Some(close_end) = matching(masked, open, b'(', b')') {
                let mut dot_start = None;
                let mut receiver = None;
                if let Some(p) = prev_nonspace(masked, pos) {
                    if b[p] == b'.' {
                        let q = prev_nonspace(masked, p);
                        dot_start = Some(match q {
                            Some(qi) if b[qi] == b'?' => qi,
                            _ => p,
                        });
                        receiver = ident_before(masked, dot_start.unwrap());
                    }
                }
                out.push(Call {
                    name,
                    name_start: pos,
                    dot_start,
                    receiver,
                    close_end,
                });
            }
        }
        pos = name_end;
    }
    out
}

/// End of a call plus any member/index/call chain glued to
/// it: `exec(x).then(..).catch(..)`, `exec(x).code`,
/// `exec(x)[0]`, `exec(x)()` — replacing only `exec(x)`
/// with `void 0` would leave `.then` orphaned (#85).
fn chain_end(masked: &str, mut end: usize) -> usize {
    loop {
        let p = skip_ws(masked, end);
        let b = masked.as_bytes();
        if p >= b.len() {
            return end;
        }
        let rest = &masked[p..];
        if rest.starts_with("?.[") || rest.starts_with('[') {
            let open = p + rest.find('[').unwrap();
            match matching(masked, open, b'[', b']') {
                Some(e) => end = e,
                None => return end,
            }
        } else if rest.starts_with("?.(") {
            match matching(masked, p + 2, b'(', b')') {
                Some(e) => end = e,
                None => return end,
            }
        } else if rest.starts_with('(') {
            match matching(masked, p, b'(', b')') {
                Some(e) => end = e,
                None => return end,
            }
        } else if rest.starts_with("?.") || rest.starts_with('.') {
            let name_pos = skip_ws(masked, p + if rest.starts_with("?.") { 2 } else { 1 });
            match ident_at(masked, name_pos) {
                Some((_, name_end)) => {
                    end = name_end;
                    let q = skip_ws(masked, end);
                    if q < b.len() && b[q] == b'(' {
                        if let Some(e) = matching(masked, q, b'(', b')') {
                            end = e;
                        }
                    } else if masked[q..].starts_with("?.(") {
                        if let Some(e) = matching(masked, q + 2, b'(', b')') {
                            end = e;
                        }
                    }
                }
                None => return end,
            }
        } else {
            return end;
        }
    }
}

struct Edit {
    start: usize,
    end: usize,
    replacement: String,
}

/// Replacement text plus the newlines the replaced span
/// contained, so line numbers / following `.chain` lines
/// stay put.
fn with_newlines(text: &str, span: &str) -> String {
    let mut s = text.to_string();
    for _ in 0..span.matches('\n').count() {
        s.push('\n');
    }
    s
}

/// Original span echoed inside a /* */ TODO comment;
/// escape the comment terminator so echoed code cannot
/// break out and inject live JS (#85).
fn comment_safe(span: &str) -> String {
    span.replace("*/", "* /")
}

fn apply_edits(src: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    for e in edits {
        if e.start < cursor {
            continue; // nested inside an earlier, larger edit
        }
        out.push_str(&src[cursor..e.start]);
        out.push_str(&e.replacement);
        cursor = e.end;
    }
    out.push_str(&src[cursor..]);
    out
}

/// String literal at `pos` in the original source:
/// (content, content_start, content_end). Template literals
/// without `${` count; others return None.
fn string_at(src: &str, pos: usize) -> Option<(String, usize, usize)> {
    let q = src[pos..].chars().next()?;
    if q != '"' && q != '\'' && q != '`' {
        return None;
    }
    let mut i = pos + q.len_utf8();
    let mut content = String::new();
    while i < src.len() {
        let c = src[i..].chars().next()?;
        if c == '\\' {
            let n = src[i + 1..].chars().next()?;
            content.push(n);
            i += 1 + n.len_utf8();
        } else if c == q {
            return Some((content, pos + q.len_utf8(), i));
        } else if q == '`' && c == '$' && src[i..].starts_with("${") {
            return None;
        } else if c == '\n' && q != '`' {
            return None;
        } else {
            content.push(c);
            i += c.len_utf8();
        }
    }
    None
}

fn approx_note(method: &str) -> Option<&'static str> {
    if let Some((_, note)) = APPROX_METHODS.iter().find(|(n, _)| *n == method) {
        return Some(note);
    }
    if method.starts_with("rounded_") {
        return Some("╭╮╰╯ border corners; borderless unchanged");
    }
    // Tailwind-suffix forms: gap_2, p_4, px_6, w_full, text_lg...
    if let Some((base, suffix)) = method.rsplit_once('_') {
        if APPROX_METHODS.iter().any(|(n, _)| *n == base)
            && (suffix.chars().all(|c| c.is_ascii_digit())
                || ["full", "px", "xs", "sm", "base", "lg", "xl", "0p5", "1p5", "2p5"]
                    .contains(&suffix))
        {
            return Some("tailwind scale -> cells");
        }
    }
    None
}

fn unsupported_note(method: &str) -> Option<&'static str> {
    if let Some((_, note)) = UNSUPPORTED_METHODS.iter().find(|(n, _)| *n == method) {
        return Some(note);
    }
    for prefix in ["shadow", "cursor_", "inset", "z_"] {
        if method.starts_with(prefix) {
            return Some("no cell equivalent; removed");
        }
    }
    None
}

pub(crate) struct Conversion {
    pub output: String,
    pub report: Report,
}

fn line_of(line_starts: &[usize], pos: usize) -> usize {
    match line_starts.binary_search(&pos) {
        Ok(i) => i + 1,
        Err(i) => i,
    }
}

/// Classify an imported module; queue a rewrite edit for
/// gpui modules. Returns true for "herdr".
fn classify_module(
    module: &str,
    line: usize,
    content: (usize, usize),
    report: &mut Report,
    edits: &mut Vec<Edit>,
) -> bool {
    match module {
        "gpui-kit" | "gpui-base" | "gpui" => {
            report.add(
                Category::Converted,
                &format!("import from \"{module}\""),
                line,
                "rewritten to \"ratatui-shell\" (runtime alias also works)",
            );
            edits.push(Edit {
                start: content.0,
                end: content.1,
                replacement: "ratatui-shell".to_string(),
            });
            false
        }
        "herdr" => {
            report.add(
                Category::Supported,
                "import from \"herdr\"",
                line,
                "snapshot bindings; see per-function findings",
            );
            true
        }
        "ratatui-shell" => {
            report.add(
                Category::Supported,
                "import from \"ratatui-shell\"",
                line,
                "native builders",
            );
            false
        }
        m if m.starts_with("./") || m.starts_with("../") => {
            report.add(
                Category::Supported,
                &format!("import from \"{m}\""),
                line,
                "relative imports hot-reload",
            );
            false
        }
        m if is_node_builtin(m) => {
            let (cat, note) = node_builtin_note(m);
            report.add(cat, &format!("import from \"{m}\""), line, note);
            false
        }
        m => {
            report.add(
                Category::NotSupported,
                &format!("import from \"{m}\""),
                line,
                "unknown module in rtui; available: herdr, ratatui-shell, gpui-kit, gpui-base, relative files",
            );
            false
        }
    }
}

/// Parse import-clause bindings: (named (orig, local) pairs,
/// default local, namespace local).
fn parse_bindings(
    clause: &str,
) -> (Vec<(String, String)>, Option<String>, Option<String>) {
    let mut named = Vec::new();
    let mut default = None;
    let mut namespace = None;
    let (outside, inside) = match (clause.find('{'), clause.rfind('}')) {
        (Some(o), Some(c)) if c > o => {
            (format!("{} {}", &clause[..o], &clause[c + 1..]),
             clause[o + 1..c].to_string())
        }
        _ => (clause.to_string(), String::new()),
    };
    for part in inside.split(',') {
        let words: Vec<&str> = part.split_whitespace().collect();
        let words: Vec<&str> =
            words.into_iter().filter(|w| *w != "type").collect();
        match words.as_slice() {
            [orig] => named.push((orig.to_string(), orig.to_string())),
            [orig, "as", local] => {
                named.push((orig.to_string(), local.to_string()))
            }
            _ => {}
        }
    }
    let mut it = outside.split_whitespace().peekable();
    while let Some(w) = it.next() {
        match w {
            "*" => {
                if it.next() == Some("as") {
                    namespace = it.next().map(|s| s.trim_end_matches(',').to_string());
                }
            }
            "as" | "," | "type" => {}
            name => {
                if default.is_none() {
                    default = Some(name.trim_end_matches(',').to_string());
                }
            }
        }
    }
    (named, default, namespace)
}

struct Imports {
    /// local name -> original herdr export name
    herdr_named: std::collections::HashMap<String, String>,
    /// local names bound to the whole herdr module
    herdr_namespace: std::collections::HashSet<String>,
    /// every local binding introduced by any import
    locals: std::collections::HashSet<String>,
}

/// Scan static / side-effect / multi-line / dynamic imports
/// and re-exports (#85: these were silently unconverted).
fn scan_imports(
    src: &str,
    masked: &str,
    line_starts: &[usize],
    report: &mut Report,
    edits: &mut Vec<Edit>,
) -> Imports {
    let mut imp = Imports {
        herdr_named: Default::default(),
        herdr_namespace: Default::default(),
        locals: Default::default(),
    };
    let mut pos = 0usize;
    while pos < masked.len() {
        let c = masked[pos..].chars().next().unwrap();
        if !is_ident_start(c) {
            pos += c.len_utf8();
            continue;
        }
        let (word, word_end) = ident_at(masked, pos).unwrap();
        let line = line_of(line_starts, pos);
        if word == "import" {
            let after = skip_ws(masked, word_end);
            if after < masked.len() && masked.as_bytes()[after] == b'(' {
                // Dynamic import.
                let arg = skip_ws(masked, after + 1);
                match string_at(src, arg) {
                    Some((module, cs, ce)) => {
                        classify_module(&module, line, (cs, ce), report, edits);
                    }
                    None => report.add(
                        Category::NotSupported,
                        "dynamic import()",
                        line,
                        "non-literal module left unchanged; rtui resolves herdr, ratatui-shell, gpui-kit, gpui-base, relative files",
                    ),
                }
            } else if after < masked.len() && masked.as_bytes()[after] == b'.' {
                // import.meta: nothing to convert.
            } else if let Some((module, cs, ce)) = string_at(src, after) {
                // Side-effect import.
                classify_module(&module, line, (cs, ce), report, edits);
            } else {
                // Static import clause ... from "module".
                let stmt_end = masked[word_end..]
                    .find(';')
                    .map(|i| word_end + i)
                    .unwrap_or(masked.len());
                let mut from_at = None;
                let mut p = word_end;
                while p < stmt_end {
                    let ch = masked[p..].chars().next().unwrap();
                    if is_ident_start(ch) {
                        let (w, we) = ident_at(masked, p).unwrap();
                        if w == "from" {
                            from_at = Some((p, we));
                            break;
                        }
                        p = we;
                    } else {
                        p += ch.len_utf8();
                    }
                }
                match from_at {
                    Some((from_start, from_end)) => {
                        let mpos = skip_ws(masked, from_end);
                        if let Some((module, cs, ce)) = string_at(src, mpos) {
                            let is_herdr = classify_module(
                                &module, line, (cs, ce), report, edits,
                            );
                            let clause = &masked[word_end..from_start];
                            let (named, default, namespace) =
                                parse_bindings(clause);
                            for (orig, local) in named {
                                imp.locals.insert(local.clone());
                                if is_herdr {
                                    imp.herdr_named.insert(local, orig);
                                }
                            }
                            for local in [default, namespace].into_iter().flatten() {
                                imp.locals.insert(local.clone());
                                if is_herdr {
                                    imp.herdr_namespace.insert(local);
                                }
                            }
                        }
                    }
                    None => report.add(
                        Category::NotSupported,
                        "import",
                        line,
                        "import without a module specifier left unchanged",
                    ),
                }
            }
        } else if word == "export" {
            // Only `export {..} from ".."` / `export * from ".."`.
            let after = skip_ws(masked, word_end);
            if after < masked.len()
                && matches!(masked.as_bytes()[after], b'{' | b'*')
            {
                let stmt_end = masked[word_end..]
                    .find(';')
                    .map(|i| word_end + i)
                    .unwrap_or(masked.len());
                let mut p = word_end;
                while p < stmt_end {
                    let ch = masked[p..].chars().next().unwrap();
                    if is_ident_start(ch) {
                        let (w, we) = ident_at(masked, p).unwrap();
                        if w == "from" {
                            let mpos = skip_ws(masked, we);
                            if let Some((module, cs, ce)) =
                                string_at(src, mpos)
                            {
                                classify_module(
                                    &module, line, (cs, ce), report, edits,
                                );
                            }
                            break;
                        }
                        p = we;
                    } else {
                        p += ch.len_utf8();
                    }
                }
            }
        }
        pos = word_end;
    }
    imp
}

/// Names declared in the mod itself (function/class/
/// const/let/var/catch). A local `function exec()` must not
/// be treated as the herdr API and deleted (#85).
fn local_declarations(
    masked: &str,
) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    let mut pos = 0usize;
    while pos < masked.len() {
        let c = masked[pos..].chars().next().unwrap();
        if !is_ident_start(c) {
            pos += c.len_utf8();
            continue;
        }
        let (word, word_end) = ident_at(masked, pos).unwrap();
        match word.as_str() {
            "function" | "class" => {
                let p = skip_ws(masked, word_end);
                let p = if p < masked.len() && masked.as_bytes()[p] == b'*' {
                    skip_ws(masked, p + 1)
                } else {
                    p
                };
                if let Some((name, _)) = ident_at(masked, p) {
                    out.insert(name);
                }
            }
            "const" | "let" | "var" => {
                // First binding + bindings after top-level commas.
                let mut p = word_end;
                let mut depth = 0i32;
                let mut expect_binding = true;
                while p < masked.len() {
                    let ch = masked[p..].chars().next().unwrap();
                    match ch {
                        '(' | '[' | '{' => {
                            if expect_binding && depth == 0 && ch != '(' {
                                // Destructuring pattern: collect
                                // binding idents (not `key:`).
                                if let Some(end) = matching(
                                    masked,
                                    p,
                                    ch as u8,
                                    if ch == '{' { b'}' } else { b']' },
                                ) {
                                    let inner = &masked[p + 1..end - 1];
                                    let mut q = 0usize;
                                    while q < inner.len() {
                                        let ic = inner[q..].chars().next().unwrap();
                                        if is_ident_start(ic) {
                                            let (n, ne) =
                                                ident_at(inner, q).unwrap();
                                            let after =
                                                skip_ws(inner, ne);
                                            if !(after < inner.len()
                                                && inner.as_bytes()[after]
                                                    == b':'
                                                && !inner[after..]
                                                    .starts_with("::"))
                                            {
                                                out.insert(n);
                                            }
                                            q = ne;
                                        } else {
                                            q += ic.len_utf8();
                                        }
                                    }
                                    p = end;
                                    expect_binding = false;
                                    continue;
                                }
                            }
                            depth += 1;
                            p += 1;
                        }
                        ')' | ']' | '}' => {
                            depth -= 1;
                            if depth < 0 {
                                break;
                            }
                            p += 1;
                        }
                        ';' if depth == 0 => break,
                        ',' if depth == 0 => {
                            expect_binding = true;
                            p += 1;
                        }
                        '\n' if depth == 0 && !expect_binding => {
                            // ASI end unless next line continues
                            // with a comma (handled above: the
                            // comma would be on this line).
                            break;
                        }
                        _ if is_ident_start(ch) => {
                            let (name, ne) = ident_at(masked, p).unwrap();
                            if expect_binding && depth == 0 {
                                if name == "of" || name == "in" {
                                    break;
                                }
                                out.insert(name);
                                expect_binding = false;
                            }
                            p = ne;
                        }
                        _ => p += ch.len_utf8(),
                    }
                }
            }
            "catch" => {
                let p = skip_ws(masked, word_end);
                if p < masked.len() && masked.as_bytes()[p] == b'(' {
                    let q = skip_ws(masked, p + 1);
                    if let Some((name, _)) = ident_at(masked, q) {
                        out.insert(name);
                    }
                }
            }
            _ => {}
        }
        pos = word_end;
    }
    out
}

pub(crate) fn convert(src: &str, input_name: &str) -> Conversion {
    // Normalize JS line terminators so echoed source in
    // comments cannot inject code after a lone \r (#85).
    let src_owned = src
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{2028}', "\n")
        .replace('\u{2029}', "\n");
    let src = src_owned.as_str();
    let masked = mask_source(src);
    let mut line_starts = vec![0usize];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let mut report = Report { findings: Vec::new() };
    let mut edits: Vec<Edit> = Vec::new();
    let imports = scan_imports(src, &masked, &line_starts, &mut report, &mut edits);
    let declared = local_declarations(&masked);

    // Line-level findings on masked text (comments/strings
    // blanked, template ${} code visible).
    for (idx, mline) in masked.lines().enumerate() {
        let line_no = idx + 1;
        if mline.contains("extends View") {
            report.add(
                Category::Supported,
                "class extends View",
                line_no,
                "instantiated once; init(props, cx) + render(cx)",
            );
        }
        for (item, note) in [
            ("cx.notify", "re-renders the mod"),
            ("cx.quit", "quits the TUI (gesture-bound host effect)"),
            ("cx.close", "closes this mod only (gesture-bound host effect)"),
            ("cx.spawn", "runs on the host tick/promise pump"),
            ("cx.sleep", "host-driven timer"),
            ("cx.timer", "host-driven timers"),
        ] {
            if mline.contains(&format!("{item}("))
                || mline.contains(&format!("{item}."))
            {
                report.add(Category::Supported, item, line_no, note);
            }
        }
        if mline.contains("cx.theme(") {
            report.add(
                Category::Approximated,
                "cx.theme",
                line_no,
                "fixed rtui palette",
            );
        }
        if mline.contains("localStorage.") {
            report.add(
                Category::Approximated,
                "localStorage",
                line_no,
                "in-memory per session; not persisted across restarts",
            );
        }
    }

    for call in scan_calls(&masked) {
        let line_no = line_of(&line_starts, call.name_start);
        let method = call.name.as_str();
        if call.dot_start.is_some() {
            let receiver = call.receiver.as_ref().map(|(r, _)| r.as_str());
            if let Some((receiver, receiver_start)) = &call.receiver {
            if imports.herdr_namespace.contains(receiver) {
                // herdr.exec(...) / namespace import.
                if let Some((_, cat, note)) =
                    HERDR_APIS.iter().find(|(n, _, _)| *n == method)
                {
                    report.add(*cat, &format!("{method}()"), line_no, note);
                    if *cat == Category::NotSupported {
                        let end = chain_end(&masked, call.close_end);
                        edits.push(Edit {
                            start: *receiver_start,
                            end,
                            replacement: with_newlines(
                                &format!(
                                    "(void 0 /* TODO(convert-mod): {method}() not supported in rtui: {} */)",
                                    comment_safe(&src[*receiver_start..end])
                                ),
                                "",
                            ),
                        });
                    }
                }
                continue;
            }
            }
            if receiver == Some("this") {
                continue;
            }
            // Vector painting (#172): PathBuilder.fill/stroke
            // and Background.* are captured and rasterized as
            // braille — approximated, with limits stated.
            // (Bare .fill()/.stroke() stay builtin: Array.fill.)
            if receiver == Some("PathBuilder")
                && ["fill", "stroke", "new"].contains(&method)
            {
                report.add(
                    Category::Approximated,
                    &format!("PathBuilder.{method}()"),
                    line_no,
                    "path captured to canvas (kitty pixels / braille fallback); uniform-scale letterbox, caps 512 shapes/4096 points",
                );
                continue;
            }
            if receiver == Some("Background") {
                report.add(
                    Category::Approximated,
                    &format!("Background.{method}()"),
                    line_no,
                    "background degrades to first/solid color in cells",
                );
                continue;
            }
            // Fluent method call.
            if BUILTIN_METHODS.contains(&method)
                && !SUPPORTED_METHODS.contains(&method)
            {
                continue;
            }
            if SUPPORTED_METHODS.contains(&method) {
                report.add(
                    Category::Supported,
                    &format!(".{method}()"),
                    line_no,
                    "fluent compat builder",
                );
            } else if let Some(note) = approx_note(method) {
                report.add(
                    Category::Approximated,
                    &format!(".{method}()"),
                    line_no,
                    note,
                );
            } else if method == "new" {
                report.add(
                    Category::Approximated,
                    ".new()",
                    line_no,
                    "gpui-base component constructor -> button/div node",
                );
            } else if let Some(note) = unsupported_note(method) {
                report.add(
                    Category::NotSupported,
                    &format!(".{method}()"),
                    line_no,
                    note,
                );
                // Span-accurate removal of just this chain
                // link, even when it spans lines (#85).
                let start = call.dot_start.unwrap_or(call.name_start);
                edits.push(Edit {
                    start,
                    end: call.close_end,
                    replacement: with_newlines(
                        &format!(
                            "/* TODO(convert-mod): .{method}() removed (not supported): {} */",
                            comment_safe(&src[start..call.close_end])
                        ),
                        "",
                    ),
                });
            } else {
                report.add(
                    Category::NotSupported,
                    &format!(".{method}()"),
                    line_no,
                    "unknown method; runtime no-ops it — check it is not load-bearing",
                );
            }
            continue;
        }

        // Bare call. Skip definitions: `function exec() {}`,
        // object/class method `exec() {}`.
        let prev_word = ident_before(&masked, call.name_start)
            .map(|(w, _)| w);
        if matches!(prev_word.as_deref(), Some("function") | Some("class")) {
            continue;
        }
        let after = skip_ws(&masked, call.close_end);
        let prev_char = prev_nonspace(&masked, call.name_start)
            .map(|i| masked.as_bytes()[i]);
        if after < masked.len()
            && masked.as_bytes()[after] == b'{'
            && matches!(prev_char, None | Some(b'{') | Some(b';') | Some(b',') | Some(b'}'))
        {
            continue;
        }

        if let Some(original) = imports.herdr_named.get(method) {
            let original = original.clone();
            if let Some((_, cat, note)) =
                HERDR_APIS.iter().find(|(n, _, _)| *n == original)
            {
                report.add(*cat, &format!("{original}()"), line_no, note);
                if *cat == Category::NotSupported {
                    // Replace only the call (+ its promise/
                    // member chain); unrelated code on the
                    // same line survives (#85).
                    let end = chain_end(&masked, call.close_end);
                    edits.push(Edit {
                        start: call.name_start,
                        end,
                        replacement: with_newlines(
                            &format!(
                                "(void 0 /* TODO(convert-mod): {original}() not supported in rtui: {} */)",
                                comment_safe(&src[call.name_start..end])
                            ),
                            "",
                        ),
                    });
                }
            }
        } else if declared.contains(method) {
            // The mod's own function/binding: not the herdr
            // API, never deleted (#85).
            continue;
        } else if imports.locals.contains(method)
            && !["div", "v_flex", "h_flex", "text", "paragraph",
                 "button", "list", "table", "pty_pane", "image", "svg",
                 "canvas", "flowchart"]
                .contains(&method)
        {
            // Imported from some other module: its own
            // binding, not a herdr global.
            continue;
        } else if let Some((_, cat, note)) =
            HERDR_APIS.iter().find(|(n, _, _)| *n == method)
        {
            if *cat == Category::NotSupported {
                report.add(
                    *cat,
                    &format!("{method}()"),
                    line_no,
                    "unimported; left unchanged (not deleted) — if this is the herdr API, import it from \"herdr\" so it can be converted",
                );
                let _ = note;
            }
        } else if ["div", "v_flex", "h_flex", "text", "paragraph", "button",
                   "list", "table", "pty_pane"]
            .contains(&method)
        {
            report.add(
                Category::Supported,
                &format!("{method}()"),
                line_no,
                "builder (fluent + rtui call styles)",
            );
        } else if method == "canvas" {
            // rtui extension builder (braille shape list), not a
            // GPUI API: supported here, will not run in herdr-app.
            report.add(
                Category::Supported,
                "canvas()",
                line_no,
                "rtui extension builder (canvas, kitty/braille); not in herdr-app",
            );
        } else if method == "flowchart" {
            // rtui extension builder (cell flowchart, refs
            // #690), not a GPUI API: supported here, will
            // not run in herdr-app.
            report.add(
                Category::Supported,
                "flowchart()",
                line_no,
                "rtui extension builder (flowchart cells); not in herdr-app",
            );
        } else if method == "image" || method == "svg" {
            report.add(
                Category::Approximated,
                &format!("{method}()"),
                line_no,
                "text placeholder in cells",
            );
        } else if ["Input", "InputState"].contains(&method) {
            report.add(
                Category::Approximated,
                method,
                line_no,
                "real single-line field in cells (#413): click-focus, \
                 Tab cycle, Esc to pane, change/submit; dock + overlay",
            );
        } else if ["Textarea", "TextareaState"].contains(&method) {
            report.add(
                Category::Approximated,
                method,
                line_no,
                "real multiline field in cells: Enter newline, \
                 Ctrl+Enter submit, rows/soft-wrap; dock + overlay",
            );
        } else if ["Button", "TextView",
                   "Editor", "EditorState", "ScrollHandle",
                   "Scrollbar", "v_virtual_list",
                   "Popup", "HoverCard", "Popover",
                   "VirtualListScrollHandle", "Slider",
                   "SliderState", "SliderTrack", "SliderThumb",
                   "SliderIndicator", "Select", "NumberInput"]
            .contains(&method)
        {
            report.add(
                Category::Approximated,
                method,
                line_no,
                "gpui-base component approximated as button/paragraph",
            );
        }
    }

    let unsupported = report.count(Category::NotSupported);
    let header = format!(
        "// Converted from {} by convert-mod (herdr-app -> herdr-rtui).\n\
         // {unsupported} not-supported finding(s); search TODO(convert-mod).\n\
         // Full report: run convert-mod on the original file.\n\
         // Universal verdict note: {}. Sidecar: herdr.universal.json.\n",
        sanitize_label(input_name),
        report.verdict_note()
    );
    let mut output = header + &apply_edits(src, edits);
    if !output.ends_with('\n') {
        output.push('\n');
    }
    Conversion { output, report }
}

fn is_node_builtin(m: &str) -> bool {
    matches!(
        m,
        "fs" | "fs/promises" | "node:fs" | "node:fs/promises" | "path"
            | "node:path" | "os" | "node:os" | "buffer" | "node:buffer"
            | "crypto" | "node:crypto" | "child_process"
            | "node:child_process" | "url" | "node:url" | "util"
            | "node:util" | "events" | "node:events" | "zlib"
            | "node:zlib"
    )
}

fn node_builtin_note(m: &str) -> (Category, &'static str) {
    match m {
        "child_process" | "node:child_process" => (
            Category::NotSupported,
            "mods cannot spawn processes in rtui; import resolves to a stub that throws on use",
        ),
        "buffer" | "node:buffer" | "crypto" | "node:crypto" | "path"
        | "node:path" | "url" | "node:url" | "zlib" | "node:zlib" => (
            Category::Supported,
            "real LLRT standard module via quickjs-jit-stdlib, same as herdr-app",
        ),
        "util" | "node:util" | "events" | "node:events" => (
            Category::Approximated,
            "pure helpers approximated by rtui stub module",
        ),
        _ => (
            Category::Approximated,
            "rtui stub module: reads degrade to empty, writes throw; no file access",
        ),
    }
}

struct Cli {
    input: String,
    output: Option<String>,
    report: Option<String>,
    sidecar: Option<String>,
    json: bool,
    help: bool,
}

fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut cli = Cli {
        input: String::new(),
        output: None,
        report: None,
        sidecar: None,
        json: false,
        help: false,
    };
    let mut have_input = false;
    let mut i = 0;
    let mut positional_only = false;
    while i < args.len() {
        let arg = &args[i];
        if positional_only || !arg.starts_with('-') || arg == "-" {
            if have_input {
                return Err(format!("unexpected extra argument {arg}"));
            }
            cli.input = arg.clone();
            have_input = true;
            i += 1;
            continue;
        }
        if arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        let (flag, inline_val) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        match flag {
            "-h" | "--help" => cli.help = true,
            "--json" => {
                if inline_val.is_some() {
                    return Err("--json takes no value".into());
                }
                cli.json = true;
            }
            "-o" | "--output" | "--report" | "--sidecar" => {
                let slot = if flag == "--report" {
                    &mut cli.report
                } else if flag == "--sidecar" {
                    &mut cli.sidecar
                } else {
                    &mut cli.output
                };
                if slot.is_some() {
                    return Err(format!("{flag} given twice"));
                }
                let value = match inline_val {
                    Some(v) => v,
                    None => {
                        // Missing / flag-like values must not
                        // silently become "no output" or a
                        // file literally named --json (#85).
                        let v = args.get(i + 1).ok_or_else(|| {
                            format!("{flag} requires a value")
                        })?;
                        if v.starts_with('-') {
                            return Err(format!(
                                "{flag} requires a non-flag value, got {v}"
                            ));
                        }
                        i += 1;
                        v.clone()
                    }
                };
                if value.is_empty() || value.starts_with('-') {
                    return Err(format!(
                        "{flag} requires a non-flag value, got {value}"
                    ));
                }
                *slot = Some(value);
            }
            other => return Err(format!("unknown argument {other}")),
        }
        i += 1;
    }
    if !cli.help && !have_input {
        return Err(
            "usage: convert-mod <input.js> [-o <output.js>] [--report <file>] [--json]"
                .into(),
        );
    }
    Ok(cli)
}

/// Lexically normalized absolute path, resolving symlinks
/// for the parts that exist.
fn normalized_path(path: &std::path::Path) -> std::path::PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return canon;
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| std::path::PathBuf::from("."))
            .join(path)
    };
    let parent = abs.parent().map(|p| p.to_path_buf());
    let mut base = match parent {
        Some(p) if p != abs => normalized_path(&p),
        _ => std::path::PathBuf::from("/"),
    };
    if let Some(name) = abs.file_name() {
        if name != ".." && name != "." {
            base.push(name);
        }
    }
    base
}

/// True when two paths name the same file: same canonical
/// path, same normalized path, or hard links (dev+inode).
fn same_file(a: &str, b: &str) -> bool {
    let (pa, pb) = (std::path::Path::new(a), std::path::Path::new(b));
    if normalized_path(pa) == normalized_path(pb) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(ma), Ok(mb)) =
            (std::fs::metadata(pa), std::fs::metadata(pb))
        {
            return ma.dev() == mb.dev() && ma.ino() == mb.ino();
        }
    }
    false
}

struct PreparedWrite {
    temp: std::path::PathBuf,
    dest: std::path::PathBuf,
}

/// Write `contents` to a temp file beside the destination;
/// nothing at the destination changes until commit()
/// renames over it (#85: no truncation on failure).
fn prepare_write(
    path: &str,
    contents: &str,
) -> Result<PreparedWrite, String> {
    use std::io::Write;
    let dest = std::path::Path::new(path);
    if dest.is_dir() {
        return Err(format!("cannot write {path}: is a directory"));
    }
    // Follow an explicit symlink to its target (same-file
    // checks already refused links back to the input).
    let dest = if dest
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        std::fs::canonicalize(dest)
            .map_err(|e| format!("cannot write {path}: {e}"))?
    } else {
        dest.to_path_buf()
    };
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".into());
    let mut attempt = 0u32;
    let (mut file, temp) = loop {
        let temp = parent.join(format!(
            ".{name}.convert-mod-{}-{attempt}.tmp",
            std::process::id()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(f) => break (f, temp),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                attempt += 1;
                if attempt > 100 {
                    return Err(format!("cannot write {path}: {e}"));
                }
            }
            Err(e) => return Err(format!("cannot write {path}: {e}")),
        }
    };
    let result = (|| -> std::io::Result<()> {
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        if let Ok(meta) = std::fs::metadata(&dest) {
            let _ = file.set_permissions(meta.permissions());
        }
        Ok(())
    })();
    drop(file);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("cannot write {path}: {e}"));
    }
    Ok(PreparedWrite { temp, dest })
}

impl PreparedWrite {
    fn commit(self) -> Result<(), String> {
        std::fs::rename(&self.temp, &self.dest).map_err(|e| {
            let _ = std::fs::remove_file(&self.temp);
            format!("cannot write {}: {e}", self.dest.display())
        })
    }
    fn discard(self) {
        let _ = std::fs::remove_file(&self.temp);
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    use std::io::Write;
    let cli = parse_args(args)?;
    if cli.help {
        println!(
            "convert-mod <input.js> [-o <output.js>] [--report <file>] [--sidecar <file>] [--json]\n\
             With -o, also writes herdr.universal.json beside the output (or --sidecar path).\n\
             Refuses same-file input/output/report; writes are atomic.\n\
             Exit: 0 nothing unsupported, 2 unsupported findings, 1 error."
        );
        return Ok(ExitCode::from(0));
    }
    // Same-file checks before anything is read or written:
    // -o / --report must never truncate the input or each
    // other (#85).
    if let Some(out) = &cli.output {
        if same_file(&cli.input, out) {
            return Err(format!(
                "refusing to write output over input ({out}); choose a different -o path"
            ));
        }
    }
    if let Some(rep) = &cli.report {
        if same_file(&cli.input, rep) {
            return Err(format!(
                "refusing to write report over input ({rep}); choose a different --report path"
            ));
        }
        if let Some(out) = &cli.output {
            if same_file(out, rep) {
                return Err(format!(
                    "refusing to write report over output ({rep}); choose different -o / --report paths"
                ));
            }
        }
    }
    // Universal sidecar (refs #692 slice 4): explicit
    // --sidecar, else beside -o output. Stdout mode writes
    // no sidecar file (header carries the verdict note).
    let sidecar_path: Option<String> = cli.sidecar.clone().or_else(|| {
        cli.output.as_ref().map(|out| {
            let dir = std::path::Path::new(out).parent()
                .filter(|d| !d.as_os_str().is_empty());
            match dir {
                Some(d) => d.join("herdr.universal.json")
                    .to_string_lossy().into_owned(),
                None => "herdr.universal.json".to_string(),
            }
        })
    });
    if let Some(side) = &sidecar_path {
        for (what, other) in [("input", Some(&cli.input)),
                              ("output", cli.output.as_ref()),
                              ("report", cli.report.as_ref())] {
            if let Some(other) = other {
                if same_file(side, other) {
                    return Err(format!(
                        "refusing to write sidecar over {what} ({side})"));
                }
            }
        }
    }
    let src = std::fs::read_to_string(&cli.input)
        .map_err(|e| format!("cannot read {}: {e}", cli.input))?;
    let conv = convert(&src, &cli.input);
    let report = if cli.json {
        conv.report.render_json(&cli.input)
    } else {
        conv.report.render_text(&cli.input)
    };
    // Prepare both files first; commit only when both are
    // safely on disk beside their destinations.
    let out_prep = match &cli.output {
        Some(path) => Some(prepare_write(path, &conv.output)?),
        None => None,
    };
    let rep_prep = match &cli.report {
        Some(path) => match prepare_write(path, &report) {
            Ok(p) => Some(p),
            Err(e) => {
                if let Some(p) = out_prep {
                    p.discard();
                }
                return Err(e);
            }
        },
        None => None,
    };
    let side_prep = match &sidecar_path {
        Some(path) => match prepare_write(path, &conv.report.sidecar_json()) {
            Ok(p) => Some(p),
            Err(e) => {
                if let Some(p) = out_prep { p.discard(); }
                if let Some(p) = rep_prep { p.discard(); }
                return Err(e);
            }
        },
        None => None,
    };
    if let Some(p) = side_prep {
        p.commit()?;
    }
    if let Some(p) = out_prep {
        p.commit()?;
    } else {
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(conv.output.as_bytes());
    }
    if let Some(p) = rep_prep {
        p.commit()?;
    } else if cli.output.is_some() {
        println!("{report}");
    } else {
        eprintln!("{report}");
    }
    if conv.report.count(Category::NotSupported) > 0 {
        Ok(ExitCode::from(2))
    } else {
        Ok(ExitCode::from(0))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("convert-mod: {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
import { View, div, image } from \"gpui-kit\";\n\
import { v_flex, Button } from \"gpui-base\";\n\
import { agents, theme, exec, notify } from \"herdr\";\n\
export default class M extends View {\n\
  render(cx) {\n\
    return v_flex().p(16).gap(12).bg(theme().background)\n\
      .child(div().font_semibold().child(\"agents: \" + agents().length))\n\
      .child(image(\"icons/x.svg\").w(18).h(18))\n\
      .child(Button.new(\"go\").rounded(6).cursor_pointer().shadow_lg()\n\
        .hover((s) => s.bg(\"#ffffff\"))\n\
        .on_click(async (_e, cx) => {\n\
          await exec(\"ls\", []);\n\
          notify({ title: \"done\" });\n\
          cx.notify();\n\
        })\n\
        .child(\"Go\"));\n\
  }\n\
}\n";

    #[test]
    fn classifies_all_four_categories_with_lines() {
        let conv = convert(FIXTURE, "fixture.js");
        let r = &conv.report;
        assert!(r.count(Category::Supported) > 0, "{}", r.render_text("f"));
        assert!(r.count(Category::Converted) >= 2, "gpui imports");
        assert!(r.count(Category::Approximated) > 0, "styles/agents");
        assert!(r.count(Category::NotSupported) >= 1, "shadow");
        let text = r.render_text("fixture.js");
        for heading in ["Supported", "Converted", "Approximated", "Not supported"] {
            assert!(text.contains(heading), "{text}");
        }
        assert!(text.contains("exec()"), "{text}");
        assert!(text.contains("line 12"), "exec line number: {text}");
        let json = r.render_json("fixture.js");
        assert!(json.contains("\"not_supported\""), "{json}");
    }

    #[test]
    fn rewrites_imports_and_marks_unsupported() {
        let conv = convert(FIXTURE, "fixture.js");
        assert!(conv.output.contains("from \"ratatui-shell\""), "{}", conv.output);
        assert!(!conv.output.contains("gpui-kit"), "{}", conv.output);
        assert!(conv.output.contains("TODO(convert-mod)"), "{}", conv.output);
        // Unsupported statements commented, not silently dropped.
        assert!(conv.output.contains(".rounded(6)"), "rounded kept approximated: {}", conv.output);
        assert!(conv.output.contains(".hover((s) => s.bg"), "hover kept approximated: {}", conv.output);
        assert!(conv.output.contains(".cursor_pointer()"), "cursor kept: {}", conv.output);
        // exec is Approximated since #353: the call survives
        // conversion unmarked (live TUI runs it; demo rejects).
        assert!(conv.output.contains("await exec(\"ls\", []);"), "{}", conv.output);
        assert!(!conv.output.contains("TODO(convert-mod): exec()"), "{}", conv.output);
        // Supported code survives.
        assert!(conv.output.contains("agents().length"), "{}", conv.output);
        assert!(conv.output.contains("cx.notify()"), "{}", conv.output);
    }

    #[test]
    fn clean_mod_has_no_unsupported() {
        let src = "import { v_flex, text } from \"ratatui-shell\";\n\
                   export default v_flex([text(\"hi\")], { gap: 1 });\n";
        let conv = convert(src, "clean.js");
        assert_eq!(conv.report.count(Category::NotSupported), 0);
    }

    #[test]
    fn canvas_builder_is_supported_rtui_extension() {
        // canvas() is an rtui extension, not GPUI: classified
        // Supported with that stated, never silently unreported.
        let src = "import { canvas } from \"ratatui-shell\";\n\
                   export default canvas([{type:\"circle\",cx:0.5,cy:0.5,r:0.4}], {height: 10});\n";
        let conv = convert(src, "c.js");
        let text = conv.report.render_text("c.js");
        assert!(text.contains("canvas()"), "{text}");
        assert!(text.contains("rtui extension"), "{text}");
        assert_eq!(conv.report.count(Category::NotSupported), 0);
        assert!(conv.output.contains("canvas(["), "{}", conv.output);
    }

    #[test]
    fn flowchart_builder_is_supported_rtui_extension() {
        let src = "import { flowchart } from \"ratatui-shell\";\n\
                   export default flowchart([{id:\"a\",label:\"A\"}], []);\n";
        let conv = convert(src, "f.js");
        let text = conv.report.render_text("f.js");
        assert!(text.contains("flowchart()"), "{text}");
        assert!(text.contains("rtui extension"), "{text}");
        assert_eq!(conv.report.count(Category::NotSupported), 0);
    }

    #[test]
    fn worktree_binding_is_approximated_typed() {
        let src = "import { worktree } from \"herdr\";\n\
                   export default () => worktree(\"list\", {});\n";
        let conv = convert(src, "w.js");
        let text = conv.report.render_text("w.js");
        assert!(text.contains("worktree()"), "{text}");
        assert!(text.contains("create/list/remove/collect"), "{text}");
        assert_eq!(conv.report.count(Category::NotSupported), 0);
    }

    #[test]
    fn llm_complete_binding_is_approximated_typed() {
        let src = "import { llmComplete } from \"herdr\";\n\
                   export default () => llmComplete({prompt: 'x'});\n";
        let conv = convert(src, "l.js");
        let text = conv.report.render_text("l.js");
        assert!(text.contains("llmComplete()"), "{text}");
        assert!(text.contains("keys host-side"), "{text}");
        assert_eq!(conv.report.count(Category::NotSupported), 0);
    }

    #[test]
    fn unknown_module_and_method_are_listed() {
        let src = "import { x } from \"left-pad\";\n\
                   export default div().frobnicate(1).child(\"hi\");\n";
        let conv = convert(src, "u.js");
        let text = conv.report.render_text("u.js");
        assert!(text.contains("left-pad"), "{text}");
        assert!(text.contains(".frobnicate()"), "{text}");
    }
    #[test]
    fn shipped_mod_components_are_approximated_not_unsupported() {
        // Patterns from herdr-app defaults/mods: InputState/Input,
        // ScrollHandle, localStorage, cx.stop_propagation/focus_handle.
        let src = "import { InputState, Input, ScrollHandle } from \"gpui-base\";\n\
            const input = InputState.new({ placeholder: \"x\" });\n\
            input.on(\"change\", () => localStorage.setItem(\"k\", input.value()));\n\
            const scroll = ScrollHandle.new(); scroll.scroll_to_item(1);\n\
            export default div().flex().border_t(1).overflow_y_scrollbar()\
              .on_click((_e, cx) => cx.stop_propagation())\
              .child(Input.new(input));\n";
        let conv = convert(src, "shipped.js");
        let text = conv.report.render_text("shipped.js");
        assert!(text.contains("localStorage"), "{text}");
        for bad in [".on()", ".value()", ".flex()", ".border_t()",
                    ".stop_propagation()", ".scroll_to_item()"] {
            assert!(!conv.report.findings.iter().any(|f|
                f.category == Category::NotSupported && f.item == bad),
                "{bad} must not be unsupported: {text}");
        }
    }

    #[test]
    fn removals_do_not_corrupt_unicode_or_nested_chains() {
        // From shipped confirm/agents/picker mods: nested
        // .hover((s) => s.opacity(..)) plus multi-byte chars
        // before a removal used to corrupt the converted line.
        let src = "import { run } from \"herdr\";\n            export default div().child(\"Go to… └\")\
            .rounded(5).cursor_pointer()\
            .hover((s) => s.opacity(0.88))\
            .on_click(() => {}).child(\"Esc\");\n\
            if (x)\n              run(\"tab.close\");\n";
        let conv = convert(src, "u.js");
        assert!(conv.output.contains(".on_click(() => {}).child(\"Esc\");"),
            "{}", conv.output);
        // Removed code is preserved inside the TODO comment.
        assert!(conv.output.contains(".rounded(5)"), "rounded kept: {}", conv.output);
        assert!(conv.output.contains(".hover((s) => s.opacity(0.88))"),
            "hover kept: {}", conv.output);
        assert!(conv.output.contains("(void 0 /* TODO(convert-mod): run()"),
            "{}", conv.output);
    }

    #[test]
    fn gallery_node_imports_and_components_classified() {
        let src = "import { Popup, Textarea } from \"gpui-base\";\n\
            import * as fs from \"fs/promises\";\n\
            import { spawn } from \"child_process\";\n\
            export default div().child(Popup.new(\"t\", div()));\n";
        let conv = convert(src, "gallery.js");
        let text = conv.report.render_text("gallery.js");
        assert!(text.contains("fs/promises"), "{text}");
        assert!(conv.report.findings.iter().any(|f|
            f.category == Category::NotSupported
                && f.item.contains("child_process")), "{text}");
        assert!(!conv.report.findings.iter().any(|f|
            f.category == Category::NotSupported
                && f.item.contains("Popup")), "{text}");
    }

    #[test]
    fn multiline_unsupported_call_fully_commented() {
        // Gallery mods: unsupported calls spanning lines.
        // (openOverlay is supported since #192, exec since
        // #353; writeTextFile is not.)
        let src = "import { writeTextFile } from \"herdr\";\n\
            writeTextFile({ cmd: \"x\", props: {\n\
              title: \"Delete?\",\n\
            } });\n\
            export default div().child(\"ok\");\n";
        let conv = convert(src, "g.js");
        assert!(conv.output.contains("(void 0 /* TODO(convert-mod): writeTextFile()"),
            "{}", conv.output);
        assert!(conv.output.contains("title:"), "{}", conv.output);
        assert!(conv.output.contains("} }) */);"), "{}", conv.output);
        assert!(conv.output.contains("export default div()"), "{}", conv.output);
    }

    #[test]
    fn unsupported_promise_chain_fully_commented() {
        // External mods: writeTextFile(...) newline
        // .then/.catch chain.
        let src = "import { writeTextFile, div } from \"herdr\";\n\
            writeTextFile(\"git\", [])\n\
              .then((r) => r.code)\n\
              .catch((e) => String(e));\n\
            export default div().child(\"ok\");\n";
        let conv = convert(src, "g.js");
        assert!(conv.output.contains("(void 0 /* TODO(convert-mod): writeTextFile()"),
            "{}", conv.output);
        assert!(conv.output.contains(".catch((e) => String(e)) */);"),
            "{}", conv.output);
        assert!(conv.output.contains("export default div()"), "{}", conv.output);
    }

    // ---- #85 regressions ----

    #[test]
    fn multiline_string_comment_regex_template_not_edited() {
        let src = "/* block\n   .hover() exec(\"x\")\n*/\n\
            const s = `template .hover() ${\n  div().rounded(6).child(\"in expr\")\n} tail .hover()`;\n\
            const re = /\"\\.hover\\(\\)/; const q = a / b / c;\n\
            export default div().child(s);\n";
        let conv = convert(src, "lex.js");
        // Literal/comment/regex contents untouched.
        assert!(conv.output.contains(".hover() exec(\"x\")"), "{}", conv.output);
        assert!(conv.output.contains("template .hover()"), "{}", conv.output);
        assert!(conv.output.contains("tail .hover()"), "{}", conv.output);
        assert!(conv.output.contains("/\"\\.hover\\(\\)/"), "{}", conv.output);
        // Code inside ${} is converted.
        assert!(conv.output.contains(".rounded(6)"), "{}", conv.output);
        assert!(conv.output.contains(".child(\"in expr\")"), "{}", conv.output);
        // .rounded() is approximated now; nothing unsupported.
        assert_eq!(conv.report.count(Category::NotSupported), 0,
            "{}", conv.report.render_text("lex.js"));
    }

    #[test]
    fn escaped_quote_does_not_end_span_early() {
        let src = "export default div().hover(\"a\\\")b\").child(\"ok\");\n";
        let conv = convert(src, "esc.js");
        assert!(conv.output.contains(".child(\"ok\");"), "{}", conv.output);
        assert!(conv.output.contains(".hover("), "hover kept: {}", conv.output);
    }

    #[test]
    fn span_removal_keeps_unrelated_code_on_line() {
        let src = "import { writeTextFile } from \"herdr\";\n\
            writeTextFile(\"x\"); keep(); const y = writeTextFile(\"z\");\n\
            export default div().rounded(\n  6\n).child(\"ok\");\n";
        let conv = convert(src, "span.js");
        assert!(conv.output.contains("; keep();"), "{}", conv.output);
        assert!(conv.output.contains("const y = (void 0"), "{}", conv.output);
        assert!(conv.output.contains(".child(\"ok\");"), "{}", conv.output);
    }

    #[test]
    fn local_exec_run_not_deleted() {
        let src = "function exec(cmd) { return cmd; }\n\
            const run = (x) => x;\n\
            exec(\"ls\"); run(\"tab\");\n\
            export default div().child(\"ok\");\n";
        let conv = convert(src, "local.js");
        assert!(conv.output.contains("exec(\"ls\"); run(\"tab\");"),
            "{}", conv.output);
        assert_eq!(conv.report.count(Category::NotSupported), 0,
            "{}", conv.report.render_text("local.js"));
    }

    #[test]
    fn aliased_and_namespace_imports_converted() {
        let src = "import { writeTextFile as runCmd } from \"herdr\";\n\
            import * as herdr from \"herdr\";\n\
            runCmd(\"ls\"); herdr.notify({}); keep();\n";
        let conv = convert(src, "alias.js");
        assert!(conv.output.contains("TODO(convert-mod): writeTextFile()"),
            "{}", conv.output);
        // notify() is approximated now (status + bell/OSC),
        // so it survives conversion unmarked.
        assert!(!conv.output.contains("TODO(convert-mod): notify()"),
            "{}", conv.output);
        assert!(conv.output.contains("herdr.notify({})"), "{}", conv.output);
        assert!(conv.output.contains("; keep();"), "{}", conv.output);
        assert_eq!(conv.report.count(Category::NotSupported), 1,
            "{}", conv.report.render_text("alias.js"));
    }

    #[test]
    fn side_effect_multiline_dynamic_reexport_imports() {
        let src = "import \"gpui-kit\";\n\
            import {\n  div,\n  text,\n} from \"gpui-base\";\n\
            const m = await import(\"gpui-kit\");\n\
            export { div } from \"gpui-kit\";\n\
            export default div().child(\"ok\");\n";
        let conv = convert(src, "imp.js");
        assert!(!conv.output.contains("gpui-kit"), "{}", conv.output);
        assert!(!conv.output.contains("gpui-base"), "{}", conv.output);
        assert_eq!(conv.output.matches("ratatui-shell").count(), 4,
            "{}", conv.output);
        assert_eq!(conv.report.count(Category::Converted), 2,
            "{}", conv.report.render_text("imp.js"));
    }

    #[test]
    fn filename_newline_cannot_inject_header() {
        let conv = convert("export default div();\n",
            "x.js\nprocess.exit();//");
        assert!(!conv.output.lines().any(|l| l.starts_with("process.exit")),
            "{}", conv.output);
        assert!(conv.output.contains("x.js?process.exit"),
            "{}", conv.output);
    }

    #[test]
    fn cli_refuses_same_file_and_flag_values() {
        let dir = std::env::temp_dir().join(format!(
            "convert-mod-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.js");
        std::fs::write(&input, "export default div();\n").unwrap();
        let input_s = input.to_string_lossy().into_owned();
        let out_s = dir.join("out.js").to_string_lossy().into_owned();
        let args = |v: Vec<&str>| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // -o == input, --report == input, --report == -o.
        assert!(run(&args(vec![&input_s, "-o", &input_s])).is_err());
        assert!(run(&args(vec![&input_s, "--report", &input_s])).is_err());
        assert!(run(&args(vec![&input_s, "-o", &out_s, "--report", &out_s])).is_err());
        // Missing / flag-like values.
        assert!(run(&args(vec![&input_s, "-o"])).is_err());
        assert!(run(&args(vec![&input_s, "-o", "--json"])).is_err());
        assert!(!dir.join("--json").exists());
        // Input untouched by all of the above.
        assert_eq!(std::fs::read_to_string(&input).unwrap(),
            "export default div();\n");
        // Normal atomic write replaces and leaves no temp.
        std::fs::write(&out_s, "old\n").unwrap();
        let code = run(&args(vec![&input_s, "-o", &out_s])).unwrap();
        assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::from(0)));
        assert!(std::fs::read_to_string(&out_s).unwrap()
            .contains("export default div();"));
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paint_path_verbs_are_approximated_with_limits() {
        // #172: paint_path/fill/stroke move from inert/not
        // supported to approximated, limits stated; the calls
        // are kept in the output (runtime captures them).
        let src = "import { v_flex, PathBuilder, Background } from \"gpui-kit\";\n\
                   const p = PathBuilder.fill().move_to(\"0%\", \"0%\")\n\
                     .line_to(\"100%\", \"0%\").curve_to(50, 50, 0, 100).close().build();\n\
                   const q = PathBuilder.stroke(2).add_polygon([[0,0],[10,0],[10,10]]).build();\n\
                   export default v_flex()\n\
                     .child(window.paint_path(p, Background.linear_gradient(90, \"#000\", \"#fff\")))\n\
                     .child(window.paint_path(q, Background.checkerboard(\"#111\", \"#222\")));\n";
        let conv = convert(src, "paint.js");
        let text = conv.report.render_text("paint.js");
        assert!(text.contains("PathBuilder.fill()"), "{text}");
        assert!(text.contains("PathBuilder.stroke()"), "{text}");
        assert!(text.contains(".paint_path()"), "{text}");
        assert!(text.contains("braille"), "{text}");
        assert!(text.contains("first"), "gradient/checkerboard limit: {text}");
        assert_eq!(conv.report.count(Category::NotSupported), 0, "{text}");
        assert!(conv.output.contains("paint_path"), "kept: {}", conv.output);
        // Array.fill stays builtin, not misclassified as paint.
        let conv = convert("const a = [1,2].fill(0);\nexport default a;\n", "a.js");
        let text = conv.report.render_text("a.js");
        assert!(!text.contains("PathBuilder.fill"), "{text}");
    }

    #[test]
    fn universal_sidecar_and_verdict_note() {
        // refs #692 slice 4: sidecar shape + computed note.
        let conv = convert(FIXTURE, "fixture.js");
        let side = conv.report.sidecar_json();
        assert!(side.contains("\"version\": 1"), "{side}");
        assert!(side.contains("\"declarative\""), "{side}");
        assert!(!side.contains("verdict"), "no declared verdict: {side}");
        assert!(conv.report.verdict_note().starts_with("Partial cap"));
        assert!(conv.output.contains("Universal verdict note: Partial cap"),
                "{}", conv.output);
        assert!(conv.report.render_text("f")
                .contains("universal verdict note: Partial cap"));
        assert!(conv.report.render_json("f")
                .contains("universal_verdict_note"));
        let clean = convert(
            "import { capabilities } from \"herdr\";\n\
             export default () => capabilities().surface;\n", "c.js");
        assert_eq!(clean.report.count(Category::NotSupported), 0);
        assert!(clean.report.render_text("c").contains("capabilities()"));
    }
}
