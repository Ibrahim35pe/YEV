//! The native debugger's first mechanism: a cooperative trap on a line.
//!
//! A trap is a `call` inserted into code that did not expect one, so the tests that matter are the
//! ones that compare a trapped build with the same program built without a trap: the same output,
//! the same exit status, and the stop on standard error where the line begins.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = common::scratch(&format!("native-break-{name}"));
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

/// Build a case with the given arguments, answering the build's exit code and its standard error.
fn build(path: &Path, output: &Path, extra: &[&str]) -> (i32, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_yev"));
    command
        .arg("build")
        .arg(path)
        .arg("--profile")
        .arg("debug")
        .arg("-o")
        .arg(output);
    for argument in extra {
        command.arg(argument);
    }
    let finished = command.output().expect("the build runs");
    (
        finished.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&finished.stderr).to_string(),
    )
}

/// Run a built program, answering its output, its standard error and its exit status.
fn run_binary(path: &Path) -> (String, String, i32) {
    // Through the suite's helper: it retries an executable the writer still has open, which a test
    // that started a program one line after building it will otherwise hit.
    let finished = common::output(path, None).expect("the program runs");
    (
        String::from_utf8_lossy(&finished.stdout).to_string(),
        String::from_utf8_lossy(&finished.stderr).to_string(),
        finished.status.code().unwrap_or(-1),
    )
}

const PROGRAM: &str = "fn add(a: Int64, b: Int64) -> Int64 {\n    let total = a + b;\n    return total;\n}\n\nprint(add(2, 3));\n";

#[test]
fn a_breakpoint_stops_at_the_line_and_the_program_answers_the_same() {
    let path = write_case("stops", PROGRAM);
    let plain = path.with_extension("plain");
    let trapped = path.with_extension("trapped");
    let (built, error) = build(&path, &plain, &[]);
    assert_eq!(built, 0, "the plain build failed: {error}");
    let (built, error) = build(&path, &trapped, &["--break", "2"]);
    assert_eq!(built, 0, "the build with a breakpoint failed: {error}");

    let (plain_out, plain_err, plain_code) = run_binary(&plain);
    let (trapped_out, trapped_err, trapped_code) = run_binary(&trapped);
    assert_eq!(
        plain_out, trapped_out,
        "the trap changed what the program prints"
    );
    assert_eq!(
        plain_code, trapped_code,
        "the trap changed the exit status: {plain_code} and {trapped_code}"
    );
    assert_eq!(plain_err, "", "the plain build wrote to standard error");
    assert_eq!(
        trapped_err, "stop at line 2\n",
        "the stop is not the one the line asked for"
    );
}

#[test]
fn a_line_that_carries_no_instruction_is_refused_rather_than_silently_ignored() {
    let path = write_case("nothing", PROGRAM);
    let output = path.with_extension("nothing");
    // Line 5 is the blank line before the `print`: no instruction carries it.
    let (code, error) = build(&path, &output, &["--break", "5"]);
    assert_ne!(code, 0, "a breakpoint that would never fire was accepted");
    assert!(
        error.contains("carries no instruction"),
        "the refusal does not say why: {error}"
    );
}

#[test]
fn a_breakpoint_without_the_line_table_is_refused() {
    let path = write_case("release", PROGRAM);
    let output = path.with_extension("release");
    let finished = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&path)
        .arg("--break")
        .arg("2")
        .arg("-o")
        .arg(&output)
        .output()
        .expect("the build runs");
    assert_ne!(finished.status.code().unwrap_or(-1), 0);
    let error = String::from_utf8_lossy(&finished.stderr).to_string();
    assert!(
        error.contains("needs the line table"),
        "the refusal does not say what a breakpoint needs: {error}"
    );
}

#[test]
fn a_build_with_no_breakpoint_writes_the_object_it_wrote_before() {
    let text = PROGRAM;
    let compiled = yev::compile(&yev::source::Source::new("break.yev", text)).expect("it compiles");
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let plain = yev::native::assembly_with_frames(&module, Some("break.yev")).expect("it emits");
    let none = yev::native::assembly_with_breaks(&module, Some("break.yev"), &[])
        .expect("it emits with no breakpoint");
    assert_eq!(
        plain.text, none.text,
        "a build with no breakpoint is not the object it was"
    );
}

/// A task is a frame on the same stack, and a trap is a call: a breakpoint inside a spawned task
/// stops in that task's frame, which is the difference between a debugger for this machine and a
/// debugger for a thread that does not exist.
#[test]
fn a_breakpoint_inside_a_spawned_task_stops() {
    let text = "fn work() -> Unit {\n    let doubled = 21 * 2;\n    print(doubled);\n    return;\n}\n\nfn starter() -> Unit {\n    let t = spawn(work);\n    join(t);\n    return;\n}\n\nstarter();\n";
    let path = write_case("task", text);
    let output = path.with_extension("task");
    let (built, error) = build(&path, &output, &["--break", "2"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, code) = run_binary(&output);
    assert_eq!(out, "42\n", "the task's own output changed: {out}");
    assert_eq!(
        err, "stop at line 2\n",
        "the stop is not the one asked for: {err}"
    );
    assert_eq!(code, 0);
}
