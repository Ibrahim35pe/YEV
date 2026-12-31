//! The two paths a handle has on the native back end that the conformance corpus cannot take: a
//! write the file refuses, and a scope left by `return` with a handle open.
//!
//! The corpus compares the interpreter with the compiled binary, so it can only hold programs the
//! interpreter runs to the same end. One of these is not: a descriptor closed on a return is not
//! observable from inside the language. The other is a failed write, which both paths stop on and
//! word the same way, and it stays here because `/dev/full` is a device the corpus cannot rely on a
//! runner having. These are the tests for those two paths, and they say what they measure.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = common::scratch(&format!("native-handle-{name}"));
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

/// Build a case, answering the build's exit code and its standard error.
fn build(path: &Path, output: &Path) -> (i32, String) {
    let finished = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(path)
        .arg("--profile")
        .arg("debug")
        .arg("-o")
        .arg(output)
        .output()
        .expect("the build runs");
    (
        finished.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&finished.stderr).to_string(),
    )
}

/// Run a built program, answering its output, its standard error and its exit status.
fn run_binary(path: &Path) -> (String, String, i32) {
    let finished = common::output(path, None).expect("the program runs");
    (
        String::from_utf8_lossy(&finished.stdout).to_string(),
        String::from_utf8_lossy(&finished.stderr).to_string(),
        finished.status.code().unwrap_or(-1),
    )
}

/// A write the file refuses stops the run and says so. `/dev/full` is a descriptor the kernel
/// accepts and every write to it fails with "no space left on device", which is the one way to make
/// `write_text` fail that a program can arrange by itself.
///
/// Both paths print the interpreter's line - the code, the path and the system's word for the
/// error - and both stop before the statement after the write, which is the rule part 11 §11.5
/// states. The interpreter keeps the path with the handle and the back end keeps it beside the
/// descriptor, so neither has to guess at the name.
#[test]
fn a_write_the_file_refuses_stops_the_run_and_says_so() {
    let text = "let out = create(\"/dev/full\");\nwrite_text(out, \"written where there is no room\");\nprint(\"after\");\n";
    let path = write_case("full", text);
    let binary = path.with_extension("bin");
    let (built, error) = build(&path, &binary);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, status) = run_binary(&binary);
    assert_eq!(
        out, "",
        "a program whose write failed printed something after it: {out}"
    );
    assert_eq!(
        status, 1,
        "a program whose write failed did not stop: {status}, {err}"
    );
    // The line is the interpreter's, word for word: the code, the file and the system's word for the
    // error, because a stop on either path has to read the same (part 11 §11.5).
    assert!(
        err.contains(
            "error[YEV4035]: cannot write to `/dev/full`: No space left on device (os error 28)\n"
        ),
        "the run stopped without naming the write it could not do, in the interpreter's words: {err}"
    );
}

/// A text this back end cannot hold stops the run and names the ceiling it hit. The interpreter has
/// no such ceiling and reads the same file to its end, so this is not a conformance case; the
/// difference is stated under `YEV5037` in `docs/diagnostics.md`, and this is the guard on the side
/// that has the limit.
#[test]
fn a_text_larger_than_a_run_holds_stops_the_run_and_names_the_ceiling() {
    let directory = common::scratch("native-handle-big-read");
    let file = directory.join("big.txt");
    std::fs::write(&file, vec![b'a'; 1_300_000]).expect("the file is written");
    let text = format!(
        "let input = open(\"{}\");\nlet text = read_text(input);\nprint(text_length(text));\n",
        file.display()
    );
    // A name of its own: `common::scratch` empties the directory it is given, and the file this
    // test reads lives in `native-handle-big-read`.
    let path = write_case("big-read-case", &text);
    let binary = path.with_extension("bin");
    let (built, error) = build(&path, &binary);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, status) = run_binary(&binary);
    assert_eq!(out, "", "a run that could not hold the text printed {out}");
    assert_eq!(status, 1, "the run did not stop: {status}, {err}");
    assert!(
        err.contains(
            "error[YEV5037]: this run read a text larger than the bytes a run holds for one: 1048576"
        ),
        "the stop does not name the ceiling: {err}"
    );
}

/// The interpreter's half of the same rule: the write is the filesystem's before the call returns,
/// so the statement after it does not run and the diagnostic names the file. A failure held until
/// the scope's release would print `after` first, which is what this test would catch.
#[test]
fn a_write_the_interpreter_cannot_do_stops_the_run_at_the_call() {
    let text = "let out = create(\"/dev/full\");\nwrite_text(out, \"written where there is no room\");\nprint(\"after\");\n";
    let path = write_case("interpreter-full", text);
    let source = yev::Source::new(path.to_string_lossy().to_string(), text.to_string());
    // The case's own directory, the one `write_case` made: asking for it again by name would be a
    // second claim on the same path, and it is already this test's.
    let directory = path
        .parent()
        .expect("the case has a directory of its own")
        .to_path_buf();
    let mut out = Vec::new();
    let stopped = yev::run_in(&source, &directory, &mut out).expect_err("the run stops");
    assert_eq!(
        String::from_utf8(out).expect("UTF-8"),
        "",
        "the run printed something after a write it could not do"
    );
    assert_eq!(
        stopped.code, "YEV4035",
        "the run stopped with {}",
        stopped.code
    );
    assert!(
        stopped.message.contains("cannot write to `/dev/full`"),
        "the stop does not name the file: {}",
        stopped.message
    );
}

/// A handle opened in a function whose block returns is closed on that path, which nothing inside
/// the language can see: the observation is that the run survives more opens than a process may
/// hold at once. The limit is a thousand and the loop opens three thousand, so a release that ran
/// only on the fall-through path would stop the run at the thousandth open, with the sentence the
/// open path writes.
#[test]
fn a_handle_a_return_leaves_is_closed() {
    // The file lives in a directory of its own: `common::scratch` empties the directory it is given,
    // and `write_case` asks for `native-handle-return`, which would take this one with it.
    let directory = common::scratch("native-handle-return-file");
    let file = directory.join("opened-and-left.txt");
    std::fs::write(&file, "a line\n").expect("the file is there to open");
    let text = format!(
        "fn touch(path: String) -> Int64 {{\n    let handle = open(path);\n    {{\n        return 1;\n    }}\n}}\n\nvar i = 0;\nwhile (i < 3000) {{\n    touch(\"{}\");\n    i = i + 1;\n}}\nprint(\"done\");\n",
        file.display()
    );
    let path = write_case("return", &text);
    let binary = path.with_extension("bin");
    let (built, error) = build(&path, &binary);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, status) = run_binary(&binary);
    assert_eq!(status, 0, "the run stopped before the loop ended: {err}");
    assert_eq!(
        out, "done\n",
        "the run did not reach the end of the loop: {out} {err}"
    );
}

/// A handle opened in a loop body is released when `break` or `continue` leaves the iteration, not
/// only when the body falls through. The observation is the same one the return path uses, because a
/// descriptor is not visible from inside the language: three thousand iterations against a limit of a
/// thousand, so a release written only on the fall-through path stops the run at the thousandth open.
#[test]
fn a_handle_a_break_or_a_continue_leaves_is_closed() {
    let directory = common::scratch("native-handle-jump-file");
    let file = directory.join("opened-and-left.txt");
    std::fs::write(&file, "a line\n").expect("the file is there to open");
    let text = format!(
        "var kept = 0;\nwhile (kept < 3000) {{\n    kept = kept + 1;\n    loop {{\n        let inside = open(\"{}\");\n        break;\n    }}\n}}\n\nvar passed = 0;\nwhile (passed < 3000) {{\n    let body = open(\"{}\");\n    passed = passed + 1;\n    continue;\n}}\nprint(\"done\");\n",
        file.display(),
        file.display()
    );
    let path = write_case("jump", &text);
    let binary = path.with_extension("bin");
    let (built, error) = build(&path, &binary);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, status) = run_binary(&binary);
    assert_eq!(status, 0, "the run stopped before the loops ended: {err}");
    assert_eq!(
        out, "done\n",
        "the run did not reach the end of the loops: {out} {err}"
    );
}
