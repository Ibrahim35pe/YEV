//! A freestanding build is given no arena (part 17 §17.2, YEV-RUN-02), so the memory a program
//! would take has to be known before it is linked. These cases hold the refusal to the programs
//! that allocate and the two shapes a program that does not allocate must keep.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "common/mod.rs"]
mod common;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("yev-freestanding-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    dir
}

fn build(dir: &Path, source: &str) -> (Output, PathBuf) {
    let source_path = dir.join("case.yev");
    fs::write(&source_path, source).expect("the case");
    let binary = dir.join("case.bin");
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source_path)
        .arg("--freestanding")
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the yev binary should run");
    (out, binary)
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

/// A program whose values are all integers takes no memory the runtime would have to hand it, so
/// a freestanding build links it, writes no arena, and the binary runs.
#[test]
fn an_integer_program_builds_freestanding_and_runs() {
    let dir = dir("integer");
    let (out, binary) = build(
        &dir,
        "fn add(a: Int64, b: Int64) -> Int64 {\n    return a + b;\n}\n\nlet x: Int64 = add(1, 2);\n",
    );
    let err = stderr(&out);
    assert!(out.status.success(), "the build is accepted: {err}");
    let assembly = fs::read_to_string(binary.with_extension("s")).expect("the assembly is written");
    assert!(
        assembly.contains("yev_arena:\n    .space 0\n"),
        "the arena is empty: {assembly}"
    );
    assert!(
        assembly.contains("yev_heap:\n    .quad 0\n"),
        "the heap points at nothing: {assembly}"
    );
    let run = common::output(&binary, None).expect("the binary runs");
    assert_eq!(
        run.status.code(),
        Some(0),
        "the program exits 0: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

/// A list is memory the runtime hands the program, and the refusal names the line the list starts
/// on. A `push` is reached through the same classification, which the case below pins on its own,
/// because every reachable program builds its list before it pushes to it.
#[test]
fn a_list_is_refused_with_its_line() {
    let dir = dir("push");
    let (out, _) = build(
        &dir,
        "var xs: List < Int64 > = [];\nxs = push(xs, 1);\nprint(int_text(len(xs)));\n",
    );
    let err = stderr(&out);
    assert!(!out.status.success(), "the build is refused: {err}");
    assert!(
        err.contains("YEV6028"),
        "the refusal carries its own code: {err}"
    );
    assert!(err.contains("line 1"), "the refusal names the line: {err}");
}

/// `push` grows a list, and the room it grows into is the arena's, so the classification has to
/// answer for it rather than leave it to the call site.
#[test]
fn push_is_an_allocation() {
    assert_eq!(
        yev::native::builtin_allocates(yev::checker::PUSH),
        Some(true),
        "a push grows a list"
    );
}

/// The shape that bit the first attempt: a program that prints through `int_text` allocates the
/// text it prints, and a build that accepted it and then stopped inside the allocator would be
/// worse than a refusal. This is the case that has to stay refused.
#[test]
fn a_print_through_int_text_is_refused() {
    let dir = dir("print");
    let (out, _) = build(&dir, "let x: Int64 = 1;\nprint(int_text(x));\n");
    let err = stderr(&out);
    assert!(!out.status.success(), "the build is refused: {err}");
    assert!(
        err.contains("YEV6028"),
        "the refusal carries its own code: {err}"
    );
    assert!(err.contains("line 2"), "the refusal names the line: {err}");
}

/// A text built from an integer is memory the arena hands out even when nothing prints it, so the
/// case that has no `print` in it is refused on the `int_text` itself.
#[test]
fn int_text_is_an_allocation() {
    let dir = dir("int-text");
    let (out, _) = build(&dir, "let x: Int64 = 1;\nlet s: String = int_text(x);\n");
    let err = stderr(&out);
    assert!(!out.status.success(), "the build is refused: {err}");
    assert!(
        err.contains("YEV6028"),
        "the refusal carries its own code: {err}"
    );
    assert!(err.contains("line 2"), "the refusal names the line: {err}");
}

/// The classification is exhaustive over the builtin registry, not a list written beside it: a
/// builtin added without an answer here fails this test rather than being refused at runtime.
#[test]
fn every_builtin_is_classified() {
    let unclassified: Vec<&str> = yev::checker::builtin_function_names()
        .iter()
        .copied()
        .filter(|name| yev::native::builtin_allocates(name).is_none())
        .collect();
    assert!(
        unclassified.is_empty(),
        "every builtin is classified as allocating or not: {unclassified:?}"
    );
}
