//! Compiler diagnostics: one error, with a phase, a message and a span.

use std::fmt::Write as _;

use crate::source::Source;
use crate::span::Span;

/// Which part of the compiler produced a diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Turning characters into tokens.
    Lex,
    /// Turning tokens into a syntax tree.
    Parse,
    /// Checking names and arities before anything runs.
    Resolve,
    /// Turning the checked tree into YIR.
    Lower,
    /// A program that was accepted but failed while running.
    Runtime,
    /// Turning YEV Machine Assembly into an object file.
    Assemble,
    /// The linter: the program was accepted, and a rule has something to say about it.
    Lint,
}

impl Phase {
    /// The short label used in a rendered diagnostic.
    pub fn label(self) -> &'static str {
        match self {
            Phase::Lex => "lex",
            Phase::Parse => "parse",
            Phase::Resolve => "check",
            Phase::Lower => "lower",
            Phase::Runtime => "runtime",
            Phase::Assemble => "assemble",
            Phase::Lint => "lint",
        }
    }
}

/// The name a report gives a call through a value: the program's author wrote an anonymous
/// function, not the function the lift made of it, and a report names what the author wrote. Both
/// paths take the name from here, so the interpreter and a module cannot drift apart on it
/// (part 08 §8.5, part 12 §12.8).
pub const ANONYMOUS: &str = "an anonymous function";

/// A call in progress in a report: the function that was called and the line its call is written on.
///
/// A report names the calls innermost first, and the rendering of that is one function below so both
/// layers say the same sentence and a back end that produces frames from a line table does not have
/// to write the punctuation again (part 12 §12.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The function that was called.
    pub function: String,
    /// The line its call is written on, when the layer knows the program's text.
    pub line: Option<usize>,
    /// The file it is written in, named only when the program is made of more than one: a line
    /// number without a file cannot be followed in a project.
    pub file: Option<String>,
}

/// A report's headline with its calls appended, innermost first.
pub fn render_report(headline: &str, frames: &[Frame]) -> String {
    let mut text = headline.to_string();
    for frame in frames {
        match (&frame.line, &frame.file) {
            (Some(line), Some(file)) => {
                text.push_str(&format!(
                    " (at `{}`, line {line} in {file})",
                    frame.function
                ));
            }
            (Some(line), None) => {
                text.push_str(&format!(" (at `{}`, line {line})", frame.function));
            }
            (None, _) => text.push_str(&format!(" (at `{}`)", frame.function)),
        }
    }
    text
}

#[derive(Debug)]
pub struct Diagnostic {
    /// The phase that raised the error.
    pub phase: Phase,
    /// A stable identifier for this kind of error, such as `YEV2001`.
    ///
    /// The code never changes once it has shipped: the conformance suite
    /// asserts on it, documentation links to it, and `docs/diagnostics.md`
    /// lists every one. A new diagnostic takes a new code; an existing code is
    /// never reused for a different message.
    pub code: &'static str,
    /// A one-line, lowercase explanation of what went wrong.
    pub message: String,
    /// The source range to underline.
    pub span: Span,
    /// Whether the message already names the task that raised it, so a task the error
    /// passes through on its way out does not name itself as well (part 13 §13.4.6).
    pub noted: bool,
}

/// Where the document that explains a code lives.
///
/// The target is built from the code, not written out for each one: every row of
/// `docs/diagnostics.md` carries an `<a id="yevnnnn"></a>` at the start of its cell, so the anchor is the
/// code in lower case. The scheme is a published surface - changing it breaks every link a reader has
/// already seen in a terminal - so it changes only together with the rows it points at.
/// Where the table of codes and their reasons lives. Every code's link target is this and its own anchor,
/// which is what a language server hands an editor as `codeDescription.href`.
pub const DOCUMENTED_AT: &str = "https://github.com/Ibrahim35pe/YEV/blob/main/docs/diagnostics.md";

impl Diagnostic {
    /// The link target a reader follows to look this code up.
    ///
    /// A reader who sees `error[YEV3057]` in a terminal has one place to go for what it means and why
    /// the rule is the rule: the row of the table that carries the code. The renderer prints this after
    /// the source line, so the place is in the report and not in a document the reader has to find.
    pub fn link(&self) -> String {
        format!("{DOCUMENTED_AT}#{}", self.code.to_lowercase())
    }

    /// Build a diagnostic.
    pub fn new(phase: Phase, code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            phase,
            code,
            message: message.into(),
            span,
            noted: false,
        }
    }

    /// Render the error for a terminal, with the offending source line and a
    /// caret under the offending span.
    ///
    /// An error at the very end of a file points at the end of the last line
    /// that has text, so `expected \`;\`, found end of file` underlines
    /// something the reader can see.
    pub fn render(&self, source: &Source) -> String {
        self.render_as("error", source)
    }

    /// Render with a severity word other than `error`, for a condition the
    /// compiler reports without refusing the program.
    pub fn render_as(&self, severity: &str, source: &Source) -> String {
        let (mut line, mut column) = source.line_col(self.span.start);
        let (end_line, end_column) = source.line_col(self.span.end);
        // The file the error is in, which for a project is the module's own file rather
        // than the one the build started from.
        let from = source
            .region_at(self.span.start)
            .map(|(_, start, _)| start)
            .unwrap_or(0);
        let mut line_text = source.line_text_in(from, line);
        if line_text.is_empty() && line > 1 {
            while line > 1 && source.line_text_in(from, line).is_empty() {
                line -= 1;
            }
            line_text = source.line_text_in(from, line);
            column = line_text.chars().count() + 1;
        }
        let gutter_width = line.to_string().len();

        let mut out = String::new();
        let _ = writeln!(out, "{severity}[{}]: {}", self.code, self.message);
        let _ = writeln!(
            out,
            "{:width$}--> {}:{}:{}",
            "",
            source.name_at(self.span.start),
            line,
            column,
            width = gutter_width + 1
        );
        let _ = writeln!(out, "{:width$} |", "", width = gutter_width);
        let _ = writeln!(out, "{line} | {line_text}");
        let caret_count = if end_line == line && end_column > column {
            end_column - column
        } else {
            // The span runs past this line: underline the rest of it, or a
            // single character for an empty span.
            line_text.chars().count().saturating_sub(column - 1).max(1)
        };
        let _ = writeln!(
            out,
            "{:width$} | {}{}",
            "",
            " ".repeat(column.saturating_sub(1)),
            "^".repeat(caret_count),
            width = gutter_width
        );
        let _ = writeln!(
            out,
            "{:width$} = see {}",
            "",
            self.link(),
            width = gutter_width
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_points_at_the_span() {
        let source = Source::new("bad.yev", "let x = ;\n");
        let diagnostic = Diagnostic::new(
            Phase::Parse,
            "YEV2001",
            "expected expression",
            Span::new(8, 9),
        );
        let rendered = diagnostic.render(&source);
        assert!(rendered.contains("error[YEV2001]: expected expression"));
        assert!(rendered.contains("--> bad.yev:1:9"));
        assert!(rendered.contains("let x = ;"));
        assert!(rendered.contains("^"));
    }

    #[test]
    fn render_underlines_a_multi_character_span() {
        let source = Source::new("bad.yev", "let name = 1;\n");
        let diagnostic = Diagnostic::new(Phase::Resolve, "YEV3001", "problem", Span::new(4, 8));
        let rendered = diagnostic.render(&source);
        assert!(rendered.contains("^^^^"));
    }

    #[test]
    fn render_keeps_the_gutter_aligned_on_two_digit_lines() {
        let text = format!("{}let x = ;\n", "\n".repeat(11));
        let source = Source::new("bad.yev", text);
        let offset = source.text.len() - 2;
        let diagnostic = Diagnostic::new(
            Phase::Parse,
            "YEV2001",
            "expected expression",
            Span::new(offset, offset + 1),
        );
        let rendered = diagnostic.render(&source);
        assert!(rendered.contains("--> bad.yev:12:9"));
        assert!(rendered.contains("12 | let x = ;"));
    }

    #[test]
    fn an_error_at_the_end_of_the_file_underlines_the_last_line_with_text() {
        let source = Source::new("bad.yev", "let answer = 42\n");
        let end = source.text.len();
        let diagnostic =
            Diagnostic::new(Phase::Parse, "YEV2002", "expected `;`", Span::new(end, end));
        let rendered = diagnostic.render(&source);
        assert!(
            rendered.contains("--> bad.yev:1:16"),
            "rendered: {rendered}"
        );
        assert!(
            rendered.contains("1 | let answer = 42"),
            "rendered: {rendered}"
        );
    }

    #[test]
    fn phase_labels_are_stable() {
        assert_eq!(Phase::Lex.label(), "lex");
        assert_eq!(Phase::Parse.label(), "parse");
        assert_eq!(Phase::Resolve.label(), "check");
        assert_eq!(Phase::Runtime.label(), "runtime");
    }
}
