// Table-style tests list many cases in one function, so they may run past the 50-line limit.
#![allow(clippy::too_many_lines)]
// One test spawns the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

mod common;

use common::Fixture;

const NOT_COMBINABLE: &str = "Do not combine install with inspection arguments.";
const SYNC_NOT_COMBINABLE: &str = "Do not combine sync-profiles with inspection arguments.";
const LIST_NOT_COMBINABLE: &str = "Do not combine list-profiles with inspection arguments.";
const INSTALL_USAGE: &str = "install user | install project";
const NEEDS_NAME: &str = "trace needs a name. map and review take no name.";
const MIXED_SNAPSHOT: &str = "Do not mix a mutable snapshot and --head.";
const NEEDS_SCOPE: &str = "review requires exactly one of --base REF, --staged, --worktree.";
const TICKET_REVIEW_ONLY: &str = "--ticket applies only to review.";
const TERM_LENGTH: &str = "Search terms must be 200 characters or fewer.";

/// Every row must exit 2 with the usage error format; a non-empty fragment must appear verbatim.
#[test]
fn invalid_arguments_exit_2() {
    let long_ascii = "a".repeat(201);
    let long_cjk = "測".repeat(201);
    let table: Vec<(Vec<&str>, &str)> = vec![
        (vec![], ""),
        (vec!["install", "user", "--term", "x"], NOT_COMBINABLE),
        (vec!["install", "user", "--head", "HEAD"], NOT_COMBINABLE),
        (vec!["install", "user", "--focus", "a"], NOT_COMBINABLE),
        (
            vec!["install", "user", "--ticket", "https://a.b/1"],
            NOT_COMBINABLE,
        ),
        (vec!["install", "user", "--staged"], NOT_COMBINABLE),
        (vec!["install", "user", "--plan", "basic"], NOT_COMBINABLE),
        (
            vec!["install", "user", "--plan", "advanced"],
            NOT_COMBINABLE,
        ),
        (
            vec!["sync-profiles", "--plan", "basic"],
            SYNC_NOT_COMBINABLE,
        ),
        (
            vec!["sync-profiles", "--plan", "advanced"],
            SYNC_NOT_COMBINABLE,
        ),
        (vec!["list-profiles", "--staged"], LIST_NOT_COMBINABLE),
        (vec!["list-profiles", "--head", "HEAD"], LIST_NOT_COMBINABLE),
        (
            vec!["list-profiles", "--plan", "advanced"],
            LIST_NOT_COMBINABLE,
        ),
        (vec!["map", "--plan", "pro"], "--plan"),
        (vec!["map", "--plan", ""], "--plan"),
        (vec!["map", "--plan", "Advanced"], "--plan"),
        (vec!["map", "--plan"], "--plan"),
        (vec!["review", "--staged", "--plan", "max"], "--plan"),
        (vec!["install", "foo"], INSTALL_USAGE),
        (vec!["install"], INSTALL_USAGE),
        (vec!["trace"], NEEDS_NAME),
        (vec!["trace", ""], NEEDS_NAME),
        (vec!["map", "x"], NEEDS_NAME),
        (vec!["review", "x", "--staged"], NEEDS_NAME),
        (vec!["review", "--staged", "--head", "HEAD"], MIXED_SNAPSHOT),
        (
            vec!["review", "--worktree", "--head", "HEAD"],
            MIXED_SNAPSHOT,
        ),
        (vec!["review"], NEEDS_SCOPE),
        (vec!["map", "--base", "main"], NEEDS_SCOPE),
        (vec!["review", "--base", "a", "--staged"], ""),
        (vec!["review", "--staged", "--worktree"], ""),
        (vec!["map", "--limit", "0"], ""),
        (vec!["map", "--limit", "201"], ""),
        (vec!["map", "--limit", "x"], ""),
        (vec!["map", "--ticket", "https://a.b/1"], TICKET_REVIEW_ONLY),
        (vec!["review", "--wor"], ""),
        (vec!["review", "--ba", "main"], ""),
        (vec!["trace", &long_ascii], TERM_LENGTH),
        (vec!["trace", &long_cjk], TERM_LENGTH),
        (vec!["trace", "ok", "--term", &long_ascii], TERM_LENGTH),
        (vec!["map", "--term", &long_cjk], TERM_LENGTH),
    ];
    let fx = Fixture::minimal();
    for (args, fragment) in table {
        let out = fx.call_fail(&args);
        assert_eq!(out.code, Some(2), "{args:.3?}: {}", out.stderr);
        assert!(out.stdout.is_empty(), "{args:.3?}: stdout {}", out.stdout);
        assert!(
            out.stderr.contains("repo-context-review: error: "),
            "{args:.3?}: {}",
            out.stderr
        );
        assert!(
            out.stderr.to_lowercase().contains("usage"),
            "{args:.3?}: {}",
            out.stderr
        );
        assert!(
            out.stderr.contains(fragment),
            "{args:.3?}: expected {fragment:?} in {}",
            out.stderr
        );
    }
}

#[test]
fn length_limit_counts_characters_not_bytes() {
    let fx = Fixture::minimal();
    let exactly_ascii = "a".repeat(200);
    let exactly_cjk = "測".repeat(200);
    for args in [
        vec!["trace", exactly_ascii.as_str()],
        vec!["trace", exactly_cjk.as_str()],
        vec!["map", "--term", exactly_ascii.as_str()],
        vec!["map", "--term", exactly_cjk.as_str()],
        vec!["trace", "x", "--term", ""],
        vec!["map", "--limit", "1"],
        vec!["map", "--limit", "200"],
        vec!["map", "--focus", ""],
    ] {
        let out = fx.call_fail(&args);
        assert_eq!(out.code, Some(0), "{args:.3?}: {}", out.stderr);
    }
}

#[test]
fn validation_runs_before_any_git_call() {
    // Outside a repository a usage error is still 2, not a Git failure.
    let fx = Fixture::plain("plain");
    let out = common::failure(fx.run(&["trace"]));
    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(out.stderr.contains(NEEDS_NAME));
}

#[test]
fn empty_values_follow_python_truthiness() {
    let fx = Fixture::minimal();
    // An empty --base is no scope, an empty --head means HEAD, an empty --focus is allowed on install.
    assert_eq!(
        fx.call_fail(&["review", "--base", ""]).code,
        Some(2),
        "empty --base is no scope"
    );
    assert_eq!(fx.call_fail(&["map", "--head", ""]).code, Some(0));
    assert_eq!(
        fx.call_fail(&["install", "bogus", "--focus", ""]).code,
        Some(2)
    );
}

/// Runs in a plain folder: a usage error comes before any file or Git access.
fn usage_error_of(args: &[&str]) -> String {
    let fx = Fixture::plain("plain");
    let out = fx.call_fail(args);
    assert_eq!(out.code, Some(2), "{args:?}: {}", out.stderr);
    assert!(out.stdout.is_empty(), "{args:?}: stdout {}", out.stdout);
    assert!(
        out.stderr.contains("repo-context-review: error: "),
        "{args:?}: {}",
        out.stderr
    );
    out.stderr
}

#[test]
fn check_findings_takes_only_a_file() {
    let sha = "a".repeat(40);
    let takes_only = "check-findings takes only --kb and a file.";
    for extra in [
        vec!["--head", sha.as_str()],
        vec!["--base", sha.as_str()],
        vec!["--term", "x"],
        vec!["--focus", "src"],
        vec!["--limit", "5"],
        vec!["--staged"],
        vec!["--worktree"],
        vec!["--plan", "basic"],
        vec!["--ticket", "https://a.b/1"],
        vec!["--profile", "p.md"],
        vec!["--kb-request"],
    ] {
        let mut args = vec!["check-findings", "findings.json"];
        args.extend(&extra);
        assert!(usage_error_of(&args).contains(takes_only), "{extra:?}");
    }
    // A flag that belongs to another command says so, as it does with any command.
    let stderr = usage_error_of(&["check-findings", "findings.json", "--ascii"]);
    assert!(
        stderr.contains("--ascii applies only to diagram."),
        "{stderr}"
    );
    // The file is required, and standard input is not read.
    for args in [
        vec!["check-findings"],
        vec!["check-findings", ""],
        vec!["check-findings", "-"],
    ] {
        let stderr = usage_error_of(&args);
        assert!(
            stderr.contains("check-findings needs a file"),
            "{args:?}: {stderr}"
        );
    }
    assert!(usage_error_of(&["check-findings", "a.json", "b.json"]).contains("unexpected"));
}

#[test]
fn kind_with_check_findings_exits_2_and_kb_is_taken() {
    let stderr = usage_error_of(&["check-findings", "findings.json", "--kind", "summary"]);
    assert!(
        stderr.contains("--kind applies only to check-draft."),
        "{stderr}"
    );
    // `--kb` is the one flag it takes, and it needs a file.
    let stderr = usage_error_of(&["check-findings", "findings.json", "--kb", ""]);
    assert!(
        stderr.contains("check-findings --kb needs a file."),
        "{stderr}"
    );
    // Standard input is never read, for `--kb` either.
    let stderr = usage_error_of(&["check-findings", "findings.json", "--kb", "-"]);
    assert!(
        stderr.contains("check-findings --kb needs a file; it does not read standard input."),
        "{stderr}"
    );
    // `--kb` with a file is not a usage error: the binary reads both files, so a missing one is
    // exit 1.
    let out = std::process::Command::new(common::BIN)
        .args(["check-findings", "--kb", "kb.json", "absent-findings.json"])
        .output()
        .expect("spawn binary");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    // The flags of kb-check do not apply either.
    for (flag, value) in [
        ("--status", "200"),
        ("--revision", "abc"),
        ("--use", "outward"),
    ] {
        usage_error_of(&["check-findings", "findings.json", flag, value]);
    }
}

#[test]
fn kb_repeats_for_check_findings_and_not_for_check_draft() {
    // One --kb per saved output: both files are read, so a missing findings file is exit 1.
    let out = std::process::Command::new(common::BIN)
        .args([
            "check-findings",
            "--kb",
            "a.json",
            "--kb",
            "b.json",
            "absent-findings.json",
        ])
        .output()
        .expect("spawn binary");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let sha = "a".repeat(40);
    let stderr = usage_error_of(&[
        "check-draft",
        "--kind",
        "summary",
        "--head",
        sha.as_str(),
        "--kb",
        "a.json",
        "--kb",
        "b.json",
        "draft.md",
    ]);
    assert!(
        stderr.contains("check-draft takes one --kb file."),
        "{stderr}"
    );
    let stderr = usage_error_of(&["check-findings", "f.json", "--kb", "a.json", "--kb", ""]);
    assert!(
        stderr.contains("check-findings --kb needs a file."),
        "{stderr}"
    );
}
