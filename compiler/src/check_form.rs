//! The compiler's diagnostics in the written form the bootstrap comparison reads
//! (`docs/bootstrap/check.md`).
//!
//! One line a diagnostic, the same rule the token form, the tree form and the resolve form follow: a
//! code is a text and a text is its bytes in lowercase hex, a span is two numbers with `..` between
//! them, and a line begins with the kind of thing it describes. The order is the order the compiler
//! found them in, which is the order `yev check` reports them in, so the form and the human report are
//! two renderings of one list rather than two lists.

use crate::diagnostic::Diagnostic;
use crate::span::Span;

/// A text's bytes in lowercase hex, the rule the other forms use for the same reason: two escaping
/// rules that disagree would make two different texts read the same.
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

/// The diagnostics as the form writes them: one line each, in the order they were found.
pub fn write(diagnostics: &[Diagnostic]) -> String {
    let mut out = String::new();
    for diagnostic in diagnostics {
        out.push_str(&format!(
            "error {} {}\n",
            hex(diagnostic.code),
            span_text(diagnostic.span)
        ));
    }
    out
}
