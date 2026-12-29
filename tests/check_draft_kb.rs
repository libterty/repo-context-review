//! `check-draft --kb FILE`: with the saved output of `repo-context-review-kb`, a draft that
//! repeats or points at what the knowledge base returned fails. The drafts are the examples in
//! references/report.md; every knowledge base item here is synthetic.

// Tests spawn the built binary and write fixture files.
#![allow(clippy::disallowed_methods)]
#![allow(dead_code)] // TEMP: helpers for the checks of the next phase

mod common;

use std::path::Path;

use common::Fixture;
use serde_json::{Value, json};

const HEAD: &str = "3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3";
const OTHER: &str = "9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d";
const TICKET_LOCATOR: &str = "https://tracker.example.invalid/browse/PAY-1234";
/// A synthetic internal ticket excerpt: 12 words, none of them in the report example.
const TICKET_EXCERPT: &str =
    "Finance agreed that refunds above the monthly ceiling require a second approver.";

/// The `markdown` block of the report example that starts with `heading`.
fn example(heading: &str) -> String {
    let report =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("references/report.md"))
            .expect("read report.md");
    let mut current: Option<Vec<&str>> = None;
    for line in report.lines() {
        match (&mut current, line) {
            (None, "````markdown") => current = Some(Vec::new()),
            (Some(lines), "````") => {
                if lines.first() == Some(&heading) {
                    return lines.join("\n") + "\n";
                }
                current = None;
            }
            (Some(lines), _) => lines.push(line),
            (None, _) => {}
        }
    }
    panic!("no example starting with {heading}")
}

fn summary() -> String {
    example("### PR summary")
}

/// The summary example with `text` in place of its last Description bullet.
fn summary_with(text: &str) -> String {
    let body = summary();
    assert_eq!(body.matches("No tests change.").count(), 1);
    body.replacen("No tests change.", text, 1)
}

/// The 1-based line of the first line of `body` that contains `needle`.
fn line_of(body: &str, needle: &str) -> usize {
    body.lines()
        .position(|line| line.contains(needle))
        .expect("needle")
        + 1
}

fn evidence_id(digit: char) -> String {
    format!("ev-{}", digit.to_string().repeat(64))
}

/// One item as `kb-check` prints it.
fn item(digit: char, object: Value, locator: &str, excerpt: Option<&str>) -> Value {
    let mut item = json!({
        "use": "internal",
        "evidence_id": evidence_id(digit),
        "object": object,
        "locator": locator,
        "sensitivity": "internal",
        "recorded_at": "2026-01-04T09:00:00Z",
        "reason": "text_match",
    });
    if let Some(excerpt) = excerpt {
        item["excerpt"] = json!(excerpt);
    }
    item
}

fn ticket_item() -> Value {
    item(
        '1',
        json!({"type": "issue", "native_id": "PAY-1234", "revision": "7"}),
        TICKET_LOCATOR,
        Some(TICKET_EXCERPT),
    )
}

/// The script's output when the client is on: one result per `(use, items)`.
fn enabled(results: &[(&str, Vec<Value>)]) -> Value {
    let results: Vec<Value> = results
        .iter()
        .map(|(audience, items)| {
            json!({"use": audience, "result": {"status": "ok", "gaps": [], "items": items}})
        })
        .collect();
    json!({"enabled": true, "gaps": [], "results": results})
}

/// Runs `check-draft --kind summary --head <head> [extra...] --kb <kb file> <draft file>` in
/// `fx`'s repository and returns the exit code and stderr. Stdout must stay empty.
fn run(fx: &Fixture, head: &str, extra: &[&str], kb: &[u8], draft: &str) -> (Option<i32>, String) {
    let kb_file = fx.tempdir().join("kb.json");
    std::fs::write(&kb_file, kb).expect("write kb");
    let draft_file = fx.tempdir().join("draft.md");
    std::fs::write(&draft_file, draft).expect("write draft");
    let mut args = vec!["check-draft", "--kind", "summary", "--head", head];
    args.extend_from_slice(extra);
    args.extend([
        "--kb",
        kb_file.to_str().expect("utf8"),
        draft_file.to_str().expect("utf8"),
    ]);
    let out = fx.run(&args);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn run_json(fx: &Fixture, kb: &Value, draft: &str) -> (Option<i32>, String) {
    run(fx, HEAD, &[], kb.to_string().as_bytes(), draft)
}

fn plain() -> Fixture {
    Fixture::plain("dir")
}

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
