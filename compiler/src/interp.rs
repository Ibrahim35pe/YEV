//! The interpreter: runs a checked program.
//!
//! Phase 0 executes the syntax tree directly. A tree-walking interpreter is the
//! shortest honest path to a language that really runs programs; bytecode and a
//! native backend are later phases (see `ROADMAP.md`).

use std::collections::HashMap;
use std::io::Write;

use crate::ast::{BinOp, ElseBranch, Expr, FnDecl, Program, Stmt, UnOp};
use crate::diagnostic::{Diagnostic, Phase};
use crate::resolver::PRINT;
use crate::span::Span;
use crate::value::Value;

/// How deep calls may nest before the interpreter stops with an error, so a
/// runaway recursion reports a YEV error instead of overflowing the host stack.
pub const MAX_CALL_DEPTH: usize = 200;

/// Run a checked program, writing everything `print` produces to `out`.
pub fn run(program: &Program, out: &mut dyn Write) -> Result<(), Diagnostic> {
    let mut interpreter = Interpreter {
        functions: program
            .functions()
            .map(|function| (function.name.as_str(), function))
            .collect(),
        scopes: vec![HashMap::new()],
        out,
        depth: 0,
    };
    interpreter.run_program(program)
}

/// What a statement did: carry on, or leave the current function.
enum Flow {
    Normal,
    Return(Value),
}

struct Interpreter<'p, 'o> {
    functions: HashMap<&'p str, &'p FnDecl>,
    scopes: Vec<HashMap<String, Value>>,
    out: &'o mut dyn Write,
    depth: usize,
}

impl<'p, 'o> Interpreter<'p, 'o> {
    fn run_program(&mut self, program: &'p Program) -> Result<(), Diagnostic> {
        for statement in program.statements() {
            match self.exec_stmt(statement)? {
                Flow::Normal => {}
                Flow::Return(_) => {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4001",
                        "`return` outside of a function",
                        statement.span(),
                    ));
                }
            }
        }
        self.out.flush().map_err(|error| {
            Diagnostic::new(
                Phase::Runtime,
                "YEV4002",
                format!("could not write program output: {error}"),
                Span::default(),
            )
        })
    }

    fn exec_statements(&mut self, statements: &'p [Stmt]) -> Result<Flow, Diagnostic> {
        for statement in statements {
            if let Flow::Return(value) = self.exec_stmt(statement)? {
                return Ok(Flow::Return(value));
            }
        }
        Ok(Flow::Normal)
    }

    fn exec_block(&mut self, statements: &'p [Stmt]) -> Result<Flow, Diagnostic> {
        self.scopes.push(HashMap::new());
        let result = self.exec_statements(statements);
        self.scopes.pop();
        result
    }

    fn exec_stmt(&mut self, statement: &'p Stmt) -> Result<Flow, Diagnostic> {
        match statement {
            Stmt::Let { name, value, .. } => {
                let value = self.eval(value)?;
                self.scopes
                    .last_mut()
                    .expect("there is always a scope")
                    .insert(name.clone(), value);
                Ok(Flow::Normal)
            }
            Stmt::Assign {
                name, value, span, ..
            } => {
                let value = self.eval(value)?;
                self.assign(name, value, *span)?;
                Ok(Flow::Normal)
            }
            Stmt::Expr(expr) => {
                self.eval(expr)?;
                Ok(Flow::Normal)
            }
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                let cond_span = cond.span();
                let condition = self.eval(cond)?;
                if expect_bool(condition, cond_span, "an `if` condition")? {
                    self.exec_block(then_branch)
                } else {
                    match else_branch {
                        Some(ElseBranch::Block(stmts)) => self.exec_block(stmts),
                        Some(ElseBranch::If(nested)) => self.exec_stmt(nested),
                        None => Ok(Flow::Normal),
                    }
                }
            }
            Stmt::While { cond, body, .. } => {
                let cond_span = cond.span();
                loop {
                    let condition = self.eval(cond)?;
                    if !expect_bool(condition, cond_span, "a `while` condition")? {
                        return Ok(Flow::Normal);
                    }
                    if let Flow::Return(value) = self.exec_block(body)? {
                        return Ok(Flow::Return(value));
                    }
                }
            }
            Stmt::Return { value, .. } => {
                let value = match value {
                    Some(expr) => self.eval(expr)?,
                    None => Value::Null,
                };
                Ok(Flow::Return(value))
            }
            Stmt::Block { stmts, .. } => self.exec_block(stmts),
        }
    }

    fn eval(&mut self, expr: &'p Expr) -> Result<Value, Diagnostic> {
        match expr {
            // The checker refuses a literal that does not fit 64 bits, so
            // this conversion cannot lose a value that reaches the interpreter.
            Expr::Int(value, _) => Ok(Value::Int(*value as i64)),
            Expr::IntTyped { value, .. } => Ok(Value::Int(*value as i64)),
            Expr::FloatTyped { value, .. } => Ok(Value::Float(*value)),
            Expr::Float(value, _) => Ok(Value::Float(*value)),
            Expr::Str(value, _) => Ok(Value::Str(value.clone())),
            Expr::Bool(value, _) => Ok(Value::Bool(*value)),
            Expr::Var { name, span } => self.lookup(name, *span),
            Expr::Unary { op, operand, span } => {
                // `-9223372036854775808` is the lowest 64-bit integer and has to be
                // writable, so the minus is applied to the literal before the value
                // is narrowed to 64 bits.
                if *op == UnOp::Neg {
                    let literal = match **operand {
                        Expr::Int(value, _) => Some(value),
                        Expr::IntTyped { value, .. } => Some(value),
                        _ => None,
                    };
                    if let Some(value) = literal {
                        if let Ok(negated) = i64::try_from(-value) {
                            return Ok(Value::Int(negated));
                        }
                    }
                }
                let operand_span = operand.span();
                let value = self.eval(operand)?;
                apply_unary(*op, value, operand_span, *span)
            }
            Expr::Binary {
                op: BinOp::And,
                lhs,
                rhs,
                ..
            } => {
                let lhs_span = lhs.span();
                let left = self.eval(lhs)?;
                if !expect_bool(left, lhs_span, "the left side of `&&`")? {
                    return Ok(Value::Bool(false));
                }
                let rhs_span = rhs.span();
                let right = self.eval(rhs)?;
                Ok(Value::Bool(expect_bool(
                    right,
                    rhs_span,
                    "the right side of `&&`",
                )?))
            }
            Expr::Binary {
                op: BinOp::Or,
                lhs,
                rhs,
                ..
            } => {
                let lhs_span = lhs.span();
                let left = self.eval(lhs)?;
                if expect_bool(left, lhs_span, "the left side of `||`")? {
                    return Ok(Value::Bool(true));
                }
                let rhs_span = rhs.span();
                let right = self.eval(rhs)?;
                Ok(Value::Bool(expect_bool(
                    right,
                    rhs_span,
                    "the right side of `||`",
                )?))
            }
            Expr::Binary { op, lhs, rhs, span } => {
                let left = self.eval(lhs)?;
                let right = self.eval(rhs)?;
                apply_binary(*op, left, right, *span)
            }
            Expr::Call {
                callee, args, span, ..
            } => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg)?);
                }
                self.call(callee, values, *span)
            }
        }
    }

    fn call(&mut self, name: &str, args: Vec<Value>, span: Span) -> Result<Value, Diagnostic> {
        if name == PRINT {
            let rendered: Vec<String> = args.iter().map(Value::to_display_string).collect();
            let line = format!("{}\n", rendered.join(" "));
            self.out.write_all(line.as_bytes()).map_err(|error| {
                Diagnostic::new(
                    Phase::Runtime,
                    "YEV4003",
                    format!("could not write program output: {error}"),
                    span,
                )
            })?;
            return Ok(Value::Null);
        }
        let declaration: &'p FnDecl = *self.functions.get(name).ok_or_else(|| {
            Diagnostic::new(
                Phase::Runtime,
                "YEV4004",
                format!("unknown function `{name}`"),
                span,
            )
        })?;
        if self.depth >= MAX_CALL_DEPTH {
            return Err(Diagnostic::new(Phase::Runtime, "YEV4005",
                format!(
                    "maximum call depth ({MAX_CALL_DEPTH}) reached in `{name}`; is a recursive call missing its base case?"
                ),
                span,
            ));
        }
        self.depth += 1;
        self.scopes.push(
            declaration
                .params
                .iter()
                .map(|param| param.name.clone())
                .zip(args)
                .collect(),
        );
        let result = self.exec_statements(&declaration.body);
        self.scopes.pop();
        self.depth -= 1;
        match result? {
            Flow::Normal => Ok(Value::Null),
            Flow::Return(value) => Ok(value),
        }
    }

    fn lookup(&self, name: &str, span: Span) -> Result<Value, Diagnostic> {
        for scope in self.scopes.iter().rev() {
            if let Some(value) = scope.get(name) {
                return Ok(value.clone());
            }
        }
        Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4006",
            format!("undefined variable `{name}`"),
            span,
        ))
    }

    fn assign(&mut self, name: &str, value: Value, span: Span) -> Result<(), Diagnostic> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(slot) = scope.get_mut(name) {
                *slot = value;
                return Ok(());
            }
        }
        Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4007",
            format!("undefined variable `{name}`"),
            span,
        ))
    }
}

fn expect_bool(value: Value, span: Span, what: &str) -> Result<bool, Diagnostic> {
    match value {
        Value::Bool(value) => Ok(value),
        other => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4008",
            format!("{what} must be a bool, found {}", other.type_name()),
            span,
        )),
    }
}

fn apply_unary(
    op: UnOp,
    value: Value,
    operand_span: Span,
    span: Span,
) -> Result<Value, Diagnostic> {
    match (op, value) {
        (UnOp::Neg, Value::Int(value)) => value.checked_neg().map(Value::Int).ok_or_else(|| {
            Diagnostic::new(
                Phase::Runtime,
                "YEV4009",
                "integer overflow in unary `-`",
                span,
            )
        }),
        (UnOp::Neg, Value::Float(value)) => Ok(Value::Float(-value)),
        (UnOp::Not, Value::Bool(value)) => Ok(Value::Bool(!value)),
        (op, value) => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4010",
            format!("cannot apply `{}` to {}", op.symbol(), value.type_name()),
            operand_span,
        )),
    }
}

fn apply_binary(op: BinOp, lhs: Value, rhs: Value, span: Span) -> Result<Value, Diagnostic> {
    match op {
        BinOp::Add => match (lhs, rhs) {
            (Value::Int(left), Value::Int(right)) => left
                .checked_add(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("+", span)),
            (Value::Str(left), Value::Str(right)) => Ok(Value::Str(left + &right)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") + right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("+", &left, &right, span)),
        },
        BinOp::Sub => match (lhs, rhs) {
            (Value::Int(left), Value::Int(right)) => left
                .checked_sub(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("-", span)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") - right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("-", &left, &right, span)),
        },
        BinOp::Mul => match (lhs, rhs) {
            (Value::Int(left), Value::Int(right)) => left
                .checked_mul(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("*", span)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") * right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("*", &left, &right, span)),
        },
        BinOp::Div => match (lhs, rhs) {
            (Value::Int(_), Value::Int(0)) | (Value::Float(_), Value::Int(0)) => {
                Err(division_by_zero(span))
            }
            (Value::Int(left), Value::Int(right)) => left
                .checked_div(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("/", span)),
            (Value::Float(_), Value::Float(0.0)) => Err(division_by_zero(span)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") / right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("/", &left, &right, span)),
        },
        BinOp::Rem => match (lhs, rhs) {
            (Value::Int(_), Value::Int(0)) => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4011",
                "remainder by zero",
                span,
            )),
            (Value::Int(left), Value::Int(right)) => left
                .checked_rem(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("%", span)),
            (left, right) if left.is_number() && right.is_number() => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4012",
                "`%` works on integers only",
                span,
            )),
            (left, right) => Err(type_error("%", &left, &right, span)),
        },
        BinOp::Eq => Ok(Value::Bool(values_equal(&lhs, &rhs))),
        BinOp::NotEq => Ok(Value::Bool(!values_equal(&lhs, &rhs))),
        BinOp::Lt => compare(&lhs, &rhs, span, "<", |a, b| a < b, |a, b| a < b),
        BinOp::Le => compare(&lhs, &rhs, span, "<=", |a, b| a <= b, |a, b| a <= b),
        BinOp::Gt => compare(&lhs, &rhs, span, ">", |a, b| a > b, |a, b| a > b),
        BinOp::Ge => compare(&lhs, &rhs, span, ">=", |a, b| a >= b, |a, b| a >= b),
        BinOp::And | BinOp::Or => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4013",
            format!("`{}` is handled by short-circuit evaluation", op.symbol()),
            span,
        )),
    }
}

fn compare(
    lhs: &Value,
    rhs: &Value,
    span: Span,
    symbol: &str,
    ints: impl Fn(i64, i64) -> bool,
    floats: impl Fn(f64, f64) -> bool,
) -> Result<Value, Diagnostic> {
    match (lhs, rhs) {
        (Value::Int(left), Value::Int(right)) => Ok(Value::Bool(ints(*left, *right))),
        (left, right) if left.is_number() && right.is_number() => Ok(Value::Bool(floats(
            left.as_float().expect("a number"),
            right.as_float().expect("a number"),
        ))),
        (left, right) => Err(type_error(symbol, left, right, span)),
    }
}

fn values_equal(lhs: &Value, rhs: &Value) -> bool {
    match (lhs, rhs) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Str(left), Value::Str(right)) => left == right,
        (Value::Int(left), Value::Int(right)) => left == right,
        (Value::Float(left), Value::Float(right)) => left == right,
        (left, right) if left.is_number() && right.is_number() => {
            left.as_float() == right.as_float()
        }
        _ => false,
    }
}

fn type_error(symbol: &str, lhs: &Value, rhs: &Value, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Runtime,
        "YEV4014",
        format!(
            "cannot apply `{symbol}` to {} and {}",
            lhs.type_name(),
            rhs.type_name()
        ),
        span,
    )
}

fn overflow(symbol: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Runtime,
        "YEV4015",
        format!("integer overflow in `{symbol}`"),
        span,
    )
}

fn division_by_zero(span: Span) -> Diagnostic {
    Diagnostic::new(Phase::Runtime, "YEV4016", "division by zero", span)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Source;

    fn run_text(text: &str) -> Result<String, Diagnostic> {
        let source = Source::new("test.yev", text);
        let mut output = Vec::new();
        crate::run(&source, &mut output)?;
        Ok(String::from_utf8(output).expect("program output is UTF-8"))
    }

    fn output(text: &str) -> String {
        run_text(text).unwrap_or_else(|error| panic!("program failed: {}", error.message))
    }

    fn runtime_error(text: &str) -> Diagnostic {
        let error = run_text(text).expect_err("expected a runtime error");
        assert_eq!(error.phase, Phase::Runtime, "wrong phase: {error:?}");
        error
    }

    #[test]
    fn arithmetic_follows_precedence() {
        assert_eq!(output("print(1 + 2 * 3);"), "7\n");
        assert_eq!(output("print((1 + 2) * 3);"), "9\n");
        assert_eq!(output("print(10 - 4 - 3);"), "3\n");
    }

    #[test]
    fn integer_division_truncates_towards_zero() {
        assert_eq!(output("print(7 / 2);"), "3\n");
        assert_eq!(output("print(-7 / 2);"), "-3\n");
    }

    #[test]
    fn float_division_keeps_the_fraction() {
        assert_eq!(output("print(7.0 / 2.0);"), "3.5\n");
        assert_eq!(output("print(7 / 2.0);"), "3.5\n");
    }

    #[test]
    fn remainder_works_on_integers() {
        assert_eq!(output("print(17 % 5);"), "2\n");
        assert_eq!(output("print(-17 % 5);"), "-2\n");
    }

    #[test]
    fn strings_concatenate_with_plus() {
        assert_eq!(
            output("print(\"Yev\" + \", \" + \"hello\");"),
            "Yev, hello\n"
        );
    }

    #[test]
    fn comparisons_compare_numbers() {
        assert_eq!(
            output("print(1 < 2, 2 <= 2, 3 > 4, 4 >= 4);"),
            "true true false true\n"
        );
        assert_eq!(output("print(1 < 2.5);"), "true\n");
    }

    #[test]
    fn equality_compares_across_numeric_types() {
        assert_eq!(output("print(1 == 1.0, 1 != 2);"), "true true\n");
        assert_eq!(
            output("print(\"a\" == \"a\", \"a\" == \"b\");"),
            "true false\n"
        );
        assert_eq!(output("print(true == false);"), "false\n");
    }

    #[test]
    fn logical_operators_short_circuit() {
        let program = "\
var hits = 0;
fn bump() { hits = hits + 1; return true; }
print(false && bump());
print(hits);
print(true || bump());
print(hits);
";
        assert_eq!(output(program), "false\n0\ntrue\n0\n");
    }

    #[test]
    fn unary_operators() {
        assert_eq!(output("print(-5, !false);"), "-5 true\n");
        assert_eq!(output("print(-(-5));"), "5\n");
    }

    #[test]
    fn if_else_chain_selects_one_branch() {
        let program = "\
fn describe(n) {
    if (n < 0) { return \"negative\"; }
    else if (n == 0) { return \"zero\"; }
    else { return \"positive\"; }
}
print(describe(-3), describe(0), describe(9));
";
        assert_eq!(output(program), "negative zero positive\n");
    }

    #[test]
    fn while_loop_sums_a_range() {
        let program = "\
var total = 0;
var i = 1;
while (i <= 10) {
    total = total + i;
    i = i + 1;
}
print(total);
";
        assert_eq!(output(program), "55\n");
    }

    #[test]
    fn recursion_returns_the_right_answer() {
        let program = "\
fn fib(n) {
    if (n < 2) { return n; }
    return fib(n - 1) + fib(n - 2);
}
print(fib(10));
";
        assert_eq!(output(program), "55\n");
    }

    #[test]
    fn a_function_that_falls_off_its_end_returns_null() {
        let program = "fn noop() { let x = 1; }\nprint(noop());\n";
        assert_eq!(output(program), "null\n");
    }

    #[test]
    fn a_bare_return_returns_null() {
        assert_eq!(output("fn f() { return; }\nprint(f());"), "null\n");
    }

    #[test]
    fn print_separates_arguments_with_a_space() {
        assert_eq!(output("print(\"count:\", 15);"), "count: 15\n");
        assert_eq!(output("print();"), "\n");
    }

    #[test]
    fn blocks_introduce_a_scope_and_allow_shadowing() {
        let program = "let x = 1;\n{ let x = 2; print(x); }\nprint(x);\n";
        assert_eq!(output(program), "2\n1\n");
    }

    #[test]
    fn a_function_can_update_a_global() {
        let program = "\
var calls = 0;
fn tick() { calls = calls + 1; return calls; }
tick();
tick();
print(calls);
";
        assert_eq!(output(program), "2\n");
    }

    #[test]
    fn nested_calls_evaluate_inside_out() {
        let program = "\
fn double(n) { return n * 2; }
print(double(double(3)));
";
        assert_eq!(output(program), "12\n");
    }

    #[test]
    fn division_by_zero_is_a_runtime_error() {
        let error = runtime_error("print(1 / 0);");
        assert!(error.message.contains("division by zero"));
    }

    #[test]
    fn float_division_by_zero_is_a_runtime_error() {
        let error = runtime_error("print(1.0 / 0.0);");
        assert!(error.message.contains("division by zero"));
    }

    #[test]
    fn integer_overflow_is_a_runtime_error() {
        let error = runtime_error("print(9223372036854775807 + 1);");
        assert!(error.message.contains("integer overflow"));
    }

    #[test]
    fn adding_a_string_to_a_number_is_a_type_error() {
        let error = runtime_error("print(\"a\" + 1);");
        assert!(
            error.message.contains("cannot apply `+` to string and int"),
            "unexpected message: {}",
            error.message
        );
    }

    #[test]
    fn remainder_on_floats_is_rejected() {
        let error = runtime_error("print(5.5 % 2.0);");
        assert!(error.message.contains("`%` works on integers only"));
    }

    #[test]
    fn a_condition_must_be_a_bool() {
        let error = runtime_error("if (1) { print(1); }");
        assert!(
            error
                .message
                .contains("an `if` condition must be a bool, found int"),
            "unexpected message: {}",
            error.message
        );
    }

    #[test]
    fn comparing_strings_with_less_than_is_a_type_error() {
        let error = runtime_error("print(\"a\" < \"b\");");
        assert!(error
            .message
            .contains("cannot apply `<` to string and string"));
    }

    #[test]
    fn runaway_recursion_hits_the_depth_limit() {
        let error = runtime_error("fn f(n) { return f(n + 1); }\nprint(f(0));");
        assert!(
            error.message.contains("maximum call depth"),
            "unexpected message: {}",
            error.message
        );
    }
}
