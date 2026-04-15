//! Structural checks that need a real parse.
//!
//! We use `serde_yaml` to parse into a tagged value and then walk it to
//! find duplicate keys and empty values. These are the things a line-based
//! checker can't see reliably.

use serde_yaml::Value;

use crate::rules::{Finding, Severity};

/// Run structural checks. Duplicate-key is always done by the hand-rolled
/// scanner (because serde_yaml rejects duplicates as a parse error, losing
/// the per-instance line numbers). Empty-value uses serde_yaml.
///
/// If serde_yaml fails to parse, we only surface a parse-error finding
/// when no other rule has already explained the failure. The common
/// cases — tabs, duplicate keys — are already reported by their own rules
/// and emitting "parse-error: found tab" on top would be noisy.
pub fn run(text: &str, disabled: &[String]) -> Vec<Finding> {
    let is_off = |id: &str| disabled.iter().any(|d| d == id);
    let mut out = Vec::new();

    // Duplicate-key first, from raw text.
    if !is_off("duplicate-key") {
        out.extend(find_duplicate_keys(text));
    }

    // Empty-value needs a real parse. If parsing fails for a reason the
    // line-based rules (or duplicate-key) already caught, stay quiet.
    if is_off("empty-value") {
        return out;
    }

    match serde_yaml::from_str::<Value>(text) {
        Ok(root) => {
            walk_empty(&root, &mut out);
        }
        Err(e) => {
            let explained_by_other_rule =
                text.contains('\t') || !out.is_empty() || is_duplicate_key_error(&e);
            if !explained_by_other_rule {
                let (line, col) = e
                    .location()
                    .map(|l| (l.line(), l.column()))
                    .unwrap_or((1, 1));
                out.push(Finding::new(
                    "parse-error",
                    Severity::Error,
                    line,
                    col,
                    format!("yaml parse error: {}", e),
                ));
            }
            // Fallback: line-based empty-value scan so we still report
            // `key:` even when the parser choked earlier.
            out.extend(scan_empty_values_text(text));
        }
    }
    out
}

/// Text-level fallback: find `key:` lines with nothing of substance after.
/// Conservative — only fires if the next non-blank line is NOT more
/// indented (otherwise this is a mapping header, not an empty value).
fn scan_empty_values_text(text: &str) -> Vec<Finding> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    for i in 0..lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('-') {
            continue;
        }
        // `key:` with nothing else on the line.
        let bytes = trimmed.as_bytes();
        let Some(colon) = trimmed.find(':') else {
            continue;
        };
        let after = &trimmed[colon + 1..];
        if !after.trim().is_empty() && !after.trim_start().starts_with('#') {
            continue;
        }
        // Ignore keys that contain `:` in quotes — not worth the work in
        // the fallback path.
        if bytes[0] == b'"' || bytes[0] == b'\'' {
            continue;
        }
        let key = trimmed[..colon].trim();
        if key.is_empty() || key.starts_with('{') || key.starts_with('[') {
            continue;
        }
        let indent = line.len() - trimmed.len();
        // Look at the next non-blank line; if it's more indented, the
        // current line is a mapping header, not an empty value.
        let mut is_header = false;
        for j in (i + 1)..lines.len() {
            let n = lines[j];
            if n.trim().is_empty() {
                continue;
            }
            let n_indent = n.len() - n.trim_start().len();
            if n_indent > indent {
                is_header = true;
            }
            break;
        }
        if is_header {
            continue;
        }
        out.push(Finding::new(
            "empty-value",
            Severity::Info,
            i + 1,
            indent + 1,
            format!("key `{}` has an empty value", key),
        ));
    }
    out
}

fn is_duplicate_key_error(e: &serde_yaml::Error) -> bool {
    format!("{}", e).contains("duplicate entry")
}

fn walk_empty(v: &Value, out: &mut Vec<Finding>) {
    match v {
        Value::Mapping(m) => {
            for (k, val) in m {
                if matches!(val, Value::Null) {
                    let key_name = match k {
                        Value::String(s) => s.clone(),
                        other => format!("{:?}", other),
                    };
                    out.push(Finding::new(
                        "empty-value",
                        Severity::Info,
                        0,
                        0,
                        format!("key `{}` has an empty value", key_name),
                    ));
                }
                walk_empty(val, out);
            }
        }
        Value::Sequence(s) => {
            for item in s {
                walk_empty(item, out);
            }
        }
        _ => {}
    }
}

/// Duplicate-key detection is done by a small hand-rolled scanner over
/// the source text. serde_yaml silently resolves duplicates, and we want
/// to report the *second* occurrence with a line number. We track the
/// stack of (indent, seen_keys_at_that_level) frames and only consider
/// block-style `key:` lines — inline `{a: 1, a: 2}` is out of scope.
pub fn find_duplicate_keys(text: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, Vec<String>)> = Vec::new();

    for (i, line) in text.split('\n').enumerate() {
        let lineno = i + 1;
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("---") {
            continue;
        }
        // Skip list items; the key after "- " lives a nesting level deeper
        // but for duplicate-key we only care about mapping siblings.
        if trimmed.starts_with("- ") || trimmed == "-" {
            continue;
        }
        let indent = line.len() - trimmed.len();
        // Pop deeper frames.
        while let Some((top_indent, _)) = stack.last() {
            if *top_indent >= indent && !(stack.len() == 1 && *top_indent == indent) {
                if *top_indent > indent {
                    stack.pop();
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        // Try to extract the key. Look for the first unquoted ':' followed
        // by end-of-line, space, or '#'.
        let Some(key) = extract_key(trimmed) else {
            continue;
        };

        // Ensure there's a frame for this indent level.
        if stack.last().map(|(ind, _)| *ind) != Some(indent) {
            stack.push((indent, Vec::new()));
        }
        let frame = stack.last_mut().unwrap();
        if frame.1.contains(&key) {
            out.push(Finding::new(
                "duplicate-key",
                Severity::Error,
                lineno,
                indent + 1,
                format!("duplicate key `{}` at this indentation level", key),
            ));
        } else {
            frame.1.push(key);
        }
    }

    out
}

fn extract_key(trimmed: &str) -> Option<String> {
    // Strip a quoted key if present.
    let bytes = trimmed.as_bytes();
    if bytes.first() == Some(&b'"') || bytes.first() == Some(&b'\'') {
        let quote = bytes[0];
        let mut end = None;
        for (i, &b) in bytes.iter().enumerate().skip(1) {
            if b == quote {
                end = Some(i);
                break;
            }
        }
        let end = end?;
        // Must be followed by ':'.
        let rest = &trimmed[end + 1..];
        if !rest.starts_with(':') {
            return None;
        }
        return Some(trimmed[1..end].to_string());
    }
    // Unquoted key: up to the first ':' that's followed by space, end,
    // or '#'. Reject if the line is `- value`.
    let colon = trimmed.find(':')?;
    let after = trimmed.as_bytes().get(colon + 1);
    let valid_follow = matches!(after, None | Some(&b' ') | Some(&b'#') | Some(&b'\t'));
    if !valid_follow {
        return None;
    }
    let key = trimmed[..colon].trim();
    if key.is_empty() {
        return None;
    }
    // Flow mappings and sequences as "values" should not be treated as keys.
    if key.starts_with('{') || key.starts_with('[') {
        return None;
    }
    Some(key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_yaml_structural_empty() {
        let out = run("a: 1\nb: 2\n", &[]);
        assert!(out.is_empty(), "{:?}", out);
    }

    #[test]
    fn duplicate_key_detected() {
        let yaml = "a: 1\nb: 2\na: 3\n";
        let out = find_duplicate_keys(yaml);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].line, 3);
    }

    #[test]
    fn duplicate_key_nested_ok() {
        // Same name at different levels is not a duplicate.
        let yaml = "a:\n  name: x\nb:\n  name: y\n";
        assert!(find_duplicate_keys(yaml).is_empty());
    }

    #[test]
    fn duplicate_key_sibling() {
        let yaml = "parent:\n  child: 1\n  child: 2\n";
        let out = find_duplicate_keys(yaml);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].line, 3);
    }

    #[test]
    fn empty_value_detected() {
        let yaml = "a:\nb: 1\n";
        let out = run(yaml, &[]);
        assert!(out.iter().any(|f| f.rule == "empty-value"));
    }

    #[test]
    fn parse_error_reported() {
        // Unclosed flow mapping — hard parse error.
        let yaml = "a: {b: 1\n";
        let out = run(yaml, &[]);
        assert!(out.iter().any(|f| f.rule == "parse-error"));
    }

    #[test]
    fn extract_key_quoted() {
        assert_eq!(extract_key("\"weird key\": 1"), Some("weird key".into()));
    }

    #[test]
    fn extract_key_rejects_list_item() {
        assert_eq!(extract_key("- just a string"), None);
    }
}
