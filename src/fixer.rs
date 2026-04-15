//! Pure fixer. Takes text, returns text.
//!
//! Scope is deliberately narrow: only mechanical fixes that cannot change
//! the semantic meaning of the YAML.
//!
//!   - BOM: strip leading \u{feff}
//!   - CRLF: replace with LF
//!   - tabs: each run of leading tabs on a line becomes 2 spaces per tab
//!   - trailing whitespace: trim trailing spaces/tabs from each line
//!   - missing final newline: append LF if nonempty
//!
//! We do NOT fix:
//!   - duplicate keys (needs a human choice about which to keep)
//!   - indent-mix (needs an AST)
//!   - empty-value (might be intentional)
//!   - long-line (wrap point is a judgment call)

const SPACES_PER_TAB: usize = 2;

pub fn fix(text: &str) -> String {
    let mut s = text.to_string();

    // BOM.
    if s.starts_with('\u{feff}') {
        s = s[3..].to_string();
    }

    // CRLF -> LF.
    if s.contains("\r\n") {
        s = s.replace("\r\n", "\n");
    }
    // Stray CR (old mac style). Drop the bare CRs; this is extremely rare
    // in YAML but the line-based pass below would mishandle them.
    if s.contains('\r') {
        s = s.replace('\r', "");
    }

    // Rebuild line by line: tabs-to-spaces (leading only), trim trailing ws.
    let mut out = String::with_capacity(s.len());
    let had_final_newline = s.ends_with('\n');

    let lines: Vec<&str> = s.split('\n').collect();
    // split('\n') on "a\n" gives ["a", ""]; we'll re-add the trailing newline
    // at the end based on had_final_newline.
    let iter_len = if had_final_newline {
        lines.len().saturating_sub(1)
    } else {
        lines.len()
    };

    for (i, line) in lines.iter().take(iter_len).enumerate() {
        // Leading tabs -> spaces.
        let leading_tabs = line.chars().take_while(|c| *c == '\t').count();
        let rest = &line[leading_tabs..];
        if leading_tabs > 0 {
            out.push_str(&" ".repeat(leading_tabs * SPACES_PER_TAB));
        }
        // Tabs that appear after indentation are left alone — they can
        // legally appear inside double-quoted string values.
        out.push_str(rest.trim_end_matches([' ', '\t']));
        if i + 1 < iter_len || had_final_newline {
            out.push('\n');
        }
    }

    // Ensure trailing newline on non-empty files.
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fix_trailing_whitespace() {
        assert_eq!(fix("a: 1   \nb: 2\n"), "a: 1\nb: 2\n");
    }

    #[test]
    fn fix_tabs_to_spaces() {
        assert_eq!(fix("\tname: alice\n"), "  name: alice\n");
    }

    #[test]
    fn fix_nested_tabs() {
        assert_eq!(fix("\t\tx: 1\n"), "    x: 1\n");
    }

    #[test]
    fn fix_missing_trailing_newline() {
        assert_eq!(fix("a: 1"), "a: 1\n");
    }

    #[test]
    fn fix_bom() {
        assert_eq!(fix("\u{feff}a: 1\n"), "a: 1\n");
    }

    #[test]
    fn fix_crlf() {
        assert_eq!(fix("a: 1\r\nb: 2\r\n"), "a: 1\nb: 2\n");
    }

    #[test]
    fn fix_idempotent() {
        let input = "\u{feff}\tname: alice   \r\n";
        let once = fix(input);
        let twice = fix(&once);
        assert_eq!(once, twice);
    }

    #[test]
    fn fix_does_not_touch_duplicate_keys() {
        let input = "a: 1\na: 2\n";
        assert_eq!(fix(input), input);
    }

    #[test]
    fn fix_preserves_clean_file() {
        let input = "a: 1\nb: 2\n";
        assert_eq!(fix(input), input);
    }

    #[test]
    fn fix_round_trip_reaches_clean_state() {
        use crate::rules::run_all;
        use crate::structural;

        let input = "\u{feff}\tname: alice   \nversion: 1\r\n";
        let fixed = fix(input);
        let rule_findings = run_all(&fixed, &[], 120);
        let struct_findings = structural::run(&fixed, &[]);
        // Fixer-targeted rules should all be clean after one pass.
        let fixable = ["bom", "crlf", "tabs", "trailing-whitespace", "no-trailing-newline"];
        for f in rule_findings.iter().chain(struct_findings.iter()) {
            assert!(
                !fixable.contains(&f.rule),
                "unexpected finding after fix: {:?}",
                f
            );
        }
    }
}
