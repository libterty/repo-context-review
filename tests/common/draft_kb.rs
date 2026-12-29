// Helpers for the `check-draft --kb` tests. Included with #[path] by the test files that need
// it, next to `common`.
#![allow(clippy::disallowed_methods)]
#![allow(dead_code)]

use std::path::Path;

use serde_json::{Value, json};

use super::common::Fixture;

pub const HEAD: &str = "3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3";

pub const OTHER: &str = "9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d";

pub const TICKET_LOCATOR: &str = "https://tracker.example.invalid/browse/PAY-1234";

/// A synthetic internal ticket excerpt: 12 words, none of them in the report example.
pub const TICKET_EXCERPT: &str =
    "Finance agreed that refunds above the monthly ceiling require a second approver.";

pub const CODE_LINE: &str =
    "REFUND_CEILING_CENTS = monthly_ceiling(account) * second_approver_factor(region)";

/// The `markdown` block of the report example that starts with `heading`.
pub fn example(heading: &str) -> String {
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

pub fn summary() -> String {
    example("### PR summary")
}

/// The summary example with `text` in place of its last Description bullet.
pub fn summary_with(text: &str) -> String {
    let body = summary();
    assert_eq!(body.matches("No tests change.").count(), 1);
    body.replacen("No tests change.", text, 1)
}

/// The 1-based line of the first line of `body` that contains `needle`.
pub fn line_of(body: &str, needle: &str) -> usize {
    body.lines()
        .position(|line| line.contains(needle))
        .expect("needle")
        + 1
}

pub fn evidence_id(digit: char) -> String {
    format!("ev-{}", digit.to_string().repeat(64))
}

/// One item as `kb-check` prints it.
pub fn item(digit: char, object: Value, locator: &str, excerpt: Option<&str>) -> Value {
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

pub fn ticket_item() -> Value {
    item(
        '1',
        json!({"type": "issue", "native_id": "PAY-1234", "revision": "7"}),
        TICKET_LOCATOR,
        Some(TICKET_EXCERPT),
    )
}

/// The script's output when the client is on: one result per `(use, items)`.
pub fn enabled(results: &[(&str, Vec<Value>)]) -> Value {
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
pub fn run(
    fx: &Fixture,
    head: &str,
    extra: &[&str],
    kb: &[u8],
    draft: &str,
) -> (Option<i32>, String) {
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

pub fn run_json(fx: &Fixture, kb: &Value, draft: &str) -> (Option<i32>, String) {
    run(fx, HEAD, &[], kb.to_string().as_bytes(), draft)
}

pub fn plain() -> Fixture {
    Fixture::plain("dir")
}

/// A code item for `service.py` at `revision`.
pub fn code_item(digit: char, revision: &str, excerpt: Option<&str>) -> Value {
    item(
        digit,
        json!({"type": "file", "native_id": "orders/pricing.py", "revision": revision}),
        "https://scm.example.invalid/example-org/shop/blob/main/orders/pricing.py",
        excerpt,
    )
}

pub fn copied(no: usize, digit: char) -> String {
    format!(
        "line {no}: repeats text of an internal knowledge base item (ev-{}…); restate it with code public in this PR or leave it out.\n",
        digit.to_string().repeat(7)
    )
}

pub fn ticket_kb() -> Value {
    enabled(&[("internal", vec![ticket_item()])])
}

/// A repository whose head has `CODE_LINE`, and its head SHA.
pub fn code_repo() -> (Fixture, String) {
    let fx = Fixture::init("repo");
    fx.write("billing/limits.py", &format!("{CODE_LINE}\n"));
    fx.commit("Add the refund ceiling");
    let head = fx.rev("HEAD");
    (fx, head)
}

/// The summary example for `head`, with `text` as its last Description bullet.
pub fn summary_at(head: &str, text: &str) -> String {
    summary_with(text)
        .replace(HEAD, head)
        .replace(&HEAD[..7], &head[..7])
}

/// `run` in `fx` without the name warnings, which the example's names give in this repository.
pub fn in_repo(fx: &Fixture, head: &str, kb: &Value, draft: &str) -> (Option<i32>, String) {
    let (code, stderr) = run(fx, head, &[], kb.to_string().as_bytes(), draft);
    let problems: String = stderr
        .lines()
        .filter(|line| !line.starts_with("Warning: "))
        .map(|line| format!("{line}\n"))
        .collect();
    (code, problems)
}
