//! The compiler's diagnostics in the written form the bootstrap comparison reads
//! (`docs/bootstrap/check.md`).
//!
//! One line a diagnostic, the same rule the token form, the tree form and the resolve form follow: a
//! code is a text and a text is its bytes in lowercase hex, a span is two numbers with `..` between
//! them, and a line begins with the kind of thing it describes. The order is the order the compiler
//! found them in, which is the order `yev check` reports them in, so the form and the human report are
//! two renderings of one list rather than two lists.

use crate::checker::Checked;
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

/// The types the checker gave, as the form writes them: one line an expression, in the order the
/// expressions are written.
///
/// The checker records the type of every arithmetic expression, which is the one table it answers
/// with today; the map it keeps has no order of its own, so the order here is the source's - the start
/// of the span, and then its end, because two expressions can begin at the same offset.
pub fn write_types(checked: &Checked) -> String {
    let mut typed: Vec<(&(usize, usize), &crate::types::Type)> =
        checked.arithmetic.iter().collect();
    typed.sort_by_key(|(span, _)| **span);
    let mut out = String::new();
    for ((start, end), kind) in typed {
        out.push_str(&format!("type {start}..{end} {}\n", hex(&kind.to_string())));
    }
    out
}

/// Every expression's type, as the form writes it: one line an expression, in the order the
/// expressions are written.
///
/// This is the table the lowering reads a third input for, and it is a second function rather than a
/// wider `write_types` because the two answer different questions: `write_types` prints the
/// arithmetic map, which is what `yev check` has always printed and what the bootstrap comparison is
/// held to, and this prints the whole table. The two spell a type differently and deliberately: the
/// check form writes the checker's `Display`, which names a list `List<Int64>`, and this writes the
/// IR's `written`, which is what a local line of the lowering form writes - `[Int64]`. One spelling
/// where it matters: the table and the form it feeds, not the table and a diagnostic.
pub fn write_all_types(checked: &Checked) -> String {
    let mut out = String::new();
    // A range two expressions answer at is written first and written as itself: a reader that took
    // the type line would be reading one of the two, and nothing here can say which.
    let mut shared = checked.shared_spans.clone();
    shared.sort_unstable();
    for (start, end) in shared {
        out.push_str(&format!("shared {start}..{end}\n"));
    }
    let mut typed: Vec<(&(usize, usize), &crate::types::Type)> = checked.types.iter().collect();
    typed.sort_by_key(|(span, _)| **span);
    for ((start, end), kind) in typed {
        // A type the IR has no spelling for has no line: the form cannot write it either, so a
        // lowering that reads this table refuses rather than inventing one.
        let Some(ir) = crate::yir::Type::from_checked(kind) else {
            continue;
        };
        out.push_str(&format!("type {start}..{end} {}\n", hex(&ir.written())));
    }
    out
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
