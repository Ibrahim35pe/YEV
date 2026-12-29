//! Whether the list a `push` was given can be grown where it is.
//!
//! `push` answers a new list, because a list is a value: the run the operand names is copied into a
//! run one element longer (part 16 §16.5). A list built one `push` at a time therefore costs n²/2 ×
//! the entry's bytes in the arena, and the lowering's own `split_lines` is the largest instance of
//! it anyone has run: 14,780 lines, about 1.75 GB of arena, and the reason the fixed point does not
//! fit the memory a compiled program is given.
//!
//! Growing a list in place is sound only where the list the `push` was handed is owned by that
//! `push` alone - no other name, no argument, no element of another list can still read it. This
//! module answers that question and nothing else: it changes no instruction and nothing calls it
//! yet, so the rule can be proven before anything depends on it.
//!
//! The rule is dominance-shaped rather than mention-shaped. A name is in place at its `push` when
//!
//! - every assignment to it in the function is `name = push(name, ...)`, and
//! - every read of it is either the list argument of one of those assignments, or comes after the
//!   last assignment to it - so no read can see the list between two grows, and a read that hands
//!   the list to something else happens only once the list is finished.
//!
//! A read that lets the value escape is still a read: passing the list to a call copies it, because
//! a list is a value, so a push after that call would change the copy the callee was given. The
//! rule declines there, which is why the second condition is about reads and not about mentions.

use crate::ast::{ElseBranch, Expr, FnDecl, MatchArm, Stmt};
use crate::span::Span;

/// Where a name is written, and whether that write was a `push` of the same name.
struct Write {
    span: Span,
    pushes_self: bool,
}

/// One name's writes and reads in one function.
#[derive(Default)]
struct Name {
    writes: Vec<Write>,
    reads: Vec<Span>,
}

/// The spans of the assignments whose `push` may grow its list in place.
///
/// The spans are the assignments' own, so a caller can match them against the statements it walks.
pub fn in_place_pushes(function: &FnDecl) -> Vec<Span> {
    let mut names: Vec<(String, Name)> = Vec::new();
    for statement in &function.body {
        walk_statement(statement, &mut names);
    }
    let mut out: Vec<Span> = Vec::new();
    for (_, name) in &names {
        if name.writes.is_empty() {
            continue;
        }
        if !name.writes.iter().all(|write| write.pushes_self) {
            continue;
        }
        let last = name
            .writes
            .iter()
            .map(|write| write.span.end)
            .max()
            .unwrap_or(0);
        let reads_are_fine = name.reads.iter().all(|read| {
            read.start >= last
                || name
                    .writes
                    .iter()
                    .any(|write| read.start >= write.span.start && read.end <= write.span.end)
        });
        if !reads_are_fine {
            continue;
        }
        for write in &name.writes {
            out.push(write.span);
        }
    }
    out.sort_by_key(|span| span.start);
    out
}

fn entry<'a>(names: &'a mut Vec<(String, Name)>, name: &str) -> &'a mut Name {
    if let Some(at) = names.iter().position(|(other, _)| other == name) {
        return &mut names[at].1;
    }
    names.push((name.to_string(), Name::default()));
    &mut names.last_mut().expect("just pushed").1
}

fn walk_statement(statement: &Stmt, names: &mut Vec<(String, Name)>) {
    match statement {
        Stmt::Let { value, .. } => walk_expression(value, names),
        Stmt::Assign {
            name,
            value,
            span: span_statement,
            ..
        } => {
            let pushes_self = pushes_itself(value, name);
            if !pushes_self {
                walk_expression(value, names);
            } else if let Expr::Call { args, .. } = value {
                // The list argument is this assignment's own read of the name; the other arguments
                // are ordinary reads.
                for argument in args.iter().skip(1) {
                    walk_expression(&argument.value, names);
                }
            }
            // The span recorded is the `push` call's own, which is what the lowering knows at the
            // instruction it emits; the assignment's span is the statement around it.
            let at = match value {
                Expr::Call { span, .. } => *span,
                _ => *span_statement,
            };
            entry(names, name).writes.push(Write {
                span: at,
                pushes_self,
            });
        }
        Stmt::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            walk_expression(cond, names);
            for statement in then_branch {
                walk_statement(statement, names);
            }
            match else_branch {
                Some(ElseBranch::Block(statements)) => {
                    for statement in statements {
                        walk_statement(statement, names);
                    }
                }
                Some(ElseBranch::If(statement)) => walk_statement(statement, names),
                None => {}
            }
        }
        Stmt::While { cond, body, .. } => {
            walk_expression(cond, names);
            for statement in body {
                walk_statement(statement, names);
            }
        }
        Stmt::Return { value, .. } => {
            if let Some(value) = value {
                walk_expression(value, names);
            }
        }
        Stmt::For { iterable, body, .. } => {
            walk_expression(iterable, names);
            for statement in body {
                walk_statement(statement, names);
            }
        }
        Stmt::Loop { body, .. } | Stmt::Defer { body, .. } => {
            for statement in body {
                walk_statement(statement, names);
            }
        }
        Stmt::Guard {
            condition,
            otherwise,
            ..
        } => {
            walk_expression(condition, names);
            for statement in otherwise {
                walk_statement(statement, names);
            }
        }
        Stmt::Match { value, arms, .. } => {
            walk_expression(value, names);
            for MatchArm { body, .. } in arms {
                for statement in body {
                    walk_statement(statement, names);
                }
            }
        }
        Stmt::Block { stmts, .. } => {
            for statement in stmts {
                walk_statement(statement, names);
            }
        }
        Stmt::Break(_) | Stmt::Continue(_) => {}
        Stmt::Expr { .. } => {}
    }
}

/// Whether the expression is `push(<name>, ...)` for this name.
fn pushes_itself(value: &Expr, name: &str) -> bool {
    let Expr::Call { callee, args, .. } = value else {
        return false;
    };
    if callee != "push" || args.is_empty() {
        return false;
    }
    matches!(&args[0].value, Expr::Var { name: other, .. } if other == name)
}

fn walk_expression(expression: &Expr, names: &mut Vec<(String, Name)>) {
    match expression {
        Expr::Var { name, span } => entry(names, name).reads.push(*span),
        Expr::Call { args, .. } => {
            for argument in args {
                walk_expression(&argument.value, names);
            }
        }
        Expr::Binary { lhs, rhs, .. } => {
            walk_expression(lhs, names);
            walk_expression(rhs, names);
        }
        Expr::Unary { operand, .. } => walk_expression(operand, names),
        Expr::Field { value, .. } => walk_expression(value, names),
        Expr::Index { value, index, .. } => {
            walk_expression(value, names);
            walk_expression(index, names);
        }
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            for item in items {
                walk_expression(item, names);
            }
        }
        Expr::Map(entries, _) => {
            for (key, value) in entries {
                walk_expression(key, names);
                walk_expression(value, names);
            }
        }
        Expr::Cast { value, .. }
        | Expr::Borrow { value, .. }
        | Expr::Try { value, .. }
        | Expr::Element { value, .. }
        | Expr::Fallback { value, .. } => walk_expression(value, names),

        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Source;

    /// The first function of a program, parsed, and its in-place pushes.
    fn places(text: &str) -> usize {
        let source = Source::new("unique.yev", text);
        let tokens = crate::lexer::tokenize(&source).expect("the program lexes");
        let program = crate::parser::parse(tokens).expect("the program parses");
        // The function named `f`, so a helper declared before it is not the one measured.
        let function = program
            .functions()
            .find(|function| function.name == "f")
            .expect("the program declares `f`");
        in_place_pushes(function).len()
    }

    /// The shape the rule exists for: a local accumulator, assigned back to itself, read only when
    /// the list is finished. This is the lowering's own `split_lines`.
    #[test]
    fn an_accumulator_read_only_when_finished_is_in_place() {
        let places = places(
            "fn f(text: String) -> List<String> {\n    var out: List<String> = [];\n    var i: Int64 = 0;\n    while (i < text_length(text)) {\n        if (text_byte(text, i) == 10) {\n            out = push(out, text_slice(text, i, i));\n        }\n        i = i + 1;\n    }\n    if (i > 0) {\n        out = push(out, text_slice(text, i, i));\n    }\n    return out;\n}\n\nprint(f(\"a\"));\n",
        );
        assert_eq!(places, 2, "both pushes may grow in place");
    }

    /// The guard: a second name holds the same list, so a push must not change what it sees.
    #[test]
    fn a_list_another_name_holds_is_not_in_place() {
        let places = places(
            "fn f() -> Int64 {\n    var xs: List<Int64> = [1];\n    var seen: List<Int64> = xs;\n    xs = push(xs, 2);\n    return len(seen) + len(xs);\n}\n\nprint(f());\n",
        );
        assert_eq!(
            places, 0,
            "the list is read by another name before the push"
        );
    }

    /// The escape: the list is handed to a call, which copies it, and a later push must not change
    /// the copy the callee was given.
    #[test]
    fn a_list_handed_to_a_call_is_not_in_place() {
        let places = places(
            "fn take(xs: List<Int64>) -> Int64 {\n    return len(xs);\n}\n\nfn f() -> Int64 {\n    var xs: List<Int64> = [1];\n    xs = push(xs, 2);\n    let n: Int64 = take(xs);\n    xs = push(xs, 3);\n    return n + len(xs);\n}\n\nprint(f());\n",
        );
        assert_eq!(places, 0, "a read between two pushes hands the list out");
    }
}
