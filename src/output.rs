//! JSON output: one space of indentation and ASCII only, so every non-ASCII character becomes
//! `\uXXXX` (a surrogate pair above U+FFFF), as Python's `json.dumps(indent=1)` writes it.

use serde::Serialize;

use crate::callgraph::Edge;
use crate::cli::Plan;
use crate::context::ProjectContext;
use crate::git::{Revert, Span};
use crate::paths::RepoPath;
use crate::profile_rules::ProfileRules;
use crate::security::SecurityReview;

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

/// Named counters like Python's `collections.Counter` as the script uses them: a key exists
/// only once `add` or `set` ran for it, so "never happened" stays out of the JSON, and keys
/// keep the order they were first written. Files that failed to parse are counted per
/// language and written as one nested `parse_errors` object, which exists only once a file
/// failed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counter {
    counts: Vec<(&'static str, usize)>,
    parse_errors: Vec<(&'static str, usize)>,
}

impl Counter {
    pub fn new() -> Self {
        Counter::default()
    }

    /// Reading never inserts, like `Counter.__missing__`.
    pub fn get(&self, key: &str) -> usize {
        self.counts
            .iter()
            .find(|(name, _)| *name == key)
            .map_or(0, |(_, value)| *value)
    }

    /// `counter[key] += amount`, creating the key even when `amount` is 0.
    pub fn add(&mut self, key: &'static str, amount: usize) {
        self.set(key, self.get(key).saturating_add(amount));
    }

    /// `counter[key] = value`.
    pub fn set(&mut self, key: &'static str, value: usize) {
        match self.counts.iter_mut().find(|(name, _)| *name == key) {
            Some(entry) => entry.1 = value,
            None => self.counts.push((key, value)),
        }
    }

    /// One more file of `language` that could not be parsed.
    pub fn parse_error(&mut self, language: &'static str) {
        match self
            .parse_errors
            .iter_mut()
            .find(|(name, _)| *name == language)
        {
            Some(entry) => entry.1 = entry.1.saturating_add(1),
            None => self.parse_errors.push((language, 1)),
        }
    }

    /// Files of `language` that could not be parsed.
    pub fn parse_errors(&self, language: &str) -> usize {
        self.parse_errors
            .iter()
            .find(|(name, _)| *name == language)
            .map_or(0, |(_, count)| *count)
    }
}

impl Serialize for Counter {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let nested = usize::from(!self.parse_errors.is_empty());
        let mut map = serializer.serialize_map(Some(self.counts.len() + nested))?;
        for (key, value) in &self.counts {
            map.serialize_entry(key, value)?;
        }
        if nested == 1 {
            map.serialize_entry("parse_errors", &ParseErrors(&self.parse_errors))?;
        }
        map.end()
    }
}

struct ParseErrors<'a>(&'a [(&'static str, usize)]);

impl Serialize for ParseErrors<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(language, count)| (language, count)))
    }
}

/// A line that holds a search term: `[path, line, term]`.
pub type Hit = (RepoPath, usize, String);

/// Changed line ranges per file as `{path: [old ranges, new ranges]}`.
#[derive(Debug)]
pub struct Hunks(pub Vec<(RepoPath, [Vec<Span>; 2])>);

impl Hunks {
    /// Keeps the first entry of each displayed name and counts the ones dropped: two different
    /// non-UTF-8 paths can both display as `\u{fffd}.py`, and a JSON object must not repeat a key.
    pub fn unique(items: Vec<(RepoPath, [Vec<Span>; 2])>) -> (Hunks, usize) {
        let mut seen = std::collections::HashSet::new();
        let total = items.len();
        let kept: Vec<_> = items
            .into_iter()
            .filter(|(path, _)| seen.insert(path.display().into_owned()))
            .collect();
        let dropped = total - kept.len();
        (Hunks(kept), dropped)
    }
}

impl Serialize for Hunks {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(path, sides)| (path, sides)))
    }
}

#[derive(Debug, Serialize)]
pub struct TicketsReport {
    pub status: &'static str,
    pub source: &'static str,
    pub checks: [&'static str; 3],
    pub items: Vec<String>,
}

/// The report so far (phases 1 to 4). Key order is the field order; `None` fields are not written.
#[derive(Debug, Serialize)]
pub struct Report {
    pub snapshot: String,
    pub head: String,
    pub shallow: bool,
    /// Written only when the plan is not basic, so a basic report is unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_context: Option<ProjectContext>,
    /// Review only, with at least one changed file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_rules: Option<ProfileRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security_review: Option<SecurityReview>,
    /// Top-level directories by file count, at most 20: `[name, files]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub areas: Option<Vec<(RepoPath, usize)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_candidates: Option<Shown<RepoPath>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documents: Option<Shown<RepoPath>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<Counter>,
    /// Review only: the changed lines of the files that were read, on each side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hunks_old_new: Option<Hunks>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_scan: Option<Counter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_scan: Option<Counter>,
    /// `<short id> <date>`; present when a file was read, even if no commit touched it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior_commits_for_changed_paths: Option<Vec<String>>,
    /// `--plan advanced` only, when a file was read: `[short id, date, match]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior_reverts_for_changed_paths: Option<Shown<Revert>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terms: Option<Vec<String>>,
    /// Present when there is at least one term.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_file_hits: Option<Shown<Hit>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tests_or_docs: Option<Shown<Hit>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_file_hits: Option<Shown<Hit>>,
    /// Calls that mention a term (or the caller of one), then those that mention what hop 1
    /// found: `[caller, callee, path, line]`. Present when there is at least one term.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_candidates_hop_1: Option<Shown<Edge>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_candidates_hop_2: Option<Shown<Edge>>,
    /// The edges of each hop, in the hop's order, that were matched by their last segment
    /// only. Present with the hops.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_candidates_hop_1_name_matched: Option<Shown<Edge>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_candidates_hop_2_name_matched: Option<Shown<Edge>>,
}

impl Report {
    /// A report with only the three keys every run has; the rest is filled in as it is found.
    pub fn new(snapshot: String, head: String, shallow: bool) -> Report {
        Report {
            snapshot,
            head,
            shallow,
            plan: None,
            untracked_count: None,
            base_tip: None,
            old: None,
            changed: None,
            tickets: None,
            project_context: None,
            profile_rules: None,
            security_review: None,
            areas: None,
            entry_candidates: None,
            documents: None,
            coverage: None,
            hunks_old_new: None,
            before_scan: None,
            after_scan: None,
            prior_commits_for_changed_paths: None,
            prior_reverts_for_changed_paths: None,
            terms: None,
            other_file_hits: None,
            tests_or_docs: None,
            changed_file_hits: None,
            call_candidates_hop_1: None,
            call_candidates_hop_2: None,
            call_candidates_hop_1_name_matched: None,
            call_candidates_hop_2_name_matched: None,
        }
    }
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
        Report::new("WORKTREE".into(), "abc".into(), false)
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
    fn hunks_are_a_map_of_old_and_new_ranges() {
        let hunks = Hunks(vec![
            (RepoPath::from_bytes(b"a.py"), [vec![(1, 2)], vec![]]),
            (
                RepoPath::from_bytes(b"b c.ts"),
                [vec![], vec![(3, 3), (7, 9)]],
            ),
        ]);
        let value: serde_json::Value =
            serde_json::from_str(&to_json(&hunks).expect("json")).expect("parse");
        assert_eq!(
            value,
            json!({"a.py": [[[1, 2]], []], "b c.ts": [[], [[3, 3], [7, 9]]]})
        );
        assert_eq!(to_json(&Hunks(vec![])).expect("json"), "{}");
    }

    #[test]
    fn names_that_display_the_same_keep_only_the_first_entry() {
        let item = |name: &[u8], line| (RepoPath::from_bytes(name), [vec![(line, line)], vec![]]);
        let (hunks, dropped) = Hunks::unique(vec![
            item(b"a.py", 1),
            item(b"\xfe.py", 2),
            item(b"\xff.py", 3),
            item("\u{fffd}.py".as_bytes(), 4),
            item(b"b.py", 5),
        ]);
        assert_eq!(dropped, 2);
        let text = to_json(&hunks).expect("json");
        assert_eq!(text.matches("\\ufffd.py").count(), 1, "{text}");
        let value: serde_json::Value = serde_json::from_str(&text).expect("parse");
        assert_eq!(
            value,
            json!({"a.py": [[[1, 1]], []], "\u{fffd}.py": [[[2, 2]], []], "b.py": [[[5, 5]], []]})
        );
        assert_eq!(Hunks::unique(vec![]).1, 0);
    }

    #[test]
    fn a_hit_is_an_array_of_path_line_and_term() {
        let hit: Hit = (RepoPath::from_bytes("測.py".as_bytes()), 4, "x".to_owned());
        assert_eq!(
            to_json(&hit).expect("json"),
            "[\n \"\\u6e2c.py\",\n 4,\n \"x\"\n]"
        );
    }

    #[test]
    fn counter_creates_keys_only_when_written() {
        let mut counter = Counter::new();
        assert_eq!(counter.get("oversize"), 0);
        assert_eq!(to_json(&counter).expect("json"), "{}");
        counter.add("bytes", 0);
        counter.add("scanned", 2);
        counter.add("scanned", 3);
        counter.set("regular_files", 7);
        counter.set("regular_files", 9);
        assert_eq!((counter.get("bytes"), counter.get("scanned")), (0, 5));
        assert_eq!(counter.get("oversize"), 0);
        assert_eq!(
            to_json(&counter).expect("json"),
            "{\n \"bytes\": 0,\n \"scanned\": 5,\n \"regular_files\": 9\n}"
        );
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

    #[test]
    fn parse_errors_are_one_nested_object_that_appears_with_the_first_failure() {
        let mut counter = Counter::new();
        counter.set("bytes", 3);
        assert_eq!(counter.parse_errors("python"), 0);
        assert_eq!(to_json(&counter).expect("json"), "{\n \"bytes\": 3\n}");
        counter.parse_error("python");
        counter.parse_error("python");
        counter.parse_error("go");
        assert_eq!(
            (counter.parse_errors("python"), counter.parse_errors("go")),
            (2, 1)
        );
        assert_eq!(counter.parse_errors("javascript"), 0);
        let value: serde_json::Value =
            serde_json::from_str(&to_json(&counter).expect("json")).expect("parse");
        assert_eq!(
            value,
            json!({"bytes": 3, "parse_errors": {"python": 2, "go": 1}})
        );
        // Only the counter that saw a failure has the key.
        assert_eq!(to_json(&Counter::new()).expect("json"), "{}");
    }

    #[test]
    fn an_edge_is_an_array_of_caller_callee_path_and_an_integer_line() {
        let edge = Edge {
            caller: "m.f".to_owned(),
            callee: "g".to_owned(),
            path: std::sync::Arc::from("m.py"),
            line: 7,
        };
        let value: serde_json::Value =
            serde_json::from_str(&to_json(&edge).expect("json")).expect("parse");
        assert_eq!(value, json!(["m.f", "g", "m.py", 7]));
    }
}
