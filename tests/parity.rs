//! Compares the Rust binary with scripts/repo_context.py on the keys implemented so far.
//! Two names differ by decision (D2) and are mapped before comparing: Python's
//! `python_candidates_hop_N` is Rust's `call_candidates_hop_N`, and Python's counter
//! `python_parse_errors: n` is Rust's `parse_errors: {"python": n}`.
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

const COMPARED_KEYS: [&str; 24] = [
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
    "hunks_old_new",
    "before_scan",
    "after_scan",
    "prior_commits_for_changed_paths",
    "terms",
    "other_file_hits",
    "tests_or_docs",
    "changed_file_hits",
    "python_candidates_hop_1",
    "python_candidates_hop_2",
];

/// Top-level `coverage` counters implemented so far. Left out: `non_utf8_paths` and
/// `long_terms_skipped`, which Python has no equivalent for.
const COVERAGE_KEYS: [&str; 14] = [
    "regular_files",
    "filtered",
    "changed_skipped",
    "omitted_terms",
    "file_budget_skips",
    "match_lines",
    "omitted_hits",
    "bytes",
    "scanned",
    "oversize",
    "binary",
    "budget_skips",
    "missing_or_link",
    "python_parse_errors",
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

/// The output as Python would print it: Rust's names mapped back, unimplemented or
/// Rust-only keys dropped.
fn compared(stdout: &str) -> Value {
    let value: Value = serde_json::from_str(stdout).expect("json");
    let object = value.as_object().expect("object");
    let kept: Map<String, Value> = object
        .iter()
        .map(
            |(key, value)| match key.strip_prefix("call_candidates_hop_") {
                Some(hop) => (format!("python_candidates_hop_{hop}"), value.clone()),
                None => (key.clone(), value.clone()),
            },
        )
        .filter(|(key, _)| COMPARED_KEYS.contains(&key.as_str()))
        .map(|(key, value)| match key.as_str() {
            "coverage" => (key, counters(&value, true)),
            "before_scan" | "after_scan" => (key, counters(&value, false)),
            _ => (key, value),
        })
        .collect();
    Value::Object(kept)
}

/// A counter object with `parse_errors: {"python": n}` flattened to `python_parse_errors: n`.
/// The top-level coverage keeps only the counters Python has an equivalent for.
fn counters(value: &Value, only_shared: bool) -> Value {
    let mut flat = Map::new();
    for (name, count) in value.as_object().expect("counter object") {
        if name == "parse_errors" {
            for (language, errors) in count.as_object().expect("languages") {
                flat.insert(format!("{language}_parse_errors"), errors.clone());
            }
        } else {
            flat.insert(name.clone(), count.clone());
        }
    }
    flat.retain(|name, _| !only_shared || COVERAGE_KEYS.contains(&name.as_str()));
    Value::Object(flat)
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

/// The keys that follow from a review's terms and from the call graph. Python has no syntax
/// tree for TypeScript or JavaScript, so when such a file changes, the Rust binary adds the
/// functions covering the change to the terms (D6) and finds calls (Phase 6); the terms, the
/// hits they produce and the call candidates can differ by decision.
const TERM_DEPENDENT: [&str; 6] = [
    "terms",
    "other_file_hits",
    "tests_or_docs",
    "changed_file_hits",
    "python_candidates_hop_1",
    "python_candidates_hop_2",
];

/// Like `compared`, without what depends on the terms: those keys and the hit counters.
fn compared_without_terms(stdout: &str) -> Value {
    let mut value = compared(stdout);
    if let Some(object) = value.as_object_mut() {
        object.retain(|key, _| !TERM_DEPENDENT.contains(&key.as_str()));
        if let Some(Value::Object(coverage)) = object.get_mut("coverage") {
            coverage.retain(|key, _| key != "match_lines" && key != "omitted_hits");
        }
    }
    value
}

/// For a review in which a TypeScript or JavaScript file changes: everything but the
/// term-dependent keys must agree, and Rust's terms must still hold all of Python's.
fn assert_same_output_except_tree_terms(fx: &Fixture, args: &[&str]) {
    let (py, rs) = (python(fx, args), rust(fx, args));
    assert_eq!(py.code, Some(0), "python {args:?}: {}", py.stderr);
    assert_eq!(rs.code, Some(0), "rust {args:?}: {}", rs.stderr);
    assert_eq!(
        compared_without_terms(&py.stdout),
        compared_without_terms(&rs.stdout),
        "{args:?}"
    );
    let terms = |out: &Outcome| -> Vec<Value> {
        let value: Value = serde_json::from_str(&out.stdout).expect("json");
        value["terms"].as_array().cloned().unwrap_or_default()
    };
    let rust_terms = terms(&rs);
    for term in terms(&py) {
        assert!(rust_terms.contains(&term), "{args:?}: lost {term}");
    }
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
        // `service.ts` changes between main and topic, so the terms and what follows from
        // them have a tree in Rust only.
        if args.contains(&"main") {
            assert_same_output_except_tree_terms(&fx, &args);
        } else {
            assert_same_output(&fx, &args);
        }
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
fn the_comparison_maps_names_and_drops_what_has_no_counterpart() {
    let rust = r#"{"terms": ["a"], "call_candidates_hop_1": {"total": 0, "items": []},
        "before_scan": {"bytes": 1, "parse_errors": {"python": 1}},
        "coverage": {"match_lines": 2, "parse_errors": {"python": 2}, "non_utf8_paths": 1,
                     "long_terms_skipped": 1, "omitted_terms": 0}}"#;
    let python = r#"{"terms": ["a"], "python_candidates_hop_1": {"total": 0, "items": []},
        "before_scan": {"bytes": 1, "python_parse_errors": 1},
        "coverage": {"match_lines": 2, "python_parse_errors": 2, "omitted_terms": 0}}"#;
    let mapped = compared(rust);
    assert_eq!(mapped, compared(python));
    assert_eq!(mapped["terms"], serde_json::json!(["a"]));
    assert!(mapped.get("call_candidates_hop_1").is_none());
    assert_eq!(
        mapped["before_scan"],
        serde_json::json!({"bytes": 1, "python_parse_errors": 1})
    );
    assert_eq!(
        mapped["coverage"],
        serde_json::json!({"match_lines": 2, "python_parse_errors": 2, "omitted_terms": 0})
    );
}

/// A repository without `.py` files: the terms come from declaration patterns only.
fn search_fixture() -> Fixture {
    let fx = Fixture::init("search");
    fx.write(
        "web/service.ts",
        "import { x } from './x'\n\nexport class Gateway {\n  charge() {\n    publish('order.created')\n  }\n}\n\
         export function emitOrder() {\n  return 1\n}\nconst retarget_id = 1\n",
    );
    fx.write(
        "web/legacy.ts",
        "export function legacyHandler() {\n  work()\n}\n",
    );
    fx.write("web/crlf.ts", "function crlfOne() {\r\n  needle\r\n}\r\n");
    fx.write(
        "sql/schema.sql",
        "CREATE TABLE IF NOT EXISTS public.orders (id int);\nALTER TABLE orders ADD x int;\n",
    );
    fx.write(
        "infra/main.tf",
        "resource \"aws_s3_bucket\" \"logs\" {\n  acl = \"private\"\n}\n",
    );
    fx.write(
        "docs/adr/001.md",
        "We emit order.created from Gateway and emitOrder.\n",
    );
    fx.write(
        "tests/service.test.ts",
        "test('emitOrder', () => { retarget_id; Gateway })\n",
    );
    fx.write(
        "lib/unicode.ts",
        "class Caf\u{e9} {}\nconst \u{8a02}\u{55ae} = 1\n",
    );
    fx.write("lib/other.go", "package lib\n\nfunc Handle() {}\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "web/service.ts",
        "import { x } from './x'\n\nexport class Gateway {\n  charge() {\n    publish('order.created', 1)\n  }\n}\n\
         export function emitOrder() {\n  return 2\n}\nconst retarget_id = 2\nlet fresh_name = 3\n",
    );
    std::fs::remove_file(fx.repo.join("web/legacy.ts")).expect("remove");
    fx.write(
        "web/crlf.ts",
        "function crlfOne() {\r\n  needle2\r\n}\r\nneedle\r\n",
    );
    fx.write(
        "sql/schema.sql",
        "CREATE TABLE IF NOT EXISTS public.orders (id int, total int);\nALTER TABLE orders ADD x int;\nCREATE INDEX idx_orders ON orders (id);\n",
    );
    fx.write(
        "infra/main.tf",
        "resource \"aws_s3_bucket\" \"logs\" {\n  acl = \"public\"\n}\n",
    );
    fx.write(
        "lib/unicode.ts",
        "class Caf\u{e9} {}\nconst \u{8a02}\u{55ae} = 2\nclass Caf\u{e9}Two {}\n",
    );
    fx.write(
        "lib/other.go",
        // Rust reads Go syntax trees, Python does not (D6): a change inside an existing function
        // seeds the same term in both, and a new function would seed it in a different order.
        "package lib\n\nfunc Handle() { _ = 1 }\n",
    );
    fx.commit("Change");
    fx
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn terms_hunks_and_hits_match_python_without_python_sources() {
    let fx = search_fixture();
    for args in [
        vec!["review", "--base", "main"],
        vec![
            "review",
            "--base",
            "main",
            "--term",
            "order.created",
            "--term",
            "Gateway",
        ],
        vec!["review", "--base", "main", "--focus", "lib", "--limit", "3"],
        vec![
            "review", "--base", "main", "--focus", "./sql/", "--limit", "200",
        ],
        vec![
            "review", "--base", "HEAD~1", "--head", "HEAD", "--term", "needle",
        ],
        vec!["trace", "retarget"],
        vec!["trace", "retarget_id"],
        vec!["trace", "_id"],
        vec!["trace", "\u{8a02}\u{55ae}"],
        vec!["trace", "\u{e9}"],
        vec!["trace", "Caf\u{e9}"],
        vec![
            "trace",
            "emitOrder",
            "--term",
            "order",
            "--term",
            "order.created",
        ],
        vec!["trace", "needle", "--head", "main"],
        vec!["map"],
    ] {
        // `web/service.ts` changes in every review, so the terms (and the hits and calls that
        // follow from them) have a syntax tree in Rust only. A `trace` has no change.
        if args.first() == Some(&"review") {
            assert_same_output_except_tree_terms(&fx, &args);
        } else {
            assert_same_output(&fx, &args);
        }
    }
    // The working tree: an edit, a deletion and an untracked file on top of the commits.
    fx.append("web/service.ts", "const more = 4\n");
    std::fs::remove_file(fx.repo.join("lib/other.go")).expect("remove");
    fx.write("untracked.ts", "const retarget_id = 9\n");
    assert_same_output_except_tree_terms(&fx, &["review", "--worktree"]);
    assert_same_output_except_tree_terms(&fx, &["review", "--worktree", "--term", "retarget_id"]);
    fx.git(&["add", "web/service.ts"]);
    assert_same_output_except_tree_terms(&fx, &["review", "--staged"]);
}

/// A Python package with what the call graph has to get right: relative imports at several
/// depths, a package `__init__.py`, decorators, methods, async functions, f-strings, defaults,
/// lambdas, nested functions and a file that does not parse. `topic` changes a decorator line,
/// a method body, a trailing comment and an async body.
fn python_heavy() -> Fixture {
    let fx = Fixture::init("pyheavy");
    fx.write("__init__.py", "from . import shop\n");
    fx.write(
        "shop/__init__.py",
        "from .core.pricing import total_cents\n",
    );
    fx.write(
        "shop/core/__init__.py",
        "from .models import Order\nfrom . import pricing\n",
    );
    fx.write(
        "shop/core/models.py",
        "import json as js\nfrom .pricing import total_cents as total, discount\n\n\n\
         class Order:\n    \"\"\"An order.\"\"\"\n\n\
         \x20   def __init__(self, lines, gateway=make_gateway()):\n        self.lines = lines\n        self.gateway = gateway\n\n\
         \x20   @property\n    def cents(self):\n        return total(self.lines)\n\n\
         \x20   async def submit(self):\n        payload = js.dumps({\"cents\": self.cents, \"d\": discount(self.lines)})\n\
         \x20       await self.gateway.send(f\"order {self.cents} {format_id(self.lines[0])}\")\n        return payload\n\n\
         \x20   def label(self):\n        return str(self.cents)\n        # trailing comment\n",
    );
    fx.write(
        "shop/core/pricing.py",
        "def total_cents(lines):\n    return sum(line.cents for line in lines)\n\n\n\
         def discount(lines, rate=default_rate()):\n    def apply(x):\n        return round(x * rate)\n\
         \x20   return [apply(line.cents) for line in lines]\n\n\ndefault_rate = lambda: 0.1\n",
    );
    fx.write("shop/web/__init__.py", "");
    fx.write("shop/web/helpers.py", "def log(msg):\n    print(msg)\n");
    fx.write(
        "shop/web/views.py",
        "from ..core import pricing as pr\nfrom ..core.models import Order\nfrom . import helpers\n\
         from ...outside import escape\n\n\n\
         @app.route(\"/orders\", methods=methods())\ndef create(request):\n    order = Order(request.lines)\n\
         \x20   helpers.log(f\"created {order.cents!r:>{width()}}\")\n    return pr.total_cents(order.lines)\n\n\n\
         @app.route(\"/items\")\nasync def items(request):\n    async with session() as s:\n\
         \x20       return await s.fetch(Order(request.lines).submit())\n\n\n\
         class Handler(Base, metaclass=Meta):\n    def get(self):\n        return self.render(template(x=1, *args))\n\n\
         \x20   def post(self):\n        return {k(): v() for k in keys()}\n",
    );
    fx.write(
        "shop/\u{6e2c}\u{8a66}.py",
        "from .core.models import Order\n\ndef check():\n    return Order([]).label()\n",
    );
    fx.write(
        "tests/test_views.py",
        "from shop.web.views import create\n\n\ndef test_create():\n    assert create(None)\n",
    );
    fx.write("shop/legacy.py", "print \"old\"\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "shop/core/models.py",
        &std::fs::read_to_string(fx.repo.join("shop/core/models.py"))
            .expect("read")
            .replace("    @property\n", "    @property  # cached\n")
            .replace("return str(self.cents)", "return str(self.cents).strip()")
            .replace("# trailing comment", "# a different trailing comment")
            .replace("return payload", "return payload.encode()"),
    );
    fx.write(
        "shop/web/views.py",
        &std::fs::read_to_string(fx.repo.join("shop/web/views.py"))
            .expect("read")
            .replace("@app.route(\"/items\")", "@app.route(\"/items/all\")")
            .replace("{k(): v() for k in keys()}", "{k(): v() for k in keys2()}"),
    );
    fx.append("shop/core/pricing.py", "default_rate = lambda: 0.2\n");
    fx.write(
        "shop/core/extras.py",
        "def added():\n    return discount([])\n",
    );
    fx.commit("Change");
    fx
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn python_heavy_fixture_matches_python() {
    let fx = python_heavy();
    for args in [
        vec!["review", "--base", "main"],
        vec!["review", "--base", "main", "--limit", "200"],
        vec!["review", "--base", "main", "--limit", "2"],
        vec![
            "review", "--base", "main", "--term", "submit", "--term", "log",
        ],
        vec!["review", "--base", "HEAD~1", "--head", "HEAD"],
        vec!["trace", "Order"],
        vec!["trace", "total_cents"],
        vec!["trace", "shop.core.pricing.total_cents"],
        vec!["trace", "discount", "--head", "main"],
        vec!["trace", "log"],
        vec!["trace", "helpers.log"],
        vec!["trace", "create"],
        vec!["trace", "pr"],
        vec!["trace", "route"],
        vec!["trace", "dumps"],
        vec![
            "trace",
            "x",
            "--term",
            "k",
            "--term",
            "v",
            "--term",
            "format_id",
        ],
        vec!["trace", "outside"],
        vec!["trace", "\u{6e2c}\u{8a66}"],
        vec!["trace", "check"],
        vec!["map"],
    ] {
        assert_same_output(&fx, &args);
    }
    // Working tree and index: an unparsable edit staged, another worktree edit on top.
    fx.write("shop/web/staged_bad.py", "def broken(:\n    pass\n");
    fx.git(&["add", "shop/web/staged_bad.py"]);
    fx.append(
        "shop/web/helpers.py",
        "\ndef more():\n    return log('x')\n",
    );
    for args in [
        vec!["review", "--staged"],
        vec!["review", "--staged", "--term", "log"],
        vec!["review", "--worktree"],
        vec!["trace", "log"],
        vec!["trace", "broken"],
    ] {
        assert_same_output(&fx, &args);
    }
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn old_and_new_syntax_edges_match_python() {
    let fx = Fixture::init("syntax");
    fx.write(
        "edge.py",
        "from x import *\nimport a.b as c\nfrom . import (p, q as r)\n\n\
         type(obj).attr = target()\nvalues = [*star(), *c.deep()]\nprint >>stream, emit()\n\
         def f[T](x: T = dflt()) -> ret():\n    return x\n\n\
         match command:\n    case [first, *rest] if guard():\n        handle(rest)\n    case _:\n        other()\n\n\
         try:\n    risky()\nexcept (Err1, Err2) as exc:\n    recover(exc)\nelse:\n    fine()\nfinally:\n    close()\n\n\
         with open_a() as a, open_b() as b:\n    both(a, b)\n\n\
         total = a if cond() else b\nnested = {**spread(), key(): val()}\nwalrus = (n := compute())\n\
         lam = lambda z=lamdef(), *, k=kwdef(): z\nx = y = chained()\n",
    );
    fx.commit("Base");
    assert_same_output(&fx, &["trace", "target"]);
    for name in [
        "star", "deep", "emit", "ret", "dflt", "guard", "handle", "other", "risky", "recover",
        "fine", "close", "both", "cond", "spread", "key", "val", "compute", "lamdef", "kwdef",
        "chained", "open_a", "p", "attr", "type",
    ] {
        assert_same_output(&fx, &["trace", name]);
    }
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn many_hunks_many_terms_and_skipped_files_match_python() {
    let fx = Fixture::init("many");
    let body: String = (0..60)
        .map(|n| format!("// filler {n}\nconst keep{n} = {n}\n"))
        .collect();
    fx.write("wide.ts", &body);
    fx.write("Cargo.lock", "one\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    // Twelve separate edits, so each side has more than the 10 ranges that are listed.
    let edited: String = (0..60)
        .map(|n| {
            let value = if n % 5 == 0 { n + 100 } else { n };
            format!("// filler {n}\nconst keep{n} = {value}\n")
        })
        .collect();
    fx.write("wide.ts", &edited);
    fx.write("Cargo.lock", "two\n");
    let mut declared = String::new();
    for n in 0..40 {
        declared.push_str(&format!("function added{n}() {{}}\n"));
    }
    fx.write("names.ts", &declared);
    fx.commit("Change");
    for args in [
        vec!["review", "--base", "main"],
        vec!["review", "--base", "main", "--limit", "1"],
        vec![
            "review", "--base", "main", "--term", "keep1", "--term", "keep2",
        ],
    ] {
        assert_same_output(&fx, &args);
    }
    // Only a skipped file changes: nothing to read, no terms.
    fx.git(&["switch", "-qc", "locks", "main"]);
    fx.write("Cargo.lock", "three\n");
    fx.commit("Only the lock file");
    assert_same_output(&fx, &["review", "--base", "main"]);
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn hit_cap_file_budget_and_scan_counters_match_python() {
    let fx = Fixture::init("big");
    fx.write("big.txt", &"needle needle\n".repeat(3500));
    fx.write(
        "oversize.txt",
        &format!("needle\n{}", "x".repeat(512 * 1024)),
    );
    fx.write("binary.bin.txt", "needle\0\n");
    fx.write("gone.txt", "needle\n");
    fx.commit("Base");
    assert_same_output(&fx, &["trace", "needle", "--limit", "200"]);
    assert_same_output(&fx, &["trace", "needle", "--head", "main", "--limit", "5"]);
    std::fs::remove_file(fx.repo.join("gone.txt")).expect("remove");
    assert_same_output(&fx, &["trace", "needle"]);
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "oversize.txt",
        &format!("needle changed\n{}", "x".repeat(512 * 1024)),
    );
    fx.write("binary.bin.txt", "needle\0 changed\n");
    fx.write("big.txt", "changed\n");
    fx.git(&["commit", "-qam", "Change the odd ones"]);
    assert_same_output(&fx, &["review", "--base", "main"]);
    let names: Vec<String> = (0..5001).map(|n| format!("m{n:04}.txt")).collect();
    fx.stage_many(&names, b"needle\n");
    fx.commit_index("Many files");
    assert_same_output(
        &fx,
        &["trace", "needle", "--head", "topic", "--limit", "200"],
    );
}

#[test]
#[ignore = "parity: needs python3; run with --ignored"]
fn scan_order_matches_python() {
    let fx = Fixture::init("order");
    for path in [
        "src/changed.txt",
        "src/sibling.txt",
        "lib/a.txt",
        "other/b.txt",
        "tests/t.txt",
        "docs/d.md",
        "focus/z.txt",
        "latest/x.txt",
    ] {
        fx.write(path, "needle\n");
    }
    fx.write("src/changed.txt", "before\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write("src/changed.txt", "needle after\n");
    fx.commit("Change");
    for args in [
        vec![
            "review", "--base", "main", "--term", "needle", "--limit", "50",
        ],
        vec![
            "review", "--base", "main", "--term", "needle", "--focus", "focus", "--limit", "50",
        ],
        vec![
            "review", "--base", "main", "--term", "needle", "--focus", "lib", "--limit", "2",
        ],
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
