//! The resolver: static checks that run before anything is executed.
//!
//! This is what `yev check` reports, and what `yev run` performs before it
//! starts. It verifies that:
//!
//! * every variable is declared before it is read or assigned,
//! * every call names a function that exists, with the right number of
//!   arguments,
//! * functions are declared once, and parameters are not repeated,
//! * `return` only appears inside a function.
//!
//! Functions may be used before their declaration, and may read any global
//! declared anywhere at the top level.

use std::collections::{HashMap, HashSet};

use crate::ast::{BindKind, ElseBranch, Expr, Program, Stmt, UnOp};
use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;

/// The only builtin in Phase 0. It takes any number of arguments and prints
/// them separated by a space, followed by a newline.
pub const PRINT: &str = "print";

/// The arity of a builtin: `None` means "any number of arguments".
fn builtin_arity(name: &str) -> Option<Option<usize>> {
    match name {
        PRINT => Some(None),
        _ => None,
    }
}

/// Check a parsed program.
pub fn resolve(program: &Program) -> Result<(), Diagnostic> {
    Resolver::new().check_program(program)
}

/// How a name was bound, which decides whether it can be assigned to later.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    /// `let`: bound once.
    Let,
    /// `var`: may be assigned to again.
    Var,
    /// A function parameter: bound once by the call.
    Param,
    /// `const`: bound once, to a literal.
    Const,
}

struct Resolver {
    functions: HashMap<String, usize>,
    /// Each scope maps a name to how it was bound, which is what decides whether
    /// a later assignment to it is allowed.
    scopes: Vec<HashMap<String, Binding>>,
    in_function: bool,
}

impl Resolver {
    fn new() -> Self {
        Self {
            functions: HashMap::new(),
            scopes: vec![HashMap::new()],
            in_function: false,
        }
    }

    fn check_program(&mut self, program: &Program) -> Result<(), Diagnostic> {
        for function in program.functions() {
            if self
                .functions
                .insert(function.name.clone(), function.params.len())
                .is_some()
            {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3001",
                    format!("function `{}` is declared more than once", function.name),
                    function.name_span,
                ));
            }
            let mut seen = HashSet::new();
            for param in &function.params {
                if !seen.insert(param.name.as_str()) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3002",
                        format!(
                            "parameter `{}` appears twice in `{}`",
                            param.name, function.name
                        ),
                        param.span,
                    ));
                }
            }
        }

        for statement in program.statements() {
            self.check_stmt(statement)?;
        }

        self.in_function = true;
        for function in program.functions() {
            self.scopes.push(
                function
                    .params
                    .iter()
                    // A parameter is bound once by the call.
                    .map(|param| (param.name.clone(), Binding::Param))
                    .collect(),
            );
            for statement in &function.body {
                self.check_stmt(statement)?;
            }
            self.scopes.pop();
        }
        self.in_function = false;
        Ok(())
    }

    // ------------------------------------------------------------ statements

    fn check_stmt(&mut self, statement: &Stmt) -> Result<(), Diagnostic> {
        match statement {
            Stmt::Let {
                kind,
                name,
                name_span,
                value,
                ..
            } => {
                self.check_expr(value)?;
                if *kind == BindKind::Const && !is_literal(value) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3013",
                        format!(
                            "`{name}` is a `const`, so its value has to be a literal: a value computed when the program is compiled arrives with the type system"
                        ),
                        *name_span,
                    ));
                }
                self.scopes
                    .last_mut()
                    .expect("there is always a scope")
                    .insert(
                        name.clone(),
                        match kind {
                            BindKind::Let => Binding::Let,
                            BindKind::Var => Binding::Var,
                            BindKind::Const => Binding::Const,
                        },
                    );
            }
            Stmt::Assign {
                name,
                name_span,
                value,
                ..
            } => {
                self.check_expr(value)?;
                if !self.is_defined(name) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3003",
                        format!(
                            "cannot assign to `{name}`: no variable with that name is declared"
                        ),
                        *name_span,
                    ));
                }
                match self.binding(name) {
                    Binding::Var => {}
                    Binding::Let => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3010",
                            format!(
                                "cannot assign to `{name}`: it was declared with `let`, which binds a name once; declare it with `var` to let it change"
                            ),
                            *name_span,
                        ));
                    }
                    Binding::Const => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3012",
                            format!(
                                "cannot assign to `{name}`: it was declared with `const`, which binds a name to one value"
                            ),
                            *name_span,
                        ));
                    }
                    Binding::Param => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3011",
                            format!(
                                "cannot assign to `{name}`: a parameter is bound once by the call; declare a `var` of your own to change it"
                            ),
                            *name_span,
                        ));
                    }
                }
            }
            Stmt::Expr(expr) => self.check_expr(expr)?,
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.check_expr(cond)?;
                self.check_scoped(then_branch)?;
                match else_branch {
                    Some(ElseBranch::Block(stmts)) => self.check_scoped(stmts)?,
                    Some(ElseBranch::If(nested)) => self.check_stmt(nested)?,
                    None => {}
                }
            }
            Stmt::While { cond, body, .. } => {
                self.check_expr(cond)?;
                self.check_scoped(body)?;
            }
            Stmt::Return { value, span } => {
                if !self.in_function {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3004",
                        "`return` can only be used inside a function",
                        *span,
                    ));
                }
                if let Some(value) = value {
                    self.check_expr(value)?;
                }
            }
            Stmt::Block { stmts, .. } => self.check_scoped(stmts)?,
        }
        Ok(())
    }

    fn check_scoped(&mut self, statements: &[Stmt]) -> Result<(), Diagnostic> {
        self.scopes.push(HashMap::new());
        for statement in statements {
            self.check_stmt(statement)?;
        }
        self.scopes.pop();
        Ok(())
    }

    // ----------------------------------------------------------- expressions

    fn check_expr(&mut self, expr: &Expr) -> Result<(), Diagnostic> {
        match expr {
            Expr::Int(value, span) => {
                if *value > i64::MAX as i128 {
                    return Err(outside_the_64_bit_range(*value, *span));
                }
            }
            Expr::IntTyped {
                value,
                type_name,
                span,
            } => {
                if *value > i64::MAX as i128 {
                    return Err(outside_the_64_bit_range(*value, *span));
                }
                check_integer_type(*value, type_name, false, *span)?;
            }
            Expr::FloatTyped {
                value,
                type_name,
                span,
            } => check_float_type(*value, type_name, *span)?,
            Expr::Float(_, _) | Expr::Str(_, _) | Expr::Bool(_, _) => {}
            Expr::Var { name, span } => {
                if !self.is_defined(name) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3005",
                        format!("undefined variable `{name}`"),
                        *span,
                    ));
                }
            }
            Expr::Unary { op, operand, .. } => {
                // A minus in front of a literal is part of the value: `-128#Int8` is
                // the lowest `Int8` and has to fit, while `128#Int8` does not.
                match (op, &**operand) {
                    (UnOp::Neg, Expr::Int(value, span)) => {
                        if *value > i64::MAX as i128 + 1 {
                            return Err(outside_the_64_bit_range(*value, *span));
                        }
                    }
                    (
                        UnOp::Neg,
                        Expr::FloatTyped {
                            value,
                            type_name,
                            span,
                        },
                    ) => check_float_type(-value, type_name, *span)?,
                    (
                        UnOp::Neg,
                        Expr::IntTyped {
                            value,
                            type_name,
                            span,
                        },
                    ) => {
                        if *value > i64::MAX as i128 + 1 {
                            return Err(outside_the_64_bit_range(*value, *span));
                        }
                        check_integer_type(*value, type_name, true, *span)?;
                    }
                    _ => self.check_expr(operand)?,
                }
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.check_expr(lhs)?;
                self.check_expr(rhs)?;
            }
            Expr::Call {
                callee,
                callee_span,
                args,
                ..
            } => {
                for arg in args {
                    self.check_expr(arg)?;
                }
                self.check_call(callee, *callee_span, args.len())?;
            }
        }
        Ok(())
    }

    fn check_call(&self, callee: &str, span: Span, argc: usize) -> Result<(), Diagnostic> {
        if let Some(expected) = self.functions.get(callee) {
            if *expected != argc {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3006",
                    format!(
                        "function `{callee}` takes {} but {argc} {} given",
                        arguments(*expected),
                        were(argc)
                    ),
                    span,
                ));
            }
            return Ok(());
        }
        match builtin_arity(callee) {
            Some(Some(expected)) if expected != argc => Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3007",
                format!(
                    "`{callee}` takes {} but {argc} {} given",
                    arguments(expected),
                    were(argc)
                ),
                span,
            )),
            Some(_) => Ok(()),
            None => {
                if self.is_defined(callee) {
                    Err(Diagnostic::new(Phase::Resolve, "YEV3008",
                        format!(
                            "`{callee}` is a variable, not a function; YEV has no function values yet"
                        ),
                        span,
                    ))
                } else {
                    Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3009",
                        format!("unknown function `{callee}`"),
                        span,
                    ))
                }
            }
        }
    }

    fn is_defined(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .rev()
            .any(|scope| scope.contains_key(name))
    }

    /// How the binding the program would assign to was bound.
    ///
    /// A name declared with `let` is bound once; `var` is the word for a binding
    /// that changes (part 06, YEV-LEX-11). A parameter is bound once by the call.
    fn binding(&self, name: &str) -> Binding {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .unwrap_or(Binding::Let)
    }
}

fn arguments(count: usize) -> String {
    if count == 1 {
        "1 argument".to_string()
    } else {
        format!("{count} arguments")
    }
}

fn were(count: usize) -> &'static str {
    if count == 1 {
        "was"
    } else {
        "were"
    }
}

/// Whether an expression is a literal: the only initializer a `const` accepts
/// until the compiler can evaluate constant expressions (part 06 YEV-LEX-10).
fn is_literal(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Int(..)
            | Expr::IntTyped { .. }
            | Expr::Float(..)
            | Expr::FloatTyped { .. }
            | Expr::Str(..)
            | Expr::Bool(..)
    )
}

/// The diagnostic for a literal outside the range this compiler's integers hold.
fn outside_the_64_bit_range(value: i128, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3014",
        format!(
            "the literal `{value}` is outside the range this compiler holds, -9223372036854775808 to 9223372036854775807: a value that wide needs the 128-bit types, which arrive with the type system"
        ),
        span,
    )
}

/// Check that a whole number fits the type its suffix names.
///
/// The lexer cannot do this: the sign is a separate token, so only the checker
/// knows whether the value being typed is the literal or its negation. `-128#Int8`
/// fits; `128#Int8` does not.
fn check_integer_type(
    value: i128,
    type_name: &str,
    negated: bool,
    span: Span,
) -> Result<(), Diagnostic> {
    let numeric =
        crate::lexer::numeric_suffix(type_name).expect("the lexer checked the suffix name");
    let crate::lexer::NumericKind::Integer { min, max, .. } = numeric.kind else {
        return Ok(());
    };
    let signed = if negated { -value } else { value };
    // The maximum is a `u128`, so a value at or above zero is compared in that
    // width and `UInt128`'s real maximum is the one the message states.
    let below = signed < min;
    let above = signed >= 0 && signed as u128 > max;
    if below || above {
        let range = format!("{min} to {max}");
        return Err(does_not_fit(signed, type_name, &range, span));
    }
    Ok(())
}

/// Check that a literal with a fractional part fits the type its suffix names.
fn check_float_type(value: f64, type_name: &str, span: Span) -> Result<(), Diagnostic> {
    let numeric =
        crate::lexer::numeric_suffix(type_name).expect("the lexer checked the suffix name");
    let crate::lexer::NumericKind::Float { max } = numeric.kind else {
        return Ok(());
    };
    if value.abs() > max {
        let range = format!("-{max:e} to {max:e}");
        return Err(does_not_fit(value, type_name, &range, span));
    }
    Ok(())
}

/// One message for one condition: a value outside the range of the type it names.
fn does_not_fit<T: std::fmt::Display>(
    value: T,
    type_name: &str,
    range: &str,
    span: Span,
) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3015",
        format!("the value `{value}` does not fit in `{type_name}`, which holds {range}"),
        span,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::parser::parse;
    use crate::source::Source;

    fn check(text: &str) -> Result<(), Diagnostic> {
        let source = Source::new("test.yev", text);
        let tokens = tokenize(&source).expect("should lex");
        let program = parse(tokens).expect("should parse");
        resolve(&program)
    }

    fn check_error(text: &str) -> Diagnostic {
        check(text).expect_err("expected a check error")
    }

    #[test]
    fn accepts_a_well_formed_program() {
        check("fn add(a, b) { return a + b; } print(add(1, 2));").expect("should pass");
    }

    #[test]
    fn functions_may_be_called_before_they_are_declared() {
        check("print(double(2)); fn double(n) { return n * 2; }").expect("should pass");
    }

    #[test]
    fn functions_may_read_globals_declared_after_them() {
        check("fn total() { return base + 1; } let base = 1; print(total());")
            .expect("should pass");
    }

    #[test]
    fn reports_an_undefined_variable() {
        let diagnostic = check_error("print(missing);");
        assert!(diagnostic.message.contains("undefined variable `missing`"));
    }

    #[test]
    fn reports_a_variable_used_before_its_declaration() {
        let diagnostic = check_error("print(x); let x = 1;");
        assert!(diagnostic.message.contains("undefined variable `x`"));
    }

    #[test]
    fn reports_assignment_to_an_undeclared_variable() {
        let diagnostic = check_error("x = 1;");
        assert!(diagnostic.message.contains("cannot assign to `x`"));
    }

    #[test]
    fn reports_a_block_scoped_variable_used_outside_its_block() {
        let diagnostic = check_error("{ let inner = 1; } print(inner);");
        assert!(diagnostic.message.contains("undefined variable `inner`"));
    }

    #[test]
    fn reports_an_unknown_function() {
        let diagnostic = check_error("print(nope(1));");
        assert!(diagnostic.message.contains("unknown function `nope`"));
    }

    #[test]
    fn reports_too_many_arguments() {
        let diagnostic = check_error("fn f(a) { return a; } print(f(1, 2));");
        assert!(
            diagnostic
                .message
                .contains("function `f` takes 1 argument but 2 were given"),
            "unexpected message: {}",
            diagnostic.message
        );
    }

    #[test]
    fn reports_too_few_arguments() {
        let diagnostic = check_error("fn f(a, b) { return a; } print(f(1));");
        assert!(
            diagnostic
                .message
                .contains("function `f` takes 2 arguments but 1 was given"),
            "unexpected message: {}",
            diagnostic.message
        );
    }

    #[test]
    fn reports_a_duplicate_function() {
        let diagnostic = check_error("fn f() { return 1; } fn f() { return 2; }");
        assert!(diagnostic.message.contains("declared more than once"));
    }

    #[test]
    fn reports_a_duplicate_parameter() {
        let diagnostic = check_error("fn f(a, a) { return a; }");
        assert!(diagnostic.message.contains("parameter `a` appears twice"));
    }

    #[test]
    fn reports_return_outside_a_function() {
        let diagnostic = check_error("return 1;");
        assert!(diagnostic
            .message
            .contains("`return` can only be used inside a function"));
    }

    #[test]
    fn reports_calling_a_variable() {
        let diagnostic = check_error("let f = 1; print(f());");
        assert!(diagnostic.message.contains("is a variable, not a function"));
    }

    #[test]
    fn shadowing_an_outer_variable_is_allowed() {
        check("let x = 1; { let x = 2; print(x); } print(x);").expect("should pass");
    }
}
