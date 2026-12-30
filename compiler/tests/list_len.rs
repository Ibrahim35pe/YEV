//! Asking a list for its length: `.len()` is the spelling a reader reaches for, and the refusal has
//! to name the spelling that works rather than leave them to guess.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("yev-list-len-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    dir
}

fn write(dir: &Path, source: &str) -> PathBuf {
    let path = dir.join("case.yev");
    fs::write(&path, source).expect("the case");
    path
}

/// `.len()` is refused, and the refusal names `len(x)` and says why the method form does not work.
#[test]
fn the_method_form_names_the_spelling_that_works() {
    let dir = dir("method");
    let source = write(
        &dir,
        "var xs: List<Int64> = [1, 2, 3];\nprint(int_text(xs.len()));\n",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(&source)
        .output()
        .expect("the yev binary should run");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the method form is refused: {err}");
    assert!(
        err.contains("YEV3064"),
        "the refusal carries its own code: {err}"
    );
    assert!(
        err.contains("write `len(x)`"),
        "the refusal names the spelling that works: {err}"
    );
    assert!(
        err.contains("not lowered to machine code yet"),
        "the refusal says why the method form is refused: {err}"
    );
}

/// The spelling the refusal names works: `len(x)` builds and answers the count.
#[test]
fn the_spelling_it_names_builds_and_answers() {
    let dir = dir("builtin");
    let source = write(
        &dir,
        "var xs: List<Int64> = [1, 2, 3];\nprint(int_text(len(xs)));\n",
    );
    let binary = dir.join("case.bin");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the yev binary should run");
    assert!(
        build.status.success(),
        "`len(x)` builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = common::output(&binary, None).expect("the binary runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "3\n");
}

/// A name that is not a builtin keeps the plain refusal: the suggestion is for a name the language
/// actually has, not for every method a program invents.
#[test]
fn a_name_that_is_not_a_builtin_gets_no_suggestion() {
    let dir = dir("other");
    let source = write(
        &dir,
        "var xs: List<Int64> = [1];\nprint(int_text(xs.size()));\n",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(&source)
        .output()
        .expect("the yev binary should run");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the call is refused: {err}");
    assert!(err.contains("has no method `size`"), "{err}");
    assert!(
        !err.contains("write `"),
        "no suggestion for an invented name: {err}"
    );
}

/// A method that resolves in the checker and cannot be lowered is refused by the build, in every
/// position: the statement form and the form whose result lands in a typed position both reach
/// `YEV5016`, and neither is typed as its receiver.
#[test]
fn a_resolved_method_that_cannot_be_lowered_is_refused_in_both_positions() {
    let dir = dir("items");
    for (name, source) in [
        ("statement", "var xs: List<Int64> = [1];\nxs.items();\n"),
        (
            "typed",
            "var xs: List<Int64> = [1];\nlet y: List<Int64> = xs.items();\nprint(int_text(len(y)));\n",
        ),
    ] {
        let path = write(&dir, source);
        let check = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("check")
            .arg(&path)
            .output()
            .expect("the yev binary should run");
        assert!(
            check.status.success(),
            "{name}: the checker accepts a method call it resolves: {}",
            String::from_utf8_lossy(&check.stderr)
        );
        let build = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("build")
            .arg(&path)
            .arg("-o")
            .arg(dir.join(format!("{name}.bin")))
            .output()
            .expect("the yev binary should run");
        let err = String::from_utf8_lossy(&build.stderr);
        assert!(!build.status.success(), "{name}: the build refuses it: {err}");
        assert!(
            err.contains("YEV5016"),
            "{name}: the refusal names the lowering: {err}"
        );
    }
}

/// An assignment that does not type-check is a type error, and it says so: `xs.items()` answers a
/// list, so `let y: Int64 = xs.items();` is `YEV3016` and not a method refusal. The two diagnostics
/// are different questions and the compiler answers the one that is true.
#[test]
fn a_list_assigned_to_an_int_is_a_type_error() {
    let dir = dir("typed-wrong");
    let path = write(
        &dir,
        "var xs: List<Int64> = [1];\nlet y: Int64 = xs.items();\n",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(&path)
        .output()
        .expect("the yev binary should run");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the assignment is refused: {err}");
    assert!(
        err.contains("YEV3016"),
        "the refusal is the type error: {err}"
    );
    assert!(err.contains("List<Int64>"), "{err}");
}
