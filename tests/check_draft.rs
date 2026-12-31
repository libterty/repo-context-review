//! `check-draft`: the PR summary and the code review must have the posted shape that
//! references/writing.md defines before an agent posts them. The passing bodies are the example
//! in references/report.md, so the documented example and the check cannot drift apart.

// Tests spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

mod common;

use std::path::Path;
use std::process::Command;

use common::Fixture;
use repo_context_review::draft::{self, DraftKind};

const BIN: &str = env!("CARGO_BIN_EXE_repo-context-review");
const HEAD: &str = "3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3";
const OTHER: &str = "9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d";

/// The `markdown` blocks of the report example that start with `heading`.
fn example(heading: &str) -> String {
    let report =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("references/report.md"))
            .expect("read report.md");
    let mut body = None;
    let mut current: Option<Vec<&str>> = None;
    for line in report.lines() {
        match (&mut current, line) {
            (None, "````markdown") => current = Some(Vec::new()),
            (Some(lines), "````") => {
                if lines.first() == Some(&heading) {
                    body = Some(lines.join("\n") + "\n");
                    break;
                }
                current = None;
            }
            (Some(lines), _) => lines.push(line),
            (None, _) => {}
        }
    }
    body.unwrap_or_else(|| panic!("no example starting with {heading}"))
}

fn summary() -> String {
    example("### PR summary")
}

fn review() -> String {
    example("### Code review")
}

fn problems(text: &str, kind: DraftKind) -> Vec<String> {
    draft::check(text, kind, HEAD)
}

fn assert_one(text: &str, kind: DraftKind, needle: &str) {
    let found = problems(text, kind);
    assert!(
        found.iter().any(|p| p.contains(needle)),
        "expected a problem with {needle:?}, got {found:?}"
    );
}

fn replace_once(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from:?} must occur once");
    text.replacen(from, to, 1)
}

/// The example review without its one Medium finding: the shape of a review with no findings.
fn review_without_findings() -> String {
    let text = review();
    let start = text.find("#### 🟡 Medium").expect("group");
    let end = text.find("**Confidence Score").expect("score");
    let text = format!("{}{}", &text[..start], &text[end..]);
    let text = replace_once(&text, "`🟡 Medium (1)`", "`🟡 Medium (0)`");
    replace_once(
        &text,
        "1 file, 1 inline comment",
        "1 file, 0 inline comments",
    )
}

#[test]
fn the_documented_example_passes() {
    assert_eq!(
        problems(&summary(), DraftKind::Summary),
        Vec::<String>::new()
    );
    assert_eq!(problems(&review(), DraftKind::Review), Vec::<String>::new());
}

// The hidden marker that finds the posted entry on the PR again ends every body.

fn marker(kind: &str, sha: &str) -> String {
    format!("<!-- repo-context-review {kind} sha={sha} -->")
}

/// The one problem a body without the right marker gets.
fn marker_problem(kind: &str) -> Vec<String> {
    vec![format!(
        "End the body with the marker line `{}`, so the next run finds this entry.",
        marker(kind, HEAD)
    )]
}

fn both_kinds() -> [(DraftKind, &'static str, String); 2] {
    [
        (DraftKind::Summary, "summary", summary()),
        (DraftKind::Review, "review", review()),
    ]
}

#[test]
fn the_documented_examples_end_with_their_marker() {
    for (kind, name, text) in both_kinds() {
        assert!(text.ends_with(&format!("\n\n{}\n", marker(name, HEAD))));
        assert_eq!(problems(&text, kind), Vec::<String>::new());
        let spaced = format!("{text}\n  \n");
        assert_eq!(problems(&spaced, kind), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn a_body_without_its_marker_fails() {
    for (kind, name, text) in both_kinds() {
        let text = replace_once(&text, &format!("\n\n{}\n", marker(name, HEAD)), "\n");
        assert_eq!(problems(&text, kind), marker_problem(name), "{name}");
    }
}

#[test]
fn a_marker_for_another_commit_fails() {
    for (kind, name, text) in both_kinds() {
        let text = replace_once(&text, &marker(name, HEAD), &marker(name, OTHER));
        assert_eq!(problems(&text, kind), marker_problem(name), "{name}");
        let short = replace_once(&text, &marker(name, OTHER), &marker(name, &HEAD[..7]));
        assert_eq!(problems(&short, kind), marker_problem(name), "{name}");
    }
}

#[test]
fn a_marker_for_the_other_kind_fails() {
    for (kind, name, text) in both_kinds() {
        let other = if name == "summary" {
            "review"
        } else {
            "summary"
        };
        let text = replace_once(&text, &marker(name, HEAD), &marker(other, HEAD));
        assert_eq!(problems(&text, kind), marker_problem(name), "{name}");
    }
}

#[test]
fn the_marker_must_be_the_last_line() {
    for (kind, name, text) in both_kinds() {
        let after = format!("{text}\nOne more line.\n");
        assert!(
            problems(&after, kind).contains(&marker_problem(name)[0]),
            "{name}"
        );
        let fenced = format!("{text}\n```text\n");
        assert!(
            problems(&fenced, kind).contains(&marker_problem(name)[0]),
            "{name}"
        );
    }
}

#[test]
fn cli_fails_a_body_without_its_marker() {
    let text = replace_once(&summary(), &marker("summary", HEAD), "");
    // `cli` names the temp file after the arguments, so these differ from other tests'.
    let (code, stdout, stderr) = cli(&["--head", HEAD, "--kind", "summary"], &text);
    assert_eq!((code, stdout.as_str()), (Some(1), ""));
    assert_eq!(stderr.trim_end(), marker_problem("summary")[0]);
}

#[test]
fn a_review_with_no_findings_passes() {
    assert_eq!(
        problems(&review_without_findings(), DraftKind::Review),
        Vec::<String>::new()
    );
}

#[test]
fn a_hand_written_comment_fails_both_kinds() {
    let text = "PR #69 review: no issues found, wait for CI.\n\nConfidence Score: 4/5\n";
    assert_one(text, DraftKind::Summary, "### PR summary");
    assert_one(text, DraftKind::Review, "### Code review");
    assert!(problems(text, DraftKind::Review).len() > 3);
}

#[test]
fn each_body_is_checked_as_its_own_kind() {
    assert_one(&review(), DraftKind::Summary, "### PR summary");
    assert_one(&summary(), DraftKind::Review, "### Code review");
}

#[test]
fn summary_needs_its_labels() {
    let text = replace_once(
        &summary(),
        "`✨ Enhancement` `🕐 <10 Minutes`",
        "`✨ Enhancement`",
    );
    assert_one(&text, DraftKind::Summary, "review-time label");
    let text = replace_once(
        &summary(),
        "`✨ Enhancement` `🕐 <10 Minutes`",
        "`🕐 <10 Minutes`",
    );
    assert_one(&text, DraftKind::Summary, "change-type label");
    let text = replace_once(&summary(), "`✨ Enhancement`", "`✨ Feature`");
    assert_one(&text, DraftKind::Summary, "✨ Feature");
}

#[test]
fn summary_sections_come_in_order() {
    let text = replace_once(
        &summary(),
        "<summary>Description</summary>",
        "<summary>Overview</summary>",
    );
    assert_one(&text, DraftKind::Summary, "Overview");
    let text = summary();
    let start = text.find("<details>\n<summary>Merge Risk").expect("risk");
    let end = text
        .find("<details>\n<summary>High-Level")
        .expect("assessment");
    let without_risk = format!("{}{}", &text[..start], &text[end..]);
    assert_one(&without_risk, DraftKind::Summary, "Merge Risk");
}

#[test]
fn high_level_assessment_is_optional() {
    let text = summary();
    let start = text
        .find("<details>\n<summary>High-Level")
        .expect("assessment");
    let end = text
        .find("<details>\n<summary>Files changed")
        .expect("files");
    let text = format!("{}{}", &text[..start], &text[end..]);
    assert_eq!(problems(&text, DraftKind::Summary), Vec::<String>::new());
}

#[test]
fn merge_risk_has_three_rated_dimensions() {
    let text = replace_once(&summary(), "Potential damage", "Damage");
    assert_one(&text, DraftKind::Summary, "Potential damage");
    let text = replace_once(
        &summary(),
        "Blast radius <code>🟡 Medium</code>",
        "Blast radius <code>Medium</code>",
    );
    assert_one(&text, DraftKind::Summary, "level");
}

#[test]
fn assessed_and_reviewed_commits_must_be_the_head() {
    let text = summary().replace(&format!("commit/{HEAD}"), &format!("commit/{OTHER}"));
    assert_one(&text, DraftKind::Summary, "Assessed commit");
    let text = review().replace(&format!("commit/{HEAD}"), &format!("commit/{OTHER}"));
    assert_one(&text, DraftKind::Review, "Reviewed commit");
}

#[test]
fn files_changed_states_the_counts() {
    let text = replace_once(
        &summary(),
        "Files changed (1) <code>+1 / -1</code>",
        "Files changed",
    );
    assert_one(&text, DraftKind::Summary, "Files changed");
}

#[test]
fn severity_counts_match_the_findings() {
    let text = replace_once(&review(), "`🟡 Medium (1)`", "`🟡 Medium (2)`");
    assert_one(&text, DraftKind::Review, "Medium");
    let text = replace_once(&review(), "`🔴 High (0)` ", "");
    assert_one(&text, DraftKind::Review, "severity counts");
}

#[test]
fn a_finding_needs_a_category_and_a_complete_fix_prompt() {
    let text = replace_once(&review(), " <code>Correctness</code>", "");
    assert_one(&text, DraftKind::Review, "category");
    let text = replace_once(
        &review(),
        "<summary>Fix prompt</summary>",
        "<summary>Fix</summary>",
    );
    assert_one(&text, DraftKind::Review, "Fix prompt");
    let text = replace_once(&review(), "\nRecommended fix\n", "\nFix\n");
    assert_one(&text, DraftKind::Review, "Recommended fix");
}

#[test]
fn review_needs_a_score_and_a_diagram() {
    let text = replace_once(
        &review(),
        "**Confidence Score: 2/5**",
        "**Confidence: 2/5**",
    );
    assert_one(&text, DraftKind::Review, "Confidence Score");
    let text = replace_once(&review(), "```mermaid", "```text");
    assert_one(&text, DraftKind::Review, "mermaid");
    let text = replace_once(&review(), "<details open>", "<details>");
    assert_one(&text, DraftKind::Review, "<details open>");
}

/// The review without findings, with `score` as its whole score line.
fn no_findings_scored(score: &str) -> String {
    let text = review_without_findings();
    let line = text
        .lines()
        .find(|l| l.starts_with("**Confidence Score"))
        .expect("score line")
        .to_owned();
    replace_once(&text, &line, score)
}

#[test]
fn no_findings_below_five_names_what_capped_it() {
    let text = no_findings_scored("**Confidence Score: 4/5**");
    assert_one(&text, DraftKind::Review, "names the gap or merge check");
    let text = no_findings_scored("**Confidence Score: 4/5**:   ");
    assert_one(&text, DraftKind::Review, "names the gap or merge check");
    let text = no_findings_scored("**Confidence Score: 4/5**：");
    assert_one(&text, DraftKind::Review, "names the gap or merge check");
    let text = no_findings_scored(
        "**Confidence Score: 4/5**：共同祖先之後，base branch 也改了同一批檔案。",
    );
    assert_eq!(problems(&text, DraftKind::Review), Vec::<String>::new());
    for score in [
        "**Confidence Score: 4/5**: the base branch changed the same files since the merge base.",
        "**Confidence Score: 5/5**",
        "**Confidence Score: 5/5**: no findings.",
    ] {
        assert_eq!(
            problems(&no_findings_scored(score), DraftKind::Review),
            Vec::<String>::new(),
            "{score}"
        );
    }
}

#[test]
fn pending_ci_shows_in_the_score_line() {
    let text = no_findings_scored(
        "**Confidence Score: 4/5 (5/5 once CI passes)**: CI on the reviewed commit is still running.",
    );
    assert_eq!(problems(&text, DraftKind::Review), Vec::<String>::new());
    let text = no_findings_scored("**Confidence Score: 4/5 (5/5 once CI passes)**");
    assert_one(&text, DraftKind::Review, "names the gap or merge check");
    let text = no_findings_scored(
        "**Confidence Score: 3/5 (5/5 once CI passes)**: CI on the reviewed commit is still running.",
    );
    assert_one(&text, DraftKind::Review, "(5/5 once CI passes)");
    let text = replace_once(
        &review(),
        "**Confidence Score: 2/5**",
        "**Confidence Score: 4/5 (5/5 once CI passes)**",
    );
    assert_one(&text, DraftKind::Review, "(5/5 once CI passes)");
}

#[test]
fn a_review_may_say_why_it_has_no_diagram() {
    let text = review();
    let start = text.find("<details open>").expect("diagram");
    let end = text.find("Changed lines link").expect("links");
    let text = format!(
        "{}No diagram: the change is too small to draw.\n\n{}",
        &text[..start],
        &text[end..]
    );
    assert_eq!(problems(&text, DraftKind::Review), Vec::<String>::new());
}

#[test]
fn details_must_balance_and_render() {
    let text = replace_once(
        &summary(),
        "</details>\n\n<details>\n<summary>Merge Risk",
        "<details>\n<summary>Merge Risk",
    );
    assert_one(&text, DraftKind::Summary, "never closed");
    let text = replace_once(
        &summary(),
        "<summary>Description</summary>\n\n",
        "<summary>Description</summary>\n",
    );
    assert_one(&text, DraftKind::Summary, "blank line");
}

#[test]
fn links_are_pinned_to_full_commits() {
    let text = summary().replacen(
        &format!("blob/{OTHER}/checkout.py"),
        "blob/main/checkout.py",
        1,
    );
    assert_one(&text, DraftKind::Summary, "main");
    let text = summary().replacen(
        &format!("blob/{OTHER}/checkout.py"),
        "blob/9e8d7c6/checkout.py",
        1,
    );
    assert_one(&text, DraftKind::Summary, "9e8d7c6");
}

#[test]
fn requester_only_lines_and_unsafe_markup_are_refused() {
    let text = replace_once(
        &review(),
        "Correctness</code></summary>",
        "Correctness</code> P1</summary>",
    );
    assert_one(&text, DraftKind::Review, "P1");
    let text = format!("{}\nCoverage: 1 file read.\n", summary());
    assert_one(&text, DraftKind::Summary, "Coverage");
    let text = replace_once(
        &summary(),
        "No tests change.",
        "No tests change; call_candidates_hop_1 has one edge.",
    );
    assert_one(&text, DraftKind::Summary, "call_candidates_hop_1");
    let text = replace_once(
        &summary(),
        "No tests change.",
        "No tests change <img src=x>.",
    );
    assert_one(&text, DraftKind::Summary, "<img>");
    let text = replace_once(
        &summary(),
        "No tests change.",
        "No tests change \u{2014} none.",
    );
    assert_one(&text, DraftKind::Summary, "em dash");
}

#[test]
fn inline_code_and_fences_are_not_markup() {
    let text = replace_once(
        &summary(),
        "No tests change.",
        "No tests change for `List<Item>`.",
    );
    assert_eq!(problems(&text, DraftKind::Summary), Vec::<String>::new());
}

#[test]
fn a_body_over_the_github_limit_fails() {
    let text = format!("{}\n{}\n", summary(), "x".repeat(draft::MAX_CHARS));
    assert_one(&text, DraftKind::Summary, "65,536");
}

// The command line: exit 0 and no output on a pass, 1 with the problems on stderr, 2 on usage.

fn cli(args: &[&str], body: &str) -> (Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!("rcr-check-draft-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join(format!("{}.md", args.join("-").replace('/', "_")));
    std::fs::write(&file, body).expect("write draft");
    let out = Command::new(BIN)
        .arg("check-draft")
        .args(args)
        .arg(&file)
        .output()
        .expect("run");
    let _ = std::fs::remove_file(&file);
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn cli_passes_quietly_and_fails_with_problems() {
    let (code, stdout, stderr) = cli(&["--kind", "summary", "--head", HEAD], &summary());
    assert_eq!((code, stdout.as_str(), stderr.as_str()), (Some(0), "", ""));
    let (code, stdout, stderr) = cli(&["--kind", "review", "--head", OTHER], &review());
    assert_eq!((code, stdout.as_str()), (Some(1), ""));
    assert!(stderr.contains("Reviewed commit"), "{stderr}");
}

#[test]
fn cli_usage_errors_exit_2() {
    for args in [
        vec!["--head", HEAD],
        vec!["--kind", "summary"],
        vec!["--kind", "summary", "--head", "3f1c9a7"],
        vec!["--kind", "summary", "--head", "main"],
        vec!["--kind", "summary", "--head", ""],
        vec!["--kind", "summary", "--head", HEAD, "--staged"],
    ] {
        let (code, stdout, _) = cli(&args, &summary());
        assert_eq!((code, stdout.as_str()), (Some(2), ""), "{args:?}");
    }
    let out = Command::new(BIN)
        .args(["map", "--kind", "summary"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2));
}

// Review findings on the first version of the check.

#[test]
fn commit_links_must_point_at_github() {
    let text = summary().replace(
        &format!("https://github.com/example-org/shop/commit/{HEAD}"),
        &format!("https://evil.example/x/commit/{HEAD}"),
    );
    assert_one(&text, DraftKind::Summary, "Assessed commit");
    let text = review().replace(
        &format!("https://github.com/example-org/shop/commit/{HEAD}"),
        &format!("https://evil.example/x/commit/{HEAD}"),
    );
    assert_one(&text, DraftKind::Review, "Reviewed commit");
}

#[test]
fn score_range_and_fix_prompt_fence_are_checked() {
    let text = replace_once(
        &review(),
        "**Confidence Score: 2/5**",
        "**Confidence Score: 6/5**",
    );
    assert_one(&text, DraftKind::Review, "Confidence Score");
    let text = replace_once(&review(), "```text\nIssue", "Issue");
    assert_one(&text, DraftKind::Review, "`Issue`");
}

#[test]
fn summary_sections_need_content() {
    let text = replace_once(
        &summary(),
        "- `payable_cents()` divides the sum of the order lines by 100 and rounds to two places, so `[125, 75]` returns `2.0` instead of `200`.\n- The function keeps its name. Its caller in checkout is unchanged and still sends the result to the gateway as `amount_cents`.\n- No tests change.\n",
        "",
    );
    assert_one(&text, DraftKind::Summary, "Description");
    let text = replace_once(&summary(), " <code>💥 1 caller</code>", "");
    assert_one(&text, DraftKind::Summary, "💥");
    let start = summary()
        .find("<details>\n<summary>✨ Enhancement (1)")
        .expect("group");
    let end = summary().rfind("</details>\n\n</details>").expect("end");
    let text = format!(
        "{}{}",
        &summary()[..start],
        &summary()[end + "</details>\n\n".len()..]
    );
    assert_one(&text, DraftKind::Summary, "Files changed");
}

#[test]
fn fix_prompt_parts_need_text() {
    let text = replace_once(
        &review(),
        "Recommended fix\nMake payable_cents() return the integer sum in cents again. If a value in units is needed,\nadd a separate function and keep checkout on cents. Add a test at the gateway call that\namount_cents is 200 and an int for [125, 75].\n",
        "Recommended fix\n",
    );
    assert_one(&text, DraftKind::Review, "Recommended fix");
    let text = replace_once(&review(), "- billing.py[7]\n- checkout.py[41]\n", "");
    assert_one(&text, DraftKind::Review, "Focus lines");
}

#[test]
fn only_the_diagram_opens_by_default() {
    let text = replace_once(
        &summary(),
        "<details>\n<summary>Description",
        "<details open>\n<summary>Description",
    );
    assert_one(&text, DraftKind::Summary, "collapsed");
    let text = replace_once(
        &review(),
        "<details>\n<summary>Fix prompt",
        "<details open>\n<summary>Fix prompt",
    );
    assert_one(&text, DraftKind::Review, "collapsed");
}

#[test]
fn an_unclosed_fence_fails() {
    let text = replace_once(
        &review(),
        "Changed lines link",
        "```text\nChanged lines link",
    );
    assert_one(&text, DraftKind::Review, "never closed");
}

#[test]
fn indented_backticks_are_not_a_fence() {
    let text = replace_once(
        &summary(),
        "- No tests change.\n",
        "- No tests change.\n\n    ```\n<img src=x>\n    ```\n",
    );
    assert_one(&text, DraftKind::Summary, "<img>");
}

#[test]
fn summary_needs_its_purpose_line() {
    let text = replace_once(
        &summary(),
        "Return the amount from `payable_cents()` in currency units instead of cents.\n\n",
        "",
    );
    assert_one(&text, DraftKind::Summary, "purpose");
}

#[test]
fn code_fences_and_links_may_name_report_words() {
    let text = replace_once(
        &summary(),
        "No tests change.",
        "No tests change in `project_context.rs`.",
    );
    assert_eq!(problems(&text, DraftKind::Summary), Vec::<String>::new());
    let text = replace_once(
        &review(),
        "API[\"POST /checkout\"]",
        "P1[\"POST /checkout\"]",
    );
    assert_eq!(problems(&text, DraftKind::Review), Vec::<String>::new());
}

#[test]
fn the_assessed_commit_closes_merge_risk() {
    let footer = format!(
        "<sub>Assessed commit [3f1c9a7](https://github.com/example-org/shop/commit/{HEAD})</sub>\n\n"
    );
    let text = replace_once(&summary(), &footer, "");
    let text = replace_once(
        &text,
        "<details>\n<summary>Blast radius",
        &format!("{footer}<details>\n<summary>Blast radius"),
    );
    assert_one(&text, DraftKind::Summary, "Assessed commit");
}

#[test]
fn cli_rejects_limit() {
    for limit in ["5", "24"] {
        let (code, _, _) = cli(
            &["--kind", "summary", "--head", HEAD, "--limit", limit],
            &summary(),
        );
        assert_eq!(code, Some(2), "--limit {limit}");
    }
}

// Backticked names the reviewed commit does not contain: warnings on stderr, never a failure.

/// Runs check-draft in `cwd` on `body`, written outside the repository, and returns the exit
/// code and stderr. Stdout is always empty.
fn cli_in(fx: &Fixture, cwd: &Path, kind: &str, head: &str, body: &str) -> (Option<i32>, String) {
    cli_with(fx, cwd, &["--kind", kind, "--head", head], body)
}

/// Runs check-draft in `cwd` with `args` on `body`, written outside the repository.
fn cli_with(fx: &Fixture, cwd: &Path, args: &[&str], body: &str) -> (Option<i32>, String) {
    let file = fx.tempdir().join("draft.md");
    std::fs::write(&file, body).expect("write draft");
    let file = file.to_str().expect("utf8 path");
    let mut all = vec!["check-draft"];
    all.extend_from_slice(args);
    all.push(file);
    let out = fx.run_in(cwd, &all);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The payment fixture plus the other names the summary example mentions, committed alone so
/// `notes.md` stays staged and is not at HEAD.
fn reviewed_repo() -> Fixture {
    let fx = Fixture::payment();
    fx.write(
        "orders/billing.py",
        "def place_order(items):\n    return items\n",
    );
    fx.git(&["add", "orders/billing.py"]);
    fx.git(&["commit", "-qm", "Add billing", "--", "orders/billing.py"]);
    fx
}

/// The summary example for the payment fixture's HEAD, with `description` as its last bullet.
fn payment_summary(fx: &Fixture, description: &str) -> (String, String) {
    let head = fx.rev("HEAD");
    let text = summary()
        .replace(HEAD, &head)
        .replace(&HEAD[..7], &head[..7]);
    (head, replace_once(&text, "No tests change.", description))
}

#[test]
fn names_found_at_the_head_commit_give_no_warning() {
    let fx = reviewed_repo();
    let (head, text) = payment_summary(
        &fx,
        "No tests change in `tests/test_order.py:1`, `orders/` or `analytics/report.py`.",
    );
    assert_eq!(
        cli_in(&fx, &fx.repo, "summary", &head, &text),
        (Some(0), String::new())
    );
}

#[test]
fn an_unknown_name_warns_and_still_passes() {
    let fx = reviewed_repo();
    let (head, text) = payment_summary(
        &fx,
        "No tests change for `payable_total()`, `orders/refunds.py`, `notes.md` or `--head`.",
    );
    let short = &head[..7];
    assert_eq!(
        cli_in(&fx, &fx.repo, "summary", &head, &text),
        (
            Some(0),
            format!(
                "Warning: not found at {short}: `payable_total`\n\
                 Warning: not found at {short}: `orders/refunds.py`\n\
                 Warning: not found at {short}: `notes.md`\n"
            )
        )
    );
}

#[test]
fn fix_prompt_names_are_not_looked_up() {
    let fx = reviewed_repo();
    let head = fx.rev("HEAD");
    let text = "### Code review\n\n<details>\n<summary>Fix prompt</summary>\n\n\
                Add `refund_cents()` next to `payable_cents`.\n\n</details>\n\n\
                See `missing_helper`.\n";
    let (code, stderr) = cli_in(&fx, &fx.repo, "review", &head, text);
    assert_eq!(code, Some(1));
    assert!(stderr.contains("`missing_helper`"), "{stderr}");
    assert!(!stderr.contains("refund_cents"), "{stderr}");
}

#[test]
fn layout_problems_still_exit_1_and_come_before_the_warnings() {
    let fx = reviewed_repo();
    let (head, text) = payment_summary(&fx, "No tests change \u{2014} `missing_helper`.");
    let (code, stderr) = cli_in(&fx, &fx.repo, "summary", &head, &text);
    assert_eq!(code, Some(1));
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].contains("em dash"), "{stderr}");
    assert_eq!(
        lines[1],
        format!("Warning: not found at {}: `missing_helper`", &head[..7])
    );
}

#[test]
fn no_lookup_outside_a_repository_or_for_a_head_that_is_not_there() {
    let text = replace_once(
        &summary(),
        "No tests change.",
        "No tests change for `missing_helper`.",
    );
    let plain = Fixture::plain("dir");
    assert_eq!(
        cli_in(&plain, &plain.repo, "summary", HEAD, &text),
        (Some(0), String::new())
    );
    let fx = reviewed_repo();
    assert_eq!(
        cli_in(&fx, &fx.repo, "summary", HEAD, &text),
        (Some(0), String::new())
    );
}

#[test]
fn a_lowercase_rust_path_is_looked_up() {
    let fx = reviewed_repo();
    let (head, text) = payment_summary(
        &fx,
        "No tests change for `draft::rnu` or `pricing::payable_cents`.",
    );
    assert_eq!(
        cli_in(&fx, &fx.repo, "summary", &head, &text),
        (
            Some(0),
            format!("Warning: not found at {}: `draft::rnu`\n", &head[..7])
        )
    );
}

/// `reviewed_repo` plus a head commit that deletes the ADR and renames `test_empty`, and the
/// base and head SHAs.
fn removing_repo() -> (Fixture, String, String) {
    let fx = reviewed_repo();
    let base = fx.rev("HEAD");
    fx.git(&["rm", "-q", "docs/adr/004-payment.md"]);
    fx.write(
        "tests/test_order.py",
        "from orders.pricing import payable_cents\n\n\
         def test_no_items():\n    assert payable_cents([]) == 0\n",
    );
    fx.git(&["add", "tests/test_order.py"]);
    let paths = ["docs/adr/004-payment.md", "tests/test_order.py"];
    fx.git(&[&["commit", "-qm", "Drop the ADR", "--"][..], &paths[..]].concat());
    let head = fx.rev("HEAD");
    (fx, base, head)
}

const REMOVED: &str =
    "No tests change for `test_empty()`, `docs/adr/004-payment.md` or `missing_helper`.";

fn removed_summary(head: &str) -> String {
    let text = summary()
        .replace(HEAD, head)
        .replace(&HEAD[..7], &head[..7]);
    replace_once(&text, "No tests change.", REMOVED)
}

#[test]
fn names_removed_since_the_base_give_no_warning_with_base() {
    let (fx, base, head) = removing_repo();
    let text = removed_summary(&head);
    let args = ["--kind", "summary", "--head", &head, "--base", &base];
    assert_eq!(
        cli_with(&fx, &fx.repo, &args, &text),
        (
            Some(0),
            format!(
                "Warning: not found at {} or {}: `missing_helper`\n",
                &head[..7],
                &base[..7]
            )
        )
    );
}

#[test]
fn without_base_removed_names_still_warn() {
    let (fx, _, head) = removing_repo();
    let text = removed_summary(&head);
    let (code, stderr) = cli_in(&fx, &fx.repo, "summary", &head, &text);
    assert_eq!(code, Some(0));
    let short = &head[..7];
    assert_eq!(
        stderr,
        format!(
            "Warning: not found at {short}: `test_empty`\n\
             Warning: not found at {short}: `docs/adr/004-payment.md`\n\
             Warning: not found at {short}: `missing_helper`\n"
        )
    );
}

#[test]
fn a_base_that_is_not_a_commit_here_is_skipped() {
    let (fx, _, head) = removing_repo();
    let text = removed_summary(&head);
    let args = ["--kind", "summary", "--head", &head, "--base", OTHER];
    let (code, stderr) = cli_with(&fx, &fx.repo, &args, &text);
    assert_eq!(code, Some(0));
    assert_eq!(stderr.lines().count(), 3, "{stderr}");
    assert!(stderr.contains(&format!("not found at {}: `test_empty`", &head[..7])));
}

#[test]
fn cli_base_needs_a_full_sha() {
    let (fx, _, head) = removing_repo();
    let text = removed_summary(&head);
    // An explicit empty `--base`, such as an unset `$BASE`, is an error, not "no --base".
    for base in ["main", "abc1234", "HEAD~1", ""] {
        let args = ["--kind", "summary", "--head", &head, "--base", base];
        let (code, stderr) = cli_with(&fx, &fx.repo, &args, &text);
        assert_eq!(code, Some(2), "--base {base:?}: {stderr}");
        let message = "check-draft --base needs the full SHA of a commit.";
        assert!(stderr.contains(message), "{stderr}");
    }
}

// The name check reads the repository as the other draft checks do: real objects, none of the
// caller's Git environment.

/// Runs check-draft in the repository with `env` added and returns the exit code and stderr.
fn cli_env(fx: &Fixture, head: &str, body: &str, env: (&str, &Path)) -> (Option<i32>, String) {
    let file = fx.tempdir().join("draft.md");
    std::fs::write(&file, body).expect("write draft");
    let mut cmd = Command::new(BIN);
    cmd.args(["check-draft", "--kind", "summary", "--head", head])
        .arg(&file)
        .current_dir(&fx.repo);
    fx.configure(&mut cmd);
    cmd.env(env.0, env.1);
    let out = cmd.output().expect("spawn binary");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_replace_ref_cannot_hide_a_missing_name() {
    let fx = reviewed_repo();
    let (head, text) = payment_summary(&fx, "No tests change for `missing_helper`.");
    let expected = (
        Some(0),
        format!("Warning: not found at {}: `missing_helper`\n", &head[..7]),
    );
    fx.git(&["checkout", "-q", "-b", "fake"]);
    fx.write("orders/fake.py", "def missing_helper():\n    pass\n");
    fx.commit("Fake");
    let fake = fx.rev("HEAD");
    fx.git(&["checkout", "-q", "-"]);
    // `git replace` makes the head look like the fake commit to a plain Git call.
    fx.git(&["replace", &head, &fake]);
    assert_eq!(cli_in(&fx, &fx.repo, "summary", &head, &text), expected);
}

#[test]
fn an_inherited_git_dir_or_object_directory_does_not_skip_the_lookup() {
    let fx = reviewed_repo();
    let (head, text) = payment_summary(&fx, "No tests change for `missing_helper`.");
    let expected = (
        Some(0),
        format!("Warning: not found at {}: `missing_helper`\n", &head[..7]),
    );
    // Another repository, which lacks the head commit.
    let other = fx.tempdir().join("other");
    let mut init = Command::new("git");
    init.args(["init", "-q"]).arg(&other);
    fx.configure(&mut init);
    assert!(init.status().expect("spawn git").success());
    let git_dir = other.join(".git");
    let objects = git_dir.join("objects");
    for env in [
        ("GIT_DIR", git_dir.as_path()),
        ("GIT_OBJECT_DIRECTORY", &objects),
    ] {
        assert_eq!(cli_env(&fx, &head, &text, env), expected, "{}", env.0);
    }
}
