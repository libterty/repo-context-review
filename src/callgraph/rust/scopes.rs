//! Scopes: the module, caller and `impl` type of the frame the walk is in.

use tree_sitter::Node;

use super::{Frame, Kind, frame_kind};

impl<'s> super::Walker<'s> {
    /// The module id the walk is in: the file's, then the inline modules around it.
    pub(super) fn module(&self) -> String {
        let mut module = self.file_module.clone();
        for frame in self.frames.iter().filter(|f| f.kind == Kind::Module) {
            module.push('.');
            module.push_str(&frame.name);
        }
        module
    }

    /// The caller: the module id, then every enclosing module, type and function by name.
    pub(super) fn caller(&self) -> String {
        let mut caller = self.file_module.clone();
        for frame in self.frames.iter().filter(|f| !f.name.is_empty()) {
            caller.push('.');
            caller.push_str(&frame.name);
        }
        caller
    }

    /// The type of the innermost `impl` or `trait`, qualified by its module.
    pub(super) fn self_type(&self) -> Option<&str> {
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

    pub(super) fn track_frames(&mut self, node: Node<'_>, entering: bool) {
        if let Some(kind) = frame_kind(node) {
            if entering {
                self.push_frame(node, kind);
            } else {
                self.frames.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{edges, run};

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
    fn calls_outside_a_function_belong_to_the_module_and_inline_modules_add_their_name() {
        let source = "static X: Lazy<u8> = Lazy::new(init);\nmod inner {\n    fn g() { h(); }\n}\n";
        assert_eq!(
            edges("src/a.rs", source),
            ["crate.a -> Lazy.new @1", "crate.a.inner.g -> h @3"]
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
}
