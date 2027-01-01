//! The lowering and the interpreter answer the same thing (part 16 §16.3, YEV-CMP-05).
//!
//! Every program here is accepted by the checker, run by the interpreter and lowered to YIR and
//! run by the evaluator, and the two outputs are compared. The interpreter is the reference: a
//! difference is a defect in the lowering, and no expectation in this file is ever moved to match
//! what the lowering printed.

use yev::source::Source;

/// Run a program both ways, and answer what each of them printed.
fn both_ways(text: &str) -> (String, String) {
    let source = Source::new("case.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let mut interpreted = Vec::new();
    yev::execute(&compiled, &mut interpreted).expect("the program runs");
    let module =
        yev::lower::lower(compiled.program(), compiled.source()).expect("the program lowers");
    let mut evaluated = Vec::new();
    yev::run_module(&module, &source, &mut evaluated).expect("the module runs");
    (
        String::from_utf8(interpreted).expect("what the interpreter wrote is UTF-8"),
        String::from_utf8(evaluated).expect("what the evaluator wrote is UTF-8"),
    )
}

/// Assert that the two agree, and that they agree on what the program is supposed to print.
fn agree(text: &str, expected: &str) {
    let (interpreted, evaluated) = both_ways(text);
    assert_eq!(interpreted, expected, "the interpreter is the reference");
    assert_eq!(
        evaluated, interpreted,
        "the lowering answers the same thing"
    );
}

#[test]
fn a_print_of_arithmetic_is_the_same_both_ways() {
    agree("print(1 + 2 * 3);", "7\n");
    agree("print((1 + 2) * 3);", "9\n");
    agree("print(7 / 2, -7 / 2);", "3 -3\n");
    agree("print(10 - 4 - 3);", "3\n");
}

#[test]
fn a_comparison_is_the_same_both_ways() {
    agree("print(1 < 2, 3 == 3, 5 > 4);", "true true true\n");
    agree("print(1 > 2, 3 == 4);", "false false\n");
}

#[test]
fn a_float_prints_the_same_both_ways() {
    agree("print(2.5);", "2.5\n");
    agree("print(3.0);", "3\n");
}

#[test]
fn a_call_is_the_same_both_ways() {
    agree(
        "fn add(a: Int64, b: Int64) -> Int64 { return a + b; }\nprint(add(2, 3));",
        "5\n",
    );
    agree("fn noop() {}\nnoop();\nprint(9);", "9\n");
}

#[test]
fn a_let_and_a_branch_are_the_same_both_ways() {
    agree("let x = 4;\nprint(x * x);", "16\n");
    agree(
        "if (1 < 2) { print(1); } else { print(2); }\nif (2 < 1) { print(3); } else { print(4); }",
        "1\n4\n",
    );
    agree(
        "fn sign(n: Int64) -> Int64 {\n  if (n < 0) { return -1; }\n  return 1;\n}\nprint(sign(-5), sign(5));",
        "-1 1\n",
    );
}

#[test]
fn a_branch_binding_shadows_without_changing_the_outer_one() {
    // A `let` in a branch is a binding of that branch. The name it shadows keeps its value on the
    // path that did not take the branch, and it comes back unchanged after the branch is done.
    agree(
        "let r = 0;\nif (1 < 2) { let r = 10; print(r); } else { let r = 20; print(r); }\nprint(r);",
        "10\n0\n",
    );
    agree(
        "let r = 0;\nif (1 < 2) { let r = 10; print(r); }\nprint(r);",
        "10\n0\n",
    );
    agree(
        "fn f(n: Int64) -> Int64 {\n  let x = 1;\n  if (n < 0) { let x = 2; print(x); }\n  print(x);\n  return x;\n}\nprint(f(0 - 1));",
        "2\n1\n1\n",
    );
    agree(
        "let r = 0;\nif (1 < 2) {\n  let r = 1;\n  if (1 < 2) {\n    let r = 2;\n    if (1 < 2) { let r = 3; print(r); }\n    print(r);\n  }\n  print(r);\n}\nprint(r);",
        "3\n2\n1\n0\n",
    );
    agree(
        "let a = 1;\nif (1 < 2) { let b = 2; print(a, b); }\nprint(a);",
        "1 2\n1\n",
    );
}

#[test]
fn a_loop_carries_what_its_body_changes() {
    agree("var i = 0;\nwhile (i < 3) { i = i + 1; }\nprint(i);", "3\n");
    agree(
        "var total = 0;\nvar i = 0;\nwhile (i < 10) { total = total + i; i = i + 1; }\nprint(total);",
        "45\n",
    );
    // A second loop reads what the first one left, which is a value defined in the first loop's
    // header, so the lowering copies it into the second loop's preheader.
    agree(
        "var i = 0;\nwhile (i < 3) { i = i + 1; }\nwhile (i < 5) { i = i + 1; }\nprint(i);",
        "5\n",
    );
    agree(
        "fn sum(n: Int64) -> Int64 {\n  var total = 0;\n  var i = 0;\n  while (i < n) { total = total + i; i = i + 1; }\n  return total;\n}\nprint(sum(0), sum(4));",
        "0 6\n",
    );
}

#[test]
fn a_loop_body_that_only_reads_is_the_same_both_ways() {
    agree(
        "var i = 0;\nwhile (i < 2) { print(i); i = i + 1; }\nprint(9);",
        "0\n1\n9\n",
    );
}

#[test]
fn a_branch_that_changes_a_name_carries_it_to_the_join() {
    agree("var x = 1;\nif (1 < 2) { x = 5; }\nprint(x);", "5\n");
    agree(
        "var x = 1;\nif (2 < 1) { x = 5; } else { x = 7; }\nprint(x);",
        "7\n",
    );
    // One branch returns, so only the other one reaches the join.
    agree(
        "fn f(n: Int64) -> Int64 {\n  var x = 0;\n  if (n < 0) { x = 1; return x; }\n  x = 2;\n  return x;\n}\nprint(f(0 - 1), f(1));",
        "1 2\n",
    );
}

#[test]
fn a_branch_inside_a_loop_carries_its_value_too() {
    agree(
        "var i = 0;\nvar hits = 0;\nwhile (i < 5) {\n  if (i < 3) { hits = hits + 1; }\n  i = i + 1;\n}\nprint(hits);",
        "3\n",
    );
    agree(
        "var n = 0;\nvar r = 0;\nwhile (n < 3) {\n  if (n < 1) { r = r + 10; } else { r = r + 1; }\n  n = n + 1;\n}\nprint(r);",
        "12\n",
    );
}

#[test]
fn a_branch_that_declares_and_assigns_its_own_var_does_not_write_it_out() {
    // The branch's own `var` is the branch's. Assigning it changes that binding, and the outer
    // name keeps the value it had on the path that did not change it.
    agree(
        "var x = 1;\nif (1 < 2) { var x = 9; x = 10; print(x); }\nprint(x);",
        "10\n1\n",
    );
    agree(
        "var x = 1;\nif (1 < 2) { var x = 9; x = 10; }\nprint(x);",
        "1\n",
    );
    agree(
        "var x = 1;\nif (2 < 1) { print(0); } else { var x = 9; x = 10; print(x); }\nprint(x);",
        "10\n1\n",
    );
    agree(
        "var x = 1;\nif (1 < 2) { if (1 < 2) { var x = 9; x = 10; print(x); } }\nprint(x);",
        "10\n1\n",
    );
    agree(
        "let x = 1;\nif (1 < 2) { var x = 9; x = 10; print(x); }\nprint(x);",
        "10\n1\n",
    );
    agree(
        "var x = 1;\nif (1 < 2) { var x = 9; x = 10; }\nvar i = 0;\nwhile (i < 2) { i = i + 1; }\nprint(x);",
        "1\n",
    );
    agree(
        "var x = 1;\nvar y = 2;\nif (1 < 2) { var x = 9; var y = 8; x = 10; y = 7; print(x, y); }\nprint(x, y);",
        "10 7\n1 2\n",
    );
    agree(
        "var x = 1;\nif (2 < 1) { print(0); } else if (1 < 2) { var x = 9; x = 10; print(x); }\nprint(x);",
        "10\n1\n",
    );
    agree(
        "var x = 1;\nvar i = 0;\nwhile (i < 2) { if (1 < 2) { var x = 9; x = 10; } i = i + 1; }\nprint(x);",
        "1\n",
    );
    // The mirror: the branch changes the outer name and then declares its own shadow.
    agree(
        "var x = 1;\nif (1 < 2) { x = 10; var x = 9; print(x); }\nprint(x);",
        "9\n10\n",
    );
}

#[test]
fn a_loop_inside_a_loop_or_a_branch_carries_its_values_out() {
    agree(
        "var total = 0;\nvar i = 0;\nwhile (i < 3) {\n  var j = 0;\n  while (j < 2) { total = total + 1; j = j + 1; }\n  i = i + 1;\n}\nprint(total);",
        "6\n",
    );
    agree(
        "var i = 0;\nvar s = 0;\nif (1 < 2) { while (i < 3) { s = s + 1; i = i + 1; } }\nprint(s, i);",
        "3 3\n",
    );
    agree(
        "var n = 0;\nvar out = 0;\nwhile (n < 2) {\n  if (n < 1) { out = out + 1; }\n  var k = 0;\n  while (k < 2) { out = out + 10; k = k + 1; }\n  n = n + 1;\n}\nprint(out);",
        "41\n",
    );
}

#[test]
fn a_break_and_a_continue_leave_and_repeat_the_loop() {
    agree(
        "var i = 0;\nvar total = 0;\nwhile (i < 10) {\n  if (i == 3) { break; }\n  total = total + i;\n  i = i + 1;\n}\nprint(total, i);",
        "3 3\n",
    );
    agree(
        "var i = 0;\nvar seen = 0;\nwhile (i < 6) {\n  i = i + 1;\n  if (i == 2) { continue; }\n  seen = seen + 1;\n}\nprint(seen, i);",
        "5 6\n",
    );
    agree(
        "var n = 0;\nvar hits = 0;\nwhile (n < 2) {\n  var k = 0;\n  while (k < 5) {\n    k = k + 1;\n    if (k == 2) { break; }\n    hits = hits + 1;\n  }\n  n = n + 1;\n}\nprint(hits);",
        "2\n",
    );
}

#[test]
fn a_string_prints_the_same_both_ways() {
    agree("print(\"hello\");", "hello\n");
    agree("print(\"a\", 1, true);", "a 1 true\n");
    agree("let s = \"x\";\nprint(s);", "x\n");
    agree(
        "fn same(s: String) -> String { return s; }\nprint(same(\"hi\"));",
        "hi\n",
    );
}

#[test]
fn a_fallible_conversion_is_refused_rather_than_lowered_as_a_conversion() {
    // `as?` answers an optional, and YIR has no optional to answer with, so it is refused rather
    // than lowered as the conversion it is not.
    let source = Source::new("case.yev", "let maybe = 1 as? Float64;\nprint(2);");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let mut interpreted = Vec::new();
    yev::execute(&compiled, &mut interpreted).expect("the program runs");
    assert_eq!(String::from_utf8(interpreted).unwrap(), "2\n");
    let error = yev::lower::lower(compiled.program(), compiled.source())
        .expect_err("it does not lower yet");
    assert_eq!(error.code, "YEV5016");
    assert!(error.message.contains("an `as?`"), "{}", error.message);
}

#[test]
fn a_guard_leaves_the_function_when_it_does_not_hold() {
    agree(
        "fn f(n: Int64) -> Int64 {\n  guard (n > 0) else { return 0; }\n  return n;\n}\nprint(f(5), f(0 - 1));",
        "5 0\n",
    );
    agree(
        "var i = 0;\nwhile (i < 5) {\n  i = i + 1;\n  guard (i < 3) else { break; }\n  print(i);\n}\nprint(i);",
        "1\n2\n3\n",
    );
}

#[test]
fn a_struct_is_built_and_read_the_same_both_ways() {
    agree(
        "struct Point { x: Int64, y: Int64 }\nlet p = Point(3, 4);\nprint(p.x, p.y);",
        "3 4\n",
    );
    agree(
        "struct Point { x: Int64, y: Int64 }\nfn sum(p: Point) -> Int64 { return p.x + p.y; }\nprint(sum(Point(2, 5)));",
        "7\n",
    );
    agree(
        "struct Point { x: Int64, y: Int64 }\nstruct Line { start: Point, finish: Point }\nlet l = Line(Point(1, 2), Point(3, 4));\nprint(l.start.x, l.finish.y);",
        "1 4\n",
    );
    agree(
        "struct Pair { name: String, n: Int64 }\nlet p = Pair(\"a\", 1);\nprint(p.name, p.n);",
        "a 1\n",
    );
}

#[test]
fn a_struct_field_of_the_wrong_type_is_refused_before_the_lowering() {
    let source = Source::new(
        "case.yev",
        "struct Point { x: Int64, y: Int64 }\nprint(Point(1, \"two\").x);",
    );
    let error = yev::compile(&source).expect_err("the checker refuses it");
    assert!(!error.message.is_empty());
}

#[test]
fn a_bare_block_is_a_scope_of_its_own() {
    agree("{\n  let a = 1;\n  print(a);\n}\nprint(2);", "1\n2\n");
}

#[test]
fn a_construct_the_lowering_does_not_reach_is_refused_rather_than_dropped() {
    // The interpreter runs it, so the refusal is the lowering's, and it names the construct
    // instead of lowering it into something that means less than the source does.
    let source = Source::new(
        "case.yev",
        "fn id<T>(x: T) -> T { return x; }\nprint(id(1));",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let mut interpreted = Vec::new();
    yev::execute(&compiled, &mut interpreted).expect("the program runs");
    assert_eq!(String::from_utf8(interpreted).unwrap(), "1\n");
    let error = yev::lower::lower(compiled.program(), compiled.source())
        .expect_err("it does not lower yet");
    assert_eq!(error.code, "YEV5016");
    assert!(
        error.message.contains("a generic function"),
        "{}",
        error.message
    );
}

#[test]
fn a_negative_float_lowers_as_the_subtraction_it_means() {
    // `-0.5` is a prefix `-` on a `Float64`, and YIR has no instruction that negates a value: it is
    // zero minus the operand, in the operand's type, which answers what `-` answers (part 16 §16.2).
    let source = Source::new("case.yev", "print(-0.5);");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let mut evaluated = Vec::new();
    yev::run_module(&module, &source, &mut evaluated).expect("the module runs");
    assert_eq!(String::from_utf8(evaluated).unwrap(), "-0.5\n");
    let subtracts_from_zero = module
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .any(|block| {
            block.insts.iter().any(|inst| {
                matches!(
                    inst,
                    yev::yir::Inst::Bin {
                        op: yev::yir::Op::Sub,
                        ..
                    }
                )
            })
        });
    assert!(
        subtracts_from_zero,
        "the negation is a subtraction from zero"
    );
}

/// Run a program both ways, and answer what each of them stopped with: the code and the sentence,
/// because a program the interpreter stops on is a program the lowered module has to stop on too.
fn stops_both_ways(text: &str) -> (String, String) {
    let source = Source::new("case.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let mut interpreted = Vec::new();
    let stopped = yev::execute(&compiled, &mut interpreted).expect_err("the interpreter stops");
    let module =
        yev::lower::lower(compiled.program(), compiled.source()).expect("the program lowers");
    let mut evaluated = Vec::new();
    let fault = yev::run_module(&module, &source, &mut evaluated).expect_err("the module stops");
    (
        format!("{}: {}", stopped.code, stopped.message),
        format!("{}: {}", fault.code, fault.report()),
    )
}

/// The evaluator's file faults carry its own numbers, and no number the back ends use.
///
/// `YEV5041` is the evaluator's stop for a file a program cannot open. It was `YEV5034`, which is
/// the back ends' stop for a file larger than the bytes a run holds for one - one number, two
/// meanings. The interpreter raises `YEV4034` for the same condition and keeps it: a code's range
/// is the layer that reports it, and the sentence is the same on both paths.
#[test]
fn a_file_a_program_cannot_open_stops_with_the_evaluators_own_code() {
    let (interpreted, evaluated) = stops_both_ways(
        "let handle = open(\"/nonexistent/file.txt\");\nprint(text_length(read_text(handle)));\n",
    );
    assert!(
        interpreted.starts_with("YEV4034: "),
        "the interpreter is the reference, and it stops with YEV4034: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5041: "),
        "the evaluator's stop is YEV5041: {evaluated}"
    );
    let sentence = |line: &str| line.split_once(": ").map(|(_, rest)| rest.to_string());
    assert_eq!(
        sentence(&evaluated),
        sentence(&interpreted),
        "the two layers say the same thing about the same fault"
    );
}

/// A read that fails names the file, the way the interpreter names it.
///
/// The evaluator said "cannot read a file: ..." where the interpreter said "cannot read `/tmp`:
/// ...": the same fault, described twice, and one of the descriptions left out the only thing a
/// person needs to find it. A directory is a file that opens and cannot be read, which is how a read
/// fault is reached from a program without a fault injected under it.
#[test]
fn a_read_that_fails_names_the_file_both_ways() {
    let (interpreted, evaluated) = stops_both_ways(
        "let handle = open(\"/tmp\");\nlet text = read_text(handle);\nprint(text_length(text));\n",
    );
    assert!(
        interpreted.starts_with("YEV4037: cannot read `/tmp`: "),
        "the interpreter is the reference, and it names the file: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5042: cannot read `/tmp`: "),
        "the evaluator names the file under its own code: {evaluated}"
    );
    let sentence = |line: &str| line.split_once(": ").map(|(_, rest)| rest.to_string());
    assert_eq!(
        sentence(&evaluated),
        sentence(&interpreted),
        "the two layers say the same thing about the same fault"
    );
}

/// A write that fails names the file too, and says "cannot write to" as the interpreter does.
///
/// `/dev/full` is a device that accepts a create and refuses the bytes, which is how a write fault is
/// reached from a program without a fault injected under it.
#[test]
fn a_write_that_fails_names_the_file_both_ways() {
    let (interpreted, evaluated) = stops_both_ways(
        "let handle = create(\"/dev/full\");\nwrite_text(handle, \"hello\");\nprint(1);\n",
    );
    assert!(
        interpreted.starts_with("YEV4035: cannot write to `/dev/full`: "),
        "the interpreter is the reference, and it names the file: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5043: cannot write to `/dev/full`: "),
        "the evaluator names the file under its own code: {evaluated}"
    );
    let sentence = |line: &str| line.split_once(": ").map(|(_, rest)| rest.to_string());
    assert_eq!(
        sentence(&evaluated),
        sentence(&interpreted),
        "the two layers say the same thing about the same fault"
    );
}

#[test]
fn a_match_over_cases_that_carry_nothing_is_the_same_both_ways() {
    agree(
        "enum Flag { Off, On }\nlet f = On;\nmatch (f) { when On { print(1); } when Off { print(0); } }",
        "1\n",
    );
    agree(
        "enum Flag { Off, On }\nlet f = Off;\nmatch (f) { when On { print(1); } when Off { print(0); } }",
        "0\n",
    );
    agree(
        "enum Flag { Off, On }\nlet f = Off;\nmatch (f) { when On { } when Off { print(2); } }\nprint(3);",
        "2\n3\n",
    );
}

#[test]
fn a_match_reads_a_case_field_the_same_both_ways() {
    agree(
        "enum Opt { None, Some(value: Int64) }\nlet o = Some(7);\nmatch (o) { when Some(v) { print(v); } when None { print(0); } }",
        "7\n",
    );
    agree(
        "enum Opt { None, Some(value: Int64) }\nlet o = None;\nmatch (o) { when Some(v) { print(v); } when None { print(0); } }",
        "0\n",
    );
    agree(
        "enum Opt { None, Some(value: Int64) }\nlet o = Some(7);\nmatch (o) { when Some(v) { print(v + 1); } when None { print(0); } }",
        "8\n",
    );
    agree(
        "enum Pair { Both(left: Int64, right: Int64), Neither }\nlet p = Both(2, 5);\nmatch (p) { when Both(a, b) { print(a + b); } when Neither { print(0); } }",
        "7\n",
    );
    agree(
        "enum Pair { Both(left: Int64, right: Int64), Neither }\nlet p = Both(2, 5);\nmatch (p) { when Both(a, _) { print(a); } when Neither { print(0); } }",
        "2\n",
    );
}

#[test]
fn a_match_in_a_function_that_returns_from_every_arm_is_the_same_both_ways() {
    agree(
        "enum Opt { None, Some(value: Int64) }\nfn unwrap(o: Opt) -> Int64 { match (o) { when Some(v) { return v; } when None { return 0; } } }\nprint(unwrap(Some(5)), unwrap(None));",
        "5 0\n",
    );
}

#[test]
fn a_guard_on_an_arm_is_the_same_both_ways() {
    agree(
        "enum Opt { None, Some(value: Int64) }\nfn sign(o: Opt) -> Int64 { match (o) { when Some(v) if (0 < v) { return 1; } when Some(v) if (v < 0) { return -1; } when Some(v) { return 0; } when None { return 0; } } }\nprint(sign(Some(4)), sign(Some(-4)), sign(Some(0)), sign(None));",
        "1 -1 0 0\n",
    );
}

#[test]
fn a_match_inside_a_loop_is_the_same_both_ways() {
    agree(
        "enum Step { Stop, Go }\nlet s = Go;\nvar n = 0;\nwhile (n < 3) { match (s) { when Go { n = n + 1; } when Stop { n = n + 10; } } }\nprint(n);",
        "3\n",
    );
    agree(
        "enum Step { Stop, Go }\nlet s = Stop;\nvar n = 0;\nwhile (n < 3) { match (s) { when Go { n = n + 1; } when Stop { n = n + 10; } } }\nprint(n);",
        "10\n",
    );
}

#[test]
fn an_arm_that_binds_a_name_does_not_change_what_the_name_held() {
    agree(
        "enum Opt { None, Some(value: Int64) }\nlet v = 9;\nlet o = Some(1);\nmatch (o) { when Some(v) { print(v); } when None { } }\nprint(v);",
        "1\n9\n",
    );
}

#[test]
fn a_value_no_arm_matches_stops_both_ways() {
    // The checker covers every case of an enum, so the only `match` that can reach its end is one
    // over another type whose arms are all guarded: the interpreter stops there, and the lowered
    // module stops at the trap rather than continuing with a value the program never chose.
    let (interpreted, evaluated) =
        stops_both_ways("let n = -1;\nmatch (n) { when m if (0 < m) { print(m); } }");
    assert!(
        interpreted.starts_with("YEV4021: "),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        interpreted.contains("no arm of this `match` matched the value"),
        "{interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5019: "),
        "the module stops: {evaluated}"
    );
    assert!(
        evaluated.contains("no arm of this `match` matched the value"),
        "{evaluated}"
    );
}

#[test]
fn a_match_that_leaves_a_case_out_is_refused_before_the_lowering() {
    let source = Source::new(
        "case.yev",
        "enum Opt { None, Some(value: Int64) }\nlet o = None;\nmatch (o) { when Some(v) { print(v); } }",
    );
    let error = yev::compile(&source).expect_err("the checker refuses it");
    assert_eq!(error.code, "YEV3039");
}

#[test]
fn a_loop_that_leaves_by_break_is_the_same_both_ways() {
    agree(
        "var n = 0;\nloop { n = n + 1; if (3 == n) { break; } }\nprint(n);",
        "3\n",
    );
    agree(
        "var n = 0;\nvar total = 0;\nloop { n = n + 1; if (5 < n) { break; } if (1 == n) { continue; } total = total + n; }\nprint(total, n);",
        "14 6\n",
    );
    agree(
        "var n = 0;\nvar a = 0;\nvar b = 0;\nloop { n = n + 1; if (2 < n) { break; } a = a + n; b = b + 10; }\nprint(a, b);",
        "3 20\n",
    );
}

#[test]
fn a_loop_inside_a_while_is_the_same_both_ways() {
    agree(
        "var i = 0;\nvar total = 0;\nwhile (i < 3) { i = i + 1; var j = 0; loop { j = j + 1; if (2 < j) { break; } total = total + 1; } }\nprint(total, i);",
        "6 3\n",
    );
}

#[test]
fn a_loop_whose_body_returns_is_the_same_both_ways() {
    agree(
        "fn first_over(n: Int64) -> Int64 { var i = 0; loop { i = i + 1; if (n < i * i) { return i; } } }\nprint(first_over(10));",
        "4\n",
    );
}

#[test]
fn a_defer_runs_when_its_scope_exits_the_same_both_ways() {
    agree("{ defer { print(1); } print(2); }\nprint(3);", "2\n1\n3\n");
    agree("defer { print(1); }\nprint(2);", "2\n1\n");
    agree(
        "{ defer { print(1); } defer { print(2); } }\nprint(3);",
        "2\n1\n3\n",
    );
}

#[test]
fn a_defer_runs_when_the_function_returns_the_same_both_ways() {
    agree(
        "fn f() -> Int64 { defer { print(1); } return 2; }\nprint(f());",
        "1\n2\n",
    );
    agree(
        "fn f() -> Int64 { defer { print(1); } defer { print(2); } return 3; }\nprint(f());",
        "2\n1\n3\n",
    );
    agree(
        "fn f() -> Int64 { { defer { print(1); } print(2); } return 3; }\nprint(f());",
        "2\n1\n3\n",
    );
}

#[test]
fn a_defer_reads_the_value_the_name_has_when_the_scope_exits() {
    agree("var n = 0;\n{ defer { print(n); } n = 5; }", "5\n");
    agree(
        "var n = 0;\n{ defer { n = n + 1; } n = 5; }\nprint(n);",
        "6\n",
    );
}

#[test]
fn a_defer_in_a_loop_body_runs_at_the_end_of_each_iteration() {
    agree(
        "var n = 0;\nwhile (n < 2) { defer { print(n); } n = n + 1; }\nprint(9);",
        "1\n2\n9\n",
    );
    agree(
        "var n = 0;\nloop { defer { print(n); } n = n + 1; if (1 < n) { break; } }\nprint(9);",
        "1\n2\n9\n",
    );
}

#[test]
fn a_defer_that_leaves_its_own_block_is_refused_rather_than_run_in_the_wrong_order() {
    let source = Source::new(
        "case.yev",
        "fn f() { { defer { return; } print(1); } }\nf();",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let error = yev::lower::lower(compiled.program(), compiled.source())
        .expect_err("the lowering refuses it");
    assert_eq!(error.code, "YEV5016");
}

#[test]
fn a_fallback_on_a_binding_the_lowering_types_now_lowers_and_runs() {
    // This program used to stop at the lowering with `YEV5016`, and the refusal named the binding
    // whose type the source does not write: `read_bytes` answers an optional, the source writes no
    // type for it, and the lowering had no type to read. It types `read_bytes` now, so the program
    // lowers - and the arm that named that refusal went with it, because no program reached it any
    // more. The program prints the fallback's value, which is what the optional is not there for.
    let source = Source::new(
        "case.yev",
        "let b = read_bytes(\"/nowhere\");\nprint(len(b ?? [0]));",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower::lower(compiled.program(), compiled.source())
        .expect("the lowering reaches a module");
    let mut out: Vec<u8> = Vec::new();
    yev::yir_eval::run(&module, "main", &[], None, &mut out).expect("the module runs");
    assert_eq!(String::from_utf8_lossy(&out), "1\n");
}

#[test]
fn the_arithmetic_the_language_has_is_the_same_both_ways() {
    agree("print(7 % 4, -7 % 4);", "3 -3\n");
    agree(
        "print(2.5 + 1.5, 2.5 - 1.5, 2.5 * 2.0, 5.0 / 2.0);",
        "4 1 5 2.5\n",
    );
    agree("print(\"ab\" + \"cd\");", "abcd\n");
    agree("print(1.5 + 2.25);", "3.75\n");
}

#[test]
fn the_comparisons_the_language_has_are_the_same_both_ways() {
    agree("print(1 != 2, 1 != 1);", "true false\n");
    agree(
        "print(1 <= 1, 2 <= 1, 2 >= 1, 1 >= 2);",
        "true false true false\n",
    );
    agree(
        "print(1.5 < 2.5, 2.5 <= 2.5, 3.5 > 3.5, 3.5 >= 3.5);",
        "true true false true\n",
    );
    agree(
        "print(\"a\" == \"a\", \"a\" != \"b\", true == true);",
        "true true true\n",
    );
}

#[test]
fn an_operation_mixes_no_types_by_itself() {
    // The checker is where a mixed operation is refused, with the conversion a program writes
    // instead, so nothing reaches the lowering that would need an instruction taking two types.
    let source = Source::new("case.yev", "print(1 + 1.0);");
    let error = yev::compile(&source).expect_err("the checker refuses it");
    assert_eq!(error.code, "YEV3016");
}

#[test]
fn an_integer_outside_int64_stops_both_ways() {
    // A whole number is Int64, so a sum that does not fit stops the run: the interpreter computes in
    // 128 bits to see it. The numbers differ because a code's range names the phase that raises it;
    // the sentence is the same one, which is what makes the interpreter a reference for the module.
    let (interpreted, evaluated) = stops_both_ways("print(9223372036854775807 + 1);");
    let sentence = "a run computes an integer outside the range Int64 has";
    assert!(
        interpreted.starts_with("YEV4078: "),
        "the interpreter stops: {interpreted}"
    );
    assert!(interpreted.ends_with(sentence), "{interpreted}");
    assert!(
        evaluated.starts_with("YEV5020: "),
        "the module stops: {evaluated}"
    );
    assert!(evaluated.ends_with(sentence), "{evaluated}");
}

#[test]
fn a_binding_of_a_type_yir_cannot_carry_is_refused_at_the_binding() {
    // YIR's integer is Int64. A narrower binding lowered as an Int64 would answer a number the
    // interpreter refuses, and a wider one would make an Int64 sum a fault that is not true of the
    // program, so the binding is refused where it is written.
    for declaration in [
        "let b: Int8 = 100;\nprint(b + b);",
        "let c: UInt8 = 200;\nprint(c + c);",
        "let a: Int128 = 9223372036854775807;\nprint(a + 1);",
    ] {
        let source = Source::new("case.yev", declaration);
        let compiled = yev::compile(&source).expect("the checker accepts it");
        let error = yev::lower::lower(compiled.program(), compiled.source())
            .expect_err("the lowering refuses it");
        assert_eq!(error.code, "YEV5016", "{declaration}");
        assert!(
            error.message.contains("a binding of type"),
            "{}",
            error.message
        );
    }
    // The message quotes the type as it was written, `?` and all.
    let source = Source::new("case.yev", "let b: ?Int8 = none;\nprint(1);");
    let compiled = yev::compile(&source).expect("the checker accepts it");
    let error = yev::lower::lower(compiled.program(), compiled.source())
        .expect_err("the lowering refuses it");
    assert_eq!(error.code, "YEV5016");
    assert!(
        error.message.contains("a binding of type `?Int8`"),
        "{}",
        error.message
    );
    // The same program with a type YIR carries is lowered, and the two paths agree.
    agree("let b: Int64 = 100;\nprint(b + b);", "200\n");
    agree("let f: Float64 = 2.5;\nprint(f + f);", "5\n");
}

#[test]
fn a_not_and_the_boolean_operators_are_the_same_both_ways() {
    agree("print(!true, !false);", "false true\n");
    agree(
        "print(true && false, true || false, false || true);",
        "false true true\n",
    );
    agree(
        "fn both(a: Bool, b: Bool) -> Bool { return a && b; }\nprint(both(true, true), both(true, false));",
        "true false\n",
    );
    agree(
        "fn either(a: Bool, b: Bool) -> Bool { return a || b; }\nprint(either(false, false), either(false, true));",
        "false true\n",
    );
}

#[test]
fn a_boolean_operator_reads_the_right_side_only_when_it_has_to() {
    // `1 / 0` stops a run, so a program that prints here is a program where the right side was not
    // read: the interpreter short-circuits, and the lowered module branches the same way.
    agree(
        "if (false && (1 / 0 == 1)) { print(1); } else { print(2); }",
        "2\n",
    );
    agree(
        "if (true || (1 / 0 == 1)) { print(3); } else { print(4); }",
        "3\n",
    );
    agree(
        "var n = 0;\nif (true && (0 < 1)) { n = 1; }\nif (false || (1 < 0)) { n = n + 10; }\nprint(n);",
        "1\n",
    );
}

#[test]
fn a_condition_that_is_a_chain_is_the_same_both_ways_in_a_while() {
    // A `&&` or a `||` in a condition opens blocks of its own, so the loop's exit is entered from
    // the block that actually branches rather than from the header. A lowering that assumed the
    // condition was one block produced a module the validator refused.
    agree(
        "var i = 0;\nwhile (i < 3 && i != 2) { i = i + 1; }\nprint(i);",
        "2\n",
    );
    agree(
        "var i = 0;\nwhile (i == 5 || i < 3) { i = i + 1; }\nprint(i);",
        "3\n",
    );
    agree(
        "var a = 0;\nvar b = 0;\nwhile (a < 2 && b < 2) { a = a + 1; b = b + 1; }\nprint(a, b);",
        "2 2\n",
    );
    // A `break` out of a loop whose condition is a chain still carries the values out through the
    // block it jumps from.
    agree(
        "var i = 0;\nwhile (i < 3 && i != 2) { if (i == 1) { break; } i = i + 1; }\nprint(i);",
        "1\n",
    );
}

#[test]
fn a_numeric_conversion_is_the_same_both_ways() {
    agree("print(1 as Float64, 2.5 as Float64);", "1 2.5\n");
    agree("print(2.5 as Float64);", "2.5\n");
    agree("print(2.7 as Int64, (0.0 - 2.7) as Int64);", "2 -2\n");
    agree("print(0 as Float64);", "0\n");
    agree(
        "let n: Int64 = 7;\nprint(n as Float64, (n as Float64) * 2.0);",
        "7 14\n",
    );
}

#[test]
fn a_condition_chain_reads_its_right_side_only_when_it_has_to_in_a_while() {
    // `3 < i` is false at the start, so the right side is never read: a module that evaluated both
    // sides would divide by zero and stop.
    agree(
        "var i = 0;\nwhile (3 < i && (1 / 0 == 1)) { i = i + 1; }\nprint(i);",
        "0\n",
    );
    agree(
        "var i = 0;\nwhile (i < 3 || (1 / 0 == 1)) { i = i + 1; if (i == 3) { break; } }\nprint(i);",
        "3\n",
    );
}

#[test]
fn a_condition_chain_in_a_while_inside_a_while_is_the_same_both_ways() {
    agree(
        "var i = 0;\nvar total = 0;\nwhile (i < 2) { var j = 0; while (j < 2 && j != 1) { j = j + 1; total = total + 1; } i = i + 1; }\nprint(total, i);",
        "2 2\n",
    );
    agree(
        "var i = 0;\nvar n = 0;\nwhile ((i < 2 || n < 1) && i < 4) { i = i + 1; n = n + 1; }\nprint(i, n);",
        "2 2\n",
    );
}

#[test]
fn a_conversion_the_type_cannot_hold_stops_both_ways() {
    // A float that truncates outside Int64 is refused by the interpreter and by the module, with
    // the one sentence: the numbers differ because a code's range names its phase.
    let (interpreted, evaluated) = stops_both_ways("print(1.0e300 as Int64);");
    assert!(
        interpreted.starts_with("YEV4017: "),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5021: "),
        "the module stops: {evaluated}"
    );
    for answer in [&interpreted, &evaluated] {
        assert!(
            answer.contains("is outside the range of `Int64`, which holds -9223372036854775808 to 9223372036854775807"),
            "{answer}"
        );
    }
}

#[test]
fn a_conversion_yir_does_not_carry_is_refused_at_the_conversion() {
    let source = Source::new("case.yev", "print(1 as Int8);");
    let compiled = yev::compile(&source).expect("the checker accepts it");
    let error = yev::lower::lower(compiled.program(), compiled.source())
        .expect_err("the lowering refuses it");
    assert_eq!(error.code, "YEV5016");
    assert!(
        error.message.contains("a conversion to `Int8`"),
        "{}",
        error.message
    );
}

#[test]
fn an_optional_is_the_same_both_ways() {
    agree(
        "let a: ?Int64 = none;\nlet b: ?Int64 = some(5);\nprint(b ?? 0, a ?? 0);",
        "5 0\n",
    );
    agree("let b: ?Int64 = some(5);\nprint(b ?? 7);", "5\n");
    agree("let a: ?Int64 = none;\nprint(a ?? 7);", "7\n");
    agree(
        "fn pick(maybe: ?Int64) -> Int64 { return maybe ?? 9; }\nprint(pick(some(3)), pick(none));",
        "3 9\n",
    );
    agree(
        "let t: ?String = some(\"hi\");\nlet f: ?String = none;\nprint(t ?? \"-\", f ?? \"-\");",
        "hi -\n",
    );
}

#[test]
fn the_fallback_reads_the_right_side_only_when_it_has_to() {
    // `1 / 0` stops a run, so a program that prints here is one where the fallback was not read.
    agree("let b: ?Int64 = some(5);\nprint(b ?? (1 / 0));", "5\n");
    agree("let a: ?Int64 = none;\nprint(a ?? 8);", "8\n");
}

#[test]
fn a_none_a_return_or_an_assignment_writes_is_the_same_both_ways() {
    // The place a `none` is written gives it its type: a return in a function whose result is an
    // optional, and an assignment to a binding of one.
    agree(
        "fn f(n: Int64) -> ?Int64 { if (0 < n) { return some(n); } return none; }\nprint(f(4) ?? 0, f(0) ?? 0);",
        "4 0\n",
    );
    agree("var b: ?Int64 = some(1);\nb = none;\nprint(b ?? 8);", "8\n");
    agree("var b: ?Int64 = none;\nb = some(2);\nprint(b ?? 8);", "2\n");
}

#[test]
fn an_optional_in_a_condition_a_guard_and_a_loop_is_the_same_both_ways() {
    agree(
        "let a: ?Int64 = some(3);\nvar i = 0;\nwhile (i < (a ?? 0)) { i = i + 1; }\nprint(i);",
        "3\n",
    );
    agree(
        "let a: ?Int64 = none;\nvar i = 0;\nwhile (i < (a ?? 2)) { i = i + 1; }\nprint(i);",
        "2\n",
    );
    agree(
        "let a: ?Int64 = some(2);\nvar n = 0;\nmatch (a) { when v if (0 < (v ?? 0)) { n = 1; } when v { n = 2; } }\nprint(n);",
        "1\n",
    );
    agree(
        "let a: ?Int64 = some(1);\nvar total = 0;\nloop { total = total + (a ?? 0); if (2 < total) { break; } }\nprint(total);",
        "3\n",
    );
}

#[test]
fn a_tuple_is_the_same_both_ways() {
    agree("let t = (1, true);\nprint(t.0, t.1);", "1 true\n");
    agree("let t = (1, 2, 3);\nprint(t.2, t.0);", "3 1\n");
    agree("let t = (\"a\", 2.5);\nprint(t.0, t.1);", "a 2.5\n");
    agree(
        "fn pair(a: Int64) -> (Int64, Int64) { return (a, a + 1); }\nlet t = pair(4);\nprint(t.0, t.1);",
        "4 5\n",
    );
    agree(
        "let t: (Int64, Bool) = (7, false);\nprint(t.0, t.1);",
        "7 false\n",
    );
    agree(
        "let inner = (1, 2);\nlet outer = (inner, 3);\nprint(outer.0.1, outer.1);",
        "2 3\n",
    );
}

#[test]
fn a_list_is_the_same_both_ways() {
    agree(
        "let xs = [1, 2, 3];\nprint(xs[0], xs[1], xs[2]);",
        "1 2 3\n",
    );
    agree("let xs = [\"a\", \"b\"];\nprint(xs[1]);", "b\n");
    agree(
        "let xs = [1, 2, 3];\nvar i = 0;\nvar total = 0;\nwhile (i < 3) { total = total + xs[i]; i = i + 1; }\nprint(total);",
        "6\n",
    );
    agree(
        "fn first(xs: List<Int64>) -> Int64 { return xs[0]; }\nprint(first([9, 8]));",
        "9\n",
    );
    // A list of no values says what it holds in the place it is written in, and `push` answers a
    // new list rather than changing the one it was given.
    agree(
        "let xs: List<Int64> = [];\nprint(len(xs));\nlet ys = push(xs, 7);\nprint(len(xs), len(ys), ys[0]);",
        "0\n0 1 7\n",
    );
    agree("print(len([1, 2, 3]));", "3\n");
}

#[test]
fn a_function_value_is_the_same_both_ways() {
    // A function the module declares, named as a value, is a value of its own type: stored, passed
    // and called through whatever holds it (part 08 §8.5).
    agree(
        "fn add(a: Int64, b: Int64) -> Int64 { return a + b; }\nlet g = add;\nprint(g(1, 2), add(3, 4));",
        "3 7\n",
    );
    agree(
        "fn double(x: Int64) -> Int64 { return x * 2; }\nfn apply(f: (Int64) -> Int64, x: Int64) -> Int64 { return f(x); }\nprint(apply(double, 4));",
        "8\n",
    );
    agree(
        "fn inc(x: Int64) -> Int64 { return x + 1; }\nvar total = 0;\nlet f = inc;\nfor (i in range(0, 3)) { total = total + f(i); }\nprint(total);",
        "6\n",
    );
    agree(
        "fn greet() -> String { return \"hi\"; }\nlet g = greet;\nprint(g());",
        "hi\n",
    );
}

#[test]
fn an_optional_of_a_function_type_is_the_same_both_ways() {
    // `?((A) -> R)` groups the function type rather than making a tuple of one, and `??` on it
    // answers a function value a call can go through.
    agree(
        "fn inc(x: Int64) -> Int64 { return x + 1; }\nlet f: ?((Int64) -> Int64) = some(inc);\nlet g = f ?? inc;\nprint(g(2));",
        "3\n",
    );
}

#[test]
fn an_anonymous_function_is_lifted_into_a_function_of_the_module() {
    // A lambda is not refused any more: it becomes a function of the module, and the value it is
    // written as carries that function's name and the copies it captured (part 16 §16.2).
    let source = Source::new(
        "case.yev",
        "var n = 4;\nlet f = fn (x: Int64) -> Int64 { return x + n; };\nprint(f(2));",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module =
        yev::lower::lower(compiled.program(), compiled.source()).expect("the program lowers");
    let lifted: Vec<&yev::yir::Function> = module
        .functions
        .iter()
        .filter(|function| function.name.starts_with("$lambda"))
        .collect();
    assert_eq!(lifted.len(), 1, "one lambda, one function");
    // The copy of `n` is the function's first parameter, and the lambda's own parameter is the
    // second: the captures come first (part 16 §16.2).
    assert_eq!(
        lifted[0].params,
        vec![yev::yir::Type::I64, yev::yir::Type::I64]
    );
    let main = module
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("the module has main");
    let carries = main
        .blocks
        .iter()
        .flat_map(|block| block.insts.iter())
        .any(|inst| {
            matches!(inst, yev::yir::Inst::Closure { name, captures, .. }
            if name == &lifted[0].name && captures.len() == 1)
        });
    assert!(carries, "main builds the closure with the one copy it took");
    let mut evaluated = Vec::new();
    yev::run_module(&module, &source, &mut evaluated).expect("the module runs");
    assert_eq!(String::from_utf8(evaluated).unwrap(), "6\n");
}

#[test]
fn a_set_is_the_same_both_ways() {
    // A bracket literal written where a set is wanted is a set: a value written twice is kept once,
    // in the position it was first written.
    agree(
        "let s: Set<Int64> = [1, 2, 2];\nprint(len(s), has(s, 2), has(s, 9));",
        "2 true false\n",
    );
    agree(
        "let s: Set<Int64> = [3, 1, 2];\nfor (v in s) { print(v); }",
        "3\n1\n2\n",
    );
    // Equality is by content, so two sets with the same values are equal whatever order they were
    // written in.
    agree(
        "let a: Set<Int64> = [1, 2];\nlet b: Set<Int64> = [2, 1];\nprint(a == b);",
        "true\n",
    );
    agree(
        "fn size(s: Set<String>) -> Int64 { return len(s); }\nlet s: Set<String> = [\"a\", \"b\"];\nprint(size(s));",
        "2\n",
    );
    agree(
        "let s: Set<Int64> = [1, 2, 3];\nvar total = 0;\nfor (v in s) { total = total + v; }\nprint(total);",
        "6\n",
    );
    // A set of no values, written where a set is wanted.
    agree(
        "let s: Set<Int64> = [];\nprint(len(s), has(s, 1));",
        "0 false\n",
    );
}

#[test]
fn a_map_is_the_same_both_ways() {
    agree(
        "let m = [\"a\": 1, \"b\": 2];\nprint(len(m), get(m, \"a\") ?? 0, has(m, \"b\"), has(m, \"z\"));",
        "2 1 true false\n",
    );
    // `keys` and `values` answer lists in the order the keys were first written, and a key written
    // twice keeps its first position and its last value.
    agree(
        "let m = [\"a\": 1, \"b\": 2];\nprint(keys(m)[0], values(m)[1], len(keys(m)));",
        "a 2 2\n",
    );
    agree(
        "let m = [\"a\": 1, \"a\": 2];\nprint(len(m), get(m, \"a\") ?? 0, keys(m)[0]);",
        "1 2 a\n",
    );
    // Equality is by content, so two maps with the same entries are equal whatever order they were
    // written in, and a map whose value differs is not.
    agree(
        "print([\"a\": 1] == [\"a\": 1], [\"a\": 1, \"b\": 2] == [\"b\": 2, \"a\": 1], [\"a\": 1] == [\"a\": 2]);",
        "true true false\n",
    );
    // A `for` over a map walks its keys, and a map is a value a function takes and answers with.
    agree(
        "let m = [\"a\": 1, \"b\": 2];\nfor (k in m) { print(k); }",
        "a\nb\n",
    );
    agree(
        "fn size(m: Map<String, Int64>) -> Int64 { return len(m); }\nprint(size([\"a\": 1, \"b\": 2]));",
        "2\n",
    );
    agree(
        "var total = 0;\nlet m = [\"a\": 1, \"b\": 2];\nfor (k in m) { total = total + (get(m, k) ?? 0); }\nprint(total);",
        "3\n",
    );
    // A bracket literal of no values written where a map is wanted is a map of no entries, which is
    // how a program that builds one up starts.
    agree(
        "let m: Map<String, Int64> = [];\nprint(len(m), has(m, \"a\"), get(m, \"a\") ?? 7);",
        "0 false 7\n",
    );
    agree(
        "let m: Map<String, Int64> = [];\nfor (k in m) { print(k); }\nprint(5);",
        "5\n",
    );
}

#[test]
fn a_for_over_a_list_is_the_same_both_ways() {
    agree(
        "var total = 0;\nfor (x in [1, 2, 3]) { total = total + x; }\nprint(total);",
        "6\n",
    );
    agree("for (s in [\"a\", \"b\"]) { print(s); }", "a\nb\n");
    agree(
        "let xs: List<Int64> = [];\nfor (x in xs) { print(x); }\nprint(7);",
        "7\n",
    );
    // A `continue` moves the loop on, and a body that rebinds the name the loop was given keeps
    // walking the list it was given, because the loop reads the iterable once.
    agree(
        "for (x in [1, 2, 3, 4]) { if (x == 2) { continue; } print(x); }",
        "1\n3\n4\n",
    );
    agree(
        "var xs = [1, 2, 3];\nfor (x in xs) { print(x); xs = [9]; }",
        "1\n2\n3\n",
    );
    agree(
        "var n = 0;\nfor (a in [1, 2]) { for (b in [10, 20]) { n = n + a * b; } }\nprint(n);",
        "90\n",
    );
    agree(
        "var i = 0;\nfor (x in [1, 2]) { i = i + x; if (i > 2) { break; } }\nprint(i);",
        "3\n",
    );
    // A block the body defers runs at the end of the turn it was written in, once per value.
    agree(
        "for (x in [1, 2]) { defer { print(x); } print(0); }",
        "0\n1\n0\n2\n",
    );
    agree(
        "fn count(xs: List<Int64>) -> Int64 {\n  var n = 0;\n  for (x in xs) { n = n + 1; }\n  return n;\n}\nprint(count([4, 5, 6]));",
        "3\n",
    );
}

#[test]
fn a_for_over_a_range_is_the_same_both_ways() {
    agree("for (i in range(0, 3)) { print(i); }", "0\n1\n2\n");
    // The bounds are exclusive at the top and may count down to nothing, and a negative bound is a
    // number like any other.
    agree("for (i in range(3, 0)) { print(i); }\nprint(9);", "9\n");
    agree("for (i in range(-2, 2)) { print(i); }", "-2\n-1\n0\n1\n");
    agree(
        "var total = 0;\nfor (i in range(0, 5)) { total = total + i; }\nprint(total);",
        "10\n",
    );
    agree(
        "var s = 0;\nfor (i in range(0, 4)) { if (i == 2) { continue; } s = s + i; }\nprint(s);",
        "4\n",
    );
    agree(
        "var n = 0;\nfor (a in range(0, 2)) { for (b in range(0, 3)) { n = n + 1; } }\nprint(n);",
        "6\n",
    );
    // A bound is read once, before the first turn, so a list it measures is the list it measured.
    agree(
        "let xs = [1, 2, 3];\nfor (i in range(0, len(xs))) { print(xs[i]); }",
        "1\n2\n3\n",
    );
    agree(
        "for (i in range(0, 2)) { defer { print(i); } print(0); }",
        "0\n0\n0\n1\n",
    );
}

#[test]
fn a_range_held_as_a_value_is_the_same_both_ways() {
    // A range is a value of its own, so a program holds one in a `let`, takes one as a parameter and
    // passes one to a function, and a loop walks whichever it is given.
    agree(
        "let r = range(0, 3);\nfor (i in r) { print(i); }",
        "0\n1\n2\n",
    );
    agree(
        "fn count(r: Range) -> Int64 { var n = 0; for (x in r) { n = n + 1; } return n; }\nprint(count(range(0, 3)));",
        "3\n",
    );
    // The loop walks the range it was given, so a body that rebinds the name keeps walking the same
    // numbers (part 07 §7.2, YEV-TYPE-24).
    agree(
        "var r = range(0, 3);\nfor (i in r) { print(i); r = range(0, 1); }",
        "0\n1\n2\n",
    );
    agree(
        "fn walk(r: Range) -> Int64 {\n  var t = 0;\n  for (x in r) { t = t + x; }\n  return t;\n}\nlet r = range(1, 4);\nprint(walk(r), walk(range(0, 2)));",
        "6 1\n",
    );
}

#[test]
fn a_position_a_list_does_not_have_stops_both_ways() {
    let (interpreted, evaluated) = stops_both_ways("let xs = [1, 2];\nprint(xs[5]);");
    assert!(
        interpreted.starts_with("YEV4026: "),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5023: "),
        "the module stops: {evaluated}"
    );
    for answer in [&interpreted, &evaluated] {
        assert!(
            answer.contains("this list has 2 values, and this reads position 5"),
            "{answer}"
        );
    }
}

// A lambda is lowered where it is written: it becomes a function of the module whose parameters are
// the copies it captured followed by its own, and the value is that function together with the
// copies (part 08 §8.5, part 16 §16.2).

#[test]
fn an_anonymous_function_is_the_same_both_ways() {
    agree(
        "let f = fn (x: Int64) -> Int64 { return x + 1; };\nprint(f(2));",
        "3\n",
    );
    agree("let say = fn () { print(7); };\nsay();\nsay();", "7\n7\n");
}

#[test]
fn a_named_function_is_a_value_the_same_both_ways() {
    agree(
        "fn add(a: Int64, b: Int64) -> Int64 { return a + b; }\nlet g = add;\nprint(g(1, 2));",
        "3\n",
    );
}

#[test]
fn a_capture_is_a_copy_taken_where_the_lambda_is_written() {
    agree(
        "var n = 1;\nlet f = fn (x: Int64) -> Int64 { return x + n; };\nn = 10;\nprint(f(1));",
        "2\n",
    );
    agree(
        "var a = 1;\nvar b = 2;\nlet f = fn () -> Int64 { return a * 10 + b; };\na = 9;\nb = 9;\nprint(f());",
        "12\n",
    );
}

#[test]
fn a_lambda_passed_to_a_function_is_called_through_its_value() {
    agree(
        "fn apply(f: (Int64) -> Int64, x: Int64) -> Int64 { return f(x); }\nprint(apply(fn (v: Int64) -> Int64 { return v * 2; }, 4));",
        "8\n",
    );
}

#[test]
fn a_lambda_in_a_list_is_called_through_its_element() {
    agree(
        "let fs = [fn (x: Int64) -> Int64 { return x; }, fn (x: Int64) -> Int64 { return x + 1; }];\nprint(fs[0](3), fs[1](3));",
        "3 4\n",
    );
}

#[test]
fn a_lambda_inside_a_lambda_captures_from_the_lambda_that_wrote_it() {
    agree(
        "let outer = fn (x: Int64) -> Int64 {\n  let inner = fn (y: Int64) -> Int64 { return x + y; };\n  return inner(10);\n};\nprint(outer(5));",
        "15\n",
    );
}

#[test]
fn a_lambda_called_in_a_loop_is_the_same_both_ways() {
    agree(
        "let twice = fn (x: Int64) -> Int64 { return x * 2; };\nfor (i in range(0, 3)) {\n  print(twice(i));\n}",
        "0\n2\n4\n",
    );
    agree(
        "var total = 0;\nlet add = fn (x: Int64) -> Int64 { return x + 1; };\nvar i = 0;\nwhile (i < 3) {\n  total = total + add(i);\n  i = i + 1;\n}\nprint(total);",
        "6\n",
    );
}

#[test]
fn a_lambda_that_captures_nothing_ignores_what_is_in_scope() {
    agree(
        "fn f(n: Int64) -> Int64 {\n  let g = fn () -> Int64 { return 7; };\n  return g();\n}\nprint(f(1));",
        "7\n",
    );
}

#[test]
fn a_lambda_in_a_struct_field_is_the_same_both_ways() {
    agree(
        "struct Holder { f: (Int64) -> Int64 }\nlet h = Holder(fn (x: Int64) -> Int64 { return x + 3; });\nprint(h.f(4));",
        "7\n",
    );
}

#[test]
fn a_lambda_that_captures_a_struct_reads_the_copy() {
    agree(
        "struct Point { x: Int64, y: Int64 }\nlet p = Point(3, 4);\nlet sum = fn () -> Int64 { return p.x + p.y; };\nprint(sum());",
        "7\n",
    );
}

#[test]
fn a_lambda_that_takes_a_function_value_is_the_same_both_ways() {
    agree(
        "let apply = fn (f: (Int64) -> Int64, x: Int64) -> Int64 { return f(x); };\nprint(apply(fn (v: Int64) -> Int64 { return v + 1; }, 4));",
        "5\n",
    );
}

#[test]
fn a_lambda_inside_a_function_captures_that_function_s_parameters() {
    agree(
        "fn scaled(x: Int64) -> Int64 {\n  let byTen = fn () -> Int64 { return x * 10; };\n  return byTen();\n}\nprint(scaled(4));",
        "40\n",
    );
}

#[test]
fn a_lambda_that_is_never_called_still_lowers() {
    agree(
        "let unused = fn (x: Int64) -> Int64 { return x + 1; };\nprint(1);",
        "1\n",
    );
}

#[test]
fn a_lambda_returning_unit_is_the_same_both_ways() {
    agree(
        "let show = fn (x: Int64) { if (x > 0) { print(x); return; } print(0 - x); };\nshow(3);\nshow(0 - 3);",
        "3\n3\n",
    );
}

#[test]
fn a_lambda_captured_beside_a_mutable_name_keeps_the_value_it_saw() {
    agree(
        "var i = 0;\nlet seen = fn () -> Int64 { return i; };\ni = 1;\ni = 2;\nprint(seen(), i);",
        "0 2\n",
    );
}

#[test]
fn a_prefix_minus_on_a_float_is_the_same_both_ways() {
    agree("print(-0.5);", "-0.5\n");
    agree("print(-0.0);", "0\n");
    agree("let x = 2.5;\nprint(-x);", "-2.5\n");
    agree("print(1.5 - -2.5);", "4\n");
    agree("print(-(2.5 + 0.5));", "-3\n");
}

#[test]
fn a_subsequence_is_the_same_both_ways() {
    agree(
        "let xs = [10, 20, 30, 40];\nprint(len(subsequence(xs, 1, 3)), subsequence(xs, 1, 3)[0], subsequence(xs, 1, 3)[1]);",
        "2 20 30\n",
    );
    agree(
        "let xs = [10, 20, 30, 40];\nprint(len(subsequence(xs, 2, 2)));",
        "0\n",
    );
    agree(
        "let xs = [10, 20, 30, 40];\nprint(len(subsequence(xs, 0, 4)));",
        "4\n",
    );
    // The copy is a list of its own, so a program that reads the original afterwards reads it whole.
    agree(
        "let xs = [1, 2, 3];\nlet head = subsequence(xs, 0, 2);\nprint(len(head), len(xs));",
        "2 3\n",
    );
}

#[test]
fn a_subsequence_outside_the_list_stops_both_ways() {
    let (interpreted, evaluated) =
        stops_both_ways("let xs = [10, 20];\nprint(len(subsequence(xs, 0, 3)));");
    assert!(
        interpreted.starts_with("YEV4032: "),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5024: "),
        "the module stops: {evaluated}"
    );
    for answer in [&interpreted, &evaluated] {
        assert!(
            answer.contains(
                "`subsequence` copies a range inside 0 to 2, and this call asked for 0 to 3"
            ),
            "{answer}"
        );
    }
}

#[test]
fn a_float_that_leaves_its_range_stops_both_ways() {
    let (interpreted, evaluated) = stops_both_ways("print(1.0e308 * 10.0);");
    assert!(
        interpreted.starts_with("YEV4017: "),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5026: "),
        "the module stops: {evaluated}"
    );
    for answer in [&interpreted, &evaluated] {
        assert!(
            answer.contains("the value `inf` is outside the range of `Float64`"),
            "{answer}"
        );
    }
}

#[test]
fn a_conversion_of_a_constant_is_the_same_both_ways_and_folds() {
    // The fold's conversion arm, measured on a program that reaches a module: `x as Float64` where
    // `x` is a `let` of a constant lowers to a `Convert` whose operand is a constant.
    agree("let x: Int64 = 2;\nprint(x as Float64);", "2\n");
    let source = Source::new("case.yev", "let x: Int64 = 2;\nprint(x as Float64);");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let plain = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let optimised = yev::lower_optimised(&compiled).expect("it lowers");
    let converts = |module: &yev::yir::Module| {
        module
            .functions
            .iter()
            .flat_map(|function| &function.blocks)
            .flat_map(|block| &block.insts)
            .filter(|inst| matches!(inst, yev::yir::Inst::Convert { .. }))
            .count()
    };
    assert_eq!(converts(&plain), 1, "the conversion is an instruction");
    assert_eq!(converts(&optimised), 0, "and the fold takes it away");
}

#[test]
fn a_recursion_the_language_allows_answers_in_a_debug_build() {
    // Depth 150 is inside the 200 the language documents, so it answers: the interpreter runs on a
    // thread with the stack the compiler gives it, which is what keeps a legal program from taking
    // the process down in a debug build (part 08 §8.5).
    agree(
        "fn down(n: Int64) -> Int64 {\n  if (n == 0) { return 0; }\n  return down(n - 1);\n}\nprint(down(150));",
        "0\n",
    );
}

#[test]
fn a_panic_reports_where_it_happened_the_same_both_ways() {
    // The module names the calls in progress and the line each call is written on, as the
    // interpreter does: the report is the language's, not the layer's (part 12 §12.8).
    let program = "fn inner(n: Int64) -> Int64 {\n  if (n > 3) {\n    panic(\"the count is too large\");\n  }\n  return n;\n}\nfn outer(n: Int64) -> Int64 {\n  return inner(n);\n}\nprint(outer(5));";
    let (interpreted, evaluated) = stops_both_ways(program);
    assert!(
        interpreted.starts_with(
            "YEV4043: panic: the count is too large (at `inner`, line 8) (at `outer`, line 10)"
        ),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with(
            "YEV5027: panic: the count is too large (at `inner`, line 8) (at `outer`, line 10)"
        ),
        "the module stops: {evaluated}"
    );
}

#[test]
fn a_panic_inside_an_anonymous_function_reports_the_same_frame_both_ways() {
    // A call through a value is a call in progress, and the name in the report is the one the
    // author wrote: the lift gave the body a name of its own, and a report that used it would
    // name a function the program does not have (part 08 §8.5, part 12 §12.8).
    let program = "let f = fn () {\n  panic(\"inside\");\n};\nf();";
    let (interpreted, evaluated) = stops_both_ways(program);
    assert!(
        interpreted.starts_with("YEV4043: panic: inside (at `an anonymous function`, line 4)"),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5027: panic: inside (at `an anonymous function`, line 4)"),
        "the module stops: {evaluated}"
    );
}

#[test]
fn a_panic_inside_an_anonymous_function_passed_to_a_function_names_both_frames() {
    // The frame of the call through the value, and then the frame of the call that passed it:
    // innermost first, which is the order the interpreter reports (part 12 §12.8).
    let program = "fn apply(g: () -> Unit) {\n  g();\n}\nlet f = fn () {\n  panic(\"inside\");\n};\napply(f);";
    let (interpreted, evaluated) = stops_both_ways(program);
    let expected = "panic: inside (at `an anonymous function`, line 2) (at `apply`, line 7)";
    assert!(
        interpreted.starts_with(&format!("YEV4043: {expected}")),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with(&format!("YEV5027: {expected}")),
        "the module stops: {evaluated}"
    );
}

#[test]
fn a_statement_after_a_match_that_ends_is_lowered_and_never_runs() {
    // The statement cannot run, and the module says what the interpreter says rather than
    // refusing a program the language accepts (part 12 §12.8).
    let program = "let n = 3;\nmatch (n) { when _ { panic(\"stop\"); } }\nprint(\"after\");";
    let (interpreted, evaluated) = stops_both_ways(program);
    assert!(
        interpreted.starts_with("YEV4043: panic: stop"),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5027: panic: stop"),
        "the module stops: {evaluated}"
    );
}

#[test]
fn a_named_function_passed_as_a_value_is_named_in_the_report_both_ways() {
    // The value wraps a function the program wrote, so the frame names that function and not the
    // lift: three calls deep, innermost first (part 12 §12.8).
    let program = "fn top(n: Int64) -> Int64 {\n  panic(\"at the top\");\n}\nfn middle(g: (Int64) -> Int64) -> Int64 {\n  return g(1);\n}\nfn outer(g: (Int64) -> Int64) -> Int64 {\n  return middle(g);\n}\nouter(top);";
    let (interpreted, evaluated) = stops_both_ways(program);
    let expected =
        "panic: at the top (at `top`, line 5) (at `middle`, line 8) (at `outer`, line 10)";
    assert!(
        interpreted.starts_with(&format!("YEV4043: {expected}")),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with(&format!("YEV5027: {expected}")),
        "the module stops: {evaluated}"
    );
}

#[test]
fn a_named_function_held_in_a_list_is_named_in_the_report_both_ways() {
    // A function value read out of a list is still the function the program wrote, and a call
    // through it names that function (part 12 §12.8).
    let program = "fn top(n: Int64) -> Int64 {\n  panic(\"in the list\");\n}\nlet fs = [top];\nprint(fs[0](1));";
    let (interpreted, evaluated) = stops_both_ways(program);
    let expected = "panic: in the list (at `top`, line 5)";
    assert!(
        interpreted.starts_with(&format!("YEV4043: {expected}")),
        "the interpreter stops: {interpreted}"
    );
    assert!(
        evaluated.starts_with(&format!("YEV5027: {expected}")),
        "the module stops: {evaluated}"
    );
}

#[test]
fn a_statement_after_a_return_is_dead_on_both_paths() {
    // The function returns on its first statement, so the `print` cannot run: the checker does not
    // report that it can reach the function's end, and the module runs it rather than refusing it
    // (part 12 §12.8).
    let program = "fn f() -> Int64 {\n  return 1;\n  print(2);\n}\nprint(f());";
    agree(program, "1\n");
}

#[test]
fn a_statement_after_a_match_that_ends_is_dead_on_both_paths() {
    // The same rule for a `match` whose every arm leaves: the statement after it cannot run, and
    // the checker does not treat the match as a way to reach the end (part 12 §12.8).
    let program = "fn f(n: Int64) -> Int64 {\n  match (n) { when _ { return 1; } }\n  print(2);\n}\nprint(f(3));";
    agree(program, "1\n");
}

#[test]
fn an_assertion_stops_the_run_the_same_both_ways() {
    let program = "fn check(age: Int64) {\n  assert(age >= 0, \"an age is not negative\");\n  print(age);\n}\ncheck(3);\ncheck(0 - 1);";
    let (interpreted, evaluated) = stops_both_ways(program);
    assert!(
        interpreted.starts_with("YEV4044: an assertion failed"),
        "{interpreted}"
    );
    assert!(
        evaluated.starts_with("YEV5027: an assertion failed"),
        "{evaluated}"
    );
    for answer in [&interpreted, &evaluated] {
        assert!(
            answer.contains("(at `check`, line 6)"),
            "the call that led there is named: {answer}"
        );
    }
}

#[test]
fn an_assertion_that_holds_runs_the_rest_the_same_both_ways() {
    agree(
        "fn check(age: Int64) {\n  assert(age >= 0, \"an age is not negative\");\n  print(age);\n}\ncheck(3);",
        "3\n",
    );
}

/// The module carries the scopes the source has and the names they bind, and every instruction the
/// scope it was written in: the lowering knows that as it emits, and nothing after it can recover it
/// (`docs/ydi.md`).
#[test]
fn the_module_carries_the_scopes_and_the_names_they_bind() {
    let text =
        "let x: Int64 = 1;\nif (x > 0) {\n    let x: Int64 = 2;\n    print(x);\n}\nprint(x);\n";
    let source = Source::new("scopes.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module =
        yev::lower::lower(compiled.program(), compiled.source()).expect("the program lowers");
    let function = module
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main is in the module");
    // The function's own scope, and one scope written inside it for the block.
    assert_eq!(
        function.scopes,
        vec![None, Some(0)],
        "the block's scope is written inside the function's"
    );
    // `x` is bound twice: once in the function's scope, once in the block's, which is the shadowing
    // a flat list of names cannot express.
    let names: Vec<(u32, &str)> = function
        .variables
        .iter()
        .map(|variable| (variable.scope, variable.name.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![(0, "x"), (1, "x")],
        "the name is bound in the function and again in the block"
    );
    // Every instruction says which scope it was written in, and both scopes have instructions.
    let mut inside = 0usize;
    let mut outside = 0usize;
    for block in &function.blocks {
        assert_eq!(
            block.scopes.len(),
            block.insts.len(),
            "every instruction has the scope it was written in"
        );
        for scope in &block.scopes {
            assert!(
                *scope < function.scopes.len() as u32,
                "no instruction is in a scope the function does not have: {scope}"
            );
            if *scope == 1 {
                inside += 1;
            } else {
                outside += 1;
            }
        }
    }
    assert!(
        inside > 0 && outside > 0,
        "the block has instructions and so does the code around it: {inside} and {outside}"
    );
}

/// Every instruction carries a span, and every span lies inside the file.
///
/// The lowering records the range it emitted each instruction from, and a form of the lowering
/// prints it (`docs/bootstrap/lower.md`): a line says where an instruction starts, not where it
/// ends, and the difference is what a lowering diff exists to show. A module with an instruction
/// whose span is missing or outside the file is a module that would print a place the source does
/// not have.
#[test]
fn every_instruction_carries_a_span_inside_the_file() {
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut cases: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "yev").then_some(path)
        })
        .collect();
    cases.sort();
    let mut lowered = 0usize;
    let mut instructions = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases {
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        let source = Source::new("case.yev", &text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        let Ok(module) = yev::lower::lower(compiled.program(), compiled.source()) else {
            continue;
        };
        lowered += 1;
        let length = text.len();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        for function in &module.functions {
            for block in &function.blocks {
                if block.spans.len() != block.insts.len() {
                    defects.push(format!(
                        "{name}: block {} has {} instructions and {} spans",
                        block.id.0,
                        block.insts.len(),
                        block.spans.len()
                    ));
                }
                for span in &block.spans {
                    instructions += 1;
                    if span.start > span.end || span.end > length {
                        defects.push(format!(
                            "{name}: a span {}..{} is not inside a file of {length} bytes",
                            span.start, span.end
                        ));
                    }
                }
            }
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert!(lowered > 0, "the corpus lowers: {lowered}");
    assert!(instructions > 0, "and carries instructions: {instructions}");
    println!("{lowered} cases lowered, {instructions} instructions with a span");
}

/// Every builtin the registry says answers an optional can be fallen back on with `??`, in a
/// program that lowers, runs and answers what the interpreter answers.
///
/// The class is walked from `yev::checker::BUILTIN_RESULTS` rather than named here, so the day a
/// third optional-answering builtin arrives, this fails instead of a program someone tries to
/// build. It is watched red by deleting an entry from that table - which is exactly how
/// `float_parse` behaved before it was typed: `yev run` answered `let v: Float64 = float_parse(t)
/// ?? 0.0;` and `yev build` refused it, for a type the source does not write.
///
/// A guard whose red has to be manufactured is a weaker thing than one that fails on its own, and
/// this one is the weaker kind: nothing in the corpus reaches it today, so its red is a deleted
/// table entry rather than a failing case.
#[test]
fn every_builtin_that_answers_an_optional_can_be_fallen_back_on() {
    use yev::checker::{BuiltinResult, BUILTIN_RESULTS};
    // The set is pinned, because walking the table cannot catch an entry that was deleted: a
    // builtin dropped from it is a builtin this test no longer asks about. Two answer an optional
    // today, and a third is a decision - it needs a program here and a line in this count.
    let optional = BUILTIN_RESULTS
        .iter()
        .filter(|(_, result)| {
            matches!(
                result,
                BuiltinResult::OptionalFloat | BuiltinResult::OptionalBytes
            )
        })
        .count();
    assert_eq!(
        optional, 2,
        "the builtins that answer an optional moved: add the program that falls back on the new one"
    );
    for (name, result) in BUILTIN_RESULTS {
        let (program, expected) = match result {
            BuiltinResult::OptionalFloat => (
                format!("let text: String = \"2.5\";\nlet v: Float64 = {name}(text) ?? 0.0;\nprint(v);\n"),
                "2.5\n",
            ),
            BuiltinResult::OptionalBytes => (
                format!("let bytes: ?List<Int64> = {name}(\"case.yev\");\nlet v: List<Int64> = bytes ?? [1];\nprint(len(v));\n"),
                "1\n",
            ),
            _ => continue,
        };
        agree(&program, expected);
    }
}
