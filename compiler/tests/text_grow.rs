//! Which appends grew where they are and which copied, counted by the back end.
//!
//! The analysis answers which appends may grow (`compiler/src/unique.rs`), but the back end decides
//! at run time whether it may - the length after the append has to fit the capacity the text
//! carries - so the counters are what say which path the assembly took. A test that asserted the
//! analysis alone would pass on a back end that copied every time.
//!
//! The numbers are a sequence, not a count: the first append after a binding copies, because two
//! names still hold the text; the second copies too, because the copy the first made carries a
//! capacity of exactly its own length; the append after that one finds room, because a copy made
//! for an append the analysis proved leaves twice the new length. So three appends copy twice and
//! grow once, and ten appends copy three times and grow seven - the amortisation the layout exists
//! for, and the number that would go back to ten copies if the room were not left.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A text bound from a parameter and then grown three times: the first append copies, because the
/// parameter's name still holds the bytes, and the two after it grow where they are.
const PROGRAM: &str = "fn f(a: String) -> String {\n    var b: String = a;\n    b = b + \"x\";\n    b = b + \"y\";\n    b = b + \"z\";\n    return b;\n}\n\nprint(f(\"a\"));\n";

fn case() -> PathBuf {
    let directory = common::scratch("text-grow");
    let path = directory.join("text_grow.yev");
    std::fs::write(&path, PROGRAM).expect("the case is written");
    path
}

/// The command a case is started from. One site, because the suite's guard over how a test starts
/// a program allows one exemption per file, and both starts below - the build and the run - need
/// the environment set: the build's to keep `YEV_ARENA_BYTES` out of it, and the run's to leave it
/// out.
fn start(program: &Path) -> Command {
    Command::new(program) // guard: a program a variable names
}

/// Build a case with the counters, answering the build's exit code and its standard error.
fn build(path: &Path, output: &Path) -> (i32, String) {
    let mut command = start(Path::new(env!("CARGO_BIN_EXE_yev")));
    command.env_remove("YEV_ARENA_BYTES");
    command
        .arg("build")
        .arg(path)
        .arg("--profile")
        .arg("debug")
        .arg("--count-pushes")
        .arg("-o")
        .arg(output);
    let finished = command.output().expect("the build runs");
    (
        finished.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&finished.stderr).to_string(),
    )
}

/// The text a run wrote and the five counters it printed after it.
#[test]
fn a_text_bound_from_a_name_copies_once_and_then_grows() {
    let path = case();
    let output = path.with_extension("bin");
    let (code, stderr) = build(&path, &output);
    assert_eq!(code, 0, "the case builds: {stderr}");
    let mut command = start(&output);
    command.env_remove("YEV_ARENA_BYTES");
    let finished = command.output().expect("the program runs");
    let text = String::from_utf8_lossy(&finished.stdout).to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines.first().copied(),
        Some("axyz"),
        "the program answers the text it built"
    );
    // The counters come after the program's own output: pushes in place, pushes copied, pushes
    // copied uniquely, then texts copied and texts grown.
    assert_eq!(
        lines.len(),
        6,
        "one line of output and five counters: {text}"
    );
    assert_eq!(
        lines[4], "2",
        "the first append copies and the second copies into room: {text}"
    );
    assert_eq!(
        lines[5], "1",
        "the third grows in the room the copy left: {text}"
    );
}

/// Ten appends to one text copy three times and grow seven: the copy that leaves room is what makes
/// a run of appends cost a handful of copies rather than one each.
#[test]
fn ten_appends_copy_three_times_and_grow_seven() {
    let directory = common::scratch("text-grow-ten");
    let path = directory.join("ten.yev");
    let mut program = String::from("fn f(a: String) -> String {\n    var b: String = a;\n");
    for _ in 0..10 {
        program.push_str("    b = b + \"x\";\n");
    }
    program.push_str("    return b;\n}\n\nprint(text_length(f(\"a\")));\n");
    std::fs::write(&path, program).expect("the case is written");
    let output = path.with_extension("bin");
    let (code, stderr) = build(&path, &output);
    assert_eq!(code, 0, "the case builds: {stderr}");
    let mut command = start(&output);
    command.env_remove("YEV_ARENA_BYTES");
    let finished = command.output().expect("the program runs");
    let text = String::from_utf8_lossy(&finished.stdout).to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.first().copied(), Some("11"), "eleven bytes: {text}");
    assert_eq!(
        lines.len(),
        6,
        "one line of output and five counters: {text}"
    );
    assert_eq!(lines[4], "3", "three copies: {text}");
    assert_eq!(lines[5], "7", "seven grows: {text}");
}
