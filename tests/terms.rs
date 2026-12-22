//! Term inference and the text search, end to end: long inferred terms, the 32-term limit, line
//! numbers that agree with `git grep -n`, the 3000-hit cap, the scan order and the file budget.

mod common;

use common::Fixture;
use serde_json::{Value, json};

fn hits(report: &Value, key: &str) -> Vec<(String, u64, String)> {
    report[key]["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|hit| {
            (
                hit[0].as_str().expect("path").to_owned(),
                hit[1].as_u64().expect("line"),
                hit[2].as_str().expect("match").to_owned(),
            )
        })
        .collect()
}

fn paths_of(found: &[(String, u64, String)]) -> Vec<&str> {
    found.iter().map(|(path, _, _)| path.as_str()).collect()
}

/// `base` holds one small SQL file; the head commit adds a declaration whose name has
/// `identifier_chars` characters and a file whose stem has `stem_chars` characters.
fn long_names(identifier_chars: usize, stem_chars: usize, same_text: bool) -> Fixture {
    let fx = Fixture::init("repo");
    fx.write("schema.sql", "SELECT 1;\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    let identifier = "q".repeat(identifier_chars);
    fx.write(
        "schema.sql",
        &format!("SELECT 1;\nCREATE TABLE {identifier} (id int);\n"),
    );
    let stem = if same_text {
        identifier.clone()
    } else {
        "s".repeat(stem_chars)
    };
    // Only in the index: a 205-character name could exceed MAX_PATH in a Windows temp directory.
    fx.git(&["add", "schema.sql"]);
    fx.stage_raw("100644", format!("{stem}.txt").as_bytes(), b"hello\n");
    fx.commit_index("Add long names");
    fx
}

#[test]
fn inferred_terms_over_200_characters_are_skipped_not_fatal() {
    let fx = long_names(201, 201, false);
    let report = fx.call(&["review", "--base", "main"]);
    assert_eq!(report["terms"], json!(["schema"]));
    assert_eq!(report["coverage"]["long_terms_skipped"], 2);
    assert_eq!(report["coverage"]["omitted_terms"], 0);
}

#[test]
fn a_long_term_that_is_both_a_name_and_a_stem_counts_once() {
    let fx = long_names(201, 0, true);
    let report = fx.call(&["review", "--base", "main"]);
    assert_eq!(report["coverage"]["long_terms_skipped"], 1);
}

#[test]
fn terms_of_exactly_200_characters_are_kept() {
    let fx = long_names(200, 200, false);
    let report = fx.call(&["review", "--base", "main"]);
    let terms = report["terms"].as_array().expect("terms");
    assert_eq!(terms.len(), 3, "{terms:?}");
    assert!(terms.contains(&json!("q".repeat(200))));
    assert!(terms.contains(&json!("s".repeat(200))));
    assert!(report["coverage"].get("long_terms_skipped").is_none());
}

#[test]
fn a_user_term_over_200_characters_still_fails_at_the_command_line() {
    let fx = long_names(5, 5, false);
    let long = "a".repeat(201);
    let failed = fx.call_fail(&["review", "--base", "main", "--term", &long]);
    assert_eq!(failed.code, Some(2), "{}", failed.stderr);
}

#[test]
fn skipped_long_terms_leave_all_32_slots_to_the_others() {
    let fx = Fixture::init("repo");
    fx.write("names.ts", "export const base = 1\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    let mut text = String::from("export const base = 1\n");
    for index in 0..5 {
        text.push_str(&format!("const L{index}{} = 1\n", "x".repeat(200)));
    }
    for index in 0..33 {
        text.push_str(&format!("const v{index} = 1\n"));
    }
    fx.write("names.ts", &text);
    fx.commit("Many names");
    let report = fx.call(&["review", "--base", "main"]);
    assert_eq!(report["terms"].as_array().expect("terms").len(), 32);
    assert_eq!(report["coverage"]["long_terms_skipped"], 5);
    // `base`, 33 names and the stem `names` make 35 usable terms.
    assert_eq!(report["coverage"]["omitted_terms"], 3);
}

#[test]
fn more_than_32_terms_keep_the_first_32_and_count_the_rest() {
    let fx = Fixture::init("repo");
    fx.write("names.ts", "export const base = 1\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    let mut text = String::from("export const base = 1\n");
    for index in 0..40 {
        text.push_str(&format!("const v{index} = 1\n"));
    }
    fx.write("names.ts", &text);
    fx.commit("Many names");
    let report = fx.call(&["review", "--base", "main", "--term", "extra"]);
    let terms = report["terms"].as_array().expect("terms");
    assert_eq!(terms.len(), 32);
    assert_eq!(terms[0], "extra");
    // The declaration above the first added line comes before the added ones.
    assert_eq!(terms[1], "base");
    assert_eq!(terms[2], "v0");
    assert_eq!(terms[31], "v29");
    // `extra`, `base`, 40 names and the stem: 43 terms, 11 left out.
    assert_eq!(report["coverage"]["omitted_terms"], 11);
    assert!(report["coverage"].get("long_terms_skipped").is_none());
}

#[test]
fn line_numbers_agree_with_git_grep_whatever_separators_the_file_holds() {
    let fx = Fixture::init("repo");
    // Python's splitlines() would also break at each of these characters.
    let separators = [
        "\u{c}", "\u{1c}", "\u{1d}", "\u{1e}", "\u{b}", "\u{85}", "\u{2028}", "\u{2029}", "\r",
    ];
    let mut text = String::new();
    for (index, separator) in separators.iter().enumerate() {
        text.push_str(&format!("line{index} {separator} needle\n"));
    }
    text.push_str("plain needle\nwithout\ncrlf needle\r\nlast needle");
    fx.write("weird.txt", &text);
    fx.commit("Odd separators");
    let grep = fx.git(&["grep", "-n", "--no-color", "needle", "--", "weird.txt"]);
    let expected: Vec<u64> = grep
        .split('\n')
        .filter_map(|row| {
            row.strip_prefix("weird.txt:")?
                .split(':')
                .next()?
                .parse()
                .ok()
        })
        .collect();
    assert_eq!(expected, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13]);
    let report = fx.call(&["trace", "needle", "--limit", "200"]);
    let got: Vec<u64> = hits(&report, "other_file_hits")
        .iter()
        .map(|(_, line, _)| *line)
        .collect();
    assert_eq!(got, expected);
    assert_eq!(report["coverage"]["match_lines"], expected.len());
}

#[test]
fn a_file_without_a_final_newline_and_an_empty_file_are_read() {
    let fx = Fixture::init("repo");
    fx.write("a.txt", "needle");
    fx.write("empty.txt", "");
    fx.write("nl.txt", "\n\nneedle\n");
    fx.commit("Edges");
    let report = fx.call(&["trace", "needle"]);
    assert_eq!(
        hits(&report, "other_file_hits"),
        [
            ("a.txt".to_owned(), 1, "needle".to_owned()),
            ("nl.txt".to_owned(), 3, "needle".to_owned()),
        ]
    );
    assert_eq!(report["coverage"]["scanned"], 3);
}

#[test]
fn hits_are_capped_at_3000_and_each_line_counts_once() {
    let fx = Fixture::init("repo");
    for (lines, kept, omitted) in [(3000, 3000, 0), (3001, 3000, 1), (3500, 3000, 500)] {
        fx.write("big.txt", &"needle needle\n".repeat(lines));
        if lines == 3000 {
            fx.commit("Big");
        }
        let report = fx.call(&["trace", "needle", "--limit", "200"]);
        assert_eq!(report["other_file_hits"]["total"], kept, "{lines}");
        assert_eq!(report["coverage"]["match_lines"], lines, "{lines}");
        assert_eq!(report["coverage"]["omitted_hits"], omitted, "{lines}");
        let shown = hits(&report, "other_file_hits");
        assert_eq!(shown.len(), 200);
        assert_eq!(shown[0], ("big.txt".to_owned(), 1, "needle".to_owned()));
    }
}

#[test]
fn files_are_scanned_focus_first_then_by_closeness_to_the_change() {
    let fx = Fixture::init("repo");
    for path in [
        "src/changed.txt",
        "src/sibling.txt",
        "lib/a.txt",
        "other/b.txt",
        "tests/t.txt",
        "docs/d.md",
        "focus/z.txt",
    ] {
        fx.write(path, "needle\n");
    }
    fx.write("src/changed.txt", "before\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write("src/changed.txt", "needle after\n");
    fx.commit("Change");
    let report = fx.call(&[
        "review", "--base", "main", "--term", "needle", "--focus", "focus", "--limit", "50",
    ]);
    // Order: focus, changed files, files beside a changed one, tests and docs, the rest.
    let others = hits(&report, "other_file_hits");
    assert_eq!(
        paths_of(&others),
        [
            "focus/z.txt",
            "src/sibling.txt",
            "docs/d.md",
            "tests/t.txt",
            "lib/a.txt",
            "other/b.txt"
        ]
    );
    assert_eq!(
        paths_of(&hits(&report, "tests_or_docs")),
        ["docs/d.md", "tests/t.txt"]
    );
    assert_eq!(
        hits(&report, "changed_file_hits"),
        [("src/changed.txt".to_owned(), 1, "needle".to_owned())]
    );
}

#[test]
fn only_files_that_are_skipped_leave_no_terms_and_no_hits() {
    let fx = Fixture::init("repo");
    fx.write("Cargo.lock", "one\n");
    fx.write("readme.md", "needle\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write("Cargo.lock", "two\n");
    fx.commit("Change the lock file");
    let report = fx.call(&["review", "--base", "main"]);
    assert_eq!(report["coverage"]["changed_skipped"], 1);
    assert_eq!(report["hunks_old_new"], json!({}));
    assert_eq!(report["before_scan"], json!({}));
    assert_eq!(report["after_scan"], json!({}));
    assert_eq!(report["terms"], json!([]));
    for key in [
        "prior_commits_for_changed_paths",
        "other_file_hits",
        "tests_or_docs",
        "changed_file_hits",
    ] {
        assert!(report.get(key).is_none(), "{key}");
    }
}

#[test]
fn at_most_60_changed_files_are_read_and_the_rest_are_counted() {
    let fx = Fixture::init("repo");
    let names: Vec<String> = (0..65).map(|index| format!("f{index:03}.txt")).collect();
    fx.stage_many(&names, b"before\n");
    fx.commit_index("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.stage_many(&names, b"after\n");
    fx.commit_index("Change all");
    let report = fx.call(&["review", "--base", "main"]);
    assert_eq!(report["changed"]["total"], 65);
    assert_eq!(report["coverage"]["changed_skipped"], 5);
    // The listing is cut to --limit (24 by default), the work to 60 files.
    assert_eq!(report["hunks_old_new"].as_object().expect("map").len(), 24);
    assert_eq!(report["before_scan"]["scanned"], 60);
    assert_eq!(report["after_scan"]["scanned"], 60);
    assert_eq!(
        report["prior_commits_for_changed_paths"]
            .as_array()
            .expect("log")
            .len(),
        1
    );
    let wide = fx.call(&["review", "--base", "main", "--limit", "200"]);
    assert_eq!(wide["hunks_old_new"].as_object().expect("map").len(), 60);
}

#[test]
fn at_most_5000_files_are_searched() {
    let fx = Fixture::init("repo");
    let names: Vec<String> = (0..5001).map(|index| format!("f{index:04}.txt")).collect();
    fx.stage_many(&names, b"needle\n");
    fx.commit_index("Many small files");
    let report = fx.call(&["trace", "needle", "--head", "main", "--limit", "200"]);
    let coverage = &report["coverage"];
    assert_eq!(coverage["regular_files"], 5001);
    assert_eq!(coverage["file_budget_skips"], 1);
    assert_eq!(coverage["scanned"], 5000);
    assert_eq!(coverage["match_lines"], 5000);
    assert_eq!(coverage["omitted_hits"], 2000);
    assert_eq!(report["other_file_hits"]["total"], 3000);
    // The file that did not fit is the last one by path.
    fx.unstage_raw(b"f5000.txt");
    fx.commit_index("Drop one");
    let report = fx.call(&["trace", "needle", "--head", "main"]);
    assert_eq!(report["coverage"]["file_budget_skips"], 0);
    assert_eq!(report["coverage"]["scanned"], 5000);
}

// Windows file systems and Git for Windows cannot hold a name that is not UTF-8.
#[cfg(unix)]
#[test]
fn a_hit_in_a_path_that_is_not_utf8_shows_the_replacement_character() {
    let fx = Fixture::init("repo");
    fx.write("a.txt", "x\n");
    fx.commit("Base");
    fx.stage_raw("100644", b"\xff.py", b"needle\n");
    fx.commit_index("Odd name");
    let report = fx.call(&["trace", "needle", "--head", "main"]);
    assert_eq!(
        report["other_file_hits"]["items"],
        json!([["\u{fffd}.py", 1, "needle"]])
    );
    assert_eq!(report["coverage"]["non_utf8_paths"], 1);
}

// Windows file systems and Git for Windows cannot hold a name that is not UTF-8.
#[cfg(unix)]
#[test]
fn two_changed_paths_that_display_alike_share_one_hunks_entry() {
    let fx = Fixture::init("repo");
    fx.write("keep.txt", "x\n");
    for name in [&b"\xfe.py"[..], b"\xff.py"] {
        fx.stage_raw("100644", name, b"one\ntwo\nthree\n");
    }
    fx.commit_index("Base");
    fx.git(&["switch", "-qc", "topic"]);
    // `\xfe.py` sorts first and changes line 1; `\xff.py` changes line 3.
    fx.stage_raw("100644", b"\xfe.py", b"ONE\ntwo\nthree\n");
    fx.stage_raw("100644", b"\xff.py", b"one\ntwo\nTHREE\n");
    fx.commit_index("Change both");
    let out = fx.run(&["review", "--base", "main"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).expect("utf8");
    // serde_json would hide a repeated key, so count it in the text.
    assert_eq!(text.matches("\"\\ufffd.py\": [").count(), 1, "{text}");
    let report: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(
        report["hunks_old_new"],
        json!({"\u{fffd}.py": [[[1, 1]], [[1, 1]]]})
    );
    assert_eq!(report["coverage"]["hunks_name_collisions"], 1);
    // Both files were still read: the collision only affects the listing.
    assert_eq!(report["after_scan"]["scanned"], 2);
    // The counter appears only when something was dropped.
    let plain = Fixture::minimal();
    plain.write("README.md", "changed\n");
    plain.commit("Change");
    let report = plain.call(&["review", "--base", "HEAD~1"]);
    assert!(report["coverage"].get("hunks_name_collisions").is_none());
}
