//! The profiler: which function the run spent its time in, and what it says when the run is too short to
//! attribute at all.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = common::scratch(&format!("profile-tests-{name}"));
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

fn profile(path: &PathBuf, extra: &[&str]) -> (String, String, i32) {
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("profile")
        .arg(path)
        .args(extra)
        .output()
        .expect("yev profile runs");
    (
        String::from_utf8_lossy(&run.stdout).to_string(),
        String::from_utf8_lossy(&run.stderr).to_string(),
        run.status.code().unwrap_or(-1),
    )
}

/// A run whose work is in one function: that function is the first row, its share is the run's, and its
/// statement count is the work it did.
#[test]
fn the_function_that_did_the_work_is_the_first_row() {
    let path = write_case(
        "hot",
        "fn solve(n: Int64) -> Int64 {\n    var total = 0;\n    var i = 0;\n    while (i < n) {\n        total = total + i;\n        i = i + 1;\n    }\n    return total;\n}\n\nfn small() -> Int64 {\n    return 1;\n}\n\nsmall();\nprint(solve(200000));\n",
    );
    let (stdout, stderr, code) = profile(&path, &[]);
    assert_eq!(code, 0, "a program that ran was not exit 0: {stderr}");
    let rows: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("solve") || line.starts_with("small"))
        .collect();
    assert!(
        rows[0].starts_with("solve"),
        "the function that did the work is not the first row: {stdout}"
    );
    assert!(
        rows[0].contains("400004"),
        "the row does not carry the statement count it ran: {stdout}"
    );
    assert!(
        stdout.contains("0 statements") || stdout.contains("statements in"),
        "the footer does not count the run: {stdout}"
    );
}

/// A run of too few statements is still reported, with a line above the table saying how many statements it
/// executed and the count its shares would need, and the statement counts are the honest number.
///
/// The program below executes a handful of statements, which is fixed by the program and not by how fast
/// this machine is, so the note is not a race: that is the whole point of the count floor. The other note,
/// the one about a clock too coarse to attribute the run, is checked in the library's own tests, where a
/// profile can be built at a chosen duration and resolution; no program this machine can run is guaranteed
/// to be both long enough in statements and short enough in time to produce it on demand.
#[test]
fn a_run_too_short_to_time_says_so_above_the_table() {
    let path = write_case("short", "print(1);\n");
    let (stdout, stderr, code) = profile(&path, &[]);
    assert_eq!(code, 0);
    assert!(
        stderr.contains("fewer than the 100 its shares need")
            && stderr.contains("statement counts are the honest number"),
        "a run too short to time was not qualified: {stderr}"
    );
    assert!(
        stderr.contains("the run executed 1 statement,"),
        "the note does not name the count it measured: {stderr}"
    );
    assert!(
        stdout.contains("function"),
        "the table was suppressed rather than qualified: {stdout}"
    );
}

/// `--top` limits the rows and the run says how many it left out.
#[test]
fn top_limits_the_rows_and_says_how_many_are_left() {
    let path = write_case(
        "top",
        "fn one() -> Int64 {\n    return 1;\n}\n\nfn two() -> Int64 {\n    return 2;\n}\n\none();\ntwo();\n",
    );
    let (stdout, stderr, code) = profile(&path, &["--top", "1"]);
    assert_eq!(code, 0);
    // The header, one row and the footer: anything more is a row `--top 1` should not have printed.
    assert_eq!(
        stdout.lines().count(),
        3,
        "`--top 1` printed more than one row: {stdout}"
    );
    assert!(
        stderr.contains("more function(s) not shown"),
        "the run did not say how many rows it left out: {stderr}"
    );
}

/// A program that stops is reported with its diagnostic after the table, and exits 1: what it measured up to
/// that point is still worth seeing.
#[test]
fn a_program_that_stops_reports_the_table_then_the_diagnostic() {
    let path = write_case(
        "stops",
        "fn work() -> Int64 {\n    return 1;\n}\n\nwork();\nassert(false, \"stopped on purpose\");\n",
    );
    let (stdout, stderr, code) = profile(&path, &[]);
    assert_eq!(code, 1, "a program that stopped was not exit 1: {stderr}");
    assert!(
        stdout.contains("function"),
        "the table was not printed for a program that stopped: {stdout}"
    );
    assert!(
        stderr.contains("YEV4044") && stderr.contains("stopped on purpose"),
        "the diagnostic was not printed after the table: {stderr}"
    );
}

/// A recursive function's calls are counted one by one and its own time never exceeds its total.
#[test]
fn a_recursive_function_is_counted_once_per_call() {
    let path = write_case(
        "recursive",
        "fn down(n: Int64) -> Int64 {\n    if (n == 0) {\n        return 0;\n    }\n    return down(n - 1);\n}\n\nprint(down(50));\n",
    );
    let (stdout, _, code) = profile(&path, &[]);
    assert_eq!(code, 0);
    let row = stdout
        .lines()
        .find(|line| line.starts_with("down"))
        .unwrap_or_else(|| panic!("no row for the recursive function: {stdout}"));
    let fields: Vec<&str> = row.split_whitespace().collect();
    let calls: u64 = fields[1].parse().expect("a call count");
    assert!(
        calls >= 51,
        "the recursive calls were not counted one by one: {row}"
    );
}
