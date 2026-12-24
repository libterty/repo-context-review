//! `import` and `from … import`: the names they bind, resolved against this module.

use tree_sitter::{Node, TreeCursor};

use super::children;
use crate::callgraph::ParseFailure;

impl<'s> super::Walker<'s> {
    /// `a.b.c` of a dotted name, without spaces or comments between the parts.
    fn dotted<'t>(&self, node: Node<'t>, cursor: &mut TreeCursor<'t>) -> String {
        let parts: Vec<&str> = node
            .named_children(cursor)
            .filter(|part| part.kind() == "identifier")
            .map(|part| self.text(part))
            .collect();
        parts.join(".")
    }

    /// `import a.b as c` binds `c` to `a.b`; `import a.b` binds nothing that matters here.
    pub(super) fn import<'t>(&mut self, node: Node<'t>, cursor: &mut TreeCursor<'t>) {
        for item in children(node, cursor) {
            if item.kind() == "aliased_import" {
                let name = item.child_by_field_name("name");
                let alias = item.child_by_field_name("alias");
                if let (Some(name), Some(alias)) = (name, alias) {
                    let full = self.dotted(name, cursor);
                    self.aliases.insert(self.text(alias).to_owned(), full);
                }
            }
        }
    }

    /// `from <module> import <name> [as <alias>]`, with the module resolved against this file
    /// when it is relative.
    pub(super) fn import_from<'t>(
        &mut self,
        node: Node<'t>,
        cursor: &mut TreeCursor<'t>,
    ) -> Result<(), ParseFailure> {
        let (level, module) = match node.child_by_field_name("module_name") {
            Some(from) if from.kind() == "relative_import" => self.relative_module(from, cursor),
            Some(from) => (0, self.dotted(from, cursor)),
            None if node.kind() == "future_import_statement" => (0, "__future__".to_owned()),
            None => (0, String::new()),
        };
        let prefix = self.absolute_prefix(level, module);
        for (name, alias) in self.imported_names(node, cursor)? {
            let full = format!("{prefix}.{name}");
            let key = alias.map_or(name, str::to_owned);
            self.aliases.insert(key, full.trim_matches('.').to_owned());
        }
        Ok(())
    }

    /// The number of leading dots of `..a.b`, and `a.b`.
    fn relative_module<'t>(&self, from: Node<'t>, cursor: &mut TreeCursor<'t>) -> (usize, String) {
        let mut level = 0;
        let mut module = String::new();
        for part in children(from, cursor) {
            match part.kind() {
                "import_prefix" => level = self.text(part).bytes().filter(|b| *b == b'.').count(),
                "dotted_name" => module = self.dotted(part, cursor),
                _ => {}
            }
        }
        (level, module)
    }

    /// `module` imported `level` dots up from this file, as a name from the repository root.
    fn absolute_prefix(&self, level: usize, module: String) -> String {
        if level == 0 {
            return module;
        }
        // `from .. import c` in orders/a/b.py: up two from the module orders.a.b. In a
        // package's __init__.py the first dot is the package itself.
        let package: Vec<&str> = self.module.split('.').collect();
        let up = level - usize::from(self.is_init);
        let keep = if up == 0 {
            package.len()
        } else {
            package.len().saturating_sub(up)
        };
        let mut parts: Vec<&str> = package.get(..keep).unwrap_or_default().to_vec();
        if !module.is_empty() {
            parts.push(&module);
        }
        parts.join(".")
    }

    /// The names after `import`, each with its alias, in source order.
    fn imported_names<'t>(
        &self,
        node: Node<'t>,
        cursor: &mut TreeCursor<'t>,
    ) -> Result<Vec<(String, Option<&'s str>)>, ParseFailure> {
        let module_node = node.child_by_field_name("module_name").map(|n| n.id());
        let mut names = Vec::new();
        for item in children(node, cursor) {
            if Some(item.id()) == module_node {
                continue;
            }
            let (name, alias) = match item.kind() {
                "wildcard_import" => ("*".to_owned(), None),
                "dotted_name" => (self.dotted(item, cursor), None),
                "aliased_import" => {
                    let name = item.child_by_field_name("name");
                    let alias = item.child_by_field_name("alias");
                    let (Some(name), Some(alias)) = (name, alias) else {
                        continue;
                    };
                    (self.dotted(name, cursor), Some(self.text(alias)))
                }
                _ => continue,
            };
            // `from x import a.b` is a syntax error in Python.
            if name.contains('.') {
                return Err(ParseFailure::Syntax);
            }
            names.push((name, alias));
        }
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{alias, edges, run};

    #[test]
    fn relative_imports_resolve_against_the_module_path() {
        let rows: [(&str, &str, &str, &str); 8] = [
            (
                "orders/checkout.py",
                "from .pricing import payable_cents as due\n",
                "due",
                "orders.pricing.payable_cents",
            ),
            ("orders/__init__.py", "from . import x\n", "x", "orders.x"),
            (
                "orders/__init__.py",
                "from .sub import y\n",
                "y",
                "orders.sub.y",
            ),
            ("orders/a/b.py", "from .. import c\n", "c", "orders.c"),
            (
                "orders/a/b.py",
                "from ..m import c as d\n",
                "d",
                "orders.m.c",
            ),
            ("a.py", "from . import x\n", "x", "x"),
            ("a.py", "from ...x import y\n", "y", "x.y"),
            // The root __init__.py is the module `__init__`, not a package named by a directory.
            ("__init__.py", "from . import x\n", "x", "x"),
        ];
        for (path, source, name, expected) in rows {
            assert_eq!(
                alias(path, source, name).as_deref(),
                Some(expected),
                "{path}: {source}"
            );
        }
    }

    #[test]
    fn absolute_imports_only_record_names_that_are_renamed() {
        assert_eq!(
            alias("pkg/m.py", "import a.b as c\n", "c").as_deref(),
            Some("a.b")
        );
        let plain = run("pkg/m.py", "import a.b\na.b.f()\n");
        assert!(plain.aliases.is_empty(), "{:?}", plain.aliases);
        assert_eq!(
            edges("pkg/m.py", "import a.b\na.b.f()\n"),
            ["pkg.m -> a.b.f @2"]
        );
        let several = run(
            "pkg/m.py",
            "import a, b as c, d.e as f\nfrom ...  import (g, h as i)\n",
        );
        let mut pairs: Vec<_> = several.aliases.into_iter().collect();
        pairs.sort();
        let expected = [("c", "b"), ("f", "d.e"), ("g", "g"), ("i", "h")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(pairs, expected);
    }

    #[test]
    fn a_star_import_binds_the_name_star() {
        assert_eq!(
            alias("pkg/m.py", "from x import *\n", "*").as_deref(),
            Some("x.*")
        );
    }

    #[test]
    fn a_future_import_binds_its_name_under_the_module_future() {
        assert_eq!(
            alias("pkg/m.py", "from __future__ import annotations as a\n", "a").as_deref(),
            Some("__future__.annotations")
        );
        assert_eq!(
            alias(
                "pkg/m.py",
                "from __future__ import annotations\n",
                "annotations"
            )
            .as_deref(),
            Some("__future__.annotations")
        );
    }

    #[test]
    fn a_call_before_its_import_is_not_rewritten() {
        assert_eq!(
            edges("pkg/m.py", "due()\nfrom a import due\ndue()\n"),
            ["pkg.m -> due @1", "pkg.m -> a.due @3"]
        );
    }

    #[test]
    fn an_import_in_a_body_is_seen_by_the_decorator_visited_after_it() {
        assert_eq!(
            edges(
                "m.py",
                "@dec()\ndef f():\n    from x import dec\n    dec()\n"
            ),
            ["m.f -> x.dec @4", "m.f -> x.dec @1"]
        );
    }
}
