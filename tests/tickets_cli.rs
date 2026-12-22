mod common;

use common::Fixture;
use serde_json::json;

const T17: &str = "https://tickets.example.org/browse/#17";
const T18: &str = "https://tickets.example.org/browse/#18";

fn review_ticket(fx: &Fixture, urls: &[&str]) -> common::Failure {
    let mut args = vec!["review", "--base", "HEAD"];
    for url in urls {
        args.push("--ticket");
        args.push(url);
    }
    fx.call_fail(&args)
}

fn rejected(fx: &Fixture, url: &str, problem: &str) {
    let out = review_ticket(fx, &[url]);
    let shown: String = url.chars().take(40).collect();
    assert_eq!(out.code, Some(2), "{shown:?}: {}", out.stderr);
    assert!(
        out.stderr
            .contains(&format!("Invalid --ticket #1: {problem}.")),
        "{shown:?}: {}",
        out.stderr
    );
    assert!(!out.stderr.contains("panicked"), "{}", out.stderr);
    assert!(!out.stdout.contains("pw@") && !out.stderr.contains("pw@"));
    assert!(out.stdout.is_empty());
}

fn accepted(fx: &Fixture, url: &str) {
    let out = review_ticket(fx, &[url]);
    assert_eq!(out.code, Some(0), "{url:?}: {}", out.stderr);
    let value: serde_json::Value = serde_json::from_str(&out.stdout).expect("json");
    assert_eq!(value["tickets"]["items"], json!([url]));
}

#[test]
fn tickets_keep_fragments_order_and_dedupe() {
    let fx = Fixture::payment();
    let v = fx.call(&[
        "review", "--base", "main", "--ticket", T17, "--ticket", T18, "--ticket", T17,
    ]);
    assert_eq!(
        v["tickets"],
        json!({
            "status": "review_required",
            "source": "browser",
            "checks": ["acceptance_criteria", "scope_changes", "spec_conflicts"],
            "items": [T17, T18],
        })
    );
    let keys: Vec<&String> = v["tickets"].as_object().expect("object").keys().collect();
    assert_eq!(keys, ["status", "source", "checks", "items"]);
}

#[test]
fn tickets_are_reported_on_an_empty_diff() {
    let fx = Fixture::payment();
    let v = fx.call(&["review", "--base", "HEAD", "--ticket", T17]);
    assert_eq!(v["changed"]["total"], 0);
    assert_eq!(v["tickets"]["items"], json!([T17]));
}

#[test]
fn no_ticket_block_without_the_flag() {
    let fx = Fixture::payment();
    assert!(
        fx.call(&["review", "--base", "main"])
            .get("tickets")
            .is_none()
    );
    assert!(
        fx.call(&["review", "--base", "HEAD"])
            .get("tickets")
            .is_none()
    );
}

#[test]
fn comma_joined_tickets_are_rejected() {
    let fx = Fixture::minimal();
    rejected(
        &fx,
        &format!("{T17},"),
        "pass each URL with its own --ticket",
    );
}

#[test]
fn unsafe_tickets_are_rejected_without_echoing_the_url() {
    let fx = Fixture::minimal();
    let long = format!("https://tickets.example.org/{}", "a".repeat(2048));
    let cases: Vec<(&str, &str)> = vec![
        ("file:///etc/passwd", "only http and https URLs are allowed"),
        (
            "javascript:alert(1)",
            "only http and https URLs are allowed",
        ),
        (
            "https://user:pw@tickets.example.org/1",
            "remove credentials from the URL",
        ),
        ("https:///17", "missing host"),
        (
            "https://tickets.example.org/a b",
            "contains whitespace or control characters",
        ),
        ("https://tickets.example.org:99999/1", "invalid port"),
        (&long, "longer than 2048 characters"),
        ("https://[::1/17", "invalid host"),
        ("https://[::1]x/17", "invalid host"),
    ];
    for (url, problem) in cases {
        rejected(&fx, url, problem);
    }
    let out = review_ticket(&fx, &["https://user:pw@tickets.example.org/1"]);
    assert!(
        !out.stderr.contains("tickets.example.org"),
        "{}",
        out.stderr
    );
}

#[test]
fn accepted_urls() {
    let fx = Fixture::minimal();
    for url in [
        "HTTPS://h/1",
        "https://h:/1",
        "https://h:0/1",
        "https://h:65535/1",
        "https://[::1]/17",
        "https://[::1]:8080/17",
        "http://example.org",
    ] {
        accepted(&fx, url);
    }
}

#[test]
fn invalid_ports() {
    let fx = Fixture::minimal();
    for url in [
        "https://h:+1/",
        "https://h:\u{661}/",
        "https://h:65536/",
        "https://h:x/",
    ] {
        rejected(&fx, url, "invalid port");
    }
}

#[test]
fn missing_hosts() {
    let fx = Fixture::minimal();
    for url in ["https://:80/", "http:host", "https://"] {
        rejected(&fx, url, "missing host");
    }
}

#[test]
fn whitespace_and_control_characters() {
    let fx = Fixture::minimal();
    for url in [
        "https://h/a\u{a0}b",
        "https://h/a\u{3000}b",
        "https://h/a\u{7f}b",
        "https://h/a\tb",
        "https://h/a\u{1}b",
    ] {
        rejected(&fx, url, "contains whitespace or control characters");
    }
}

#[test]
fn length_boundary_is_2048_characters() {
    let fx = Fixture::minimal();
    let prefix = "https://h/";
    let exactly = format!("{prefix}{}", "a".repeat(2048 - prefix.len()));
    let one_more = format!("{prefix}{}", "a".repeat(2049 - prefix.len()));
    assert_eq!(exactly.chars().count(), 2048);
    accepted(&fx, &exactly);
    rejected(&fx, &one_more, "longer than 2048 characters");
    // Characters, not bytes: 2048 CJK characters are well over 2048 bytes.
    let cjk = format!("{prefix}{}", "測".repeat(2048 - prefix.len()));
    accepted(&fx, &cjk);
}

#[test]
fn at_most_ten_distinct_tickets() {
    let fx = Fixture::minimal();
    let urls: Vec<String> = (0..11)
        .map(|i| format!("https://t.example.org/{i}"))
        .collect();
    let refs: Vec<&str> = urls.iter().map(String::as_str).collect();
    let out = review_ticket(&fx, &refs);
    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(
        out.stderr
            .contains("Use at most 10 distinct --ticket URLs."),
        "{}",
        out.stderr
    );
    assert_eq!(review_ticket(&fx, &refs[..10]).code, Some(0));
    // Eleven arguments, ten distinct.
    let mut duplicated: Vec<&str> = refs[..10].to_vec();
    duplicated.push(refs[0]);
    assert_eq!(review_ticket(&fx, &duplicated).code, Some(0));
}

#[test]
fn ticket_errors_come_before_git_is_consulted() {
    let fx = Fixture::plain("plain");
    let out = common::failure(fx.run(&["review", "--base", "HEAD", "--ticket", "file:///x"]));
    assert_eq!(out.code, Some(2), "{}", out.stderr);
}
