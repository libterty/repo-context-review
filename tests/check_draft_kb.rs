//! `check-draft --kb FILE`: with the saved output of `repo-context-review-kb`, a draft that
//! repeats or points at what the knowledge base returned fails. The drafts are the examples in
//! references/report.md; every knowledge base item here is synthetic.

// Tests spawn the built binary and write fixture files.
#![allow(clippy::disallowed_methods)]

mod common;
#[path = "common/draft_kb.rs"]
mod draft_kb;

use std::path::Path;

use draft_kb::*;
use serde_json::json;

// ---- the --kb file ----

#[test]
fn a_disabled_knowledge_base_checks_nothing() {
    let fx = plain();
    let draft = summary_with(&format!("{TICKET_EXCERPT} See {TICKET_LOCATOR}."));
    for kb in [
        json!({"enabled": false}),
        json!({"enabled": false, "reason": "config_rejected", "detail": "x"}),
    ] {
        assert_eq!(run_json(&fx, &kb, &draft), (Some(0), String::new()), "{kb}");
    }
}

#[test]
fn an_enabled_knowledge_base_with_nothing_returned_passes_the_example() {
    let fx = plain();
    for kb in [
        enabled(&[]),
        enabled(&[("internal", vec![]), ("outward", vec![])]),
    ] {
        assert_eq!(run_json(&fx, &kb, &summary()), (Some(0), String::new()));
    }
}

#[test]
fn a_kb_file_that_is_not_the_script_output_fails_closed() {
    let fx = plain();
    let big = format!(
        "{{\"enabled\": false, \"pad\": \"{}\"}}",
        "x".repeat(4 << 20)
    );
    let cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"not json".to_vec(),
        b"[]".to_vec(),
        b"{}".to_vec(),
        br#"{"enabled": "true"}"#.to_vec(),
        br#"{"enabled": true}"#.to_vec(),
        br#"{"enabled": true, "gaps": [], "results": {}}"#.to_vec(),
        br#"{"enabled": true, "gaps": [], "results": [{"use": "internal"}]}"#.to_vec(),
        br#"{"enabled": true, "gaps": [], "results": [{"use": "x", "result": {"items": []}}]}"#
            .to_vec(),
        br#"{"enabled": true, "gaps": [], "results": [{"use": "internal", "result": {"items": [{"locator": "https://a.invalid/x"}]}}]}"#
            .to_vec(),
        br#"{"enabled": true, "gaps": [], "results": [{"use": "internal", "result": {"items": [{"evidence_id": "ev-1"}]}}]}"#
            .to_vec(),
        big.into_bytes(),
    ];
    for kb in cases {
        let (code, stderr) = run(&fx, HEAD, &[], &kb, &summary());
        let shown = String::from_utf8_lossy(&kb[..kb.len().min(80)]).into_owned();
        assert_eq!(code, Some(1), "{shown}: {stderr}");
        assert!(
            stderr.starts_with("The --kb file is not the output of repo-context-review-kb: "),
            "{shown}: {stderr}"
        );
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
    }
}

#[test]
fn a_missing_kb_file_fails_closed() {
    let fx = plain();
    let draft = fx.tempdir().join("draft.md");
    std::fs::write(&draft, summary()).expect("write");
    let missing = fx.tempdir().join("missing.json");
    let out = fx.run(&[
        "check-draft",
        "--kind",
        "summary",
        "--head",
        HEAD,
        "--kb",
        missing.to_str().expect("utf8"),
        draft.to_str().expect("utf8"),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--kb"), "{stderr}");
}

#[test]
fn the_kb_file_may_come_from_standard_input_when_the_draft_is_a_file() {
    use std::io::Write as _;
    let fx = plain();
    let draft = fx.tempdir().join("draft.md");
    std::fs::write(&draft, summary_with(TICKET_EXCERPT)).expect("write");
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args([
        "check-draft",
        "--kind",
        "summary",
        "--head",
        HEAD,
        "--kb",
        "-",
    ])
    .arg(&draft)
    .current_dir(&fx.repo)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());
    fx.configure(&mut cmd);
    let mut child = cmd.spawn().expect("spawn");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"not json")
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("The --kb file is not the output"),
        "{stderr}"
    );
}

#[test]
fn without_kb_the_output_is_unchanged() {
    let fx = plain();
    let draft = fx.tempdir().join("draft.md");
    std::fs::write(&draft, summary_with(TICKET_EXCERPT)).expect("write");
    let out = fx.run(&[
        "check-draft",
        "--kind",
        "summary",
        "--head",
        HEAD,
        draft.to_str().expect("utf8"),
    ]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}

// ---- evidence IDs, locators, native IDs and gap codes ----

#[test]
fn an_evidence_id_fails_anywhere_even_in_code_or_a_comment() {
    let fx = plain();
    let id = evidence_id('1');
    let kb = enabled(&[("internal", vec![ticket_item()])]);
    for (text, needle) in [
        (format!("See {id}."), "See ev-"),
        (format!("Cites `{}`.", &id[..10]), "Cites"),
        (format!("No tests change.\n\n```text\n{id}\n```"), "```text"),
        (format!("No tests change. <!-- {id} -->"), "<!--"),
    ] {
        let draft = summary_with(&text);
        let mut no = line_of(&draft, needle);
        if needle == "```text" {
            no += 1;
        }
        let (code, stderr) = run_json(&fx, &kb, &draft);
        assert_eq!(code, Some(1), "{text}");
        // A comment is also refused as HTML; the evidence ID line is what this test is about.
        let named = format!(
            "line {no}: names knowledge base evidence ev-1111111…; evidence IDs stay in the report.\n"
        );
        assert!(stderr.ends_with(&named), "{text}: {stderr}");
    }
    // Code at the head is exempt from everything but its evidence ID.
    let kb = enabled(&[("internal", vec![code_item('2', HEAD, None)])]);
    let (code, stderr) = run_json(
        &fx,
        &kb,
        &summary_with(&format!("See {}.", evidence_id('2'))),
    );
    assert_eq!(code, Some(1));
    assert!(stderr.contains("ev-2222222…"), "{stderr}");
}

#[test]
fn a_link_to_an_internal_item_fails_however_it_is_written() {
    let fx = plain();
    let kb = enabled(&[("internal", vec![ticket_item()])]);
    for link in [
        format!("[the ticket]({TICKET_LOCATOR})"),
        format!("{TICKET_LOCATOR}/"),
        format!("{TICKET_LOCATOR}#comment-3"),
        format!("{TICKET_LOCATOR}?focus=1."),
        "<HTTPS://Tracker.Example.Invalid/browse/PAY-1234>".to_owned(),
    ] {
        let draft = summary_with(&format!("Agreed in {link}"));
        let no = line_of(&draft, "Agreed in");
        let (code, stderr) = run_json(&fx, &kb, &draft);
        assert_eq!(code, Some(1), "{link}");
        assert!(
            stderr.contains(&format!(
                "line {no}: links an internal knowledge base item; cite code public in this PR or leave it out."
            )),
            "{link}: {stderr}"
        );
    }
    let other = summary_with("See https://tracker.example.invalid/browse/PAY-12345.");
    assert_eq!(run_json(&fx, &kb, &other), (Some(0), String::new()));
}

#[test]
fn a_native_id_fails_as_a_whole_word_unless_short_or_numeric() {
    let fx = plain();
    let kb = enabled(&[("internal", vec![ticket_item()])]);
    for text in ["Agreed in PAY-1234.", "Agreed in `pay-1234`.", "(PAY-1234)"] {
        let draft = summary_with(text);
        let no = line_of(&draft, text);
        let (code, stderr) = run_json(&fx, &kb, &draft);
        assert_eq!(code, Some(1), "{text}");
        assert_eq!(
            stderr,
            format!(
                "line {no}: names an internal knowledge base item by its ID (ev-1111111…); cite code public in this PR or leave it out.\n"
            ),
            "{text}"
        );
        assert!(!stderr.contains("PAY-1234"));
    }
    for text in [
        "Agreed in PAY-12345.",
        "Agreed in XPAY-1234.",
        "No tests change.",
    ] {
        assert_eq!(
            run_json(&fx, &kb, &summary_with(text)),
            (Some(0), String::new()),
            "{text}"
        );
    }
    for native_id in ["42", "AB"] {
        let kb = enabled(&[(
            "internal",
            vec![item(
                '4',
                json!({"type": "issue", "native_id": native_id, "revision": "1"}),
                "https://tracker.example.invalid/browse/X-1",
                None,
            )],
        )]);
        let draft = summary_with(&format!("Line {native_id} keeps {native_id} cents."));
        assert_eq!(
            run_json(&fx, &kb, &draft),
            (Some(0), String::new()),
            "{native_id}"
        );
    }
}

/// Every gap code in src/kb and every code the transport script adds.
fn every_gap_code() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut codes = Vec::new();
    let pattern = regex::Regex::new(r#"code: "(kb_[a-z_]+)""#).expect("regex");
    for file in ["src/kb/check.rs", "src/kb/request.rs"] {
        let text = std::fs::read_to_string(root.join(file)).expect("read");
        codes.extend(pattern.captures_iter(&text).map(|c| c[1].to_owned()));
    }
    let script =
        std::fs::read_to_string(root.join("scripts/repo-context-review-kb")).expect("script");
    let refuse = regex::Regex::new(r"refuse (kb_[a-z_]+)").expect("regex");
    codes.extend(refuse.captures_iter(&script).map(|c| c[1].to_owned()));
    assert!(codes.len() >= 25, "{codes:?}");
    codes
}

#[test]
fn a_gap_code_in_prose_fails_and_in_inline_code_passes() {
    let fx = plain();
    let kb = enabled(&[]);
    for code in every_gap_code() {
        let draft = summary_with(&format!("The base was {code} here."));
        let no = line_of(&draft, "The base was");
        assert_eq!(
            run_json(&fx, &kb, &draft),
            (
                Some(1),
                format!("line {no}: {code} is a report detail, not for the author.\n")
            ),
            "{code}"
        );
        let quoted = summary_with(&format!("The base was `{code}` here."));
        assert_eq!(
            run_json(&fx, &kb, &quoted),
            (Some(0), String::new()),
            "{code}"
        );
    }
    // Only with --kb: the same draft passes without it, and with the client off.
    let draft = summary_with("The base was kb_not_synced here.");
    assert_eq!(
        run_json(&fx, &json!({"enabled": false}), &draft),
        (Some(0), String::new())
    );
}

// ---- copied text ----

#[test]
fn an_internal_ticket_quoted_in_the_description_fails_without_echoing_it() {
    let fx = plain();
    let draft = summary_with(&format!("> {TICKET_EXCERPT}"));
    let no = line_of(&draft, "Finance agreed");
    let (code, stderr) = run_json(&fx, &ticket_kb(), &draft);
    assert_eq!((code, stderr.clone()), (Some(1), copied(no, '1')));
    for word in ["Finance", "refunds", "approver", "PAY-1234", "tracker"] {
        assert!(
            !stderr.to_lowercase().contains(&word.to_lowercase()),
            "{stderr}"
        );
    }
}

#[test]
fn eight_words_fail_and_seven_pass_however_they_are_wrapped_or_marked() {
    let fx = plain();
    for text in [
        "Also refunds above the monthly ceiling require a second look.",
        "Also refunds above the\n  monthly ceiling require a second look.",
        "Also **Refunds above** the monthly CEILING require a _second_ look.",
    ] {
        let draft = summary_with(text);
        let no = line_of(&draft, "Also");
        assert_eq!(
            run_json(&fx, &ticket_kb(), &draft),
            (Some(1), copied(no, '1')),
            "{text}"
        );
    }
    let seven = summary_with("Also refunds above the monthly ceiling require a look.");
    assert_eq!(
        run_json(&fx, &ticket_kb(), &seven),
        (Some(0), String::new())
    );
}

#[test]
fn twelve_cjk_characters_fail_and_eleven_pass() {
    let fx = plain();
    let item = item(
        '5',
        json!({"type": "issue", "native_id": "FIN-88", "revision": "2"}),
        "https://tracker.example.invalid/browse/FIN-88",
        Some("財務同意每月上限以上的退款需要第二位核准人。"),
    );
    let kb = enabled(&[("internal", vec![item])]);
    let draft = summary_with("說明：每月上限以上的退款需要第三人。");
    let no = line_of(&draft, "說明");
    assert_eq!(run_json(&fx, &kb, &draft), (Some(1), copied(no, '5')));
    let eleven = summary_with("說明：每月上限以上的退款需要先確認。");
    assert_eq!(run_json(&fx, &kb, &eleven), (Some(0), String::new()));
}

#[test]
fn a_short_excerpt_fails_only_when_repeated_whole_and_long_enough() {
    let fx = plain();
    let short = |digit: char, excerpt: &str| {
        enabled(&[(
            "internal",
            vec![item(
                digit,
                json!({"type": "thread", "native_id": "1712.33", "revision": "1"}),
                "https://chat.example.invalid/archives/1712.33",
                Some(excerpt),
            )],
        )])
    };
    let draft = summary_with("Remember: refunds need a SECOND approver here.");
    let no = line_of(&draft, "Remember");
    let kb = short('6', "Refunds need a second approver.");
    assert_eq!(run_json(&fx, &kb, &draft), (Some(1), copied(no, '6')));
    let kb = short('6', "Needs two approvers");
    let draft = summary_with("It needs two approvers.");
    assert_eq!(run_json(&fx, &kb, &draft), (Some(0), String::new()));
}

#[test]
fn shape_problems_still_come_first() {
    let fx = plain();
    let draft = summary_with(TICKET_EXCERPT);
    let (code, stderr) = run(&fx, OTHER, &[], ticket_kb().to_string().as_bytes(), &draft);
    assert_eq!(code, Some(1));
    let lines: Vec<&str> = stderr.lines().collect();
    assert!(lines.len() >= 2, "{stderr}");
    assert!(!lines[0].contains("knowledge base"), "{stderr}");
    assert_eq!(
        format!("{}\n", lines[lines.len() - 1]),
        copied(line_of(&draft, "Finance"), '1')
    );
}

#[test]
fn the_ticket_check_reads_the_kb_file_from_standard_input() {
    use std::io::Write as _;
    let fx = plain();
    let draft = fx.tempdir().join("draft.md");
    std::fs::write(&draft, summary_with(TICKET_EXCERPT)).expect("write");
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args([
        "check-draft",
        "--kind",
        "summary",
        "--head",
        HEAD,
        "--kb",
        "-",
    ])
    .arg(&draft)
    .current_dir(&fx.repo)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());
    fx.configure(&mut cmd);
    let mut child = cmd.spawn().expect("spawn");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(ticket_kb().to_string().as_bytes())
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait");
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("repeats text"));
}

#[test]
fn quoted_code_passes_only_when_the_repository_has_it() {
    let (fx, head) = code_repo();
    // Code of another revision is not exempt as an item, but the same text at the head is.
    let kb = enabled(&[("internal", vec![code_item('7', OTHER, Some(CODE_LINE))])]);
    let quoted = summary_at(&head, &format!("Sets `{CODE_LINE}`."));
    assert_eq!(in_repo(&fx, &head, &kb, &quoted), (Some(0), String::new()));
    let fenced = summary_at(
        &head,
        &format!("Sets the ceiling.\n\n  ```python\n  {CODE_LINE}\n  ```"),
    );
    assert_eq!(in_repo(&fx, &head, &kb, &fenced), (Some(0), String::new()));
    // Prose is exempt only when the same text is in the repository verbatim; split over two
    // lines it is not.
    let (left, right) = CODE_LINE.split_at(CODE_LINE.find(" * ").expect("split"));
    let prose = summary_at(&head, &format!("Sets {left}\n  {right}."));
    let no = line_of(&prose, "Sets");
    assert_eq!(in_repo(&fx, &head, &kb, &prose), (Some(1), copied(no, '7')));
    let elsewhere = "refund_limit = monthly_limit(account) * approver_count(region) + grace_days";
    let kb = enabled(&[("internal", vec![code_item('8', OTHER, Some(elsewhere))])]);
    let quoted = summary_at(&head, &format!("Sets `{elsewhere}`."));
    let no = line_of(&quoted, "Sets");
    assert_eq!(
        in_repo(&fx, &head, &kb, &quoted),
        (Some(1), copied(no, '8'))
    );
}

// ---- outward items (pilot: blocked like internal ones) ----

#[test]
fn outward_items_are_blocked_in_the_pilot() {
    let fx = plain();
    let mut outward = ticket_item();
    outward["use"] = json!("outward");
    outward["sensitivity"] = json!("public");
    let draft = summary_with(TICKET_EXCERPT);
    let no = line_of(&draft, "Finance");
    // An item marked outward in the answer to the internal request is internal.
    let kb = enabled(&[("internal", vec![outward.clone()])]);
    assert_eq!(run_json(&fx, &kb, &draft), (Some(1), copied(no, '1')));
    // An outward item of the outward request is blocked too for now.
    let kb = enabled(&[("outward", vec![outward])]);
    assert_eq!(run_json(&fx, &kb, &draft), (Some(1), copied(no, '1')));
}

// ---- the caller's Git objects never stand in for public text ----

#[test]
fn a_replace_ref_cannot_make_copied_text_look_public() {
    let (fx, head) = code_repo();
    fx.git(&["checkout", "-q", "-b", "fake"]);
    fx.write("notes.txt", &format!("{TICKET_EXCERPT}\n"));
    fx.commit("Fake");
    let fake = fx.rev("HEAD");
    fx.git(&["checkout", "-q", "-"]);
    let kb = ticket_kb();
    let draft = summary_at(&head, TICKET_EXCERPT);
    let no = line_of(&draft, "Finance agreed");
    let expected = (Some(1), copied(no, '1'));
    assert_eq!(in_repo(&fx, &head, &kb, &draft), expected);
    // `git replace` makes the head look like the fake commit to a plain Git call.
    fx.git(&["replace", &head, &fake]);
    assert_eq!(in_repo(&fx, &head, &kb, &draft), expected);
    // So does a replace ref base in the caller's environment.
    fx.git(&["replace", "-d", &head]);
    fx.git(&["update-ref", &format!("refs/x/{head}"), &fake]);
    let kb_file = fx.tempdir().join("kb.json");
    std::fs::write(&kb_file, kb.to_string()).expect("write kb");
    let draft_file = fx.tempdir().join("draft.md");
    std::fs::write(&draft_file, &draft).expect("write draft");
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args(["check-draft", "--kind", "summary", "--head", &head, "--kb"])
        .arg(&kb_file)
        .arg(&draft_file)
        .current_dir(&fx.repo);
    fx.configure(&mut cmd);
    cmd.env("GIT_REPLACE_REF_BASE", "refs/x/");
    let out = cmd.output().expect("spawn binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(&copied(no, '1')), "{stderr}");
}
