//! The properties of types and patterns that one program cannot show.
//!
//! A conformance case proves what a program prints or how it is refused. These
//! tests prove the rest: that the checker reports a warning without refusing the
//! program, and that the interpreter refuses what the checker would have refused
//! even when it is handed a program the checker never saw.

use std::collections::HashMap;

use yev::checker::Checked;
use yev::source::Source;
use yev::Diagnostic;

fn compile(text: &str) -> Result<yev::Compiled, Diagnostic> {
    yev::compile(&Source::new("test.yev", text))
}

/// Run a program through the parser and the interpreter, skipping the resolver and
/// the checker: the interpreter has to refuse what it cannot run on its own.
fn run_unchecked(text: &str) -> Result<String, Diagnostic> {
    let source = Source::new("test.yev", text);
    let tokens = yev::lexer::tokenize(&source)?;
    let program = yev::parser::parse(tokens)?;
    let checked = Checked {
        arithmetic: HashMap::new(),
        types: HashMap::new(),
        shared_spans: Vec::new(),
        warnings: Vec::new(),
        case_patterns: HashMap::new(),
        literal_kinds: HashMap::new(),
        method_calls: HashMap::new(),
        dictionaries: HashMap::new(),
        canonical_types: HashMap::new(),
        may_suspend: std::collections::HashSet::new(),
        suspending_lambdas: std::collections::HashSet::new(),
    };
    let mut output = Vec::new();
    yev::interp::run(&program, &checked, &source, &mut output)?;
    Ok(String::from_utf8(output).expect("program output is UTF-8"))
}

#[test]
fn a_duplicate_pattern_warns() {
    let compiled = compile(
        "enum Flag { On, Off }\n\
         fn show(flag: Flag, first: Bool) -> Int64 {\n\
             match flag {\n\
                 when On if (first) { return 1; }\n\
                 when On { return 2; }\n\
                 when Off { return 3; }\n\
             }\n\
         }\n\
         print(show(On, true));\n",
    )
    .expect("a duplicate pattern is a warning, not a refusal");
    let warnings = compiled.warnings();
    assert_eq!(warnings.len(), 1, "one warning: {warnings:?}");
    assert_eq!(warnings[0].code, "YEV3047");
    assert!(
        warnings[0].message.contains("`On`"),
        "the warning names the case: {}",
        warnings[0].message
    );
}

#[test]
fn a_match_without_a_duplicate_pattern_warns_about_nothing() {
    let compiled = compile(
        "enum Flag { On, Off }\n\
         fn show(flag: Flag) -> Int64 {\n\
             match flag {\n\
                 when On { return 1; }\n\
                 when Off { return 2; }\n\
             }\n\
         }\n\
         print(show(On));\n",
    )
    .expect("the program compiles");
    assert!(compiled.warnings().is_empty(), "{:?}", compiled.warnings());
}

#[test]
fn a_range_is_not_a_list() {
    let error = match compile("print(len(range(0, 3)));") {
        Ok(_) => panic!("a range is not a list"),
        Err(error) => error,
    };
    assert_eq!(error.code, "YEV3040");
    assert!(
        error.message.contains("`Range`"),
        "the diagnostic names the type: {}",
        error.message
    );
}

#[test]
fn a_break_outside_a_loop_is_refused_at_run_time() {
    let error = run_unchecked("break;").expect_err("break leaves a loop");
    assert_eq!(error.phase, yev::Phase::Runtime);
    assert_eq!(error.code, "YEV4019");
}

#[test]
fn a_for_loop_over_a_number_is_refused_at_run_time() {
    let error = run_unchecked("for (number in 1) { print(number); }")
        .expect_err("a number is not something a for loop walks");
    assert_eq!(error.phase, yev::Phase::Runtime);
    assert_eq!(error.code, "YEV4022");
}

#[test]
fn len_of_a_number_is_refused_at_run_time() {
    let error = run_unchecked("print(len(1));").expect_err("len counts a list");
    assert_eq!(error.phase, yev::Phase::Runtime);
    assert_eq!(error.code, "YEV4023");
}

#[test]
fn a_range_bound_that_is_not_a_number_is_refused_at_run_time() {
    let error = run_unchecked("print(1); for (number in range(0, \"end\")) { print(number); }")
        .expect_err("a range bound is a whole number");
    assert_eq!(error.phase, yev::Phase::Runtime);
    assert_eq!(error.code, "YEV4024");
}

#[test]
fn a_field_of_a_value_that_has_none_is_refused_at_run_time() {
    let error =
        run_unchecked("let number = 1; print(number.x);").expect_err("a number has no fields");
    assert_eq!(error.phase, yev::Phase::Runtime);
    assert_eq!(error.code, "YEV4020");
}

#[test]
fn a_match_that_takes_no_arm_is_refused_at_run_time() {
    let error = run_unchecked("match 1 { when _ if (1 == 2) { print(1); } }")
        .expect_err("no arm matched the value");
    assert_eq!(error.phase, yev::Phase::Runtime);
    assert_eq!(error.code, "YEV4021");
}

#[test]
fn a_tuple_position_that_does_not_exist_is_refused_at_run_time() {
    let error =
        run_unchecked("let pair = (1, 2); print(pair.5);").expect_err("a tuple has two positions");
    assert_eq!(error.phase, yev::Phase::Runtime);
    assert_eq!(error.code, "YEV4025");
}
