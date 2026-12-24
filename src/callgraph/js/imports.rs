//! `import` statements: the alias table and how a specifier names a module.

use tree_sitter::{Node, TreeCursor};

use super::children;

/// Extensions a specifier may carry that the module id leaves out.
const EXTENSIONS: [&str; 8] = ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];

/// The module a specifier names. A relative one is resolved against `dir`, the directories of
/// the importing file; one that climbs out of the repository keeps its text, as do a package
/// name and the repository root.
fn resolve(dir: &[&str], spec: &str) -> String {
    let relative = spec == "." || spec == ".." || spec.starts_with("./") || spec.starts_with("../");
    if !relative {
        return spec.to_owned();
    }
    let mut parts: Vec<&str> = dir.to_vec();
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return spec.to_owned();
                }
            }
            name => parts.push(name),
        }
    }
    if let Some(last) = parts.last_mut()
        && let Some((stem, ext)) = last.rsplit_once('.')
        && EXTENSIONS.contains(&ext)
    {
        *last = stem;
    }
    if parts.len() > 1 && parts.last() == Some(&"index") {
        parts.pop();
    }
    if parts.is_empty() {
        spec.to_owned()
    } else {
        parts.join(".")
    }
}

/// Whether the node has a `type` keyword of its own: `import type`, `{ type T }`.
fn has_type_keyword<'t>(node: Node<'t>, cursor: &mut TreeCursor<'t>) -> bool {
    node.children(cursor).any(|child| child.kind() == "type")
}

impl<'s, 't> super::Walker<'s, 't> {
    /// The import aliases of the file's top-level `import` statements.
    pub(super) fn imports(&mut self, root: Node<'t>) {
        let mut cursor = root.walk();
        for statement in children(root, &mut cursor) {
            if statement.kind() == "import_statement" {
                self.import(statement, &mut cursor);
            }
        }
    }

    fn import(&mut self, statement: Node<'t>, cursor: &mut TreeCursor<'t>) {
        if has_type_keyword(statement, cursor) {
            return;
        }
        let Some(spec) = statement.child_by_field_name("source") else {
            return;
        };
        let dir: Vec<&str> = self.dir.iter().map(String::as_str).collect();
        let module = resolve(&dir, self.name_text(spec));
        for clause in children(statement, cursor) {
            if clause.kind() == "import_clause" {
                self.import_clause(clause, &module, cursor);
            }
        }
    }

    /// The default, namespace and named imports of one `import` clause from `module`.
    fn import_clause(&mut self, clause: Node<'t>, module: &str, cursor: &mut TreeCursor<'t>) {
        for part in children(clause, cursor) {
            match part.kind() {
                "identifier" => {
                    let name = self.text(part).to_owned();
                    self.aliases.insert(name, format!("{module}.default"));
                }
                "namespace_import" => {
                    if let Some(name) = part.named_child(0) {
                        self.aliases
                            .insert(self.text(name).to_owned(), module.to_owned());
                    }
                }
                "named_imports" => self.named_imports(part, module, cursor),
                _ => {}
            }
        }
    }

    fn named_imports(&mut self, list: Node<'t>, module: &str, cursor: &mut TreeCursor<'t>) {
        for specifier in children(list, cursor) {
            if specifier.kind() != "import_specifier" || has_type_keyword(specifier, cursor) {
                continue;
            }
            let Some(name) = specifier.child_by_field_name("name") else {
                continue;
            };
            let name = self.name_text(name);
            let bound = specifier
                .child_by_field_name("alias")
                .map_or(name, |alias| self.name_text(alias));
            self.aliases
                .insert(bound.to_owned(), format!("{module}.{name}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{alias, aliases, edges, pairs, run};

    #[test]
    fn a_named_import_with_an_alias_binds_the_alias_to_module_and_name() {
        let source = "import { payableCents as due, round } from './pricing';\n";
        assert_eq!(
            aliases("web/checkout.ts", source),
            pairs(&[
                ("due", "web.pricing.payableCents"),
                ("round", "web.pricing.round")
            ])
        );
    }

    #[test]
    fn default_and_namespace_imports() {
        assert_eq!(
            alias("web/a.ts", "import X from './lib';\n", "X").as_deref(),
            Some("web.lib.default")
        );
        assert_eq!(
            alias("web/a.ts", "import * as p from './pricing';\n", "p").as_deref(),
            Some("web.pricing")
        );
        assert_eq!(
            aliases("web/a.ts", "import X, { a as b } from './m';\n"),
            pairs(&[("X", "web.m.default"), ("b", "web.m.a")])
        );
        assert_eq!(
            aliases("web/a.ts", "import X, * as ns from './m';\n"),
            pairs(&[("X", "web.m.default"), ("ns", "web.m")])
        );
        assert_eq!(
            alias("web/a.ts", "import { default as D } from './m';\n", "D").as_deref(),
            Some("web.m.default")
        );
    }

    #[test]
    fn package_specifiers_are_module_names_as_written() {
        assert_eq!(
            alias("a.ts", "import { useState } from 'react';\n", "useState").as_deref(),
            Some("react.useState")
        );
        assert_eq!(
            alias("a.ts", "import { x as y } from '@scope/pkg';\n", "y").as_deref(),
            Some("@scope/pkg.x")
        );
        assert_eq!(
            alias("a.ts", "import fs from \"node:fs\";\n", "fs").as_deref(),
            Some("node:fs.default")
        );
    }

    #[test]
    fn relative_specifiers_resolve_against_the_directory_without_extensions() {
        let rows: [(&str, &str, &str); 11] = [
            ("web/api.ts", "./checkout.js", "web.checkout"),
            ("web/api.ts", "./checkout.ts", "web.checkout"),
            ("web/api.ts", "./checkout.mjs", "web.checkout"),
            ("web/api.ts", "./checkout.tsx", "web.checkout"),
            ("web/api.ts", "../lib/x", "lib.x"),
            ("web/a/b.ts", "../../lib/x.cjs", "lib.x"),
            ("web/api.ts", "./lib/index", "web.lib"),
            ("web/api.ts", "./lib/index.js", "web.lib"),
            ("web/api.ts", ".", "web"),
            ("web/api.ts", "./a/../b", "web.b"),
            ("api.ts", "./x", "x"),
        ];
        for (path, spec, module) in rows {
            let source = format!("import {{ f }} from '{spec}';\n");
            assert_eq!(
                alias(path, &source, "f"),
                Some(format!("{module}.f")),
                "{path}: {spec}"
            );
        }
    }

    #[test]
    fn a_dotted_name_that_is_not_an_extension_stays() {
        assert_eq!(
            alias("web/a.ts", "import { f } from './x.config';\n", "f").as_deref(),
            Some("web.x.config.f")
        );
    }

    #[test]
    fn a_relative_specifier_that_leaves_the_repository_keeps_the_text() {
        assert_eq!(
            alias("web/a.ts", "import { f } from '../../x';\n", "f").as_deref(),
            Some("../../x.f")
        );
        assert_eq!(
            alias("a.ts", "import { f } from '../x.js';\n", "f").as_deref(),
            Some("../x.js.f")
        );
        // The repository root itself has no module name either.
        assert_eq!(
            alias("a.ts", "import d from '.';\n", "d").as_deref(),
            Some("..default")
        );
    }

    #[test]
    fn require_is_not_resolved() {
        let source = "const x = require('./a');\nx.f();\n";
        assert!(run("web/m.js", source).aliases.is_empty());
        assert_eq!(
            edges("web/m.js", source),
            ["web.m -> require @1", "web.m -> x.f @2"]
        );
        // TypeScript's `import x = require()` is not ESM either.
        let source = "import q = require('./q');\nq.f();\n";
        assert!(run("web/m.ts", source).aliases.is_empty());
        assert_eq!(edges("web/m.ts", source), ["web.m -> q.f @2"]);
    }

    #[test]
    fn re_exports_are_not_followed() {
        let source = "export { a as b } from './x';\nexport * from './y';\nexport * as ns from './z';\nb();\n";
        assert!(run("web/m.ts", source).aliases.is_empty());
        assert_eq!(edges("web/m.ts", source), ["web.m -> b @4"]);
    }

    #[test]
    fn type_only_imports_bind_nothing() {
        // A type is erased before the program runs, so `T()` is not a call of `./t`.
        let source = "import type { T } from './t';\nimport type D from './d';\nimport type * as N from './n';\nimport { type U, a } from './m';\nT();\nU();\na();\n";
        assert_eq!(aliases("web/m.ts", source), pairs(&[("a", "web.m.a")]));
        assert_eq!(
            edges("web/m.ts", source),
            ["web.m -> T @5", "web.m -> U @6", "web.m -> web.m.a @7"]
        );
    }

    #[test]
    fn imports_apply_to_the_whole_file_even_when_written_late() {
        let source = "f();\nimport { f } from './x';\n";
        assert_eq!(edges("web/m.ts", source), ["web.m -> web.x.f @1"]);
    }

    #[test]
    fn side_effect_imports_and_dynamic_imports_bind_nothing() {
        let source = "import './polyfill';\nconst m = import('./lazy');\n";
        assert!(run("a.ts", source).aliases.is_empty());
    }
}
