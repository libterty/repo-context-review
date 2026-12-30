//! `check-findings`: the export the agent writes after a commit review is checked offline.
//! It reads one file and the repository's objects, prints no JSON, writes nothing, and exits
//! 0 when the file is valid, 1 with one problem per line on stderr when it is not.

// The tests spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]
// Table-style tests list many cases in one function.
#![allow(clippy::too_many_lines)]

mod common;
#[path = "common/schema.rs"]
mod schema;

use std::path::PathBuf;

use common::{Failure, Fixture, failure};
use serde_json::{Value, json};

/// A repository with an old commit, a head and a third commit that is neither.
struct Repo {
    fx: Fixture,
    old: String,
    head: String,
    other: String,
}

fn numbered(count: usize) -> String {
    (1..=count).map(|n| format!("line {n}\n")).collect()
}

fn repo() -> Repo {
    let fx = Fixture::init("repo");
    fx.write("billing.py", &numbered(3));
    fx.write("legacy.py", "x = 1\n");
    fx.write("empty.py", "");
    fx.write("src/util.py", "def util():\n    pass\n");
    fx.commit("Old");
    let old = fx.rev("HEAD");
    fx.write("billing.py", &numbered(10));
    fx.write("checkout.py", &numbered(50));
    fx.write("notrail.py", "a\nb");
    std::fs::remove_file(fx.repo.join("legacy.py")).expect("remove");
    fx.commit("Head");
    let head = fx.rev("HEAD");
    fx.write("later.py", "later\n");
    fx.commit("Other");
    let other = fx.rev("HEAD");
    // The reviewed commit is the head, even though the checkout has moved on.
    Repo {
        fx,
        old,
        head,
        other,
    }
}

/// The example of the contract, with every field and both citation kinds.
fn example(r: &Repo) -> Value {
    let anchor = json!({"path": "billing.py", "rev": r.head, "line": 7});
    let citations = json!([
        {"kind": "code", "rev": r.head, "path": "checkout.py", "line": 41},
        {"kind": "evidence", "evidence_id": "ev_0123", "locator": "https://tracker.example.invalid/1"}
    ]);
    json!({
        "schema": "repo-context-review.findings/v1",
        "head": r.head,
        "old": r.old,
        "findings": [{
            "severity": "P1",
            "title": "Totals are rounded twice",
            "anchor": anchor,
            "citations": citations,
        }],
        "withdrawn": [{
            "concern": "The old path may still be called",
            "anchor": {"path": "legacy.py", "rev": r.old, "line": 1},
            "reason": "No caller is left at the head",
            "citations": [{"kind": "evidence", "evidence_id": "ev_0456"}],
        }],
        "open_questions": ["Is the rounding rule in the contract?"],
        "gaps": ["kb_partial_history"],
    })
}

/// Writes `doc` outside the work tree (next to it, in the fixture's root) and checks it.
fn check(r: &Repo, doc: &Value) -> Failure {
    check_text(r, &doc.to_string())
}

fn check_text(r: &Repo, text: &str) -> Failure {
    let file = export_path(r);
    std::fs::write(&file, text).expect("write export");
    run_on(r, &file)
}

fn export_path(r: &Repo) -> PathBuf {
    r.fx.root().join("findings.json")
}

fn run_on(r: &Repo, file: &std::path::Path) -> Failure {
    failure(r.fx.run(&["check-findings", file.to_str().expect("utf8")]))
}

fn passes(r: &Repo, doc: &Value) {
    let out = check(r, doc);
    assert_eq!(out.code, Some(0), "{doc}: {}", out.stderr);
    assert_eq!(out.stdout, "", "no JSON on stdout");
    assert_eq!(out.stderr, "", "a valid file prints nothing");
}

/// Exit 1, nothing on stdout, and every needle on stderr.
fn fails(r: &Repo, doc: &Value, needles: &[&str]) {
    let out = check(r, doc);
    assert_eq!(out.code, Some(1), "{doc}: {out:?}");
    assert_eq!(out.stdout, "", "no JSON on stdout");
    for needle in needles {
        assert!(
            out.stderr.contains(needle),
            "{needle} not in {}",
            out.stderr
        );
    }
}

fn mutated(r: &Repo, change: impl FnOnce(&mut Value)) -> Value {
    let mut doc = example(r);
    change(&mut doc);
    doc
}

#[test]
fn the_contract_example_passes() {
    let r = repo();
    let before = (
        r.fx.state(),
        std::fs::read_dir(r.fx.root()).expect("ls").count(),
    );
    passes(&r, &example(&r));
    // Only the export itself was added, by the test; the check wrote nothing.
    let after = (
        r.fx.state(),
        std::fs::read_dir(r.fx.root()).expect("ls").count(),
    );
    assert_eq!(after.0, before.0, "the repository is untouched");
    assert_eq!(after.1, before.1 + 1, "only the export file is new");
    // Empty lists are valid, and a citation list may be empty.
    passes(
        &r,
        &json!({
            "schema": "repo-context-review.findings/v1",
            "head": r.head, "old": r.old,
            "findings": [], "withdrawn": [], "open_questions": [], "gaps": [],
        }),
    );
}

#[test]
fn an_unknown_key_such_as_excerpt_fails() {
    let r = repo();
    let at = |doc: &mut Value, pointer: &str| {
        doc.pointer_mut(pointer)
            .expect("pointer")
            .as_object_mut()
            .expect("object")
            .insert("excerpt".to_owned(), json!("quoted text"));
    };
    for pointer in [
        "",
        "/findings/0",
        "/findings/0/anchor",
        "/findings/0/citations/0",
        "/findings/0/citations/1",
        "/withdrawn/0",
        "/withdrawn/0/anchor",
        "/withdrawn/0/citations/0",
    ] {
        let doc = mutated(&r, |doc| at(doc, pointer));
        fails(&r, &doc, &["excerpt"]);
    }
    // A missing key is as wrong as an extra one.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]
            .as_object_mut()
            .expect("object")
            .remove("citations");
    });
    fails(&r, &doc, &["citations"]);
    // And so is a citation kind nobody defined, or one with the other kind's key.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"][1]["kind"] = json!("web")
    });
    fails(&r, &doc, &["web"]);
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"][1]["path"] = json!("a.py")
    });
    fails(&r, &doc, &["path"]);
    let doc = mutated(&r, |doc| {
        doc["schema"] = json!("repo-context-review.findings/v2")
    });
    fails(&r, &doc, &["schema"]);
}

#[test]
fn a_severity_other_than_p0_p1_p2_fails() {
    let r = repo();
    for severity in ["P3", "p1", "P1 ", "", "high"] {
        let doc = mutated(&r, |doc| doc["findings"][0]["severity"] = json!(severity));
        fails(&r, &doc, &["severity"]);
    }
    for severity in ["P0", "P1", "P2"] {
        passes(
            &r,
            &mutated(&r, |doc| doc["findings"][0]["severity"] = json!(severity)),
        );
    }
    let doc = mutated(&r, |doc| doc["findings"][0]["severity"] = json!(1));
    fails(&r, &doc, &["severity"]);
}

#[test]
fn a_rev_that_is_neither_head_nor_old_fails() {
    let r = repo();
    // A real commit of the repository is still not the reviewed pair.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["anchor"]["rev"] = json!(r.other)
    });
    fails(&r, &doc, &["findings[0].anchor.rev", "head or old"]);
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"][0]["rev"] = json!(r.other)
    });
    fails(&r, &doc, &["findings[0].citations[0].rev", "head or old"]);
    let doc = mutated(&r, |doc| {
        doc["withdrawn"][0]["anchor"]["rev"] = json!(r.other)
    });
    fails(&r, &doc, &["withdrawn[0].anchor.rev", "head or old"]);
    // A branch name is not a rev either.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["anchor"]["rev"] = json!("main")
    });
    fails(&r, &doc, &["head or old"]);
    // A commit the repository does not have.
    let missing = "a".repeat(40);
    let doc = mutated(&r, |doc| doc["head"] = json!(missing));
    fails(&r, &doc, &["head", "not a commit"]);
    let doc = mutated(&r, |doc| doc["old"] = json!(missing));
    fails(&r, &doc, &["old", "not a commit"]);
}

#[test]
fn a_short_or_uppercase_sha_fails() {
    let r = repo();
    let short = &r.head[..7];
    let upper = r.head.to_ascii_uppercase();
    for bad in [short, upper.as_str(), "HEAD", "", &format!("{}0", r.head)] {
        let doc = mutated(&r, |doc| doc["head"] = json!(bad));
        fails(&r, &doc, &["head", "40"]);
        let doc = mutated(&r, |doc| doc["old"] = json!(bad));
        fails(&r, &doc, &["old", "40"]);
    }
    // An anchor in upper case is a different string from head, so it is not head.
    let doc = mutated(&r, |doc| doc["findings"][0]["anchor"]["rev"] = json!(upper));
    fails(&r, &doc, &["head or old"]);
}

#[test]
fn an_absolute_dot_dot_or_dot_git_path_fails() {
    let r = repo();
    for bad in [
        "/etc/passwd",
        "../billing.py",
        "src/../billing.py",
        "./billing.py",
        "src/./util.py",
        ".git/config",
        "src/.git/config",
        "src/.GIT/config",
        "src//util.py",
        "src/",
        "",
    ] {
        let doc = mutated(&r, |doc| doc["findings"][0]["anchor"]["path"] = json!(bad));
        fails(&r, &doc, &["findings[0].anchor.path"]);
        let doc = mutated(&r, |doc| {
            doc["findings"][0]["citations"][0]["path"] = json!(bad)
        });
        fails(&r, &doc, &["findings[0].citations[0].path"]);
        let doc = mutated(&r, |doc| doc["withdrawn"][0]["anchor"]["path"] = json!(bad));
        fails(&r, &doc, &["withdrawn[0].anchor.path"]);
    }
    // A nested path is fine.
    passes(
        &r,
        &mutated(&r, |doc| {
            doc["findings"][0]["anchor"] = json!({"path": "src/util.py", "rev": r.head, "line": 2});
        }),
    );
}

#[test]
fn a_path_missing_at_its_rev_fails() {
    let r = repo();
    // checkout.py is new in the head; legacy.py is gone from it.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["anchor"] = json!({"path": "checkout.py", "rev": r.old, "line": 1})
    });
    fails(
        &r,
        &doc,
        &["findings[0].anchor", "checkout.py", "not a file"],
    );
    let doc = mutated(&r, |doc| {
        doc["withdrawn"][0]["anchor"]["rev"] = json!(r.head)
    });
    fails(&r, &doc, &["withdrawn[0].anchor", "legacy.py"]);
    let doc =
        mutated(
            &r,
            |doc| {
                doc["findings"][0]["citations"][0] =
                    json!({"kind": "code", "rev": r.head, "path": "nowhere.py", "line": 1})
            },
        );
    fails(&r, &doc, &["findings[0].citations[0]", "nowhere.py"]);
    // A directory is not a file.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["anchor"]["path"] = json!("src")
    });
    fails(&r, &doc, &["findings[0].anchor", "src"]);
    // The same path at the revision that has it passes.
    passes(
        &r,
        &mutated(&r, |doc| {
            doc["findings"][0]["anchor"] = json!({"path": "legacy.py", "rev": r.old, "line": 1})
        }),
    );
}

#[test]
fn a_line_zero_or_past_the_end_fails() {
    let r = repo();
    let at = |path: &str, rev: &str, line: Value| {
        mutated(&r, |doc| {
            doc["findings"][0]["anchor"] = json!({"path": path, "rev": rev, "line": line})
        })
    };
    // billing.py has 10 lines at the head and 3 at the old commit.
    passes(&r, &at("billing.py", &r.head, json!(1)));
    passes(&r, &at("billing.py", &r.head, json!(10)));
    passes(&r, &at("billing.py", &r.old, json!(3)));
    // A last line without a newline still counts.
    passes(&r, &at("notrail.py", &r.head, json!(2)));
    for (path, rev, line) in [
        ("billing.py", &r.head, json!(0)),
        ("billing.py", &r.head, json!(11)),
        ("billing.py", &r.old, json!(4)),
        ("notrail.py", &r.head, json!(3)),
        ("empty.py", &r.old, json!(1)),
        ("billing.py", &r.head, json!(-1)),
        ("billing.py", &r.head, json!(1.5)),
        ("billing.py", &r.head, json!("7")),
        ("billing.py", &r.head, json!(u64::MAX)),
    ] {
        fails(&r, &at(path, rev, line.clone()), &["findings[0].anchor"]);
    }
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"][0]["line"] = json!(51)
    });
    fails(&r, &doc, &["findings[0].citations[0]", "50"]);
}

#[test]
fn an_empty_title_or_evidence_id_fails() {
    let r = repo();
    for (pointer, name) in [
        ("/findings/0/title", "title"),
        ("/findings/0/citations/1/evidence_id", "evidence_id"),
        ("/findings/0/citations/1/locator", "locator"),
        ("/withdrawn/0/concern", "concern"),
        ("/withdrawn/0/reason", "reason"),
        ("/withdrawn/0/citations/0/evidence_id", "evidence_id"),
        ("/open_questions/0", "open_questions"),
    ] {
        for empty in ["", "  \n"] {
            let doc = mutated(&r, |doc| {
                *doc.pointer_mut(pointer).expect("pointer") = json!(empty)
            });
            fails(&r, &doc, &[name, "empty"]);
        }
    }
    // The locator is optional, but not null.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"][1]
            .as_object_mut()
            .expect("object")
            .remove("locator");
    });
    passes(&r, &doc);
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"][1]["locator"] = json!(null)
    });
    fails(&r, &doc, &[]);
}

#[test]
fn a_gap_that_is_not_a_kb_code_fails() {
    let r = repo();
    for bad in [
        "partial_history",
        "kb_",
        "kb_Partial",
        "kb_a-b",
        "KB_x",
        "kb_x1",
        "kb_a b",
        "kb_x\n",
        " kb_x",
        "",
    ] {
        let doc = mutated(&r, |doc| doc["gaps"] = json!([bad]));
        fails(&r, &doc, &["gaps[0]"]);
    }
    passes(
        &r,
        &mutated(&r, |doc| {
            doc["gaps"] = json!(["kb_not_synced", "kb_excerpt_withheld"])
        }),
    );
}

#[test]
fn a_list_over_200_items_fails() {
    let r = repo();
    for (key, item) in [("open_questions", json!("q")), ("gaps", json!("kb_x"))] {
        passes(
            &r,
            &mutated(&r, |doc| doc[key] = Value::Array(vec![item.clone(); 200])),
        );
        fails(
            &r,
            &mutated(&r, |doc| doc[key] = Value::Array(vec![item.clone(); 201])),
            &[key, "200"],
        );
    }
    let finding = example(&r)["findings"][0].clone();
    passes(
        &r,
        &mutated(&r, |doc| {
            doc["findings"] = Value::Array(vec![finding.clone(); 200])
        }),
    );
    fails(
        &r,
        &mutated(&r, |doc| {
            doc["findings"] = Value::Array(vec![finding.clone(); 201])
        }),
        &["findings", "200"],
    );
    let withdrawn = example(&r)["withdrawn"][0].clone();
    fails(
        &r,
        &mutated(&r, |doc| {
            doc["withdrawn"] = Value::Array(vec![withdrawn.clone(); 201])
        }),
        &["withdrawn", "200"],
    );
    let citation = json!({"kind": "evidence", "evidence_id": "ev_1"});
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"] = Value::Array(vec![citation.clone(); 201])
    });
    fails(&r, &doc, &["citations", "200"]);
}

#[test]
fn a_file_inside_a_git_work_tree_is_refused() {
    let r = repo();
    let text = example(&r).to_string();
    for dir in ["", "src", "new/deeper"] {
        let folder = r.fx.repo.join(dir);
        std::fs::create_dir_all(&folder).expect("mkdir");
        let file = folder.join("findings.json");
        std::fs::write(&file, &text).expect("write");
        let out = run_on(&r, &file);
        assert_eq!(out.code, Some(1), "{dir}: {out:?}");
        assert_eq!(out.stdout, "");
        assert!(
            out.stderr.contains("inside a Git work tree"),
            "{}",
            out.stderr
        );
        assert_eq!(out.stderr.trim_end().lines().count(), 1);
    }
    // The same text outside the work tree passes.
    passes(&r, &example(&r));
    // A symlink out of the work tree to a file inside it does not hide it.
    #[cfg(unix)]
    {
        let target = r.fx.repo.join("findings.json");
        let link = r.fx.root().join("link.json");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        let out = run_on(&r, &link);
        assert_eq!(out.code, Some(1), "{out:?}");
        assert!(
            out.stderr.contains("inside a Git work tree"),
            "{}",
            out.stderr
        );
    }
}

#[test]
fn a_missing_non_json_or_oversized_file_fails_with_one_line() {
    let r = repo();
    let one_line = |out: &Failure, needle: &str| {
        assert_eq!(out.code, Some(1), "{out:?}");
        assert_eq!(out.stdout, "");
        assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
        assert!(
            out.stderr.contains(needle),
            "{needle} not in {}",
            out.stderr
        );
    };
    let missing = run_on(&r, &r.fx.root().join("absent.json"));
    one_line(&missing, "absent.json");
    for text in [
        "",
        "not json",
        "[1, 2]",
        "null",
        "{\"schema\": ",
        "\u{feff}{}",
    ] {
        one_line(&check_text(&r, text), "findings");
    }
    let padding = " ".repeat(1024 * 1024);
    let big = format!("{}{padding}", example(&r));
    one_line(&check_text(&r, &big), "1 MiB");
    // The limit is on the size: a file of exactly 1 MiB is read.
    let exact = format!(
        "{}{}",
        example(&r),
        " ".repeat(1024 * 1024 - example(&r).to_string().len())
    );
    assert_eq!(exact.len(), 1024 * 1024);
    assert_eq!(check_text(&r, &exact).code, Some(0));
    // A directory is not a file.
    let out = run_on(&r, r.fx.root());
    one_line(&out, "Cannot read");
    // Outside any repository the commits cannot be checked.
    let plain = Fixture::plain("plain");
    let file = plain.root().join("findings.json");
    std::fs::write(&file, example(&r).to_string()).expect("write");
    let out = failure(plain.run(&["check-findings", file.to_str().expect("utf8")]));
    one_line(&out, "repository");
}

/// The baseline's gap codes are the `kb_` codes without the prefix.
fn baseline_gaps(gaps: &Value) -> Value {
    gaps.as_array()
        .expect("gaps")
        .iter()
        .map(|gap| json!(gap.as_str().expect("gap").trim_start_matches("kb_")))
        .collect()
}

/// The export plus the fields the harness adds, from the baseline's `run.template.json`.
fn wrapped(export: &Value) -> Value {
    json!({
        "schema": "kb-baseline.review-output/v1",
        "case": "export-wrap",
        "setup": "kb",
        "run_source": "model",
        "frozen": {"guideline_version": "guideline-2026-01", "model": "claude-opus-5-5", "temperature": 1.0},
        "as_of": "2026-01-05T00:00:00Z",
        "snapshot": null,
        "diff": {"base": "init", "head": "head"},
        "findings": export["findings"],
        "withdrawn": export["withdrawn"],
        "open_questions": export["open_questions"],
        "gaps": baseline_gaps(&export["gaps"]),
        "outward_draft": "",
        "measurements": {"latency_ms": null, "tokens": null, "cost_usd": null},
    })
}

#[test]
fn the_export_wraps_into_the_baseline_review_output_schema() {
    let r = repo();
    let export = example(&r);
    passes(&r, &export);
    let run = wrapped(&export);
    assert_eq!(
        schema::validate(&run, "review-output.v1.json"),
        Vec::<String>::new()
    );
    // The validator is not vacuous: a path the baseline refuses fails the `not`, and a field
    // the export could not hold fails `required`.
    let mut bad = run.clone();
    bad["findings"][0]["anchor"]["path"] = json!("src/.git/config");
    assert!(!schema::validate(&bad, "review-output.v1.json").is_empty());
    let mut bad = run.clone();
    bad["findings"][0]["severity"] = json!("P3");
    assert!(!schema::validate(&bad, "review-output.v1.json").is_empty());
    let mut bad = run;
    bad["gaps"] = json!(["kb_partial_history"]);
    assert!(!schema::validate(&bad, "review-output.v1.json").is_empty());
}
