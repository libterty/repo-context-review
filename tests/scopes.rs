// Table-style tests list many cases in one function, so they may run past the 50-line limit.
#![allow(clippy::too_many_lines)]

mod common;

use common::Fixture;
use serde_json::json;

#[test]
fn map_defaults_to_the_worktree() {
    let fx = Fixture::payment();
    let v = fx.call(&["map"]);
    assert_eq!(v["snapshot"], "WORKTREE");
    assert_eq!(v["head"], fx.rev("HEAD"));
    assert_eq!(v["shallow"], false);
    assert_eq!(v["untracked_count"], 0);
    assert!(v.get("old").is_none() && v.get("changed").is_none() && v.get("base_tip").is_none());
}

#[test]
fn map_head_pins_a_commit() {
    let fx = Fixture::payment();
    let main = fx.rev("main");
    let v = fx.call(&["map", "--head", "main"]);
    assert_eq!(v["snapshot"], json!(main));
    assert_eq!(v["head"], json!(main));
    assert!(v.get("untracked_count").is_none());
    let v = fx.call(&["trace", "payable_cents", "--head", "main"]);
    assert_eq!(v["snapshot"], json!(main));
}

#[test]
fn review_base_uses_the_merge_base() {
    let fx = Fixture::payment();
    let main = fx.rev("main");
    let v = fx.call(&["review", "--base", "main"]);
    assert_eq!(v["snapshot"], json!(fx.rev("HEAD")));
    assert_eq!(v["head"], json!(fx.rev("HEAD")));
    assert_eq!(v["base_tip"], json!(main));
    assert_eq!(v["old"], json!(main));
    assert_eq!(
        v["changed"],
        json!({"total": 1, "items": ["orders/pricing.py"]})
    );
    assert!(v.get("untracked_count").is_none());
}

#[test]
fn review_base_with_explicit_head() {
    let fx = Fixture::payment();
    let v = fx.call(&["review", "--base", "main", "--head", "feature"]);
    assert_eq!(v["head"], json!(fx.rev("feature")));
    assert_eq!(v["old"], json!(fx.rev("main")));
    assert_eq!(v["changed"]["items"], json!(["orders/pricing.py"]));
}

#[test]
fn review_base_from_a_diverged_branch_diffs_against_the_merge_base() {
    let fx = Fixture::payment();
    let fork = fx.rev("main");
    fx.git(&["switch", "-q", "main"]);
    fx.git(&["stash", "-q"]);
    fx.write("later.txt", "main moved on\n");
    fx.commit("Advance main");
    fx.git(&["switch", "-q", "feature"]);
    let v = fx.call(&["review", "--base", "main"]);
    assert_eq!(v["old"], json!(fork));
    assert_eq!(v["base_tip"], json!(fx.rev("main")));
    assert_ne!(v["old"], v["base_tip"]);
    assert_eq!(v["changed"]["items"], json!(["orders/pricing.py"]));
}

#[test]
fn review_staged_reads_the_index() {
    let fx = Fixture::payment();
    let v = fx.call(&["review", "--staged"]);
    assert_eq!(v["snapshot"], "INDEX");
    assert_eq!(v["changed"], json!({"total": 1, "items": ["notes.md"]}));
    assert!(v.get("untracked_count").is_none());
}

#[test]
fn review_worktree_combines_index_and_edits() {
    let fx = Fixture::payment();
    let v = fx.call(&["review", "--worktree"]);
    assert_eq!(v["snapshot"], "WORKTREE");
    assert_eq!(v["changed"]["total"], 2);
    let mut items: Vec<String> = v["changed"]["items"]
        .as_array()
        .expect("array")
        .iter()
        .map(|x| x.as_str().expect("str").to_owned())
        .collect();
    items.sort();
    assert_eq!(items, ["notes.md", "orders/api.py"]);
}

#[test]
fn untracked_files_are_counted_in_the_worktree_only() {
    let fx = Fixture::event();
    assert_eq!(fx.call(&["review", "--worktree"])["untracked_count"], 1);
    assert_eq!(fx.call(&["map"])["untracked_count"], 1);
    assert!(
        fx.call(&["review", "--staged"])
            .get("untracked_count")
            .is_none()
    );
}

#[test]
fn empty_diff_stops_early() {
    let fx = Fixture::payment();
    let v = fx.call(&["review", "--base", "HEAD"]);
    assert_eq!(v["changed"], json!({"total": 0, "items": []}));
    assert_eq!(v["old"], json!(fx.rev("HEAD")));
    for key in ["security_review", "project_context", "tickets"] {
        assert!(v.get(key).is_none(), "{key} must be absent");
    }
}

#[test]
fn changed_items_are_capped_at_the_larger_of_50_and_limit() {
    let fx = Fixture::minimal();
    for i in 0..60 {
        fx.write(&format!("f{i:02}.txt"), "x\n");
    }
    fx.commit("Many files");
    let v = fx.call(&["review", "--base", "HEAD~1"]);
    assert_eq!(v["changed"]["total"], 60);
    assert_eq!(v["changed"]["items"].as_array().expect("array").len(), 50);
    let v = fx.call(&["review", "--base", "HEAD~1", "--limit", "55"]);
    assert_eq!(v["changed"]["items"].as_array().expect("array").len(), 55);
}

#[test]
fn key_order_and_indentation_match_the_python_output() {
    let fx = Fixture::payment();
    let out = fx.run(&[
        "review",
        "--base",
        "main",
        "--ticket",
        "https://t.example.org/1",
    ]);
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    assert!(stdout.starts_with("{\n \"snapshot\": \""), "{stdout}");
    assert!(stdout.ends_with("}\n"));
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    let keys: Vec<&String> = v.as_object().expect("object").keys().collect();
    assert_eq!(
        keys,
        [
            "snapshot",
            "head",
            "shallow",
            "base_tip",
            "old",
            "changed",
            "tickets",
            "project_context",
            // Not in the Python output: placed next to `project_context`.
            "profile_rules",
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
            "call_candidates_hop_1",
            "call_candidates_hop_2",
            // Not in the Python output: added last, after every key the script printed.
            "call_candidates_hop_1_name_matched",
            "call_candidates_hop_2_name_matched"
        ]
    );
    let keys: Vec<String> = fx
        .call(&["map"])
        .as_object()
        .expect("object")
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        keys,
        [
            "snapshot",
            "head",
            "shallow",
            "untracked_count",
            "project_context",
            "areas",
            "entry_candidates",
            "documents",
            "coverage",
            "terms"
        ]
    );
}

#[test]
fn non_ascii_paths_are_escaped() {
    let fx = Fixture::minimal();
    fx.write("測試.txt", "a\n");
    fx.commit("Add");
    fx.write("測試.txt", "b\n");
    let out = fx.run(&["review", "--worktree"]);
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    assert!(stdout.is_ascii());
    assert!(stdout.contains("\\u6e2c\\u8a66.txt"), "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(v["changed"]["items"], json!(["測試.txt"]));
}

fn odd_names_are_reported(names: &[&str]) {
    let fx = Fixture::minimal();
    for name in names {
        fx.write(name, "a\n");
    }
    fx.commit("Add");
    for name in names {
        fx.write(name, "b\n");
    }
    let v = fx.call(&["review", "--worktree"]);
    assert_eq!(v["changed"]["total"], names.len());
    let mut items: Vec<&str> = v["changed"]["items"]
        .as_array()
        .expect("array")
        .iter()
        .map(|x| x.as_str().expect("str"))
        .collect();
    items.sort_unstable();
    let mut want = names.to_vec();
    want.sort_unstable();
    assert_eq!(items, want);
}

#[test]
fn paths_with_dashes_and_spaces_survive() {
    odd_names_are_reported(&["-dash.txt", "with space.txt", "--output=x.txt"]);
}

// Windows forbids these characters in file names.
#[cfg(unix)]
#[test]
fn paths_with_glob_and_quote_characters_survive() {
    odd_names_are_reported(&[":(glob)*.txt", "quo\"te.txt", "new\nline.txt"]);
}

#[test]
fn two_merge_bases_exit_2() {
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
    assert_eq!(
        fx.git(&["merge-base", "--all", "x", "y"]).lines().count(),
        2,
        "fixture must be criss-cross"
    );
    let out = fx.call_fail(&["review", "--base", "x", "--head", "y"]);
    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(
        out.stderr.contains(
            "repo-context-review: error: Need one merge base. Check refs and shallow history."
        ),
        "{}",
        out.stderr
    );
}

#[test]
fn unmerged_index_exits_1() {
    let fx = Fixture::minimal();
    fx.git(&["switch", "-qc", "side"]);
    fx.write("README.md", "side\n");
    fx.commit("Side");
    fx.git(&["switch", "-q", "main"]);
    fx.write("README.md", "main\n");
    fx.commit("Main");
    assert!(
        !fx.git_output(&["merge", "side"]).status.success(),
        "merge must conflict"
    );
    for args in [&["map"][..], &["review", "--worktree"], &["trace", "x"]] {
        let out = fx.call_fail(args);
        assert_eq!(out.code, Some(1), "{args:?}: {}", out.stderr);
        assert!(
            out.stderr
                .contains("Unmerged index. Review explicit committed refs instead."),
            "{}",
            out.stderr
        );
        assert!(
            !out.stderr.contains("error: "),
            "runtime errors are not usage errors"
        );
    }
    // A committed snapshot does not care about the index.
    assert_eq!(fx.call_fail(&["map", "--head", "main"]).code, Some(0));
}

#[test]
fn unknown_refs_fail() {
    let fx = Fixture::payment();
    for args in [
        &["review", "--base", "NOT_A_REF"][..],
        &["map", "--head", "NOT_A_REF"],
        &["review", "--base", "main", "--head", "NOT_A_REF"],
    ] {
        let out = fx.call_fail(args);
        assert_eq!(out.code, Some(1), "{args:?}: {}", out.stderr);
        assert!(out.stderr.starts_with("Git failed: "), "{}", out.stderr);
    }
}

#[test]
fn commands_leave_the_repository_untouched() {
    for fx in [Fixture::payment(), Fixture::event()] {
        let before = fx.state();
        for args in [
            &["map"][..],
            &["map", "--head", "HEAD"],
            &["trace", "payable_cents"],
            &["review", "--base", "HEAD~1"],
            &["review", "--base", "HEAD"],
            &["review", "--staged"],
            &["review", "--worktree"],
            &[
                "review",
                "--base",
                "HEAD~1",
                "--ticket",
                "https://t.example.org/1",
            ],
            &["review", "--base", "NOT_A_REF"],
        ] {
            let _ = fx.run(args);
            assert_eq!(fx.state(), before, "{args:?} changed the repository");
        }
    }
}
