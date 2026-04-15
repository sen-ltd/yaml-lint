//! clap definitions.

use clap::{Parser, ValueEnum};

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum FormatArg {
    Text,
    Json,
    Github,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq, PartialOrd, Ord)]
pub enum SeverityArg {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Parser)]
#[command(
    name = "yaml-lint",
    version,
    about = "A small YAML linter with an opinionated --fix mode",
    long_about = "yaml-lint catches the common YAML issues (trailing whitespace, tabs, \
                  missing final newline, BOM, CRLF line endings, long lines, duplicate \
                  keys, indent mixing, empty values) and can rewrite files with --fix \
                  for the mechanical ones."
)]
pub struct Cli {
    /// Files to lint. Reading from stdin is not supported because --fix needs a path.
    #[arg(required = true)]
    pub files: Vec<String>,

    /// Disable a rule by id. Repeatable.
    #[arg(long = "disable", value_name = "RULE")]
    pub disable: Vec<String>,

    /// Maximum line length for long-line rule.
    #[arg(long, default_value_t = 120)]
    pub max_line_length: usize,

    /// Rewrite files in place, fixing the mechanically fixable rules.
    #[arg(long)]
    pub fix: bool,

    /// Output format.
    #[arg(long, value_enum, default_value_t = FormatArg::Text)]
    pub format: FormatArg,

    /// Minimum severity that triggers a non-zero exit.
    #[arg(long, value_enum, default_value_t = SeverityArg::Error)]
    pub fail_on: SeverityArg,
}
