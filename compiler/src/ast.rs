//! The abstract syntax tree produced by the parser.
//!
//! Nodes keep the spans they were built from, so later phases can point at the
//! source that caused an error.

use crate::span::Span;

/// A whole source file: top-level functions and top-level statements.
#[derive(Clone, Debug)]
pub struct Program {
    /// Top-level items, in source order.
    pub items: Vec<Item>,
}

impl Program {
    /// Every function declared at the top level, in source order.
    pub fn functions(&self) -> impl Iterator<Item = &FnDecl> {
        self.items.iter().filter_map(|item| match item {
            Item::Fn(decl) => Some(decl),
            Item::Stmt(_) => None,
        })
    }

    /// Every top-level statement, in source order.
    pub fn statements(&self) -> impl Iterator<Item = &Stmt> {
        self.items.iter().filter_map(|item| match item {
            Item::Stmt(stmt) => Some(stmt),
            Item::Fn(_) => None,
        })
    }
}

/// A top-level item.
#[derive(Clone, Debug)]
pub enum Item {
    /// A function declaration.
    Fn(FnDecl),
    /// A statement that runs when the program starts.
    Stmt(Stmt),
}

/// `fn name(params) { body }`
#[derive(Clone, Debug)]
pub struct FnDecl {
    /// The function's name.
    pub name: String,
    /// Where the name appears, for duplicate-name diagnostics.
    pub name_span: Span,
    /// The declared parameters, in order.
    pub params: Vec<Param>,
    /// The type the function returns, or `Unit` when the declaration states none.
    pub return_type: Option<TypeSyntax>,
    /// The body, run in a fresh scope.
    pub body: Vec<Stmt>,
    /// The whole declaration.
    pub span: Span,
}

/// One declared parameter.
#[derive(Clone, Debug)]
pub struct Param {
    /// The parameter's name.
    pub name: String,
    /// Where it appears in the declaration.
    pub span: Span,
    /// The type the parameter takes. A parameter states its type: a type is not
    /// inferred across the interface of a function (part 07 YEV-TYPE-09).
    pub annotation: Option<TypeSyntax>,
}

/// A type as it is written in the source.
///
/// The checker turns this into a [`crate::types::Type`], and reports the names it
/// does not know against the span kept here.
#[derive(Clone, Debug)]
pub struct TypeSyntax {
    /// The type's name, such as `Int32` or `Option`.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// The arguments between `<` and `>`, in order.
    pub args: Vec<TypeSyntax>,
    /// Whether the type was written with `?` in front of it.
    pub optional: bool,
    /// The whole type.
    pub span: Span,
}

/// How a declaration binds a name.
///
/// Part 06 YEV-LEX-10 and YEV-LEX-11: `let` binds a name once, `var` allows the
/// name to change, and `const` binds a name to a value known when the program is
/// compiled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindKind {
    /// `let`: bound once.
    Let,
    /// `var`: may be assigned to again.
    Var,
    /// `const`: bound once, to a literal.
    Const,
}

/// A statement.
#[derive(Clone, Debug)]
pub enum Stmt {
    /// `let name = value;` or `var name = value;`
    Let {
        /// How the name was bound: `let`, `var` or `const`.
        kind: BindKind,
        /// The new variable.
        name: String,
        /// Where the name appears.
        name_span: Span,
        /// The type the name is declared to hold, if the program states one.
        annotation: Option<TypeSyntax>,
        /// The value it is bound to.
        value: Expr,
        /// The whole statement.
        span: Span,
    },
    /// `name = value;` for an existing variable.
    Assign {
        /// The variable being updated.
        name: String,
        /// Where the name appears.
        name_span: Span,
        /// The new value.
        value: Expr,
        /// The whole statement.
        span: Span,
    },
    /// A bare expression, evaluated for its effect.
    Expr(Expr),
    /// `if (cond) { .. } else { .. }`
    If {
        /// The condition; it must evaluate to a boolean.
        cond: Expr,
        /// Run when the condition is true.
        then_branch: Vec<Stmt>,
        /// Run when the condition is false, if present.
        else_branch: Option<ElseBranch>,
        /// The whole statement.
        span: Span,
    },
    /// `while (cond) { .. }`
    While {
        /// The condition; it must evaluate to a boolean.
        cond: Expr,
        /// Run once per iteration.
        body: Vec<Stmt>,
        /// The whole statement.
        span: Span,
    },
    /// `return expr;` or `return;`
    Return {
        /// The returned value, absent for a bare `return;`.
        value: Option<Expr>,
        /// The whole statement.
        span: Span,
    },
    /// A bare `{ .. }` block, which introduces its own scope.
    Block {
        /// The statements inside the braces.
        stmts: Vec<Stmt>,
        /// The whole block.
        span: Span,
    },
}

impl Stmt {
    /// The source range this statement covers.
    pub fn span(&self) -> Span {
        match self {
            Stmt::Let { span, .. }
            | Stmt::Assign { span, .. }
            | Stmt::If { span, .. }
            | Stmt::While { span, .. }
            | Stmt::Return { span, .. }
            | Stmt::Block { span, .. } => *span,
            Stmt::Expr(expr) => expr.span(),
        }
    }
}

/// What follows an `if` branch when the condition is false.
#[derive(Clone, Debug)]
pub enum ElseBranch {
    /// `else { .. }`
    Block(Vec<Stmt>),
    /// `else if (cond) { .. }`, kept as a nested `if` statement.
    If(Box<Stmt>),
}

/// An expression.
#[derive(Clone, Debug)]
pub enum Expr {
    /// An integer literal, held in 128 bits so the lowest 64-bit value can be
    /// written with a minus sign in front of it.
    Int(i128, Span),
    /// An integer literal whose suffix names its type, with that type's name.
    IntTyped {
        /// The value.
        value: i128,
        /// The type the suffix names.
        type_name: &'static str,
        /// Where the literal appears.
        span: Span,
    },
    /// A literal with a fractional part whose suffix names its type.
    FloatTyped {
        /// The value.
        value: f64,
        /// The type the suffix names.
        type_name: &'static str,
        /// Where the literal appears.
        span: Span,
    },
    /// A floating point literal.
    Float(f64, Span),
    /// A string literal.
    Str(String, Span),
    /// `true` or `false`.
    Bool(bool, Span),
    /// `none`, the absent value of an optional type.
    None(Span),
    /// `value as Type`, or `value as? Type` for the fallible form.
    Cast {
        /// The value being converted.
        value: Box<Expr>,
        /// Whether the conversion is the fallible form, `as?`.
        fallible: bool,
        /// The type the program asks for.
        target: TypeSyntax,
        /// The whole expression.
        span: Span,
    },
    /// `value ?? fallback`: the value inside an optional, or the fallback.
    Fallback {
        /// The optional (or result) being unwrapped.
        value: Box<Expr>,
        /// What to use when it is absent.
        fallback: Box<Expr>,
        /// The whole expression.
        span: Span,
    },
    /// A variable reference.
    Var {
        /// The variable's name.
        name: String,
        /// Where it appears.
        span: Span,
    },
    /// A prefix operator applied to one operand.
    Unary {
        /// The operator.
        op: UnOp,
        /// The operand.
        operand: Box<Expr>,
        /// The whole expression.
        span: Span,
    },
    /// An infix operator applied to two operands.
    Binary {
        /// The operator.
        op: BinOp,
        /// The left operand.
        lhs: Box<Expr>,
        /// The right operand.
        rhs: Box<Expr>,
        /// The whole expression.
        span: Span,
    },
    /// A call to a named function, such as `print(x)`.
    Call {
        /// The function's name.
        callee: String,
        /// Where the name appears.
        callee_span: Span,
        /// The arguments, in order.
        args: Vec<Expr>,
        /// The whole call.
        span: Span,
    },
}

impl Expr {
    /// The source range this expression covers.
    pub fn span(&self) -> Span {
        match self {
            Expr::Int(_, span)
            | Expr::IntTyped { span, .. }
            | Expr::FloatTyped { span, .. }
            | Expr::Float(_, span)
            | Expr::Str(_, span)
            | Expr::Bool(_, span)
            | Expr::None(span) => *span,
            Expr::Var { span, .. } => *span,
            Expr::Unary { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Call { span, .. }
            | Expr::Cast { span, .. }
            | Expr::Fallback { span, .. } => *span,
        }
    }
}

/// A prefix operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    /// `-x`
    Neg,
    /// `!x`
    Not,
}

impl UnOp {
    /// The operator's source text.
    pub fn symbol(self) -> &'static str {
        match self {
            UnOp::Neg => "-",
            UnOp::Not => "!",
        }
    }
}

/// An infix operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Rem,
    /// `==`
    Eq,
    /// `!=`
    NotEq,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `&&`
    And,
    /// `||`
    Or,
}

impl BinOp {
    /// The operator's source text.
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::NotEq => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}
