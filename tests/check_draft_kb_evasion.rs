//! `check-draft --kb FILE` against drafts that hide knowledge base text or links: split code
//! spans, invisible characters, HTML character references, lookalike letters, unusual URL
//! spellings, scripts without spaces, key-like values, and the lookup limit. Every item here is
//! synthetic.

// Tests spawn the built binary and write fixture files.
#![allow(clippy::disallowed_methods)]

mod common;
#[path = "common/draft_kb.rs"]
mod draft_kb;

use common::Fixture;
use draft_kb::*;
use serde_json::{Value, json};

const LINKED: &str = "links an internal knowledge base item";
const REPEATS: &str = "repeats text of an internal knowledge base item";
const HTML: &str = "has HTML other than the hidden marker";
const REFERENCE: &str = "has an HTML character reference other than";
const EMPTY_LINK: &str = "has a link or image with empty or invisible text or target";
const BIDI: &str = "has a bidirectional control character";
const INVISIBLE: &str = "has an invisible character outside an emoji";
const MIXED: &str = "mixes Latin with letters of another script";
const FOREIGN: &str = "links a host with non-ASCII letters or an xn-- label";
const KEY: &str = "repeats a key-like value of an internal knowledge base item";

/// Fails, for whichever reason: a disguise either still shows the copy or is refused itself.
fn fails(kb: &Value, draft: &str) {
    let (code, stderr) = run_json(&plain(), kb, draft);
    assert_eq!(code, Some(1), "{draft:?}: {stderr}");
}

fn fails_with(kb: &Value, draft: &str, needle: &str) {
    let (code, stderr) = run_json(&plain(), kb, draft);
    assert_eq!(code, Some(1), "{draft:?}: {stderr}");
    assert!(stderr.contains(needle), "{draft:?}: {stderr}");
}

fn passes(kb: &Value, draft: &str) {
    assert_eq!(
        run_json(&plain(), kb, draft),
        (Some(0), String::new()),
        "{draft:?}"
    );
}

fn doc_item(digit: char, native_id: &str, locator: &str, excerpt: Option<&str>) -> Value {
    item(
        digit,
        json!({"type": "doc", "native_id": native_id, "revision": "1"}),
        locator,
        excerpt,
    )
}

// ---- 1. split code spans ----

const CHURN: &str =
    "Churn risk at Acme: unless the review report ships before pricing changes, they leave.";

/// A repository that has every word of `CHURN`'s middle, one per line, in another order.
fn words_repo() -> (Fixture, String) {
    let fx = Fixture::init("repo");
    fx.write(
        "notes/words.txt",
        "changes\npricing\nbefore\nships\nreport\nreview\nthe\nunless\n",
    );
    fx.commit("Add words");
    let head = fx.rev("HEAD");
    (fx, head)
}

#[test]
fn a_copied_run_split_over_code_spans_or_fence_lines_fails() {
    let (fx, head) = words_repo();
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '4',
            "DOC-9",
            "https://wiki.example.invalid/x",
            Some(CHURN),
        )],
    )]);
    let spans = "`unless` `the` `review` `report` `ships` `before` `pricing` `changes`";
    let fence = "Words:\n\n  ```text\n  unless\n  the\n  review\n  report\n  ships\n  before\n  pricing\n  changes\n  ```";
    for text in [spans, fence] {
        let draft = summary_at(&head, text);
        let (code, stderr) = in_repo(&fx, &head, &kb, &draft);
        assert_eq!(code, Some(1), "{text}: {stderr}");
        assert!(stderr.contains(REPEATS), "{text}: {stderr}");
    }
}

#[test]
fn a_multi_line_fenced_quote_passes_only_when_the_lines_follow_each_other_in_one_file() {
    let code = "def payable_cents(items):\n    return round(sum(items) / 100, 2)\n";
    let kb = enabled(&[("internal", vec![code_item('7', OTHER, Some(code))])]);
    let text = "It now reads:\n\n  ```python\n  def payable_cents(items):\n      return round(sum(items) / 100, 2)\n  ```";
    for (content, want) in [
        (code.to_owned(), Some(0)),
        (
            "def payable_cents(items):\n    pass\n\ndef other(items):\n    return round(sum(items) / 100, 2)\n".to_owned(),
            Some(1),
        ),
    ] {
        let fx = Fixture::init("repo");
        fx.write("orders/pricing.py", &content);
        fx.commit("Add pricing");
        let head = fx.rev("HEAD");
        let (code, stderr) = in_repo(&fx, &head, &kb, &summary_at(&head, text));
        assert_eq!(code, want, "{content}: {stderr}");
    }
}

// ---- 2. normalization ----

#[test]
fn hidden_or_disguised_copies_still_fail() {
    let kb = ticket_kb();
    for text in [
        "Also refu\u{AD}nds above the monthly ceiling require a second look.",
        "Also refunds ab\u{200B}ove the monthly ceiling require a second look.",
        "Also &#114;efunds above the monthly ceiling require a second look.",
        "Also refunds&nbsp;above the monthly ceiling require a second look.",
        "Also \u{FF52}\u{FF45}\u{FF46}\u{FF55}\u{FF4E}\u{FF44}\u{FF53} above the monthly ceiling require a second look.",
        "Also refunds abov\u{435} the monthly ceiling require a second look.",
        "Also refu\u{301}nds above the monthly ceiling require a second look.",
        "Also refunds <b>above</b> the monthly ceiling require a second look.",
        "Also re<b></b>funds above the monthly ceiling require a second look.",
        "Also refunds above the monthly ceiling require a<br>second look.",
    ] {
        fails(&kb, &summary_with(text));
    }
}

#[test]
fn disguised_evidence_ids_still_fail() {
    let kb = ticket_kb();
    for text in [
        "See ev\u{2011}1111111.",
        "See \u{FF45}\u{FF56}-1111111.",
        "See ev&#45;1111111.",
    ] {
        fails_with(
            &kb,
            &summary_with(text),
            "names knowledge base evidence ev-1111111…",
        );
    }
}

// ---- plain text only (round 2) ----

#[test]
fn each_hiding_place_is_refused_by_itself() {
    let kb = enabled(&[]);
    for (text, needle) in [
        ("No tests change.<!-- note -->", HTML),
        ("No tests change.<!--\n  -->", HTML),
        ("No tests <span\n  >change</span>.", HTML),
        ("No tests <span title=\"x>y\">change</span>.", HTML),
        ("No tests <b title=\"x\">change</b>.", HTML),
        (
            "No tests <a href=\"https://example.invalid\">change</a>.",
            HTML,
        ),
        ("No tests&ZeroWidthSpace;change.", REFERENCE),
        ("No tests &InvisibleTimes;change.", REFERENCE),
        ("No tests &#99;hange.", REFERENCE),
        ("No tests &#99hange.", REFERENCE),
        ("No tests &#x63hange.", REFERENCE),
        ("No tests &copy change.", REFERENCE),
        ("No tests[](#) change.", EMPTY_LINK),
        ("No tests ![](x.png) change.", EMPTY_LINK),
        ("No tests [change]() here.", EMPTY_LINK),
        (
            "No tests [\u{200B} ](https://example.invalid) change.",
            EMPTY_LINK,
        ),
        ("No tests \u{202E}egnahc.", BIDI),
        ("No tests `\u{2067}change`.", BIDI),
        ("No tests\u{200B} change.", INVISIBLE),
        ("No tests\u{2060} change.", INVISIBLE),
        ("No te\u{200D}sts change.", INVISIBLE),
        ("No tests x\u{FE0F} change.", INVISIBLE),
        ("No tests \u{E0067}\u{E007F} change.", INVISIBLE),
        ("No tests ch\u{0585}nge.", MIXED),
        ("No tests F\u{0131}nance.", MIXED),
        ("No tests \u{1D00}bove.", MIXED),
        ("No tests \u{13AA}bove.", MIXED),
        ("See PA\u{04AE}-1234.", MIXED),
        ("No tests \u{FF52}efunds.", MIXED),
    ] {
        fails_with(&kb, &summary_with(text), needle);
    }
    for (fenced, needle) in [
        ("\u{202E}egnahc", BIDI),
        ("te\u{200B}sts", INVISIBLE),
        ("ch\u{0430}nge", MIXED),
    ] {
        let draft = summary_with(&format!("Log:\n\n  ```text\n  {fenced}\n  ```"));
        fails_with(&kb, &draft, needle);
    }
}

#[test]
fn ordinary_drafts_and_the_allowed_sequences_pass() {
    let kb = ticket_kb();
    for text in [
        "No tests change; R&D, Q&A, AT&T, `List<Item>`, a < b, &amp; &lt; &gt; &quot; &#39; all fine.",
        "說明：用 API 呼叫 `payable_cents()`，金額改成元。Русский текст и Ελληνικά тоже.",
        "Emoji \u{2764}\u{FE0F} 1\u{FE0F}\u{20E3} #\u{FE0F}\u{20E3} \u{21A9}\u{FE0E} \u{1F9D1}\u{200D}\u{1F4BB} done.",
        "Flag \u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F} done.",
        "Persian \u{0645}\u{06CC}\u{200C}\u{062E}\u{0648}\u{0627}\u{0647}\u{0645} done.",
        "IVS \u{845B}\u{E0100} done.",
        "Line one<br>line two, naïve café, São Paulo, Straße, <https://example.invalid/docs>.",
    ] {
        passes(&kb, &summary_with(text));
    }
}

#[test]
fn the_hidden_marker_is_the_only_comment_allowed() {
    let kb = enabled(&[]);
    passes(&kb, &summary());
    let body = summary();
    let marker_at = body.rfind("<!-- repo-context-review").expect("marker");
    let short = format!(
        "{}<!-- repo-context-review summary sha=3f1c9a7 -->\n",
        &body[..marker_at]
    );
    let (code, stderr) = run_json(&plain(), &kb, &short);
    assert_eq!(code, Some(1));
    assert!(stderr.contains(HTML), "{stderr}");
}

#[test]
fn www_and_protocol_relative_links_count_and_foreign_hosts_are_refused() {
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '5',
            "DOC-55",
            "https://www.example.invalid/pages/secret-plan",
            None,
        )],
    )]);
    for text in [
        "See www.example.invalid/pages/secret-plan.",
        "See [plan](//www.example.invalid/pages/secret-plan).",
        "See (//www.example.invalid/pages/secret-plan).",
        "See https://www.ex%61mple.invalid/pages/secret-plan.",
        "See [plan](https://www\u{3002}example\u{3002}invalid/pages/secret-plan).",
    ] {
        fails_with(&kb, &summary_with(text), LINKED);
    }
    for text in [
        "See https://b\u{FC}cher.example.invalid/x.",
        "See https://xn--bcher-kva.example.invalid/x.",
        "See https://\u{FF57}\u{FF57}\u{FF57}.example.invalid/x.",
    ] {
        fails_with(&enabled(&[]), &summary_with(text), FOREIGN);
    }
}

#[test]
fn a_permalink_needs_the_sha_as_a_literal_segment() {
    let fx = plain();
    let encoded = format!(
        "https://scm.example.invalid/example-org/shop/blob/foo%2F{OTHER}/orders/pricing.py"
    );
    let mut item = code_item('3', OTHER, None);
    item["locator"] = json!(encoded);
    let kb = enabled(&[("internal", vec![item])]);
    let draft = summary_with(&format!("It was at {encoded}."));
    let (code, stderr) = run(
        &fx,
        HEAD,
        &["--base", OTHER],
        kb.to_string().as_bytes(),
        &draft,
    );
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(LINKED), "{stderr}");
}

#[test]
fn key_like_values_fail_however_they_are_split() {
    let kb = enabled(&[(
        "internal",
        vec![
            doc_item(
                '6',
                "MSG-6",
                "https://chat.example.invalid/m/6",
                Some("prod secret: wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"),
            ),
            doc_item(
                '2',
                "MSG-2",
                "https://chat.example.invalid/m/2",
                Some("token AKIAIOSFODNN7EXAMPLE"),
            ),
        ],
    )]);
    for text in [
        "Use wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY in the config.",
        "Use `wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY`.",
        "Value AKIAIOSFODNN 7EXAMPLE here.",
        "Value AKIAIOSFODNN-7EXAMPLE here.",
        "Value AKIA**IOSF**ODNN7EXAMPLE here.",
    ] {
        fails_with(&kb, &summary_with(text), KEY);
    }
}

// ---- 3. locators ----

#[test]
fn unusual_spellings_of_a_locator_still_fail() {
    let kb = enabled(&[(
        "internal",
        vec![
            doc_item(
                '4',
                "DOC-9",
                "https://wiki.example.invalid/pages/secret-plan",
                None,
            ),
            doc_item(
                '5',
                "DOC-10",
                "https://wiki.example.invalid/pages/o'brien-plan",
                None,
            ),
        ],
    )]);
    for link in [
        "https://wiki.example.invalid:443/pages/secret-plan",
        "http://wiki.example.invalid:80/pages/secret-plan",
        "https://wiki.example.invalid./pages/secret-plan",
        "https://wiki.example.invalid/pages/secret%2Dplan",
        "https://a@wiki.example.invalid/pages/secret-plan",
        "https://wiki.example.invalid//pages//secret-plan",
        "https://wiki.example.invalid/Pages/Secret-Plan",
        "<a href=\"https&#58;//wiki.example.invalid/pages/secret-plan\">plan</a>",
        "[plan](https://wiki.example.invalid/pages/secret-plan)here",
        "https://wiki.example.invalid/pages/./secret-plan",
        "https://wiki.example.invalid/pages/o'brien-plan.",
        "[plan](https://wiki.example.invalid/pages/o'brien-plan)",
    ] {
        fails_with(&kb, &summary_with(&format!("Agreed in {link}")), LINKED);
    }
    passes(
        &kb,
        &summary_with("See https://wiki.example.invalid/pages/secret-plan-2."),
    );
}

// ---- 4. native IDs in fences and in any case ----

#[test]
fn a_native_id_fails_in_a_fence_and_in_another_case() {
    let kb = ticket_kb();
    let fenced = summary_with("Ticket:\n\n  ```text\n  PAY-1234\n  ```");
    fails_with(
        &kb,
        &fenced,
        "names an internal knowledge base item by its ID",
    );
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '6',
            "ÄRENDE-77",
            "https://wiki.example.invalid/a",
            None,
        )],
    )]);
    fails_with(
        &kb,
        &summary_with("See ärende-77."),
        "by its ID (ev-6666666…)",
    );
    // Gap codes stay a prose rule: a fenced one is code.
    passes(
        &enabled(&[]),
        &summary_with("Log:\n\n  ```text\n  kb_not_synced\n  ```"),
    );
}

// ---- 5. scripts without spaces ----

#[test]
fn copied_thai_fails_and_a_short_fragment_passes() {
    let thai = "ฝ่ายการเงินตกลงว่าการคืนเงินที่เกินเพดานรายเดือนต้องมีผู้อนุมัติคนที่สอง";
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '3',
            "DOC-3",
            "https://wiki.example.invalid/t",
            Some(thai),
        )],
    )]);
    fails_with(&kb, &summary_with(&format!("หมายเหตุ{thai}ครับ")), REPEATS);
    passes(&kb, &summary_with("หมายเหตุ ฝ่ายการเงิน"));
}

// ---- 6. key-like values ----

#[test]
fn a_key_like_value_fails_anywhere_and_a_shorter_one_passes() {
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '2',
            "MSG-2",
            "https://chat.example.invalid/m/2",
            Some("token AKIAIOSFODNN7EXAMPLE"),
        )],
    )]);
    for text in [
        "Rotate AKIAIOSFODNN7EXAMPLE now.",
        "Rotate `akiaiosfodnn7example` now.",
        "Rotate key=AKIAIOSFODNN7EXAMPLE now.",
    ] {
        fails_with(
            &kb,
            &summary_with(text),
            "repeats a key-like value of an internal knowledge base item (ev-2222222…)",
        );
    }
    passes(&kb, &summary_with("Rotate AKIAIOSFODNN7EX now."));
}

// ---- 7. no exemption from metadata alone ----

#[test]
fn code_items_are_exempt_only_through_a_permalink_or_the_repository() {
    let fx = plain();
    let excerpt = "def payable_cents(items): return sum(items) // the cents of every order line";
    let branch = "https://scm.example.invalid/example-org/shop/blob/main/orders/pricing.py";
    let pinned =
        format!("https://scm.example.invalid/example-org/shop/blob/{OTHER}/orders/pricing.py#L3");
    let mut item = code_item('3', OTHER, Some(excerpt));
    let kb = enabled(&[("internal", vec![item.clone()])]);
    let base = ["--base", OTHER];
    let link = |url: &str| summary_with(&format!("It was at {url}."));
    let (code, stderr) = run(&fx, HEAD, &base, kb.to_string().as_bytes(), &link(branch));
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(LINKED), "{stderr}");
    item["locator"] = json!(pinned);
    let kb = enabled(&[("internal", vec![item])]);
    assert_eq!(
        run(&fx, HEAD, &base, kb.to_string().as_bytes(), &link(&pinned)),
        (Some(0), String::new())
    );
    let (code, stderr) = run(&fx, HEAD, &[], kb.to_string().as_bytes(), &link(&pinned));
    assert_eq!(code, Some(1), "{stderr}");
    // The excerpt is not in this directory's repository, so quoting it fails even with --base.
    let quoted = summary_with(&format!("It was `{excerpt}`."));
    let (code, stderr) = run(&fx, HEAD, &base, kb.to_string().as_bytes(), &quoted);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(REPEATS), "{stderr}");
}

#[test]
fn prose_that_is_verbatim_in_the_repository_passes_and_rewrapped_prose_fails() {
    let (fx, head) = code_repo();
    let kb = enabled(&[("internal", vec![code_item('7', OTHER, Some(CODE_LINE))])]);
    let prose = summary_at(&head, &format!("Sets {CODE_LINE}."));
    assert_eq!(in_repo(&fx, &head, &kb, &prose), (Some(0), String::new()));
    let (left, right) = CODE_LINE.split_at(CODE_LINE.find(" * ").expect("split"));
    let wrapped = summary_at(&head, &format!("Sets {left}\n  {right}."));
    let (code, stderr) = in_repo(&fx, &head, &kb, &wrapped);
    assert_eq!(code, Some(1), "{stderr}");
}

// ---- 8. whole short excerpts count characters ----

#[test]
fn a_short_excerpt_counts_its_real_characters() {
    let short = |excerpt: &str| {
        enabled(&[(
            "internal",
            vec![doc_item(
                '6',
                "DOC-6",
                "https://wiki.example.invalid/s",
                Some(excerpt),
            )],
        )])
    };
    // 11 Han characters: under 20 characters, so not matched whole.
    passes(
        &short("財務同意每月上限以上的"),
        &summary_with("說明：財務同意每月上限以上的。"),
    );
    // 19 characters pass, 20 fail.
    passes(
        &short("a bb cc dd ee ff gg"),
        &summary_with("Odd a bb cc dd ee ff gg end."),
    );
    fails_with(
        &short("aa bb cc dd ee ff gg"),
        &summary_with("Odd aa bb cc dd ee ff gg end."),
        REPEATS,
    );
}

// ---- 9. items need a typed object ----

#[test]
fn an_item_without_a_complete_object_is_not_the_script_output() {
    let fx = plain();
    let mut cases = Vec::new();
    for object in [
        Value::Null,
        json!({"type": "issue", "native_id": "A-1"}),
        json!({"type": "", "native_id": "A-1", "revision": "1"}),
        json!({"type": "issue", "native_id": "", "revision": "1"}),
        json!({"type": "issue", "native_id": "A-1", "revision": 1}),
    ] {
        let mut item = ticket_item();
        if object.is_null() {
            item.as_object_mut().expect("object").remove("object");
        } else {
            item["object"] = object;
        }
        cases.push(enabled(&[("internal", vec![item])]));
    }
    for kb in cases {
        let (code, stderr) = run_json(&fx, &kb, &summary());
        assert_eq!(code, Some(1), "{kb}");
        assert!(
            stderr.starts_with("The --kb file is not the output"),
            "{stderr}"
        );
    }
}

// ---- 10, 11. lookups ----

#[test]
fn lookups_stop_at_fifty_git_greps_across_head_and_base() {
    let fx = Fixture::init("repo");
    let lines: Vec<String> = (0..26)
        .map(|i| format!("alpha{i} bravo charlie delta echo foxtrot golf hotel"))
        .collect();
    fx.write("lines.txt", &(lines.join("\n") + "\n"));
    fx.commit("Add lines");
    let base = fx.rev("HEAD");
    fx.git(&["rm", "-q", "lines.txt"]);
    fx.write("other.txt", "x\n");
    fx.commit("Drop lines");
    let head = fx.rev("HEAD");
    let kb = enabled(&[(
        "internal",
        vec![code_item('8', OTHER, Some(&lines.join("\n")))],
    )]);
    let quotes: Vec<String> = lines.iter().map(|l| format!("- `{l}` ok")).collect();
    let draft = summary_at(&head, &format!("Quotes:\n\n{}", quotes.join("\n")));
    // Each quote costs one grep at the head (missing) and one at the base (found): 25 quotes use
    // the 50 lookups, so only the 26th is refused.
    let (code, stderr) = run(
        &fx,
        &head,
        &["--base", &base],
        kb.to_string().as_bytes(),
        &draft,
    );
    let problems: Vec<&str> = stderr
        .lines()
        .filter(|l| !l.starts_with("Warning: "))
        .collect();
    assert_eq!(code, Some(1), "{stderr}");
    assert_eq!(
        problems,
        [copied(line_of(&draft, "alpha25 "), '8').trim_end()],
        "{stderr}"
    );
}

#[test]
fn a_failed_search_counts_as_not_found() {
    let (fx, head) = code_repo();
    let blob = fx.rev("HEAD:billing/limits.py");
    let object = fx
        .repo
        .join(".git/objects")
        .join(&blob[..2])
        .join(&blob[2..]);
    std::fs::remove_file(&object).expect("remove the blob");
    let kb = enabled(&[("internal", vec![code_item('7', OTHER, Some(CODE_LINE))])]);
    let quoted = summary_at(&head, &format!("Sets `{CODE_LINE}`."));
    let (code, stderr) = in_repo(&fx, &head, &kb, &quoted);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(REPEATS), "{stderr}");
}

#[test]
fn sloppy_or_schemeless_spellings_of_a_locator_still_fail() {
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '4',
            "DOC-9",
            "https://wiki.example.invalid/pages/secret-plan",
            None,
        )],
    )]);
    for text in [
        "See [p](https:/wiki.example.invalid/pages/secret-plan).",
        "See [p](https:\\\\wiki.example.invalid\\pages\\secret-plan).",
        "See wiki.example.invalid/pages/secret-plan for it.",
    ] {
        fails_with(&kb, &summary_with(text), LINKED);
    }
}

#[test]
fn a_part_of_a_dotted_key_like_value_fails() {
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '7',
            "MSG-7",
            "https://chat.example.invalid/m/7",
            Some("jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dozjgNryP4J3jVmNHl0w5N"),
        )],
    )]);
    fails_with(
        &kb,
        &summary_with("Token eyJhbGciOiJIUzI1NiJ9 .eyJzdWIiOiIxMjM0In0 works."),
        KEY,
    );
}

// ---- round 3 ----

#[test]
fn layout_tags_inside_a_key_like_value_do_not_hide_it() {
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '2',
            "MSG-2",
            "https://chat.example.invalid/m/2",
            Some("token AKIAIOSFODNN7EXAMPLE"),
        )],
    )]);
    for text in [
        "Value AKIAIOSF<b></b>ODNN7EXAMPLE here.",
        "Value AKIAIOSF<sub></sub>ODNN7EXAMPLE here.",
        "Value AKIAIOSF<code>ODNN7EXAMPLE</code> here.",
    ] {
        fails_with(&kb, &summary_with(text), KEY);
    }
}

#[test]
fn links_with_only_tags_or_empty_reference_links_are_refused() {
    let kb = enabled(&[]);
    for text in [
        "No te[<b></b>](https://example.invalid)sts change.",
        "No te[<sub></sub>](#x)sts change.",
        "No te[<code></code>](#x)sts change.",
        "No te[][r]sts change.\n\n  [r]: https://example.invalid",
        "No te[ ][r]sts change.\n\n  [r]: https://example.invalid",
    ] {
        fails_with(&kb, &summary_with(text), EMPTY_LINK);
    }
}

#[test]
fn units_after_numbers_are_not_mixed_script() {
    let kb = enabled(&[]);
    for text in [
        "No tests change; the call takes 12\u{B5}s and 9\u{3BC}s.",
        "No tests change; the resistor is 10k\u{3A9} or 10k\u{2126}.",
        "No tests change; see n\u{BA} 4 and the 1\u{AA} edition at 20\u{B0}C and 5\u{212B}.",
    ] {
        passes(&kb, &summary_with(text));
    }
    fails_with(&kb, &summary_with("No tests ch\u{430}nge."), MIXED);
    fails_with(&kb, &summary_with("No tests change in \u{3BC}nits."), MIXED);
}

#[test]
fn markdown_escapes_in_a_link_destination_are_read_as_github_opens_them() {
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '4',
            "DOC-9",
            "https://wiki.example.invalid/secret.plan",
            None,
        )],
    )]);
    for text in [
        "See [plan](https://wiki.example.invalid/secret\\.plan) here.",
        "See [plan][r] here.\n\n  [r]: https://wiki.example.invalid/secret\\.plan",
        "See https://wiki.example.invalid\\secret.plan here.",
    ] {
        fails_with(&kb, &summary_with(text), LINKED);
    }
}

#[test]
fn narrow_spaces_inside_words_and_line_separators_are_refused() {
    let kb = enabled(&[]);
    let narrow = "has a narrow space between letters or a line or paragraph separator";
    for text in [
        "No tests ch\u{2009}ange.",
        "No tests ch\u{200A}ange.",
        "No tests ch\u{202F}ange.",
        "No tests ch\u{205F}ange.",
        "No tests\u{2028}change.",
        "No tests \u{2029} change.",
    ] {
        fails_with(&kb, &summary_with(text), narrow);
    }
    for text in [
        "No tests change, 10\u{202F}000 rows and 5\u{2009}%.",
        "No tests\u{A0}change.",
    ] {
        passes(&kb, &summary_with(text));
    }
}

// ---- round 4 ----

const BACKSLASH: &str = "has a backslash in a link destination or reference";
const NARROW: &str = "has a narrow space between letters or a line or paragraph separator";

/// The paragraph of a README that holds `needle`.
fn readme_line(file: &str, needle: &str) -> String {
    let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file))
        .expect("readme");
    text.lines()
        .find(|l| l.contains(needle))
        .expect("line")
        .to_owned()
}

#[test]
fn brackets_in_code_and_greek_after_digits_are_not_refused() {
    let kb = enabled(&[]);
    for text in [
        "Return `[][]byte` from `split()`.".to_owned(),
        "Send `-f 'comments[][path]=x'` fields, `[](x)` and `[<b></b>](x)` too.".to_owned(),
        "Σε 5μέρες τελειώνει, 3Ωμέγα.".to_owned(),
        "Prix : 5\u{202F}€, «\u{202F}bonjour\u{202F}», 10\u{2009}000 rows.".to_owned(),
        "- [ ] open task and - [x] done task.".to_owned(),
        readme_line("README.md", "comments[][path]"),
        readme_line("README.zh-TW.md", "comments[][path]"),
    ] {
        passes(&kb, &summary_with(&text));
    }
}

#[test]
fn space_runs_of_any_width_between_letters_are_refused() {
    let kb = enabled(&[]);
    for text in [
        "No tests ch\u{2009}\u{2009}ange.",
        "No tests ch\u{2009}\u{200A}ange.",
        "No tests cha\u{301}\u{2009}nge.",
        "No tests ch\u{2006}ange.",
        "No tests ch\u{2008}ange.",
        "No tests ch\u{2800}ange.",
        "No tests ch \u{2009}ange.",
    ] {
        fails_with(&kb, &summary_with(text), NARROW);
    }
}

#[test]
fn backslashes_and_empty_destinations_in_links_are_refused() {
    let kb = enabled(&[]);
    for text in [
        "See [t](https://wiki\\.example\\.invalid/pages/plan) here.",
        "See [t](https\\://wiki.example.invalid/pages/plan) here.",
        "See [r] here.\n\n  [r]: https://wiki\\.example\\.invalid/pages/plan",
        "See [r] here.\n\n  [a\\]b]: https://wiki.example.invalid/pages/plan",
        "See [x](https://wiki.example.invalid/secret\\)plan) here.",
    ] {
        fails_with(&kb, &summary_with(text), BACKSLASH);
    }
    for text in [
        "See [text](<>) here.",
        "See [text]( \"t\") here.",
        "See [text][r] here.\n\n  [r]: <>",
        "See [<b></b>] here.\n\n  [<b></b>]: https://a.invalid/x",
        "See [\u{2800}](https://a.invalid/x) here.",
        "See [\u{3164}](https://a.invalid/x) here.",
    ] {
        fails_with(&kb, &summary_with(text), EMPTY_LINK);
    }
}

#[test]
fn escaped_bare_urls_in_quotes_lists_or_next_lines_are_compared_unescaped() {
    let kb = enabled(&[(
        "internal",
        vec![doc_item(
            '8',
            "Q9Z7",
            "https://wiki.example.invalid/pages/plan",
            None,
        )],
    )]);
    for text in [
        "Quote:\n\n  > [r]: https://wiki\\.example\\.invalid/pages/plan",
        "See [r] here.\n\n  [r]:\n    https://wiki\\.example\\.invalid/pages/plan",
    ] {
        fails_with(&kb, &summary_with(text), LINKED);
    }
}

#[test]
fn unit_symbols_count_only_in_unit_shapes_and_micro_for_u_is_a_copy() {
    let kb = enabled(&[]);
    passes(
        &kb,
        &summary_with("No tests change; 9\u{B5}s, 9\u{3BC}s and 10k\u{3A9}."),
    );
    for text in [
        "Count \u{B5}sers.",
        "Count 2\u{3BC}sers.",
        "Count 1\u{3A9}rders.",
        "Count 1\u{2126}rders.",
    ] {
        fails_with(&kb, &summary_with(text), MIXED);
    }
    let micro = TICKET_EXCERPT.replace('u', "\u{B5}");
    fails_with(&ticket_kb(), &summary_with(&micro), REPEATS);
}

#[test]
fn an_ideographic_space_passes_as_a_visible_space() {
    // U+3000 shows as a full-width gap and HTML does not collapse it, so a reader sees two words,
    // as with an ordinary space; Japanese input methods type it between Latin terms too.
    let kb = enabled(&[]);
    for text in [
        "請見\u{3000}說明。",
        "これは\u{3000}テスト。",
        "한국어\u{3000}문장。",
        "見る\u{3000}「説明」",
        "No tests 說\u{3000}ve.",
        "この変更では AWS\u{3000}Lambda の設定を変えます。",
        "No tests ch\u{3000}\u{3000}ange.",
    ] {
        passes(&kb, &summary_with(text));
    }
    // A narrow space in the same run still fails.
    fails_with(
        &kb,
        &summary_with("No tests abo\u{3000}\u{2009}ve."),
        NARROW,
    );
}

// ---- round 5: false positives ----

#[test]
fn units_without_a_digit_cjk_spacing_and_footnotes_pass() {
    let kb = enabled(&[]);
    for text in [
        "No tests change; it takes 5 \u{B5}s, 5\u{A0}\u{B5}s or 5\u{2009}\u{B5}s, reported in \u{B5}s and `\u{B5}s`.",
        "これは\u{3000}API\u{3000}の設定です。",
        "使用\u{3000}Rust\u{3000}實作。",
        "呼叫\u{3000}parse()\u{3000}之後。",
        "\u{FF21}\u{FF30}\u{FF29}\u{3000}設定。",
        "See [docs](https://example.test \"C:\\docs\") for paths.",
        "See [r] for paths.\n\n  [r]: https://example.test \"C:\\docs\"",
        "Matches digits[^1].\n\n  [^1]: The pattern is `\\d+`.",
        "Uses [the regex](`\\d+`) here.",
    ] {
        passes(&kb, &summary_with(text));
    }
    for text in [
        "Count \u{B5}sers.",
        "Count 2\u{3BC}sers.",
        "Count 1\u{3A9}rders.",
    ] {
        fails_with(&kb, &summary_with(text), MIXED);
    }
    passes(&kb, &summary_with("No tests abo\u{3000}ve."));
    fails_with(
        &kb,
        &summary_with("See [t](https://a.invalid/x\\.y \"title\") here."),
        BACKSLASH,
    );
}

#[test]
fn backslashes_in_nested_definitions_and_after_bracketed_text_are_refused() {
    let kb = enabled(&[]);
    let url = "https://tracker.example.invalid/browse/P\\AY-1234";
    for text in [
        format!("See [r].\n\n  1. - [r]: {url}"),
        format!("See [r].\n\n  > - > [r]: {url}"),
        format!("See [r].\n\n\t[r]: {url}"),
        format!("See [`]`]({url})."),
        format!("See [a [b] c]({url})."),
        format!("See [a \\] c]({url})."),
    ] {
        fails_with(&kb, &summary_with(&text), BACKSLASH);
    }
}

#[test]
fn line_separators_and_lone_carriage_returns_are_refused_in_code_too() {
    let kb = enabled(&[]);
    for text in [
        "Log:\n\n  ```text\n  abo\u{2028}ve\n  ```".to_owned(),
        "Log:\n\n  ```text\n  abo\u{2029}ve\n  ```".to_owned(),
        "Log:\n\n  ```text\n  abo\rve\n  ```".to_owned(),
        "No tests abo\rve.".to_owned(),
    ] {
        fails_with(&kb, &summary_with(&text), NARROW);
    }
}
