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
    /// Every module the file imports, in source order (part 05 §5.6).
    pub fn imports(&self) -> impl Iterator<Item = &ImportDecl> {
        self.items.iter().filter_map(|item| match item {
            Item::Import(decl) => Some(decl),
            _ => None,
        })
    }

    /// Every function declared at the top level, in source order.
    pub fn functions(&self) -> impl Iterator<Item = &FnDecl> {
        self.items.iter().filter_map(|item| match item {
            Item::Fn(decl) => Some(decl),
            _ => None,
        })
    }

    /// Every trait the file declares, in source order.
    pub fn traits(&self) -> impl Iterator<Item = &TraitDecl> {
        self.items.iter().filter_map(|item| match item {
            Item::Trait(decl) => Some(decl),
            _ => None,
        })
    }

    /// Every method the file declares, with the type it adds to and where the
    /// method's name appears.
    pub fn methods(&self) -> impl Iterator<Item = (&str, &ExtensionDecl, &FnDecl)> {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::Extension(decl) => Some(decl),
                _ => None,
            })
            .flat_map(|decl| {
                decl.methods
                    .iter()
                    .map(move |method| (decl.type_name.as_str(), decl, method))
            })
    }

    /// Every top-level statement, in source order.
    pub fn statements(&self) -> impl Iterator<Item = &Stmt> {
        self.items.iter().filter_map(|item| match item {
            Item::Stmt(stmt) => Some(stmt),
            _ => None,
        })
    }

    /// Every enum declared at the top level, in source order.
    pub fn enums(&self) -> impl Iterator<Item = &EnumDecl> {
        self.items.iter().filter_map(|item| match item {
            Item::Enum(decl) => Some(decl),
            _ => None,
        })
    }

    /// Every struct or record declared at the top level, in source order.
    pub fn structs(&self) -> impl Iterator<Item = &StructDecl> {
        self.items.iter().filter_map(|item| match item {
            Item::Struct(decl) => Some(decl),
            _ => None,
        })
    }
}

/// A top-level item.
#[derive(Clone, Debug)]
pub enum Item {
    /// An `import`: what this module takes from another (part 05 §5.6).
    Import(ImportDecl),
    /// A function declaration.
    Fn(FnDecl),
    /// An `enum` declaration.
    Enum(EnumDecl),
    /// A `struct` or a `record` declaration.
    Struct(StructDecl),
    /// An `extension` declaration: methods on a type, from part 09 §9.1.
    Extension(ExtensionDecl),
    /// A `trait` declaration: a set of method signatures a type may implement.
    Trait(TraitDecl),
    /// A statement that runs when the program starts.
    Stmt(Stmt),
    /// A `macro` declaration: a rewrite the compiler applies before it checks the program
    /// (part 14 §14.2).
    Macro(MacroDecl),
}

/// `import a.b;`, `import a.b.{X, Y};` or `import a.b as C;` (part 05 §5.6).
#[derive(Clone, Debug)]
pub struct ImportDecl {
    /// The module's name, with dots between its parts.
    pub module: String,
    /// The names it brings in, when it writes `.{X, Y}`.
    pub names: Vec<String>,
    /// The name the module itself is known by, when it writes `as C`.
    pub alias: Option<String>,
    /// The whole declaration.
    pub span: Span,
}

/// `trait Name { fn method(receiver: Self, ...) -> T; }`: the methods a type may
/// implement (part 09 §9.1 YEV-OBJ-09).
#[derive(Clone, Debug)]
pub struct TraitDecl {
    /// Whether the declaration says `pub`, which is what another module may reach
    /// (part 05 §5.6).
    pub public: bool,
    /// Whether the declaration says `sealed`: a sealed trait may be implemented only in
    /// the module that declares it (part 09 YEV-OBJ-14).
    pub sealed: bool,
    /// The trait's name.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// The type parameters it declares, `<T>`, with where each name appears
    /// (part 10 §10.3: `Iterable<T>`).
    pub type_params: Vec<(String, Span)>,
    /// The methods it declares, in order.
    pub methods: Vec<MethodSig>,
    /// The whole declaration.
    pub span: Span,
}

/// One method a trait declares: a name, a receiver and a signature. A trait's method
/// has no body in the bootstrap (YEV-OBJ-09).
#[derive(Clone, Debug)]
pub struct MethodSig {
    /// The method's name.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// The parameters, the receiver first.
    pub params: Vec<Param>,
    /// The type it returns, or `Unit` when the signature states none.
    pub return_type: Option<TypeSyntax>,
    /// The whole signature.
    pub span: Span,
}

/// `extension Type { fn name(receiver: Type, ...) -> T { ... } }`: methods a type
/// declares for itself (part 09 §9.1, YEV-OBJ-11).
///
/// The parser lowers each method to a function named `<Type>.<method>`, which no
/// program can write, so the rest of the compiler sees ordinary functions and only
/// the call site needs to know that a dot on a value can reach one.
#[derive(Clone, Debug)]
pub struct ExtensionDecl {
    /// Whether the declaration says `pub`, which is what another module may reach
    /// (part 05 §5.6).
    pub public: bool,
    /// The type the extension adds to, as written.
    pub type_name: String,
    /// Where the type name appears.
    pub type_span: Span,
    /// The trait it implements, when it implements one (YEV-OBJ-10).
    pub trait_name: Option<(String, Span)>,
    /// The arguments the trait is implemented for, `Iterable<Int64>` (part 10 §10.3).
    pub trait_args: Vec<TypeSyntax>,
    /// The methods it declares, lowered to functions.
    pub methods: Vec<FnDecl>,
    /// The module the declaration was written in, which the linker fills in: a method of a
    /// private extension is reachable only where it is declared (part 05 §5.6).
    pub module: String,
    /// The whole declaration.
    pub span: Span,
}

/// `enum Name { Case(field: T), Other }`: a closed set of cases that may carry data
/// (part 09 §9.1, part 07 §7.5).
#[derive(Clone, Debug)]
pub struct EnumDecl {
    /// Whether the declaration says `pub`, which is what another module may reach
    /// (part 05 §5.6).
    pub public: bool,
    /// The enum's name.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// Its cases, in the order they are declared.
    pub cases: Vec<CaseDecl>,
    /// The whole declaration.
    pub span: Span,
}

/// One case of an enum.
#[derive(Clone, Debug)]
pub struct CaseDecl {
    /// The case's name.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// The fields it carries, in order.
    pub fields: Vec<FieldDecl>,
    /// The whole case.
    pub span: Span,
}

/// `struct Name { field: T }` or `record Name { field: T }`: a value with named
/// fields (part 09 §9.1).
#[derive(Clone, Debug)]
pub struct StructDecl {
    /// The attributes written before the declaration (part 14 §14.1).
    pub attributes: Vec<Attribute>,
    /// Whether the declaration says `pub`, which is what another module may reach
    /// (part 05 §5.6).
    pub public: bool,
    /// The type's name.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// Its fields, in the order they are declared.
    pub fields: Vec<FieldDecl>,
    /// The whole declaration.
    pub span: Span,
}

/// `macro name($a, $b) { <expression> }`: a rewrite the compiler applies to every call
/// `name!(x, y)` before anything checks the program (part 14 §14.2).
#[derive(Clone, Debug)]
pub struct MacroDecl {
    /// The macro's name, which a call writes before `!`.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// Its parameters, in order, as the names after `$`.
    pub params: Vec<(String, Span)>,
    /// The expression each call is replaced with, with `$name` standing for an argument.
    pub body: Expr,
    /// The whole declaration.
    pub span: Span,
}

/// One attribute written before a declaration: `@name` or `@name("text")` (part 14 §14.1).
#[derive(Clone, Debug)]
pub struct Attribute {
    /// The attribute's name, without the `@`.
    pub name: String,
    /// What stands between the parentheses, when the attribute is written with one: the
    /// registry says which form each attribute takes, and the checker refuses the other
    /// (part 14 §14.1).
    pub argument: Option<AttributeArgument>,
    /// Where the attribute is written.
    pub span: Span,
}

/// What an attribute carries between its parentheses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttributeArgument {
    /// A text, written between double quotes: `@deprecated("use load_v2")`.
    Text(String),
    /// A name, written bare: `@derive(Eq)`.
    Name(String),
}

/// One field of a case or of a struct.
#[derive(Clone, Debug)]
pub struct FieldDecl {
    /// The field's name.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// The type the field holds.
    pub annotation: TypeSyntax,
}

/// `fn name(params) { body }`
#[derive(Clone, Debug)]
pub struct FnDecl {
    /// The attributes written before the declaration (part 14 §14.1).
    pub attributes: Vec<Attribute>,
    /// Whether the declaration says `pub`, which is what another module may reach
    /// (part 05 §5.6).
    pub public: bool,
    /// Whether the declaration says `async`: the function may suspend, so a call to it
    /// pushes a frame and only a function that may suspend itself may call it
    /// (part 13 §13.5).
    pub asynchronous: bool,
    /// The function's name.
    pub name: String,
    /// Where the name appears, for duplicate-name diagnostics.
    pub name_span: Span,
    /// The type parameters it declares, `<T, U>`, with where each name appears
    /// (part 07 §7.4 YEV-TYPE-16).
    pub type_params: Vec<(String, Span)>,
    /// The optimisation hints written before it, `inline`, `noinline` or `tailrec`: the
    /// compiler accepts them and the program means the same with them and without them
    /// (part 08 §8.4).
    pub hints: Vec<String>,
    /// The `where` clauses that constrain them (part 07 §7.4 YEV-TYPE-18).
    pub where_clauses: Vec<WhereClause>,
    /// The declared parameters, in order.
    pub params: Vec<Param>,
    /// The type the function returns, or `Unit` when the declaration states none.
    pub return_type: Option<TypeSyntax>,
    /// `requires <condition>`: what has to hold when the function is called, checked at
    /// run time and never presented as proven (part 12 §12.8).
    pub requires: Vec<Expr>,
    /// `ensures <condition>`: what has to hold when it returns, with `result` naming the
    /// value it returns.
    pub ensures: Vec<Expr>,
    /// The body, run in a fresh scope.
    pub body: Vec<Stmt>,
    /// The whole declaration.
    pub span: Span,
}

/// `where T: Show`: a type parameter constrained to a trait (part 07 §7.4
/// YEV-TYPE-18). The clause grants that trait's methods on the parameter inside the
/// body, and it is discharged at the call site, where the type is known.
#[derive(Clone, Debug)]
pub struct WhereClause {
    /// The type parameter the clause constrains.
    pub parameter: String,
    /// Where the parameter's name appears.
    pub parameter_span: Span,
    /// The trait it is constrained to.
    pub trait_name: String,
    /// Where the trait's name appears.
    pub trait_span: Span,
    /// The arguments the trait is constrained for, `Iterable<Int64>` (part 10 §10.3).
    pub trait_args: Vec<TypeSyntax>,
}

/// `fn (x: Int64) -> Int64 { ... }`: an anonymous function, written where a value is
/// wanted. Its type is the function type of its signature, and a name it reads from
/// outside is captured as a copy taken once, where it is written (part 08 §8.5).
#[derive(Clone, Debug)]
pub struct Lambda {
    /// The parameters, in order.
    pub params: Vec<Param>,
    /// The type it returns, or `Unit` when the signature states none.
    pub return_type: Option<TypeSyntax>,
    /// The body, run in a scope of its own with the captured values beside it.
    pub body: Vec<Stmt>,
    /// The whole expression.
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
    /// `Some(mutable)` when the type is written `&T` or `&mut T`: a borrow, which lives
    /// for the call it is passed to (part 11 §11.5).
    pub borrow: Option<bool>,
    /// The type's name, such as `Int32` or `Option`.
    pub name: String,
    /// Where the name appears.
    pub name_span: Span,
    /// The arguments between `<` and `>`, in order.
    pub args: Vec<TypeSyntax>,
    /// The element types when the type is a tuple, written `(A, B)`. A tuple has no
    /// name, so `name` is empty in that case.
    pub tuple: Option<Vec<TypeSyntax>>,
    /// The length of an `Array<T, N>`, which is a number rather than a type.
    pub length: Option<usize>,
    /// The output of a function type, `(A, B) -> R`, which `args` gives the inputs of.
    pub output: Option<Box<TypeSyntax>>,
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
    /// `for (item in iterable) { .. }`
    For {
        /// The name each value is bound to.
        item: String,
        /// Where the name appears.
        item_span: Span,
        /// What is being iterated.
        iterable: Expr,
        /// Run once per value.
        body: Vec<Stmt>,
        /// The whole statement.
        span: Span,
    },
    /// `loop { .. }`, which repeats until `break`.
    Loop {
        /// Run once per iteration.
        body: Vec<Stmt>,
        /// The whole statement.
        span: Span,
    },
    /// `guard <condition> else { ... }`: the condition has to hold, and the `else`
    /// block leaves the function when it does not (part 10 §10.1).
    Guard {
        /// The condition that has to hold.
        condition: Box<Expr>,
        /// What runs when it does not, which cannot fall through.
        otherwise: Vec<Stmt>,
        /// The whole statement.
        span: Span,
    },
    /// `defer { ... }`: the block runs when the enclosing scope exits, in reverse order
    /// (part 10 §10.1).
    Defer {
        /// The block.
        body: Vec<Stmt>,
        /// The whole statement.
        span: Span,
    },
    /// `break;`
    Break(Span),
    /// `continue;`
    Continue(Span),
    /// `match value { when Pattern { .. } }`
    Match {
        /// The value being matched.
        value: Expr,
        /// The arms, in order.
        arms: Vec<MatchArm>,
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
            | Stmt::Block { span, .. }
            | Stmt::For { span, .. }
            | Stmt::Loop { span, .. }
            | Stmt::Guard { span, .. }
            | Stmt::Defer { span, .. }
            | Stmt::Match { span, .. } => *span,
            Stmt::Break(span) | Stmt::Continue(span) => *span,
            Stmt::Expr(expr) => expr.span(),
        }
    }
}

/// One arm of a `match`.
#[derive(Clone, Debug)]
pub struct MatchArm {
    /// What the arm matches.
    pub pattern: Pattern,
    /// An extra condition, which must hold for the arm to be taken.
    pub guard: Option<Expr>,
    /// Run when the arm is taken.
    pub body: Vec<Stmt>,
    /// The whole arm.
    pub span: Span,
}

/// A pattern in a `match` arm.
#[derive(Clone, Debug)]
pub enum Pattern {
    /// `Case` or `Case(a, _)`: one case of an enum, with a name for each field it
    /// carries, or `_` for a field the arm does not use.
    Case {
        /// The case's name.
        name: String,
        /// Where the name appears.
        name_span: Span,
        /// One entry per field, in the case's order.
        bindings: Vec<Option<String>>,
        /// The whole pattern.
        span: Span,
    },
    /// A bare name, which binds the whole matched value.
    Binding {
        /// The name.
        name: String,
        /// Where it appears.
        span: Span,
    },
    /// `_`, which matches anything and binds nothing.
    Wildcard(Span),
}

impl Pattern {
    /// The source range this pattern covers.
    pub fn span(&self) -> Span {
        match self {
            Pattern::Case { span, .. } | Pattern::Binding { span, .. } => *span,
            Pattern::Wildcard(span) => *span,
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
    /// `[a, b, c]`, a list of values of one type.
    List(Vec<Expr>, Span),
    /// `[key: value, ...]`, a map of keys of one type to values of another.
    Map(Vec<(Expr, Expr)>, Span),
    /// `(a, b)`, a grouping of values of fixed types (part 07 §7.2).
    Tuple(Vec<Expr>, Span),
    /// `value[i]`: one element of an array, a list or a vector, by position.
    Index {
        /// The collection being read.
        value: Box<Expr>,
        /// Which element, counted from zero.
        index: Box<Expr>,
        /// The whole expression.
        span: Span,
    },
    /// `value.0`: one element of a tuple, by position.
    Element {
        /// The tuple being read.
        value: Box<Expr>,
        /// Which element, counted from zero.
        index: usize,
        /// Where the index appears.
        index_span: Span,
        /// The whole expression.
        span: Span,
    },
    /// `value.field`.
    Field {
        /// The value the field belongs to.
        value: Box<Expr>,
        /// The field's name.
        name: String,
        /// Where the name appears.
        name_span: Span,
        /// The whole expression.
        span: Span,
    },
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
    /// `$name`: a macro's parameter, written in the macro's body where an argument goes
    /// (part 14 §14.2). It never reaches the checker: expansion replaces it.
    MacroParam {
        /// The parameter's name, without the `$`.
        name: String,
        /// Where it appears.
        span: Span,
    },
    /// `name!(args)`: a call the compiler replaces with the macro's body before anything checks
    /// the program (part 14 §14.2). It never reaches the checker.
    MacroCall {
        /// The macro's name.
        name: String,
        /// Where the name appears.
        name_span: Span,
        /// The arguments, in order.
        args: Vec<Expr>,
        /// The whole expression.
        span: Span,
    },
    /// `value?`: the `ok` inside a `Result`, or the error returned at once (part 12 §12.8).
    Try {
        /// The `Result` being unwrapped.
        value: Box<Expr>,
        /// Where it is written.
        span: Span,
    },
    /// `&value` or `&mut value`: a borrow, which lives for the call it is passed to
    /// (part 11 §11.5).
    Borrow {
        /// Whether it is written `&mut`.
        mutable: bool,
        /// The handle being lent.
        value: Box<Expr>,
        /// Where it is written.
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
    /// A call to a named function, such as `print(x)`, or the construction of a
    /// struct or an enum case, such as `Point(1.0, 2.0)`.
    Call {
        /// The function's name.
        callee: String,
        /// Where the name appears.
        callee_span: Span,
        /// The arguments, in order.
        args: Vec<Arg>,
        /// The whole call.
        span: Span,
    },
    /// An anonymous function, `fn (x: Int64) -> Int64 { ... }`, which is a value of the
    /// function type of its signature (part 08 §8.5).
    Lambda(Box<Lambda>),
    /// A call through an expression that is not a name: a field that holds a
    /// function, a position that holds one, or a parenthesised expression.
    CallValue {
        /// The expression whose value is called.
        callee: Box<Expr>,
        /// The arguments, in order.
        args: Vec<Arg>,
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
            | Expr::MacroParam { span, .. }
            | Expr::MacroCall { span, .. }
            | Expr::None(span)
            | Expr::List(_, span)
            | Expr::Map(_, span)
            | Expr::Tuple(_, span) => *span,
            Expr::Lambda(lambda) => lambda.span,
            Expr::Var { span, .. } => *span,
            Expr::Try { span, .. }
            | Expr::Borrow { span, .. }
            | Expr::Unary { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Call { span, .. }
            | Expr::CallValue { span, .. }
            | Expr::Cast { span, .. }
            | Expr::Fallback { span, .. }
            | Expr::Field { span, .. }
            | Expr::Index { span, .. }
            | Expr::Element { span, .. } => *span,
        }
    }
}

/// One argument of a call.
#[derive(Clone, Debug)]
pub struct Arg {
    /// The field's name when the argument is written `name: value`.
    pub name: Option<String>,
    /// Where the name appears, when there is one.
    pub name_span: Option<Span>,
    /// The value.
    pub value: Expr,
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
