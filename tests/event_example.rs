//! The smoke.py checks of the event fixture that the term search owns: "rename and delete",
//! "TypeScript declaration" and "cross-language event, .env and symlink skipped". Expected
//! values are what scripts/repo_context.py prints for the same fixture (python3.13).

mod common;

use common::Fixture;
use serde_json::json;

#[test]
fn rename_and_delete() {
    let fx = Fixture::event();
    let review = fx.call(&["review", "--base", "main", "--term", "order.created"]);
    let terms = review["terms"].as_array().expect("terms");
    assert!(
        terms.contains(&json!("archived")),
        "deleted file, base side: {terms:?}"
    );
    assert!(
        terms.contains(&json!("active")),
        "renamed file, head side: {terms:?}"
    );
}

#[test]
fn typescript_declaration() {
    let fx = Fixture::event();
    let review = fx.call(&["review", "--base", "main", "--term", "order.created"]);
    assert!(
        review["terms"]
            .as_array()
            .expect("terms")
            .contains(&json!("emitOrder"))
    );
}

#[test]
fn terms_come_from_the_user_then_both_sides_of_the_diff_then_the_file_names() {
    let fx = Fixture::event();
    let review = fx.call(&["review", "--base", "main", "--term", "order.created"]);
    assert_eq!(
        review["terms"],
        json!([
            "order.created",
            "archived",
            "emitOrder",
            "active",
            "old name",
            "renamed",
            "service"
        ])
    );
    assert_eq!(review["coverage"]["omitted_terms"], 0);
    assert!(review["coverage"].get("long_terms_skipped").is_none());
}

#[test]
fn cross_language_event_env_and_symlink_skipped() {
    let fx = Fixture::event();
    let review = fx.call(&["review", "--base", "main", "--term", "order.created"]);
    assert_eq!(
        review["other_file_hits"]["items"],
        json!([["consumer.py", 2, "order.created"]])
    );
    assert_eq!(review["other_file_hits"]["total"], 1);
    assert_eq!(review["tests_or_docs"], json!({"total": 0, "items": []}));
    // The changed files are searched too: one hit per matching line.
    assert_eq!(
        review["changed_file_hits"],
        json!({"total": 3, "items": [
            ["renamed.py", 1, "active"],
            ["service.ts", 1, "emitOrder"],
            ["service.ts", 2, "order.created"],
        ]})
    );
    let coverage = &review["coverage"];
    assert_eq!(coverage["match_lines"], 4);
    assert_eq!(coverage["omitted_hits"], 0);
    assert_eq!(coverage["scanned"], 4);
    assert_eq!(coverage["bytes"], 171);
}

#[test]
fn hunks_are_listed_per_side_and_only_for_the_first_files() {
    let fx = Fixture::event();
    let review = fx.call(&["review", "--base", "main"]);
    assert_eq!(
        review["hunks_old_new"],
        json!({
            "old name.py": [[[1, 2]], []],
            "renamed.py": [[], [[1, 2]]],
            "service.ts": [[[2, 2]], [[2, 2]]],
        })
    );
    // Searching still covers every changed file; only the listing is cut to --limit.
    let limited = fx.call(&["review", "--base", "main", "--limit", "1"]);
    assert_eq!(
        limited["hunks_old_new"],
        json!({"old name.py": [[[1, 2]], []]})
    );
    assert_eq!(limited["terms"], review["terms"]);
}

#[test]
fn each_side_scans_the_changed_files_that_exist_on_it() {
    let fx = Fixture::event();
    let review = fx.call(&["review", "--base", "main"]);
    // Base: `old name.py` and `service.ts`. Head: `renamed.py` and `service.ts`.
    assert_eq!(review["before_scan"], json!({"bytes": 101, "scanned": 2}));
    assert_eq!(review["after_scan"], json!({"bytes": 100, "scanned": 2}));
}

#[test]
fn history_lists_the_commits_before_the_base() {
    let fx = Fixture::event();
    let review = fx.call(&["review", "--base", "main"]);
    let commits = review["prior_commits_for_changed_paths"]
        .as_array()
        .expect("list");
    assert_eq!(commits.len(), 1, "{commits:?}");
    // Nothing in the index touched test.py yet: the key is there and the list is empty.
    let staged = fx.call(&["review", "--staged"]);
    assert_eq!(staged["prior_commits_for_changed_paths"], json!([]));
}

#[test]
fn a_syntax_error_in_python_still_yields_the_declaration_name() {
    let fx = Fixture::event();
    let staged = fx.call(&["review", "--staged"]);
    assert_eq!(staged["terms"], json!(["malformed", "test"]));
    assert_eq!(staged["hunks_old_new"], json!({"test.py": [[], [[1, 1]]]}));
    assert_eq!(staged["before_scan"], json!({}));
    assert_eq!(staged["after_scan"]["scanned"], 1);
    assert_eq!(
        staged["changed_file_hits"],
        json!({"total": 1, "items": [["test.py", 1, "malformed"]]})
    );
    let worktree = fx.call(&["review", "--worktree"]);
    assert_eq!(worktree["terms"], json!(["fixed", "test"]));
    assert_eq!(
        worktree["hunks_old_new"],
        json!({"test.py": [[], [[1, 2]]]})
    );
}
