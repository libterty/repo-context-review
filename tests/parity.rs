//! Compares the Rust binary with scripts/repo_context.py on the keys Phase 1 implements.
//! Run with `cargo test --locked -- --ignored` (needs python3 >= 3.13 and git; CI runs it on ubuntu).
//! Python 3.9 accepts ports like `h:+1` and bracketed hosts that 3.13 rejects, so it will differ.
//! Delete this file together with the Python script when the skill switches to the binary.

// The reference implementation is a separate program, so this file must spawn python3.
#![allow(clippy::disallowed_methods)]

mod common;

use std::process::Command;
use std::sync::OnceLock;

use common::Fixture;
use serde_json::{Map, Value};

const PHASE1_KEYS: [&str; 8] = [
    "snapshot",
    "head",
    "shallow",
    "untracked_count",
    "base_tip",
    "old",
    "changed",
    "tickets",
];

struct Outcome {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// The reference must be Python 3.13+: older `urlsplit` accepts ports such as `h:+1`, so a
/// mismatch there would say nothing about the Rust port.
fn interpreter() -> &'static str {
    static CHECKED: OnceLock<String> = OnceLock::new();
    CHECKED.get_or_init(|| {
        let name = std::env::var("PARITY_PYTHON").unwrap_or_else(|_| "python3".to_owned());
        let out = Command::new(&name)
            .args(["-I", "-c", "import sys; print(sys.version_info >= (3, 13))"])
            .output()
            .unwrap_or_else(|err| panic!("cannot run {name}: {err}"));
        let answer = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            answer.trim(),
            "True",
            "parity needs Python 3.13 or newer; {name} is older. Set PARITY_PYTHON=python3.13"
        );
        name
    })
}

fn python(fx: &Fixture, args: &[&str]) -> Outcome {
    let script = format!("{}/scripts/repo_context.py", env!("CARGO_MANIFEST_DIR"));
    let mut cmd = Command::new(interpreter());
    cmd.args(["-I", "-B", &script])
        .args(args)
        .current_dir(&fx.repo);
    fx.configure(&mut cmd);
    let out = cmd.output().expect("python3");
    Outcome {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn rust(fx: &Fixture, args: &[&str]) -> Outcome {
    let out = fx.run(args);
    Outcome {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn phase1(stdout: &str) -> Value {
    let value: Value = serde_json::from_str(stdout).expect("json");
    let object = value.as_object().expect("object");
    let kept: Map<String, Value> = object
        .iter()
        .filter(|(key, _)| PHASE1_KEYS.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    Value::Object(kept)
}

fn message(stderr: &str) -> &str {
    stderr
        .rfind("error: ")
        .map(|at| &stderr[at + "error: ".len()..])
        .unwrap_or(stderr)
        .trim_end()
}

fn assert_same_output(fx: &Fixture, args: &[&str]) {
    let (py, rs) = (python(fx, args), rust(fx, args));
    assert_eq!(py.code, Some(0), "python {args:?}: {}", py.stderr);
    assert_eq!(rs.code, Some(0), "rust {args:?}: {}", rs.stderr);
    assert_eq!(phase1(&py.stdout), phase1(&rs.stdout), "{args:?}");
}

/// Same exit code; with `same_message`, the same text after `error: `.
fn assert_same_failure(fx: &Fixture, args: &[&str], same_message: bool) {
    let (py, rs) = (python(fx, args), rust(fx, args));
    assert_ne!(py.code, Some(0), "python accepted {args:?}");
    assert_eq!(
        py.code, rs.code,
        "{args:?}: python {} / rust {}",
        py.stderr, rs.stderr
    );
    assert!(rs.stdout.is_empty(), "{args:?}");
    if same_message {
        assert_eq!(message(&py.stderr), message(&rs.stderr), "{args:?}");
    }
}

fn scope_commands() -> Vec<Vec<&'static str>> {
    vec![
        vec!["map"],
        vec!["map", "--head", "HEAD"],
        vec!["trace", "payable_cents"],
        vec!["review", "--base", "main"],
        vec!["review", "--base", "main", "--head", "HEAD"],
        vec!["review", "--staged"],
        vec!["review", "--worktree"],
        vec!["review", "--base", "HEAD"],
        vec![
            "review",
            "--base",
            "HEAD",
            "--ticket",
            "https://tickets.example.org/browse/#17",
            "--ticket",
            "HTTPS://h:/1",
            "--ticket",
            "https://tickets.example.org/browse/#17",
        ],
        vec!["review", "--worktree", "--ticket", "https://[::1]:8080/17"],
    ]
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn payment_fixture_matches_python() {
    let fx = Fixture::payment();
    for args in scope_commands() {
        assert_same_output(&fx, &args);
    }
    assert_same_output(&fx, &["map", "--head", "main"]);
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn event_fixture_matches_python() {
    let fx = Fixture::event();
    for args in [
        vec!["map"],
        vec!["review", "--base", "main"],
        vec!["review", "--staged"],
        vec!["review", "--worktree"],
        vec!["review", "--base", "HEAD"],
        vec!["review", "--base", "main", "--term", "order.created"],
    ] {
        assert_same_output(&fx, &args);
    }
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn usage_errors_match_python() {
    let fx = Fixture::payment();
    let long = "a".repeat(201);
    let same_text: Vec<Vec<&str>> = vec![
        vec!["trace"],
        vec!["map", "x"],
        vec!["review", "x", "--staged"],
        vec!["map", "--base", "main"],
        vec!["review"],
        vec!["review", "--staged", "--head", "HEAD"],
        vec!["review", "--worktree", "--head", "HEAD"],
        vec!["map", "--ticket", "https://a.b/1"],
        vec!["install", "user", "--term", "x"],
        vec!["install", "foo"],
        vec!["install"],
        vec!["trace", &long],
        vec!["map", "--term", &long],
    ];
    for args in same_text {
        assert_same_failure(&fx, &args, true);
    }
    // argparse and clap word their own parse errors differently; the exit code must still agree.
    let code_only: Vec<Vec<&str>> = vec![
        vec!["review", "--staged", "--worktree"],
        vec!["review", "--base", "a", "--staged"],
        vec!["map", "--limit", "0"],
        vec!["map", "--limit", "201"],
        vec!["map", "--limit", "x"],
        vec!["bogus"],
        vec![],
    ];
    for args in code_only {
        assert_same_failure(&fx, &args, false);
    }
}

/// A deliberate difference: argparse accepts unambiguous abbreviations, the Rust CLI does not.
#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn abbreviated_options_are_accepted_by_python_only() {
    let fx = Fixture::payment();
    for args in [vec!["review", "--wor"], vec!["review", "--ba", "main"]] {
        assert_eq!(python(&fx, &args).code, Some(0), "{args:?}");
        assert_eq!(rust(&fx, &args).code, Some(2), "{args:?}");
    }
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn ticket_errors_match_python() {
    let fx = Fixture::payment();
    let long = format!("https://tickets.example.org/{}", "a".repeat(2048));
    let bad = [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://user:pw@tickets.example.org/1",
        "https:///17",
        "https://tickets.example.org/a b",
        "https://tickets.example.org:99999/1",
        &long,
        "https://[::1/17",
        "https://[::1]x/17",
        "https://tickets.example.org/browse/#17,",
        "https://h:+1/",
        "https://h:\u{661}/",
        "https://h:65536/",
        "https://:80/",
        "http:host",
        "https://h/a\u{a0}b",
        "https://h/a\u{3000}b",
        "https://h/a\u{7f}b",
        "https://h/a\tb",
    ];
    for url in bad {
        assert_same_failure(&fx, &["review", "--base", "main", "--ticket", url], true);
    }
    let many: Vec<String> = (0..11)
        .flat_map(|i| ["--ticket".to_owned(), format!("https://t.example.org/{i}")])
        .collect();
    let mut args = vec!["review", "--base", "main"];
    args.extend(many.iter().map(String::as_str));
    assert_same_failure(&fx, &args, true);
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn accepted_tickets_match_python() {
    let fx = Fixture::payment();
    for url in [
        "HTTPS://h/1",
        "https://h:/1",
        "https://h:0/1",
        "https://[::1]/17",
        "https://[::1]:8080/17",
    ] {
        assert_same_output(&fx, &["review", "--base", "HEAD", "--ticket", url]);
    }
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn git_failures_match_python_exit_codes() {
    let fx = Fixture::payment();
    for args in [
        vec!["review", "--base", "NOT_A_REF"],
        vec!["map", "--head", "NOT_A_REF"],
        vec!["review", "--base=--output=pwned"],
    ] {
        assert_same_failure(&fx, &args, false);
    }
    let plain = Fixture::plain("plain");
    assert_same_failure(&plain, &["map"], false);
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn merge_base_and_unmerged_index_match_python() {
    let fx = Fixture::minimal();
    fx.git(&["switch", "-qc", "x"]);
    fx.write("x1.txt", "x\n");
    fx.commit("X1");
    fx.git(&["switch", "-q", "main"]);
    fx.git(&["switch", "-qc", "y"]);
    fx.write("y1.txt", "y\n");
    fx.commit("Y1");
    fx.git(&["switch", "-q", "x"]);
    fx.git(&["merge", "--no-ff", "-q", "-m", "M1", "y"]);
    fx.git(&["switch", "-q", "y"]);
    fx.git(&["merge", "--no-ff", "-q", "-m", "M2", "x~1"]);
    assert_same_failure(&fx, &["review", "--base", "x", "--head", "y"], true);

    let fx = Fixture::minimal();
    fx.git(&["switch", "-qc", "side"]);
    fx.write("README.md", "side\n");
    fx.commit("Side");
    fx.git(&["switch", "-q", "main"]);
    fx.write("README.md", "main\n");
    fx.commit("Main");
    assert!(!fx.git_output(&["merge", "side"]).status.success());
    assert_same_failure(&fx, &["map"], true);
}
