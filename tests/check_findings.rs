//! `check-findings`: the export the agent writes after a commit review is checked offline.
//! It reads one file and the repository's objects, prints no JSON, writes nothing, and exits
//! 0 when the file is valid, 1 with one problem per line on stderr when it is not.

// The tests spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]
// Table-style tests list many cases in one function.
#![allow(clippy::too_many_lines)]

mod common;
#[path = "common/draft_kb.rs"]
mod draft_kb;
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

/// The output of `kb-check` for the items the contract example cites: its evidence citations
/// need an enabled output, so the helpers below pass it unless a test names its outputs itself.
fn example_kb() -> Value {
    let cited = |id: &str, locator: &str| {
        let mut item = draft_kb::item(
            '1',
            json!({"type": "issue", "native_id": id, "revision": "1"}),
            locator,
            None,
        );
        item["evidence_id"] = json!(id);
        item
    };
    draft_kb::enabled(&[(
        "internal",
        vec![
            cited("ev_0123", "https://tracker.example.invalid/1"),
            cited("ev_0456", "https://tracker.example.invalid/2"),
        ],
    )])
}

fn example_kb_file(r: &Repo) -> PathBuf {
    let file = r.fx.root().join("example-kb.json");
    std::fs::write(&file, example_kb().to_string()).expect("write kb");
    file
}

fn run_on(r: &Repo, file: &std::path::Path) -> Failure {
    let kb = example_kb_file(r);
    failure(r.fx.run(&[
        "check-findings",
        "--kb",
        kb.to_str().expect("utf8"),
        file.to_str().expect("utf8"),
    ]))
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
    example_kb_file(&r);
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
fn a_gap_that_repo_context_review_does_not_emit_fails() {
    let r = repo();
    for bad in [
        "partial_history",
        "kb_",
        "kb__",
        "kb_x",
        "kb_Partial",
        "kb_a-b",
        "KB_x",
        "kb_x1",
        "kb_a b",
        "kb_partial_history\n",
        " kb_not_synced",
        "",
    ] {
        let doc = mutated(&r, |doc| doc["gaps"] = json!([bad]));
        fails(&r, &doc, &["gaps[0]"]);
    }
    // Every code the tool and the transport script can print passes.
    passes(
        &r,
        &mutated(&r, |doc| {
            doc["gaps"] = json!([
                "kb_not_synced",
                "kb_excerpt_withheld",
                "kb_unavailable",
                "kb_access_denied",
                "kb_endpoint_rejected",
            ])
        }),
    );
}

#[test]
fn a_list_over_200_items_fails() {
    let r = repo();
    for (key, item) in [
        ("open_questions", json!("q")),
        ("gaps", json!("kb_not_synced")),
    ] {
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
    let kb = example_kb_file(&r);
    let out = failure(plain.run(&[
        "check-findings",
        "--kb",
        kb.to_str().expect("utf8"),
        file.to_str().expect("utf8"),
    ]));
    one_line(&out, "repository");
}

/// The adapter maps a gap code by meaning: three codes have a baseline twin, and every other
/// `kb_` code, denied and missing included, is `source_unavailable`.
fn baseline_gaps(gaps: &Value) -> Value {
    gaps.as_array()
        .expect("gaps")
        .iter()
        .map(|gap| {
            json!(match gap.as_str().expect("gap") {
                "kb_partial_history" => "partial_history",
                "kb_excerpt_withheld" => "excerpt_withheld",
                "kb_permission_unverified" => "permission_unverified",
                "kb_not_synced" => "not_synced",
                _ => "source_unavailable",
            })
        })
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
    let export = mutated(&r, |doc| {
        doc["gaps"] = json!([
            "kb_partial_history",
            "kb_unavailable",
            "kb_access_denied",
            "kb_not_synced",
        ])
    });
    passes(&r, &export);
    let run = wrapped(&export);
    assert_eq!(
        run["gaps"],
        json!([
            "partial_history",
            "source_unavailable",
            "source_unavailable",
            "not_synced"
        ])
    );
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
    // Unmapped, a `kb_` code is not in the baseline's list.
    let mut bad = run;
    bad["gaps"] = json!(["kb_partial_history"]);
    assert!(!schema::validate(&bad, "review-output.v1.json").is_empty());
}

// ---- the caller's Git environment ----

fn run_with_env(
    r: &Repo,
    cwd: &std::path::Path,
    file: &std::path::Path,
    env: &[(&str, &str)],
) -> Failure {
    let kb = example_kb_file(r);
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args([
        "check-findings",
        "--kb",
        kb.to_str().expect("utf8"),
        file.to_str().expect("utf8"),
    ])
    .current_dir(cwd);
    r.fx.configure(&mut cmd);
    for (key, value) in env {
        cmd.env(key, value);
    }
    failure(cmd.output().expect("spawn binary"))
}

#[test]
fn another_repositorys_objects_never_stand_in_for_this_ones() {
    let r = repo();
    // A second repository that does not have the reviewed commits.
    let elsewhere = Fixture::init("elsewhere");
    elsewhere.write("a.py", "x\n");
    elsewhere.commit("Unrelated");
    let file = elsewhere.root().join("findings.json");
    std::fs::write(&file, example(&r).to_string()).expect("write");
    let alternates = r.fx.repo.join(".git/objects");
    let alternates = alternates.to_str().expect("utf8");
    let out = run_with_env(
        &r,
        &elsewhere.repo,
        &file,
        &[("GIT_ALTERNATE_OBJECT_DIRECTORIES", alternates)],
    );
    assert_eq!(out.code, Some(1), "{out:?}");
    assert!(out.stderr.contains("not a commit"), "{}", out.stderr);
    // Without the variable the same file fails the same way.
    let out = run_with_env(&r, &elsewhere.repo, &file, &[]);
    assert_eq!(out.code, Some(1), "{out:?}");
}

#[test]
fn an_alternates_file_means_another_repositorys_objects_cannot_be_trusted() {
    let r = repo();
    let elsewhere = Fixture::init("elsewhere");
    elsewhere.write("a.py", "x\n");
    elsewhere.commit("Unrelated");
    let file = elsewhere.root().join("findings.json");
    std::fs::write(&file, example(&r).to_string()).expect("write");
    let out = run_with_env(&r, &elsewhere.repo, &file, &[]);
    assert_eq!(out.code, Some(1), "{out:?}");
    assert!(out.stderr.contains("not a commit"), "{}", out.stderr);
    // The file of the repository itself lends it the commits of the other one.
    let info = elsewhere.repo.join(".git/objects/info");
    std::fs::create_dir_all(&info).expect("info dir");
    let objects = r.fx.repo.join(".git/objects");
    std::fs::write(info.join("alternates"), format!("{}\n", objects.display()))
        .expect("write alternates");
    let out = run_with_env(&r, &elsewhere.repo, &file, &[]);
    assert_eq!(out.code, Some(1), "{out:?}");
    assert!(out.stderr.contains("alternates"), "{}", out.stderr);
    assert!(!out.stderr.contains("not a commit"), "{}", out.stderr);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
}

#[test]
fn a_git_dir_or_work_tree_in_the_environment_is_refused() {
    let r = repo();
    let elsewhere = Fixture::init("elsewhere");
    elsewhere.write("a.py", "x\n");
    elsewhere.commit("Unrelated");
    let file = export_path(&r);
    std::fs::write(&file, example(&r).to_string()).expect("write");
    let git_dir = r.fx.repo.join(".git");
    let git_dir = git_dir.to_str().expect("utf8");
    let home = r.fx.home().to_str().expect("utf8").to_owned();
    for (key, value) in [("GIT_DIR", git_dir), ("GIT_WORK_TREE", home.as_str())] {
        let out = run_with_env(&r, &elsewhere.repo, &file, &[(key, value)]);
        assert_eq!(out.code, Some(1), "{key}: {out:?}");
        assert_eq!(out.stdout, "");
        assert!(
            out.stderr.contains(key) && out.stderr.contains("unset"),
            "{}",
            out.stderr
        );
        assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    }
    // The file itself is fine: without the variable it passes in the right repository.
    let out = run_with_env(&r, &r.fx.repo, &file, &[]);
    assert_eq!(out.code, Some(0), "{out:?}");
}

// ---- the reviewed pair ----

#[test]
fn old_must_be_an_ancestor_of_head_and_differ_from_it() {
    let r = repo();
    // A commit next to the history of the head, not under it.
    r.fx.git(&["switch", "-q", "-c", "side", &r.old]);
    r.fx.write("side.py", "side\n");
    r.fx.commit("Side");
    let side = r.fx.rev("HEAD");
    r.fx.git(&["switch", "-q", "main"]);
    let doc = mutated(&r, |doc| doc["old"] = json!(side));
    fails(&r, &doc, &["old", "ancestor of head"]);
    // The other way round is no better.
    let doc = mutated(&r, |doc| {
        doc["head"] = json!(r.old);
        doc["old"] = json!(r.head);
    });
    fails(&r, &doc, &["ancestor of head"]);
    // The same commit twice is not a change.
    let doc = mutated(&r, |doc| doc["old"] = json!(r.head));
    fails(&r, &doc, &["same commit"]);
    // An older ancestor, not only the parent, is fine.
    let tip = &r.other;
    let doc = mutated(&r, |doc| doc["head"] = json!(tip));
    let out = check(&r, &doc);
    assert!(!out.stderr.contains("ancestor"), "{}", out.stderr);
}

// ---- files over the line counting limit ----

#[test]
fn a_file_over_16_mib_says_its_citation_cannot_be_checked() {
    let r = repo();
    r.fx.write("big.txt", &"a\n".repeat(8 * 1024 * 1024 + 1));
    r.fx.commit("Big");
    let big = r.fx.rev("HEAD");
    let doc = mutated(&r, |doc| {
        doc["head"] = json!(big);
        doc["findings"][0]["anchor"] = json!({"path": "big.txt", "rev": big, "line": 1});
        doc["findings"][0]["citations"] = json!([]);
        doc["withdrawn"] = json!([]);
    });
    fails(
        &r,
        &doc,
        &[
            "findings[0].anchor",
            "big.txt",
            "cannot be checked",
            "16 MiB",
        ],
    );
}

// ---- copied knowledge base text ----

fn kb_file(r: &Repo, name: &str, kb: &Value) -> PathBuf {
    let file = r.fx.root().join(name);
    std::fs::write(&file, kb.to_string()).expect("write kb");
    file
}

/// Checks `doc` with one `--kb` per output, in order.
fn check_with_kbs(r: &Repo, doc: &Value, kbs: &[&Value]) -> Failure {
    let file = export_path(r);
    std::fs::write(&file, doc.to_string()).expect("write export");
    let mut args = vec!["check-findings".to_owned()];
    for (i, kb) in kbs.iter().enumerate() {
        let kb = kb_file(r, &format!("kb{i}.json"), kb);
        args.push("--kb".to_owned());
        args.push(kb.to_str().expect("utf8").to_owned());
    }
    args.push(file.to_str().expect("utf8").to_owned());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    failure(r.fx.run(&args))
}

fn check_with_kb(r: &Repo, doc: &Value, kb: &Value) -> Failure {
    check_with_kbs(r, doc, &[kb])
}

/// The example with both evidence citations naming the ticket item of `ticket_kb`.
fn example_with_ticket(r: &Repo) -> Value {
    let cite = json!({
        "kind": "evidence",
        "evidence_id": draft_kb::evidence_id('1'),
        "locator": draft_kb::TICKET_LOCATOR,
    });
    mutated(r, |doc| {
        doc["findings"][0]["citations"][1] = cite.clone();
        doc["withdrawn"][0]["citations"][0] = cite.clone();
    })
}

#[test]
fn text_copied_from_the_knowledge_base_fails_only_with_kb() {
    let r = repo();
    let kb = draft_kb::ticket_kb();
    let copy = draft_kb::TICKET_EXCERPT;
    for (pointer, at) in [
        ("/findings/0/title", "findings[0].title"),
        ("/withdrawn/0/concern", "withdrawn[0].concern"),
        ("/withdrawn/0/reason", "withdrawn[0].reason"),
        ("/open_questions/0", "open_questions[0]"),
    ] {
        let mut doc = example_with_ticket(&r);
        *doc.pointer_mut(pointer).expect("pointer") = json!(copy);
        // Without --kb the same text passes.
        passes_without_kb(&r, &doc);
        let out = check_with_kb(&r, &doc, &kb);
        assert_eq!(out.code, Some(1), "{at}: {out:?}");
        assert_eq!(out.stdout, "");
        assert!(out.stderr.contains(at), "{at} not in {}", out.stderr);
        assert!(out.stderr.contains("knowledge base item"), "{}", out.stderr);
        assert!(
            !out.stderr.contains("second approver"),
            "a problem never quotes the item: {}",
            out.stderr
        );
    }
}

#[test]
fn evidence_ids_and_locators_from_the_knowledge_base_are_allowed() {
    let r = repo();
    let kb = draft_kb::ticket_kb();
    let doc = example_with_ticket(&r);
    let out = check_with_kb(&r, &doc, &kb);
    assert_eq!((out.code, out.stderr.as_str()), (Some(0), ""), "{out:?}");
    // A disabled knowledge base checks nothing, not even copied text.
    let doc = without_evidence(&mutated(&r, |doc| {
        doc["findings"][0]["title"] = json!(draft_kb::TICKET_EXCERPT)
    }));
    let off = json!({"enabled": false});
    assert_eq!(check_with_kb(&r, &doc, &off).code, Some(0));
}

#[test]
fn a_kb_file_that_is_not_the_script_output_is_an_error() {
    let r = repo();
    let out = check_with_kb(&r, &example(&r), &json!({"nope": 1}));
    assert_eq!(out.code, Some(1), "{out:?}");
    assert!(out.stderr.contains("--kb"), "{}", out.stderr);
    assert_eq!(out.stderr.trim_end().lines().count(), 1);
}

/// A problem line that names `at` and what is wrong, and nothing else: exit 1, nothing on stdout.
fn kb_fails(out: &Failure, needles: &[&str]) {
    assert_eq!(out.code, Some(1), "{out:?}");
    assert_eq!(out.stdout, "");
    for needle in needles {
        assert!(
            out.stderr.contains(needle),
            "{needle} not in {}",
            out.stderr
        );
    }
}

#[test]
fn html_cannot_hide_copied_text_in_a_free_text_field() {
    let r = repo();
    let kb = draft_kb::ticket_kb();
    let (left, right) = draft_kb::TICKET_EXCERPT.split_at(21);
    for hidden in [
        format!("Rounding <!-- {} --> twice", draft_kb::TICKET_EXCERPT),
        format!("{left}<span>{right}"),
        format!("Rounding <x y=\"{}\"> twice", draft_kb::TICKET_EXCERPT),
    ] {
        let mut doc = example_with_ticket(&r);
        doc["findings"][0]["title"] = json!(hidden);
        passes_without_kb(&r, &doc);
        let out = check_with_kb(&r, &doc, &kb);
        kb_fails(&out, &["findings[0].title"]);
        assert!(
            !out.stderr.contains("second approver"),
            "a problem never quotes the item: {}",
            out.stderr
        );
    }
    // The same detector reads every free text field, and names it.
    let mut doc = example_with_ticket(&r);
    doc["withdrawn"][0]["reason"] = json!("Fine <!-- x --> here");
    doc["open_questions"][0] = json!("Is it\u{202e} fine?");
    let out = check_with_kb(&r, &doc, &kb);
    kb_fails(&out, &["withdrawn[0].reason", "open_questions[0]"]);
}

/// `doc` with every evidence citation dropped, so that it needs no output.
fn without_evidence(doc: &Value) -> Value {
    let mut doc = doc.clone();
    let lists = ["findings", "withdrawn"];
    for list in lists {
        for item in doc[list].as_array_mut().expect("list") {
            item["citations"]
                .as_array_mut()
                .expect("citations")
                .retain(|c| c["kind"] == "code");
        }
    }
    doc
}

/// Passes with no `--kb`: the free text is not checked against any output.
fn passes_without_kb(r: &Repo, doc: &Value) {
    let out = check_with_kbs(r, &without_evidence(doc), &[]);
    assert_eq!(out.code, Some(0), "{doc}: {out:?}");
}

#[test]
fn a_graft_file_means_the_ancestry_cannot_be_trusted() {
    let r = repo();
    // An unrelated commit that a graft makes a child of `old`.
    r.fx.git(&["checkout", "-q", "--orphan", "unrelated"]);
    r.fx.git(&["commit", "-q", "--allow-empty", "-m", "Unrelated"]);
    let fake = r.fx.rev("HEAD");
    let doc = json!({
        "schema": "repo-context-review.findings/v1",
        "head": fake, "old": r.old,
        "findings": [], "withdrawn": [], "open_questions": [], "gaps": [],
    });
    fails(&r, &doc, &["ancestor"]);
    let grafts = r.fx.repo.join(".git/info/grafts");
    std::fs::create_dir_all(grafts.parent().expect("parent")).expect("info dir");
    std::fs::write(&grafts, format!("{fake} {}\n", r.old)).expect("write grafts");
    // Git itself now believes the history; the check does not.
    assert_eq!(
        r.fx.git_output(&["merge-base", "--is-ancestor", &r.old, &fake])
            .status
            .code(),
        Some(0)
    );
    let out = check(&r, &doc);
    kb_fails(&out, &["grafts"]);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    // A real history with a graft file is refused as well, since the file could say anything.
    let out = check(&r, &example(&r));
    kb_fails(&out, &["grafts"]);
}

// ---- evidence citations against the knowledge base output ----

#[test]
fn an_evidence_id_the_knowledge_base_did_not_return_fails() {
    let r = repo();
    let kb = draft_kb::ticket_kb();
    let mut doc = example_with_ticket(&r);
    doc["findings"][0]["citations"][1]["evidence_id"] = json!(draft_kb::evidence_id('2'));
    // Without --kb nothing can check it, so the export fails as a whole.
    kb_fails(
        &check_with_kbs(&r, &doc, &[]),
        &["evidence citations need --kb with an enabled saved knowledge base output"],
    );
    let out = check_with_kb(&r, &doc, &kb);
    kb_fails(&out, &["findings[0].citations[1].evidence_id"]);
    let mut doc = example_with_ticket(&r);
    doc["withdrawn"][0]["citations"][0]["evidence_id"] = json!("ev_0456");
    let out = check_with_kb(&r, &doc, &kb);
    kb_fails(&out, &["withdrawn[0].citations[0].evidence_id"]);
}

#[test]
fn an_excerpt_in_evidence_id_or_locator_fails() {
    let r = repo();
    let kb = draft_kb::ticket_kb();
    let mut doc = example_with_ticket(&r);
    doc["findings"][0]["citations"][1]["evidence_id"] = json!(draft_kb::TICKET_EXCERPT);
    let out = check_with_kb(&r, &doc, &kb);
    kb_fails(&out, &["findings[0].citations[1].evidence_id"]);
    assert!(!out.stderr.contains("second approver"), "{}", out.stderr);
    let mut doc = example_with_ticket(&r);
    doc["findings"][0]["citations"][1]["locator"] = json!(draft_kb::TICKET_EXCERPT);
    let out = check_with_kb(&r, &doc, &kb);
    kb_fails(&out, &["findings[0].citations[1].locator"]);
    assert!(!out.stderr.contains("second approver"), "{}", out.stderr);
}

#[test]
fn a_locator_that_differs_from_the_items_fails_and_none_passes() {
    let r = repo();
    let kb = draft_kb::ticket_kb();
    let mut doc = example_with_ticket(&r);
    doc["findings"][0]["citations"][1]["locator"] = json!("https://tracker.example.invalid/other");
    let out = check_with_kb(&r, &doc, &kb);
    kb_fails(&out, &["findings[0].citations[1].locator"]);
    // The locator is optional.
    let mut doc = example_with_ticket(&r);
    for pointer in ["/findings/0/citations/1", "/withdrawn/0/citations/0"] {
        doc.pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .expect("citation")
            .remove("locator");
    }
    let out = check_with_kb(&r, &doc, &kb);
    assert_eq!((out.code, out.stderr.as_str()), (Some(0), ""), "{out:?}");
}

#[test]
fn an_id_from_any_given_output_passes() {
    let r = repo();
    let first = draft_kb::ticket_kb();
    let other = draft_kb::item(
        '3',
        json!({"type": "issue", "native_id": "PAY-77", "revision": "2"}),
        "https://tracker.example.invalid/browse/PAY-77",
        Some("Unrelated excerpt about invoices and nothing else here."),
    );
    let second = draft_kb::enabled(&[("internal", vec![other])]);
    let mut doc = example_with_ticket(&r);
    doc["withdrawn"][0]["citations"][0] = json!({
        "kind": "evidence",
        "evidence_id": draft_kb::evidence_id('3'),
        "locator": "https://tracker.example.invalid/browse/PAY-77",
    });
    let out = check_with_kbs(&r, &doc, &[&first, &second]);
    assert_eq!((out.code, out.stderr.as_str()), (Some(0), ""), "{out:?}");
    // With only the first output the second ID is unknown.
    let out = check_with_kbs(&r, &doc, &[&first]);
    kb_fails(&out, &["withdrawn[0].citations[0].evidence_id"]);
    // A locator is matched against the item of its own ID, not any item.
    doc["withdrawn"][0]["citations"][0]["locator"] = json!(draft_kb::TICKET_LOCATOR);
    let out = check_with_kbs(&r, &doc, &[&first, &second]);
    kb_fails(&out, &["withdrawn[0].citations[0].locator"]);
}

#[test]
fn copied_and_plain_checks_run_against_every_given_output() {
    let r = repo();
    let first = draft_kb::enabled(&[("internal", vec![])]);
    let second = draft_kb::ticket_kb();
    let mut doc = example_with_ticket(&r);
    doc["open_questions"][0] = json!(draft_kb::TICKET_EXCERPT);
    let out = check_with_kbs(&r, &doc, &[&first, &second]);
    kb_fails(&out, &["open_questions[0]", "knowledge base item"]);
    // A problem that does not depend on the output is reported once.
    let mut doc = example_with_ticket(&r);
    doc["open_questions"][0] = json!("Fine <!-- x --> here");
    let out = check_with_kbs(&r, &doc, &[&second, &second]);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
}

#[test]
fn a_disabled_output_is_ignored_and_checks_nothing() {
    let r = repo();
    let off = json!({"enabled": false});
    // HTML and copied text pass when every output is disabled.
    let mut doc = code_only(&r);
    doc["findings"][0]["title"] = json!("Fine <!-- x --> here");
    let out = check_with_kbs(&r, &doc, &[&off, &off]);
    assert_eq!((out.code, out.stderr.as_str()), (Some(0), ""), "{out:?}");
    // One enabled output next to a disabled one still checks.
    let on = draft_kb::ticket_kb();
    let out = check_with_kbs(&r, &doc, &[&off, &on]);
    kb_fails(&out, &["findings[0].title"]);
}

#[test]
fn whitespace_and_invisible_characters_alone_are_empty() {
    let r = repo();
    for empty in ["\u{200b}", "\u{feff}", "\u{2060}", " \u{200b}\n\u{feff} "] {
        for pointer in [
            "/findings/0/title",
            "/findings/0/citations/1/evidence_id",
            "/open_questions/0",
        ] {
            let doc = mutated(&r, |doc| {
                *doc.pointer_mut(pointer).expect("pointer") = json!(empty)
            });
            fails(&r, &doc, &["empty"]);
        }
    }
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["title"] = json!("\u{200b}a\u{200b}")
    });
    // Not blank, so not "empty"; with an output the invisible characters are another problem.
    passes_without_kb(&r, &doc);
}

// ---- the caller's Git objects never stand in for public text ----

/// A commit on the side whose tree holds the ticket excerpt, which `replace` can put in place of
/// the reviewed head.
fn fake_head_with_excerpt(r: &Repo) -> String {
    r.fx.git(&["checkout", "-q", "-b", "fake", &r.old]);
    r.fx.write("notes.txt", &format!("{}\n", draft_kb::TICKET_EXCERPT));
    r.fx.commit("Fake");
    let fake = r.fx.rev("HEAD");
    r.fx.git(&["checkout", "-q", "-"]);
    fake
}

fn excerpt_in_title(r: &Repo) -> Value {
    let mut doc = example_with_ticket(r);
    doc["findings"][0]["title"] = json!(draft_kb::TICKET_EXCERPT);
    doc
}

fn run_kb_with_env(r: &Repo, doc: &Value, env: &[(&str, &str)]) -> Failure {
    let file = export_path(r);
    std::fs::write(&file, doc.to_string()).expect("write export");
    let kb = kb_file(r, "kb.json", &draft_kb::ticket_kb());
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args([
        "check-findings",
        "--kb",
        kb.to_str().expect("utf8"),
        file.to_str().expect("utf8"),
    ])
    .current_dir(&r.fx.repo);
    r.fx.configure(&mut cmd);
    for (key, value) in env {
        cmd.env(key, value);
    }
    failure(cmd.output().expect("spawn binary"))
}

#[test]
fn a_replace_ref_cannot_make_copied_text_look_public() {
    let r = repo();
    let doc = excerpt_in_title(&r);
    let honest = run_kb_with_env(&r, &doc, &[]);
    kb_fails(&honest, &["findings[0].title"]);
    let fake = fake_head_with_excerpt(&r);
    r.fx.git(&["replace", &r.head, &fake]);
    let out = run_kb_with_env(&r, &doc, &[]);
    kb_fails(&out, &["findings[0].title"]);
}

#[test]
fn a_replace_ref_base_in_the_environment_cannot_make_copied_text_look_public() {
    let r = repo();
    let doc = excerpt_in_title(&r);
    let fake = fake_head_with_excerpt(&r);
    r.fx.git(&["update-ref", &format!("refs/x/{}", r.head), &fake]);
    let out = run_kb_with_env(&r, &doc, &[("GIT_REPLACE_REF_BASE", "refs/x/")]);
    kb_fails(&out, &["findings[0].title"]);
}

// ---- evidence citations need an enabled output ----

/// The example without its evidence citations.
fn code_only(r: &Repo) -> Value {
    mutated(r, |doc| {
        doc["findings"][0]["citations"]
            .as_array_mut()
            .expect("citations")
            .truncate(1);
        doc["withdrawn"][0]["citations"] = json!([]);
    })
}

#[test]
fn an_evidence_citation_without_an_enabled_output_fails() {
    let r = repo();
    let need = "evidence citations need --kb with an enabled saved knowledge base output";
    let doc = example_with_ticket(&r);
    // No output, or only disabled ones, cannot back the citations.
    let off = json!({"enabled": false});
    for outputs in [vec![], vec![&off], vec![&off, &off]] {
        let out = check_with_kbs(&r, &doc, &outputs);
        kb_fails(&out, &[need]);
        assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    }
    // One enabled output next to a disabled one is enough.
    let out = check_with_kbs(&r, &doc, &[&off, &draft_kb::ticket_kb()]);
    assert_eq!((out.code, out.stderr.as_str()), (Some(0), ""), "{out:?}");
    // A withdrawn item's citation counts too.
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["citations"]
            .as_array_mut()
            .expect("citations")
            .truncate(1);
    });
    kb_fails(&check_with_kbs(&r, &doc, &[]), &[need]);
    // An export that cites only code needs no output.
    let out = check_with_kbs(&r, &code_only(&r), &[]);
    assert_eq!((out.code, out.stderr.as_str()), (Some(0), ""), "{out:?}");
}

// ---- one copied-text pass, one grep budget ----

/// Runs the binary with a `git` in front of the real one that logs each `grep` it is asked for.
#[cfg(unix)]
fn grep_calls(r: &Repo, doc: &Value, kb: &Value) -> (Failure, usize) {
    let wrapper = r.fx.root().join("wrapper");
    std::fs::create_dir_all(&wrapper).expect("wrapper dir");
    let log = r.fx.root().join("greps.log");
    let real = std::env::split_paths(&std::env::var_os("PATH").expect("PATH"))
        .map(|dir| dir.join("git"))
        .find(|git| git.is_file())
        .expect("git on PATH");
    let script = wrapper.join("git");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do [ \"$a\" = grep ] && echo x >> '{}'; done\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
    )
    .expect("write wrapper");
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("chmod");
    let file = export_path(r);
    std::fs::write(&file, doc.to_string()).expect("write export");
    let kb = kb_file(r, "kb.json", kb);
    let mut path = std::ffi::OsString::from(&wrapper);
    path.push(":");
    path.push(std::env::var_os("PATH").expect("PATH"));
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args([
        "check-findings",
        "--kb",
        kb.to_str().expect("utf8"),
        file.to_str().expect("utf8"),
    ])
    .current_dir(&r.fx.repo)
    .env("PATH", path);
    r.fx.configure(&mut cmd);
    let out = failure(cmd.output().expect("spawn binary"));
    let calls = std::fs::read_to_string(&log).map_or(0, |log| log.lines().count());
    (out, calls)
}

#[cfg(unix)]
#[test]
fn many_copied_fields_share_one_grep_budget() {
    let r = repo();
    let excerpts: Vec<String> = (0..120)
        .map(|n| {
            format!("Finance agreed number {n} that refunds above the monthly ceiling require approver {n}.")
        })
        .collect();
    let items: Vec<Value> = excerpts
        .iter()
        .enumerate()
        .map(|(n, excerpt)| {
            draft_kb::item(
                '1',
                json!({"type": "issue", "native_id": format!("PAY-{n}"), "revision": "7"}),
                &format!("https://tracker.example.invalid/browse/PAY-{n}"),
                Some(excerpt),
            )
        })
        .collect();
    let kb = draft_kb::enabled(&[("internal", items)]);
    let mut doc = code_only(&r);
    doc["findings"] = json!([]);
    for excerpt in &excerpts {
        let finding = json!({
            "severity": "P1", "title": excerpt,
            "anchor": {"path": "billing.py", "rev": r.head, "line": 1},
            "citations": [],
        });
        doc["findings"]
            .as_array_mut()
            .expect("findings")
            .push(finding);
    }
    let (out, greps) = grep_calls(&r, &doc, &kb);
    kb_fails(&out, &["findings[0].title", "findings[119].title"]);
    // Past the budget a text counts as not found, as in check-draft: every title is a problem.
    let reported: std::collections::HashSet<&str> = out
        .stderr
        .lines()
        .filter_map(|l| l.split_once(".title: ").map(|(at, _)| at))
        .collect();
    assert_eq!(reported.len(), 120, "{}", out.stderr);
    // check-draft allows 50 searches in a run; so does this check, however many fields.
    assert!((1..=50).contains(&greps), "{greps} greps");
}

// ---- free text fields: code fences, blank-looking text, control characters ----

#[test]
fn an_unclosed_code_fence_in_a_free_text_field_fails() {
    let r = repo();
    let kb = draft_kb::ticket_kb();
    let mut doc = example_with_ticket(&r);
    doc["findings"][0]["title"] = json!("Rounding\n```\nnever closed");
    passes_without_kb(&r, &doc);
    let out = check_with_kb(&r, &doc, &kb);
    kb_fails(&out, &["findings[0].title", "never closed"]);
    // A closed block is fine.
    doc["findings"][0]["title"] = json!("Rounding\n```\nclosed\n```");
    let out = check_with_kb(&r, &doc, &kb);
    assert_eq!((out.code, out.stderr.as_str()), (Some(0), ""), "{out:?}");
}

#[test]
fn blank_looking_characters_alone_are_empty() {
    let r = repo();
    for empty in [
        "\u{2800}",
        "\u{3164}",
        "\u{115f}\u{1160}",
        "\u{ffa0} \u{2800}",
    ] {
        let doc = mutated(&r, |doc| doc["findings"][0]["title"] = json!(empty));
        fails(&r, &doc, &["findings[0].title: must not be empty"]);
    }
}

#[test]
fn control_characters_in_export_text_never_reach_the_output_raw() {
    let r = repo();
    let doc = mutated(&r, |doc| {
        doc["findings"][0]["anchor"]["path"] = json!("src/a\nb.py");
        doc["findings"][0]["citations"][0]["path"] = json!("\u{1b}[2Jx\u{7}.py");
        doc["withdrawn"][0]["anchor"]["path"] = json!("a\r\u{2028}b.py");
    });
    let out = check(&r, &doc);
    kb_fails(
        &out,
        &[
            "findings[0].anchor.path",
            "findings[0].citations[0].path",
            "withdrawn[0].anchor.path",
        ],
    );
    assert_eq!(out.stderr.trim_end().lines().count(), 3, "{}", out.stderr);
    assert!(
        !out.stderr
            .trim_end()
            .chars()
            .any(|c| c.is_control() && c != '\n'),
        "{:?}",
        out.stderr
    );
    assert!(!out.stderr.contains('\u{2028}'), "{:?}", out.stderr);
    // A key of the file is echoed by the parser: escaped as well.
    let text = r#"{"a\nb\u001b": 1}"#;
    let out = check_text(&r, text);
    assert_eq!(out.code, Some(1), "{out:?}");
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{:?}", out.stderr);
    assert!(!out.stderr.contains('\u{1b}'), "{:?}", out.stderr);
}

// ---- Git state that fakes history ----

/// Rewrites a commit graph file so that `child` has `parent` as its first parent, and so that
/// `child` and the commits listed after it have the generation numbers that makes Git believe it.
#[cfg(unix)]
fn forge_parent(graph: &std::path::Path, child: &str, parent: &str, generations: &[(&str, u32)]) {
    let mut data = std::fs::read(graph).expect("read graph");
    let be = |data: &[u8], at: usize, len: usize| {
        data[at..at + len]
            .iter()
            .fold(0_u64, |acc, b| (acc << 8) | u64::from(*b))
    };
    let chunks = usize::from(data[6]);
    let offset_of = |data: &[u8], id: &[u8; 4]| {
        (0..=chunks)
            .find(|i| &data[8 + 12 * i..12 + 12 * i] == id)
            .map(|i| usize::try_from(be(data, 12 + 12 * i, 8)).expect("offset"))
            .expect("chunk")
    };
    let (oidl, cdat) = (offset_of(&data, b"OIDL"), offset_of(&data, b"CDAT"));
    let position = |data: &[u8], sha: &str| {
        (0..(cdat - oidl) / 20)
            .find(|i| {
                let id: String = data[oidl + 20 * i..oidl + 20 * (i + 1)]
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                id == sha
            })
            .expect("commit in graph")
    };
    let at = cdat + 36 * position(&data, child) + 20;
    let parent = u32::try_from(position(&data, parent)).expect("position");
    data[at..at + 4].copy_from_slice(&parent.to_be_bytes());
    for (sha, generation) in generations {
        let at = cdat + 36 * position(&data, sha) + 28;
        let word = u32::try_from(be(&data, at, 4)).expect("word");
        let word = (generation << 2) | (word & 3);
        data[at..at + 4].copy_from_slice(&word.to_be_bytes());
    }
    std::fs::write(graph, data).expect("write graph");
}

#[cfg(unix)]
#[test]
fn a_forged_commit_graph_cannot_fake_the_ancestry() {
    let r = repo();
    // `side` branches off `old`: old -> c -> c2. `head` is a different commit on top of `old`.
    r.fx.git(&["switch", "-q", "-c", "side", &r.old]);
    r.fx.write("side.py", "side\n");
    r.fx.commit("C");
    let c = r.fx.rev("HEAD");
    r.fx.write("side2.py", "side\n");
    r.fx.commit("C2");
    let c2 = r.fx.rev("HEAD");
    r.fx.git(&["switch", "-q", "main"]);
    r.fx.git(&[
        "-c",
        "commitGraph.generationVersion=1",
        "commit-graph",
        "write",
        "--reachable",
    ]);
    let graph = r.fx.repo.join(".git/objects/info/commit-graph");
    std::fs::set_permissions(&graph, std::os::unix::fs::PermissionsExt::from_mode(0o644))
        .expect("chmod");
    // The graph now says that `head` is the parent of `c`, with generations that agree.
    forge_parent(&graph, &c, &r.head, &[(&c, 3), (&c2, 4)]);
    let doc = json!({
        "schema": "repo-context-review.findings/v1",
        "head": c2, "old": r.head,
        "findings": [], "withdrawn": [], "open_questions": [], "gaps": [],
    });
    // Git itself reads the graph and believes it, so the forgery works. A future Git that does
    // not is no reason to fail: there is then nothing to guard against.
    let fooled =
        r.fx.git_output(&["merge-base", "--is-ancestor", &r.head, &c2]);
    if fooled.status.code() == Some(1) {
        eprintln!("skipped: this Git no longer believes the forged commit graph");
        return;
    }
    assert_eq!(fooled.status.code(), Some(0), "{fooled:?}");
    // The check reads the commits themselves.
    fails(&r, &doc, &["must be an ancestor"]);
}
