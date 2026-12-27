//! What a symbol table written as a list of pairs costs (docs/bootstrap/subset.md).
//!
//! The compiler's source may not use a map, so its symbol table is a list of pairs walked from the
//! front. `bootstrap/cost/lookup.yev` has that shape and nothing else, and these two cases hold the
//! document's two numbers: what a scan of a table the arena can hold answers, and the size at which
//! building the table runs the arena out. The second is the constraint the first is measured under.
//!
//! The probe is built with the same command a reader runs - `yev build` - so the numbers in the
//! document and the numbers here come from one path.

use std::process::Command;

#[path = "common/mod.rs"]
mod common;

const LOOKUP: &str = include_str!("../../bootstrap/cost/lookup.yev");

/// The probe at one size: how many names it builds, and how many scans it does over them.
fn probe(names: i64, lookups: i64) -> String {
    LOOKUP
        .lines()
        .map(|line| {
            if line.starts_with("var names: Int64 = ") {
                format!("var names: Int64 = {names};")
            } else if line.starts_with("var lookups: Int64 = ") {
                format!("var lookups: Int64 = {lookups};")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Builds the probe at one size and runs it, answering its exit code, what it printed and how long
/// the run took.
fn run(names: i64, lookups: i64) -> (Option<i32>, String, std::time::Duration) {
    let directory = std::env::temp_dir().join(format!("yev-cost-{names}-{lookups}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let source = directory.join("lookup.yev");
    std::fs::write(&source, probe(names, lookups)).expect("the probe is written");
    let binary = directory.join("program");
    let built = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        built.status.success(),
        "the probe builds: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let started = std::time::Instant::now();
    let output = Command::new(&binary)
        .current_dir(&directory)
        .output()
        .expect("the program runs");
    let elapsed = started.elapsed();
    let _ = std::fs::remove_dir_all(&directory);
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed, elapsed)
}

#[test]
fn a_table_of_seven_hundred_and_fifty_names_is_scanned_and_answers_the_sum() {
    let (code, printed, elapsed) = run(750, 7_500);
    assert_eq!(code, Some(0), "the run finished: {printed}");
    assert_eq!(
        printed.trim(),
        "5617500",
        "7,500 scans of 750 names answer 10 times the sum of 2i for i in 0..750"
    );
    eprintln!("750 names, 7500 lookups: {} ms", elapsed.as_millis());
}

#[test]
fn a_table_of_a_thousand_names_runs_the_arena_out_while_it_is_built() {
    let (code, printed, _) = run(1_000, 10_000);
    assert_ne!(code, Some(0), "the run stopped: {printed}");
    assert!(
        printed.contains("YEV5029"),
        "the arena is what stopped it: {printed}"
    );
}
