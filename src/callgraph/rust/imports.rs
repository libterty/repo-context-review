//! Imports: the first walk, the names every `use` declaration binds, per module.

use tree_sitter::Node;

impl<'s> super::Walker<'s> {
    /// First walk: the names every `use` declaration binds, per module.
    pub(super) fn imports(&mut self, node: Node<'_>, entering: bool) {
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
                    let Some(inner) = self.scoped_prefix(&prefix, item) else {
                        continue;
                    };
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

    /// `prefix` followed by the path of the scoped use list `item`, or `None` when that
    /// path cannot be read.
    fn scoped_prefix(&self, prefix: &[&'s str], item: Node<'_>) -> Option<Vec<&'s str>> {
        let mut inner = prefix.to_vec();
        if let Some(path) = item.child_by_field_name("path") {
            inner.extend(self.segments(path)?);
        }
        Some(inner)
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
}

#[cfg(test)]
mod tests {
    use super::super::tests::{edges, imports, pairs, run};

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
}
