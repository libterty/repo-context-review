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

use std::collections::HashMap;
use std::sync::Arc;

use tree_sitter::Node;

use super::{Edge, Extract, FunctionSpan, Lang, Limits, ParseFailure};

/// The prelude's variant constructors: written like calls, never a function.
const CONSTRUCTORS: [&str; 3] = ["Some", "Ok", "Err"];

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

/// Looks through parentheses: `(f)(x)` calls a plain name.
fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" && node.named_child_count() == 1 {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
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

    /// The module id the walk is in: the file's, then the inline modules around it.
    fn module(&self) -> String {
        let mut module = self.file_module.clone();
        for frame in self.frames.iter().filter(|f| f.kind == Kind::Module) {
            module.push('.');
            module.push_str(&frame.name);
        }
        module
    }

    /// The caller: the module id, then every enclosing module, type and function by name.
    fn caller(&self) -> String {
        let mut caller = self.file_module.clone();
        for frame in self.frames.iter().filter(|f| !f.name.is_empty()) {
            caller.push('.');
            caller.push_str(&frame.name);
        }
        caller
    }

    /// The type of the innermost `impl` or `trait`, qualified by its module.
    fn self_type(&self) -> Option<&str> {
        self.frames
            .iter()
            .rev()
            .find(|f| f.kind == Kind::Type && !f.name.is_empty())
            .map(|f| f.qualified.as_str())
    }

    fn push_frame(&mut self, node: Node<'_>, kind: Kind) {
        let name = match kind {
            Kind::Type if node.kind() == "impl_item" => node
                .child_by_field_name("type")
                .and_then(|t| self.type_name(t))
                .unwrap_or_default(),
            _ => node
                .child_by_field_name("name")
                .map(|n| self.text(n))
                .unwrap_or_default(),
        };
        let qualified = format!("{}.{name}", self.module());
        self.frames.push(Frame {
            kind,
            name: name.to_owned(),
            qualified,
        });
    }

    /// The name of an `impl`'s type: `Cart`, `Cart<T>`, `a::Cart`, `&Cart` all name `Cart`.
    fn type_name(&self, mut node: Node<'_>) -> Option<&'s str> {
        loop {
            node = match node.kind() {
                "type_identifier" | "identifier" => return Some(self.text(node)),
                "generic_type" => node.child_by_field_name("type")?,
                "scoped_type_identifier" | "scoped_identifier" => {
                    node.child_by_field_name("name")?
                }
                "reference_type" | "pointer_type" => node.child_by_field_name("type")?,
                _ => return None,
            };
        }
    }

    /// The segments of a path: `a::b::c`, `crate::x`, `super::super::y`, `Vec::<u8>::new`.
    /// `None` for a path that starts at a qualified type (`<T as Trait>::f`) or a macro variable.
    fn segments(&self, mut node: Node<'_>) -> Option<Vec<&'s str>> {
        let mut parts = Vec::new();
        loop {
            match node.kind() {
                "scoped_identifier" | "scoped_type_identifier" => {
                    parts.push(self.text(node.child_by_field_name("name")?));
                    match node.child_by_field_name("path") {
                        Some(path) => node = path,
                        // `::name`: an absolute path, kept as it is written.
                        None => break,
                    }
                }
                "generic_type" => node = node.child_by_field_name("type")?,
                "identifier" | "type_identifier" | "crate" | "self" | "super" => {
                    parts.push(self.text(node));
                    break;
                }
                _ => return None,
            }
        }
        parts.reverse();
        Some(parts)
    }

    /// A path as a dotted name: `crate`, `self`, `super` and `Self` replaced by what they stand
    /// for in `module`, and a first segment that a `use` of `module` binds replaced by its path.
    fn resolve(&self, module: &str, segments: &[&str]) -> String {
        let (head, rest): (String, &[&str]) = match segments {
            ["crate", rest @ ..] => (self.root.clone(), rest),
            ["self", rest @ ..] => (module.to_owned(), rest),
            ["super", ..] => {
                let ups = segments.iter().take_while(|s| **s == "super").count();
                let mut base = module.to_owned();
                for _ in 0..ups {
                    match base.rfind('.') {
                        Some(at) if at >= self.root.len() => base.truncate(at),
                        _ => break,
                    }
                }
                (base, segments.get(ups..).unwrap_or_default())
            }
            ["Self", rest @ ..] => match self.self_type() {
                Some(own) => (own.to_owned(), rest),
                None => ("Self".to_owned(), rest),
            },
            [first, rest @ ..] => match self.aliases.get(module).and_then(|m| m.get(*first)) {
                Some(target) => (target.clone(), rest),
                None => ((*first).to_owned(), rest),
            },
            [] => (String::new(), &[]),
        };
        let mut name = head;
        for part in rest {
            if !name.is_empty() {
                name.push('.');
            }
            name.push_str(part);
        }
        name
    }

    fn track_frames(&mut self, node: Node<'_>, entering: bool) {
        if let Some(kind) = frame_kind(node) {
            if entering {
                self.push_frame(node, kind);
            } else {
                self.frames.pop();
            }
        }
    }

    /// First walk: the names every `use` declaration binds, per module.
    fn imports(&mut self, node: Node<'_>, entering: bool) {
        self.track_frames(node, entering);
        if !entering || node.kind() != "use_declaration" {
            return;
        }
        let Some(argument) = node.child_by_field_name("argument") else {
            return;
        };
        let module = self.module();
        let mut pending: Vec<(Vec<&'s str>, Node<'_>)> = vec![(Vec::new(), argument)];
        while let Some((prefix, item)) = pending.pop() {
            match item.kind() {
                "use_list" => {
                    let mut cursor = item.walk();
                    for child in item.named_children(&mut cursor) {
                        pending.push((prefix.clone(), child));
                    }
                }
                "scoped_use_list" => {
                    let mut inner = prefix.clone();
                    if let Some(path) = item.child_by_field_name("path") {
                        match self.segments(path) {
                            Some(parts) => inner.extend(parts),
                            None => continue,
                        }
                    }
                    if let Some(list) = item.child_by_field_name("list") {
                        pending.push((inner, list));
                    }
                }
                "use_as_clause" => {
                    let alias = item.child_by_field_name("alias").map(|a| self.text(a));
                    let path = item.child_by_field_name("path");
                    if let (Some(alias), Some(path)) = (alias, path) {
                        self.bind(&module, &prefix, path, Some(alias));
                    }
                }
                "use_wildcard" => {}
                _ => self.bind(&module, &prefix, item, None),
            }
        }
    }

    /// Binds the last segment of `prefix` + `path`, or `alias`, to the resolved path.
    fn bind(&mut self, module: &str, prefix: &[&'s str], path: Node<'_>, alias: Option<&str>) {
        let Some(parts) = self.segments(path) else {
            return;
        };
        let mut full: Vec<&str> = prefix.iter().copied().chain(parts).collect();
        // `use a::b::{self}` binds `b`.
        if full.len() > 1 && full.last() == Some(&"self") {
            full.pop();
        }
        let name = match alias {
            Some(alias) => alias,
            None => full.last().copied().unwrap_or_default(),
        };
        if matches!(name, "" | "_" | "crate" | "self" | "super") {
            return;
        }
        let target = self.resolve(module, &full);
        self.aliases
            .entry(module.to_owned())
            .or_default()
            .entry(name.to_owned())
            .or_insert(target);
    }

    /// Second walk: functions and call edges.
    fn calls(&mut self, node: Node<'_>, entering: bool) {
        self.track_frames(node, entering);
        if !entering {
            return;
        }
        match node.kind() {
            "function_item" | "function_signature_item" => {
                let name = self
                    .frames
                    .last()
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                self.functions.push(FunctionSpan {
                    name,
                    qualified: self.caller(),
                    start: node.start_position().row + 1,
                    end: node.end_position().row + 1,
                });
            }
            "call_expression" => self.call(node),
            _ => {}
        }
    }

    /// An edge for a call of a name, a path or a method on a name, `self` or a field chain of
    /// one. A call on anything else (`f()()`, `x[0].m()`, `a().b()`) has no edge of its own;
    /// its parts are still visited.
    fn call(&mut self, node: Node<'_>) {
        let Some(mut function) = node.child_by_field_name("function").map(unparenthesized) else {
            return;
        };
        if function.kind() == "generic_function" {
            match function.child_by_field_name("function") {
                Some(inner) => function = inner,
                None => return,
            }
        }
        let module = self.module();
        let callee = match function.kind() {
            "identifier" => {
                let name = self.text(function);
                if CONSTRUCTORS.contains(&name) {
                    return;
                }
                self.resolve(&module, &[name])
            }
            "scoped_identifier" => match self.segments(function) {
                Some(parts) => self.resolve(&module, &parts),
                None => return,
            },
            "field_expression" => match self.method(function) {
                Some(callee) => callee,
                None => return,
            },
            _ => return,
        };
        self.edges.push(Edge {
            caller: self.caller(),
            callee,
            path: Arc::clone(&self.path),
            line: node.start_position().row + 1,
        });
    }

    /// `a.b.m` as written; `self.m` as the method of the `impl` type.
    fn method(&self, function: Node<'_>) -> Option<String> {
        let mut tail: Vec<&str> = Vec::new();
        let mut at = function;
        while at.kind() == "field_expression" {
            tail.push(self.text(at.child_by_field_name("field")?));
            at = unparenthesized(at.child_by_field_name("value")?);
        }
        let base = match at.kind() {
            "self" if tail.len() == 1 => self.self_type().unwrap_or("self"),
            "identifier" | "self" => self.text(at),
            _ => return None,
        };
        let mut callee = base.to_owned();
        for part in tail.iter().rev() {
            callee.push('.');
            callee.push_str(part);
        }
        Some(callee)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(path: &str, source: &str) -> Analysis {
        analyze(path, source, &Limits::default()).expect("parses")
    }

    /// The `use` table of one module, sorted.
    fn imports(module: &str, source: &str) -> Vec<(String, String)> {
        let mut found: Vec<_> = run("src/a/b.rs", source)
            .aliases
            .remove(module)
            .unwrap_or_default()
            .into_iter()
            .collect();
        found.sort();
        found
    }

    fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    /// `caller -> callee @line`, in the order the edges were found.
    fn edges(path: &str, source: &str) -> Vec<String> {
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
    fn use_declarations_bind_their_last_segment_or_alias() {
        let source = "use crate::pricing;\n\
                      use crate::pricing::payable as due;\n\
                      use super::sibling::{self, f, g as h, deep::{x}};\n\
                      use self::inner::Thing;\n\
                      use std::collections::HashMap;\n\
                      use serde::*;\n\
                      use other as _;\n";
        assert_eq!(
            imports("crate.a.b", source),
            pairs(&[
                ("HashMap", "std.collections.HashMap"),
                ("Thing", "crate.a.b.inner.Thing"),
                ("due", "crate.pricing.payable"),
                ("f", "crate.a.sibling.f"),
                ("h", "crate.a.sibling.g"),
                ("pricing", "crate.pricing"),
                ("sibling", "crate.a.sibling"),
                ("x", "crate.a.sibling.deep.x"),
            ])
        );
    }

    #[test]
    fn a_use_renamed_to_underscore_binds_no_name() {
        let found = run("src/a/b.rs", "use a::b as _;\n");
        assert!(found.aliases.is_empty(), "{:?}", found.aliases);
    }

    #[test]
    fn a_self_import_renamed_in_a_list_binds_the_alias_to_the_list_path() {
        assert_eq!(
            imports("crate.a.b", "use a::{self as c};\n"),
            pairs(&[("c", "a")])
        );
    }

    #[test]
    fn a_use_in_an_inline_module_belongs_to_that_module() {
        let source = "fn top() {}\nmod tests {\n    use super::top;\n    fn t() { top(); }\n}\n";
        assert_eq!(
            imports("crate.a.b.tests", source),
            pairs(&[("top", "crate.a.b.top")])
        );
        assert_eq!(
            edges("src/a/b.rs", source),
            ["crate.a.b.tests.t -> crate.a.b.top @4"]
        );
    }

    #[test]
    fn calls_resolve_crate_self_super_and_imported_paths() {
        let source = "use crate::pricing;\n\
                      use crate::pricing::payable as due;\n\
                      fn f() {\n\
                      \tpricing::payable(1);\n\
                      \tdue(2);\n\
                      \tcrate::x::y();\n\
                      \tself::local();\n\
                      \tsuper::up();\n\
                      \tsuper::super::top();\n\
                      \tstd::fs::read(p);\n\
                      \tbare();\n\
                      }\n";
        assert_eq!(
            edges("src/a/b.rs", source),
            [
                "crate.a.b.f -> crate.pricing.payable @4",
                "crate.a.b.f -> crate.pricing.payable @5",
                "crate.a.b.f -> crate.x.y @6",
                "crate.a.b.f -> crate.a.b.local @7",
                "crate.a.b.f -> crate.a.up @8",
                "crate.a.b.f -> crate.top @9",
                "crate.a.b.f -> std.fs.read @10",
                "crate.a.b.f -> bare @11",
            ]
        );
    }

    #[test]
    fn super_never_climbs_above_the_crate_root() {
        let source = "fn f() { super::super::x(); }\n";
        assert_eq!(edges("src/a.rs", source), ["crate.a.f -> crate.x @1"]);
    }

    #[test]
    fn methods_are_credited_to_their_impl_type_and_self_calls_resolve_to_it() {
        let source = "struct Cart;\n\
                      impl Cart {\n\
                      \tfn new() -> Self { Self::make() }\n\
                      \tfn total(&self) { self.sum(); self.items.len(); }\n\
                      }\n\
                      impl Display for Cart {\n\
                      \tfn fmt(&self) { write_it(); }\n\
                      }\n\
                      impl<T> Wrapper<T> { fn w() { g(); } }\n\
                      trait Price { fn price(&self) { self.base(); } fn base(&self); }\n";
        assert_eq!(
            edges("src/cart.rs", source),
            [
                "crate.cart.Cart.new -> crate.cart.Cart.make @3",
                "crate.cart.Cart.total -> crate.cart.Cart.sum @4",
                "crate.cart.Cart.total -> self.items.len @4",
                "crate.cart.Cart.fmt -> write_it @7",
                "crate.cart.Wrapper.w -> g @9",
                "crate.cart.Price.price -> crate.cart.Price.base @10",
            ]
        );
    }

    #[test]
    fn associated_functions_resolve_through_the_imported_type() {
        let source = "use crate::cart::Cart;\nfn f() {\n\tCart::new();\n\tVec::<u8>::new();\n\tparse::<u32>(s);\n}\n";
        assert_eq!(
            edges("src/api.rs", source),
            [
                "crate.api.f -> crate.cart.Cart.new @3",
                "crate.api.f -> Vec.new @4",
                "crate.api.f -> parse @5",
            ]
        );
    }

    #[test]
    fn method_calls_keep_the_receiver_as_written_and_trait_dispatch_is_not_resolved() {
        let source = "fn f(p: &dyn Price, g: impl Price, w: W) {\n\
                      \tp.price();\n\
                      \tg.price();\n\
                      \tw.inner.run();\n\
                      \tw.make().run();\n\
                      \tlist[0].run();\n\
                      \tw.0.go();\n\
                      }\n";
        assert_eq!(
            edges("src/a.rs", source),
            [
                "crate.a.f -> p.price @2",
                "crate.a.f -> g.price @3",
                "crate.a.f -> w.inner.run @4",
                "crate.a.f -> w.make @5",
                "crate.a.f -> w.0.go @7",
            ]
        );
    }

    #[test]
    fn macros_and_variant_constructors_make_no_edge_and_closures_belong_to_their_function() {
        let source = "fn f() -> Result<(), E> {\n\
                      \tprintln!(\"{}\", hidden());\n\
                      \tlet c = |x| inner(x);\n\
                      \tc(1);\n\
                      \tlet v = Some(wrap());\n\
                      \tOk(())\n\
                      }\n";
        assert_eq!(
            edges("src/a.rs", source),
            [
                "crate.a.f -> inner @3",
                "crate.a.f -> c @4",
                "crate.a.f -> wrap @5",
            ]
        );
    }

    #[test]
    fn calls_outside_a_function_belong_to_the_module_and_inline_modules_add_their_name() {
        let source = "static X: Lazy<u8> = Lazy::new(init);\nmod inner {\n    fn g() { h(); }\n}\n";
        assert_eq!(
            edges("src/a.rs", source),
            ["crate.a -> Lazy.new @1", "crate.a.inner.g -> h @3"]
        );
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
    fn functions_and_signatures_are_spans_in_source_order() {
        let source = "fn one() {\n    x();\n}\n\nimpl T {\n    fn two(&self) {}\n}\ntrait U {\n    fn three(&self);\n}\n";
        let spans: Vec<_> = run("src/a.rs", source)
            .extract
            .functions
            .into_iter()
            .map(|f| (f.name, f.start, f.end))
            .collect();
        assert_eq!(
            spans,
            [
                ("one".to_owned(), 1, 3),
                ("two".to_owned(), 6, 6),
                ("three".to_owned(), 9, 9)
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
