//! The test runner: what it finds, what it runs, and what it says when a test or the suite itself stops.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn write(dir: &std::path::Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).expect("the case is written");
}

fn suite(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = common::scratch(&format!("runner-tests-{name}"));
    for (file, text) in files {
        write(&directory, file, text);
    }
    directory
}

fn run(args: &[&str]) -> (String, String, i32) {
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("test")
        .args(args)
        .output()
        .expect("yev test runs");
    (
        String::from_utf8_lossy(&run.stdout).to_string(),
        String::from_utf8_lossy(&run.stderr).to_string(),
        run.status.code().unwrap_or(-1),
    )
}

/// A test that passes says so, a test that fails says which one and why, and the summary counts both.
#[test]
fn a_passing_test_and_a_failing_one_are_reported() {
    let directory = suite(
        "both",
        &[(
            "math.yev",
            "@test\nfn adding() {\n    assert(1 + 1 == 2, \"one and one\");\n}\n\n@test\nfn failing() {\n    assert(1 + 1 == 3, \"one and one is three\");\n}\n",
        )],
    );
    let (_, stderr, code) = run(&[directory.to_str().expect("a path")]);
    assert_eq!(
        code, 1,
        "a suite with a failing test did not exit 1: {stderr}"
    );
    assert!(
        stderr.contains("test adding ... ok"),
        "the passing test was not reported as passing: {stderr}"
    );
    assert!(
        stderr.contains("test failing ... FAILED"),
        "the failing test was not named: {stderr}"
    );
    assert!(
        stderr.contains("YEV4044") && stderr.contains("one and one is three"),
        "the failure does not carry the code and the message the program gave: {stderr}"
    );
    assert!(
        stderr.contains("<appended>"),
        "the call the runner appends was not marked as appended: {stderr}"
    );
    assert!(
        !stderr.contains(", line 10)") && !stderr.contains(", line 11)"),
        "a line the file does not have was printed as a line number: {stderr}"
    );
    assert!(
        stderr.contains("1 passed, 1 failed"),
        "the summary does not count the run: {stderr}"
    );
}

/// A program whose own statements stop has stopped before the suite: that is reported once, and not as
/// every test's failure.
#[test]
fn a_program_that_stops_before_the_tests_is_reported_once() {
    let directory = suite(
        "before",
        &[(
            "stops.yev",
            "assert(false, \"the program's own work\");\n\n@test\nfn adding() {\n    assert(true, \"never runs\");\n}\n",
        )],
    );
    let (_, stderr, code) = run(&[directory.to_str().expect("a path")]);
    assert_eq!(
        code, 1,
        "a suite that could not start did not exit 1: {stderr}"
    );
    assert!(
        stderr.contains("the suite could not run"),
        "a program that stops before the tests was not reported as that: {stderr}"
    );
    assert!(
        !stderr.contains("test adding ... FAILED"),
        "the stopping program was reported as the test's failure as well: {stderr}"
    );
}

/// One name has to be one test: a selector that silently ran the first of two would run the wrong one.
#[test]
fn a_name_two_tests_share_is_refused_and_both_files_are_listed() {
    let directory = suite(
        "duplicate",
        &[
            ("one.yev", "@test\nfn adding() {\n}\n"),
            ("two.yev", "@test\nfn adding() {\n}\n"),
        ],
    );
    let (_, stderr, code) = run(&[directory.to_str().expect("a path"), "--test", "adding"]);
    assert_eq!(code, 2, "an ambiguous name was not a usage error: {stderr}");
    assert!(
        stderr.contains("one.yev") && stderr.contains("two.yev"),
        "an ambiguous name did not list the files it matched: {stderr}"
    );
}

/// A directory with no tests in it is a typo that looks like a pass, so it is a usage error.
#[test]
fn a_directory_with_no_tests_is_a_usage_error() {
    let directory = suite("empty", &[("plain.yev", "print(1);\n")]);
    let (_, stderr, code) = run(&[directory.to_str().expect("a path")]);
    assert_eq!(
        code, 2,
        "a suite that found nothing exited {code}: {stderr}"
    );
    assert!(
        stderr.contains("none of them carries"),
        "a suite that found nothing did not say so: {stderr}"
    );
}

/// A filter says how many it matched, so a filter that matches fewer than expected is visible.
#[test]
fn a_filter_says_how_many_it_matched() {
    let directory = suite(
        "filter",
        &[(
            "two.yev",
            "@test\nfn adding() {\n}\n\n@test\nfn subtracting() {\n}\n",
        )],
    );
    let (_, stderr, code) = run(&[directory.to_str().expect("a path"), "--filter", "add"]);
    assert_eq!(
        code, 0,
        "a filtered run of a passing test did not exit 0: {stderr}"
    );
    assert!(
        stderr.contains("1 of 2 tests match `add`"),
        "the filter did not say how many it matched: {stderr}"
    );
}

/// A name that no test has is a usage error rather than a run of nothing.
#[test]
fn a_name_no_test_has_is_a_usage_error() {
    let directory = suite("missing", &[("one.yev", "@test\nfn adding() {\n}\n")]);
    let (_, stderr, code) = run(&[directory.to_str().expect("a path"), "--test", "nowhere"]);
    assert_eq!(code, 2, "a name no test has exited {code}: {stderr}");
    assert!(
        stderr.contains("no test is called `nowhere`"),
        "a name no test has was not reported as one: {stderr}"
    );
}
