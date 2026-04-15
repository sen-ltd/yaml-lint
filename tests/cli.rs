//! Integration tests: drive the built binary against temp files.

use assert_cmd::Command;
use std::fs;
use tempfile::tempdir;

fn write(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    fs::write(&p, body).unwrap();
    p
}

#[test]
fn clean_file_exit_zero() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "clean.yaml", "name: alice\nage: 30\n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .assert()
        .success();
}

#[test]
fn tabs_trigger_exit_one() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "tabs.yaml", "\tname: alice\n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .assert()
        .failure()
        .code(1);
}

#[test]
fn trailing_whitespace_default_exit_zero() {
    // trailing-whitespace is a warning; default --fail-on is error.
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "tw.yaml", "a: 1   \n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .assert()
        .success();
}

#[test]
fn fail_on_warning_catches_trailing_whitespace() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "tw.yaml", "a: 1   \n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--fail-on", "warning"])
        .assert()
        .failure()
        .code(1);
}

#[test]
fn fix_rewrites_file() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "dirty.yaml", "\tname: alice   \n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .arg("--fix")
        .assert()
        .success();
    let after = fs::read_to_string(&f).unwrap();
    assert_eq!(after, "  name: alice\n");
}

#[test]
fn fix_leaves_clean_file_untouched() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "ok.yaml", "a: 1\nb: 2\n");
    let before_mtime = fs::metadata(&f).unwrap().modified().unwrap();
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .arg("--fix")
        .assert()
        .success();
    let after = fs::read_to_string(&f).unwrap();
    assert_eq!(after, "a: 1\nb: 2\n");
    let _ = before_mtime; // we don't assert on mtime, but the content check is enough.
}

#[test]
fn duplicate_key_reported_and_not_fixed() {
    let dir = tempdir().unwrap();
    let body = "a: 1\nb: 2\na: 3\n";
    let f = write(dir.path(), "dup.yaml", body);
    let output = Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .arg("--fix")
        .output()
        .unwrap();
    // Still fails because duplicate-key is error severity.
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("duplicate-key"), "got: {}", stdout);
    // File content should be unchanged (duplicate keys can't be mechanically fixed).
    assert_eq!(fs::read_to_string(&f).unwrap(), body);
}

#[test]
fn empty_value_reported() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "empty.yaml", "a:\nb: 1\n");
    let output = Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--fail-on", "info"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("empty-value"), "got: {}", stdout);
}

#[test]
fn long_line_reported_with_threshold() {
    let dir = tempdir().unwrap();
    let long = "x".repeat(150);
    let f = write(dir.path(), "long.yaml", &format!("a: {}\n", long));
    let output = Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--fail-on", "info"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("long-line"));
}

#[test]
fn long_line_custom_threshold() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "m.yaml", "a: abcdefghijklmnop\n");
    let output = Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--max-line-length", "10", "--fail-on", "info"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("long-line"));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn disable_rule_skips_it() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "t.yaml", "\tname: alice\n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--disable", "tabs"])
        .assert()
        .success();
}

#[test]
fn unknown_disable_is_error() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "a.yaml", "a: 1\n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--disable", "nope"])
        .assert()
        .failure()
        .code(2);
}

#[test]
fn json_output_format() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "t.yaml", "\ta: 1\n");
    let output = Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--format", "json"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("\"rule\":\"tabs\""));
    assert!(stdout.contains("\"severity\":\"error\""));
}

#[test]
fn github_output_format() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "t.yaml", "\ta: 1\n");
    let output = Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--format", "github"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with("::error file="));
    assert!(stdout.contains("[tabs]"));
}

#[test]
fn missing_file_exit_two() {
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg("/nonexistent/nope.yaml")
        .assert()
        .failure()
        .code(2);
}

#[test]
fn no_args_exit_two() {
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .assert()
        .failure()
        .code(2);
}

#[test]
fn multi_file_each_reported() {
    let dir = tempdir().unwrap();
    let a = write(dir.path(), "a.yaml", "\ta: 1\n");
    let b = write(dir.path(), "b.yaml", "b: 1\n");
    let output = Command::cargo_bin("yaml-lint")
        .unwrap()
        .args([&a, &b])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("a.yaml"));
    assert!(!stdout.contains("b.yaml"), "clean file should produce no output: {}", stdout);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn fix_round_trip_reaches_clean_on_mechanical_issues() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "m.yaml", "\u{feff}\tname: alice   \r\n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .arg("--fix")
        .assert()
        .success();
    // Re-lint with warning threshold — should still be clean.
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .args(["--fail-on", "warning"])
        .assert()
        .success();
    assert_eq!(fs::read_to_string(&f).unwrap(), "  name: alice\n");
}

#[test]
fn bom_reported_by_default() {
    let dir = tempdir().unwrap();
    let f = write(dir.path(), "bom.yaml", "\u{feff}a: 1\n");
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg(&f)
        .assert()
        .failure()
        .code(1);
}

#[test]
fn help_exits_zero() {
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn version_exits_zero() {
    Command::cargo_bin("yaml-lint")
        .unwrap()
        .arg("--version")
        .assert()
        .success();
}
