//! An empty list literal leaves room, so the first push into it grows where it is.
//!
//! `var out: List<Int64> = [];` followed by `out = push(out, ...)` is how every accumulator in the
//! bootstrap walk is written, and the walk calls `words` once per line it reads. A literal that
//! allocated exactly zero room made the first push of every one of those calls copy: on a
//! 26-function window that was 6,700,841 copies asking the arena for 371 MiB, against 346,423 once
//! the literal left room for four. The counters are the only thing that can see it - the program's
//! answer is the same either way.

mod common;

use std::path::Path;
use std::process::Command;

/// A list literal with no values, pushed into once.
const PROGRAM: &str = "fn f(n: Int64) -> List<Int64> {\n    var out: List<Int64> = [];\n    var i: Int64 = 0;\n    while (i < n) {\n        out = push(out, i);\n        i = i + 1;\n    }\n    return out;\n}\n\nprint(len(f(3)));\n";

fn case() -> common::ScratchFile {
    let directory = common::scratch();
    let path = directory.join("list_room.yev");
    std::fs::write(&path, PROGRAM).expect("the case is written");
    directory.keep(path)
}

/// The command a case is started from, one site per file for the suite's guard.
fn start(program: &Path) -> Command {
    Command::new(program) // guard: a program a variable names
}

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

/// Three pushes into a fresh literal all grow where they are: the literal's room covers them, so
/// none of them copies.
#[test]
fn three_pushes_into_a_fresh_literal_grow_where_they_are() {
    let path = case();
    let output = path.with_extension("bin");
    let (code, stderr) = build(&path, &output);
    assert_eq!(code, 0, "the case builds: {stderr}");
    let mut command = start(&output);
    command.env_remove("YEV_ARENA_BYTES");
    let finished = command.output().expect("the program runs");
    let text = String::from_utf8_lossy(&finished.stdout).to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.first().copied(), Some("3"), "three elements: {text}");
    assert_eq!(
        lines.len(),
        6,
        "one line of output and five counters: {text}"
    );
    assert_eq!(lines[1], "3", "three pushes grew where they were: {text}");
    assert_eq!(lines[2], "0", "and none of them copied: {text}");
    assert_eq!(lines[3], "0", "nor copied a list nothing else held: {text}");
}
