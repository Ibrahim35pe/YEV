//! The linter: rules over a program the compiler accepts, reported rather than refused.
//!
//! A lint is not an error. The program checks and runs, and the linter says something about it that
//! the checker has no business refusing. Every lint code is in `YEV7xxx`, the linter's own range, so a
//! code stays unique across the whole compiler and one table in `docs/diagnostics.md` lists them all.
//!
//! A lint can be silenced two ways, and both are held by tests: `--allow <code>` for a run, and a
//! `// allow(<code>)` comment on the line the lint is on or the line above it, so a comment written
//! over a declaration covers what the declaration binds.

use std::collections::BTreeSet;

use crate::ast::{ElseBranch, Expr, Item, MatchArm, Program, Stmt};
use crate::source::Source;
use crate::span::Span;

/// One thing the linter found: its code, the sentence it reports, and where it is.
#[derive(Clone, Debug)]
pub struct Lint {
    /// The stable code, in the `YEV7xxx` range.
    pub code: &'static str,
    /// One line, lowercase, saying what the program does that the rule is about.
    pub message: String,
    /// Where the source writes the thing the rule is about.
    pub span: Span,
}

/// Every lint a program has, in the order the source writes them, with the silenced ones left out.
pub fn lint(source: &Source, program: &Program) -> Vec<Lint> {
    let mut found = Vec::new();
    for item in &program.items {
        if let Item::Fn(declaration) = item {
            let mut bindings: Vec<(String, Span)> = Vec::new();
            let mut reads: BTreeSet<&str> = BTreeSet::new();
            walk_block(&declaration.body, &mut bindings, &mut reads, &mut found);
            for (name, span) in bindings {
                if !reads.contains(name.as_str()) {
                    found.push(Lint {
                        code: "YEV7001",
                        message: format!("`{name}` is bound here and never read in its function"),
                        span,
                    });
                }
            }
        }
    }
    found.sort_by_key(|lint| lint.span.start);
    found.retain(|lint| !silenced(source, lint.code, lint.span));
    found
}

/// Walk a block: the names it binds, the names it reads, and the statements that cannot run.
fn walk_block<'a>(
    statements: &'a [Stmt],
    bindings: &mut Vec<(String, Span)>,
    reads: &mut BTreeSet<&'a str>,
    found: &mut Vec<Lint>,
) {
    let mut after_return = false;
    for statement in statements {
        if after_return {
            found.push(Lint {
                code: "YEV7002",
                message: "a statement after `return` in the same block can never run".to_string(),
                span: statement.span(),
            });
            // One report per block: a reader fixes the block, not every statement in it.
            after_return = false;
        }
        match statement {
            Stmt::Let {
                name,
                name_span,
                value,
                ..
            } => {
                walk_expr(value, reads);
                bindings.push((name.clone(), *name_span));
            }
            Stmt::Assign { value, .. } => walk_expr(value, reads),
            Stmt::Expr(expr) => walk_expr(expr, reads),
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                walk_expr(cond, reads);
                walk_block(then_branch, bindings, reads, found);
                match else_branch {
                    Some(ElseBranch::Block(body)) => walk_block(body, bindings, reads, found),
                    Some(ElseBranch::If(statement)) => walk_block(
                        std::slice::from_ref(statement.as_ref()),
                        bindings,
                        reads,
                        found,
                    ),
                    None => {}
                }
            }
            Stmt::While { cond, body, .. } => {
                walk_expr(cond, reads);
                walk_block(body, bindings, reads, found);
            }
            Stmt::For {
                item,
                item_span,
                iterable,
                body,
                ..
            } => {
                walk_expr(iterable, reads);
                bindings.push((item.clone(), *item_span));
                walk_block(body, bindings, reads, found);
            }
            Stmt::Loop { body, .. } => walk_block(body, bindings, reads, found),
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    walk_expr(value, reads);
                }
            }
            Stmt::Guard {
                condition,
                otherwise,
                ..
            } => {
                walk_expr(condition, reads);
                walk_block(otherwise, bindings, reads, found);
            }
            Stmt::Defer { body, .. } => walk_block(body, bindings, reads, found),
            Stmt::Match { value, arms, .. } => {
                walk_expr(value, reads);
                for arm in arms {
                    walk_arm(arm, bindings, reads, found);
                }
            }
            Stmt::Block { stmts, .. } => walk_block(stmts, bindings, reads, found),
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
        if matches!(statement, Stmt::Return { .. }) {
            after_return = true;
        }
    }
}

/// Walk a match arm: its guard and its body, and the name a binding pattern introduces.
fn walk_arm<'a>(
    arm: &'a MatchArm,
    bindings: &mut Vec<(String, Span)>,
    reads: &mut BTreeSet<&'a str>,
    found: &mut Vec<Lint>,
) {
    if let Some(guard) = &arm.guard {
        walk_expr(guard, reads);
    }
    walk_block(&arm.body, bindings, reads, found);
}

/// Every name an expression reads. The match is exhaustive on purpose: a new expression form is a
/// decision about whether it reads a name, not something to fall through a wildcard.
fn walk_expr<'a>(expr: &'a Expr, reads: &mut BTreeSet<&'a str>) {
    match expr {
        Expr::Int(..)
        | Expr::IntTyped { .. }
        | Expr::FloatTyped { .. }
        | Expr::Float(..)
        | Expr::Str(..)
        | Expr::Bool(..)
        | Expr::None(..) => {}
        Expr::List(elements, _) | Expr::Tuple(elements, _) => {
            for element in elements {
                walk_expr(element, reads);
            }
        }
        Expr::Map(entries, _) => {
            for (key, value) in entries {
                walk_expr(key, reads);
                walk_expr(value, reads);
            }
        }
        Expr::Index { value, index, .. } => {
            walk_expr(value, reads);
            walk_expr(index, reads);
        }
        Expr::Element { value, .. } => walk_expr(value, reads),
        Expr::Field { value, .. } => walk_expr(value, reads),
        Expr::Cast { value, .. } => walk_expr(value, reads),
        Expr::Fallback {
            value, fallback, ..
        } => {
            walk_expr(value, reads);
            walk_expr(fallback, reads);
        }
        Expr::Var { name, .. } => {
            reads.insert(name.as_str());
        }
        Expr::MacroParam { .. } => {}
        Expr::MacroCall { args, .. } => {
            for argument in args {
                walk_expr(argument, reads);
            }
        }
        Expr::Try { value, .. } | Expr::Borrow { value, .. } => walk_expr(value, reads),
        Expr::Unary { operand, .. } => walk_expr(operand, reads),
        Expr::Binary { lhs, rhs, .. } => {
            walk_expr(lhs, reads);
            walk_expr(rhs, reads);
        }
        Expr::Call { callee, args, .. } => {
            // The callee is a name, not an expression: `g(1)` where `g` is a closure bound in this
            // function reads `g`, and a walk that visited only the arguments called that binding
            // unused. A name that is a function rather than a binding is no binding's read, so
            // adding it costs nothing.
            reads.insert(callee.as_str());
            for argument in args {
                walk_expr(&argument.value, reads);
            }
        }
        Expr::Lambda(lambda) => {
            for parameter in &lambda.params {
                // A parameter's default value, when the language has one, is written elsewhere; the
                // body is what this rule reads.
                let _ = parameter;
            }
            walk_block(&lambda.body, &mut Vec::new(), reads, &mut Vec::new());
        }
        Expr::CallValue { callee, args, .. } => {
            walk_expr(callee, reads);
            for argument in args {
                walk_expr(&argument.value, reads);
            }
        }
    }
}

/// Whether the source silences a lint: an `allow(<code>)` comment on the lint's line, or on the line
/// above it.
///
/// The comments come from the formatter's own scan (`format::comment_spans`), which is held to the
/// lexer's reading by `tests/format.rs`. That is the difference that matters: a string containing
/// an allow comment is a string, and this asks the scan that knows the difference.
fn silenced(source: &Source, code: &str, span: Span) -> bool {
    let (line, _) = source.line_col(span.start);
    crate::format::comment_spans(&source.text)
        .into_iter()
        .filter(|(start, _)| {
            let (at, _) = source.line_col(*start);
            at == line || (line > 1 && at == line - 1)
        })
        .any(|(start, end)| names_code(&source.text[start..end], code))
}

/// Whether a comment names this code: `allow(<code>)`, with one or more codes inside the parentheses.
fn names_code(comment: &str, code: &str) -> bool {
    // Only a line comment silences. A block comment is a comment too, and the scan returns it, but a
    // note that merely mentions the form would then silence the line below it, which is not what its
    // author asked for.
    if !comment.trim_start().starts_with("//") {
        return false;
    }
    let Some(at) = comment.find("allow(") else {
        return false;
    };
    let rest = &comment[at + "allow(".len()..];
    let Some(end) = rest.find(')') else {
        return false;
    };
    rest[..end].split(',').any(|name| name.trim() == code)
}
