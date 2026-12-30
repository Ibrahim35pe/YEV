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
