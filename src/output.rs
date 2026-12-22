//! JSON output: one space of indentation and ASCII only, so every non-ASCII character becomes
//! `\uXXXX` (a surrogate pair above U+FFFF), as Python's `json.dumps(indent=1)` writes it.

use serde::Serialize;

use crate::paths::RepoPath;

#[derive(Debug, Serialize)]
pub struct Shown<T> {
    pub total: usize,
    pub items: Vec<T>,
}

impl<T> Shown<T> {
    /// All of `items` counted, the first `limit` listed.
    pub fn new(mut items: Vec<T>, limit: usize) -> Self {
        let total = items.len();
        items.truncate(limit);
        Shown { total, items }
    }
}

#[derive(Debug, Serialize)]
pub struct TicketsReport {
    pub status: &'static str,
    pub source: &'static str,
    pub checks: [&'static str; 3],
    pub items: Vec<String>,
}

/// Phase 1 subset of the report. Key order is the field order; `None` fields are not written.
#[derive(Debug, Serialize)]
pub struct Report {
    pub snapshot: String,
    pub head: String,
    pub shallow: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub untracked_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_tip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<Shown<RepoPath>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tickets: Option<TicketsReport>,
}

pub fn to_json<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut buffer = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
    value.serialize(&mut serializer)?;
    // serde_json writes valid UTF-8, and outside strings JSON is ASCII, so escaping every
    // non-ASCII character here only ever touches string contents and keys.
    let text = String::from_utf8_lossy(&buffer);
    Ok(escape_non_ascii(&text))
}

fn escape_non_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut units = [0u16; 2];
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn non_ascii_becomes_lowercase_unicode_escapes() {
        assert_eq!(to_json(&"測").expect("json"), "\"\\u6e2c\"");
        assert_eq!(to_json(&"é").expect("json"), "\"\\u00e9\"");
    }

    #[test]
    fn characters_above_the_bmp_become_surrogate_pairs() {
        assert_eq!(to_json(&"😀").expect("json"), "\"\\ud83d\\ude00\"");
        assert_eq!(to_json(&"a😀b").expect("json"), "\"a\\ud83d\\ude00b\"");
    }

    #[test]
    fn object_keys_are_escaped_too() {
        let value = json!({"測": 1});
        assert_eq!(to_json(&value).expect("json"), "{\n \"\\u6e2c\": 1\n}");
    }

    #[test]
    fn ascii_escapes_match_json_dumps() {
        assert_eq!(
            to_json(&"a\"b\\c\nd\u{1}\u{7f}/").expect("json"),
            "\"a\\\"b\\\\c\\nd\\u0001\u{7f}/\""
        );
    }

    #[test]
    fn indentation_is_one_space() {
        let value = json!({"a": {"b": [1, 2]}, "c": [], "d": {}});
        assert_eq!(
            to_json(&value).expect("json"),
            "{\n \"a\": {\n  \"b\": [\n   1,\n   2\n  ]\n },\n \"c\": [],\n \"d\": {}\n}"
        );
    }

    fn report() -> Report {
        Report {
            snapshot: "WORKTREE".into(),
            head: "abc".into(),
            shallow: false,
            untracked_count: None,
            base_tip: None,
            old: None,
            changed: None,
            tickets: None,
        }
    }

    #[test]
    fn none_fields_are_not_written() {
        assert_eq!(
            to_json(&report()).expect("json"),
            "{\n \"snapshot\": \"WORKTREE\",\n \"head\": \"abc\",\n \"shallow\": false\n}"
        );
    }

    #[test]
    fn present_fields_keep_the_declared_order() {
        let full = Report {
            untracked_count: Some(2),
            base_tip: Some("b".into()),
            old: Some("o".into()),
            changed: Some(Shown::new(vec![RepoPath::from_bytes("測".as_bytes())], 50)),
            tickets: Some(TicketsReport {
                status: "review_required",
                source: "browser",
                checks: ["acceptance_criteria", "scope_changes", "spec_conflicts"],
                items: vec!["https://h/1".into()],
            }),
            ..report()
        };
        let value: serde_json::Value =
            serde_json::from_str(&to_json(&full).expect("json")).expect("parse");
        let keys: Vec<&String> = value.as_object().expect("object").keys().collect();
        assert_eq!(
            keys,
            [
                "snapshot",
                "head",
                "shallow",
                "untracked_count",
                "base_tip",
                "old",
                "changed",
                "tickets"
            ]
        );
        assert_eq!(value["changed"], json!({"total": 1, "items": ["測"]}));
    }

    #[test]
    fn shown_counts_everything_and_lists_up_to_the_limit() {
        let shown = Shown::new((0..5).collect::<Vec<_>>(), 3);
        assert_eq!((shown.total, shown.items), (5, vec![0, 1, 2]));
        let shown = Shown::new(vec![1], 3);
        assert_eq!((shown.total, shown.items), (1, vec![1]));
        let shown = Shown::<i32>::new(vec![], 3);
        assert_eq!((shown.total, shown.items.len()), (0, 0));
    }
}
