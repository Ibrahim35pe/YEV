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
//! module answers that question and nothing else: it changes no instruction itself. The lowering
//! asks it which spans may grow in place (`compiler/src/lower.rs:3817`), acts on the spans it
//! answers (`compiler/src/lower.rs:2841`), and the back end chooses the routine from the flag
//! (`compiler/src/native.rs:3438`).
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
    /// Whether this write is the statement that binds the name, rather than an assignment to it.
    binding: bool,
}

/// One read of a name, and whether the call it is an argument of returns this function's value.
///
/// A read that is an argument of a call in tail position is safe to accept: no write to the name
/// can follow it on any path, because the call answers the function and the name is dead. The value
/// moves into the callee, and the callee's own accumulator binds from its parameter and copies on
/// its first append, so nothing the callee does can be seen through the caller's name. What makes it
/// safe is what happens after the read, which is the condition the rule was already expressing.
struct Read {
    span: Span,
    tail: bool,
}

/// One name's writes and reads in one function.
#[derive(Default)]
struct Name {
    writes: Vec<Write>,
    reads: Vec<Read>,
}

/// The spans of the assignments whose `push` may grow its list in place.
///
/// The spans are the assignments' own, so a caller can match them against the statements it walks.
pub fn in_place_pushes(function: &FnDecl) -> Vec<Span> {
    in_place_writes(function.body.iter(), Shape::Push)
}

/// The spans of the assignments whose `+` may append to its text in place.
///
/// A text's run ends where the arena's next allocation begins exactly as a list's does, and its
/// length is the word before its bytes, so appending where it is needs no capacity and changes no
/// reader. The rule is the list's rule, word for word; only the expression that grows the name
/// differs. Nothing acts on these spans yet, so this is the rule proven before anything depends on
/// it, the way the list's was.
pub fn in_place_text_appends(function: &FnDecl) -> Vec<Span> {
    in_place_writes(function.body.iter(), Shape::TextAppend)
}

/// The same two rules for a file's own statements, which are not a `FnDecl`: the statements at the
/// top level of a program are lowered by `lower_main`, and they are as much a body as a function's
/// are. Without this a program that builds a text or a list in a loop at the top level of the file
/// copies on every turn, while the same program inside a function does not - the optimization
/// reaching everything except the shape the corpus writes its cases in.
pub fn in_place_pushes_of(statements: &[&Stmt]) -> Vec<Span> {
    in_place_writes(statements.iter().copied(), Shape::Push)
}

pub fn in_place_text_appends_of(statements: &[&Stmt]) -> Vec<Span> {
    in_place_writes(statements.iter().copied(), Shape::TextAppend)
}

fn in_place_writes<'a>(statements: impl Iterator<Item = &'a Stmt>, shape: Shape) -> Vec<Span> {
    let mut names: Vec<(String, Name)> = Vec::new();
    for statement in statements {
        walk_statement(statement, &mut names, shape);
    }
    let mut out: Vec<Span> = Vec::new();
    for (_, name) in &names {
        if name.writes.is_empty() {
            continue;
        }
        // The rule is about a sequence, not a set: a name may be bound first - which is a write
        // that is not the growing shape - and every write after the binding must grow it. The
        // binding's value may be a text another name still holds, so the first append after it
        // copies; from then on the copy is this name's alone and the rest grow where they are.
        let mut growing = name.writes.iter().skip_while(|write| write.binding);
        let Some(first_growth) = growing.next() else {
            continue;
        };
        if !first_growth.pushes_self {
            continue;
        }
        if !name
            .writes
            .iter()
            .skip_while(|write| !std::ptr::eq(*write, first_growth))
            .all(|write| write.pushes_self)
        {
            continue;
        }
        if !name
            .writes
            .iter()
            .all(|write| write.binding || write.pushes_self)
        {
            continue;
        }
        let last = name
            .writes
            .iter()
            .map(|write| write.span.end)
            .max()
            .unwrap_or(0);
        let reads_are_fine = name.reads.iter().all(|read| {
            read.tail
                || read.span.start >= last
                || name.writes.iter().any(|write| {
                    read.span.start >= write.span.start && read.span.end <= write.span.end
                })
        });
        if !reads_are_fine {
            continue;
        }
        // The first append after a binding copies, so its span is not answered: the rule proves
        // the appends from the second one on, and the first is the copy that makes them provable.
        let mut seen_binding = false;
        let mut seen_growth = false;
        for write in &name.writes {
            if write.binding {
                seen_binding = true;
                continue;
            }
            if seen_binding && !seen_growth {
                seen_growth = true;
                continue;
            }
            seen_growth = true;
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

/// Which way a name grows itself: a `push` that answers the list, or a `+` that answers the text.
///
/// The two are the same question with the same rule - every assignment to the name is that shape,
/// every read of it is the operand of one of them or comes after the last - and only the expression
/// that counts as "grows itself" differs. A text's limit is the arena's next allocation, which is
/// the list's check in a different dress, so the analysis that decides one decides the other.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Push,
    TextAppend,
}

fn walk_statement(statement: &Stmt, names: &mut Vec<(String, Name)>, shape: Shape) {
    match statement {
        Stmt::Let {
            name, value, span, ..
        } => {
            walk_expression(value, names, shape);
            // A `let` or a `var` binds a second name to a value that may already have one, so the
            // name it binds is written - and that write is not the growing shape. Without this a
            // program like `var b: String = a; b = b + "x"; print(a);` would prove `b` unique and
            // grow it where it is, changing what `a` reads. The binding is the one write that makes
            // the name's history unprovable, which is the answer the rule should give.
            // A literal builds its own value, so a name bound to one is the only name that has
            // it; anything else - a name, a field, an index, a call, a join - may be a second name
            // for a value something else still holds, and the rule must decline.
            let fresh = matches!(
                value,
                Expr::Str(..)
                    | Expr::Int(..)
                    | Expr::Float(..)
                    | Expr::Bool(..)
                    | Expr::List(..)
                    | Expr::Map(..)
                    | Expr::Tuple(..)
            );
            if !fresh {
                entry(names, name).writes.push(Write {
                    span: *span,
                    pushes_self: false,
                    binding: true,
                });
            }
        }
        Stmt::Assign {
            name,
            value,
            span: span_statement,
            ..
        } => {
            let pushes_self = grows_itself(value, name, shape);
            if !pushes_self {
                walk_expression(value, names, shape);
            } else if shape == Shape::TextAppend {
                // The left operand is this assignment's own read of the name; the right one is an
                // ordinary read.
                if let Expr::Binary { rhs, .. } = value {
                    walk_expression(rhs, names, shape);
                }
            } else if let Expr::Call { args, .. } = value {
                // The list argument is this assignment's own read of the name; the other arguments
                // are ordinary reads.
                for argument in args.iter().skip(1) {
                    walk_expression(&argument.value, names, shape);
                }
            }
            // The span recorded is the `push` call's own, which is what the lowering knows at the
            // instruction it emits; the assignment's span is the statement around it.
            let at = match value {
                Expr::Call { span, .. } => *span,
                Expr::Binary { span, .. } => *span,
                _ => *span_statement,
            };
            entry(names, name).writes.push(Write {
                span: at,
                pushes_self,
                binding: false,
            });
        }
        Stmt::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            walk_expression(cond, names, shape);
            for statement in then_branch {
                walk_statement(statement, names, shape);
            }
            match else_branch {
                Some(ElseBranch::Block(statements)) => {
                    for statement in statements {
                        walk_statement(statement, names, shape);
                    }
                }
                Some(ElseBranch::If(statement)) => walk_statement(statement, names, shape),
                None => {}
            }
        }
        Stmt::While { cond, body, .. } => {
            walk_expression(cond, names, shape);
            for statement in body {
                walk_statement(statement, names, shape);
            }
        }
        Stmt::Return { value, .. } => {
            if let Some(value) = value {
                walk_returned_expression(value, names, shape);
            }
        }
        Stmt::For { iterable, body, .. } => {
            walk_expression(iterable, names, shape);
            for statement in body {
                walk_statement(statement, names, shape);
            }
        }
        Stmt::Loop { body, .. } | Stmt::Defer { body, .. } => {
            for statement in body {
                walk_statement(statement, names, shape);
            }
        }
        Stmt::Guard {
            condition,
            otherwise,
            ..
        } => {
            walk_expression(condition, names, shape);
            for statement in otherwise {
                walk_statement(statement, names, shape);
            }
        }
        Stmt::Match { value, arms, .. } => {
            walk_expression(value, names, shape);
            for MatchArm { body, .. } in arms {
                for statement in body {
                    walk_statement(statement, names, shape);
                }
            }
        }
        Stmt::Block { stmts, .. } => {
            for statement in stmts {
                walk_statement(statement, names, shape);
            }
        }
        Stmt::Break(_) | Stmt::Continue(_) => {}
        Stmt::Expr(expression) => walk_expression(expression, names, shape),
    }
}

/// Whether the expression grows this name itself: `push(<name>, ...)` for a list, or
/// `<name> + ...` for a text.
fn grows_itself(value: &Expr, name: &str, shape: Shape) -> bool {
    match shape {
        Shape::Push => {
            let Expr::Call { callee, args, .. } = value else {
                return false;
            };
            if callee != "push" || args.is_empty() {
                return false;
            }
            matches!(&args[0].value, Expr::Var { name: other, .. } if other == name)
        }
        Shape::TextAppend => {
            let Expr::Binary { op, lhs, .. } = value else {
                return false;
            };
            *op == crate::ast::BinOp::Add
                && matches!(**lhs, Expr::Var { name: ref other, .. } if other == name)
        }
    }
}

/// The reads in an expression a `return` answers with: a name passed straight to that call is a
/// read the rule accepts, because the call answers the function and no write can follow it.
///
/// Only the arguments of the returned call itself are tail reads. A call inside one of those
/// arguments is not: its answer is still to be used, and the name it was given may be read again
/// after it returns, which is the same reason a call before the append is declined.
fn walk_returned_expression(expression: &Expr, names: &mut Vec<(String, Name)>, shape: Shape) {
    if let Expr::Call { args, .. } = expression {
        for argument in args {
            match &argument.value {
                Expr::Var { name, span } => entry(names, name).reads.push(Read {
                    span: *span,
                    tail: true,
                }),
                other => walk_expression(other, names, shape),
            }
        }
    } else {
        walk_expression(expression, names, shape);
    }
}

fn walk_expression(expression: &Expr, names: &mut Vec<(String, Name)>, shape: Shape) {
    match expression {
        Expr::Var { name, span } => entry(names, name).reads.push(Read {
            span: *span,
            tail: false,
        }),
        Expr::Call { args, .. } => {
            for argument in args {
                walk_expression(&argument.value, names, shape);
            }
        }
        Expr::Binary { lhs, rhs, .. } => {
            walk_expression(lhs, names, shape);
            walk_expression(rhs, names, shape);
        }
        Expr::Unary { operand, .. } => walk_expression(operand, names, shape),
        Expr::Field { value, .. } => walk_expression(value, names, shape),
        Expr::Index { value, index, .. } => {
            walk_expression(value, names, shape);
            walk_expression(index, names, shape);
        }
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            for item in items {
                walk_expression(item, names, shape);
            }
        }
        Expr::Map(entries, _) => {
            for (key, value) in entries {
                walk_expression(key, names, shape);
                walk_expression(value, names, shape);
            }
        }
        Expr::Cast { value, .. }
        | Expr::Borrow { value, .. }
        | Expr::Try { value, .. }
        | Expr::Element { value, .. }
        | Expr::Fallback { value, .. } => walk_expression(value, names, shape),
        // An anonymous function runs later, and a name it reads from outside is captured as a copy
        // taken where it is written (part 08 §8.5): that capture is a read like any other, and
        // leaving the body unwalked let the rule prove a growth in place that a capture could see.
        // Its body is a scope of its own, so a write inside it is to a name that scope binds unless
        // the checker refused the program - a captured name cannot be assigned.
        Expr::Lambda(lambda) => {
            for statement in &lambda.body {
                walk_statement(statement, names, shape);
            }
        }
        // A literal has no name in it, and every other expression is above: what is left is the
        // constants, which read nothing.
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Source;

    /// The first function of a program, parsed, and its in-place pushes.
    /// The first function of a program, parsed, and its in-place text appends.
    fn text_places(text: &str) -> usize {
        let source = Source::new("unique.yev", text);
        let tokens = crate::lexer::tokenize(&source).expect("the program lexes");
        let program = crate::parser::parse(tokens).expect("the program parses");
        let function = program
            .functions()
            .find(|function| function.name == "f")
            .expect("the program declares `f`");
        in_place_text_appends(function).len()
    }

    /// A text built by `+` and read only when it is finished appends where it is.
    #[test]
    fn a_text_accumulator_read_only_when_finished_appends_in_place() {
        assert_eq!(
            text_places(
                "fn f(n: Int64) -> String {\n    var out: String = \"\";\n    var i: Int64 = 0;\n    while (i < n) {\n        out = out + \"x\";\n        i = i + 1;\n    }\n    return out;\n}\n\nprint(f(2));\n"
            ),
            1,
            "the one `out = out + ...` is the append"
        );
    }

    /// A text another name holds is not: appending would change what that name reads.
    #[test]
    fn a_text_another_name_holds_does_not_append_in_place() {
        assert_eq!(
            text_places(
                "fn f() -> Int64 {\n    var out: String = \"a\";\n    let seen: String = out;\n    out = out + \"b\";\n    return text_length(seen) + text_length(out);\n}\n\nprint(f());\n"
            ),
            0,
            "`seen` reads the text before the append"
        );
    }

    /// A text bound to a second name and then grown is not in place: the other name still reads
    /// the value, and growing it where it is would change what that name reads.
    ///
    /// This is the hole a binding makes, and it is why a `let` or a `var` counts as a write that is
    /// not the growing shape unless its value is a literal: `var b: String = a;` gives two names
    /// one text, and the rule must see it before it proves anything about `b`.
    #[test]
    fn a_text_bound_from_another_name_does_not_append_in_place() {
        assert_eq!(
            text_places(
                "fn f() -> Int64 {\n    let a: String = \"a\";\n    var b: String = a;\n    b = b + \"x\";\n    return text_length(a) + text_length(b);\n}\n\nprint(f());\n"
            ),
            0,
            "`b` is bound from `a`, so growing `b` would change `a`"
        );
    }

    /// A text bound from another name and then grown three times answers two appends: the first
    /// copies, because two names hold the text at that moment, and the two after it grow where
    /// they are, because the copy is this name's alone.
    ///
    /// This is the rule read as a sequence rather than as a set, and the count is what says so:
    /// three appends, two answered.
    #[test]
    fn a_text_bound_from_another_name_grows_from_the_second_append() {
        assert_eq!(
            text_places(
                "fn f(a: String) -> String {\n    var b: String = a;\n    b = b + \"x\";\n    b = b + \"y\";\n    b = b + \"z\";\n    return b;\n}\n\nprint(f(\"a\"));\n"
            ),
            2,
            "the first append after the binding copies and the two after it grow"
        );
    }

    /// A text handed to a call before the append does not append in place either: the callee was
    /// given the bytes, and a call copies because a text is a value.
    #[test]
    fn a_text_handed_to_a_call_does_not_append_in_place() {
        assert_eq!(
            text_places(
                "fn take(text: String) -> Int64 {\n    return text_length(text);\n}\n\nfn f() -> Int64 {\n    var out: String = \"a\";\n    let n: Int64 = take(out);\n    out = out + \"b\";\n    return n + text_length(out);\n}\n\nprint(f());\n"
            ),
            0,
            "the call reads the text before the append"
        );
    }

    /// A text whose last read is an argument of a call that answers the function appends in place:
    /// the call is the end of the name's life, so no append can follow the read.
    ///
    /// This is the shape the bootstrap walk's accumulator has, and the reason the rule accepts it
    /// is about what happens after the read rather than about the call.
    #[test]
    fn a_text_passed_to_a_call_that_answers_the_function_appends_in_place() {
        assert_eq!(
            text_places(
                "fn step(n: Int64, s: String) -> String {\n    return s;\n}\n\nfn f(a: String, c: Bool) -> String {\n    var acc: String = a;\n    if (c) {\n        acc = acc + \"x\";\n        return step(1, acc);\n    }\n    acc = acc + \"y\";\n    return step(2, acc);\n}\n\nprint(f(\"a\", false));\n"
            ),
            1,
            "the second append grows; the first copies because the binding is a write"
        );
    }

    /// The guard on the widening: a call that is not the function's answer does not end the name's
    /// life, so the read is an ordinary one and the rule declines. Without this the widening would
    /// be "any call argument", which is not what was proved.
    #[test]
    fn a_text_passed_to_a_call_that_does_not_answer_the_function_does_not() {
        assert_eq!(
            text_places(
                "fn take(s: String) -> Int64 {\n    return text_length(s);\n}\n\nfn f(a: String) -> Int64 {\n    var acc: String = a;\n    acc = acc + \"x\";\n    let n: Int64 = take(acc);\n    acc = acc + \"y\";\n    return n + text_length(acc);\n}\n\nprint(f(\"a\"));\n"
            ),
            0,
            "the call is a binding's value, so the name is read again after it"
        );
    }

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

    /// A capture is a read, taken where the lambda is written, so an append after it is not in
    /// place: the capture holds the block the append would change.
    ///
    /// Measured on 79f563c before this test existed: both appends were answered in place, because
    /// the walk ended at a lambda with `_ => {}` and the captured name was never recorded as read.
    /// The wrong answer that would produce is latent rather than live, because both growth routines
    /// only grow the arena's last allocation and a lambda's block is allocated after the value it
    /// captures - so the day anything grows a block that is not the last one, it becomes a wrong
    /// answer with no code change.
    #[test]
    fn a_capture_between_two_appends_is_not_in_place() {
        let places = text_places(
            "fn f() -> String {\n    var t = \"a\";\n    t = t + \"b\";\n    let g = fn () -> String { return t; };\n    t = t + \"c\";\n    return g();\n}\n\nprint(f());\n",
        );
        assert_eq!(
            places, 0,
            "the append after the capture would change the text the lambda holds"
        );
    }

    /// A call statement is a read of the name it is given, so a push after it is not in place: the
    /// callee was handed the list, and a growth of it would change what the callee was given.
    ///
    /// Measured on 79f563c before this test existed: `Stmt::Expr` was not walked at all, so
    /// `print(len(xs));` between two pushes recorded nothing and both pushes were answered in
    /// place. Latent for the same reason as the capture: the growth copies unless the block is the
    /// arena's last allocation.
    #[test]
    fn a_call_statement_between_two_pushes_is_not_in_place() {
        let places = places(
            "fn f() -> Int64 {\n    var xs: List<Int64> = [1];\n    print(len(xs));\n    xs = push(xs, 2);\n    xs = push(xs, 3);\n    return len(xs);\n}\n\nprint(f());\n",
        );
        assert_eq!(places, 0, "the call read the list between the two pushes");
    }
}
