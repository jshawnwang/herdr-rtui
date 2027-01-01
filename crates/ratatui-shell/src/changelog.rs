//! Embedded changelog: `CHANGELOG.md` compiled in with
//! `include_str!` (so `--changelog` and the `changelog` mod work
//! from a release tarball with no repo checkout) and parsed into
//! per-version entries for mods.
//!
//! Format parsed (Keep-a-Changelog-ish, as this repo writes it):
//!
//! ```md
//! # Changelog
//!
//! ## Unreleased
//!
//! ### Added
//!
//! - ...
//!
//! ## 0.1.0 — 2026-12-11
//! ```
//!
//! Each `## ` heading starts an entry; `### ` headings inside it
//! become named sections. The first token of the heading is the
//! version (`Unreleased` or e.g. `0.1.0`, a leading `v` is kept in
//! `title` but stripped from `version`), and a `YYYY-MM-DD` date
//! anywhere in the heading becomes `date`. Anything before the
//! first `## ` (the `# Changelog` title) is ignored.

use serde::Serialize;

/// The full changelog markdown, embedded at compile time.
pub const CHANGELOG_MD: &str = include_str!("../../../CHANGELOG.md");

/// Version of this build (workspace version, shared by all
/// crates), used to mark the current entry.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// One `### ` subsection of a changelog entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangelogSection {
    pub title: String,
    pub lines: Vec<String>,
}

/// One `## ` version entry. In JS (`herdr.changelog()`):
/// `{version, date, title, body, lines, sections, current}` —
/// `date` is `null` when the heading has none (e.g. Unreleased).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: Option<String>,
    /// Full heading text after `## `, as written.
    pub title: String,
    /// Entry body markdown (heading excluded, blank edges trimmed).
    pub body: String,
    /// `body` split into lines, for cell rendering.
    pub lines: Vec<String>,
    pub sections: Vec<ChangelogSection>,
    /// True when `version` is this build's version.
    pub current: bool,
}

/// Parse changelog markdown into entries, newest first (file
/// order). Pure, so it is unit-testable on fixture text.
pub fn parse_changelog(md: &str) -> Vec<ChangelogEntry> {
    parse_changelog_for(md, CURRENT_VERSION)
}

fn parse_changelog_for(md: &str, current_version: &str) -> Vec<ChangelogEntry> {
    let mut entries: Vec<ChangelogEntry> = Vec::new();
    let mut body_lines: Vec<String> = Vec::new();
    let flush = |entries: &mut Vec<ChangelogEntry>, body: &mut Vec<String>| {
        if let Some(entry) = entries.last_mut() {
            while body.first().is_some_and(|l| l.trim().is_empty()) {
                body.remove(0);
            }
            while body.last().is_some_and(|l| l.trim().is_empty()) {
                body.pop();
            }
            entry.body = body.join("\n");
            entry.lines = std::mem::take(body);
            entry.sections = parse_sections(&entry.lines);
        } else {
            body.clear();
        }
    };
    for line in md.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            flush(&mut entries, &mut body_lines);
            let title = heading.trim().to_string();
            let version = title
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches(|c| c == '[' || c == ']')
                .trim_start_matches('v')
                .to_string();
            entries.push(ChangelogEntry {
                current: version == current_version.trim_start_matches('v'),
                date: find_date(&title),
                version,
                title,
                body: String::new(),
                lines: Vec::new(),
                sections: Vec::new(),
            });
        } else if !entries.is_empty() {
            body_lines.push(line.to_string());
        }
    }
    flush(&mut entries, &mut body_lines);
    // In-development version ahead of the changelog (e.g. 0.3.0
    // switched before its release assembles): the Unreleased
    // entry is this build's current entry, never a past release
    // dressed as current.
    if !entries.iter().any(|e| e.current) {
        if let Some(unreleased) =
            entries.iter_mut().find(|e| e.version == "Unreleased")
        {
            unreleased.current = true;
        }
    }
    entries
}

fn parse_sections(lines: &[String]) -> Vec<ChangelogSection> {
    let mut sections: Vec<ChangelogSection> = Vec::new();
    for line in lines {
        if let Some(heading) = line.strip_prefix("### ") {
            sections.push(ChangelogSection {
                title: heading.trim().to_string(),
                lines: Vec::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            section.lines.push(line.clone());
        }
    }
    for section in &mut sections {
        while section.lines.first().is_some_and(|l| l.trim().is_empty()) {
            section.lines.remove(0);
        }
        while section.lines.last().is_some_and(|l| l.trim().is_empty()) {
            section.lines.pop();
        }
    }
    sections
}

/// First `YYYY-MM-DD`-shaped token in `text`, if any.
fn find_date(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() < 10 {
        return None;
    }
    for i in 0..=bytes.len() - 10 {
        let w = &bytes[i..i + 10];
        let digit = |b: u8| b.is_ascii_digit();
        if digit(w[0])
            && digit(w[1])
            && digit(w[2])
            && digit(w[3])
            && w[4] == b'-'
            && digit(w[5])
            && digit(w[6])
            && w[7] == b'-'
            && digit(w[8])
            && digit(w[9])
        {
            return Some(text[i..i + 10].to_string());
        }
    }
    None
}

/// Entries of the embedded changelog, newest first.
pub fn entries() -> Vec<ChangelogEntry> {
    parse_changelog(CHANGELOG_MD)
}

/// Entries as JSON, for injection into the mod runtime
/// (`globalThis.__rtui_changelog`). Parsed once per process.
#[cfg(feature = "quickjs")]
pub fn entries_json() -> &'static str {
    static JSON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    JSON.get_or_init(|| {
        serde_json::to_string(&entries()).unwrap_or_else(|_| "[]".to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
# Changelog

Intro before the first entry is ignored.

## Unreleased

### Added

- New thing.
- Another thing, wrapped
  onto a second line.

### Fixed

- A bug.

## v0.1.0 — 2026-12-11

First release notes.

### Added

- The TUI.

## [0.0.1] - 2026-01-02

- Old.
";

    #[test]
    fn parses_versions_dates_and_sections() {
        let entries = parse_changelog_for(FIXTURE, "0.1.0");
        assert_eq!(entries.len(), 3);

        let unreleased = &entries[0];
        assert_eq!(unreleased.version, "Unreleased");
        assert_eq!(unreleased.date, None);
        assert!(!unreleased.current);
        assert_eq!(unreleased.sections.len(), 2);
        assert_eq!(unreleased.sections[0].title, "Added");
        assert!(unreleased.sections[0]
            .lines
            .iter()
            .any(|l| l == "- New thing."));
        assert_eq!(unreleased.sections[1].title, "Fixed");
        assert!(unreleased.body.starts_with("### Added"));
        assert_eq!(unreleased.lines.join("\n"), unreleased.body);

        let release = &entries[1];
        assert_eq!(release.version, "0.1.0", "leading v stripped");
        assert_eq!(release.title, "v0.1.0 — 2026-12-11");
        assert_eq!(release.date.as_deref(), Some("2026-12-11"));
        assert!(release.current);
        assert!(release.body.starts_with("First release notes."));
        assert_eq!(release.sections[0].title, "Added");

        let old = &entries[2];
        assert_eq!(old.version, "0.0.1", "brackets stripped");
        assert_eq!(old.date.as_deref(), Some("2026-01-02"));
        assert!(!old.current);
        assert!(old.sections.is_empty());
    }

    #[test]
    fn version_ahead_of_changelog_marks_unreleased_current() {
        let entries = parse_changelog_for(FIXTURE, "9.9.9");
        assert!(entries[0].current);
        assert_eq!(entries.iter().filter(|e| e.current).count(), 1);
    }

    #[test]
    fn embedded_changelog_has_current_release() {
        let entries = entries();
        assert!(entries.len() >= 2, "{entries:?}");
        let current: Vec<_> = entries.iter().filter(|e| e.current).collect();
        assert_eq!(current.len(), 1, "exactly one current entry");
        if CHANGELOG_MD.contains(&format!("## {CURRENT_VERSION}")) {
            assert_eq!(current[0].version, CURRENT_VERSION);
            assert!(current[0].date.is_some());
        } else {
            // Version switched ahead of release: Unreleased is
            // current, no date claimed.
            assert_eq!(current[0].version, "Unreleased");
            assert!(current[0].date.is_none());
        }
        assert!(CHANGELOG_MD.starts_with("# Changelog"));
    }

    #[test]
    fn empty_and_heading_only_inputs() {
        assert!(parse_changelog_for("", "0.1.0").is_empty());
        assert!(parse_changelog_for("# Changelog\n\nno entries\n", "0.1.0").is_empty());
        let one = parse_changelog_for("## Unreleased\n", "0.1.0");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].body, "");
        assert!(one[0].lines.is_empty());
    }
}
