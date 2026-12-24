//! Paths: the segments of a path and their resolution against the module and its `use` table.

use tree_sitter::Node;

impl<'s> super::Walker<'s> {
    /// The segments of a path: `a::b::c`, `crate::x`, `super::super::y`, `Vec::<u8>::new`.
    /// `None` for a path that starts at a qualified type (`<T as Trait>::f`) or a macro variable.
    pub(super) fn segments(&self, mut node: Node<'_>) -> Option<Vec<&'s str>> {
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
    pub(super) fn resolve(&self, module: &str, segments: &[&str]) -> String {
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
}

#[cfg(test)]
mod tests {
    use super::super::tests::edges;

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
}
