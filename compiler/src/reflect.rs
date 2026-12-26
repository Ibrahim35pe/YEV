//! `@reflect`: the description a type asks to have emitted (part 14 §14.3, YEV-META-04).
//!
//! A build that asks for nothing carries nothing. The metadata is emitted for the types that
//! write `@reflect` and for no others, and it is a text this compiler can print, so what a build
//! emits can be read and compared. There is no artefact yet to weigh it against: a program here is
//! an interpreted tree, and the measurement of an artefact belongs to the phase with a native back
//! end.

use crate::ast::{Item, StructDecl};

/// The attribute that asks for a type's description.
pub const REFLECT: &str = "reflect";

/// The types that asked for their description, in source order.
pub fn asked(items: &[Item]) -> Vec<&StructDecl> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Struct(declaration) => Some(declaration),
            _ => None,
        })
        .filter(|declaration| {
            declaration
                .attributes
                .iter()
                .any(|attribute| attribute.name == REFLECT)
        })
        .collect()
}

/// The description emitted for those types, and nothing for a program that asks for none.
pub fn source(items: &[Item]) -> String {
    let mut out = String::new();
    for declaration in asked(items) {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("type {} {{\n", declaration.name));
        for field in &declaration.fields {
            out.push_str(&format!(
                "    {}: {}\n",
                field.name,
                written_type(&field.annotation)
            ));
        }
        out.push_str("}\n");
    }
    out
}

fn written_type(syntax: &crate::ast::TypeSyntax) -> String {
    crate::derive::written_type(syntax)
}
