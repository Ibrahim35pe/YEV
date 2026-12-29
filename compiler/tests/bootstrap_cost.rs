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
    run_with_arena(names, lookups, None)
}

/// The same run, with the arena named rather than defaulted.
fn run_with_arena(
    names: i64,
    lookups: i64,
    arena: Option<&str>,
) -> (Option<i32>, String, std::time::Duration) {
    let directory = common::scratch(&format!("cost-{names}-{lookups}"));
    let source = directory.join("lookup.yev");
    std::fs::write(&source, probe(names, lookups)).expect("the probe is written");
    let binary = directory.join("program");
    let mut command = Command::new(env!("CARGO_BIN_EXE_yev"));
    command.arg("build").arg(&source).arg("-o").arg(&binary);
    if let Some(arena) = arena {
        command.arg("--arena-bytes").arg(arena);
    }
    let built = command.output().expect("the compiler runs");
    assert!(
        built.status.success(),
        "the probe builds: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let started = std::time::Instant::now();
    let output = common::output(&binary, Some(&directory)).expect("the program runs");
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

/// The law the table is built under, measured at two sizes rather than one.
///
/// A list built by `push` costs n²/2 × the entry's bytes in the arena when every push copies, and
/// the table used to stop at 1,000 entries for that reason. A push whose list is uniquely owned now
/// grows it where it is (`compiler/src/unique.rs`), so the same table is linear: measured on this
/// machine with the default 8,388,608-byte arena, 2,000 entries build and scan (twice the size that
/// used to stop), 160,000 build and scan, and 165,000 stop with `YEV5029` - the ceiling moved from a
/// thousand to a hundred and sixty thousand, and the shape of the curve changed from quadratic to
/// linear rather than the constant moving.
///
/// Growing where it is costs a reserve: a list keeps the end of its block and reserves room to grow,
/// and the copy that first gives it room reserves twice the length, or four entries when that is
/// more, so a table of n entries holds up to 2n entries' worth of room at the end of the build. That
/// is why the ceiling is 160,000 and not the 400,000 the same build reached before the reserve
/// existed: the run is still linear, and the constant roughly doubled. The four-entry floor is what
/// the copying count chose - with no floor the lowering's own tree copied 15,427,892 times and needed
/// between 1,152 and 1,280 MiB; with a floor of four it copied 6,657,563 times and needed between 832
/// and 896 MiB; with a floor of eight it copied 6,302,267 times and needed more, because a floor
/// costs every small list its room. The 200,000 case is measured with the arena that reserve needs
/// named on the command line, because at the default arena that size now stops - and that it stops
/// there is the law, not a regression to hide by raising the default.
///
/// Two sizes, because one size cannot tell a law from a constant: 2,000 is twice the old stop and
/// 200,000 is a hundred times it, and both fit an arena the old law filled at a thousand.
#[test]
fn a_table_of_two_thousand_names_is_built_and_scanned() {
    let (code, printed, elapsed) = run(2_000, 10_000);
    assert_eq!(code, Some(0), "the run finished: {printed}");
    assert_eq!(printed.trim(), "19990000", "10,000 scans of 2,000 names");
    eprintln!("2000 names, 10000 lookups: {} ms", elapsed.as_millis());
}

#[test]
fn a_table_of_two_hundred_thousand_names_is_built_and_scanned() {
    // 200,000 entries reserve up to twice that while the build runs - 400,000 x 24 bytes is 9.6 MB -
    // and the ten scans each read the table rather than copy it, so 32 MiB is the arena this size
    // is measured in rather than the 8 MiB default, which it no longer fits (see the stop test).
    let (code, printed, elapsed) = run_with_arena(200_000, 10, Some("33554432"));
    assert_eq!(code, Some(0), "the run finished: {printed}");
    assert_eq!(printed.trim(), "90", "10 scans of 200,000 names");
    eprintln!("200000 names, 10 lookups: {} ms", elapsed.as_millis());
}

/// Where the build stops at the default arena, measured on both sides of the line.
///
/// The ceiling is a fact about the reserve as much as about the law: the build is linear, and the
/// room it reserves at its last copy is up to twice its length, so the arena it needs is twice the
/// table's own bytes. 160,000 entries answer and 165,000 stop, which is what the block end and the
/// doubling in `Inst::Append`'s copying path predict for a 24-byte entry at 8,388,608 bytes.
#[test]
fn the_build_stops_at_a_hundred_and_sixty_five_thousand_names_at_the_default_arena() {
    let (code, printed, _) = run(160_000, 7);
    assert_eq!(code, Some(0), "160,000 entries fit: {printed}");
    assert_eq!(printed.trim(), "42", "7 scans of 160,000 names");

    let (code, printed, _) = run(165_000, 7);
    assert_eq!(code, Some(1), "165,000 entries stop: {printed}");
    assert!(
        printed.contains("YEV5029"),
        "the stop is the arena, not something else: {printed}"
    );
}
