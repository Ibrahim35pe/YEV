//! Tokens: the vocabulary the parser reads.

use crate::span::Span;

/// The kind of a token, including its literal payload where it has one.
#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    /// An integer literal such as `42`.
    ///
    /// Held in a signed 128-bit integer, which is the widest this compiler has, so
    /// that the lowest value of a 64-bit type can be written at all:
    /// `-9223372036854775808` needs a literal of 9223372036854775808 before the
    /// minus applies. A value that does not fit the type it takes is refused by the
    /// checker with `YEV3015`.
    Int(i128),
    /// An integer literal whose suffix fixes its type, with the type's name.
    IntTyped(i128, &'static str),
    /// A floating point literal such as `3.5`.
    Float(f64),
    /// A literal with a fractional part whose suffix fixes its type.
    FloatTyped(f64, &'static str),
    /// A string literal, with escapes already resolved.
    Str(String),
    /// A name: a variable, function or parameter.
    Ident(String),
    /// `&`: a borrow, written before the name it lends (part 11 §11.5).
    Amp,
    /// `@`: an attribute, written before the declaration it applies to (part 14 §14.1).
    At,
    /// `$`: the character before a macro's parameter.
    Dollar,
    /// `macro`: a declaration of a rewrite the compiler applies before it checks a program
    /// (part 14 §14.2).
    Macro,
    /// `$name`: a macro's parameter, written where the argument it stands for goes.
    MacroParam(String),

    // Keywords.
    /// `let`
    Let,
    /// `var`
    Var,
    /// `const`
    Const,
    /// `fn`
    Fn,
    /// `return`
    Return,
    /// `if`
    If,
    /// `else`
    Else,
    /// `while`
    While,
    /// `true`
    True,
    /// `false`
    False,
    /// `import`
    Import,
    /// `pub`
    Pub,
    /// `sealed`
    Sealed,
    /// `async`: a function that may suspend (part 13 §13.5).
    Async,
    /// `as`
    As,
    /// `as?`
    AsQuestion,
    /// `none`
    None,
    /// `enum`
    Enum,
    /// `struct`
    Struct,
    /// `record`
    Record,
    /// `extension`
    Extension,
    /// `trait`
    Trait,
    /// `match`
    Match,
    /// `when`
    When,
    /// `for`
    For,
    /// `in`
    In,
    /// `loop`
    Loop,
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `where`
    Where,
    /// `guard`
    Guard,
    /// `defer`
    Defer,

    // Punctuation.
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `,`
    Comma,
    /// `;`
    Semi,
    /// `:`
    Colon,
    /// `->`
    Arrow,
    /// `?`
    Question,
    /// `??`
    QuestionQuestion,
    /// `.`
    Dot,
    /// `[`
    LBracket,
    /// `]`
    RBracket,

    // Operators.
    /// `=`
    Assign,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `==`
    EqEq,
    /// `!=`
    BangEq,
    /// `<`
    Lt,
    /// `<=`
    LtEq,
    /// `>`
    Gt,
    /// `>=`
    GtEq,
    /// `&&`
    AndAnd,
    /// `||`
    OrOr,
    /// `!`
    Bang,

    /// The end of the file.
    Eof,
}

impl TokenKind {
    /// The keyword for an identifier, if it is a reserved word.
    pub fn keyword(word: &str) -> Option<TokenKind> {
        Some(match word {
            "let" => TokenKind::Let,
            "var" => TokenKind::Var,
            "const" => TokenKind::Const,
            "fn" => TokenKind::Fn,
            "return" => TokenKind::Return,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "import" => TokenKind::Import,
            "pub" => TokenKind::Pub,
            "sealed" => TokenKind::Sealed,
            "async" => TokenKind::Async,
            "as" => TokenKind::As,
            "none" => TokenKind::None,
            "enum" => TokenKind::Enum,
            "struct" => TokenKind::Struct,
            "record" => TokenKind::Record,
            "extension" => TokenKind::Extension,
            "trait" => TokenKind::Trait,
            "match" => TokenKind::Match,
            "when" => TokenKind::When,
            "for" => TokenKind::For,
            "in" => TokenKind::In,
            "loop" => TokenKind::Loop,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "where" => TokenKind::Where,
            "guard" => TokenKind::Guard,
            "defer" => TokenKind::Defer,
            "macro" => TokenKind::Macro,
            _ => return None,
        })
    }

    /// How the token is named inside an error message, for example
    /// `` `;` `` or `` identifier `total` ``.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Int(value) | TokenKind::IntTyped(value, _) => format!("integer `{value}`"),
            TokenKind::Float(value) | TokenKind::FloatTyped(value, _) => {
                format!("number `{value}`")
            }
            TokenKind::Str(_) => "string literal".to_string(),
            TokenKind::Ident(name) => format!("identifier `{name}`"),
            TokenKind::MacroParam(name) => format!("macro parameter `${name}`"),
            TokenKind::Eof => "end of file".to_string(),
            other => format!("`{}`", other.symbol()),
        }
    }

    /// The source text of a fixed token. Panics for tokens that carry a value.
    fn symbol(&self) -> &'static str {
        match self {
            TokenKind::Let => "let",
            TokenKind::Var => "var",
            TokenKind::Const => "const",
            TokenKind::Fn => "fn",
            TokenKind::Return => "return",
            TokenKind::If => "if",
            TokenKind::Else => "else",
            TokenKind::While => "while",
            TokenKind::True => "true",
            TokenKind::False => "false",
            TokenKind::Amp => "&",
            TokenKind::At => "@",
            TokenKind::Dollar => "$",
            TokenKind::Macro => "macro",
            TokenKind::Import => "import",
            TokenKind::Pub => "pub",
            TokenKind::Sealed => "sealed",
            TokenKind::Async => "async",
            TokenKind::As => "as",
            TokenKind::AsQuestion => "as?",
            TokenKind::None => "none",
            TokenKind::Colon => ":",
            TokenKind::Arrow => "->",
            TokenKind::Question => "?",
            TokenKind::QuestionQuestion => "??",
            TokenKind::Enum => "enum",
            TokenKind::Struct => "struct",
            TokenKind::Record => "record",
            TokenKind::Extension => "extension",
            TokenKind::Trait => "trait",
            TokenKind::Match => "match",
            TokenKind::When => "when",
            TokenKind::For => "for",
            TokenKind::In => "in",
            TokenKind::Loop => "loop",
            TokenKind::Break => "break",
            TokenKind::Continue => "continue",
            TokenKind::Where => "where",
            TokenKind::Guard => "guard",
            TokenKind::Defer => "defer",
            TokenKind::Dot => ".",
            TokenKind::LBracket => "[",
            TokenKind::RBracket => "]",
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::LBrace => "{",
            TokenKind::RBrace => "}",
            TokenKind::Comma => ",",
            TokenKind::Semi => ";",
            TokenKind::Assign => "=",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Percent => "%",
            TokenKind::EqEq => "==",
            TokenKind::BangEq => "!=",
            TokenKind::Lt => "<",
            TokenKind::LtEq => "<=",
            TokenKind::Gt => ">",
            TokenKind::GtEq => ">=",
            TokenKind::AndAnd => "&&",
            TokenKind::OrOr => "||",
            TokenKind::Bang => "!",
            TokenKind::Int(_)
            | TokenKind::IntTyped(..)
            | TokenKind::Float(_)
            | TokenKind::FloatTyped(..)
            | TokenKind::Str(_)
            | TokenKind::Ident(_)
            | TokenKind::MacroParam(_) => "literal",
            TokenKind::Eof => "end of file",
        }
    }
}

/// One token: what it is, and where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// The token's kind and payload.
    pub kind: TokenKind,
    /// Where the token appears in the source.
    pub span: Span,
}

impl Token {
    /// Build a token.
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_are_recognised() {
        assert_eq!(TokenKind::keyword("let"), Some(TokenKind::Let));
        assert_eq!(TokenKind::keyword("while"), Some(TokenKind::While));
        assert_eq!(TokenKind::keyword("print"), None);
    }

    #[test]
    fn describe_names_literals_and_identifiers() {
        assert_eq!(TokenKind::Int(7).describe(), "integer `7`");
        assert_eq!(
            TokenKind::Ident("total".to_string()).describe(),
            "identifier `total`"
        );
        assert_eq!(
            TokenKind::Str("hi".to_string()).describe(),
            "string literal"
        );
        assert_eq!(TokenKind::Semi.describe(), "`;`");
        assert_eq!(TokenKind::Eof.describe(), "end of file");
    }
}
