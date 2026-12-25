//! The type checker: every value has a static type, checked before the program
//! runs (specification part 07 §7.1, §7.3, §7.6).
//!
//! The checker walks the program after the resolver has settled names, arity and
//! mutability. It proves three things that the resolver cannot: that every
//! expression has a type, that the two sides of an operator agree, and that a
//! value is never used as a type it is not. What it records for the interpreter is
//! the type of every arithmetic expression, so a fixed width is enforced when the
//! program runs as well as when it is compiled.

use std::collections::HashMap;

use crate::ast::{BinOp, ElseBranch, Expr, Program, Stmt, TypeSyntax, UnOp};
use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;
use crate::types::{signed_value, Type};

/// `print`, the only builtin that existed before the type system and the only one
/// that takes any number of arguments.
pub const PRINT: &str = "print";

/// `some(value)`, which builds a `?T`.
pub const SOME: &str = "some";

/// `ok(value)`, which builds the success half of a `Result`.
pub const OK: &str = "ok";

/// `err(value)`, which builds the failure half of a `Result`.
pub const ERR: &str = "err";

/// The builtins that are not declared in the program, with their arity.
pub fn builtin_arity(name: &str) -> Option<Option<usize>> {
    match name {
        PRINT => Some(None),
        SOME | OK | ERR => Some(Some(1)),
        _ => None,
    }
}

/// What the checker learned that the interpreter needs: the type of each
/// arithmetic expression, keyed by the source range it covers.
pub struct Checked {
    /// Every arithmetic expression's type, so a fixed width is enforced at run time.
    pub arithmetic: HashMap<(usize, usize), Type>,
}

/// Check a resolved program.
pub fn check(program: &Program) -> Result<Checked, Diagnostic> {
    let mut checker = Checker::new();
    checker.check_program(program)?;
    Ok(Checked {
        arithmetic: checker.arithmetic,
    })
}

/// A function's type: what it takes and what it returns.
#[derive(Clone)]
struct Signature {
    params: Vec<Type>,
    result: Type,
}

struct Checker {
    functions: HashMap<String, Signature>,
    /// Each scope maps a name to its type. Narrowed bindings live in their own
    /// scope, so leaving the branch restores the optional type.
    scopes: Vec<HashMap<String, Type>>,
    /// The type the function being checked returns, and `None` at the top level.
    returns: Option<Type>,
    /// The function being checked, for the diagnostic that names it.
    function: Option<String>,
    arithmetic: HashMap<(usize, usize), Type>,
}

impl Checker {
    fn new() -> Self {
        Self {
            functions: HashMap::new(),
            scopes: vec![HashMap::new()],
            returns: None,
            function: None,
            arithmetic: HashMap::new(),
        }
    }

    // ------------------------------------------------------------- the program

    fn check_program(&mut self, program: &Program) -> Result<(), Diagnostic> {
        for function in program.functions() {
            let mut params = Vec::new();
            for param in &function.params {
                let syntax = param
                    .annotation
                    .as_ref()
                    .expect("the parser asks for a type");
                params.push(self.resolve_type(syntax)?);
            }
            let result = match &function.return_type {
                Some(syntax) => self.resolve_type(syntax)?,
                None => Type::Unit,
            };
            self.functions
                .insert(function.name.clone(), Signature { params, result });
        }

        for statement in program.statements() {
            self.check_stmt(statement)?;
        }

        for function in program.functions() {
            let signature = self
                .functions
                .get(&function.name)
                .expect("every function has a signature")
                .clone();
            let scope: HashMap<String, Type> = function
                .params
                .iter()
                .map(|param| param.name.clone())
                .zip(signature.params.iter().cloned())
                .collect();
            self.scopes.push(scope);
            self.returns = Some(signature.result.clone());
            self.function = Some(function.name.clone());
            for statement in &function.body {
                self.check_stmt(statement)?;
            }
            if signature.result != Type::Unit && !always_returns(&function.body) {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3024",
                    format!(
                        "`{}` declares `-> {}` but can reach its end without a `return`",
                        function.name, signature.result
                    ),
                    function.name_span,
                ));
            }
            self.returns = None;
            self.function = None;
            self.scopes.pop();
        }
        Ok(())
    }

    // ---------------------------------------------------------- statements

    fn check_stmt(&mut self, statement: &Stmt) -> Result<(), Diagnostic> {
        match statement {
            Stmt::Let {
                name,
                annotation,
                value,
                ..
            } => {
                let expected = match annotation {
                    Some(syntax) => Some(self.resolve_type(syntax)?),
                    None => None,
                };
                let found = self.check_expr(value, expected.as_ref())?;
                self.scopes
                    .last_mut()
                    .expect("there is always a scope")
                    .insert(name.clone(), found);
                Ok(())
            }
            Stmt::Assign { name, value, .. } => {
                let expected = self.lookup(name).cloned();
                match expected {
                    Some(expected) => {
                        self.check_expr(value, Some(&expected))?;
                        Ok(())
                    }
                    // The resolver reports a name that is not declared; a program
                    // that reaches here has one, so this cannot happen.
                    None => Ok(()),
                }
            }
            Stmt::Expr(expr) => {
                self.check_expr(expr, None)?;
                Ok(())
            }
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.check_expr(cond, Some(&Type::Bool))?;
                let narrowings = self.narrowing(cond);
                self.scopes.push(narrowings.then_branch);
                for statement in then_branch {
                    self.check_stmt(statement)?;
                }
                self.scopes.pop();
                if let Some(branch) = else_branch {
                    self.scopes.push(narrowings.else_branch);
                    match branch {
                        ElseBranch::Block(statements) => {
                            for statement in statements {
                                self.check_stmt(statement)?;
                            }
                        }
                        ElseBranch::If(nested) => self.check_stmt(nested)?,
                    }
                    self.scopes.pop();
                }
                Ok(())
            }
            Stmt::While { cond, body, .. } => {
                self.check_expr(cond, Some(&Type::Bool))?;
                self.scopes.push(HashMap::new());
                for statement in body {
                    self.check_stmt(statement)?;
                }
                self.scopes.pop();
                Ok(())
            }
            Stmt::Return { value, span } => {
                let expected = self.returns.clone().unwrap_or(Type::Unit);
                match value {
                    Some(expr) => {
                        self.check_expr(expr, Some(&expected))?;
                    }
                    None => {
                        if expected != Type::Unit {
                            return Err(mismatch(&expected, &Type::Unit, *span));
                        }
                    }
                }
                Ok(())
            }
            Stmt::Block { stmts, .. } => {
                self.scopes.push(HashMap::new());
                for statement in stmts {
                    self.check_stmt(statement)?;
                }
                self.scopes.pop();
                Ok(())
            }
        }
    }

    /// The bindings an `if` condition proves inside its branches.
    ///
    /// One shape is enough for the rule part 07 YEV-TYPE-05 states: `x != none`
    /// proves `x` is present in the branch it guards, and `x == none` proves it in
    /// the other branch. A value that is optional and never checked is never used
    /// as its inner type, which is what the rule forbids.
    fn narrowing(&self, cond: &Expr) -> Narrowings {
        let mut narrowings = Narrowings::default();
        let Expr::Binary { op, lhs, rhs, .. } = cond else {
            return narrowings;
        };
        let (name, narrowed_op) = match (op, &**lhs, &**rhs) {
            (BinOp::NotEq, Expr::Var { name, .. }, Expr::None(_)) => (name, BinOp::NotEq),
            (BinOp::NotEq, Expr::None(_), Expr::Var { name, .. }) => (name, BinOp::NotEq),
            (BinOp::Eq, Expr::Var { name, .. }, Expr::None(_)) => (name, BinOp::Eq),
            (BinOp::Eq, Expr::None(_), Expr::Var { name, .. }) => (name, BinOp::Eq),
            _ => return narrowings,
        };
        let Some(found) = self.lookup(name) else {
            return narrowings;
        };
        let Some(inner) = found.inner().cloned() else {
            return narrowings;
        };
        let binding = [(name.clone(), inner)].into_iter().collect();
        match narrowed_op {
            BinOp::NotEq => narrowings.then_branch = binding,
            _ => narrowings.else_branch = binding,
        }
        narrowings
    }

    // --------------------------------------------------------- expressions

    /// Check an expression, with the type the context expects when there is one.
    fn check_expr(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Diagnostic> {
        match expr {
            Expr::Int(magnitude, span) => {
                let magnitude = u128::try_from(*magnitude)
                    .expect("a literal's magnitude is written without a sign");
                return self.integer_literal(magnitude, false, *span, expected);
            }
            Expr::Float(value, span) => return self.float_literal(*value, false, *span, expected),
            Expr::IntTyped {
                type_name, span, ..
            }
            | Expr::FloatTyped {
                type_name, span, ..
            } => {
                let found = self
                    .type_of_suffix(type_name)
                    .expect("the lexer checked the suffix name");
                return self.require(found, expected, *span);
            }
            Expr::None(span) => {
                return match expected {
                    Some(found) if found.is_optional() => Ok(found.clone()),
                    _ => Err(cannot_infer("`none`", *span)),
                };
            }
            Expr::Unary {
                op: UnOp::Neg,
                operand,
                span,
            } => {
                // A negated literal takes the type the context expects, so that
                // `-128` is an `Int8` in an `Int8` place.
                if let Some(magnitude) = integer_literal_magnitude(operand) {
                    return self.integer_literal(magnitude, true, *span, expected);
                }
                if let Some(value) = float_literal_value(operand) {
                    return self.float_literal(value, true, *span, expected);
                }
                let found = self.check_expr(operand, expected)?;
                if !found.is_numeric() || matches!(found, Type::UInt(_)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3019",
                        format!("`-` cannot be applied to `{found}`"),
                        *span,
                    ));
                }
                self.record(*span, found.clone());
                return self.require(found, expected, *span);
            }
            Expr::Call {
                callee, args, span, ..
            } => {
                return self.check_call(callee, args, *span, expected);
            }
            Expr::Cast {
                value,
                fallible,
                target,
                span,
            } => {
                let from = self.check_expr(value, None)?;
                let to = self.resolve_type(target)?;
                if !from.is_numeric() || !to.is_numeric() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3025",
                        format!(
                            "`as` converts between numeric types, and this converts `{from}` to `{to}`"
                        ),
                        *span,
                    ));
                }
                let found = if *fallible {
                    Type::Option(Box::new(to))
                } else {
                    to
                };
                return self.require(found, expected, *span);
            }
            Expr::Fallback {
                value,
                fallback,
                span,
            } => {
                let found = self.check_expr(value, None)?;
                let inner = match &found {
                    Type::Option(inner) => (**inner).clone(),
                    Type::Result(ok, _) => (**ok).clone(),
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3022",
                            format!("`??` needs an optional value on its left, and `{other}` is not optional"),
                            *span,
                        ));
                    }
                };
                self.check_expr(fallback, Some(&inner))?;
                return self.require(inner, expected, *span);
            }
            _ => {}
        }
        let found = self.infer(expr)?;
        self.require(found, expected, expr.span())
    }

    /// The type of an expression the context does not constrain.
    fn infer(&mut self, expr: &Expr) -> Result<Type, Diagnostic> {
        match expr {
            Expr::Str(_, _) => Ok(Type::String),
            Expr::Bool(_, _) => Ok(Type::Bool),
            Expr::Var { name, span } => match self.lookup(name) {
                Some(found) => Ok(found.clone()),
                // The resolver reports an undeclared name; a program that reaches
                // here has one, so this cannot happen.
                None => Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3005",
                    format!("undefined variable `{name}`"),
                    *span,
                )),
            },
            Expr::Unary {
                op: UnOp::Not,
                operand,
                span,
            } => {
                self.check_expr(operand, Some(&Type::Bool))?;
                self.require(Type::Bool, None, *span)
            }
            Expr::Binary { op, lhs, rhs, span } => self.infer_binary(*op, lhs, rhs, *span),
            // Everything else takes its type from the expectation, and is handled
            // by `check_expr`; reaching here means the expectation was missing.
            Expr::None(span) => Err(cannot_infer("`none`", *span)),
            other => {
                let span = other.span();
                Err(cannot_infer("this value", span))
            }
        }
    }

    fn infer_binary(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        match op {
            BinOp::And | BinOp::Or => {
                self.check_expr(lhs, Some(&Type::Bool))?;
                self.check_expr(rhs, Some(&Type::Bool))?;
                Ok(Type::Bool)
            }
            BinOp::Eq | BinOp::NotEq => {
                let left = self.check_expr(lhs, None)?;
                self.check_expr(rhs, Some(&left))?;
                Ok(Type::Bool)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                // Text has no ordering in part 07: it has equality and nothing more.
                if self.number_beside_a_literal(lhs, rhs)?.is_some() {
                    return Ok(Type::Bool);
                }
                let left = self.check_expr(lhs, None)?;
                if !left.is_numeric() {
                    let right = self.check_expr(rhs, None)?;
                    return Err(binary_error(op, &left, &right, span));
                }
                self.check_expr(rhs, Some(&left))?;
                Ok(Type::Bool)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                if let Some(found) = self.number_beside_a_literal(lhs, rhs)? {
                    self.record(span, found.clone());
                    return Ok(found);
                }
                let left = self.check_expr(lhs, None)?;
                if op == BinOp::Add && left == Type::String {
                    self.check_expr(rhs, Some(&Type::String))?;
                    self.record(span, Type::String);
                    return Ok(Type::String);
                }
                if !left.is_numeric() {
                    let right = self.check_expr(rhs, None)?;
                    return Err(binary_error(op, &left, &right, span));
                }
                if op == BinOp::Rem && left.is_float() {
                    return Err(binary_error(op, &left, &left, span));
                }
                self.check_expr(rhs, Some(&left))?;
                self.record(span, left.clone());
                Ok(left)
            }
        }
    }

    /// A number on one side and an untyped literal on the other: the literal takes
    /// the number's type, whichever side it is written on.
    fn number_beside_a_literal(
        &mut self,
        lhs: &Expr,
        rhs: &Expr,
    ) -> Result<Option<Type>, Diagnostic> {
        let (literal, other) = match (untyped_number(lhs), untyped_number(rhs)) {
            (true, false) => (lhs, rhs),
            (false, true) => (rhs, lhs),
            _ => return Ok(None),
        };
        let found = self.check_expr(other, None)?;
        if !found.is_numeric() {
            return Ok(None);
        }
        self.check_expr(literal, Some(&found))?;
        Ok(Some(found))
    }

    fn check_call(
        &mut self,
        callee: &str,
        args: &[Expr],
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        match callee {
            PRINT => {
                for argument in args {
                    let found = self.check_expr(argument, None)?;
                    if !printable(&found) {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3023",
                            format!(
                                "`print` cannot write a value of type `{found}`: a program prints a number, a `Bool` or a `String`"
                            ),
                            argument.span(),
                        ));
                    }
                }
                self.require(Type::Unit, expected, span)
            }
            SOME => {
                // `some(4)` in an `?Int8` place is an `Int8`: the expectation
                // reaches the argument, as it does for `ok` and `err`.
                let wanted = expected.and_then(|found| found.inner().cloned());
                let inner = self.check_expr(&args[0], wanted.as_ref())?;
                self.require(Type::Option(Box::new(inner)), expected, span)
            }
            OK | ERR => {
                let wanted = match expected {
                    Some(found @ Type::Result(_, _)) => found.clone(),
                    _ => {
                        return Err(cannot_infer(&format!("`{callee}(...)`"), span));
                    }
                };
                let Type::Result(ok, error) = wanted.clone() else {
                    unreachable!("the match above accepts only a Result")
                };
                let wanted_half = if callee == OK { ok } else { error };
                self.check_expr(&args[0], Some(&wanted_half))?;
                Ok(wanted)
            }
            _ => {
                let Some(signature) = self.functions.get(callee).cloned() else {
                    // The resolver reports an unknown function; a program that
                    // reaches here has one.
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3009",
                        format!("unknown function `{callee}`"),
                        span,
                    ));
                };
                for (argument, param) in args.iter().zip(signature.params.iter()) {
                    self.check_expr(argument, Some(param))?;
                }
                self.require(signature.result, expected, span)
            }
        }
    }

    // ------------------------------------------------------------- literals

    /// The type of an integer literal, with the context's expectation applied.
    fn integer_literal(
        &mut self,
        magnitude: u128,
        negated: bool,
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let found = match expected {
            Some(wanted) if wanted.is_integer() => wanted.clone(),
            // A whole number the context does not type takes `Int64`, and it has
            // to fit that type: a larger value states its type with a suffix.
            _ => Type::default_integer(),
        };
        if found.is_integer() && !found.integer_fits(magnitude, negated) {
            let bounds = found.integer_bounds().expect("an integer type has bounds");
            let value = match signed_value(magnitude, negated) {
                Some(value) => value.to_string(),
                None => format!("{magnitude}"),
            };
            let range = format!("{} to {}", bounds.min, bounds.max);
            return Err(does_not_fit(&value, &found, &range, span));
        }
        self.require(found, expected, span)
    }

    /// The type of a number with a fractional part.
    fn float_literal(
        &mut self,
        value: f64,
        negated: bool,
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let value = if negated { -value } else { value };
        let found = match expected {
            Some(wanted) if wanted.is_float() => {
                let bound = wanted.float_bound().expect("a float type has a bound");
                if value.abs() > bound {
                    let range = format!("-{bound:e} to {bound:e}");
                    return Err(does_not_fit(&value.to_string(), wanted, &range, span));
                }
                wanted.clone()
            }
            _ => Type::default_float(),
        };
        self.require(found, expected, span)
    }

    // ---------------------------------------------------------------- plumbing

    /// Record what an arithmetic expression's type is, for the interpreter.
    fn record(&mut self, span: Span, found: Type) {
        self.arithmetic.insert((span.start, span.end), found);
    }

    /// Require a type the context expects, and report the difference when they
    /// disagree.
    fn require(
        &mut self,
        found: Type,
        expected: Option<&Type>,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        match expected {
            Some(wanted) if *wanted != found => Err(mismatch(wanted, &found, span)),
            _ => Ok(found),
        }
    }

    fn lookup(&self, name: &str) -> Option<&Type> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    /// The type a literal suffix names.
    fn type_of_suffix(&self, name: &str) -> Option<Type> {
        crate::types::numeric_from_name(name)
    }

    /// Turn a written type into the type it names.
    fn resolve_type(&self, syntax: &TypeSyntax) -> Result<Type, Diagnostic> {
        let base = match syntax.name.as_str() {
            "Bool" => Type::Bool,
            "String" => Type::String,
            "Unit" => Type::Unit,
            "Option" => {
                if syntax.args.len() != 1 {
                    return Err(type_arguments("Option", 1, syntax));
                }
                Type::Option(Box::new(self.resolve_type(&syntax.args[0])?))
            }
            "Result" => {
                if syntax.args.len() != 2 {
                    return Err(type_arguments("Result", 2, syntax));
                }
                let ok = self.resolve_type(&syntax.args[0])?;
                let error = self.resolve_type(&syntax.args[1])?;
                Type::Result(Box::new(ok), Box::new(error))
            }
            "Decimal" => {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3026",
                    "`Decimal` is part 07's exact decimal type, and this compiler does not implement it: its arithmetic arrives with the back end".to_string(),
                    syntax.name_span,
                ));
            }
            other => match crate::types::numeric_from_name(other) {
                Some(found) => found,
                None => {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3017",
                        format!("`{other}` is not a type"),
                        syntax.name_span,
                    ));
                }
            },
        };
        if !syntax.args.is_empty() && !matches!(syntax.name.as_str(), "Option" | "Result") {
            return Err(type_arguments(&syntax.name, 0, syntax));
        }
        if syntax.optional {
            return Ok(Type::Option(Box::new(base)));
        }
        Ok(base)
    }
}

/// The narrowed bindings an `if` condition proves in each of its branches.
#[derive(Default)]
struct Narrowings {
    then_branch: HashMap<String, Type>,
    else_branch: HashMap<String, Type>,
}

/// Whether a statement list always leaves through a `return`.
fn always_returns(statements: &[Stmt]) -> bool {
    match statements.last() {
        Some(Stmt::Return { .. }) => true,
        Some(Stmt::If {
            then_branch,
            else_branch: Some(branch),
            ..
        }) => {
            always_returns(then_branch)
                && match branch {
                    ElseBranch::Block(statements) => always_returns(statements),
                    ElseBranch::If(nested) => always_returns(std::slice::from_ref(&**nested)),
                }
        }
        _ => false,
    }
}

/// Whether an expression is a number written without a type.
fn untyped_number(expr: &Expr) -> bool {
    match expr {
        Expr::Int(_, _) | Expr::Float(_, _) => true,
        Expr::Unary {
            op: UnOp::Neg,
            operand,
            ..
        } => {
            matches!(&**operand, Expr::Int(_, _) | Expr::Float(_, _))
        }
        _ => false,
    }
}

/// The magnitude of an integer literal, for a negation to apply to.
fn integer_literal_magnitude(expr: &Expr) -> Option<u128> {
    match expr {
        Expr::Int(magnitude, _) => u128::try_from(*magnitude).ok(),
        _ => None,
    }
}

/// The value of a float literal, for a negation to apply to.
fn float_literal_value(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Float(value, _) => Some(*value),
        _ => None,
    }
}

/// Whether `print` can write a value of this type.
fn printable(found: &Type) -> bool {
    matches!(
        found,
        Type::Bool | Type::Int(_) | Type::UInt(_) | Type::Float(_) | Type::String
    )
}

fn mismatch(expected: &Type, found: &Type, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3016",
        format!("expected `{expected}`, found `{found}`"),
        span,
    )
}

fn binary_error(op: BinOp, left: &Type, right: &Type, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3020",
        format!(
            "`{}` cannot be applied to `{left}` and `{right}`",
            op.symbol()
        ),
        span,
    )
}

fn type_arguments(name: &str, wanted: usize, syntax: &TypeSyntax) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3027",
        format!(
            "`{name}` takes {wanted} type argument{}, and this has {}",
            if wanted == 1 { "" } else { "s" },
            syntax.args.len()
        ),
        syntax.span,
    )
}

fn does_not_fit(value: &str, wanted: &Type, range: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3015",
        format!("the value `{value}` does not fit in `{wanted}`, which holds {range}"),
        span,
    )
}

fn cannot_infer(what: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3021",
        format!("the type of {what} has to come from somewhere: write the type it is"),
        span,
    )
}
