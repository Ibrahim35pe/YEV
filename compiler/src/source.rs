//! Source files, and the line/column lookup that diagnostics need.

use std::path::Path;

use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;

/// One source file: its display name and its full text.
///
/// A program made of several files is one [`Source`] holding every file's text in turn,
/// with a [`Region`] for each. A span is a byte offset into that text, so a diagnostic in
/// a module of a project points at the module's own line and names the module's own file
/// without any phase below having to know that a project has more than one file.
#[derive(Clone, Debug)]
pub struct Source {
    /// How the file is named in diagnostics: the path given on the command line, or the
    /// entry file when the source holds a whole project.
    pub name: String,
    /// The complete text of the file, or of every file of the project in turn.
    pub text: String,
    /// Where each file's text begins, in order. Empty means the whole text is one file.
    regions: Vec<Region>,
    /// The byte offset of every newline in `text`, in order, so a line lookup is a binary search
    /// rather than a scan from the start of the file (part 31 §31.2).
    newlines: Vec<usize>,
}

/// One file inside a [`Source`]: where its text begins, and what it is called.
#[derive(Clone, Debug)]
pub struct Region {
    /// The byte offset its text begins at.
    pub start: usize,
    /// How it is named in diagnostics.
    pub name: String,
}

/// The byte offset of every newline in `text`, in order.
fn newline_offsets(text: &str) -> Vec<usize> {
    text.bytes()
        .enumerate()
        .filter_map(|(index, byte)| (byte == b'\n').then_some(index))
        .collect()
}

impl Source {
    /// Build a source file from a name and its text.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let newlines = newline_offsets(&text);
        Self {
            name: name.into(),
            text,
            regions: Vec::new(),
            newlines,
        }
    }

    /// Build one source from several files, in order.
    ///
    /// Each file's text is copied in whole, and a newline is added when the file does not
    /// end with one, so no token can run across the join. The name is the first file's.
    pub fn merge(files: Vec<Source>) -> Self {
        let mut text = String::new();
        let mut regions = Vec::new();
        let mut name = String::new();
        for (index, file) in files.into_iter().enumerate() {
            if index == 0 {
                name = file.name.clone();
            }
            regions.push(Region {
                start: text.len(),
                name: file.name,
            });
            text.push_str(&file.text);
            if !text.ends_with('\n') {
                text.push('\n');
            }
        }
        let newlines = newline_offsets(&text);
        Self {
            name,
            text,
            regions,
            newlines,
        }
    }

    /// The file an offset falls in: its name, the offset of its first byte, and the byte
    /// offset just past its last one.
    pub fn region_at(&self, offset: usize) -> Option<(&str, usize, usize)> {
        let index = self
            .regions
            .iter()
            .rposition(|region| region.start <= offset)?;
        let start = self.regions[index].start;
        let end = self
            .regions
            .get(index + 1)
            .map(|next| next.start)
            .unwrap_or(self.text.len());
        Some((self.regions[index].name.as_str(), start, end))
    }

    /// How the file holding this offset is named.
    pub fn name_at(&self, offset: usize) -> &str {
        match self.region_at(offset) {
            Some((name, _, _)) => name,
            None => &self.name,
        }
    }

    /// Every file this source holds, in order: where each begins, and what it is called.
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// Build a source file for a path on disk.
    pub fn from_path(path: &Path, text: impl Into<String>) -> Self {
        let text = text.into();
        let newlines = newline_offsets(&text);
        Self {
            name: path.display().to_string(),
            text,
            regions: Vec::new(),
            newlines,
        }
    }

    /// The 1-based line and 1-based column (counted in characters) of a byte
    /// offset. Offsets past the end of the file are clamped to the end.
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.text.len());
        let from = match self.region_at(offset) {
            Some((_, start, _)) => start,
            None => 0,
        };
        let offset = offset.max(from);
        // The line is how many newlines lie between the file's first byte and the offset, counted
        // from the file's own first line: the offsets are known once, when the source is built, so
        // this is a binary search and not a walk over the text. Counting from the start of the
        // file on every call is what made lowering quadratic in the size of the program.
        let before = self.newlines_before(offset);
        let line = before - self.newlines_before(from) + 1;
        // The column is counted in characters from the start of the line, or from the start of the
        // file inside a project, whichever is later.
        let line_start = match before {
            0 => 0,
            count => self.newlines[count - 1] + 1,
        }
        .max(from);
        let column = self.text[line_start..offset].chars().count() + 1;
        (line, column)
    }

    /// How many newlines of `text` lie before `offset`.
    fn newlines_before(&self, offset: usize) -> usize {
        self.newlines.partition_point(|position| *position < offset)
    }

    /// The text of a 1-based line of a file, without its trailing newline.
    pub fn line_text(&self, line: usize) -> &str {
        self.text.lines().nth(line.saturating_sub(1)).unwrap_or("")
    }

    /// The text of a 1-based line of the file that begins at `from`, without its trailing
    /// newline.
    pub fn line_text_in(&self, from: usize, line: usize) -> &str {
        let to = self
            .regions
            .iter()
            .find(|region| region.start > from)
            .map(|region| region.start)
            .unwrap_or(self.text.len());
        self.text[from..to]
            .lines()
            .nth(line.saturating_sub(1))
            .unwrap_or("")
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
            "the source file is not valid UTF-8: part 06 requires every source file to be UTF-8"
                .to_string(),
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
