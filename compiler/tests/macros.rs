//! A macro is a rewrite with an end: the expansion is bounded, and the bound is a diagnostic
//! rather than a build that runs for ever (part 14 §14.2).

use std::path::PathBuf;
use std::process::Command;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the repository")
        .to_path_buf()
}

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from("/tmp/yev-macro-tests");
    std::fs::create_dir_all(&directory).expect("a place to write the case");
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

/// A program that expands more calls than the limit is stopped with a diagnostic, and the build
/// does not run for ever: the file has more calls than a person would write by hand, which is the
/// point of a limit.
#[test]
fn a_program_is_stopped_at_the_number_of_expansions_it_may_make() {
    let mut source = String::from("macro one($v) {\n    $v\n}\n\n");
    for _ in 0..5000 {
        source.push_str("print(one!(1));\n");
    }
    let path = write_case("many", &source);
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(&path)
        .current_dir(workspace())
        .output()
        .expect("yev check runs");
    assert!(!output.status.success(), "the program is refused");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("error[YEV3164]:"),
        "the expansion limit is the reason: {stderr}"
    );
}

/// A macro that expands into itself is stopped at the depth limit instead of expanding until the
/// process dies.
#[test]
fn a_macro_that_reaches_itself_is_stopped_at_a_depth() {
    let path = write_case(
        "again",
        "macro again($v) {\n    again!($v)\n}\n\nprint(again!(1));\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(&path)
        .current_dir(workspace())
        .output()
        .expect("yev check runs");
    assert!(!output.status.success(), "the program is refused");
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("error[YEV3162]:"));
}
