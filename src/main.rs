//! yaml-lint — a small YAML linter with an opinionated --fix mode.
//!
//!   main.rs        → CLI entry, file IO, dispatch, exit codes
//!   cli.rs         → clap definitions
//!   rules.rs       → line-based lint rules (pure functions over text)
//!   structural.rs  → serde_yaml-backed checks (duplicate-key, empty-value)
//!   fixer.rs       → mechanical rewriter
//!   formatters.rs  → text / json / github output
//!
//! Exit codes:
//!   0 — no findings at or above --fail-on
//!   1 — findings at or above --fail-on
//!   2 — bad arguments, IO error, or other fatal failure

mod cli;
mod fixer;
mod formatters;
mod rules;
mod structural;

use std::fs;
use std::process::ExitCode;

use clap::Parser;

use crate::cli::{Cli, FormatArg, SeverityArg};
use crate::rules::{Finding, Severity, ALL_RULES};

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("yaml-lint: {}", e);
            ExitCode::from(2)
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode, String> {
    // Validate --disable values so a typo doesn't silently do nothing.
    for d in &cli.disable {
        if !ALL_RULES.contains(&d.as_str()) {
            return Err(format!(
                "unknown rule `{}`. known rules: {}",
                d,
                ALL_RULES.join(", ")
            ));
        }
    }

    let mut any_trigger = false;
    let threshold: Severity = match cli.fail_on {
        SeverityArg::Info => Severity::Info,
        SeverityArg::Warning => Severity::Warning,
        SeverityArg::Error => Severity::Error,
    };

    for path in &cli.files {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {}", path, e))?;

        if cli.fix {
            let fixed = fixer::fix(&text);
            if fixed != text {
                fs::write(path, &fixed).map_err(|e| format!("{}: {}", path, e))?;
            }
            // After fix, lint the fixed content so any remaining findings
            // (duplicate keys, indent mix, long lines) are still reported.
            let findings = lint_text(&fixed, &cli.disable, cli.max_line_length);
            emit(path, &findings, cli.format);
            if findings.iter().any(|f| f.severity >= threshold) {
                any_trigger = true;
            }
        } else {
            let findings = lint_text(&text, &cli.disable, cli.max_line_length);
            emit(path, &findings, cli.format);
            if findings.iter().any(|f| f.severity >= threshold) {
                any_trigger = true;
            }
        }
    }

    Ok(if any_trigger {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn lint_text(text: &str, disabled: &[String], max_line_length: usize) -> Vec<Finding> {
    let mut out = rules::run_all(text, disabled, max_line_length);
    out.extend(structural::run(text, disabled));
    out.sort_by_key(|f| (f.line, f.col, f.rule));
    out
}

fn emit(path: &str, findings: &[Finding], format: FormatArg) {
    let s = match format {
        FormatArg::Text => formatters::text(path, findings),
        FormatArg::Json => {
            let body = formatters::json(path, findings);
            format!("{}\n", body)
        }
        FormatArg::Github => formatters::github(path, findings),
    };
    if !s.is_empty() {
        print!("{}", s);
    }
}
