//! Source files, and the line/column lookup that diagnostics need.

use std::path::Path;

use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;

/// One source file: its display name and its full text.
#[derive(Clone, Debug)]
pub struct Source {
    /// How the file is named in diagnostics, usually the path given on the
    /// command line.
    pub name: String,
    /// The complete text of the file.
    pub text: String,
}

impl Source {
    /// Build a source file from a name and its text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
        }
    }

    /// Build a source file for a path on disk.
    pub fn from_path(path: &Path, text: impl Into<String>) -> Self {
        Self {
            name: path.display().to_string(),
            text: text.into(),
        }
    }

    /// The 1-based line and 1-based column (counted in characters) of a byte
    /// offset. Offsets past the end of the file are clamped to the end.
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.text.len());
        let mut line = 1;
        let mut column = 1;
        for (index, ch) in self.text.char_indices() {
            if index >= offset {
                break;
            }
            if ch == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        (line, column)
    }

    /// The text of a 1-based line, without its trailing newline.
    pub fn line_text(&self, line: usize) -> &str {
        self.text.lines().nth(line.saturating_sub(1)).unwrap_or("")
    }
}

/// Read a source file, and report why it cannot be read.
///
/// Part 06 YEV-LEX-01: the source is UTF-8. A file that is not UTF-8 is refused
/// here, before the lexer sees it, so no part of the compiler has to guess what
/// the bytes meant.
pub fn read(path: &Path) -> Result<Source, Diagnostic> {
    let bytes = std::fs::read(path).map_err(|error| {
        Diagnostic::new(
            Phase::Lex,
            "YEV1000",
            format!("the source file could not be read: {error}"),
            Span::new(0, 0),
        )
    })?;
    let text = String::from_utf8(bytes).map_err(|_| {
        Diagnostic::new(
            Phase::Lex,
            "YEV1009",
            "the source file is not valid UTF-8: part 06 requires every source file to be UTF-8",
            Span::new(0, 0),
        )
    })?;
    Ok(Source::from_path(path, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Source {
        Source::new("test.yev", "let a = 1;\nlet b = 2;\n")
    }

    #[test]
    fn line_col_of_the_first_character() {
        assert_eq!(sample().line_col(0), (1, 1));
    }

    #[test]
    fn line_col_across_lines() {
        let source = sample();
        // "let a = 1;\n" is 11 bytes, so offset 11 is the 'l' of line 2.
        assert_eq!(source.line_col(11), (2, 1));
        assert_eq!(source.line_col(15), (2, 5));
    }

    #[test]
    fn line_col_counts_characters_not_bytes() {
        let source = Source::new("test.yev", "print(\"مرحبا\");\n");
        // Arabic letters take two bytes each, so byte offsets run ahead of
        // columns: the closing quote sits at byte 17 but at column 13.
        assert_eq!(source.line_col(6), (1, 7));
        assert_eq!(source.line_col(7), (1, 8));
        assert_eq!(source.line_col(7 + "مرحبا".len()), (1, 13));
    }

    #[test]
    fn line_col_past_the_end_is_clamped() {
        let source = sample();
        assert_eq!(source.line_col(10_000), (3, 1));
    }

    #[test]
    fn line_text_returns_the_line_without_newline() {
        let source = sample();
        assert_eq!(source.line_text(1), "let a = 1;");
        assert_eq!(source.line_text(2), "let b = 2;");
        assert_eq!(source.line_text(9), "");
    }
}
