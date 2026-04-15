//! Pure lint rules over raw text (pre-parse).
//!
//! Each rule is a free function `fn(&str, ..) -> Vec<Finding>` so that tests
//! can hit them directly without any IO.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    /// 1-indexed line number. 0 means "whole file".
    pub line: usize,
    /// 1-indexed column. 0 means "n/a".
    pub col: usize,
    pub message: String,
}

impl Finding {
    pub fn new(
        rule: &'static str,
        severity: Severity,
        line: usize,
        col: usize,
        message: impl Into<String>,
    ) -> Self {
        Finding {
            rule,
            severity,
            line,
            col,
            message: message.into(),
        }
    }
}

pub const ALL_RULES: &[&str] = &[
    "trailing-whitespace",
    "tabs",
    "no-trailing-newline",
    "bom",
    "crlf",
    "long-line",
    "duplicate-key",
    "indent-mix",
    "empty-value",
];

/// Run every enabled rule against `text`. `disabled` is a list of rule ids
/// to skip. `max_line_length` is used by `long-line`.
pub fn run_all(text: &str, disabled: &[String], max_line_length: usize) -> Vec<Finding> {
    let is_off = |id: &str| disabled.iter().any(|d| d == id);

    let mut out = Vec::new();

    // BOM check runs on the raw string, then we strip it for the rest so
    // the other rules don't get confused by the leading bytes.
    let mut body = text;
    if !is_off("bom") {
        if let Some(f) = check_bom(text) {
            out.push(f);
        }
    }
    if body.starts_with('\u{feff}') {
        body = &body[3..];
    }

    if !is_off("crlf") {
        out.extend(check_crlf(body));
    }
    // Normalize CRLF -> LF for the line-based rules. We want the findings
    // on the logical line, not one finding per CR.
    let normalized: String;
    let lines_source: &str = if body.contains("\r\n") {
        normalized = body.replace("\r\n", "\n");
        &normalized
    } else {
        body
    };

    if !is_off("no-trailing-newline") {
        if let Some(f) = check_trailing_newline(lines_source) {
            out.push(f);
        }
    }
    if !is_off("trailing-whitespace") {
        out.extend(check_trailing_whitespace(lines_source));
    }
    if !is_off("tabs") {
        out.extend(check_tabs(lines_source));
    }
    if !is_off("long-line") {
        out.extend(check_long_line(lines_source, max_line_length));
    }
    if !is_off("indent-mix") {
        out.extend(check_indent_mix(lines_source));
    }

    out.sort_by_key(|f| (f.line, f.col, f.rule));
    out
}

pub fn check_bom(text: &str) -> Option<Finding> {
    if text.starts_with('\u{feff}') {
        Some(Finding::new(
            "bom",
            Severity::Error,
            1,
            1,
            "file starts with a UTF-8 BOM; YAML does not allow it",
        ))
    } else {
        None
    }
}

pub fn check_crlf(text: &str) -> Vec<Finding> {
    // Report once if there is any CRLF. A per-line report would be noisy
    // and the fixer handles the whole file at once.
    if text.contains("\r\n") {
        vec![Finding::new(
            "crlf",
            Severity::Warning,
            0,
            0,
            "file uses CRLF line endings; prefer LF",
        )]
    } else {
        Vec::new()
    }
}

pub fn check_trailing_newline(text: &str) -> Option<Finding> {
    if text.is_empty() {
        return None;
    }
    if !text.ends_with('\n') {
        // Report on the last line.
        let line = text.matches('\n').count() + 1;
        return Some(Finding::new(
            "no-trailing-newline",
            Severity::Warning,
            line,
            0,
            "file does not end with a newline",
        ));
    }
    None
}

pub fn check_trailing_whitespace(text: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        // split('\n') on a file ending with '\n' yields a trailing "",
        // skip it.
        if line.is_empty() {
            continue;
        }
        let trimmed = line.trim_end_matches([' ', '\t']);
        if trimmed.len() != line.len() {
            out.push(Finding::new(
                "trailing-whitespace",
                Severity::Warning,
                i + 1,
                trimmed.chars().count() + 1,
                "trailing whitespace",
            ));
        }
    }
    out
}

pub fn check_tabs(text: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        if let Some(col) = line.find('\t') {
            // col is a byte index but tabs are ASCII, so char-col == byte col.
            out.push(Finding::new(
                "tabs",
                Severity::Error,
                i + 1,
                col + 1,
                "tab character; YAML forbids tabs in indentation",
            ));
        }
    }
    out
}

pub fn check_long_line(text: &str, max: usize) -> Vec<Finding> {
    let mut out = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        // Use character count, not bytes, so CJK content isn't flagged twice.
        // This still isn't a true display width but it's closer than byte len.
        let chars = line.chars().count();
        if chars > max {
            out.push(Finding::new(
                "long-line",
                Severity::Info,
                i + 1,
                max + 1,
                format!("line is {} chars, max is {}", chars, max),
            ));
        }
    }
    out
}

/// Indent-mix: looks at every line's leading whitespace and tags a file
/// where some lines use 2-space indent and others use 4-space indent.
/// This is a heuristic — we count the first level of indentation (the
/// smallest nonzero leading-space length) and report anything that is
/// not a multiple of it.
pub fn check_indent_mix(text: &str) -> Vec<Finding> {
    let mut indents: Vec<(usize, usize)> = Vec::new(); // (line, count)
    for (i, line) in text.split('\n').enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        // Skip tab-indented lines; the `tabs` rule handles those.
        let leading: usize = line.chars().take_while(|c| *c == ' ').count();
        if leading > 0 {
            indents.push((i + 1, leading));
        }
    }
    if indents.is_empty() {
        return Vec::new();
    }
    let base = indents
        .iter()
        .map(|(_, n)| *n)
        .min()
        .unwrap_or(2)
        .max(1);
    let mut out = Vec::new();
    for (line, count) in &indents {
        if count % base != 0 {
            out.push(Finding::new(
                "indent-mix",
                Severity::Warning,
                *line,
                1,
                format!(
                    "indent {} is not a multiple of the file's base indent {}",
                    count, base
                ),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_yaml_has_no_findings() {
        let yaml = "name: alice\nage: 30\n";
        let out = run_all(yaml, &[], 120);
        assert!(out.is_empty(), "got: {:?}", out);
    }

    #[test]
    fn trailing_whitespace_detected() {
        let yaml = "name: alice  \nage: 30\n";
        let out = check_trailing_whitespace(yaml);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].line, 1);
    }

    #[test]
    fn trailing_whitespace_not_on_clean_line() {
        let out = check_trailing_whitespace("a: 1\nb: 2\n");
        assert!(out.is_empty());
    }

    #[test]
    fn tabs_detected() {
        let yaml = "\tname: alice\n";
        let out = check_tabs(yaml);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].col, 1);
    }

    #[test]
    fn tabs_not_on_clean_line() {
        assert!(check_tabs("name: alice\n").is_empty());
    }

    #[test]
    fn bom_detected() {
        let yaml = "\u{feff}name: alice\n";
        assert!(check_bom(yaml).is_some());
    }

    #[test]
    fn no_bom_on_clean() {
        assert!(check_bom("name: alice\n").is_none());
    }

    #[test]
    fn crlf_detected() {
        assert_eq!(check_crlf("a: 1\r\nb: 2\r\n").len(), 1);
    }

    #[test]
    fn crlf_not_on_lf_file() {
        assert!(check_crlf("a: 1\nb: 2\n").is_empty());
    }

    #[test]
    fn no_trailing_newline_detected() {
        assert!(check_trailing_newline("a: 1").is_some());
    }

    #[test]
    fn trailing_newline_ok() {
        assert!(check_trailing_newline("a: 1\n").is_none());
    }

    #[test]
    fn long_line_detected() {
        let long = "x".repeat(150);
        let yaml = format!("a: {}\n", long);
        let out = check_long_line(&yaml, 120);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn long_line_counts_chars_not_bytes() {
        // 50 CJK chars should not trip a 120-char limit even though their
        // byte length is 150.
        let cjk: String = "あ".repeat(50);
        let yaml = format!("a: {}\n", cjk);
        let out = check_long_line(&yaml, 120);
        assert!(out.is_empty());
    }

    #[test]
    fn indent_mix_detected() {
        let yaml = "a:\n  b: 1\n    c: 2\n   d: 3\n";
        let out = check_indent_mix(yaml);
        // Indents: 2, 4, 3. Base = 2. 3 is not a multiple of 2.
        assert!(out.iter().any(|f| f.line == 4));
    }

    #[test]
    fn indent_clean() {
        let yaml = "a:\n  b: 1\n  c: 2\n";
        assert!(check_indent_mix(yaml).is_empty());
    }

    #[test]
    fn disable_flag_suppresses_rule() {
        let yaml = "\tname: alice  \n";
        let out = run_all(yaml, &["tabs".to_string()], 120);
        assert!(out.iter().all(|f| f.rule != "tabs"));
        // trailing-whitespace still fires.
        assert!(out.iter().any(|f| f.rule == "trailing-whitespace"));
    }

    #[test]
    fn run_all_sorts_by_line() {
        let yaml = "a:   \nb:\t1\n";
        let out = run_all(yaml, &[], 120);
        for pair in out.windows(2) {
            assert!(pair[0].line <= pair[1].line);
        }
    }
}
