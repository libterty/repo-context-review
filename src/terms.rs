//! Search terms: which words a review looks for, and the text search that finds them.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use aho_corasick::{AhoCorasick, MatchKind};
use regex::Regex;

use crate::cli;
use crate::git::Span;
use crate::paths::{self, RepoPath};
use crate::rules;

/// At most this many terms are searched; the rest count as `omitted_terms`.
pub const MAX_TERMS: usize = 32;

/// Lines of a file as the report numbers them: split at `\n` only, like `git grep -n`, so a
/// form feed, a lone `\r` or U+2028 never moves a line number. The last line needs no `\n`.
pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator('\n')
}

/// Finds the first term on a line. A term that starts with a letter or digit must not follow a
/// word character, and one that ends with a letter or digit must not precede one; a term that
/// starts or ends with punctuation has no such condition on that side. Of the terms that pass,
/// the one that starts first wins, and at the same start the longest. Python gets this from one
/// alternation of the terms, longest first, with lookarounds; the `regex` crate has none, so
/// every overlapping occurrence is found first and the boundaries are checked by hand.
pub struct TermMatcher {
    automaton: AhoCorasick,
    /// Per term: whether a word character may not come right before / right after it.
    guarded: Vec<(bool, bool)>,
}

impl TermMatcher {
    pub fn new(terms: &[String]) -> Result<TermMatcher, String> {
        let terms: Vec<&str> = terms
            .iter()
            .map(String::as_str)
            .filter(|t| !t.is_empty())
            .collect();
        let guarded = terms
            .iter()
            .map(|term| {
                (
                    term.chars().next().is_some_and(rules::is_alnum),
                    term.chars().next_back().is_some_and(rules::is_alnum),
                )
            })
            .collect();
        // Only the standard match kind reports overlapping occurrences.
        let automaton = AhoCorasick::builder()
            .match_kind(MatchKind::Standard)
            .build(&terms)
            .map_err(|err| format!("Cannot build the term search: {err}"))?;
        Ok(TermMatcher { automaton, guarded })
    }

    /// Whether any term occurs in `text`, ignoring word boundaries: a cheap test that lets
    /// most files skip the per-line search.
    pub fn has_candidate(&self, text: &str) -> bool {
        self.automaton.is_match(text)
    }

    /// Byte range of the term found first on `line`.
    pub fn find(&self, line: &str) -> Option<Range<usize>> {
        let mut best: Option<Range<usize>> = None;
        for found in self.automaton.try_find_overlapping_iter(line).ok()? {
            let (start, end) = (found.start(), found.end());
            let (before, after) = *self.guarded.get(found.pattern().as_usize())?;
            if before
                && line
                    .get(..start)?
                    .chars()
                    .next_back()
                    .is_some_and(rules::is_word)
            {
                continue;
            }
            if after && line.get(end..)?.chars().next().is_some_and(rules::is_word) {
                continue;
            }
            let better = best
                .as_ref()
                .is_none_or(|at| start < at.start || (start == at.start && end > at.end));
            if better {
                best = Some(start..end);
            }
        }
        best
    }
}

/// Declarations in source code and SQL. `\w` becomes `[\p{L}\p{N}_]` because Rust's counts
/// marks and connector punctuation, Python's does not; `\b` stays Rust's, which differs only
/// next to such characters.
#[allow(clippy::expect_used)] // A literal pattern; the seed tests exercise every alternative.
static DEF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(?:function|func|class|interface|def|enum|type|fn|const|let|var|struct|trait|record|message|service|rpc|variable|output|module)\s+["']?([A-Za-z_$][\p{L}\p{N}_$]*)|\b(?:resource|data)\s+"[^"]+"\s+"([^"]+)"|\b(?:CREATE|ALTER)\s+(?:TABLE|VIEW|INDEX)\s+(?:IF NOT EXISTS\s+)?([\p{L}\p{N}_.]+)"#,
    )
    .expect("literal pattern")
});

/// A declaration above a changed region is searched within this many lines of it. Python's
/// `lines[max(0, lo - 100):lo - 1]` makes that 99 lines.
const LOOK_BACK: usize = 99;
/// Only the first regions of a file look backwards or are read at all.
const LOOK_BACK_REGIONS: usize = 32;
const READ_REGIONS: usize = 300;
/// A declaration is only looked for in the first characters of a line.
const LOOK_BACK_CHARS: usize = 600;
const READ_CHARS: usize = 1200;
/// Reading stops once this many names were collected, repeats included.
const SEED_CAP: usize = 100;

/// The first `chars` characters of `line`.
fn head(line: &str, chars: usize) -> &str {
    line.char_indices()
        .nth(chars)
        .and_then(|(at, _)| line.get(..at))
        .unwrap_or(line)
}

/// The name a declaration match captured: whichever of the three alternatives matched.
fn declared<'a>(found: &regex::Captures<'a>) -> Option<&'a str> {
    (1..=3).find_map(|group| found.get(group).map(|name| name.as_str()))
}

fn position(line: u64) -> usize {
    usize::try_from(line).unwrap_or(usize::MAX)
}

fn unique(names: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    names
        .into_iter()
        .filter(|name| seen.insert(name.clone()))
        .collect()
}

/// Names from declarations in the changed `regions` (1-based line ranges, in the order git
/// listed them) of `source`: first `tree` (the functions and classes that enclose a changed
/// line, from the syntax tree), then for a file that is not Python the nearest declaration
/// above each of the first 32 regions, then every declaration inside the first 300 regions. The
/// names from the tree count toward the cap of 100 names. Positions beyond the file are
/// clamped.
pub fn def_seeds(path: &[u8], source: &str, regions: &[Span], tree: Vec<String>) -> Vec<String> {
    let lines: Vec<&str> = lines(source).collect();
    let mut found: Vec<String> = tree;
    if !path.ends_with(b".py") {
        for &(first, _) in regions.iter().take(LOOK_BACK_REGIONS) {
            let end = position(first).saturating_sub(1).min(lines.len());
            let start = position(first).saturating_sub(LOOK_BACK + 1).min(end);
            let above = lines.get(start..end).unwrap_or_default();
            let name = above.iter().rev().find_map(|line| {
                DEF.captures(head(line, LOOK_BACK_CHARS))
                    .and_then(|c| declared(&c).map(str::to_owned))
            });
            found.extend(name);
        }
    }
    for &(first, last) in regions.iter().take(READ_REGIONS) {
        let start = position(first).saturating_sub(1).min(lines.len());
        let end = position(last).min(lines.len());
        for line in lines.get(start..end).unwrap_or_default() {
            for matched in DEF.captures_iter(head(line, READ_CHARS)) {
                found.extend(declared(&matched).map(str::to_owned));
            }
            if found.len() > SEED_CAP {
                return unique(found);
            }
        }
    }
    unique(found)
}

/// The file name without its extension, when it is distinctive enough to search for: more than
/// two characters and not a name that every project has.
pub fn stem_term(path: &RepoPath) -> Option<String> {
    let stem = String::from_utf8_lossy(paths::stem(path.as_bytes()));
    let distinctive =
        stem.chars().nth(2).is_some() && !matches!(&*stem, "main" | "index" | "__init__" | "app");
    distinctive.then(|| stem.into_owned())
}

/// The terms to search for and what was left out.
#[derive(Debug, PartialEq, Eq)]
pub struct Terms {
    pub items: Vec<String>,
    /// Terms beyond the first 32.
    pub omitted: usize,
    /// Different inferred terms that were too long to search for.
    pub long_skipped: usize,
    /// Full paths of the changed definitions whose name is an inferred term that is kept and
    /// that the user did not give. Sorted, without repeats.
    pub definitions: Vec<String>,
}

/// Collects terms in order: the ones the user gave, then the ones inferred from the diff.
pub struct TermBuilder {
    terms: Vec<String>,
    /// How many of `terms` the user gave.
    user: usize,
    long: HashSet<String>,
    definitions: Vec<String>,
}

impl TermBuilder {
    /// `user` terms were checked against the length limit when the arguments were parsed.
    pub fn new(user: Vec<String>) -> Self {
        TermBuilder {
            user: user.len(),
            terms: user,
            long: HashSet::new(),
            definitions: Vec::new(),
        }
    }

    /// Adds the full path of a function or class that covers a changed line.
    pub fn define(&mut self, path: String) {
        self.definitions.push(path);
    }

    /// Adds a term taken from the diff. One longer than the limit is no useful search term
    /// (and the user cannot fix it), so it is left out and counted instead of failing the run.
    pub fn infer(&mut self, term: String) {
        if term.chars().nth(cli::TERM_LENGTH).is_some() {
            self.long.insert(term);
        } else {
            self.terms.push(term);
        }
    }

    /// Adds the stem of a changed file's name, if it is distinctive.
    pub fn infer_stem(&mut self, path: &RepoPath) {
        if let Some(stem) = stem_term(path) {
            self.infer(stem);
        }
    }

    /// Drops blanks and repeats, keeps the first 32 in order.
    pub fn finish(self) -> Terms {
        let given: HashSet<&str> = self
            .terms
            .iter()
            .take(self.user)
            .map(String::as_str)
            .collect();
        let mut seen = HashSet::new();
        let mut items: Vec<String> = self
            .terms
            .iter()
            .filter(|term| !term.is_empty() && seen.insert(term.as_str()))
            .cloned()
            .collect();
        let omitted = items.len().saturating_sub(MAX_TERMS);
        items.truncate(MAX_TERMS);
        let kept: HashSet<&str> = items.iter().map(String::as_str).collect();
        let mut definitions: Vec<String> = self
            .definitions
            .into_iter()
            .filter(|path| {
                let name = crate::callgraph::last_segment(path);
                kept.contains(name) && !given.contains(name)
            })
            .collect();
        definitions.sort_unstable();
        definitions.dedup();
        Terms {
            items,
            omitted,
            long_skipped: self.long.len(),
            definitions,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Start (in characters, as Python counts) and text of the first match.
    fn first(terms: &[&str], line: &str) -> Option<(usize, String)> {
        let terms: Vec<String> = terms.iter().map(|t| (*t).to_owned()).collect();
        let matcher = TermMatcher::new(&terms).expect("matcher");
        matcher
            .find(line)
            .map(|at| (line[..at.start].chars().count(), line[at].to_owned()))
    }

    fn hit(start: usize, text: &str) -> Option<(usize, String)> {
        Some((start, text.to_owned()))
    }

    // Expected values come from python3.13 compiling the same alternation that
    // the Python helper builds (longest term first, lookarounds only next to an
    // alphanumeric end) and calling .search(line).
    #[test]
    fn a_term_must_not_continue_into_a_longer_word() {
        assert_eq!(first(&["retarget"], "retarget_id = 1"), None);
        assert_eq!(first(&["order"], "order_x order"), hit(8, "order"));
        assert_eq!(first(&["é"], "café"), None);
        assert_eq!(first(&["abc", "bcd"], "abcd"), None);
        assert_eq!(first(&["user_id", "id"], "my_user_id"), None);
    }

    #[test]
    fn a_term_that_starts_or_ends_with_punctuation_has_no_boundary_there() {
        assert_eq!(first(&["_id"], "user_id"), hit(4, "_id"));
        assert_eq!(first(&[".x"], "a.x"), hit(1, ".x"));
        assert_eq!(first(&["(x", "x"], "f(x"), hit(1, "(x"));
        assert_eq!(first(&["x)"], "f(x)"), hit(2, "x)"));
        // Ends with `_`, so nothing is checked after it, even though `b` follows.
        assert_eq!(first(&["a_", "a"], "a_b a_"), hit(0, "a_"));
        assert_eq!(first(&["a.", "a"], "a.b"), hit(0, "a."));
    }

    #[test]
    fn the_longest_term_at_the_leftmost_start_wins() {
        assert_eq!(
            first(&["order.created", "order"], "x order.created"),
            hit(2, "order.created")
        );
        assert_eq!(
            first(
                &["order", "order.created", "order.created.v2"],
                "a order.created.v2 b"
            ),
            hit(2, "order.created.v2")
        );
        assert_eq!(first(&["id", "user_id"], "user_id id"), hit(0, "user_id"));
        assert_eq!(first(&["ab", "b"], "ab b"), hit(0, "ab"));
        assert_eq!(first(&["a b", "a"], "a b"), hit(0, "a b"));
        // Order in the list does not matter, only length and position.
        assert_eq!(first(&["x", "y"], "y x"), hit(0, "y"));
        assert_eq!(first(&["é", "e"], "e é"), hit(0, "e"));
    }

    #[test]
    fn a_failed_boundary_falls_back_to_a_shorter_term_or_a_later_start() {
        assert_eq!(first(&["ab", "abc"], "abcd ab"), hit(5, "ab"));
        assert_eq!(first(&["ab", "abc"], "abc"), hit(0, "abc"));
        assert_eq!(first(&["ab", "abc"], "xabc abc"), hit(5, "abc"));
        assert_eq!(first(&["ab", "abc"], "abcd abc"), hit(5, "abc"));
        assert_eq!(first(&["日本", "日本語"], "日本語 日本"), hit(0, "日本語"));
    }

    #[test]
    fn letters_digits_and_other_scripts_all_count_as_word_characters() {
        assert_eq!(first(&["訂單"], "新訂單建立"), None);
        assert_eq!(first(&["訂單"], "a訂單b"), None);
        assert_eq!(first(&["訂單"], "訂單"), hit(0, "訂單"));
        assert_eq!(first(&["x"], "éx x"), hit(3, "x"));
        assert_eq!(first(&["x"], "\u{663}x x"), hit(3, "x"));
        // A combining accent alone is not a word character.
        assert_eq!(first(&["a"], "a\u{301} a"), hit(0, "a"));
    }

    // Expected values from python3.13, whose `\w` is str.isalnum() or `_`: a combining vowel
    // sign (category Mn or Mc, though Other_Alphabetic) and a circled letter (So) are not
    // word characters, a roman numeral (Nl) is.
    #[test]
    fn marks_and_symbols_next_to_a_term_do_not_continue_the_word() {
        assert_eq!(first(&["ก"], "ก\u{e31}"), hit(0, "ก"));
        assert_eq!(first(&["ก"], "x ก\u{e31} ก"), hit(2, "ก"));
        assert_eq!(first(&["क"], "क\u{93e}"), hit(0, "क"));
        assert_eq!(first(&["x"], "\u{e31}x"), hit(1, "x"));
        assert_eq!(first(&["x"], "\u{93e}x"), hit(1, "x"));
        assert_eq!(first(&["x"], "\u{24b6}x"), hit(1, "x"));
        assert_eq!(first(&["x"], "\u{2160}x"), None);
        // A term that ends with a mark has no boundary on that side; one that is only a mark
        // has none on either.
        assert_eq!(first(&["ก\u{e31}"], "ก\u{e31}\u{e31}"), hit(0, "ก\u{e31}"));
        assert_eq!(first(&["\u{e31}"], "ก\u{e31}"), hit(1, "\u{e31}"));
    }

    #[test]
    fn terms_are_case_sensitive_and_a_miss_is_none() {
        assert_eq!(first(&["Order"], "order"), None);
        assert_eq!(first(&["Order"], "x Order"), hit(2, "Order"));
        assert_eq!(first(&["x"], ""), None);
        assert_eq!(first(&["x"], "yyy"), None);
    }

    #[test]
    fn the_whole_text_test_ignores_boundaries() {
        let terms = vec!["retarget".to_owned()];
        let matcher = TermMatcher::new(&terms).expect("matcher");
        assert!(matcher.has_candidate("a\nretarget_id\n"));
        assert!(!matcher.has_candidate("nothing here"));
        assert!(!matcher.has_candidate(""));
    }

    #[test]
    fn lines_split_at_newline_only() {
        let text = "a\u{c}b\u{1c}c\u{85}d\u{2028}e\rf\n\ng\r\nh";
        let got: Vec<&str> = lines(text).collect();
        assert_eq!(got, ["a\u{c}b\u{1c}c\u{85}d\u{2028}e\rf", "", "g\r", "h"]);
        assert_eq!(lines("").count(), 0);
        assert_eq!(lines("a\n").count(), 1);
        assert_eq!(lines("\n").collect::<Vec<_>>(), [""]);
    }

    fn names(path: &str, source: &str, regions: &[Span]) -> Vec<String> {
        def_seeds(path.as_bytes(), source, regions, Vec::new())
    }

    #[test]
    fn a_body_edit_finds_the_nearest_declaration_above_it() {
        let source = "export function emitOrder() {\n   publish(\"order.created\")\n}\n";
        assert_eq!(names("service.ts", source, &[(2, 2)]), ["emitOrder"]);
        // The declaration line itself is inside the region.
        assert_eq!(names("service.ts", source, &[(1, 1)]), ["emitOrder"]);
        let source = "function outer() {\n}\nfunction inner() {\n  work()\n}\n";
        assert_eq!(names("a.js", source, &[(4, 4)]), ["inner"]);
    }

    #[test]
    fn the_declaration_search_looks_back_99_lines() {
        // Python's lines[max(0, lo-100):lo-1] holds the 99 lines above the region.
        for (distance, found) in [(98, true), (99, true), (100, false), (150, false)] {
            let mut lines = vec!["x".to_owned(); 300];
            let region = 200;
            lines[region - 1 - distance] = "function foo() {".to_owned();
            let source = lines.join("\n");
            let got = names("a.ts", &source, &[(region as u64, region as u64)]);
            assert_eq!(
                got,
                if found {
                    vec!["foo"]
                } else {
                    Vec::<&str>::new()
                },
                "{distance}"
            );
        }
    }

    #[test]
    fn only_the_first_32_regions_look_backwards() {
        // 40 blocks of `function f<i>() {` and one body line; a region on each body line.
        let source: String = (0..40)
            .map(|i| format!("function f{i}() {{\n  body\n"))
            .collect();
        let regions: Vec<Span> = (0..40).map(|i| (2 * i + 2, 2 * i + 2)).collect();
        let got = names("a.ts", &source, &regions);
        let expected: Vec<String> = (0..32).map(|i| format!("f{i}")).collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn only_the_first_300_regions_are_read() {
        let mut lines = vec!["x".to_owned(); 400];
        lines[299] = "let found300".to_owned();
        lines[300] = "let missed301".to_owned();
        let source = lines.join("\n");
        let regions: Vec<Span> = (1..=400).map(|n| (n, n)).collect();
        assert_eq!(names("a.ts", &source, &regions), ["found300"]);
    }

    #[test]
    fn reading_stops_once_more_than_100_names_are_found() {
        let source: String = (0..200).map(|i| format!("let a{i}\n")).collect();
        let got = names("a.ts", &source, &[(1, 200)]);
        assert_eq!(got.len(), 101);
        assert_eq!(got.last().map(String::as_str), Some("a100"));
        // The count is of names found so far, repeats included, so the repeat of `a0` used
        // up one slot and only 100 different names remain.
        let got = names("a.ts", &source, &[(1, 1), (1, 200)]);
        assert_eq!(got.len(), 100);
        assert_eq!(got.last().map(String::as_str), Some("a99"));
    }

    #[test]
    fn a_name_found_twice_is_listed_once_in_first_seen_order() {
        let source = "let b\nlet a\nlet b\n";
        assert_eq!(names("a.ts", source, &[(1, 3)]), ["b", "a"]);
    }

    #[test]
    fn python_files_only_read_the_changed_lines_themselves() {
        // The surrounding `def` comes from the syntax tree, which the caller passes in.
        let source = "def outer():\n    work()\n";
        assert_eq!(names("a.py", source, &[(2, 2)]), Vec::<String>::new());
        assert_eq!(names("a.py", source, &[(1, 2)]), ["outer"]);
        assert_eq!(names("a.PY", source, &[(2, 2)]), ["outer"]);
    }

    #[test]
    fn names_from_the_syntax_tree_come_first_and_count_toward_the_cap() {
        let tree: Vec<String> = (0..100).map(|i| format!("f{i}")).collect();
        let got = def_seeds(b"a.py", "let a\nlet b\n", &[(1, 2)], tree.clone());
        // 100 names are already found, so the first declaration line ends the reading.
        assert_eq!(got.len(), 101);
        assert_eq!(got.get(..100), Some(tree.as_slice()));
        assert_eq!(got.last().map(String::as_str), Some("a"));
        let few = def_seeds(
            b"a.py",
            "def x():\n    pass\n",
            &[(1, 1)],
            vec!["x".to_owned()],
        );
        assert_eq!(few, ["x"]);
    }

    #[test]
    fn regions_beyond_the_file_are_clamped() {
        let source = "let a\nlet b\nlet c\n";
        assert_eq!(names("a.ts", source, &[(2, 9999)]), ["a", "b", "c"]);
        assert!(names("a.ts", source, &[(9999, 10_000)]).is_empty());
        assert!(names("a.ts", "", &[(1, 5)]).is_empty());
        assert!(names("a.ts", source, &[]).is_empty());
        assert!(names("a.ts", source, &[(0, 0), (u64::MAX - 1, u64::MAX)]).len() <= 3);
    }

    #[test]
    fn lines_are_cut_by_characters_not_bytes() {
        // Lines inside a region are read up to 1200 characters: 600 ideographs (1800 bytes)
        // before the declaration are fine, 1195 push it past the end.
        let line = format!("{} function foo", "訂".repeat(600));
        assert_eq!(names("a.ts", &line, &[(1, 1)]), ["foo"]);
        let line = format!("{}function foo", "訂".repeat(1195));
        assert!(names("a.ts", &line, &[(1, 1)]).is_empty());
        // Still within 1200 characters, though 3600 bytes in.
        let line = format!("{} def ab", "訂".repeat(1190));
        assert_eq!(names("a.ts", &line, &[(1, 1)]), ["ab"]);
        // The look-back cuts at 600 characters, not 600 bytes.
        let source = format!("{} function early\nbody\n", "訂".repeat(100));
        assert_eq!(names("a.ts", &source, &[(2, 2)]), ["early"]);
        let source = format!("{} function late\nbody\n", "訂".repeat(595));
        assert_eq!(names("a.ts", &source, &[(2, 2)]), Vec::<String>::new());
    }

    #[test]
    fn declarations_come_in_every_supported_shape() {
        let cases = [
            ("function foo()", "foo"),
            ("FUNC Foo()", "Foo"),
            ("export default class Bar extends X", "Bar"),
            ("type \"Quoted\" = 1", "Quoted"),
            ("interface 'Single' {", "Single"),
            ("let $dollar = 1", "$dollar"),
            ("  const _under_score = 1", "_under_score"),
            ("resource \"aws_s3_bucket\" \"logs\" {", "logs"),
            ("data \"aws_iam_policy\" \"read\" {", "read"),
            ("CREATE TABLE users (id int)", "users"),
            ("create table if not exists public.users (", "public.users"),
            ("ALTER INDEX idx_a RENAME", "idx_a"),
            ("alter view v1 as", "v1"),
        ];
        for (line, name) in cases {
            assert_eq!(names("a.ts", line, &[(1, 1)]), [name], "{line}");
        }
        for line in [
            "subtype Foo",
            "define x",
            "let 1x = 2",
            "function",
            "typeof x",
            "resource aws_s3 x",
        ] {
            assert!(names("a.ts", line, &[(1, 1)]).is_empty(), "{line}");
        }
        assert_eq!(names("a.ts", "let a = 1; let b = 2", &[(1, 1)]), ["a", "b"]);
        // `FUNCTION` is a keyword wherever it appears, as the matching is case-insensitive.
        assert_eq!(names("a.ts", "CREATE FUNCTION f", &[(1, 1)]), ["f"]);
    }

    fn path(text: &str) -> RepoPath {
        RepoPath::from_bytes(text.as_bytes())
    }

    // Expected values come from python3.13: PurePosixPath(f).stem, len(stem) > 2 and
    // stem not in ('main', 'index', '__init__', 'app'). `len` counts characters.
    #[test]
    fn a_stem_needs_three_characters_and_a_distinctive_name() {
        for (file, stem) in [
            ("abc.py", Some("abc")),
            ("x/y/abc.ts", Some("abc")),
            ("App.py", Some("App")),
            ("a.tar.gz", Some("a.tar")),
            (".bashrc", Some(".bashrc")),
            ("foo.", Some("foo.")),
            ("訂單單.py", Some("訂單單")),
            ("ab.py", None),
            ("訂單.py", None),
            ("main.py", None),
            ("x/index.ts", None),
            ("__init__.py", None),
            ("app.js", None),
            ("Makefile", Some("Makefile")),
        ] {
            assert_eq!(stem_term(&path(file)).as_deref(), stem, "{file}");
        }
    }

    #[test]
    fn a_stem_of_invalid_utf8_uses_the_replacement_character() {
        let bad = RepoPath::from_bytes(b"\xff\xfe\xfdabc.py");
        assert_eq!(
            stem_term(&bad).as_deref(),
            Some("\u{fffd}\u{fffd}\u{fffd}abc")
        );
    }

    fn built(user: &[&str], inferred: &[&str]) -> Terms {
        let mut builder = TermBuilder::new(user.iter().map(|t| (*t).to_owned()).collect());
        for term in inferred {
            builder.infer((*term).to_owned());
        }
        builder.finish()
    }

    #[test]
    fn user_terms_come_first_then_inferred_ones_without_repeats_or_blanks() {
        let got = built(
            &["name", "", "extra", "name"],
            &["seed", "extra", "", "stem", "seed"],
        );
        assert_eq!(got.items, ["name", "extra", "seed", "stem"]);
        assert_eq!((got.omitted, got.long_skipped), (0, 0));
    }

    #[test]
    fn at_most_32_terms_are_kept_and_the_rest_are_counted() {
        let many: Vec<String> = (0..40).map(|i| format!("t{i}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        let got = built(&["first"], &refs);
        assert_eq!(got.items.len(), 32);
        assert_eq!(got.items.first().map(String::as_str), Some("first"));
        assert_eq!(got.items.last().map(String::as_str), Some("t30"));
        assert_eq!(got.omitted, 9);
        let exactly = built(&[], &refs[..32]);
        assert_eq!((exactly.items.len(), exactly.omitted), (32, 0));
    }

    #[test]
    fn inferred_terms_over_200_characters_are_skipped_and_counted_once() {
        let long = "a".repeat(201);
        let long_cjk = "訂".repeat(201);
        let ok = "b".repeat(200);
        let ok_cjk = "單".repeat(200);
        let got = built(&[], &[&long, &long, &long_cjk, &ok, &ok_cjk]);
        assert_eq!(got.items, [ok, ok_cjk]);
        assert_eq!(got.long_skipped, 2);
    }

    #[test]
    fn skipped_long_terms_do_not_use_up_the_32_slots() {
        let long: Vec<String> = (0..5).map(|i| format!("{i}{}", "x".repeat(200))).collect();
        let short: Vec<String> = (0..33).map(|i| format!("s{i}")).collect();
        let mut inferred: Vec<&str> = long.iter().map(String::as_str).collect();
        inferred.extend(short.iter().map(String::as_str));
        let got = built(&[], &inferred);
        assert_eq!(got.items.len(), 32);
        assert_eq!(got.items.last().map(String::as_str), Some("s31"));
        assert_eq!((got.omitted, got.long_skipped), (1, 5));
    }

    #[test]
    fn a_changed_definition_counts_when_its_name_is_an_inferred_term() {
        let mut builder = TermBuilder::new(vec!["run".to_owned()]);
        builder.infer("run".to_owned());
        builder.define("crate.git.run".to_owned());
        builder.infer("pay".to_owned());
        builder.define("orders.pricing.pay".to_owned());
        builder.define("orders.pricing.pay".to_owned());
        for i in 0..30 {
            builder.infer(format!("t{i}"));
        }
        builder.infer("late".to_owned());
        builder.define("m.late".to_owned());
        let got = builder.finish();
        assert_eq!(got.items.len(), 32);
        // `run` is a term you gave, and `late` is beyond the first 32.
        assert_eq!(got.definitions, ["orders.pricing.pay"]);
    }
}
