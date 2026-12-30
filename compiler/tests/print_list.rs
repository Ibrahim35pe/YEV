//! `print` of a `List<Int64>`, on both paths that run a program.
//!
//! A list prints as `[1, 2, 3]`: the form the interpreter's display function already writes and the
//! form the language writes a list literal in (part 16 §16.5). The interpreter had the form and the
//! checker refused the program; the back end had neither the rule nor the routine. So every case
//! here is run twice - once by `yev run` and once by the binary `yev build` writes - and the two
//! answers have to be the same bytes, because a form that differs between the paths is two forms.

use std::fs;
use std::process::{Command, Output};

#[path = "common/mod.rs"]
mod common;

fn yev(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yev"))
        .args(args)
        .output()
        .expect("the yev binary should run")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

/// What the program answers when it is run, and what it answers when it is built and the binary is
/// run. Both, because the item is a form that has to be one form on both paths.
fn both_paths(name: &str, program: &str) -> String {
    let directory = common::scratch(name);
    let source = directory.join("program.yev");
    fs::write(&source, program).expect("a file");
    let interpreted = yev(&["run", source.to_str().expect("a path")]);
    assert!(
        interpreted.status.success(),
        "`yev run` should accept it: {}",
        stderr(&interpreted)
    );
    let binary = directory.join("program");
    let built = yev(&[
        "build",
        source.to_str().expect("a path"),
        "-o",
        binary.to_str().expect("a path"),
    ]);
    assert!(
        built.status.success(),
        "`yev build` should accept it: {}",
        stderr(&built)
    );
    let ran = common::output(&binary, None).expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        stdout(&interpreted),
        "the two paths answer the same bytes for {name}"
    );
    fs::remove_dir_all(&directory).expect("cleanup");
    stdout(&interpreted)
}

#[test]
fn a_list_of_int64_prints_as_its_literal() {
    assert_eq!(
        both_paths(
            "print-list",
            "let xs: List<Int64> = [1, 2, 3];\nprint(xs);\n"
        ),
        "[1, 2, 3]\n"
    );
}

#[test]
fn an_empty_list_prints_as_empty_brackets() {
    assert_eq!(
        both_paths(
            "print-list-empty",
            "let xs: List<Int64> = [];\nprint(xs);\n"
        ),
        "[]\n"
    );
}

/// One element and two elements: the cases that catch a separator written after the last element or
/// missing between the first two. A three-element list prints the right bytes with either mistake.
#[test]
fn one_element_has_no_separator_and_two_have_one() {
    assert_eq!(
        both_paths("print-list-one", "let xs: List<Int64> = [7];\nprint(xs);\n"),
        "[7]\n"
    );
    assert_eq!(
        both_paths(
            "print-list-two",
            "let xs: List<Int64> = [7, 8];\nprint(xs);\n"
        ),
        "[7, 8]\n"
    );
}

/// A list that was not written as a literal prints the same way, so the form is the value's rather
/// than the literal's.
#[test]
fn a_list_built_by_a_loop_prints_the_same_way() {
    assert_eq!(
        both_paths(
            "print-list-built",
            "var xs: List<Int64> = [];\nfor (n in range(0, 3)) {\n    xs = push(xs, n);\n}\nprint(xs);\n"
        ),
        "[0, 1, 2]\n"
    );
}

/// The cost bracket: printing a list copies no text and pushes nothing.
///
/// The routine writes straight to the descriptor - the brackets, the separators and the elements -
/// so it builds no `String` on the way. That is the number that tells this design from "render the
/// list to a text and print the text", which would show a copy per element. The five counters are
/// the ones a `--count-pushes` build prints when the program ends, in this order:
/// `yev_push_in_place`, `yev_push_copy`, `yev_push_unique_copy`, `yev_text_copies`, `yev_text_grows`.
/// The tree has no surface that reports how many arena bytes a run used, so no byte total is claimed
/// here; the counters are the measurement that exists.
#[test]
fn printing_a_list_copies_no_text() {
    let directory = common::scratch("print-list-counters");
    let source = directory.join("program.yev");
    fs::write(&source, "let xs: List<Int64> = [1, 2, 3];\nprint(xs);\n").expect("a file");
    let binary = directory.join("program");
    let built = yev(&[
        "build",
        source.to_str().expect("a path"),
        "-o",
        binary.to_str().expect("a path"),
        "--count-pushes",
    ]);
    assert!(built.status.success(), "stderr: {}", stderr(&built));
    let ran = common::output(&binary, None).expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "[1, 2, 3]\n0\n0\n0\n0\n0\n",
        "the list prints, and every counter is zero: nothing was pushed and no text was copied"
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}

/// The counter case: the rule that widened is `List<Int64>`, and a list of anything else is still
/// refused, with the message naming the type it cannot write.
#[test]
fn a_list_of_text_is_still_refused() {
    let directory = common::scratch("print-list-text");
    let source = directory.join("program.yev");
    fs::write(&source, "let xs: List<String> = [\"a\"];\nprint(xs);\n").expect("a file");
    let checked = yev(&["check", source.to_str().expect("a path")]);
    assert!(
        !checked.status.success(),
        "a list of text has no decided form and is refused"
    );
    let text = stderr(&checked);
    assert!(
        text.contains("YEV3023") && text.contains("List<String>"),
        "the refusal names the code and the type: {text}"
    );
    let built = yev(&["build", source.to_str().expect("a path")]);
    assert!(
        !built.status.success(),
        "and `build` refuses it too, rather than emitting something that runs and is wrong"
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}

/// The type the rule admits is the type the back end admits: a `List<Int64>` that reaches the
/// emitter is not refused by the module verifier on the way.
#[test]
fn the_module_verifier_admits_a_printed_list() {
    let directory = common::scratch("print-list-verified");
    let source = directory.join("program.yev");
    fs::write(&source, "let xs: List<Int64> = [4, 5];\nprint(xs);\n").expect("a file");
    let compiled = yev::read_source(&source).expect("the file is readable");
    let compiled = yev::compile(&compiled).expect("it compiles");
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let text = yev::native::assembly(&module).expect("the emitter accepts it");
    assert!(
        text.contains("call yev_print_i64_list"),
        "the print of a list is the routine that walks it"
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}

/// The routine keeps the program's own registers: a list print inside a function that also adds
/// numbers answers the numbers it should, because the loop's state lives in the frame and not in a
/// register the arithmetic was using.
#[test]
fn a_list_print_does_not_disturb_the_arithmetic_around_it() {
    assert_eq!(
        both_paths(
            "print-list-around",
            "fn total(xs: List<Int64>) -> Int64 {\n    var sum: Int64 = 0;\n    for (n in xs) {\n        sum = sum + n;\n    }\n    return sum;\n}\nlet xs: List<Int64> = [1, 2, 3];\nprint(xs);\nprint(total(xs));\n"
        ),
        "[1, 2, 3]\n6\n"
    );
}
