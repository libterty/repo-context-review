//! Compares the Rust binary with scripts/repo_context.py on the keys implemented so far.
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

const COMPARED_KEYS: [&str; 14] = [
    "snapshot",
    "head",
    "shallow",
    "untracked_count",
    "base_tip",
    "old",
    "changed",
    "tickets",
    "project_context",
    "security_review",
    "areas",
    "entry_candidates",
    "documents",
    "coverage",
];

/// Top-level `coverage` counters implemented so far. Python's also holds the counters of the
/// term search, which a later phase ports; Rust's adds `non_utf8_paths`, which Python has no
/// equivalent for.
const COVERAGE_KEYS: [&str; 2] = ["regular_files", "filtered"];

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

fn compared(stdout: &str) -> Value {
    let value: Value = serde_json::from_str(stdout).expect("json");
    let object = value.as_object().expect("object");
    let kept: Map<String, Value> = object
        .iter()
        .filter(|(key, _)| COMPARED_KEYS.contains(&key.as_str()))
        .map(|(key, value)| {
            if key != "coverage" {
                return (key.clone(), value.clone());
            }
            let counters: Map<String, Value> = value
                .as_object()
                .expect("coverage object")
                .iter()
                .filter(|(name, _)| COVERAGE_KEYS.contains(&name.as_str()))
                .map(|(name, count)| (name.clone(), count.clone()))
                .collect();
            (key.clone(), Value::Object(counters))
        })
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
    assert_eq!(compared(&py.stdout), compared(&rs.stdout), "{args:?}");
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
fn polyglot_fixture_matches_python_at_every_step() {
    let fx = Fixture::polyglot();
    for args in [
        vec!["map"],
        vec!["map", "--focus", "worker", "--limit", "1"],
        vec!["map", "--focus", "./api/", "--limit", "3"],
        vec!["map", "--head", "main"],
        vec!["review", "--base", "HEAD"],
    ] {
        assert_same_output(&fx, &args);
    }
    fx.write("web/package.json", r#"{"dependencies":{"express":"1"}}"#);
    fx.write("api/requirements.txt", "Django==2\n");
    fx.write("web/yarn.lock", "example lock\n");
    fx.write(".github/workflows/check.yml", "name: check\n");
    fx.commit("Change dependency and automation metadata");
    fx.write("api/requirements.txt", "FastAPI==3\n");
    fx.git(&["add", "api/requirements.txt"]);
    fx.write("api/requirements.txt", "redis==4\n");
    for args in [
        vec!["review", "--base", "main"],
        vec!["review", "--base", "main", "--limit", "1"],
        vec!["review", "--staged"],
        vec!["review", "--worktree"],
        vec!["trace", "value", "--head", "main"],
        vec!["map"],
    ] {
        assert_same_output(&fx, &args);
    }
    fx.write("web/yarn.lock", "another version\n");
    fx.git(&["add", "web/yarn.lock"]);
    fx.git(&[
        "commit",
        "-qm",
        "Lockfile update",
        "--only",
        "--",
        "web/yarn.lock",
    ]);
    assert_same_output(&fx, &["review", "--base", "HEAD~1"]);
    fx.write("web/package.json", "invalid json");
    assert_same_output(&fx, &["map"]);
    std::fs::remove_file(fx.repo.join("api/requirements.txt")).expect("remove");
    assert_same_output(&fx, &["map"]);
    assert_same_output(&fx, &["review", "--worktree"]);
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn unknown_fixture_and_manifest_budget_match_python() {
    let fx = Fixture::unknown();
    assert_same_output(&fx, &["review", "--worktree"]);
    fx.write("private/requirements.txt", "Django==1\n");
    fx.stage_raw("120000", b"package.json", b"private/requirements.txt");
    assert_same_output(&fx, &["map"]);
    std::fs::remove_file(fx.repo.join("private/requirements.txt")).expect("remove");
    for index in 0..101 {
        fx.write(&format!("m{index}/package.json"), "{}");
    }
    fx.git(&["add", "."]);
    assert_same_output(&fx, &["map"]);
    assert_same_output(&fx, &["map", "--focus", "m100", "--limit", "2"]);
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn oversize_binary_and_link_manifests_match_python() {
    let fx = Fixture::init("repo");
    fx.write("a/requirements.txt", "flask==1\n");
    fx.write(
        "b/requirements.txt",
        &format!("{}\nredis\n", "x".repeat(512 * 1024)),
    );
    fx.write("c/requirements.txt", "django\0\n");
    fx.write(
        "d/requirements.txt",
        &format!("{}redis", "x".repeat(512 * 1024 - 5)),
    );
    fx.write("e/package.json", r#"{"dependencies":{"pg":"1"}}"#);
    fx.commit("manifests");
    assert_same_output(&fx, &["map", "--head", "HEAD"]);
    assert_same_output(&fx, &["map"]);
    std::fs::remove_file(fx.repo.join("a/requirements.txt")).expect("remove");
    std::fs::create_dir(fx.repo.join("target-dir")).expect("dir");
    assert_same_output(&fx, &["map"]);
    #[cfg(unix)]
    {
        std::fs::remove_file(fx.repo.join("e/package.json")).expect("remove");
        std::os::unix::fs::symlink("../a", fx.repo.join("e/package.json")).expect("link");
        std::fs::remove_dir_all(fx.repo.join("c")).expect("remove dir");
        std::os::unix::fs::symlink("d", fx.repo.join("c")).expect("link dir");
        // Links are ignored by both. Only the signals are compared: a linked directory is
        // judged per path segment here and only by its last segment in Python.
        let (py, rs) = (python(&fx, &["map"]), rust(&fx, &["map"]));
        let manifests = |out: &Outcome| compared(&out.stdout)["project_context"]["signals"].clone();
        assert_eq!(manifests(&py), manifests(&rs));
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
