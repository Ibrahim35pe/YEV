//! End-to-end tests of the `yev` command line interface.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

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

fn fixture(name: &str) -> String {
    root()
        .join("tests/fixtures")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

#[test]
fn run_prints_the_program_output_and_exits_zero() {
    let output = yev(&["run", &fixture("hello.yev")]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "hello from a fixture\n");
    assert!(stderr(&output).is_empty());
}

#[test]
fn run_executes_an_example_and_matches_its_golden_output() {
    let example = root().join("examples/primes.yev");
    let expected = fs::read_to_string(root().join("examples/expected/primes.out"))
        .expect("the golden file should be readable");
    let output = yev(&["run", &example.to_string_lossy()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);
}

#[test]
fn check_accepts_a_valid_program_without_running_it() {
    let output = yev(&["check", &fixture("hello.yev")]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
}

#[test]
fn check_reports_a_parse_error() {
    let output = yev(&["check", &fixture("parse_error.yev")]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("error[YEV2"), "stderr: {message}");
    assert!(message.contains("parse_error.yev:4:5"), "stderr: {message}");
}

#[test]
fn check_reports_a_check_error() {
    let output = yev(&["check", &fixture("check_error.yev")]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("error[YEV3"), "stderr: {message}");
    assert!(
        message.contains("undefined variable `missing`"),
        "stderr: {message}"
    );
}

#[test]
fn run_reports_a_runtime_error_and_keeps_the_output_printed_so_far() {
    let output = yev(&["run", &fixture("runtime_error.yev")]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "before\n");
    let message = stderr(&output);
    assert!(message.contains("error[YEV4"), "stderr: {message}");
    assert!(message.contains("division by zero"), "stderr: {message}");
}

#[test]
fn a_missing_file_is_reported() {
    let output = yev(&["run", "does-not-exist.yev"]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("error[YEV1000]"), "stderr: {message}");
    assert!(message.contains("could not be read"), "stderr: {message}");
}

#[test]
fn an_unknown_command_is_a_usage_error() {
    let output = yev(&["frobnicate", "file.yev"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("unknown command `frobnicate`"));
}

#[test]
fn a_command_without_a_file_is_a_usage_error() {
    let output = yev(&["run"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("needs a file"));
}

#[test]
fn version_and_help_are_available() {
    let version = yev(&["--version"]);
    assert!(version.status.success());
    let text = stdout(&version);
    // The exact output, not a substring: the four identities are what the version
    // policy promises, so a change to any of them has to fail this test.
    let expected = format!(
        "language 0.1\ncompiler {}\nedition 2026\nchannel nightly\n",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(text, expected);

    let help = yev(&["--help"]);
    assert!(help.status.success());
    let text = stdout(&help);
    assert!(text.contains("yev run <file>"));
    assert!(text.contains("yev check <file>"));
}

#[test]
fn build_writes_a_program_that_runs() {
    let directory = std::env::temp_dir().join("yev-build-cli");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("a directory");
    let source = directory.join("program.yev");
    fs::write(&source, "print(6 * 7);\n").expect("a file");
    let binary = directory.join("program");
    let output = yev(&[
        "build",
        source.to_str().expect("a path"),
        "-o",
        binary.to_str().expect("a path"),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "42\n");
    fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn build_refuses_a_construct_the_back_end_cannot_emit() {
    let directory = std::env::temp_dir().join("yev-build-refusal");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("a directory");
    // A comparison of two lists is refused by name; `print` of a `Float64` was the construct this
    // test named until the formatter landed (part 16 §16.5).
    let source = directory.join("program.yev");
    fs::write(&source, "let xs = [1, 2];\nprint(xs == xs);\n").expect("a file");
    let output = yev(&["build", source.to_str().expect("a path")]);
    assert!(!output.status.success(), "the build is refused");
    assert!(
        stderr(&output).contains("YEV5028"),
        "the refusal names the code: {}",
        stderr(&output)
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}
