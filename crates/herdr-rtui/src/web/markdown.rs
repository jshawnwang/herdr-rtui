//! Hand-rolled GitHub-like markdown subset for the web
//! dashboard (refs #790): one shared renderer for space
//! `pages/*.md`, a root `README.md` fallback, and
//! published reports. No new dependency, no syntax
//! highlighting in v1 (fenced code keeps its language
//! label). Local-first link/image policy: relative
//! targets stay inside the caller's jail, external
//! links open a new tab, external images are never
//! auto-loaded (alt text + click-to-open), `data:`
//! images are allowed, escape/`javascript:`/`file:`
//! targets render as plain text.
//!
//! Principle: Honesty (primary), UI (secondary).
//! Class: just-us.
//! Boundary: `FullHtml` is explicit publish (space
//! `pages/*.md`, same trust as `pages/*.html`);
//! `SafeHtml` (root README + reports) allows only
//! details/summary/br/kbd/sub/sup/p-align raw HTML,
//! everything else is escaped text.
//! Stock upstream: no equivalent in in-repo upstream
//! docs (herdr-app GUI UNVERIFIED).

use std::collections::HashMap;

/// Raw-HTML trust for a rendered document (refs #790).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MdTrust {
    /// Explicit publish: raw HTML passes through,
    /// same trust as a `pages/*.html` file.
    FullHtml,
    /// Root README / report: safe subset only,
    /// links/images still go through the policy.
    SafeHtml,
}

#[derive(Clone)]
pub struct MdOptions {
    pub trust: MdTrust,
    /// URL prefix local links rewrite under, e.g.
    /// `/localhost/<slug>/`. `None` (reports): relative
    /// links have no jail to stay inside, so they
    /// render as plain text; `#anchor` still works.
    pub url_prefix: Option<String>,
    /// Directory of the current file relative to the
    /// jail root, as path segments. Relative targets
    /// resolve against it; escaping the jail root is
    /// plain text, never a link.
    pub base_dir: Vec<String>,
}

pub struct MdRendered {
    /// Frontmatter `title:`, else first H1 text.
    pub title: Option<String>,
    pub body: String,
    /// (level, plain text, anchor id) in order.
    pub headings: Vec<(u8, String, String)>,
}

pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_attr(s: &str) -> String {
    escape_html(s)
}

/// Percent-decode one path segment-ish string (UTF-8
/// lossy). `+` stays literal (path, not query).
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && (bytes[i + 1] as char).is_ascii_hexdigit()
            && (bytes[i + 2] as char).is_ascii_hexdigit()
        {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
            out.push(u8::from_str_radix(hex, 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode_segment(segment: &str) -> String {
    let mut out = String::new();
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Local references a rendered body actually links to,
/// as jail-relative paths (refs #790 root README
/// referenced-only serving). Extracted from the
/// rendered HTML so only used links/images count —
/// code samples and unused reference definitions do
/// not make a file servable.
pub fn extract_local_refs(body_html: &str, url_prefix: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for attr in ["href=\"", "src=\""] {
        let mut rest = body_html;
        while let Some(pos) = rest.find(attr) {
            rest = &rest[pos + attr.len()..];
            let Some(end) = rest.find('"') else { break };
            let url = &rest[..end];
            rest = &rest[end..];
            if let Some(rel) = url.strip_prefix(url_prefix) {
                let rel = rel.split(['?', '#']).next().unwrap_or("");
                if !rel.is_empty() {
                    let decoded = percent_decode(rel);
                    if !out.contains(&decoded) {
                        out.push(decoded);
                    }
                }
            }
        }
    }
    out
}

/// GitHub-style heading anchor: lowercase, punctuation
/// dropped, spaces to `-`, unicode letters kept.
fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for ch in text.trim().chars() {
        if ch.is_alphanumeric() {
            slug.extend(ch.to_lowercase());
        } else if ch == ' ' || ch == '-' || ch == '_' {
            slug.push(if ch == ' ' { '-' } else { ch });
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "heading".to_string()
    } else {
        slug
    }
}

/// Plain text of an inline markdown fragment (titles,
/// TOC, alt text): markup stripped, entities kept
/// simple. Approximate by design, never rendered as
/// HTML without escaping by the caller.
fn plain_inline(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' if i + 1 < chars.len() => {
                out.push(chars[i + 1]);
                i += 2;
            }
            '`' | '*' | '~' => i += 1,
            '_' => i += 1,
            '!' if i + 1 < chars.len() && chars[i + 1] == '[' => i += 1,
            '[' => {
                // [text](url) / [text][id] -> text
                let mut depth = 0;
                let start = i;
                while i < chars.len() {
                    if chars[i] == '[' {
                        depth += 1;
                    } else if chars[i] == ']' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }
                let inner: String = chars[start + 1..i.min(chars.len())].iter().collect();
                out.push_str(&plain_inline(&inner));
                i += 1; // past ]
                if i < chars.len() && (chars[i] == '(' || chars[i] == '[') {
                    let (open, close) = if chars[i] == '(' {
                        ('(', ')')
                    } else {
                        ('[', ']')
                    };
                    let mut d = 0;
                    while i < chars.len() {
                        if chars[i] == open {
                            d += 1;
                        } else if chars[i] == close {
                            d -= 1;
                            if d == 0 {
                                i += 1;
                                break;
                            }
                        }
                        i += 1;
                    }
                }
            }
            '<' => {
                // Drop a tag, keep autolink text.
                let rest: String = chars[i..].iter().collect();
                if let Some(end) = rest.find('>') {
                    let inner = &rest[1..end];
                    if inner.contains("://") || inner.contains('@') {
                        out.push_str(inner);
                    }
                    i += end + 1;
                } else {
                    out.push('<');
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.trim().to_string()
}

/// Where a link/image target may go (refs #790).
enum Target {
    /// `#heading` in this document.
    Anchor(String),
    /// http(s)/mailto/tel: new tab, rel=noopener.
    External(String),
    /// Inside the jail: rewritten absolute URL.
    Local(String),
    /// `data:image/...` (images only).
    DataImage(String),
    /// Escape, dangerous scheme, dotfile in safe
    /// mode, or relative with no jail: plain text.
    Blocked,
}

fn classify_target(opts: &MdOptions, raw: &str, is_image: bool) -> Target {
    let href = raw.trim();
    if href.is_empty() {
        return Target::Blocked;
    }
    if let Some(anchor) = href.strip_prefix('#') {
        if anchor.is_empty() {
            return Target::Blocked;
        }
        // Authors write GitHub slugs already; slugify
        // only when it clearly is not one (spaces).
        let id = if anchor.contains(char::is_whitespace) {
            slugify(&percent_decode(anchor))
        } else {
            anchor.to_string()
        };
        return Target::Anchor(format!("#{id}"));
    }
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Target::External(href.to_string());
    }
    if href.starts_with("//") {
        return Target::External(format!("https:{href}"));
    }
    if !is_image && (lower.starts_with("mailto:") || lower.starts_with("tel:")) {
        return Target::External(href.to_string());
    }
    if is_image && lower.starts_with("data:image/") {
        return Target::DataImage(href.to_string());
    }
    // Any other scheme (javascript:, file:, data: for
    // links, vbscript:, ...) is plain text. A colon in
    // the first segment means scheme; a colon later is
    // a path character.
    let first_seg = href.split('/').next().unwrap_or("");
    if let Some(colon) = first_seg.find(':') {
        let scheme = &first_seg[..colon];
        if !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            return Target::Blocked;
        }
    }
    // Relative / jail-root-absolute local target.
    let Some(prefix) = &opts.url_prefix else {
        return Target::Blocked;
    };
    let (path_part, suffix) = match href.find(['?', '#']) {
        Some(pos) => (&href[..pos], &href[pos..]),
        None => (href, ""),
    };
    let decoded = percent_decode(path_part);
    let mut segments: Vec<String> = if decoded.starts_with('/') {
        Vec::new() // jail-root absolute
    } else {
        opts.base_dir.clone()
    };
    let trailing_slash = decoded.ends_with('/') && decoded.len() > 1;
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if segments.pop().is_none() {
                    return Target::Blocked; // jail escape
                }
            }
            part => {
                if part.contains('\\') {
                    return Target::Blocked;
                }
                // Safe mode (root README): dotfiles and
                // .git are never linked, let alone served.
                if opts.trust == MdTrust::SafeHtml && part.starts_with('.') {
                    return Target::Blocked;
                }
                segments.push(part.to_string());
            }
        }
    }
    if segments.is_empty() && !trailing_slash {
        // Link to the jail root itself.
        return Target::Local(format!("{prefix}{suffix}"));
    }
    let mut url = String::from(prefix.as_str());
    url.push_str(
        &segments
            .iter()
            .map(|s| percent_encode_segment(s))
            .collect::<Vec<_>>()
            .join("/"),
    );
    if trailing_slash {
        url.push('/');
    }
    url.push_str(suffix);
    Target::Local(url)
}

struct Parser {
    opts: MdOptions,
    refs: HashMap<String, String>,
    headings: Vec<(u8, String, String)>,
    heading_ids: HashMap<String, usize>,
    first_h1: Option<String>,
}

fn normalize_ref_id(id: &str) -> String {
    id.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Split frontmatter (`---` ... `---`) off the top.
/// Returns (title, remaining source). Only `title:`
/// is read (refs #790: frontmatter title only); the
/// rest is hidden, never rendered.
fn split_frontmatter(source: &str) -> (Option<String>, &str) {
    let mut offset = 0usize;
    let mut title = None;
    let mut seen_first = false;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim();
        if !seen_first {
            if trimmed != "---" {
                return (None, source);
            }
            seen_first = true;
            offset += line.len();
            continue;
        }
        offset += line.len();
        if trimmed == "---" || trimmed == "..." {
            return (title, &source[offset..]);
        }
        if let Some(value) = trimmed.strip_prefix("title:") {
            let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
            if !value.is_empty() {
                title = Some(value.to_string());
            }
        }
        if offset > 64 * 1024 {
            break; // not frontmatter, a thematic break
        }
    }
    (None, source)
}

/// Find the `]` matching the `[` at `open` (byte
/// index), skipping escapes and code spans.
fn matching_bracket(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'`' => {
                // Skip to the closing backtick run.
                let start = i;
                while i < bytes.len() && bytes[i] == b'`' {
                    i += 1;
                }
                let run = i - start;
                let mut j = i;
                while j < bytes.len() {
                    if bytes[j] == b'`' {
                        let s2 = j;
                        while j < bytes.len() && bytes[j] == b'`' {
                            j += 1;
                        }
                        if j - s2 == run {
                            break;
                        }
                    } else {
                        j += 1;
                    }
                }
                i = j;
                continue;
            }
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Parse `(dest "title")` starting at the `(` byte.
/// Returns (dest, bytes consumed including parens).
fn parse_link_dest(text: &str) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&b'(') {
        return None;
    }
    let mut i = 1;
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    let dest: String;
    if i < bytes.len() && bytes[i] == b'<' {
        let end = text[i..].find('>')? + i;
        dest = text[i + 1..end].to_string();
        i = end + 1;
    } else {
        let start = i;
        let mut depth = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 1,
                b'(' => depth += 1,
                b')' => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                b if (b as char).is_whitespace() => break,
                _ => {}
            }
            i += 1;
        }
        dest = text[start..i].replace("\\(", "(").replace("\\)", ")");
    }
    // Optional title, then the closing paren.
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    if i < bytes.len() && matches!(bytes[i], b'"' | b'\'' | b'(') {
        let close = match bytes[i] {
            b'"' => b'"',
            b'\'' => b'\'',
            _ => b')',
        };
        i += 1;
        while i < bytes.len() && bytes[i] != close {
            if bytes[i] == b'\\' {
                i += 1;
            }
            i += 1;
        }
        i += 1; // past closing quote
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
    }
    if i < bytes.len() && bytes[i] == b')' {
        Some((dest, i + 1))
    } else {
        None
    }
}

/// Parse an HTML tag at the start of `text` (`<...>`).
/// Returns (closing, name, attrs, bytes consumed).
fn parse_html_tag(text: &str) -> Option<(bool, String, String, usize)> {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&b'<') {
        return None;
    }
    let mut i = 1;
    let closing = i < bytes.len() && bytes[i] == b'/';
    if closing {
        i += 1;
    }
    let start = i;
    while i < bytes.len() && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'-') {
        i += 1;
    }
    if i == start || !(bytes[start] as char).is_ascii_alphabetic() {
        return None;
    }
    let name = text[start..i].to_ascii_lowercase();
    // Attrs up to `>`, respecting quotes.
    let attr_start = i;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        match (quote, bytes[i]) {
            (Some(q), b) if b == q => quote = None,
            (None, b'"' | b'\'') => quote = Some(bytes[i]),
            (None, b'>') => {
                return Some((closing, name, text[attr_start..i].to_string(), i + 1));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn html_attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut search = 0;
    while let Some(pos) = lower[search..].find(name) {
        let pos = search + pos;
        let before_ok = pos == 0 || !(lower.as_bytes()[pos - 1] as char).is_ascii_alphanumeric();
        let mut i = pos + name.len();
        let bytes = attrs.as_bytes();
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if before_ok && i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && (bytes[i] as char).is_whitespace() {
                i += 1;
            }
            if i < bytes.len() && matches!(bytes[i], b'"' | b'\'') {
                let quote = bytes[i];
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != quote {
                    end += 1;
                }
                return Some(
                    attrs[start..end]
                        .replace("&amp;", "&")
                        .replace("&quot;", "\""),
                );
            }
            let start = i;
            while i < bytes.len() && !(bytes[i] as char).is_whitespace() && bytes[i] != b'>' {
                i += 1;
            }
            return Some(attrs[start..i].to_string());
        }
        search = pos + name.len();
    }
    None
}

impl Parser {
    fn render_link(&mut self, label_html: String, dest: &str) -> String {
        match classify_target(&self.opts, dest, false) {
            Target::Anchor(url) | Target::Local(url) => {
                format!("<a href=\"{}\">{label_html}</a>", escape_attr(&url))
            }
            Target::External(url) => format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{label_html}</a>",
                escape_attr(&url)
            ),
            Target::DataImage(_) | Target::Blocked => label_html,
        }
    }

    fn render_image(&mut self, alt: &str, dest: &str, in_link: bool) -> String {
        let alt_text = plain_inline(alt);
        match classify_target(&self.opts, dest, true) {
            Target::Local(url) | Target::DataImage(url) => format!(
                "<img src=\"{}\" alt=\"{}\">",
                escape_attr(&url),
                escape_attr(&alt_text)
            ),
            Target::External(url) => {
                // Never auto-loaded: alt + click-to-open.
                let label = if alt_text.is_empty() {
                    "image".to_string()
                } else {
                    escape_html(&alt_text)
                };
                if in_link {
                    format!("<span class=\"md-ext-img\">{label} (external image)</span>")
                } else {
                    format!(
                        "<a class=\"md-ext-img\" href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{label} (external image, click to open)</a>",
                        escape_attr(&url)
                    )
                }
            }
            Target::Anchor(_) | Target::Blocked => escape_html(&alt_text),
        }
    }
}

impl Parser {
    /// Inline markdown -> HTML. `in_link` suppresses
    /// nested `<a>` (external image inside a link).
    fn inline(&mut self, text: &str, in_link: bool) -> String {
        let mut out = String::new();
        let bytes = text.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let rest = &text[i..];
            let ch = rest.chars().next().unwrap();
            match ch {
                '\\' => {
                    let next = rest[1..].chars().next();
                    match next {
                        Some('\n') => {
                            out.push_str("<br>");
                            i += 2;
                        }
                        Some(c) if c.is_ascii_punctuation() => {
                            out.push_str(&escape_html(&c.to_string()));
                            i += 1 + c.len_utf8();
                        }
                        _ => {
                            out.push('\\');
                            i += 1;
                        }
                    }
                }
                '`' => {
                    let run = rest.bytes().take_while(|b| *b == b'`').count();
                    // Find a closing run of the same length.
                    let mut j = i + run;
                    let mut closed = None;
                    while j < bytes.len() {
                        if bytes[j] == b'`' {
                            let r = text[j..].bytes().take_while(|b| *b == b'`').count();
                            if r == run {
                                closed = Some((j, j + r));
                                break;
                            }
                            j += r;
                        } else {
                            j += 1;
                        }
                    }
                    match closed {
                        Some((end, after)) => {
                            let mut code = text[i + run..end].replace('\n', " ");
                            if code.len() > 2
                                && code.starts_with(' ')
                                && code.ends_with(' ')
                                && code.trim() != ""
                            {
                                code = code[1..code.len() - 1].to_string();
                            }
                            out.push_str(&format!("<code>{}</code>", escape_html(&code)));
                            i = after;
                        }
                        None => {
                            out.push_str(&"`".repeat(run));
                            i += run;
                        }
                    }
                }
                '!' if rest[1..].starts_with('[') => {
                    match self.parse_link_like(text, i + 1, true, in_link) {
                        Some((html, consumed)) => {
                            out.push_str(&html);
                            i += 1 + consumed;
                        }
                        None => {
                            out.push('!');
                            i += 1;
                        }
                    }
                }
                '[' => match self.parse_link_like(text, i, false, in_link) {
                    Some((html, consumed)) => {
                        out.push_str(&html);
                        i += consumed;
                    }
                    None => {
                        out.push('[');
                        i += 1;
                    }
                },
                '<' => {
                    if rest.starts_with("<!--") {
                        // Comments: dropped in safe mode,
                        // verbatim in full-publish mode.
                        if let Some(end) = rest.find("-->") {
                            if self.opts.trust == MdTrust::FullHtml {
                                out.push_str(&rest[..end + 3]);
                            }
                            i += end + 3;
                            continue;
                        }
                    }
                    // Autolink <https://...> / <a@b.c>.
                    if let Some(end) = rest.find('>') {
                        let inner = &rest[1..end];
                        let lower = inner.to_ascii_lowercase();
                        if lower.starts_with("http://")
                            || lower.starts_with("https://")
                            || lower.starts_with("mailto:")
                        {
                            let label = escape_html(inner);
                            out.push_str(&self.render_link(label, inner));
                            i += end + 1;
                            continue;
                        }
                        if inner.contains('@')
                            && !inner.contains(char::is_whitespace)
                            && !inner.contains('/')
                        {
                            let label = escape_html(inner);
                            out.push_str(&self.render_link(label, &format!("mailto:{inner}")));
                            i += end + 1;
                            continue;
                        }
                    }
                    match self.render_html_inline(rest, in_link) {
                        Some((html, consumed)) => {
                            out.push_str(&html);
                            i += consumed;
                        }
                        None => {
                            out.push_str("&lt;");
                            i += 1;
                        }
                    }
                }
                '*' | '_' | '~' => match self.parse_emphasis(text, i, in_link) {
                    Some((html, consumed)) => {
                        out.push_str(&html);
                        i += consumed;
                    }
                    None => {
                        out.push(ch);
                        i += 1;
                    }
                },
                '&' => {
                    // Pass a well-formed entity through;
                    // a bare & is escaped.
                    let entity_end = rest[1..]
                        .find(';')
                        .filter(|pos| *pos <= 10)
                        .map(|pos| pos + 2);
                    match entity_end {
                        Some(end)
                            if rest[1..end - 1]
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '#') =>
                        {
                            out.push_str(&rest[..end]);
                            i += end;
                        }
                        _ => {
                            out.push_str("&amp;");
                            i += 1;
                        }
                    }
                }
                '\n' => {
                    // Hard break: two+ spaces before the
                    // newline (already emitted as spaces,
                    // trimmed here by the <br> swap).
                    if out.ends_with("  ") {
                        while out.ends_with(' ') {
                            out.pop();
                        }
                        out.push_str("<br>");
                    } else {
                        out.push(' ');
                    }
                    i += 1;
                }
                'h' | 'H'
                    if (rest.to_ascii_lowercase().starts_with("http://")
                        || rest.to_ascii_lowercase().starts_with("https://"))
                        && (i == 0 || !(bytes[i - 1] as char).is_ascii_alphanumeric()) =>
                {
                    // Bare URL autolink (GitHub style).
                    let mut end = 0;
                    for c in rest.chars() {
                        if c.is_whitespace() || c == '<' {
                            break;
                        }
                        end += c.len_utf8();
                    }
                    let mut url = &rest[..end];
                    while url.ends_with(|c| matches!(c, '.' | ',' | ';' | ':' | '!' | '?')) {
                        url = &url[..url.len() - 1];
                    }
                    while url.ends_with(')') && url.matches(')').count() > url.matches('(').count()
                    {
                        url = &url[..url.len() - 1];
                    }
                    let label = escape_html(url);
                    out.push_str(&self.render_link(label, url));
                    i += url.len();
                }
                _ => {
                    out.push_str(&escape_html(&ch.to_string()));
                    i += ch.len_utf8();
                }
            }
        }
        out
    }

    /// `[label](dest)` / `[label][id]` / `[label][]` /
    /// `[id]` starting at the `[`. Images share the
    /// shape with `is_image`.
    fn parse_link_like(
        &mut self,
        text: &str,
        open: usize,
        is_image: bool,
        in_link: bool,
    ) -> Option<(String, usize)> {
        let close = matching_bracket(text, open)?;
        let label = &text[open + 1..close];
        let after = close + 1;
        let rest = &text[after..];
        let (dest, consumed) = if rest.starts_with('(') {
            let (dest, used) = parse_link_dest(rest)?;
            (dest, after - open + used)
        } else if rest.starts_with('[') {
            let id_close = matching_bracket(text, after)?;
            let id_raw = &text[after + 1..id_close];
            let id = if id_raw.trim().is_empty() {
                normalize_ref_id(label)
            } else {
                normalize_ref_id(id_raw)
            };
            let dest = self.refs.get(&id)?.clone();
            (dest, id_close + 1 - open)
        } else {
            // Shortcut reference: only when defined and
            // not a footnote marker.
            if label.starts_with('^') {
                return None;
            }
            let dest = self.refs.get(&normalize_ref_id(label))?.clone();
            (dest, after - open)
        };
        if is_image {
            Some((self.render_image(label, &dest, in_link), consumed))
        } else if in_link {
            // No nested anchors: label only.
            Some((self.inline(label, true), consumed))
        } else {
            let label_html = self.inline(label, true);
            Some((self.render_link(label_html, &dest), consumed))
        }
    }

    fn parse_emphasis(
        &mut self,
        text: &str,
        start: usize,
        in_link: bool,
    ) -> Option<(String, usize)> {
        let rest = &text[start..];
        let marker = rest.chars().next().unwrap();
        // Underscore emphasis never fires intraword
        // (snake_case_name stays literal).
        if marker == '_'
            && start > 0
            && (text.as_bytes()[start - 1] as char).is_ascii_alphanumeric()
        {
            return None;
        }
        let (delim, tag): (&str, &str) = if rest.starts_with("***") || rest.starts_with("___") {
            (&rest[..3], "strongem")
        } else if rest.starts_with("**") || rest.starts_with("__") {
            (&rest[..2], "strong")
        } else if rest.starts_with("~~") {
            ("~~", "del")
        } else if marker == '~' {
            return None;
        } else {
            (&rest[..1], "em")
        };
        let inner_start = start + delim.len();
        if inner_start >= text.len() || text[inner_start..].starts_with(char::is_whitespace) {
            return None;
        }
        // Find the closing delimiter; content may not
        // end in whitespace or be empty.
        let mut search = inner_start;
        loop {
            let pos = text[search..].find(delim)? + search;
            let inner = &text[inner_start..pos];
            if !inner.is_empty()
                && !inner.ends_with(char::is_whitespace)
                && !(marker == '_'
                    && text[pos + delim.len()..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric()))
            {
                let inner_html = self.inline(inner, in_link);
                let html = if tag == "strongem" {
                    format!("<strong><em>{inner_html}</em></strong>")
                } else {
                    format!("<{tag}>{inner_html}</{tag}>")
                };
                return Some((html, pos + delim.len() - start));
            }
            search = pos + delim.len();
            if search >= text.len() {
                return None;
            }
        }
    }

    /// One raw HTML tag (plus `</a>` body for links)
    /// under the trust policy. `None` = not a tag.
    fn render_html_inline(&mut self, rest: &str, in_link: bool) -> Option<(String, usize)> {
        let (closing, name, attrs, consumed) = parse_html_tag(rest)?;
        if self.opts.trust == MdTrust::FullHtml {
            return Some((rest[..consumed].to_string(), consumed));
        }
        // Safe subset (refs #790): details/summary/br/
        // kbd/sub/sup/p-align, attributes stripped;
        // a/img go through the link/image policy;
        // everything else is escaped text.
        match name.as_str() {
            "br" if !closing => Some(("<br>".into(), consumed)),
            "details" | "summary" | "kbd" | "sub" | "sup" => Some((
                if closing {
                    format!("</{name}>")
                } else {
                    format!("<{name}>")
                },
                consumed,
            )),
            "p" => {
                if closing {
                    Some(("</p>".into(), consumed))
                } else {
                    let align = html_attr(&attrs, "align")
                        .map(|a| a.to_ascii_lowercase())
                        .filter(|a| matches!(a.as_str(), "left" | "center" | "right" | "justify"));
                    Some((
                        match align {
                            Some(a) => {
                                format!("<p style=\"text-align:{a}\">")
                            }
                            None => "<p>".into(),
                        },
                        consumed,
                    ))
                }
            }
            "a" if !closing => {
                let href = html_attr(&attrs, "href")?;
                let body_start = consumed;
                let lower = rest.to_ascii_lowercase();
                let close_pos = lower[body_start..].find("</a>")?;
                let inner = &rest[body_start..body_start + close_pos];
                // Inner may hold an <img> (badge): run it
                // through inline so policy applies.
                let label_html = self.inline(inner, true);
                let html = if in_link {
                    label_html
                } else {
                    self.render_link(label_html, &href)
                };
                Some((html, body_start + close_pos + 4))
            }
            "img" if !closing => {
                let src = html_attr(&attrs, "src")?;
                let alt = html_attr(&attrs, "alt").unwrap_or_default();
                Some((self.render_image(&alt, &src, in_link), consumed))
            }
            _ => Some((escape_html(&rest[..consumed]), consumed)),
        }
    }
}

/// Leading-space indent (tab counts as 4).
fn indent_of(line: &str) -> usize {
    let mut n = 0;
    for c in line.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// Strip up to `n` columns of indent.
fn strip_indent(line: &str, n: usize) -> &str {
    let mut rest = line;
    let mut left = n;
    while left > 0 {
        if let Some(r) = rest.strip_prefix(' ') {
            rest = r;
            left -= 1;
        } else if let Some(r) = rest.strip_prefix('\t') {
            rest = r;
            left = left.saturating_sub(4);
        } else {
            break;
        }
    }
    rest
}

struct ListMarker {
    indent: usize,
    ordered: bool,
    start: u64,
    /// Column where item content begins.
    content_indent: usize,
    content: String,
}

fn list_marker(line: &str) -> Option<ListMarker> {
    let indent = indent_of(line);
    if indent > 12 {
        return None;
    }
    let rest = strip_indent(line, indent);
    let bytes = rest.as_bytes();
    let (ordered, start, marker_len) = match bytes.first()? {
        b'-' | b'*' | b'+' => (false, 1, 1),
        b if b.is_ascii_digit() => {
            let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 9 {
                return None;
            }
            let punct = bytes.get(digits)?;
            if *punct != b'.' && *punct != b')' {
                return None;
            }
            (true, rest[..digits].parse::<u64>().unwrap_or(1), digits + 1)
        }
        _ => return None,
    };
    let after = &rest[marker_len..];
    // Marker must be followed by 1-4 spaces (or EOL);
    // `---` / `-foo` are not list items.
    if after.is_empty() {
        return Some(ListMarker {
            indent,
            ordered,
            start,
            content_indent: indent + marker_len + 1,
            content: String::new(),
        });
    }
    let spaces = after.bytes().take_while(|b| *b == b' ').count();
    if spaces == 0 || spaces > 4 {
        return None;
    }
    // Thematic break lookalike: `- - -`.
    if !ordered && after.trim().chars().all(|c| c == '-' || c == ' ') {
        return None;
    }
    Some(ListMarker {
        indent,
        ordered,
        start,
        content_indent: indent + marker_len + spaces,
        content: after[spaces..].to_string(),
    })
}

fn is_thematic_break(trimmed: &str) -> bool {
    let mut chars = trimmed.chars().filter(|c| !c.is_whitespace());
    let Some(first) = chars.next() else {
        return false;
    };
    if !matches!(first, '-' | '*' | '_') {
        return false;
    }
    let mut count = 1;
    for c in chars {
        if c != first {
            return false;
        }
        count += 1;
    }
    count >= 3
}

/// Table delimiter row: `| --- | :-: | ---: |`.
/// Returns per-column alignment ("" / left / center /
/// right) when the row is a valid delimiter.
fn table_delimiter(line: &str) -> Option<Vec<&'static str>> {
    let trimmed = line.trim();
    if !trimmed.contains('-') {
        return None;
    }
    let cells = split_table_row(trimmed);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::new();
    for cell in cells {
        let cell = cell.trim();
        if cell.is_empty() || !cell.chars().all(|c| matches!(c, '-' | ':')) || !cell.contains('-') {
            return None;
        }
        aligns.push(match (cell.starts_with(':'), cell.ends_with(':')) {
            (true, true) => "center",
            (false, true) => "right",
            (true, false) => "left",
            (false, false) => "",
        });
    }
    Some(aligns)
}

/// Split a table row on unescaped `|`, dropping the
/// empty edge cells from leading/trailing pipes.
fn split_table_row(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_code = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                current.push('|');
                chars.next();
            }
            '`' => {
                in_code = !in_code;
                current.push(c);
            }
            '|' if !in_code => {
                cells.push(current.trim().to_string());
                current = String::new();
            }
            _ => current.push(c),
        }
    }
    cells.push(current.trim().to_string());
    if cells.first().is_some_and(|c| c.is_empty()) {
        cells.remove(0);
    }
    if cells.last().is_some_and(|c| c.is_empty()) {
        cells.pop();
    }
    cells
}

impl Parser {
    fn heading(&mut self, level: u8, text: &str) -> String {
        let plain = plain_inline(text);
        let base = slugify(&plain);
        let count = self.heading_ids.entry(base.clone()).or_insert(0);
        let id = if *count == 0 {
            base.clone()
        } else {
            format!("{base}-{count}")
        };
        *count += 1;
        if level == 1 && self.first_h1.is_none() && !plain.is_empty() {
            self.first_h1 = Some(plain.clone());
        }
        self.headings.push((level, plain, id.clone()));
        let inner = self.inline(text.trim(), false);
        format!(
            "<h{level} id=\"{}\">{inner} <a class=\"md-anchor\" href=\"#{}\" aria-label=\"link to this heading\">#</a></h{level}>",
            escape_attr(&id),
            escape_attr(&id)
        )
    }

    /// Block markdown -> HTML over owned lines (list /
    /// blockquote recursion dedents into new vectors).
    fn blocks(&mut self, lines: &[String]) -> String {
        let mut out = String::new();
        let mut i = 0usize;
        while i < lines.len() {
            let line = &lines[i];
            let trimmed = line.trim();
            if trimmed.is_empty() {
                i += 1;
                continue;
            }
            // Fenced code.
            let fence = fence_start(trimmed);
            if let Some((marker, len, info)) = fence {
                let lang = info.split_whitespace().next().unwrap_or("");
                let mut code = String::new();
                i += 1;
                while i < lines.len() {
                    let t = lines[i].trim();
                    let closes = t.len() >= len
                        && t.chars().take(len).all(|c| c == marker)
                        && (marker == '~' || !t[len..].contains('`'));
                    if closes {
                        i += 1;
                        break;
                    }
                    code.push_str(&lines[i]);
                    code.push('\n');
                    i += 1;
                }
                let label = if lang.is_empty() {
                    String::new()
                } else {
                    format!("<div class=\"md-code-lang\">{}</div>", escape_html(lang))
                };
                let class = if lang.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{}\"", escape_attr(lang))
                };
                out.push_str(&format!(
                    "<div class=\"md-code\">{label}<pre><code{class}>{}</code></pre></div>",
                    escape_html(code.trim_end_matches('\n'))
                ));
                continue;
            }
            // ATX heading.
            if let Some((level, text)) = atx_heading(trimmed) {
                out.push_str(&self.heading(level, &text));
                i += 1;
                continue;
            }
            // Thematic break.
            if is_thematic_break(trimmed) {
                out.push_str("<hr>");
                i += 1;
                continue;
            }
            // Blockquote: strip `>` and recurse. Blank
            // lines inside continue only when a later
            // line resumes the quote.
            if trimmed.starts_with('>') {
                let mut inner: Vec<String> = Vec::new();
                while i < lines.len() {
                    let t = lines[i].trim_start();
                    if let Some(rest) = t.strip_prefix('>') {
                        inner.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
                        i += 1;
                    } else if t.is_empty()
                        && lines[i + 1..]
                            .iter()
                            .find(|l| !l.trim().is_empty())
                            .is_some_and(|l| l.trim_start().starts_with('>'))
                    {
                        inner.push(String::new());
                        i += 1;
                    } else {
                        break;
                    }
                }
                let inner_html = self.blocks(&inner);
                out.push_str(&format!("<blockquote>{inner_html}</blockquote>"));
                continue;
            }
            // Table: header row + delimiter row.
            if trimmed.contains('|')
                && i + 1 < lines.len()
                && table_delimiter(&lines[i + 1]).is_some()
            {
                let aligns = table_delimiter(&lines[i + 1]).unwrap();
                let header = split_table_row(trimmed);
                if header.len() == aligns.len() {
                    i += 2;
                    let mut rows: Vec<Vec<String>> = Vec::new();
                    while i < lines.len() && !lines[i].trim().is_empty() && lines[i].contains('|') {
                        rows.push(split_table_row(lines[i].trim()));
                        i += 1;
                    }
                    out.push_str("<table><thead><tr>");
                    for (cell, align) in header.iter().zip(&aligns) {
                        let style = if align.is_empty() {
                            String::new()
                        } else {
                            format!(" style=\"text-align:{align}\"")
                        };
                        let inner = self.inline(cell, false);
                        out.push_str(&format!("<th{style}>{inner}</th>"));
                    }
                    out.push_str("</tr></thead><tbody>");
                    for row in rows {
                        out.push_str("<tr>");
                        for col in 0..aligns.len() {
                            let cell = row.get(col).map(String::as_str).unwrap_or("");
                            let style = if aligns[col].is_empty() {
                                String::new()
                            } else {
                                format!(" style=\"text-align:{}\"", aligns[col])
                            };
                            let inner = self.inline(cell, false);
                            out.push_str(&format!("<td{style}>{inner}</td>"));
                        }
                        out.push_str("</tr>");
                    }
                    out.push_str("</tbody></table>");
                    continue;
                }
            }
            // List.
            if list_marker(line).is_some() {
                let (html, next) = self.list(lines, i);
                out.push_str(&html);
                i = next;
                continue;
            }
            // Raw HTML block.
            if trimmed.starts_with('<') {
                if let Some((html, next)) = self.html_block(lines, i) {
                    out.push_str(&html);
                    i = next;
                    continue;
                }
            }
            // Indented code (after a blank / at start;
            // paragraph continuation never reaches here
            // because paragraphs consume their lines).
            if indent_of(line) >= 4 {
                let mut code = String::new();
                while i < lines.len() && (indent_of(&lines[i]) >= 4 || lines[i].trim().is_empty()) {
                    if lines[i].trim().is_empty() {
                        // Peek: blank ends the block
                        // unless more indented code follows.
                        let more = lines[i + 1..]
                            .iter()
                            .find(|l| !l.trim().is_empty())
                            .is_some_and(|l| indent_of(l) >= 4);
                        if !more {
                            break;
                        }
                        code.push('\n');
                    } else {
                        code.push_str(strip_indent(&lines[i], 4));
                        code.push('\n');
                    }
                    i += 1;
                }
                out.push_str(&format!(
                    "<div class=\"md-code\"><pre><code>{}</code></pre></div>",
                    escape_html(code.trim_end_matches('\n'))
                ));
                continue;
            }
            // Paragraph (with setext heading check).
            let mut para: Vec<String> = vec![line.clone()];
            i += 1;
            let mut setext: Option<u8> = None;
            while i < lines.len() {
                let next = &lines[i];
                let t = next.trim();
                if t.is_empty() {
                    break;
                }
                if para.len() == 1 {
                    if !t.is_empty() && t.chars().all(|c| c == '=') {
                        setext = Some(1);
                        i += 1;
                        break;
                    }
                    if t.len() >= 2 && t.chars().all(|c| c == '-') {
                        setext = Some(2);
                        i += 1;
                        break;
                    }
                }
                if interrupts_paragraph(next) {
                    break;
                }
                // A table can start on the next line
                // pair; the header is this line.
                if t.contains('|')
                    && i + 1 < lines.len()
                    && table_delimiter(&lines[i + 1]).is_some()
                {
                    break;
                }
                para.push(next.clone());
                i += 1;
            }
            if let Some(level) = setext {
                let text = para[0].trim().to_string();
                out.push_str(&self.heading(level, &text));
            } else {
                let joined = para
                    .iter()
                    .map(|l| l.trim_end())
                    .collect::<Vec<_>>()
                    .join("\n");
                let inner = self.inline(joined.trim(), false);
                out.push_str(&format!("<p>{inner}</p>"));
            }
        }
        out
    }

    /// Raw HTML block. Full trust: verbatim until a
    /// blank line. Safe: allowed block tags emit clean
    /// and markdown inside (details) keeps parsing on
    /// following lines; `a`/`img` lines go through
    /// inline policy as a paragraph; anything else is
    /// not an HTML block (paragraph path escapes it).
    fn html_block(&mut self, lines: &[String], start: usize) -> Option<(String, usize)> {
        let trimmed = lines[start].trim();
        if trimmed.starts_with("<!--") {
            // Comment block until -->.
            let mut i = start;
            let mut text = String::new();
            while i < lines.len() {
                text.push_str(&lines[i]);
                text.push('\n');
                let done = lines[i].contains("-->");
                i += 1;
                if done {
                    break;
                }
            }
            return Some((
                if self.opts.trust == MdTrust::FullHtml {
                    text
                } else {
                    String::new()
                },
                i,
            ));
        }
        let (_, name, _, _) = parse_html_tag(trimmed)?;
        if self.opts.trust == MdTrust::FullHtml {
            let mut i = start;
            let mut text = String::new();
            while i < lines.len() && !lines[i].trim().is_empty() {
                text.push_str(&lines[i]);
                text.push('\n');
                i += 1;
            }
            return Some((text, i));
        }
        match name.as_str() {
            "details" | "summary" | "p" => {
                // The whole line through inline policy:
                // tags sanitized, text/images policied.
                // A lone opening tag stays open so the
                // markdown after it renders inside.
                let html = self.inline(trimmed, false);
                Some((html, start + 1))
            }
            "a" | "img" => {
                let inner = self.inline(trimmed, false);
                Some((format!("<p>{inner}</p>"), start + 1))
            }
            _ => None,
        }
    }
}

fn fence_start(trimmed: &str) -> Option<(char, usize, String)> {
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|c| *c == marker).count();
    if len < 3 {
        return None;
    }
    let info = trimmed[len..].trim().to_string();
    if marker == '`' && info.contains('`') {
        return None;
    }
    Some((marker, len, info))
}

fn atx_heading(trimmed: &str) -> Option<(u8, String)> {
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let mut text = rest.trim().to_string();
    // Closing hashes: `## Title ##`.
    if text.ends_with('#') {
        let stripped = text.trim_end_matches('#');
        if stripped.ends_with(char::is_whitespace) {
            text = stripped.trim_end().to_string();
        }
    }
    Some((hashes as u8, text))
}

/// Does this line interrupt a paragraph?
fn interrupts_paragraph(line: &str) -> bool {
    let trimmed = line.trim();
    if fence_start(trimmed).is_some()
        || atx_heading(trimmed).is_some()
        || trimmed.starts_with('>')
        || is_thematic_break(trimmed)
    {
        return true;
    }
    // Lists interrupt only with content; ordered only
    // from 1 (CommonMark), so `2026. year` in prose
    // stays prose.
    if let Some(marker) = list_marker(line) {
        if !marker.content.trim().is_empty() && (!marker.ordered || marker.start == 1) {
            return true;
        }
    }
    false
}

impl Parser {
    /// One list starting at `start`; returns HTML and
    /// the next unconsumed line. Nested lists recurse
    /// through item content blocks.
    fn list(&mut self, lines: &[String], start: usize) -> (String, usize) {
        let first = list_marker(&lines[start]).unwrap();
        let base_indent = first.indent;
        let ordered = first.ordered;
        let start_num = first.start;
        let mut items: Vec<(Vec<String>, Option<bool>)> = Vec::new();
        let mut loose = false;
        let mut i = start;
        while i < lines.len() {
            let Some(marker) = list_marker(&lines[i]) else {
                break;
            };
            if marker.indent != base_indent || marker.ordered != ordered {
                break;
            }
            let content_indent = marker.content_indent;
            let mut content: Vec<String> = vec![marker.content.clone()];
            i += 1;
            // Collect this item's continuation lines.
            while i < lines.len() {
                let line = &lines[i];
                if line.trim().is_empty() {
                    // Blank: item continues only if a
                    // later line is indented content or
                    // a nested list; a sibling item after
                    // the blank makes the list loose.
                    let next = lines[i + 1..]
                        .iter()
                        .position(|l| !l.trim().is_empty())
                        .map(|p| i + 1 + p);
                    match next {
                        Some(n)
                            if indent_of(&lines[n]) >= content_indent
                                || list_marker(&lines[n])
                                    .is_some_and(|m| m.indent > base_indent) =>
                        {
                            loose = true;
                            content.push(String::new());
                            i += 1;
                        }
                        Some(n)
                            if list_marker(&lines[n]).is_some_and(|m| {
                                m.indent == base_indent && m.ordered == ordered
                            }) =>
                        {
                            loose = true;
                            i = n;
                            break;
                        }
                        _ => {
                            i += 1;
                            break;
                        }
                    }
                    continue;
                }
                if let Some(m) = list_marker(line) {
                    if m.indent == base_indent && m.ordered == ordered {
                        break; // sibling item
                    }
                    if m.indent > base_indent {
                        // Nested list: dedent to content.
                        content.push(strip_indent(line, content_indent.min(m.indent)).to_string());
                        i += 1;
                        continue;
                    }
                    break;
                }
                if indent_of(line) >= content_indent {
                    content.push(strip_indent(line, content_indent).to_string());
                    i += 1;
                    continue;
                }
                // Lazy paragraph continuation.
                if !content.last().is_some_and(|l| l.trim().is_empty())
                    && !interrupts_paragraph(line)
                {
                    content.push(line.trim().to_string());
                    i += 1;
                    continue;
                }
                break;
            }
            // Task list checkbox on the first line.
            let mut task: Option<bool> = None;
            if let Some(first_line) = content.first().cloned() {
                let t = first_line.trim_start();
                for (prefix, checked) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                    if let Some(rest) = t.strip_prefix(prefix) {
                        task = Some(checked);
                        content[0] = rest.to_string();
                        break;
                    }
                }
                if task.is_none() && (t == "[ ]" || t == "[x]" || t == "[X]") {
                    task = Some(t != "[ ]");
                    content[0] = String::new();
                }
            }
            items.push((content, task));
        }
        let tag = if ordered { "ol" } else { "ul" };
        let start_attr = if ordered && start_num != 1 {
            format!(" start=\"{start_num}\"")
        } else {
            String::new()
        };
        let mut out = format!("<{tag}{start_attr}>");
        for (content, task) in items {
            let mut inner = self.blocks(&content);
            if !loose {
                // Tight list: unwrap the first paragraph.
                if let Some(rest) = inner.strip_prefix("<p>") {
                    if let Some(end) = rest.find("</p>") {
                        inner = format!("{}{}", &rest[..end], &rest[end + 4..]);
                    }
                }
            }
            let checkbox = match task {
                Some(true) => "<input type=\"checkbox\" disabled checked> ",
                Some(false) => "<input type=\"checkbox\" disabled> ",
                None => "",
            };
            let class = if task.is_some() {
                " class=\"md-task\""
            } else {
                ""
            };
            out.push_str(&format!("<li{class}>{checkbox}{inner}</li>"));
        }
        out.push_str(&format!("</{tag}>"));
        (out, i)
    }
}

/// Reference definitions `[id]: dest "title"` outside
/// fenced code: collected, lines blanked so they do
/// not render. Footnotes (`[^id]:`) are not supported
/// and stay literal text.
fn extract_ref_defs(lines: &mut [String]) -> HashMap<String, String> {
    let mut refs = HashMap::new();
    let mut in_fence: Option<(char, usize)> = None;
    for line in lines.iter_mut() {
        let trimmed = line.trim();
        if let Some((marker, len, _)) = fence_start(trimmed) {
            match in_fence {
                None => in_fence = Some((marker, len)),
                Some((m, l)) if m == marker && len >= l => {
                    in_fence = None;
                }
                _ => {}
            }
            continue;
        }
        if in_fence.is_some() {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix('[') else {
            continue;
        };
        let Some(close) = rest.find("]:") else {
            continue;
        };
        let id = &rest[..close];
        if id.is_empty() || id.starts_with('^') {
            continue;
        }
        let after = rest[close + 2..].trim();
        let dest = if let Some(stripped) = after.strip_prefix('<') {
            match stripped.find('>') {
                Some(end) => stripped[..end].to_string(),
                None => continue,
            }
        } else {
            after.split_whitespace().next().unwrap_or("").to_string()
        };
        if dest.is_empty() {
            continue;
        }
        refs.entry(normalize_ref_id(id)).or_insert(dest);
        *line = String::new();
    }
    refs
}

/// Render markdown to body HTML (refs #790). The
/// caller wraps it in page chrome / CSP.
pub fn render_markdown(source: &str, opts: &MdOptions) -> MdRendered {
    let (front_title, rest) = split_frontmatter(source);
    let mut lines: Vec<String> = rest
        .lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    let refs = extract_ref_defs(&mut lines);
    let mut parser = Parser {
        opts: opts.clone(),
        refs,
        headings: Vec::new(),
        heading_ids: HashMap::new(),
        first_h1: None,
    };
    let body = parser.blocks(&lines);
    MdRendered {
        title: front_title.or(parser.first_h1),
        body,
        headings: parser.headings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages_opts() -> MdOptions {
        MdOptions {
            trust: MdTrust::FullHtml,
            url_prefix: Some("/localhost/alpha/".into()),
            base_dir: vec![],
        }
    }
    fn safe_opts() -> MdOptions {
        MdOptions {
            trust: MdTrust::SafeHtml,
            url_prefix: Some("/localhost/alpha/".into()),
            base_dir: vec![],
        }
    }
    fn report_opts() -> MdOptions {
        MdOptions {
            trust: MdTrust::SafeHtml,
            url_prefix: None,
            base_dir: vec![],
        }
    }

    #[test]
    fn blocks_table_task_code_quote_hr() {
        let md = "# Title\n\n## Setup\n\n| Name | Done |\n| :--- | ---: |\n| a | **yes** |\n\n- [x] shipped\n- [ ] pending\n  - nested *item*\n- plain\n\n1. one\n2. two\n\n> quoted `code`\n\n---\n\n```rust\nfn main() { let x = \"<tag>\"; }\n```\n";
        let r = render_markdown(md, &pages_opts());
        assert_eq!(r.title.as_deref(), Some("Title"));
        assert!(r.body.contains("<h1 id=\"title\">"), "{}", r.body);
        assert!(r.body.contains("<h2 id=\"setup\">"), "{}", r.body);
        assert!(r.body.contains("<table>"), "{}", r.body);
        assert!(r.body.contains("text-align:left"), "{}", r.body);
        assert!(r.body.contains("text-align:right"), "{}", r.body);
        assert!(r.body.contains("<strong>yes</strong>"), "{}", r.body);
        assert!(
            r.body
                .contains("<input type=\"checkbox\" disabled checked>"),
            "{}",
            r.body
        );
        assert!(
            r.body.contains("<input type=\"checkbox\" disabled>"),
            "{}",
            r.body
        );
        assert!(r.body.contains("nested <em>item</em>"), "{}", r.body);
        assert!(r.body.contains("<ol>"), "{}", r.body);
        assert!(r.body.contains("<blockquote>"), "{}", r.body);
        assert!(r.body.contains("<hr>"), "{}", r.body);
        assert!(
            r.body.contains("<div class=\"md-code-lang\">rust</div>"),
            "{}",
            r.body
        );
        assert!(r.body.contains("&lt;tag&gt;"), "{}", r.body);
        assert_eq!(r.headings.len(), 2);
    }

    #[test]
    fn frontmatter_title_hidden_and_heading_dedupe() {
        let md = "---\ntitle: My Guide\nauthor: x\n---\n# Hello World\n\n## Hello World\n\n## Hello World\n";
        let r = render_markdown(md, &pages_opts());
        assert_eq!(r.title.as_deref(), Some("My Guide"));
        assert!(!r.body.contains("author"), "{}", r.body);
        assert!(r.body.contains("id=\"hello-world\""), "{}", r.body);
        assert!(r.body.contains("id=\"hello-world-1\""), "{}", r.body);
        assert!(r.body.contains("id=\"hello-world-2\""), "{}", r.body);
        // No frontmatter close: not frontmatter.
        let r2 = render_markdown("---\n\ntext\n", &pages_opts());
        assert!(r2.body.contains("<hr>"), "{}", r2.body);
    }

    #[test]
    fn link_and_image_policy_local_first() {
        let mut opts = pages_opts();
        opts.base_dir = vec!["sub".into()];
        let md = "[guide](../guide.md#setup) [escape](../../secret.md) \
                  [js](javascript:alert(1)) [file](file:///etc/passwd) \
                  [ext](https://example.com/x) [anchor](#setup) \
                  ![local](../img/logo.png) \
                  ![badge](https://example.com/badge.svg) \
                  ![data](data:image/png;base64,iVBORw0=) \
                  [ref][r1]\n\n[r1]: ../other.md \"Other\"\n";
        let r = render_markdown(md, &opts);
        assert!(
            r.body.contains("href=\"/localhost/alpha/guide.md#setup\""),
            "{}",
            r.body
        );
        assert!(!r.body.contains("secret.md\""), "{}", r.body);
        assert!(
            r.body.contains(">escape<") || r.body.contains("escape"),
            "{}",
            r.body
        );
        assert!(!r.body.contains("javascript:"), "{}", r.body);
        assert!(!r.body.contains("file:///"), "{}", r.body);
        assert!(
            r.body.contains(
                "href=\"https://example.com/x\" target=\"_blank\" rel=\"noopener noreferrer\""
            ),
            "{}",
            r.body
        );
        assert!(r.body.contains("href=\"#setup\""), "{}", r.body);
        assert!(
            r.body.contains("src=\"/localhost/alpha/img/logo.png\""),
            "{}",
            r.body
        );
        // External image: no <img>, click-to-open link.
        assert!(!r.body.contains("<img src=\"https://"), "{}", r.body);
        assert!(r.body.contains("md-ext-img"), "{}", r.body);
        assert!(r.body.contains("src=\"data:image/png"), "{}", r.body);
        assert!(
            r.body.contains("href=\"/localhost/alpha/other.md\""),
            "{}",
            r.body
        );
        // Referenced-only extraction sees used locals.
        let refs = extract_local_refs(&r.body, "/localhost/alpha/");
        assert!(refs.contains(&"guide.md".to_string()), "{refs:?}");
        assert!(refs.contains(&"img/logo.png".to_string()), "{refs:?}");
        assert!(refs.contains(&"other.md".to_string()), "{refs:?}");
        assert!(!refs.iter().any(|x| x.contains("secret")), "{refs:?}");
    }

    #[test]
    fn raw_html_split_full_vs_safe() {
        let md = "# T\n\n<div class=\"x\"><script>alert(1)</script></div>\n\n<details><summary>More</summary>\n\ninner **md**\n\n</details>\n\n<p align=\"center\"><img src=\"logo.png\" alt=\"logo\"></p>\n\npress <kbd>Ctrl</kbd> <span style=\"color:red\" onclick=\"x()\">hi</span>\n";
        let full = render_markdown(md, &pages_opts());
        assert!(
            full.body.contains("<script>alert(1)</script>"),
            "{}",
            full.body
        );
        let safe = render_markdown(md, &safe_opts());
        assert!(!safe.body.contains("<script>"), "{}", safe.body);
        assert!(safe.body.contains("&lt;script&gt;"), "{}", safe.body);
        assert!(safe.body.contains("<details>"), "{}", safe.body);
        assert!(
            safe.body.contains("<summary>More</summary>"),
            "{}",
            safe.body
        );
        assert!(
            safe.body.contains("inner <strong>md</strong>"),
            "{}",
            safe.body
        );
        assert!(
            safe.body.contains("<p style=\"text-align:center\">"),
            "{}",
            safe.body
        );
        assert!(
            safe.body.contains("src=\"/localhost/alpha/logo.png\""),
            "{}",
            safe.body
        );
        assert!(safe.body.contains("<kbd>Ctrl</kbd>"), "{}", safe.body);
        assert!(!safe.body.contains("onclick=\"x()\">hi"), "{}", safe.body);
        assert!(!safe.body.contains("<span"), "{}", safe.body);
    }

    #[test]
    fn safe_mode_dotfiles_and_report_relative_blocked() {
        let md = "[env](.env) [git](.git/config) [ok](docs/guide.md)\n";
        let safe = render_markdown(md, &safe_opts());
        assert!(
            !safe.body.contains("href=\"/localhost/alpha/.env\""),
            "{}",
            safe.body
        );
        assert!(!safe.body.contains(".git/config\""), "{}", safe.body);
        assert!(
            safe.body
                .contains("href=\"/localhost/alpha/docs/guide.md\""),
            "{}",
            safe.body
        );
        // Report: relative has no jail -> plain text,
        // external + anchor + table still render.
        let rep = render_markdown(
            "[local](guide.md) [ext](https://example.com) [a](#x)\n\n| A |\n| --- |\n| 1 |\n",
            &report_opts(),
        );
        assert!(!rep.body.contains("guide.md\""), "{}", rep.body);
        assert!(rep.body.contains("target=\"_blank\""), "{}", rep.body);
        assert!(rep.body.contains("href=\"#x\""), "{}", rep.body);
        assert!(rep.body.contains("<table>"), "{}", rep.body);
    }

    #[test]
    fn inline_emphasis_code_and_snake_case() {
        let md = "a **bold _em_** and `x < y` and snake_case_name and ~~gone~~ and https://example.com/path.\n";
        let r = render_markdown(md, &pages_opts());
        assert!(
            r.body.contains("<strong>bold <em>em</em></strong>"),
            "{}",
            r.body
        );
        assert!(r.body.contains("<code>x &lt; y</code>"), "{}", r.body);
        assert!(r.body.contains("snake_case_name"), "{}", r.body);
        assert!(!r.body.contains("<em>case</em>"), "{}", r.body);
        assert!(r.body.contains("<del>gone</del>"), "{}", r.body);
        assert!(
            r.body.contains("href=\"https://example.com/path\""),
            "{}",
            r.body
        );
    }
}
