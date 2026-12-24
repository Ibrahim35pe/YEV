//! The lexer: turns source text into tokens.

use crate::diagnostic::{Diagnostic, Phase};
use crate::source::Source;
use crate::span::Span;
use crate::token::{Token, TokenKind};

/// Turn a whole source file into tokens, ending with [`TokenKind::Eof`].
///
/// The lexer stops at the first problem and reports it: Phase 0 reports one
/// error per run, with the position that caused it.
pub fn tokenize(source: &Source) -> Result<Vec<Token>, Diagnostic> {
    Lexer::new(source).run()
}

struct Lexer<'a> {
    source: &'a Source,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a Source) -> Self {
        Self { source, pos: 0 }
    }

    fn run(mut self) -> Result<Vec<Token>, Diagnostic> {
        let mut tokens = Vec::new();
        loop {
            self.skip_trivia()?;
            let Some(ch) = self.peek() else {
                tokens.push(Token::new(TokenKind::Eof, Span::new(self.pos, self.pos)));
                return Ok(tokens);
            };
            let start = self.pos;
            let kind = if ch.is_ascii_digit() {
                self.number()?
            } else if is_ident_start(ch) {
                self.identifier()?
            } else if ch == '"' {
                self.string()?
            } else {
                self.operator()?
            };
            tokens.push(Token::new(kind, Span::new(start, self.pos)));
        }
    }

    /// Skip spaces, newlines and `//` comments.
    fn skip_trivia(&mut self) -> Result<(), Diagnostic> {
        loop {
            match self.peek() {
                Some(ch) if ch.is_whitespace() => {
                    self.advance();
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    while let Some(ch) = self.peek() {
                        if ch == '\n' {
                            break;
                        }
                        self.advance();
                    }
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    let start = self.pos;
                    self.advance();
                    self.advance();
                    loop {
                        match self.peek() {
                            Some('*') if self.peek_at(1) == Some('/') => {
                                self.advance();
                                self.advance();
                                break;
                            }
                            Some(_) => {
                                self.advance();
                            }
                            None => {
                                return Err(Diagnostic::new(Phase::Lex, "YEV1001",
                                    "unterminated block comment: this `/*` is never closed with `*/`",
                                    Span::new(start, self.pos),
                                ));
                            }
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn number(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        if self.peek() == Some('0') {
            if let Some(radix) = self.peek_at(1).and_then(base_radix) {
                return self.based_number(start, radix);
            }
        }
        let mut previous_was_digit = false;
        while let Some(ch) = self.peek() {
            if ch == '_' {
                if !previous_was_digit || !self.peek_at(1).is_some_and(|next| next.is_ascii_digit())
                {
                    return Err(separator_misuse(self.pos));
                }
                previous_was_digit = false;
                self.advance();
                continue;
            }
            if !ch.is_ascii_digit() {
                break;
            }
            previous_was_digit = true;
            self.advance();
        }
        let mut is_float = false;
        if self.peek() == Some('.') && self.peek_at(1).is_some_and(|ch| ch.is_ascii_digit()) {
            is_float = true;
            self.advance();
            let mut previous_was_digit = false;
            while let Some(ch) = self.peek() {
                if ch == '_' {
                    if !previous_was_digit
                        || !self.peek_at(1).is_some_and(|next| next.is_ascii_digit())
                    {
                        return Err(separator_misuse(self.pos));
                    }
                    previous_was_digit = false;
                    self.advance();
                    continue;
                }
                if !ch.is_ascii_digit() {
                    break;
                }
                previous_was_digit = true;
                self.advance();
            }
        }
        if self.peek() == Some('.') && !self.peek_at(1).is_some_and(|ch| ch.is_ascii_digit()) {
            return Err(Diagnostic::new(
                Phase::Lex,
                "YEV1002",
                "a number may not end with `.`: write `1.0` instead of `1.`",
                Span::new(self.pos, self.pos + 1),
            ));
        }
        let text: String = self.source.text[start..self.pos]
            .chars()
            .filter(|ch| *ch != '_')
            .collect();
        if is_float {
            text.parse::<f64>().map(TokenKind::Float).map_err(|_| {
                Diagnostic::new(
                    Phase::Lex,
                    "YEV1003",
                    format!("`{text}` is not a number this compiler can represent"),
                    Span::new(start, self.pos),
                )
            })
        } else {
            text.parse::<i64>().map(TokenKind::Int).map_err(|_| {
                Diagnostic::new(
                    Phase::Lex,
                    "YEV1004",
                    format!("integer literal `{text}` does not fit in 64 bits"),
                    Span::new(start, self.pos),
                )
            })
        }
    }

    /// Lex a literal that names its base with a prefix: `0b` binary, `0o` octal,
    /// `0x` hexadecimal. Digit separators are allowed between digits, and the
    /// literal has no fractional part.
    fn based_number(&mut self, start: usize, radix: u32) -> Result<TokenKind, Diagnostic> {
        self.advance();
        self.advance();
        let prefix = &self.source.text[start..self.pos];
        let mut digits = String::new();
        let mut previous_was_digit = false;
        while let Some(ch) = self.peek() {
            if ch == '_' {
                if !previous_was_digit || !self.peek_at(1).is_some_and(|next| next.is_digit(radix))
                {
                    return Err(separator_misuse(self.pos));
                }
                previous_was_digit = false;
                self.advance();
                continue;
            }
            if !ch.is_digit(radix) {
                break;
            }
            digits.push(ch);
            previous_was_digit = true;
            self.advance();
        }
        if digits.is_empty() {
            return Err(Diagnostic::new(
                Phase::Lex,
                "YEV1013",
                format!(
                    "`{prefix}` must be followed by at least one {} digit",
                    base_name(radix)
                ),
                Span::new(start, self.pos),
            ));
        }
        if self.peek() == Some('.') {
            return Err(Diagnostic::new(
                Phase::Lex,
                "YEV1014",
                format!(
                    "a base-{radix} literal has no fractional part: write a decimal number instead"
                ),
                Span::new(start, self.pos + 1),
            ));
        }
        if let Some(ch) = self.peek() {
            if is_ident_continue(ch) {
                return Err(Diagnostic::new(
                    Phase::Lex,
                    "YEV1012",
                    format!(
                        "`{ch}` is not a valid digit in a {} literal",
                        base_name(radix)
                    ),
                    Span::new(self.pos, self.pos + ch.len_utf8()),
                ));
            }
        }
        i64::from_str_radix(&digits, radix)
            .map(TokenKind::Int)
            .map_err(|_| {
                Diagnostic::new(
                    Phase::Lex,
                    "YEV1004",
                    format!("integer literal `{digits}` does not fit in 64 bits"),
                    Span::new(start, self.pos),
                )
            })
    }

    fn identifier(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        while self.peek().is_some_and(is_ident_continue) {
            self.advance();
        }
        let text = &self.source.text[start..self.pos];
        if let Some(keyword) = TokenKind::keyword(text) {
            return Ok(keyword);
        }
        if is_reserved_for_later(text) {
            return Err(Diagnostic::new(
                Phase::Lex,
                "YEV1010",
                format!(
                    "`{text}` is a reserved word in YEV, kept for a part of the language that has not been implemented yet; it cannot be used as a name"
                ),
                Span::new(start, self.pos),
            ));
        }
        Ok(TokenKind::Ident(text.to_string()))
    }

    fn string(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        self.advance(); // opening quote
        let mut value = String::new();
        loop {
            let escape_start = self.pos;
            match self.peek() {
                Some('"') => {
                    self.advance();
                    return Ok(TokenKind::Str(value));
                }
                Some('\\') => {
                    self.advance();
                    let escaped = match self.peek() {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some('r') => '\r',
                        Some('0') => '\0',
                        Some('\\') => '\\',
                        Some('"') => '"',
                        Some(other) => {
                            return Err(Diagnostic::new(Phase::Lex, "YEV1005",
                                format!(
                                    "unknown escape `\\{other}` in a string; use \\n, \\t, \\r, \\0, \\\\ or \\\""
                                ),
                                Span::new(escape_start, self.pos + other.len_utf8()),
                            ));
                        }
                        None => {
                            return Err(Diagnostic::new(
                                Phase::Lex,
                                "YEV1006",
                                "unterminated string literal: this `\"` is never closed",
                                Span::new(start, self.pos),
                            ));
                        }
                    };
                    value.push(escaped);
                    self.advance();
                }
                Some(ch) => {
                    value.push(ch);
                    self.advance();
                }
                None => {
                    return Err(Diagnostic::new(
                        Phase::Lex,
                        "YEV1006",
                        "unterminated string literal: this `\"` is never closed",
                        Span::new(start, self.pos),
                    ));
                }
            }
        }
    }

    fn operator(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        let ch = self
            .peek()
            .expect("operator() is only called on a character");
        self.advance();
        let next = self.peek();
        let kind = match (ch, next) {
            ('=', Some('=')) => Some((TokenKind::EqEq, 2)),
            ('!', Some('=')) => Some((TokenKind::BangEq, 2)),
            ('<', Some('=')) => Some((TokenKind::LtEq, 2)),
            ('>', Some('=')) => Some((TokenKind::GtEq, 2)),
            ('&', Some('&')) => Some((TokenKind::AndAnd, 2)),
            ('|', Some('|')) => Some((TokenKind::OrOr, 2)),
            ('=', _) => Some((TokenKind::Assign, 1)),
            ('+', _) => Some((TokenKind::Plus, 1)),
            ('-', _) => Some((TokenKind::Minus, 1)),
            ('*', _) => Some((TokenKind::Star, 1)),
            ('/', _) => Some((TokenKind::Slash, 1)),
            ('%', _) => Some((TokenKind::Percent, 1)),
            ('<', _) => Some((TokenKind::Lt, 1)),
            ('>', _) => Some((TokenKind::Gt, 1)),
            ('!', _) => Some((TokenKind::Bang, 1)),
            ('(', _) => Some((TokenKind::LParen, 1)),
            (')', _) => Some((TokenKind::RParen, 1)),
            ('{', _) => Some((TokenKind::LBrace, 1)),
            ('}', _) => Some((TokenKind::RBrace, 1)),
            (',', _) => Some((TokenKind::Comma, 1)),
            (';', _) => Some((TokenKind::Semi, 1)),
            _ => None,
        };
        match kind {
            Some((kind, width)) => {
                if width == 2 {
                    self.advance();
                }
                Ok(kind)
            }
            None => {
                let mut message = format!("unexpected character `{ch}`");
                if ch == '&' {
                    message.push_str("; write `&&` for logical and");
                } else if ch == '|' {
                    message.push_str("; write `||` for logical or");
                }
                Err(Diagnostic::new(
                    Phase::Lex,
                    "YEV1008",
                    message,
                    Span::new(start, self.pos),
                ))
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.source.text[self.pos..].chars().next()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.source.text[self.pos..].chars().nth(offset)
    }

    fn advance(&mut self) {
        if let Some(ch) = self.peek() {
            self.pos += ch.len_utf8();
        }
    }
}

/// The base a `0`-prefixed literal names, if it names one.
fn base_radix(letter: char) -> Option<u32> {
    match letter {
        'b' => Some(2),
        'o' => Some(8),
        'x' => Some(16),
        _ => None,
    }
}

/// The word a diagnostic uses for a base.
fn base_name(radix: u32) -> &'static str {
    match radix {
        2 => "binary",
        8 => "octal",
        _ => "hexadecimal",
    }
}

/// A `_` in a number has to sit between two digits of the literal's base.
fn separator_misuse(at: usize) -> Diagnostic {
    Diagnostic::new(
        Phase::Lex,
        "YEV1011",
        "a digit separator `_` must sit between two digits",
        Span::new(at, at + 1),
    )
}

/// Words the specification reserves (part 06 §6.2) that no part of the compiler
/// implements yet.
///
/// Reserving them now is deliberate: a program that used `state` as a variable
/// name would stop compiling when the word became a keyword, and a language that
/// breaks working programs is worse than one that refuses a name early. The
/// diagnostic says exactly why.
const RESERVED_FOR_LATER: &[&str] = &[
    "module",
    "package",
    "import",
    "export",
    "pub",
    "internal",
    "protected",
    "private",
    "as",
    "from",
    "type",
    "struct",
    "class",
    "interface",
    "trait",
    "enum",
    "record",
    "union",
    "alias",
    "where",
    "extends",
    "implements",
    "init",
    "operator",
    "async",
    "await",
    "throws",
    "try",
    "catch",
    "finally",
    "throw",
    "yield",
    "const",
    "static",
    "lazy",
    "final",
    "override",
    "abstract",
    "sealed",
    "readonly",
    "match",
    "when",
    "for",
    "in",
    "loop",
    "break",
    "continue",
    "guard",
    "defer",
    "actor",
    "task",
    "spawn",
    "channel",
    "select",
    "isolate",
    "unsafe",
    "application",
    "screen",
    "component",
    "state",
    "computed",
    "binding",
    "theme",
    "resource",
    "permission",
    "platform",
    "capability",
    "foreign",
    "extern",
    "target",
    "feature",
];

/// Is this word reserved for a later phase of the language?
fn is_reserved_for_later(word: &str) -> bool {
    RESERVED_FOR_LATER.contains(&word)
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(text: &str) -> Result<Vec<TokenKind>, Diagnostic> {
        let source = Source::new("test.yev", text);
        tokenize(&source).map(|tokens| tokens.into_iter().map(|t| t.kind).collect())
    }

    fn kinds(text: &str) -> Vec<TokenKind> {
        lex(text).expect("expected the source to lex")
    }

    fn error(text: &str) -> Diagnostic {
        lex(text).expect_err("expected a lex error")
    }

    #[test]
    fn empty_source_is_just_eof() {
        assert_eq!(kinds(""), vec![TokenKind::Eof]);
    }

    #[test]
    fn lexes_an_integer_and_a_float() {
        assert_eq!(
            kinds("42 3.5"),
            vec![TokenKind::Int(42), TokenKind::Float(3.5), TokenKind::Eof]
        );
    }

    #[test]
    fn lexes_operators_longest_first() {
        assert_eq!(
            kinds("= == ! != < <= > >= && ||"),
            vec![
                TokenKind::Assign,
                TokenKind::EqEq,
                TokenKind::Bang,
                TokenKind::BangEq,
                TokenKind::Lt,
                TokenKind::LtEq,
                TokenKind::Gt,
                TokenKind::GtEq,
                TokenKind::AndAnd,
                TokenKind::OrOr,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn lexes_keywords_and_identifiers() {
        assert_eq!(
            kinds("let letter if iffy print"),
            vec![
                TokenKind::Let,
                TokenKind::Ident("letter".to_string()),
                TokenKind::If,
                TokenKind::Ident("iffy".to_string()),
                TokenKind::Ident("print".to_string()),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn identifiers_may_be_unicode() {
        assert_eq!(
            kinds("let مجموع = 1;"),
            vec![
                TokenKind::Let,
                TokenKind::Ident("مجموع".to_string()),
                TokenKind::Assign,
                TokenKind::Int(1),
                TokenKind::Semi,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn lexes_strings_with_escapes() {
        assert_eq!(
            kinds(r#""a\nb\t\"c\\""#),
            vec![TokenKind::Str("a\nb\t\"c\\".to_string()), TokenKind::Eof]
        );
    }

    #[test]
    fn skips_line_and_block_comments() {
        assert_eq!(
            kinds("1 // two\n/* three\nfour */ 5"),
            vec![TokenKind::Int(1), TokenKind::Int(5), TokenKind::Eof]
        );
    }

    #[test]
    fn tracks_spans() {
        let source = Source::new("test.yev", "let x = 10;");
        let tokens = tokenize(&source).expect("should lex");
        assert_eq!(tokens[1].span, Span::new(4, 5));
        assert_eq!(tokens[3].span, Span::new(8, 10));
    }

    #[test]
    fn reports_an_unterminated_string() {
        let diagnostic = error("print(\"oops);");
        assert!(diagnostic.message.contains("unterminated string"));
        assert_eq!(diagnostic.phase, Phase::Lex);
    }

    #[test]
    fn reports_an_unknown_escape() {
        let diagnostic = error(r#""a\qb""#);
        assert!(diagnostic.message.contains("unknown escape"));
    }

    #[test]
    fn reports_an_unterminated_block_comment() {
        let diagnostic = error("/* never closed");
        assert!(diagnostic.message.contains("unterminated block comment"));
    }

    #[test]
    fn reports_an_unexpected_character() {
        let diagnostic = error("let x = 1 @ 2;");
        assert!(diagnostic.message.contains("unexpected character"));
    }

    #[test]
    fn reports_a_lone_ampersand_with_a_hint() {
        let diagnostic = error("a & b");
        assert!(diagnostic.message.contains("write `&&`"));
    }

    #[test]
    fn reports_a_trailing_dot_number() {
        let diagnostic = error("let x = 1.;");
        assert!(diagnostic.message.contains("may not end with `.`"));
    }

    #[test]
    fn reports_an_integer_that_is_too_large() {
        let diagnostic = error("99999999999999999999");
        assert!(diagnostic.message.contains("does not fit in 64 bits"));
    }
}
