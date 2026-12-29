//! The resolve pass's answer in the written form the bootstrap comparison reads
//! (`docs/bootstrap/resolve.md`).
//!
//! One line a fact, the same rule the token form and the tree form follow: a name is a text and a
//! text is its bytes in lowercase hex, a span is two numbers with `..` between them, and a line
//! begins with the kind of thing it describes. Nothing is indented by what it belongs to - a scope's
//! bindings follow it, and a use names its scope by index - because a reader that has to count
//! indentation to know what a line means is a reader that can get it wrong.

use crate::resolver::Record;
use crate::span::Span;

/// A text's bytes in lowercase hex, the rule the token form and the tree form use for the same
/// reason: two escaping rules that disagree would make two different texts read the same.
fn hex(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn span_text(span: Span) -> String {
    format!("{}..{}", span.start, span.end)
}

/// The record as the form writes it: every scope with its bindings, then every use, then every item.
pub fn write(record: &Record) -> String {
    let mut out = String::new();
    for (index, scope) in record.scopes.iter().enumerate() {
        out.push_str(&format!("scope {index} {}\n", span_text(scope.range)));
        for binding in &scope.bindings {
            out.push_str(&format!(
                "  binding {} {}\n",
                hex(&binding.name),
                span_text(binding.declaration)
            ));
        }
    }
    for used in &record.uses {
        let binding = match used.binding {
            Some(index) => index.to_string(),
            None => "none".to_string(),
        };
        out.push_str(&format!(
            "use {} {} scope {} binding {}\n",
            hex(&used.name),
            span_text(used.span),
            used.scope,
            binding
        ));
    }
    for item in &record.items {
        out.push_str(&format!(
            "item {} {} public {}\n",
            hex(&item.name),
            span_text(item.declaration),
            item.public
        ));
    }
    out
}
