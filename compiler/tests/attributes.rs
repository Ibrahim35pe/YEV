//! The attribute registry: which attributes exist, what each carries, and where each may be written.
use std::path::Path;

mod common;

use std::process::Command;

/// A case of this test's own, in a directory of this test's own.
///
/// The name still comes from the caller, and it is safe here for one reason: it names the `.yev` file
/// inside a directory the helper owns, not the directory. Two callers passing one name write to two
/// different directories, so the sharing this suite was failing on cannot happen through it. The
/// directory is `common::scratch`'s, which takes no name at all.
fn write_case(name: &str, text: &str) -> common::ScratchFile {
    let directory = common::scratch();
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    directory.keep(path)
}

fn check(path: &Path) -> (String, i32) {
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(path)
        .output()
        .expect("yev check runs");
    (
        String::from_utf8_lossy(&run.stderr).to_string(),
        run.status.code().unwrap_or(-1),
    )
}

/// `@test` is an attribute this language has, and a function that takes nothing and answers nothing is a
/// test the runner can call.
#[test]
fn a_test_marked_function_that_takes_nothing_is_accepted() {
    let path = write_case(
        "accepted",
        "@test\nfn adding() {\n    assert(1 + 1 == 2, \"one and one\");\n}\n",
    );
    let (stderr, code) = check(&path);
    assert_eq!(code, 0, "a plain test was refused: {stderr}");
}

/// It carries nothing: a label beside the name would be a second name.
#[test]
fn a_test_with_a_label_is_refused() {
    let path = write_case("label", "@test(\"adding\")\nfn adding() {\n}\n");
    let (stderr, code) = check(&path);
    assert_eq!(code, 1, "a test with a label was accepted");
    assert!(
        stderr.contains("YEV3171"),
        "a test with a label was not refused for carrying one: {stderr}"
    );
}

/// A test takes nothing and answers nothing, because the runner has nothing to give it and nothing to read.
#[test]
fn a_test_that_takes_a_parameter_is_refused() {
    let path = write_case("parameter", "@test\nfn adding(n: Int64) {\n}\n");
    let (stderr, code) = check(&path);
    assert_eq!(code, 1, "a test taking a parameter was accepted");
    assert!(
        stderr.contains("YEV3172"),
        "a test taking a parameter was not refused: {stderr}"
    );
}

/// The same for a test that answers something.
#[test]
fn a_test_that_answers_something_is_refused() {
    let path = write_case(
        "answers",
        "@test\nfn adding() -> Int64 {\n    return 1;\n}\n",
    );
    let (stderr, code) = check(&path);
    assert_eq!(code, 1, "a test answering a value was accepted");
    assert!(
        stderr.contains("YEV3172"),
        "a test answering a value was not refused: {stderr}"
    );
}
