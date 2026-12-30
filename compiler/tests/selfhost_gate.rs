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
    let out = gate_source(&dir, &source, "0\n62\n", &source);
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
        stdout.contains("declared 61, lowered 62"),
        "the tree declares 61 functions and the entry point is the sixty-second: {stdout}"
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

/// A loop whose body is an `if`/`else if`/`else` chain with one assignment in each arm: the loop
/// carries three names, and the reference declares each of them between the arms.
const CARRIED: &str = "fn count(n: Int64) -> Int64 {\n    var a: Int64 = 0;\n    var b: Int64 = 0;\n    var c: Int64 = 0;\n    var i: Int64 = 0;\n    while (i < n) {\n        if (i == 1) {\n            a = a + 1;\n        } else if (i == 2) {\n            b = b + 1;\n        } else {\n            c = c + 1;\n        }\n        i = i + 1;\n    }\n    return a + b + c;\n}\n\nlet start: Int64 = count(3);\n";

#[test]
fn a_name_a_loop_carries_is_declared_where_the_reference_declares_it() {
    let dir = scratch("carried-locals");
    std::fs::write(dir.join("case.yev"), CARRIED).expect("the case file");
    let out = gate(&dir, "0\n2\n", &root().join("bootstrap/lower/lower.yev"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the harness runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("identical 2 of 2"),
        "both functions match the reference: {stdout}"
    );
    assert!(
        stdout.contains("total diff lines 0"),
        "no line differs: {stdout}"
    );
}

/// An `if` with no `else` of its own followed in the next function by an `if` that has one, and an
/// `if`/`else` whose arms both leave the function: the else search stays inside its own `if`, and a
/// join no arm reaches is not written at all.
const NO_ELSE: &str = "fn first(n: Int64) -> Int64 {\n    if (n > 0) {\n        return n;\n    }\n    return 0;\n}\n\nfn second(n: Int64) -> Int64 {\n    if (n > 0) {\n        return 1;\n    } else {\n        return 2;\n    }\n}\n\nlet start: Int64 = first(1) + second(2);\n";

#[test]
fn a_join_no_arm_reaches_is_not_written_and_the_else_search_stays_inside_its_if() {
    let dir = scratch("no-else");
    std::fs::write(dir.join("case.yev"), NO_ELSE).expect("the case file");
    let out = gate(&dir, "0\n3\n", &root().join("bootstrap/lower/lower.yev"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the harness runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("identical 3 of 3"),
        "every function matches the reference: {stdout}"
    );
    assert!(
        stdout.contains("total diff lines 0"),
        "no line differs: {stdout}"
    );
}

/// A loop whose body is an `if` with a nested `if` that has an `else`: the else arm belongs to the
/// inner `if`, and an outer `if` that takes it for its own walks its arm from inside the then arm.
const NESTED_ELSE: &str = "fn h(lines: List < String >) -> Int64 {\n    var a: Int64 = 0;\n    var b: Int64 = 0;\n    var i: Int64 = 0;\n    while (i < len(lines)) {\n        if (i > 0) {\n            if (i == 1) {\n                a = a + 1;\n            } else {\n                b = b + 1;\n            }\n        }\n        i = i + 1;\n    }\n    return a + b;\n}\n\nlet start: Int64 = h([\"x\", \"y\"]);\n";

#[test]
fn an_outer_if_does_not_take_a_nested_ifs_else_arm() {
    let dir = scratch("nested-else");
    std::fs::write(dir.join("case.yev"), NESTED_ELSE).expect("the case file");
    let out = gate(&dir, "0\n2\n", &root().join("bootstrap/lower/lower.yev"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the harness runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("identical 2 of 2"),
        "both functions match the reference: {stdout}"
    );
    assert!(
        stdout.contains("total diff lines 0"),
        "no line differs: {stdout}"
    );
}

/// A short-circuit whose right side opens blocks of its own. `&&` parses right-deep, so
/// `a && (b && c)` gives the right operand a block pair of its own, reserved after the outer join. The walk returned `join + 1` as the free block number, which is below the blocks the
/// right side reserved, so the `if` that followed numbered its arms from inside that range: the same
/// ids twice, and a `phi` naming a block a value never came from. Watched failing before the fix -
/// this source gave `identical 1 of 2` with `block 2` and `block 3` each written twice.
const SHORT_CIRCUIT: &str = "fn chained(a: Bool, b: Bool, c: Bool, d: Bool) -> Int64 {\n    var n: Int64 = 0;\n    if (a && (b && c)) {\n        n = n + 1;\n    }\n    if (d) {\n        n = n + 2;\n    }\n    return n;\n}\n\nlet start: Int64 = chained(true, false, true, false);\n";

#[test]
fn a_short_circuits_right_side_does_not_renumber_the_next_construct() {
    let dir = scratch("short-circuit");
    std::fs::write(dir.join("case.yev"), SHORT_CIRCUIT).expect("the case file");
    let out = gate(&dir, "0\n2\n", &root().join("bootstrap/lower/lower.yev"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the harness runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("identical 2 of 2"),
        "both functions match the reference: {stdout}"
    );
    assert!(
        stdout.contains("total diff lines 0"),
        "no line differs: {stdout}"
    );
}

/// The same shape through `||`, whose arms are swapped in the form: the right operand is the block
/// reached when the left did not decide, and the join is the block that says the answer is `true`.
/// The free number and the phi incoming are the same two places, and a swap that only fixed `&&`
/// would leave this one numbering the next construct from inside the short-circuit's range.
const OR_SHORT_CIRCUIT: &str = "fn pick(a: Bool, b: Bool, c: Bool, d: Bool) -> Int64 {\n    var n: Int64 = 0;\n    if (a || (b || c)) {\n        n = n + 1;\n    }\n    if (d) {\n        n = n + 2;\n    }\n    return n;\n}\n\nlet start: Int64 = pick(true, false, false, true);\n";

#[test]
fn a_short_circuit_or_with_a_nested_right_side_numbers_like_the_reference() {
    let dir = scratch("or-short-circuit");
    std::fs::write(dir.join("case.yev"), OR_SHORT_CIRCUIT).expect("the case file");
    let out = gate(&dir, "0\n2\n", &root().join("bootstrap/lower/lower.yev"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the harness runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("identical 2 of 2"),
        "both functions match the reference: {stdout}"
    );
    assert!(
        stdout.contains("total diff lines 0"),
        "no line differs: {stdout}"
    );
}

/// A module whose statements are split around a function. The tree puts the module's `let` constants
/// first, then every function, then the statements written after them, so a walk that takes the
/// tree's order stops at the first function and writes `main` in part - the constants and a `return`,
/// with the two statements that follow the function missing. Watched failing before the fix: this
/// source gave `identical 1 of 2`, `main` 5 lines against the oracle's 9, 14 diff lines.
const SPLIT_AROUND_A_FUNCTION: &str = "let greeting: String = \"hi\";\n\nfn pick(n: Int64) -> Int64 {\n    return n + 1;\n}\n\nlet answer: Int64 = pick(1);\nlet echo: String = greeting;\n";

#[test]
fn a_modules_statements_are_walked_in_source_order_not_tree_order() {
    let dir = scratch("split-around-a-function");
    std::fs::write(dir.join("case.yev"), SPLIT_AROUND_A_FUNCTION).expect("the case file");
    let out = gate(&dir, "0\n2\n", &root().join("bootstrap/lower/lower.yev"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the harness runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("identical 2 of 2"),
        "both functions match the reference: {stdout}"
    );
    assert!(
        stdout.contains("total diff lines 0"),
        "no line differs: {stdout}"
    );
}

/// A handle opened at the top level of the module. The `release` that closes it and the bare `return`
/// that ends `main` carry the range of the last thing lowered, which is the path that was opened -
/// not the `open` call's own range. Watched failing before the fix: `release v1 close true 67..94`
/// where the oracle says `72..93`, 10 diff lines.
const OPENED_HANDLE: &str = "fn helper(n: Int64) -> Int64 {\n    return n;\n}\n\nlet handle: File = open(\"/yev/lower/tree.txt\");\n";

#[test]
fn a_release_carries_the_range_of_the_path_it_opened() {
    let dir = scratch("opened-handle");
    std::fs::write(dir.join("case.yev"), OPENED_HANDLE).expect("the case file");
    let out = gate(&dir, "0\n2\n", &root().join("bootstrap/lower/lower.yev"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the harness runs: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("identical 2 of 2"),
        "both functions match the reference: {stdout}"
    );
    assert!(
        stdout.contains("total diff lines 0"),
        "no line differs: {stdout}"
    );
}
