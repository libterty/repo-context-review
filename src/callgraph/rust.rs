//! Rust: `use` aliases, scopes and call edges from a tree-sitter tree.
//!
//! A file's module id comes from its path: `src/a/b.rs` and `src/a/b/mod.rs` are `crate.a.b`,
//! `src/lib.rs` and `src/main.rs` are `crate`. A crate below another directory is named by that
//! directory (`crates/x/src/y.rs` is `crates.x.y`), and a file outside any `src/` is a crate
//! root of its own (`tests/cli.rs` is `tests.cli`). Inline `mod` blocks add their name.
//!
//! A callee path is resolved syntactically: `crate::`, `self::`, `super::` and `Self::` against
//! the module and `impl` the call is in, and the first segment against the `use` declarations
//! of that module. Nothing else is resolved: a method call keeps its receiver as written (only
//! `self.m()` becomes the `impl` type's method), so trait dispatch through generics or `dyn`
//! is not followed. Calls inside macro invocations (`println!`, `assert_eq!`, `vec!`) are not
//! seen, because the grammar leaves macro arguments as tokens. A closure's calls belong to the
//! function it is written in. `Some(..)`, `Ok(..)` and `Err(..)` build values and are no calls.
//!
//! The walk state (`Walker` and its frames) and the two walks are driven from here; the rest
//! lives in submodules by topic: `scopes` (the module, caller and `impl` type the walk is in),
//! `paths` (path segments and their resolution), `imports` (the first walk, the `use` table)
//! and `calls` (the second walk, functions and call edges).

use std::collections::HashMap;
use std::sync::Arc;

use tree_sitter::Node;

use super::{Edge, Extract, FunctionSpan, Lang, Limits, ParseFailure};

mod calls;
mod imports;
mod paths;
mod scopes;

#[derive(Debug, Default)]
pub(super) struct Analysis {
    pub extract: Extract,
    /// Per module id, the names its `use` declarations bind and the paths they stand for.
    #[cfg_attr(not(test), allow(dead_code))]
    pub aliases: HashMap<String, HashMap<String, String>>,
}

pub(super) fn analyze(path: &str, source: &str, limits: &Limits) -> Result<Analysis, ParseFailure> {
    let tree = super::parse(Lang::Rust, source, limits)?;
    let root = tree.root_node();
    let mut walker = Walker::new(path, source.as_bytes());
    // Imports first, so a call above the `use` that binds its name still resolves.
    walk(root, limits.max_depth, |node, entering| {
        walker.imports(node, entering)
    })?;
    walk(root, limits.max_depth, |node, entering| {
        walker.calls(node, entering)
    })?;
    Ok(walker.finish())
}

/// The crate root id and the module id of a file.
fn module_id(path: &str) -> (String, String) {
    let stem = path.strip_suffix(".rs").unwrap_or(path);
    let segments: Vec<&str> = stem.split('/').filter(|s| !s.is_empty()).collect();
    let (root, mut inner): (&[&str], Vec<&str>) = match segments.iter().rposition(|s| *s == "src") {
        Some(at) if at + 1 < segments.len() => (
            segments.get(..at).unwrap_or_default(),
            segments.get(at + 1..).unwrap_or_default().to_vec(),
        ),
        _ => {
            let mut whole = segments.clone();
            if whole.len() > 1 && whole.last() == Some(&"mod") {
                whole.pop();
            }
            let id = whole.join(".");
            return (id.clone(), id);
        }
    };
    if matches!(inner.as_slice(), ["lib"] | ["main"]) || inner.last() == Some(&"mod") {
        inner.pop();
    }
    let root = if root.is_empty() {
        "crate".to_owned()
    } else {
        root.join(".")
    };
    let module = std::iter::once(root.as_str())
        .chain(inner)
        .collect::<Vec<_>>()
        .join(".");
    (root, module)
}

/// Visits every node, without recursion: `visit(node, true)` on the way down and
/// `visit(node, false)` on the way back up.
fn walk<'t>(
    root: Node<'t>,
    max_depth: usize,
    mut visit: impl FnMut(Node<'t>, bool),
) -> Result<(), ParseFailure> {
    let mut cursor = root.walk();
    let mut depth = 0usize;
    'walk: loop {
        let node = cursor.node();
        visit(node, true);
        if node.child_count() > 0 {
            if depth >= max_depth {
                return Err(ParseFailure::TooDeep);
            }
            if cursor.goto_first_child() {
                depth += 1;
                continue;
            }
        }
        loop {
            visit(cursor.node(), false);
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                return Ok(());
            }
            depth -= 1;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Module,
    /// An `impl` or a `trait`.
    Type,
    Function,
}

/// An enclosing item, innermost last.
struct Frame {
    kind: Kind,
    name: String,
    /// For a type: the module id it is in, then its name.
    qualified: String,
}

struct Walker<'s> {
    source: &'s [u8],
    path: Arc<str>,
    root: String,
    file_module: String,
    frames: Vec<Frame>,
    aliases: HashMap<String, HashMap<String, String>>,
    edges: Vec<Edge>,
    functions: Vec<FunctionSpan>,
}

fn frame_kind(node: Node<'_>) -> Option<Kind> {
    match node.kind() {
        "mod_item" => Some(Kind::Module),
        "impl_item" | "trait_item" => Some(Kind::Type),
        "function_item" | "function_signature_item" => Some(Kind::Function),
        _ => None,
    }
}

impl<'s> Walker<'s> {
    fn new(path: &str, source: &'s [u8]) -> Self {
        let (root, file_module) = module_id(path);
        Walker {
            source,
            path: Arc::from(path),
            root,
            file_module,
            frames: Vec::new(),
            aliases: HashMap::new(),
            edges: Vec::new(),
            functions: Vec::new(),
        }
    }

    fn finish(self) -> Analysis {
        Analysis {
            extract: Extract {
                edges: self.edges,
                functions: self.functions,
            },
            aliases: self.aliases,
        }
    }

    fn text(&self, node: Node<'_>) -> &'s str {
        node.utf8_text(self.source).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn run(path: &str, source: &str) -> Analysis {
        analyze(path, source, &Limits::default()).expect("parses")
    }

    /// The `use` table of one module, sorted.
    pub(super) fn imports(module: &str, source: &str) -> Vec<(String, String)> {
        let mut found: Vec<_> = run("src/a/b.rs", source)
            .aliases
            .remove(module)
            .unwrap_or_default()
            .into_iter()
            .collect();
        found.sort();
        found
    }

    pub(super) fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    /// `caller -> callee @line`, in the order the edges were found.
    pub(super) fn edges(path: &str, source: &str) -> Vec<String> {
        run(path, source)
            .extract
            .edges
            .iter()
            .map(|e| format!("{} -> {} @{}", e.caller, e.callee, e.line))
            .collect()
    }

    #[test]
    fn module_ids_follow_the_file_layout() {
        let rows = [
            ("src/lib.rs", "crate", "crate"),
            ("src/main.rs", "crate", "crate"),
            ("src/a.rs", "crate", "crate.a"),
            ("src/a/mod.rs", "crate", "crate.a"),
            ("src/a/b.rs", "crate", "crate.a.b"),
            ("crates/x/src/lib.rs", "crates.x", "crates.x"),
            ("crates/x/src/y.rs", "crates.x", "crates.x.y"),
            ("tests/cli.rs", "tests.cli", "tests.cli"),
            ("tests/common/mod.rs", "tests.common", "tests.common"),
            ("build.rs", "build", "build"),
        ];
        for (path, root, module) in rows {
            assert_eq!(
                module_id(path),
                (root.to_owned(), module.to_owned()),
                "{path}"
            );
        }
    }

    #[test]
    fn a_file_outside_src_is_its_own_crate_root() {
        let source = "use repo::callgraph;\nfn t() { callgraph::extract(); crate::helper(); }\n";
        assert_eq!(
            edges("tests/cli.rs", source),
            [
                "tests.cli.t -> repo.callgraph.extract @2",
                "tests.cli.t -> tests.cli.helper @2",
            ]
        );
    }

    #[test]
    fn a_syntax_error_is_a_failure() {
        assert_eq!(
            analyze("src/a.rs", "fn f( {", &Limits::default()).err(),
            Some(ParseFailure::Syntax)
        );
    }

    #[test]
    fn a_deeply_nested_tree_is_too_deep_and_walked_without_recursion() {
        let source = format!(
            "fn f() {{\n{}x(){}\n}}\n",
            "(|| {".repeat(600),
            "})();".repeat(600)
        );
        assert_eq!(
            analyze("src/a.rs", &source, &Limits::default()).err(),
            Some(ParseFailure::TooDeep)
        );
    }
}
