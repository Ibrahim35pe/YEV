//! The self-hosting measurement harness refuses a window it cannot honour, and says why.
//!
//! The harness lives in `tools/selfhost/gate.sh` and is what the self-hosting work is steered by, so
//! its refusals are part of the build: a window that starts past the first function, or that names
//! more functions than the file has, must fail loudly instead of lowering part of the file and
//! reporting a comparison that is missing a function.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate sits under the repository root")
        .to_path_buf()
}

const CASE: &str = "fn pick(flag: Bool, n: Int64) -> String {\n    if (flag) {\n        return \"a\";\n    }\n    return \"b\";\n}\n\nlet start: String = pick(true, 1);\n";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("yev-selfhost-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::write(dir.join("case.yev"), CASE).expect("the case file");
    dir
}

fn gate(dir: &Path, window: &str, walk: &Path) -> Output {
    gate_source(dir, &dir.join("case.yev"), window, walk)
}

fn gate_source(dir: &Path, source: &Path, window: &str, walk: &Path) -> Output {
    std::fs::write(dir.join("window.txt"), window).expect("the window");
    Command::new("bash")
        .arg(root().join("tools/selfhost/gate.sh"))
        .arg(source)
        .arg(walk)
        .arg(dir)
        .env("YEV", env!("CARGO_BIN_EXE_yev"))
        .output()
        .expect("the harness runs")
}

#[test]
fn a_window_that_starts_past_zero_is_refused() {
    let dir = scratch("past-zero");
    let out = gate(&dir, "1\n1\n", &root().join("bootstrap/lower/lower.yev"));
    assert!(!out.status.success(), "a window starting at 1 must fail");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("window starts at 1"),
        "the refusal names the window: {stderr}"
    );
}

#[test]
fn a_window_past_the_end_is_refused() {
    let dir = scratch("past-end");
    let out = gate(&dir, "0\n9\n", &root().join("bootstrap/lower/lower.yev"));
    assert!(
        !out.status.success(),
        "a window of nine in a one-function file must fail"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("the file lowers"),
        "the refusal says how many functions the file lowers: {stderr}"
    );
}

#[test]
fn the_compiler_source_lowers_and_compares() {
    let dir = scratch("self");
    let source = root().join("bootstrap/lower/lower.yev");
    let out = gate_source(&dir, &source, "0\n61\n", &source);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("identical"),
        "the self-hosting run reports the comparison: {stdout}"
    );
    assert!(
        stdout.contains("declared 60, lowered 61"),
        "the tree declares 60 functions and the entry point is the sixty-first: {stdout}"
    );
}

#[test]
fn a_whole_file_window_runs_and_compares() {
    let dir = scratch("whole");
    let out = gate(&dir, "0\n1\n", &root().join("bootstrap/lower/lower.yev"));
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("identical"),
        "the run reports the comparison: {stdout}"
    );
}
