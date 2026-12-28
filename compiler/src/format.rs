//! The formatter: one file's tokens, laid out again, with every comment kept.
//!
//! The lexer throws comments away - `lexer.rs`, `skip_trivia`, skips both `//` and `/* */` and
//! refuses an unterminated block with `YEV1001` - so a formatter built on its token stream alone
//! would erase every comment in the repository and find nothing left to do on the second pass. 519 of
//! the 561 `.yev` files carry one. So the formatter reads the text twice: once as tokens, once for
//! comments, and puts each comment back against a **token**, not against a line. Attachment by token
//! is what makes a reflowed line harmless - the comment moves with the token it belonged to - and the
//! only line-level rule is that a `//` ends its line, so no comment can ever end up in front of code.
//!
//! What it changes is whitespace and nothing else. Every token is written from its own span, so the
//! text of every token is the text the source had; the rules are indentation from nesting depth, one
//! statement per line, one space between two tokens that need one, no trailing whitespace, and at
//! most one blank line where the source had one. It does not re-wrap, align or reorder, which is what
//! makes "the token stream is unchanged" a check that can hold over the whole repository
//! (`tests/format.rs`).
//!
//! A file with no comments is not a second path: the attach list is empty and the same loop runs.

use crate::diagnostic::Diagnostic;
use crate::lexer;
use crate::source::Source;
use crate::token::{Token, TokenKind};

/// The spaces one level of nesting adds.
const INDENT: usize = 4;

/// One comment, and where in the token stream it belongs.
struct Comment {
    /// Its text exactly as the source has it, delimiter included.
    text: String,
    /// The index of the token it is written before, or after.
    token: usize,
    /// Whether it shared a line with the token before it: a trailing comment is written after that
    /// token and ends its line, where a leading one is written on a line of its own.
    trailing: bool,
}

/// The text of every comment in `text`, in order, found by reading the text rather than the tokens.
///
/// This is the formatter's own scan, and `tests/format.rs` holds it to a second, independent one, so
/// a comment either of them misses is a disagreement rather than a silent loss. A string is skipped
/// whole - `"//"` is a string, and `"""` opens a text block in which nothing is a comment - and a
/// block comment is closed the way the lexer closes it. An unterminated block is not a comment to
/// this scan: the lexer refuses that file with `YEV1001` before the formatter reaches here.
pub fn comment_texts(text: &str) -> Vec<String> {
    comment_spans(text)
        .into_iter()
        .map(|(start, end)| text[start..end].to_string())
        .collect()
}

/// Where every comment in `text` begins and ends, in order.
///
/// A comment is what this scan finds, so a rule that reads comments reads the same scan the formatter
/// writes them back with, and a string that looks like one is a string.
pub fn comment_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut position = 0usize;
    while position < bytes.len() {
        match bytes[position] {
            b'"' => position = skip_text(bytes, position),
            b'/' if bytes.get(position + 1) == Some(&b'/') => {
                let start = position;
                while position < bytes.len() && bytes[position] != b'\n' {
                    position += 1;
                }
                spans.push((start, position));
            }
            b'/' if bytes.get(position + 1) == Some(&b'*') => {
                let start = position;
                position += 2;
                while position < bytes.len()
                    && !(bytes[position] == b'*' && bytes.get(position + 1) == Some(&b'/'))
                {
                    position += 1;
                }
                position = (position + 2).min(bytes.len());
                spans.push((start, position));
            }
            _ => position += 1,
        }
    }
    spans
}

/// The byte just past the text literal that starts at `start`: a `"""` block or a `"…"` string.
///
/// An escape takes the character after it, so `\"` does not close a string and `\\` does not escape
/// the character after it.
fn skip_text(bytes: &[u8], start: usize) -> usize {
    let block = bytes.get(start + 1) == Some(&b'"') && bytes.get(start + 2) == Some(&b'"');
    let mut position = if block { start + 3 } else { start + 1 };
    while position < bytes.len() {
        if block
            && bytes[position] == b'"'
            && bytes.get(position + 1) == Some(&b'"')
            && bytes.get(position + 2) == Some(&b'"')
        {
            return position + 3;
        }
        match bytes[position] {
            b'\\' => position += 2,
            b'"' if !block => return position + 1,
            _ => position += 1,
        }
    }
    bytes.len()
}

/// The formatted text of one file.
///
/// The only failure is the lexer's: a file whose text is not a token stream at all is refused with
/// the lexer's own code, because a formatter cannot lay out what it cannot read and a file it
/// silently returned unchanged would read as tidy.
pub fn format(source: &Source) -> Result<String, Diagnostic> {
    let tokens = lexer::tokenize(source)?;
    let comments = attach(source, &tokens);
    let mut out = String::new();
    let mut depth = 0usize;
    let mut line_start = true;
    let mut pending_break = false;
    let mut previous: Option<usize> = None;
    for index in 0..tokens.len() {
        let token = &tokens[index];
        if token.kind == TokenKind::Eof {
            break;
        }
        // A blank line the source had between these two tokens is kept, one at most.
        let blank = previous.is_some_and(|previous| {
            newlines_between(&source.text, tokens[previous].span.end, token.span.start) >= 2
        });
        if token.kind == TokenKind::RBrace {
            depth = depth.saturating_sub(1);
            pending_break = true;
        }
        if previous.is_some_and(|previous| tokens[previous].kind == TokenKind::RBrace)
            && !continues_a_block(&token.kind)
        {
            pending_break = true;
        }
        for comment in comments.iter().filter(|c| !c.trailing && c.token == index) {
            if !line_start {
                out.push('\n');
            }
            push_indent(&mut out, depth);
            out.push_str(&comment.text);
            out.push('\n');
            line_start = true;
            pending_break = false;
        }
        if line_start {
            push_indent(&mut out, depth);
        } else if pending_break {
            out.push('\n');
            if blank {
                out.push('\n');
            }
            push_indent(&mut out, depth);
        } else if needs_space(previous.map(|previous| &tokens[previous].kind), &token.kind) {
            out.push(' ');
        }
        out.push_str(&source.text[token.span.start..token.span.end]);
        line_start = false;
        pending_break = false;
        for comment in comments.iter().filter(|c| c.trailing && c.token == index) {
            out.push(' ');
            out.push_str(&comment.text);
            // A `//` runs to the end of its line, so nothing may follow it on that line.
            pending_break = true;
        }
        match token.kind {
            TokenKind::LBrace => {
                depth += 1;
                pending_break = true;
            }
            TokenKind::Semi => pending_break = true,
            _ => {}
        }
        previous = Some(index);
    }
    // A comment after the last token belongs to the end of the file.
    let end = tokens.len() - 1;
    for comment in comments.iter().filter(|c| c.token == end) {
        if !line_start {
            out.push('\n');
        }
        push_indent(&mut out, depth);
        out.push_str(&comment.text);
        out.push('\n');
        line_start = true;
    }
    if !line_start {
        out.push('\n');
    }
    Ok(out)
}

/// Each comment, against the token it belongs to.
///
/// A comment that shares a line with the tokens around it is written after the last token before it;
/// one that stands on its own line is written before the first token after it; one after the last
/// token belongs to the end of the file. Every comment is attached to some token, so none can be
/// left over.
fn attach(source: &Source, tokens: &[Token]) -> Vec<Comment> {
    let mut comments = Vec::new();
    for (start, end) in comment_spans(&source.text) {
        let next = tokens
            .iter()
            .position(|token| token.span.start >= end)
            .unwrap_or(tokens.len() - 1);
        let previous = tokens.iter().rposition(|token| token.span.end <= start);
        let trailing = previous.is_some_and(|previous| {
            newlines_between(&source.text, tokens[previous].span.end, start) == 0
        });
        let (token, trailing) = match (trailing, previous) {
            (true, Some(previous)) => (previous, true),
            _ => (next, false),
        };
        comments.push(Comment {
            text: source.text[start..end].to_string(),
            token,
            trailing,
        });
    }
    comments
}

/// How many newlines `text` has between two byte offsets.
fn newlines_between(text: &str, from: usize, to: usize) -> usize {
    text[from..to].matches('\n').count()
}

/// Whether a token can follow a closing brace on the same line: `} else {`, `}.field`, `},`.
fn continues_a_block(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Semi
            | TokenKind::Comma
            | TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::Dot
            | TokenKind::Else
            | TokenKind::Question
    )
}

/// Whether one space goes between two tokens that share a line.
///
/// A token that opens or binds is written against what it applies to - `(x)`, `[1]`, `a.b`,
/// `@derive`, `&x`, `$name` - and a token that closes or continues is written against what it
/// closes: `)`, `]`, `,`, `;`, `.`, `:`, `T?`. A call or an index is written against the name it
/// applies to, and a keyword is not, which is why `f(a)` and `if (a)` differ.
fn needs_space(previous: Option<&TokenKind>, current: &TokenKind) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    use TokenKind::*;
    if matches!(previous, LParen | LBracket | Dot | At | Amp | Dollar) {
        return false;
    }
    if matches!(
        current,
        RParen | RBracket | Comma | Semi | Dot | Colon | Question
    ) {
        return false;
    }
    if matches!(current, LParen) && matches!(previous, Ident(_) | RParen | RBracket | Bang) {
        return false;
    }
    true
}

/// Write `depth` levels of indentation.
fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth * INDENT {
        out.push(' ');
    }
}
