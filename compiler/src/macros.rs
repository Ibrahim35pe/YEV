//! `macro`: a rewrite the compiler applies before anything checks a program (part 14 §14.2).
//!
//! A macro is a template and nothing more. `macro twice($value) { $value + $value }` declares
//! one, and `twice!(n)` is replaced by the template with `n`'s own tree in place of `$value`.
//! Nothing in a macro runs while the program is built: the expansion is a substitution of trees,
//! which is why the build cannot read a file or open a socket through one, and why a name in an
//! argument keeps the meaning it had where it was written. A macro body binds nothing, so there is
//! no name for an argument to be captured by.
//!
//! The expansion is bounded: a macro that expands into itself is stopped at a depth, and a program
//! is stopped at a number of expansions, so no source text can make the build run for ever.

use std::collections::HashMap;

use crate::ast::{Arg, ElseBranch, Expr, Item, MacroDecl, MatchArm, Program, Stmt};
use crate::diagnostic::{Diagnostic, Phase};

/// How deep a macro may expand inside another macro's expansion.
pub const MAX_DEPTH: usize = 32;

/// How many macro calls one program may expand.
pub const MAX_EXPANSIONS: usize = 4096;

/// The builtins a macro body may not carry: a macro is a rewrite of the source a person wrote,
/// and a rewrite that carries a handle, a wait or output hides that effect at every call site
/// (part 14 §14.2, YEV-META-03).
const REFUSED_IN_A_MACRO: &[&str] = &["open", "create", "send", "receive", "sleep", "with_timeout"];

/// Expand every macro call in the program, and refuse what cannot be expanded.
pub fn expand(program: &mut Program) -> Result<(), Diagnostic> {
    let mut macros: HashMap<String, MacroDecl> = HashMap::new();
    for item in &program.items {
        if let Item::Macro(declaration) = item {
            if let Some(earlier) = macros.get(&declaration.name) {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3165",
                    format!(
                        "`{}` is declared as a macro twice, and one name is one rewrite",
                        declaration.name
                    ),
                    declaration.name_span.merge(earlier.name_span),
                ));
            }
            // The body is checked once, where it is written, so a refusal points at the macro
            // rather than at every call site.
            refuse_what_a_rewrite_may_not_carry(&declaration.body)?;
            macros.insert(declaration.name.clone(), declaration.clone());
        }
    }
    let mut steps = 0usize;
    for item in &mut program.items {
        match item {
            Item::Fn(declaration) => {
                expand_stmts(&mut declaration.body, &macros, 0, &mut steps)?;
            }
            Item::Extension(declaration) => {
                for method in &mut declaration.methods {
                    expand_stmts(&mut method.body, &macros, 0, &mut steps)?;
                }
            }
            Item::Stmt(statement) => {
                expand_stmt(statement, &macros, 0, &mut steps)?;
            }
            // A macro's own body is expanded where it is used, not here.
            Item::Macro(_) | Item::Import(_) | Item::Enum(_) | Item::Struct(_) | Item::Trait(_) => {
            }
        }
    }
    Ok(())
}

/// Every macro call in a statement, expanded.
fn expand_stmts(
    statements: &mut [Stmt],
    macros: &HashMap<String, MacroDecl>,
    depth: usize,
    steps: &mut usize,
) -> Result<(), Diagnostic> {
    for statement in statements.iter_mut() {
        expand_stmt(statement, macros, depth, steps)?;
    }
    Ok(())
}

fn expand_stmt(
    statement: &mut Stmt,
    macros: &HashMap<String, MacroDecl>,
    depth: usize,
    steps: &mut usize,
) -> Result<(), Diagnostic> {
    match statement {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } => {
            expand_expr(value, macros, depth, steps)?
        }
        Stmt::Expr(expr) => expand_expr(expr, macros, depth, steps)?,
        Stmt::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            expand_expr(cond, macros, depth, steps)?;
            expand_stmts(then_branch, macros, depth, steps)?;
            match else_branch {
                Some(ElseBranch::Block(statements)) => {
                    expand_stmts(statements, macros, depth, steps)?
                }
                Some(ElseBranch::If(statement)) => expand_stmt(statement, macros, depth, steps)?,
                None => {}
            }
        }
        Stmt::While { cond, body, .. } => {
            expand_expr(cond, macros, depth, steps)?;
            expand_stmts(body, macros, depth, steps)?;
        }
        Stmt::Return { value, .. } => {
            if let Some(value) = value {
                expand_expr(value, macros, depth, steps)?;
            }
        }
        Stmt::For { iterable, body, .. } => {
            expand_expr(iterable, macros, depth, steps)?;
            expand_stmts(body, macros, depth, steps)?;
        }
        Stmt::Loop { body, .. } | Stmt::Defer { body, .. } => {
            expand_stmts(body, macros, depth, steps)?
        }
        Stmt::Guard {
            condition,
            otherwise,
            ..
        } => {
            expand_expr(condition, macros, depth, steps)?;
            expand_stmts(otherwise, macros, depth, steps)?;
        }
        Stmt::Match { value, arms, .. } => {
            expand_expr(value, macros, depth, steps)?;
            for arm in arms.iter_mut() {
                if let Some(guard) = &mut arm.guard {
                    expand_expr(guard, macros, depth, steps)?;
                }
                expand_stmts(&mut arm.body, macros, depth, steps)?;
            }
        }
        Stmt::Block { stmts, .. } => expand_stmts(stmts, macros, depth, steps)?,
        Stmt::Break(_) | Stmt::Continue(_) => {}
    }
    Ok(())
}

fn expand_expr(
    expr: &mut Expr,
    macros: &HashMap<String, MacroDecl>,
    depth: usize,
    steps: &mut usize,
) -> Result<(), Diagnostic> {
    // A macro call is replaced by the template with the argument trees in place of the
    // parameters, and the result is expanded again, because an argument or the template may
    // hold another call.
    if let Expr::MacroCall {
        name,
        name_span,
        args,
        span,
    } = expr
    {
        let Some(declaration) = macros.get(name.as_str()) else {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3160",
                format!(
                    "`{name}!` is a macro call, and `{name}` is not a macro this program declares"
                ),
                *name_span,
            ));
        };
        if args.len() != declaration.params.len() {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3161",
                format!(
                    "`{name}!` passes {} argument{} and the macro takes {}, one for each of {}",
                    args.len(),
                    if args.len() == 1 { "" } else { "s" },
                    declaration.params.len(),
                    declaration
                        .params
                        .iter()
                        .map(|(param, _)| format!("`${param}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                *span,
            ));
        }
        if depth >= MAX_DEPTH {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3162",
                format!(
                    "`{name}!` expands into itself past {MAX_DEPTH} levels: a macro that reaches itself has no end, so the expansion stops here"
                ),
                *span,
            ));
        }
        *steps += 1;
        if *steps > MAX_EXPANSIONS {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3164",
                format!(
                    "this program expands more than {MAX_EXPANSIONS} macro calls, and the expansion stops there rather than running for ever"
                ),
                *span,
            ));
        }
        let mut bindings: HashMap<&str, Expr> = HashMap::new();
        for ((param, _), argument) in declaration.params.iter().zip(args.iter()) {
            bindings.insert(param.as_str(), argument.clone());
        }
        let mut expanded = substitute(&declaration.body, &bindings);
        // The expansion is expanded in turn: the template may call another macro, and the
        // arguments it was given may have been calls themselves.
        expand_expr(&mut expanded, macros, depth + 1, steps)?;
        *expr = expanded;
        return Ok(());
    }
    match expr {
        Expr::Int(_, _)
        | Expr::IntTyped { .. }
        | Expr::FloatTyped { .. }
        | Expr::Float(_, _)
        | Expr::Str(_, _)
        | Expr::Bool(_, _)
        | Expr::None(_)
        | Expr::Var { .. }
        | Expr::MacroParam { .. } => {}
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            for item in items.iter_mut() {
                expand_expr(item, macros, depth, steps)?;
            }
        }
        Expr::Map(entries, _) => {
            for (key, value) in entries.iter_mut() {
                expand_expr(key, macros, depth, steps)?;
                expand_expr(value, macros, depth, steps)?;
            }
        }
        Expr::Index { value, index, .. } => {
            expand_expr(value, macros, depth, steps)?;
            expand_expr(index, macros, depth, steps)?;
        }
        Expr::Element { value, .. } => expand_expr(value, macros, depth, steps)?,
        Expr::Field { value, .. } => expand_expr(value, macros, depth, steps)?,
        Expr::Cast { value, .. } => expand_expr(value, macros, depth, steps)?,
        Expr::Fallback {
            value, fallback, ..
        } => {
            expand_expr(value, macros, depth, steps)?;
            expand_expr(fallback, macros, depth, steps)?;
        }
        Expr::Try { value, .. } => expand_expr(value, macros, depth, steps)?,
        Expr::Borrow { value, .. } => expand_expr(value, macros, depth, steps)?,
        Expr::Unary { operand, .. } => expand_expr(operand, macros, depth, steps)?,
        Expr::Binary { lhs, rhs, .. } => {
            expand_expr(lhs, macros, depth, steps)?;
            expand_expr(rhs, macros, depth, steps)?;
        }
        Expr::Call { args, .. } => {
            for argument in args.iter_mut() {
                expand_expr(&mut argument.value, macros, depth, steps)?;
            }
        }
        Expr::CallValue { callee, args, .. } => {
            expand_expr(callee, macros, depth, steps)?;
            for argument in args.iter_mut() {
                expand_expr(&mut argument.value, macros, depth, steps)?;
            }
        }
        Expr::Lambda(lambda) => expand_stmts(&mut lambda.body, macros, depth, steps)?,
        Expr::MacroCall { .. } => unreachable!("handled above"),
    }
    Ok(())
}

/// The template with every `$name` replaced by the argument written for it. The argument is
/// inserted as the tree it is, never as text, so its names keep the meaning they had where the
/// call was written.
fn substitute(expr: &Expr, bindings: &HashMap<&str, Expr>) -> Expr {
    match expr {
        Expr::MacroParam { name, span } => match bindings.get(name.as_str()) {
            Some(argument) => argument.clone(),
            // A parameter with no argument is refused by the arity rule before this runs.
            None => Expr::MacroParam {
                name: name.clone(),
                span: *span,
            },
        },
        Expr::List(items, span) => Expr::List(
            items
                .iter()
                .map(|item| substitute(item, bindings))
                .collect(),
            *span,
        ),
        Expr::Tuple(items, span) => Expr::Tuple(
            items
                .iter()
                .map(|item| substitute(item, bindings))
                .collect(),
            *span,
        ),
        Expr::Map(entries, span) => Expr::Map(
            entries
                .iter()
                .map(|(key, value)| (substitute(key, bindings), substitute(value, bindings)))
                .collect(),
            *span,
        ),
        Expr::Index { value, index, span } => Expr::Index {
            value: Box::new(substitute(value, bindings)),
            index: Box::new(substitute(index, bindings)),
            span: *span,
        },
        Expr::Element {
            value,
            index,
            index_span,
            span,
        } => Expr::Element {
            value: Box::new(substitute(value, bindings)),
            index: *index,
            index_span: *index_span,
            span: *span,
        },
        Expr::Field {
            value,
            name,
            name_span,
            span,
        } => Expr::Field {
            value: Box::new(substitute(value, bindings)),
            name: name.clone(),
            name_span: *name_span,
            span: *span,
        },
        Expr::Cast {
            value,
            target,
            fallible,
            span,
        } => Expr::Cast {
            value: Box::new(substitute(value, bindings)),
            target: target.clone(),
            fallible: *fallible,
            span: *span,
        },
        Expr::Fallback {
            value,
            fallback,
            span,
        } => Expr::Fallback {
            value: Box::new(substitute(value, bindings)),
            fallback: Box::new(substitute(fallback, bindings)),
            span: *span,
        },
        Expr::Try { value, span } => Expr::Try {
            value: Box::new(substitute(value, bindings)),
            span: *span,
        },
        Expr::Borrow {
            value,
            mutable,
            span,
        } => Expr::Borrow {
            value: Box::new(substitute(value, bindings)),
            mutable: *mutable,
            span: *span,
        },
        Expr::Unary { op, operand, span } => Expr::Unary {
            op: *op,
            operand: Box::new(substitute(operand, bindings)),
            span: *span,
        },
        Expr::Binary { op, lhs, rhs, span } => Expr::Binary {
            op: *op,
            lhs: Box::new(substitute(lhs, bindings)),
            rhs: Box::new(substitute(rhs, bindings)),
            span: *span,
        },
        Expr::Call {
            callee,
            callee_span,
            args,
            span,
        } => Expr::Call {
            callee: callee.clone(),
            callee_span: *callee_span,
            args: args
                .iter()
                .map(|argument| Arg {
                    name: argument.name.clone(),
                    name_span: argument.name_span,
                    value: substitute(&argument.value, bindings),
                })
                .collect(),
            span: *span,
        },
        Expr::CallValue { callee, args, span } => Expr::CallValue {
            callee: Box::new(substitute(callee, bindings)),
            args: args
                .iter()
                .map(|argument| Arg {
                    name: argument.name.clone(),
                    name_span: argument.name_span,
                    value: substitute(&argument.value, bindings),
                })
                .collect(),
            span: *span,
        },
        // A call inside a template is substituted through: a parameter forwarded to another macro
        // is the argument the caller wrote, so the inner expansion sees it rather than a `$name`
        // that reached the checker (part 14 §14.2).
        Expr::MacroCall {
            name,
            name_span,
            args,
            span,
        } => Expr::MacroCall {
            name: name.clone(),
            name_span: *name_span,
            args: args.iter().map(|arg| substitute(arg, bindings)).collect(),
            span: *span,
        },
        // A lambda in a template carries its own parameters, so its body is substituted as
        // written: the argument goes where the parameter is, and the lambda's own names are
        // untouched.
        Expr::Lambda(lambda) => Expr::Lambda(Box::new(crate::ast::Lambda {
            params: lambda.params.clone(),
            return_type: lambda.return_type.clone(),
            body: lambda
                .body
                .iter()
                .map(|statement| substitute_stmt(statement, bindings))
                .collect(),
            span: lambda.span,
        })),
        other => other.clone(),
    }
}

fn substitute_stmt(statement: &Stmt, bindings: &HashMap<&str, Expr>) -> Stmt {
    match statement {
        Stmt::Expr(expr) => Stmt::Expr(substitute(expr, bindings)),
        Stmt::Return { value, span } => Stmt::Return {
            value: value.as_ref().map(|value| substitute(value, bindings)),
            span: *span,
        },
        Stmt::Block { stmts, span } => Stmt::Block {
            stmts: stmts
                .iter()
                .map(|statement| substitute_stmt(statement, bindings))
                .collect(),
            span: *span,
        },
        other => other.clone(),
    }
}

/// A macro body may not carry a builtin that reaches a file, a channel or the clock: the rewrite
/// would hide that effect at every call site, and the build may not reach the machine's files
/// (part 14 §14.2, YEV-META-03).
fn refuse_what_a_rewrite_may_not_carry(expr: &Expr) -> Result<(), Diagnostic> {
    match expr {
        Expr::Call {
            callee,
            callee_span,
            args,
            ..
        } => {
            if REFUSED_IN_A_MACRO.contains(&callee.as_str()) {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3163",
                    format!(
                        "`{callee}` cannot stand in a macro's body: a macro is a rewrite of the source, so it may not carry a handle, a wait or the clock"
                    ),
                    *callee_span,
                ));
            }
            for argument in args {
                refuse_what_a_rewrite_may_not_carry(&argument.value)?;
            }
            Ok(())
        }
        Expr::CallValue { callee, args, .. } => {
            refuse_what_a_rewrite_may_not_carry(callee)?;
            for argument in args {
                refuse_what_a_rewrite_may_not_carry(&argument.value)?;
            }
            Ok(())
        }
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            for item in items {
                refuse_what_a_rewrite_may_not_carry(item)?;
            }
            Ok(())
        }
        Expr::Map(entries, _) => {
            for (key, value) in entries {
                refuse_what_a_rewrite_may_not_carry(key)?;
                refuse_what_a_rewrite_may_not_carry(value)?;
            }
            Ok(())
        }
        Expr::Index { value, index, .. } => {
            refuse_what_a_rewrite_may_not_carry(value)?;
            refuse_what_a_rewrite_may_not_carry(index)
        }
        Expr::Element { value, .. } => refuse_what_a_rewrite_may_not_carry(value),
        Expr::Field { value, .. } => refuse_what_a_rewrite_may_not_carry(value),
        Expr::Cast { value, .. } | Expr::Try { value, .. } | Expr::Borrow { value, .. } => {
            refuse_what_a_rewrite_may_not_carry(value)
        }
        Expr::Fallback {
            value, fallback, ..
        } => {
            refuse_what_a_rewrite_may_not_carry(value)?;
            refuse_what_a_rewrite_may_not_carry(fallback)
        }
        Expr::Unary { operand, .. } => refuse_what_a_rewrite_may_not_carry(operand),
        Expr::Binary { lhs, rhs, .. } => {
            refuse_what_a_rewrite_may_not_carry(lhs)?;
            refuse_what_a_rewrite_may_not_carry(rhs)
        }
        Expr::Lambda(lambda) => {
            for statement in &lambda.body {
                refuse_in_a_statement(statement)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn refuse_in_a_statement(statement: &Stmt) -> Result<(), Diagnostic> {
    match statement {
        Stmt::Expr(expr) => refuse_what_a_rewrite_may_not_carry(expr),
        Stmt::Return {
            value: Some(value), ..
        } => refuse_what_a_rewrite_may_not_carry(value),
        Stmt::Block { stmts, .. } => {
            for statement in stmts {
                refuse_in_a_statement(statement)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The macros a program declares, in source order, for the build to print when it is asked what
/// a file's rewrites are.
pub fn declared(program: &Program) -> Vec<&MacroDecl> {
    program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Macro(declaration) => Some(declaration),
            _ => None,
        })
        .collect()
}

/// The arms of a `match`, for the expansion of a template that carries one.
#[allow(dead_code)]
fn expand_arm(
    arm: &mut MatchArm,
    macros: &HashMap<String, MacroDecl>,
    depth: usize,
    steps: &mut usize,
) -> Result<(), Diagnostic> {
    if let Some(guard) = &mut arm.guard {
        expand_expr(guard, macros, depth, steps)?;
    }
    expand_stmts(&mut arm.body, macros, depth, steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::BinOp;
    use crate::lexer;
    use crate::parser;
    use crate::source::Source;

    fn template(text: &str) -> Expr {
        let source = Source::new("test.yev", text);
        let tokens = lexer::tokenize(&source).expect("the template lexes");
        let program = parser::parse(tokens).expect("the template parses");
        let Item::Macro(declaration) = &program.items[0] else {
            panic!("the first item is the macro");
        };
        declaration.body.clone()
    }

    /// The substitution puts the argument where the parameter is, including inside a call to
    /// another macro: `add!($v, 1)` with `$v` bound to `2` is `add!(2, 1)` (part 14 §14.2).
    #[test]
    fn a_parameter_inside_a_call_is_substituted() {
        let body = template("macro t($v) { add!($v, 1) }");
        let argument = Expr::Int(2, crate::span::Span::new(0, 1));
        let mut bindings = HashMap::new();
        bindings.insert("v", argument);
        let substituted = substitute(&body, &bindings);
        let Expr::MacroCall { name, args, .. } = &substituted else {
            panic!("the substitution keeps the call: {substituted:?}");
        };
        assert_eq!(name, "add");
        assert_eq!(args.len(), 2);
        assert!(
            matches!(args[0], Expr::Int(2, _)),
            "the first argument is the value: {substituted:?}"
        );
        assert!(
            matches!(args[1], Expr::Int(1, _)),
            "the second argument is as written"
        );
        // Nothing of the template's own parameter is left in the tree.
        assert!(
            !format!("{substituted:?}").contains("MacroParam"),
            "no parameter survives: {substituted:?}"
        );
        let _ = BinOp::Eq;
    }
}
