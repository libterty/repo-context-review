// The only way to test exit codes and streams is to run the built binary, so this test
// file may spawn a process even though the crate bans Command::new.
#![allow(clippy::disallowed_methods)]

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_repo-context-review"))
        .args(args)
        .output()
        .expect("failed to run binary")
}

#[test]
fn version_prints_name_and_version() {
    let out = run(&["--version"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    assert_eq!(stdout.trim_end(), "repo-context-review 0.0.0");
}

#[test]
fn help_prints_usage_and_exits_zero() {
    let out = run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    assert!(stdout.contains("Usage"), "help should show usage: {stdout}");
}

#[test]
fn install_is_not_implemented_in_this_build() {
    let out = run(&["install", "user"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).expect("utf8");
    assert!(
        stderr.contains("not implemented in this build"),
        "stderr: {stderr}"
    );
}

#[test]
fn no_arguments_exits_2() {
    assert_eq!(run(&[]).status.code(), Some(2));
}

#[test]
fn version_flag_wins_over_other_arguments() {
    let out = run(&["--version", "map"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    assert_eq!(stdout.trim_end(), "repo-context-review 0.0.0");
}
