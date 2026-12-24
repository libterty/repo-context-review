//! Call candidates from syntax trees. Syntactic only: a name is matched to an import alias,
//! never to a runtime binding.
//!
//! A source file is parsed under a time limit, walked without recursion under a depth limit,
//! and the whole extraction runs inside `catch_unwind`. A file that fails any of these counts
//! as a parse error and contributes nothing, so one hostile file cannot stop a review.

use std::collections::HashSet;
use std::ops::ControlFlow;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Serialize, Serializer};
use tree_sitter::{Language, ParseOptions, ParseState, Parser, Tree};

mod go;
mod js;
mod python;
mod rust;

/// Returns the tree-sitter grammar for a file extension (without the dot), or `None`.
pub fn language_for(ext: &str) -> Option<Language> {
    match ext {
        "py" => Some(tree_sitter_python::LANGUAGE.into()),
        "js" | "jsx" | "mjs" | "cjs" => Some(tree_sitter_javascript::LANGUAGE.into()),
        "ts" | "mts" | "cts" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "tsx" => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        "go" => Some(tree_sitter_go::LANGUAGE.into()),
        "rs" => Some(tree_sitter_rust::LANGUAGE.into()),
        _ => None,
    }
}

/// A language with a call graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Python,
    Go,
    JavaScript,
    TypeScript,
    /// TypeScript with JSX: a different grammar, the same report key.
    Tsx,
    Rust,
}

impl Lang {
    /// The language of a file, by its extension.
    pub fn of_path(path: &[u8]) -> Option<Lang> {
        let dot = path.iter().rposition(|b| *b == b'.')?;
        match path.get(dot + 1..)? {
            b"py" => Some(Lang::Python),
            b"js" | b"jsx" | b"mjs" | b"cjs" => Some(Lang::JavaScript),
            b"ts" | b"mts" | b"cts" => Some(Lang::TypeScript),
            b"tsx" => Some(Lang::Tsx),
            b"go" => Some(Lang::Go),
            b"rs" => Some(Lang::Rust),
            _ => None,
        }
    }

    /// The key under `parse_errors`.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Python => "python",
            Lang::Go => "go",
            Lang::JavaScript => "javascript",
            Lang::TypeScript | Lang::Tsx => "typescript",
            Lang::Rust => "rust",
        }
    }

    fn grammar(self) -> Language {
        match self {
            Lang::Python => tree_sitter_python::LANGUAGE.into(),
            Lang::Go => tree_sitter_go::LANGUAGE.into(),
            Lang::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
        }
    }
}

/// Why a file gave nothing. All of them count as one parse error of the file's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseFailure {
    /// The grammar found a syntax error, or the file cannot be parsed as the language at all.
    Syntax,
    /// The tree nests deeper than `Limits::max_depth`.
    TooDeep,
    /// Parsing took longer than `Limits::parse_timeout`.
    Timeout,
    /// The extraction panicked.
    Panic,
}

/// A call: `[caller, callee, path, line]` in the report.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Edge {
    pub caller: String,
    pub callee: String,
    pub path: Arc<str>,
    pub line: usize,
}

impl Serialize for Edge {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (&self.caller, &self.callee, &*self.path, self.line).serialize(serializer)
    }
}

/// A function or class and the lines it covers (1-based, inclusive; decorators included).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionSpan {
    pub name: String,
    /// The full path, written like the caller of the calls made inside it.
    pub qualified: String,
    pub start: usize,
    pub end: usize,
}

/// What one file yields.
#[derive(Debug, Default)]
pub struct Extract {
    /// In the order the file's calls are met.
    pub edges: Vec<Edge>,
    /// Breadth first, like `ast.walk`: enclosing definitions before the ones they contain.
    pub functions: Vec<FunctionSpan>,
}

/// Bounds on one file.
pub struct Limits {
    pub parse_timeout: Duration,
    /// Deepest syntax tree that is walked.
    pub max_depth: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            parse_timeout: PARSE_TIMEOUT,
            max_depth: MAX_AST_DEPTH,
        }
    }
}

pub const PARSE_TIMEOUT: Duration = Duration::from_secs(2);
pub const MAX_AST_DEPTH: usize = 512;
/// A hop keeps this many edges when it picks the names that start the next hop.
const HOP_CARRY: usize = 200;

pub fn extract(lang: Lang, path: &str, source: &str) -> Result<Extract, ParseFailure> {
    extract_with(lang, path, source, &Limits::default())
}

pub fn extract_with(
    lang: Lang,
    path: &str,
    source: &str,
    limits: &Limits,
) -> Result<Extract, ParseFailure> {
    guarded(|| match lang {
        Lang::Python => python::analyze(path, source, limits).map(|found| found.extract),
        Lang::Go => go::analyze(path, source, limits).map(|found| found.extract),
        Lang::Rust => rust::analyze(path, source, limits).map(|found| found.extract),
        Lang::JavaScript | Lang::TypeScript | Lang::Tsx => {
            js::analyze(lang, path, source, limits).map(|found| found.extract)
        }
    })
}

/// Runs `work`; a panic becomes `ParseFailure::Panic`. The main defence is code that cannot
/// panic (clippy denies unwrap, expect, indexing and panic!), this catches what remains.
fn guarded<T>(work: impl FnOnce() -> Result<T, ParseFailure>) -> Result<T, ParseFailure> {
    std::panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(ParseFailure::Panic))
}

/// Parses `source`, giving up after `limits.parse_timeout`. A tree with a syntax error is a
/// failure: it has no reliable edges, and the language's own parser would have refused it.
fn parse(lang: Lang, source: &str, limits: &Limits) -> Result<Tree, ParseFailure> {
    // The parser reads offsets as u32.
    if u32::try_from(source.len()).is_err() {
        return Err(ParseFailure::Syntax);
    }
    let mut parser = Parser::new();
    parser
        .set_language(&lang.grammar())
        .map_err(|_| ParseFailure::Syntax)?;
    let bytes = source.as_bytes();
    let started = Instant::now();
    let mut progress = |_: &ParseState| {
        if started.elapsed() > limits.parse_timeout {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let tree = parser
        .parse_with_options(
            &mut |offset, _| bytes.get(offset..).unwrap_or_default(),
            None,
            Some(ParseOptions::new().progress_callback(&mut progress)),
        )
        .ok_or(ParseFailure::Timeout)?;
    if tree.root_node().has_error() {
        return Err(ParseFailure::Syntax);
    }
    Ok(tree)
}

/// The functions and classes that cover a changed line: `regions` are 1-based inclusive line
/// ranges.
pub fn enclosing<'a>(
    functions: &'a [FunctionSpan],
    regions: &[(u64, u64)],
) -> Vec<&'a FunctionSpan> {
    let line = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    functions
        .iter()
        .filter(|f| {
            regions
                .iter()
                .any(|&(lo, hi)| lo <= line(f.end) && hi >= line(f.start))
        })
        .collect()
}

/// Python's `str.isidentifier`: an XID start or `_`, then XID continues.
fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
        && chars.all(unicode_ident::is_xid_continue)
}

/// The part after the last dot.
pub(crate) fn last_segment(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Full paths of definitions, written like callers.
#[derive(Debug, Default)]
pub struct Definitions {
    /// The functions and classes that cover a changed line, whose name is an inferred term.
    pub changed: HashSet<String>,
    /// Every function and class in the files that were read.
    pub all: HashSet<String>,
}

impl Definitions {
    /// The definition a name stands for, if it can be told: the name itself, or for a plain
    /// name the innermost scope around the caller that defines it (a changed one first).
    fn resolve<'a>(&'a self, name: &'a str, caller: &str) -> Option<&'a str> {
        if self.all.contains(name) {
            return Some(name);
        }
        if name.contains('.') {
            return None;
        }
        let scopes = || {
            std::iter::successors(Some(caller), |scope| {
                scope.rsplit_once('.').map(|(up, _)| up)
            })
            .map(|scope| format!("{scope}.{name}"))
        };
        scopes()
            .find_map(|path| self.changed.get(&path))
            .or_else(|| scopes().find_map(|path| self.all.get(&path)))
            .map(String::as_str)
    }
}

/// The names one hop looks for. A name in `full` is matched by its full path, a name in
/// `names` by itself or as the last segment of a longer name.
#[derive(Default)]
struct Active<'a> {
    names: HashSet<&'a str>,
    full: HashSet<&'a str>,
    /// The last segments of `full`.
    covered: HashSet<&'a str>,
}

impl<'a> Active<'a> {
    fn new(names: HashSet<&'a str>, full: HashSet<&'a str>) -> Self {
        let covered: HashSet<&str> = full.iter().map(|path| last_segment(path)).collect();
        let names = names.into_iter().filter(|n| !covered.contains(n)).collect();
        Active {
            names,
            full,
            covered,
        }
    }

    /// A name that stands for a known definition matches only by its full path; any other
    /// name falls back to its last segment.
    fn hit(&self, defs: &Definitions, name: &str, caller: &str) -> Option<Match> {
        let segment = last_segment(name);
        if self.names.contains(name) || self.names.contains(segment) {
            return Some(Match::Name);
        }
        if !self.covered.contains(segment) {
            return None;
        }
        match defs.resolve(name, caller) {
            None => Some(Match::Name),
            Some(path) if self.full.contains(path) => Some(Match::Full),
            Some(_) => None,
        }
    }
}

/// How a name matched: by its last segment only, or by its full path. `Full` ranks higher.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    Name,
    Full,
}

/// The two hops, and the edges in them that only a last-segment match found.
#[derive(Debug, Default)]
pub struct Expansion<'a> {
    pub hops: [Vec<&'a Edge>; 2],
    /// Neither the callee nor (in hop 1) the caller matched by full path.
    pub by_name: HashSet<&'a Edge>,
}

/// Test code: a test or fixture path, or a caller inside a `tests` or `test` module.
fn is_test_code(edge: &Edge) -> bool {
    const FIXTURE_DIRS: [&str; 5] = [
        "fixture",
        "fixtures",
        "__fixtures__",
        "__mocks__",
        "testdata",
    ];
    crate::rules::is_test(edge.path.as_bytes())
        || edge.path.split('/').any(|dir| FIXTURE_DIRS.contains(&dir))
        || edge
            .caller
            .split('.')
            .any(|scope| matches!(scope, "tests" | "test"))
}

/// The edges that mention a term, then those that mention a name the first hop found.
/// Hop 1 matches an edge whose callee or caller is a term or ends in one; hop 2 only the
/// callee, against the names the first 200 edges of hop 1 hold that are not terms already. An
/// edge is listed once.
///
/// A term that a changed definition has as its last segment matches by full path: a name that
/// stands for another known definition (`Definitions::resolve`) is no match, and only a name
/// that stands for no known definition falls back to its last segment. Hop 2 looks for the
/// names hop 1 found in the same way. Each hop lists production code first, then tests and
/// fixtures, each in the order found; the 200 edges that name the next hop are taken before
/// that. Within each of those two groups, hop 2 lists the edges matched by full path before
/// those matched by their last segment only. An edge that neither its callee nor (in hop 1) its
/// caller matched by full path is also in `by_name`.
pub fn expand<'d, 'a: 'd>(
    edges: &'a [Edge],
    terms: &'d [String],
    defs: &'d Definitions,
) -> Expansion<'a> {
    let mut active = Active::new(
        terms.iter().map(String::as_str).collect(),
        defs.changed.iter().map(String::as_str).collect(),
    );
    let mut seen: HashSet<&Edge> = HashSet::new();
    let mut by_name: HashSet<&Edge> = HashSet::new();
    let mut hops: [Vec<&Edge>; 2] = [Vec::new(), Vec::new()];
    for (depth, hop) in hops.iter_mut().enumerate() {
        for edge in edges {
            let callee = active.hit(defs, &edge.callee, &edge.caller);
            let caller = if depth == 0 {
                active.hit(defs, &edge.caller, &edge.caller)
            } else {
                None
            };
            let Some(how) = callee.max(caller) else {
                continue;
            };
            if seen.insert(edge) {
                hop.push(edge);
                if how == Match::Name {
                    by_name.insert(edge);
                }
            }
        }
        let mut names: HashSet<&str> = HashSet::new();
        let mut full: HashSet<&str> = HashSet::new();
        for edge in hop.iter().take(HOP_CARRY) {
            for name in [edge.caller.as_str(), edge.callee.as_str()] {
                if !(name.contains('.') || is_identifier(name)) {
                    continue;
                }
                match defs.resolve(name, &edge.caller) {
                    Some(path) => {
                        // Hop 1 already holds every edge that names a term.
                        if !active.full.contains(path) && !active.names.contains(last_segment(path))
                        {
                            full.insert(path);
                        }
                    }
                    None => {
                        let segment = last_segment(name);
                        if !active.names.contains(segment) && !active.covered.contains(segment) {
                            names.insert(segment);
                        }
                    }
                }
            }
        }
        active = Active::new(names, full);
    }
    let [first, second] = &mut hops;
    first.sort_by_key(|edge| is_test_code(edge));
    second.sort_by_key(|edge| (is_test_code(edge), by_name.contains(edge)));
    Expansion { hops, by_name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(caller: &str, callee: &str, line: usize) -> Edge {
        Edge {
            caller: caller.to_owned(),
            callee: callee.to_owned(),
            path: Arc::from("m.py"),
            line,
        }
    }

    fn terms(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    /// `caller -> callee @line` of each edge in each hop.
    fn hops(edges: &[Edge], words: &[&str]) -> [Vec<String>; 2] {
        let words = terms(words);
        let found = expand(edges, &words, &Definitions::default());
        found.hops.map(|hop| {
            hop.iter()
                .map(|e| format!("{} -> {} @{}", e.caller, e.callee, e.line))
                .collect()
        })
    }

    // Expected values come from the hop loop of the Python helper (python3.13).

    fn payment_edges() -> Vec<Edge> {
        let at = |caller: &str, callee: &str, path: &str, line: usize| Edge {
            path: Arc::from(path),
            ..edge(caller, callee, line)
        };
        vec![
            at(
                "orders.checkout.checkout",
                "orders.pricing.payable_cents",
                "orders/checkout.py",
                4,
            ),
            at(
                "orders.checkout.checkout",
                "gateway.charge",
                "orders/checkout.py",
                5,
            ),
            at(
                "orders.api.submit",
                "orders.checkout.checkout",
                "orders/api.py",
                4,
            ),
            at(
                "analytics.report.report",
                "payable_cents",
                "analytics/report.py",
                5,
            ),
            at(
                "tests.test_order.test_empty",
                "orders.pricing.payable_cents",
                "tests/test_order.py",
                4,
            ),
        ]
    }

    #[test]
    fn hop_one_matches_the_last_segment_of_the_callee_and_hop_two_follows_the_callers() {
        let edges = payment_edges();
        let words = terms(&["payable_cents", "pricing"]);
        let found = expand(&edges, &words, &Definitions::default());
        let first: Vec<_> = found.hops[0]
            .iter()
            .map(|e| (&*e.caller, &*e.callee, &*e.path, e.line))
            .collect();
        assert_eq!(
            first,
            [
                (
                    "orders.checkout.checkout",
                    "orders.pricing.payable_cents",
                    "orders/checkout.py",
                    4
                ),
                (
                    "analytics.report.report",
                    "payable_cents",
                    "analytics/report.py",
                    5
                ),
                (
                    "tests.test_order.test_empty",
                    "orders.pricing.payable_cents",
                    "tests/test_order.py",
                    4
                ),
            ]
        );
        let second: Vec<_> = found.hops[1].iter().map(|e| &*e.caller).collect();
        assert_eq!(second, ["orders.api.submit"]);
    }

    #[test]
    fn hop_one_also_matches_the_caller() {
        let edges = [edge("m.report", "x.f", 1), edge("m.other", "y.g", 2)];
        assert_eq!(
            hops(&edges, &["report"]),
            [vec!["m.report -> x.f @1"], vec![]]
        );
    }

    #[test]
    fn hop_two_matches_only_the_callee() {
        // Hop 1 holds (m.a -> alpha); its names give `a`. (m.alpha2 -> m.b) and
        // (m.b -> c) mention nothing new, (m.q -> m.a) ends in `a`.
        let edges = [
            edge("m.a", "alpha", 1),
            edge("m.alpha2", "m.b", 2),
            edge("m.q", "m.a", 3),
            edge("m.b", "c", 4),
        ];
        assert_eq!(
            hops(&edges, &["alpha"]),
            [vec!["m.a -> alpha @1"], vec!["m.q -> m.a @3"]]
        );
        // A caller that is an active name does not count in hop 2.
        let edges = [
            edge("m.a", "x", 1),
            edge("m.a", "y", 2),
            edge("a.run", "z", 3),
        ];
        assert_eq!(hops(&edges, &["x"]), [vec!["m.a -> x @1"], vec![]]);
    }

    #[test]
    fn the_next_hop_never_lists_an_edge_again() {
        let edges = [
            edge("m.a", "alpha", 1),
            edge("m.a", "alpha", 1),
            edge("m.a", "alpha", 2),
        ];
        assert_eq!(
            hops(&edges, &["alpha"]),
            [vec!["m.a -> alpha @1", "m.a -> alpha @2"], vec![]]
        );
    }

    #[test]
    fn only_the_first_200_edges_of_hop_one_name_the_next_hop() {
        let mut edges: Vec<Edge> = (0..250)
            .map(|i| edge(&format!("m.c{i}"), "a.target", i))
            .collect();
        edges.push(edge("m.zz", "m.c199", 1000));
        edges.push(edge("m.zz", "m.c200", 1001));
        edges.push(edge("m.zz", "m.c0", 1002));
        let found = hops(&edges, &["target"]);
        assert_eq!(found[0].len(), 250);
        assert_eq!(found[1], ["m.zz -> m.c199 @1000", "m.zz -> m.c0 @1002"]);
    }

    #[test]
    fn a_module_level_caller_makes_its_module_name_active() {
        let edges = [
            edge("orders.api", "x", 1),
            edge("m.q", "api", 2),
            edge("m.q", "api.foo", 3),
        ];
        assert_eq!(
            hops(&edges, &["x"]),
            [vec!["orders.api -> x @1"], vec!["m.q -> api @2"]]
        );
    }

    #[test]
    fn a_name_that_is_not_an_identifier_and_has_no_dot_stays_out() {
        let edges = [
            edge("old name", "x", 1),
            edge("m.p", "old name", 2),
            edge("m.p", "other", 3),
        ];
        assert_eq!(hops(&edges, &["x"]), [vec!["old name -> x @1"], vec![]]);
    }

    #[test]
    fn a_term_equal_to_the_whole_callee_matches() {
        let edges = [edge("m.a", "a.b.c", 1), edge("m.a", "z.b.c", 2)];
        assert_eq!(
            hops(&edges, &["a.b.c"]),
            [vec!["m.a -> a.b.c @1"], vec!["m.a -> z.b.c @2"]]
        );
    }

    #[test]
    fn no_terms_or_no_edges_give_two_empty_hops() {
        let none: [Vec<String>; 2] = [vec![], vec![]];
        assert_eq!(hops(&[], &["x"]), none);
        assert_eq!(hops(&[edge("m", "x", 1)], &[]), none);
    }

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    /// Like `hops`, with the full paths of the changed definitions and of every definition.
    fn hops_with(
        edges: &[Edge],
        words: &[&str],
        changed: &[&str],
        all: &[&str],
    ) -> [Vec<String>; 2] {
        let words = terms(words);
        let defs = Definitions {
            changed: set(changed),
            all: set(all),
        };
        expand(edges, &words, &defs).hops.map(|hop| {
            hop.iter()
                .map(|e| format!("{} -> {} @{}", e.caller, e.callee, e.line))
                .collect()
        })
    }

    #[test]
    fn a_same_named_definition_in_another_module_is_not_in_hop_one() {
        let edges = [
            edge("m.a", "pricing.pay", 1),
            edge("legacy.old", "legacy.pay", 2),
            edge("legacy.pay", "x", 3),
            edge("pricing.pay", "y", 4),
        ];
        let all = ["pricing.pay", "legacy.pay", "legacy.old", "m.a"];
        assert_eq!(
            hops_with(&edges, &["pay"], &["pricing.pay"], &all),
            [vec!["m.a -> pricing.pay @1", "pricing.pay -> y @4"], vec![]]
        );
    }

    #[test]
    fn a_name_that_names_no_known_definition_falls_back_to_its_last_segment() {
        // `obj.pay` has a receiver nobody resolved, and no file read defines `lib.pay`.
        let edges = [edge("m.a", "obj.pay", 1), edge("m.b", "lib.pay", 2)];
        let all = ["pricing.pay", "m.a", "m.b"];
        assert_eq!(
            hops_with(&edges, &["pay"], &["pricing.pay"], &all),
            [vec!["m.a -> obj.pay @1", "m.b -> lib.pay @2"], vec![]]
        );
    }

    #[test]
    fn edges_matched_by_their_last_segment_only_are_marked() {
        // Hop 1: the changed `pricing.pay` by full path as callee (1) and as caller (4), a
        // call on an unknown receiver (2), and a term with no changed definition (3). Hop 2:
        // `m.a` by full path (5), and `go` from `obj.go`, which names no definition (6).
        let edges = [
            edge("m.a", "pricing.pay", 1),
            edge("m.b", "obj.pay", 2),
            edge("m.c", "clock.tick", 3),
            edge("pricing.pay", "obj.go", 4),
            edge("z.q", "m.a", 5),
            edge("z.s", "w.go", 6),
        ];
        let words = terms(&["pay", "tick"]);
        let defs = Definitions {
            changed: set(&["pricing.pay"]),
            all: set(&["pricing.pay", "m.a", "m.b", "m.c", "z.q", "z.s"]),
        };
        let found = expand(&edges, &words, &defs);
        let lines = |hop: &[&Edge]| hop.iter().map(|e| e.line).collect::<Vec<_>>();
        assert_eq!(lines(&found.hops[0]), [1, 2, 3, 4]);
        assert_eq!(lines(&found.hops[1]), [5, 6]);
        let mut marked: Vec<usize> = found.by_name.iter().map(|e| e.line).collect();
        marked.sort_unstable();
        assert_eq!(marked, [2, 3, 6]);
    }

    #[test]
    fn a_plain_callee_resolves_against_the_scopes_around_its_caller() {
        // `report.f` calls its own module's `pay`, `pricing.g` the changed one, and no scope
        // around `n.h` defines a `pay`.
        let edges = [
            edge("report.f", "pay", 1),
            edge("pricing.g", "pay", 2),
            edge("n.h", "pay", 3),
        ];
        let all = ["pricing.pay", "report.pay", "report.f", "pricing.g", "n.h"];
        assert_eq!(
            hops_with(&edges, &["pay"], &["pricing.pay"], &all),
            [vec!["pricing.g -> pay @2", "n.h -> pay @3"], vec![]]
        );
    }

    #[test]
    fn a_term_without_a_changed_definition_still_matches_every_last_segment() {
        let edges = [edge("m.a", "pricing.pay", 1), edge("m.b", "legacy.pay", 2)];
        let all = ["pricing.pay", "legacy.pay", "m.a", "m.b"];
        assert_eq!(
            hops_with(&edges, &["pay"], &[], &all),
            [
                vec!["m.a -> pricing.pay @1", "m.b -> legacy.pay @2"],
                vec![]
            ]
        );
    }

    #[test]
    fn hop_two_follows_the_full_paths_that_hop_one_found() {
        // Hop 1 holds `m.a`. Hop 2 lists its callers and a call on an unknown receiver, not
        // the callers of `other.a`.
        let edges = [
            edge("m.a", "pricing.pay", 1),
            edge("z.q", "m.a", 2),
            edge("z.r", "other.a", 3),
            edge("z.s", "obj.a", 4),
        ];
        let all = ["pricing.pay", "m.a", "other.a", "z.q", "z.r", "z.s"];
        assert_eq!(
            hops_with(&edges, &["pay"], &["pricing.pay"], &all),
            [
                vec!["m.a -> pricing.pay @1"],
                vec!["z.q -> m.a @2", "z.s -> obj.a @4"]
            ]
        );
    }

    #[test]
    fn hop_two_lists_full_path_matches_before_last_segment_matches() {
        // Hop 1 names `m.a` by full path and `go` from a call on an unknown receiver. In hop 2
        // the callers of `m.a` come first, then the edges that only matched `go`, each kind in
        // the order found and production code before tests.
        let at = |caller: &str, callee: &str, path: &str, line: usize| Edge {
            path: Arc::from(path),
            ..edge(caller, callee, line)
        };
        let edges = [
            at("m.a", "pricing.pay", "m.py", 1),
            at("pricing.pay", "obj.go", "m.py", 2),
            at("z.s", "w.go", "z.py", 3),
            at("tests.t.check", "m.a", "tests/t.py", 4),
            at("z.t", "v.go", "z.py", 5),
            at("z.q", "m.a", "z.py", 6),
            at("tests.t.run", "u.go", "tests/t.py", 7),
            at("z.r", "m.a", "z.py", 8),
        ];
        let words = terms(&["pay"]);
        let defs = Definitions {
            changed: set(&["pricing.pay"]),
            all: set(&["pricing.pay", "m.a", "z.q", "z.r", "z.s", "z.t"]),
        };
        let found = expand(&edges, &words, &defs);
        let lines: Vec<usize> = found.hops[1].iter().map(|e| e.line).collect();
        assert_eq!(lines, [6, 8, 3, 5, 4, 7]);
    }

    #[test]
    fn production_code_comes_before_tests_and_fixtures() {
        let at = |caller: &str, path: &str, line: usize| Edge {
            path: Arc::from(path),
            ..edge(caller, "x", line)
        };
        let edges = [
            at("tests.t.check", "tests/t.rs", 1),
            at("crate.m.tests.check", "src/m.rs", 2),
            at("f.run", "spec/fixtures/f.py", 3),
            at("crate.m.run", "src/m.rs", 4),
            at("pkg.helper", "pkg/testdata/a.go", 5),
            at("crate.n.go", "src/n.rs", 6),
        ];
        let words = terms(&["x"]);
        let found = expand(&edges, &words, &Definitions::default());
        let lines: Vec<usize> = found.hops[0].iter().map(|e| e.line).collect();
        assert_eq!(lines, [4, 6, 1, 2, 3, 5]);
    }

    #[test]
    fn identifiers_follow_python_rules() {
        for ok in ["a", "_", "_x1", "é", "名前", "A_b"] {
            assert!(is_identifier(ok), "{ok}");
        }
        for bad in ["", "1a", "old name", "a-b", "a.b", "a b", "\u{1f600}"] {
            assert!(!is_identifier(bad), "{bad}");
        }
    }

    #[test]
    fn a_panic_while_extracting_is_a_parse_failure() {
        let panicked: Result<(), ParseFailure> = guarded(|| panic!("boom"));
        assert_eq!(panicked, Err(ParseFailure::Panic));
        assert_eq!(guarded(|| Ok(1)), Ok(1));
    }

    #[test]
    fn parsing_gives_up_after_the_time_limit() {
        let line = "value = compute(1, 2, 3)\n";
        let big = line.repeat(20_000);
        let hurried = Limits {
            parse_timeout: Duration::ZERO,
            ..Limits::default()
        };
        assert_eq!(
            extract_with(Lang::Python, "m.py", &big, &hurried).err(),
            Some(ParseFailure::Timeout)
        );
        let patient = Limits {
            parse_timeout: Duration::from_secs(60),
            ..Limits::default()
        };
        let small = line.repeat(500);
        let done = extract_with(Lang::Python, "m.py", &small, &patient).expect("parses");
        assert_eq!(done.edges.len(), 500);
    }

    #[test]
    fn spans_that_cover_a_changed_line_are_named_in_order() {
        let span = |name: &str, start, end| FunctionSpan {
            name: name.to_owned(),
            qualified: format!("mod.{name}"),
            start,
            end,
        };
        let all = [span("C", 1, 10), span("m", 3, 5), span("n", 7, 10)];
        let names = |regions: &[(u64, u64)]| -> Vec<String> {
            enclosing(&all, regions)
                .into_iter()
                .map(|f| f.name.clone())
                .collect()
        };
        assert_eq!(names(&[(4, 4)]), ["C", "m"]);
        assert_eq!(names(&[(5, 7)]), ["C", "m", "n"]);
        assert_eq!(names(&[(11, 20), (6, 6)]), ["C"]);
        assert!(enclosing(&all, &[]).is_empty());
    }

    #[test]
    fn a_file_extension_picks_the_grammar_and_the_report_key() {
        let rows = [
            ("a/b.py", Lang::Python, "python"),
            ("a/b.js", Lang::JavaScript, "javascript"),
            ("a/b.jsx", Lang::JavaScript, "javascript"),
            ("a/b.mjs", Lang::JavaScript, "javascript"),
            ("a/b.cjs", Lang::JavaScript, "javascript"),
            ("a/b.ts", Lang::TypeScript, "typescript"),
            ("a/b.mts", Lang::TypeScript, "typescript"),
            ("a/b.cts", Lang::TypeScript, "typescript"),
            ("a/b.tsx", Lang::Tsx, "typescript"),
            ("a/b.go", Lang::Go, "go"),
            ("src/b.rs", Lang::Rust, "rust"),
        ];
        for (path, lang, key) in rows {
            let found = Lang::of_path(path.as_bytes());
            assert_eq!(found, Some(lang), "{path}");
            assert_eq!(lang.name(), key, "{path}");
        }
        for path in [
            "a/b.pyc", "b.PY", "b.json", "ts", "a.b/c", "a/b.gox", "b.RS", "a/b.rlib", "",
        ] {
            assert_eq!(Lang::of_path(path.as_bytes()), None, "{path}");
        }
    }
}
