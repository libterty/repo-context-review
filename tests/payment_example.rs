//! The smoke.py checks of the payment fixture that the term search owns: "history and ADR" and
//! "trace revision". The expected hits are what scripts/repo_context.py prints for the same
//! fixture (python3.13).

mod common;

use common::Fixture;
use serde_json::json;

#[test]
fn history_and_adr() {
    let fx = Fixture::payment();
    let review = fx.call(&["review", "--base", "main"]);
    let commits = review["prior_commits_for_changed_paths"]
        .as_array()
        .expect("list");
    assert_eq!(commits.len(), 1, "{commits:?}");
    let line = commits[0].as_str().expect("text");
    let (id, date) = line.split_once(' ').expect("`<id> <date>`");
    assert!(
        id.len() >= 7 && id.chars().all(|c| c.is_ascii_hexdigit()),
        "{line}"
    );
    assert_eq!(date.len(), 10, "{line}");
    assert!(
        date.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
        "{line}"
    );
    assert_eq!(review["documents"]["total"], 1);
    assert_eq!(
        review["hunks_old_new"],
        json!({"orders/pricing.py": [[[2, 2]], [[2, 2]]]})
    );
    // Only the base side lists the file's old version: 48 and 64 bytes.
    assert_eq!(review["before_scan"], json!({"bytes": 48, "scanned": 1}));
    assert_eq!(review["after_scan"], json!({"bytes": 64, "scanned": 1}));
}

#[test]
fn review_hits_follow_the_scan_order_and_the_file_name_stem() {
    let fx = Fixture::payment();
    let review = fx.call(&["review", "--base", "main"]);
    // `payable_cents` is the function the change is in, found through the syntax tree.
    assert_eq!(review["terms"], json!(["payable_cents", "pricing"]));
    // checkout.py shares a directory with the changed file, so it is scanned before tests/.
    assert_eq!(
        review["other_file_hits"],
        json!({"total": 5, "items": [
            ["orders/checkout.py", 1, "pricing"],
            ["tests/test_order.py", 1, "pricing"],
            ["tests/test_order.py", 4, "payable_cents"],
            ["analytics/report.py", 1, "payable_cents"],
            ["analytics/report.py", 5, "payable_cents"],
        ]})
    );
    assert_eq!(
        review["tests_or_docs"],
        json!({"total": 2, "items": [
            ["tests/test_order.py", 1, "pricing"],
            ["tests/test_order.py", 4, "payable_cents"],
        ]})
    );
    assert_eq!(
        review["changed_file_hits"],
        json!({"total": 1, "items": [["orders/pricing.py", 1, "payable_cents"]]})
    );
    let coverage = &review["coverage"];
    assert_eq!(coverage["changed_skipped"], 0);
    assert_eq!(coverage["omitted_terms"], 0);
    assert_eq!(coverage["file_budget_skips"], 0);
    assert_eq!(coverage["match_lines"], 6);
    assert_eq!(coverage["omitted_hits"], 0);
}

#[test]
fn trace_revision() {
    let fx = Fixture::payment();
    let trace = fx.call(&["trace", "payable_cents", "--head", "main"]);
    assert!(trace["other_file_hits"]["total"].as_u64().expect("total") > 0);
    assert_eq!(trace["terms"], json!(["payable_cents"]));
    // Tests and documents are scanned first, then the rest by path.
    assert_eq!(
        trace["other_file_hits"],
        json!({"total": 6, "items": [
            ["tests/test_order.py", 1, "payable_cents"],
            ["tests/test_order.py", 4, "payable_cents"],
            ["analytics/report.py", 1, "payable_cents"],
            ["analytics/report.py", 5, "payable_cents"],
            ["orders/checkout.py", 1, "payable_cents"],
            ["orders/pricing.py", 1, "payable_cents"],
        ]})
    );
    assert_eq!(
        trace["tests_or_docs"],
        json!({"total": 2, "items": [
            ["tests/test_order.py", 1, "payable_cents"],
            ["tests/test_order.py", 4, "payable_cents"],
        ]})
    );
    assert_eq!(trace["changed_file_hits"], json!({"total": 0, "items": []}));
    assert_eq!(
        trace["coverage"],
        json!({
            "regular_files": 6, "filtered": 0, "omitted_terms": 0, "file_budget_skips": 0,
            "bytes": 545, "scanned": 6, "match_lines": 6, "omitted_hits": 0,
        })
    );
    for key in [
        "hunks_old_new",
        "before_scan",
        "after_scan",
        "prior_commits_for_changed_paths",
    ] {
        assert!(trace.get(key).is_none(), "{key} belongs to review");
    }
}

#[test]
fn a_map_has_no_terms_and_no_hits() {
    let fx = Fixture::payment();
    let map = fx.call(&["map"]);
    assert_eq!(map["terms"], json!([]));
    assert_eq!(map["coverage"]["omitted_terms"], 0);
    for key in ["other_file_hits", "tests_or_docs", "changed_file_hits"] {
        assert!(map.get(key).is_none(), "{key} needs a term");
    }
    for counter in [
        "file_budget_skips",
        "match_lines",
        "omitted_hits",
        "scanned",
    ] {
        assert!(map["coverage"].get(counter).is_none(), "{counter}");
    }
}

#[test]
fn a_term_that_is_nowhere_has_empty_hit_lists_and_no_match_lines() {
    let fx = Fixture::payment();
    let trace = fx.call(&["trace", "no_such_symbol_anywhere", "--head", "main"]);
    for key in ["other_file_hits", "tests_or_docs", "changed_file_hits"] {
        assert_eq!(trace[key], json!({"total": 0, "items": []}), "{key}");
    }
    assert_eq!(trace["coverage"]["omitted_hits"], 0);
    assert!(trace["coverage"].get("match_lines").is_none());
}
