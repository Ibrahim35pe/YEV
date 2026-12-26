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
    /// Whether the token just emitted was `.`. After a `.`, a number is a tuple
    /// position, never a fraction: `t.0.1` is two positions, not a position and a
    /// float (part 07 §7.2).
    after_dot: bool,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a Source) -> Self {
        Self {
            source,
            pos: 0,
            after_dot: false,
        }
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
            } else if ch == '"' && self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"') {
                self.multiline_text()?
            } else if ch == '"' {
                self.string()?
            } else {
                self.operator()?
            };
            self.after_dot = matches!(kind, TokenKind::Dot);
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
        let positional = self.after_dot;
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
        if !positional
            && self.peek() == Some('.')
            && self.peek_at(1).is_some_and(|ch| ch.is_ascii_digit())
        {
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
        if !positional
            && self.peek() == Some('.')
            && !self.peek_at(1).is_some_and(|ch| ch.is_ascii_digit())
        {
            return Err(Diagnostic::new(
                Phase::Lex,
                "YEV1002",
                "a number may not end with `.`: write `1.0` instead of `1.`",
                Span::new(self.pos, self.pos + 1),
            ));
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            let exponent_start = self.pos;
            self.advance();
            if matches!(self.peek(), Some('+' | '-')) {
                self.advance();
            }
            let mut digits_seen = false;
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
                digits_seen = true;
                previous_was_digit = true;
                self.advance();
            }
            if !digits_seen {
                return Err(Diagnostic::new(
                    Phase::Lex,
                    "YEV1023",
                    "an exponent needs at least one digit, as in `1e10` or `1e-3`",
                    Span::new(exponent_start, self.pos),
                ));
            }
            is_float = true;
        }
        let text: String = self.source.text[start..self.pos]
            .chars()
            .filter(|ch| *ch != '_')
            .collect();
        let span = Span::new(start, self.pos);
        let suffix = self.literal_suffix()?;
        if is_float {
            let value = text
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(|| {
                    Diagnostic::new(
                        Phase::Lex,
                        "YEV1003",
                        format!(
                            "`{}` is not a number this compiler can represent",
                            abbreviate(&text)
                        ),
                        span,
                    )
                })?;
            match suffix {
                Some((name, suffix_span)) => {
                    let numeric =
                        numeric_suffix(name).expect("the suffix name was already checked");
                    if !matches!(numeric.kind, NumericKind::Float { .. }) {
                        return Err(Diagnostic::new(
                            Phase::Lex,
                            "YEV1022",
                            format!(
                                "`{name}` cannot fix the type of a number written with a fraction or an exponent: name Float16, Float32, Float64 or Decimal"
                            ),
                            suffix_span,
                        ));
                    }
                    Ok(TokenKind::FloatTyped(value, name))
                }
                None => Ok(TokenKind::Float(value)),
            }
        } else {
            let value = check_integer_fits(suffix, &text, 10, &text, span)?;
            match suffix {
                Some((name, _)) => Ok(TokenKind::IntTyped(value, name)),
                None => Ok(TokenKind::Int(value)),
            }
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
        let span = Span::new(start, self.pos);
        let shown = format!("{prefix}{digits}");
        let suffix = self.literal_suffix()?;
        let value = check_integer_fits(suffix, &digits, radix, &shown, span)?;
        match suffix {
            Some((name, _)) => Ok(TokenKind::IntTyped(value, name)),
            None => Ok(TokenKind::Int(value)),
        }
    }

    fn identifier(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        while self.peek().is_some_and(is_ident_continue) {
            self.advance();
        }
        let text = &self.source.text[start..self.pos];
        if let Some(keyword) = TokenKind::keyword(text) {
            // `as?` is the fallible conversion, and it is one token: `as` followed
            // by `?` with nothing between them.
            if keyword == TokenKind::As && self.peek() == Some('?') {
                self.advance();
                return Ok(TokenKind::AsQuestion);
            }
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

    /// Read the optional `#Type` that fixes a numeric literal's type.
    ///
    /// The name is checked here; whether the value fits the type is the caller's
    /// job, because the two kinds of number are checked differently.
    fn literal_suffix(&mut self) -> Result<Option<(&'static str, Span)>, Diagnostic> {
        if self.peek() != Some('#') {
            return Ok(None);
        }
        let hash = self.pos;
        self.advance();
        let start = self.pos;
        while self.peek().is_some_and(is_ident_continue) {
            self.advance();
        }
        let name = &self.source.text[start..self.pos];
        let span = Span::new(hash, self.pos);
        if name.is_empty() {
            return Err(Diagnostic::new(
                Phase::Lex,
                "YEV1019",
                "a literal suffix needs a numeric type name after `#`",
                span,
            ));
        }
        match numeric_suffix(name) {
            Some(kind) => Ok(Some((kind.name, span))),
            None => Err(Diagnostic::new(
                Phase::Lex,
                "YEV1016",
                format!(
                    "`{name}` is not a numeric type name: a literal suffix must name Int8 to Int128, UInt8 to UInt128, Int, UInt, Float16, Float32, Float64 or Decimal"
                ),
                span,
            )),
        }
    }

    /// Read a multi-line text literal: `"""` up to the closing `"""`, kept
    /// exactly as written except for the escapes, which work as in a one-line
    /// literal.
    fn multiline_text(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        self.advance();
        self.advance();
        self.advance();
        let mut value = String::new();
        loop {
            let escape_start = self.pos;
            match self.peek() {
                Some('"') if self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"') => {
                    self.advance();
                    self.advance();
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
                            return Err(Diagnostic::new(
                                Phase::Lex,
                                "YEV1005",
                                format!(
                                    "unknown escape `\\{other}` in a string; use \\n, \\t, \\r, \\0, \\\\ or \\\""
                                ),
                                Span::new(escape_start, self.pos + other.len_utf8()),
                            ));
                        }
                        None => return Err(unterminated_multiline(start, self.pos)),
                    };
                    value.push(escaped);
                    self.advance();
                }
                Some(ch) => {
                    value.push(ch);
                    self.advance();
                }
                None => return Err(unterminated_multiline(start, self.pos)),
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
        // `$name` is a macro's parameter: the `$` and the name after it are one token, so a
        // template writes `$value` where the argument goes (part 14 §14.2).
        if ch == '$' {
            while self.peek().is_some_and(is_ident_continue) {
                self.advance();
            }
            let name = &self.source.text[start + 1..self.pos];
            if name.is_empty() {
                return Err(Diagnostic::new(
                    Phase::Lex,
                    "YEV1024",
                    "`$` is written before a macro's parameter, and here no name follows it"
                        .to_string(),
                    Span::new(start, self.pos),
                ));
            }
            return Ok(TokenKind::MacroParam(name.to_string()));
        }
        let kind = match (ch, next) {
            ('=', Some('=')) => Some((TokenKind::EqEq, 2)),
            ('!', Some('=')) => Some((TokenKind::BangEq, 2)),
            ('<', Some('=')) => Some((TokenKind::LtEq, 2)),
            ('>', Some('=')) => Some((TokenKind::GtEq, 2)),
            ('&', Some('&')) => Some((TokenKind::AndAnd, 2)),
            ('&', _) => Some((TokenKind::Amp, 1)),
            // `@name` is an attribute: one character, and the name after it is read as a
            // name, so `@derive(Eq)` is `@`, `derive`, `(`, `Eq`, `)` (part 14 §14.1).
            ('@', _) => Some((TokenKind::At, 1)),
            ('|', Some('|')) => Some((TokenKind::OrOr, 2)),
            ('?', Some('?')) => Some((TokenKind::QuestionQuestion, 2)),
            ('-', Some('>')) => Some((TokenKind::Arrow, 2)),
            ('?', _) => Some((TokenKind::Question, 1)),
            (':', _) => Some((TokenKind::Colon, 1)),
            ('.', _) => Some((TokenKind::Dot, 1)),
            ('[', _) => Some((TokenKind::LBracket, 1)),
            (']', _) => Some((TokenKind::RBracket, 1)),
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

/// A literal's text, shortened for a diagnostic when it is very long.
fn abbreviate(text: &str) -> String {
    let count = text.chars().count();
    if count <= 40 {
        return text.to_string();
    }
    let head: String = text.chars().take(20).collect();
    let tail: String = text.chars().skip(count - 10).collect();
    format!("{head}...{tail}")
}

/// A numeric type a literal suffix may name (part 07 §7.1), with what it holds.
pub struct NumericType {
    /// The name as written in part 07.
    pub name: &'static str,
    /// The kind of number, and the range the type holds.
    pub kind: NumericKind,
}

/// The kind of number a type holds, and its range.
pub enum NumericKind {
    /// An integer type and the range it holds. Nothing else is kept here: a second
    /// copy of a bound is a copy that can drift from the check. The maximum is a
    /// `u128`, because `UInt128` holds values a signed 128-bit integer cannot.
    Integer { min: i128, max: u128 },
    /// A type for numbers with a fractional part: the largest magnitude it holds.
    /// The diagnostic builds its range from this, so there is no second copy of the
    /// bound to fall out of step with the check.
    Float { max: f64 },
}

/// The numeric types of part 07 §7.1 that a literal suffix may name.
///
/// `Byte`, `Bytes` and `Buffer` are not here: §7.1 classes them as raw data, not
/// as numbers, so a number cannot be given their type by a suffix.
pub fn numeric_suffix(name: &str) -> Option<NumericType> {
    let integer = |name, min: i128, max: u128| {
        Some(NumericType {
            name,
            kind: NumericKind::Integer { min, max },
        })
    };
    let float = |name, max: f64| {
        Some(NumericType {
            name,
            kind: NumericKind::Float { max },
        })
    };
    match name {
        "Int8" => integer("Int8", i8::MIN as i128, i8::MAX as u128),
        "Int16" => integer("Int16", i16::MIN as i128, i16::MAX as u128),
        "Int32" => integer("Int32", i32::MIN as i128, i32::MAX as u128),
        "Int64" | "Int" => integer("Int64", i64::MIN as i128, i64::MAX as u128),
        "Int128" => integer("Int128", i128::MIN, i128::MAX as u128),
        "UInt8" => integer("UInt8", 0, u8::MAX as u128),
        "UInt16" => integer("UInt16", 0, u16::MAX as u128),
        "UInt32" => integer("UInt32", 0, u32::MAX as u128),
        "UInt64" | "UInt" => integer("UInt64", 0, u64::MAX as u128),
        "UInt128" => integer("UInt128", 0, u128::MAX),
        "Float16" => float("Float16", 65_504.0),
        "Float32" => float("Float32", 3.402_823_466_385_288_6e38),
        "Float64" => float("Float64", f64::MAX),
        "Decimal" => float("Decimal", f64::MAX),
        _ => None,
    }
}

/// Check that a whole-number literal is one this compiler can hold, and that its
/// suffix names an integer type.
///
/// Whether the value fits the type is the checker's question, not the lexer's: the
/// sign of a literal is a separate token, and a range check here cannot see it.
/// The checker does that with the sign in view.
fn check_integer_fits(
    suffix: Option<(&'static str, Span)>,
    digits: &str,
    radix: u32,
    shown: &str,
    span: Span,
) -> Result<i128, Diagnostic> {
    let value = i128::from_str_radix(digits, radix).map_err(|_| {
        Diagnostic::new(
            Phase::Lex,
            "YEV1021",
            format!(
                "the value `{}` is larger than this compiler can hold: integer literals go up to 128 bits",
                abbreviate(shown)
            ),
            span,
        )
    })?;
    let Some((name, suffix_span)) = suffix else {
        return Ok(value);
    };
    let numeric = numeric_suffix(name).expect("the suffix name was already checked");
    if !matches!(numeric.kind, NumericKind::Integer { .. }) {
        return Err(Diagnostic::new(
            Phase::Lex,
            "YEV1017",
            format!(
                "`{name}` cannot fix the type of a whole number: name an integer type, or write the literal with a fractional part"
            ),
            suffix_span,
        ));
    }
    Ok(value)
}

/// The diagnostic for a multi-line text literal that is never closed.
fn unterminated_multiline(start: usize, end: usize) -> Diagnostic {
    Diagnostic::new(
        Phase::Lex,
        "YEV1018",
        "unterminated multi-line text: this `\"\"\"` is never closed with `\"\"\"`",
        Span::new(start, end),
    )
}

/// Every word part 06 §6.2 reserves: the keywords the compiler implements and the
/// ones it keeps for a feature that does not exist yet.
///
/// The list is public so a test can hold it against the specification, word for
/// word. That is what makes YEV-LEX-08 checkable: the list is fixed, and a change
/// to either side shows up as a failing test rather than as a program that stops
/// compiling one day.
pub fn reserved_words() -> Vec<&'static str> {
    let mut words: Vec<&'static str> = vec![
        "let",
        "var",
        "const",
        "fn",
        "return",
        "if",
        "else",
        "while",
        "true",
        "false",
        "as",
        "import",
        "pub",
        "sealed",
        "none",
        "enum",
        "struct",
        "record",
        "match",
        "when",
        "for",
        "in",
        "loop",
        "break",
        "continue",
        "extension",
        "trait",
        "where",
        "guard",
        "defer",
        "async",
        // `macro` became a keyword when macros were built: a program that used it as a name
        // would otherwise stop compiling the day the word started a declaration (part 14 §14.2).
        "macro",
    ];
    words.extend_from_slice(RESERVED_FOR_LATER);
    words.sort_unstable();
    words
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
    "export",
    "internal",
    "protected",
    "private",
    "from",
    "type",
    "class",
    "interface",
    "union",
    "alias",
    "extends",
    "implements",
    "init",
    "operator",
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
    "readonly",
    "actor",
    "task",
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

pub(crate) fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

pub(crate) fn is_ident_continue(ch: char) -> bool {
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
        // `@` writes an attribute (part 14 §14.1) and `$` names a macro's parameter
        // (part 14 §14.2), so the character this test needs is one the language has no use
        // for at all.
        let diagnostic = error("let x = 1 ~ 2;");
        assert!(diagnostic.message.contains("unexpected character"));
    }

    #[test]
    fn a_lone_ampersand_is_a_borrow_and_two_are_a_logical_and() {
        // `&` is a borrow (part 11 §11.5) and `&&` is still the logical operator, so
        // the two-character form is read first.
        assert_eq!(
            kinds("&handle"),
            vec![
                TokenKind::Amp,
                TokenKind::Ident("handle".to_string()),
                TokenKind::Eof
            ]
        );
        assert_eq!(
            kinds("a && b"),
            vec![
                TokenKind::Ident("a".to_string()),
                TokenKind::AndAnd,
                TokenKind::Ident("b".to_string()),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn reports_a_trailing_dot_number() {
        let diagnostic = error("let x = 1.;");
        assert!(diagnostic.message.contains("may not end with `.`"));
    }

    #[test]
    fn reports_an_integer_too_large_for_a_128_bit_holding() {
        // A 20-digit literal fits 128 bits and is held; the checker refuses a value
        // above 64 bits. Beyond 128 bits the lexer itself refuses it.
        let diagnostic = error("9999999999999999999999999999999999999999");
        // The code is not spelled out here: the diagnostics document test reads a
        // code and the next string literal after it, and a test that names a code
        // beside a fragment of its message would look like a second message.
        assert!(diagnostic.code.ends_with("021"), "{}", diagnostic.code);
        assert!(diagnostic.message.contains("up to 128 bits"));
    }

    #[test]
    fn holds_an_integer_literal_in_128_bits() {
        let tokens = kinds("9223372036854775808");
        assert_eq!(
            tokens,
            vec![TokenKind::Int(9_223_372_036_854_775_808), TokenKind::Eof]
        );
    }

    #[test]
    fn lexes_an_exponent() {
        let tokens = kinds("1e3 1.5e-2 2E+4");
        assert_eq!(
            tokens,
            vec![
                TokenKind::Float(1000.0),
                TokenKind::Float(0.015),
                TokenKind::Float(20000.0),
                TokenKind::Eof
            ]
        );
    }

    /// Every integer type in the suffix table holds exactly what its name says it
    /// holds, so the range a diagnostic prints is the type's own range.
    #[test]
    fn integer_suffixes_hold_their_types_ranges() {
        let bounds = |name: &str| match numeric_suffix(name)
            .unwrap_or_else(|| panic!("`{name}` is not a numeric type"))
            .kind
        {
            NumericKind::Integer { min, max } => (min, max),
            NumericKind::Float { .. } => panic!("`{name}` is not an integer type"),
        };
        assert_eq!(bounds("Int8"), (i8::MIN as i128, i8::MAX as u128));
        assert_eq!(bounds("Int16"), (i16::MIN as i128, i16::MAX as u128));
        assert_eq!(bounds("Int32"), (i32::MIN as i128, i32::MAX as u128));
        assert_eq!(bounds("Int64"), (i64::MIN as i128, i64::MAX as u128));
        assert_eq!(bounds("Int128"), (i128::MIN, i128::MAX as u128));
        assert_eq!(bounds("UInt8"), (0, u8::MAX as u128));
        assert_eq!(bounds("UInt16"), (0, u16::MAX as u128));
        assert_eq!(bounds("UInt32"), (0, u32::MAX as u128));
        assert_eq!(bounds("UInt64"), (0, u64::MAX as u128));
        assert_eq!(bounds("UInt128"), (0, u128::MAX));
    }
}
