//! Call candidates from syntax trees. Syntactic only: a name is matched to an import alias,
//! never to a runtime binding.
//!
//! A source file is parsed under a time limit, walked without recursion under a depth limit,
//! and the whole extraction runs inside `catch_unwind`. A file that fails any of these counts
//! as a parse error and contributes nothing, so one hostile file cannot stop a review.

use std::ops::ControlFlow;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Serialize, Serializer};
use tree_sitter::{Language, ParseOptions, ParseState, Parser, Tree};

mod expand;
mod go;
mod js;
mod python;
mod rust;

pub(crate) use expand::last_segment;
pub use expand::{Definitions, Expansion, expand};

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

#[cfg(test)]
mod tests {
    use super::*;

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
