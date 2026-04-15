//! Output formatters: text, json, github.

use crate::rules::Finding;

pub fn text(file: &str, findings: &[Finding]) -> String {
    if findings.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for f in findings {
        let loc = if f.line == 0 {
            format!("{}", file)
        } else if f.col == 0 {
            format!("{}:{}", file, f.line)
        } else {
            format!("{}:{}:{}", file, f.line, f.col)
        };
        out.push_str(&format!(
            "{}: {} [{}] {}\n",
            loc, f.severity, f.rule, f.message
        ));
    }
    out
}

/// Minimal JSON emitter. We don't want to pull serde_json just for this.
pub fn json(file: &str, findings: &[Finding]) -> String {
    let mut out = String::from("{\"file\":\"");
    out.push_str(&escape(file));
    out.push_str("\",\"findings\":[");
    for (i, f) in findings.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"rule\":\"{}\",\"severity\":\"{}\",\"line\":{},\"col\":{},\"message\":\"{}\"}}",
            escape(f.rule),
            f.severity.as_str(),
            f.line,
            f.col,
            escape(&f.message),
        ));
    }
    out.push_str("]}");
    out
}

/// GitHub Actions annotation format.
/// `::error file=x,line=5,col=3::message`
pub fn github(file: &str, findings: &[Finding]) -> String {
    let mut out = String::new();
    for f in findings {
        let level = match f.severity {
            crate::rules::Severity::Error => "error",
            crate::rules::Severity::Warning => "warning",
            crate::rules::Severity::Info => "notice",
        };
        let mut parts = format!("file={}", file);
        if f.line > 0 {
            parts.push_str(&format!(",line={}", f.line));
        }
        if f.col > 0 {
            parts.push_str(&format!(",col={}", f.col));
        }
        out.push_str(&format!(
            "::{} {}::[{}] {}\n",
            level, parts, f.rule, f.message
        ));
    }
    out
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{Finding, Severity};

    fn sample() -> Vec<Finding> {
        vec![
            Finding::new("tabs", Severity::Error, 1, 1, "tab"),
            Finding::new("long-line", Severity::Info, 5, 121, "long"),
        ]
    }

    #[test]
    fn text_format_has_file_line_col() {
        let out = text("f.yaml", &sample());
        assert!(out.contains("f.yaml:1:1: error [tabs] tab"));
        assert!(out.contains("f.yaml:5:121: info [long-line] long"));
    }

    #[test]
    fn text_format_empty_on_clean() {
        assert!(text("f.yaml", &[]).is_empty());
    }

    #[test]
    fn json_format_parseable_shape() {
        let out = json("f.yaml", &sample());
        assert!(out.starts_with("{\"file\":\"f.yaml\""));
        assert!(out.contains("\"rule\":\"tabs\""));
        assert!(out.contains("\"severity\":\"error\""));
    }

    #[test]
    fn json_escapes_quotes() {
        let findings = vec![Finding::new("tabs", Severity::Error, 1, 1, "a \"b\" c")];
        let out = json("has\"quote.yaml", &findings);
        assert!(out.contains("has\\\"quote.yaml"));
        assert!(out.contains("a \\\"b\\\" c"));
    }

    #[test]
    fn github_format_uses_annotation_syntax() {
        let out = github("f.yaml", &sample());
        assert!(out.contains("::error file=f.yaml,line=1,col=1::[tabs] tab"));
        assert!(out.contains("::notice file=f.yaml,line=5,col=121::[long-line] long"));
    }
}
