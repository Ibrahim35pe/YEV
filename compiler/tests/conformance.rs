//! The conformance suite.
//!
//! Every rule the specification states has to be a program that passes or fails
//! in a stated way, or it is a sentence nobody can check. This suite is that
//! contract: `tests/conformance/cases/` holds one `.yev` program per case, and
//! each one is paired with either
//!
//! - `<name>.out`, the exact standard output of a program that must run, or
//! - `<name>.err`, the diagnostic a program must be rejected with: its stable
//!   code, the line and column it points at, and its message.
//!
//! A case with no expectation, a case with both, or an expectation with no case
//! is a failure of the suite itself, not of the compiler: the suite is only
//! worth something if every file in it is accounted for.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "common/mod.rs"]
mod common;

use yev::source::Source;

/// The directory holding the cases.
fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases")
}

/// The prefix a case used to write its files under, kept for the substitution below.
///
/// A case program names its files by path, and the suite runs every program several times, two of
/// those runs at once: a path in the source would be one file every execution shares, so one
/// execution's `create` can truncate it between another's write and read, and a file an earlier run
/// left behind can answer a read that this run never wrote. The corpus answers that by naming its
/// files relatively, so the run's directory decides where they land; the prefix stays for the cases
/// that still write one, and a case that names any other absolute path in `/tmp` is refused rather
/// than left to race or to read what is already there (part 11 §11.5).
const CASE_PATH_PREFIX: &str = "/tmp/yev-conformance-";

/// A directory for one execution of one case, removed when it is dropped: a panic in the middle of
/// a case leaves nothing behind. A run that is killed cannot remove the directory it was in, so a
/// stale one can be left in `/tmp`; the name mixes a nanosecond value with the process number, so
/// no later execution picks the same name and reads what it wrote (part 11 §11.5).
struct CaseDirectory(String);

impl CaseDirectory {
    /// The directory as a path, with the trailing separator a program writes after.
    fn path(&self) -> &str {
        &self.0
    }
}

impl Drop for CaseDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A directory for one execution of one case, the same length as `CASE_PATH_PREFIX` so every line
/// of a program keeps the columns it had: a diagnostic points at the same place with and without
/// the replacement, which is what lets a `.err` case name a path at all. The name carries a value
/// that is not a process number alone, so two runs on one machine cannot pick the same one - and the
/// process number is folded into the low half the mask keeps, so it is in the name rather than above it.
fn case_directory() -> CaseDirectory {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let run = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u64;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos() as u64)
        .unwrap_or(0);
    // The process id is folded into the low half rather than shifted above the mask: `pid << 32`
    // and `& 0xffff_ffff` kept bits 0..31, so the id contributed nothing and two processes with the
    // same clock and counter picked the same directory (measured: pids 1111 and 2222 both gave
    // `yevrun-075bcd12`). Folding keeps the id in the name the mask keeps.
    let mixed = ((std::process::id() as u64) << 32) ^ now ^ (run << 7);
    let mixed = mixed ^ (mixed >> 32);
    let path = format!("/tmp/yevrun-{:08x}/", mixed & 0xffff_ffff);
    assert_eq!(path.len(), CASE_PATH_PREFIX.len());
    // A name left behind by an earlier run is not this execution's.
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("a directory for this execution");
    CaseDirectory(path)
}

/// The source of a case, with the files it writes under the directory of this execution.
fn case_source(path: &Path, directory: &CaseDirectory) -> Source {
    let text = fs::read_to_string(path).expect("a case file is readable");
    case_source_text(path, directory, &text)
}

/// The same, for a program the suite writes rather than reads: the checks the suite makes about
/// itself run the same way a case does, so they cannot pass by reading what a case left behind.
fn case_source_text(path: &Path, directory: &CaseDirectory, text: &str) -> Source {
    let text = text.replace(CASE_PATH_PREFIX, directory.path());
    // Every absolute path a case names is a file this execution made: a path the suite did not
    // write could be one an earlier run left, or one another execution is writing now. A relative
    // path is not refused, because the run resolves it against the directory it was given, so it
    // lands inside this execution's own whatever the program computes it from.
    for builtin in ["open(", "create("] {
        for (at, _) in text.match_indices(builtin) {
            let rest = &text[at + builtin.len()..];
            let Some(rest) = rest.strip_prefix('"') else {
                continue;
            };
            let named = &rest[..rest.find('"').unwrap_or(0)];
            // A relative name is the corpus's rule now: the run resolves it against the directory it
            // was given, so it lands inside this execution's own whatever the program computes it
            // from, and the same case cannot read what another run left. An absolute path has to be
            // inside the directory this execution made, which is the older form the corpus used and
            // the one a case must not reach for.
            assert!(
                name_stays_inside(named, directory.path()),
                "{}: a case names its files inside the directory it runs in, and `{named}` is not \
                 one of them",
                path.display()
            );
            assert!(
                !named.starts_with('/') || named.starts_with(directory.path()),
                "{}: a case names its files relatively, or under {CASE_PATH_PREFIX} and nowhere else, and this one names `{named}`, which is not a file this execution made",
                path.display()
            );
        }
    }
    for (at, _) in text.match_indices("/tmp/") {
        assert!(
            text[at..].starts_with(directory.path()),
            "{}: a case writes its files under {CASE_PATH_PREFIX} and nowhere else in /tmp, because a path the suite did not make for this execution is a file it did not write",
            path.display()
        );
    }
    Source::new(path.to_string_lossy().as_ref(), &text)
}

/// Whether a path a case names stays inside the directory the run was given.
///
/// A relative name resolves against that directory, so it lands inside it - unless it climbs out,
/// which a name with a `..` component does whatever it starts with: `../x`, `a/../../x` and
/// `./../x` all leave, and a check that only asks whether a name is absolute lets all three
/// through. An absolute name has to be inside the directory the suite made for this execution.
fn name_stays_inside(named: &str, directory: &str) -> bool {
    if std::path::Path::new(named)
        .components()
        .any(|component| component == std::path::Component::ParentDir)
    {
        return false;
    }
    !named.starts_with('/') || named.starts_with(directory)
}

/// The diagnostic a failing case must produce.
struct ExpectedError {
    code: String,
    line: usize,
    column: usize,
    message: String,
}

/// Parse a `.err` file: `key: value` lines, with the keys `code`, `line`,
/// `column` and `message`.
fn parse_expected_error(name: &str, text: &str) -> ExpectedError {
    let mut expected = ExpectedError {
        code: String::new(),
        line: 0,
        column: 0,
        message: String::new(),
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "code" => expected.code = value.to_string(),
            "line" => {
                expected.line = value
                    .parse()
                    .unwrap_or_else(|_| panic!("{name}.err: `line` is not a number: {value}"))
            }
            "column" => {
                expected.column = value
                    .parse()
                    .unwrap_or_else(|_| panic!("{name}.err: `column` is not a number: {value}"))
            }
            "message" => expected.message = value.to_string(),
            other => panic!("{name}.err: unknown key `{other}`"),
        }
    }
    assert!(!expected.code.is_empty(), "{name}.err: no `code`");
    assert!(expected.line > 0, "{name}.err: no `line`");
    assert!(expected.column > 0, "{name}.err: no `column`");
    assert!(!expected.message.is_empty(), "{name}.err: no `message`");
    expected
}

/// Run every case and collect what went wrong, so one run reports all of it
/// instead of stopping at the first disagreement.
#[test]
fn the_conformance_suite_passes() {
    let dir = cases_dir();
    let entries =
        fs::read_dir(&dir).unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()));

    let mut cases: Vec<PathBuf> = Vec::new();
    let mut names = BTreeSet::new();
    for entry in entries {
        let path = entry.expect("a readable directory entry").path();
        if common::is_case(&path) {
            let name = path
                .file_stem()
                .expect("a case file has a name")
                .to_string_lossy()
                .to_string();
            assert!(names.insert(name.clone()), "two cases are named `{name}`");
            cases.push(path);
        }
    }
    cases.sort();
    assert!(!cases.is_empty(), "the conformance suite is empty");

    let mut failures: Vec<String> = Vec::new();
    let mut passed = 0usize;

    for path in &cases {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        // A `.notutf8` case is bytes, not text: it exists to prove that the reader
        // refuses a source file that is not UTF-8 (part 06 YEV-LEX-01).
        if path
            .extension()
            .is_some_and(|extension| extension == "notutf8")
        {
            let error_path = dir.join(format!("{name}.err"));
            let expected = parse_expected_error(
                &name,
                &fs::read_to_string(&error_path).expect("an expectation file is readable"),
            );
            match yev::read_source(path) {
                Ok(_) => failures.push(format!(
                    "{name}: expected {}, but the file was read as UTF-8",
                    expected.code
                )),
                Err(diagnostic) => {
                    let mut wrong = Vec::new();
                    if diagnostic.code != expected.code {
                        wrong.push(format!(
                            "code {} (expected {})",
                            diagnostic.code, expected.code
                        ));
                    }
                    if expected.line != 1 || expected.column != 1 {
                        wrong.push(format!(
                            "the expectation points at {}:{}, but a file that cannot be read has no position",
                            expected.line, expected.column
                        ));
                    }
                    if diagnostic.message != expected.message {
                        wrong.push(format!(
                            "message {:?} (expected {:?})",
                            diagnostic.message, expected.message
                        ));
                    }
                    if wrong.is_empty() {
                        passed += 1;
                    } else {
                        failures.push(format!("{name}: {}", wrong.join(", ")));
                    }
                }
            }
            continue;
        }
        let directory = case_directory();
        let source = case_source(path, &directory);
        let mut output = Vec::new();
        let result = yev::run_in(&source, std::path::Path::new(directory.path()), &mut output);

        let error_path = dir.join(format!("{name}.err"));
        let output_path = dir.join(format!("{name}.out"));

        if error_path.exists() && output_path.exists() {
            failures.push(format!(
                "{name}: has both {name}.out and {name}.err; a case expects one outcome"
            ));
            continue;
        }

        if error_path.exists() {
            let expected = parse_expected_error(
                &name,
                &fs::read_to_string(&error_path).expect("an expectation file is readable"),
            );
            match result {
                Ok(()) => failures.push(format!(
                    "{name}: expected {}, but the program ran and printed {:?}",
                    expected.code,
                    String::from_utf8_lossy(&output)
                )),
                Err(diagnostic) => {
                    let (line, column) = source.line_col(diagnostic.span.start);
                    let mut wrong = Vec::new();
                    if diagnostic.code != expected.code {
                        wrong.push(format!(
                            "code {} (expected {})",
                            diagnostic.code, expected.code
                        ));
                    }
                    if line != expected.line || column != expected.column {
                        wrong.push(format!(
                            "position {line}:{column} (expected {}:{})",
                            expected.line, expected.column
                        ));
                    }
                    if diagnostic.message != expected.message {
                        wrong.push(format!(
                            "message {:?} (expected {:?})",
                            diagnostic.message, expected.message
                        ));
                    }
                    if wrong.is_empty() {
                        passed += 1;
                    } else {
                        failures.push(format!("{name}: {}", wrong.join(", ")));
                    }
                }
            }
        } else if output_path.exists() {
            let expected =
                fs::read_to_string(&output_path).expect("an expectation file is readable");
            match result {
                Ok(()) => {
                    let actual = String::from_utf8(output).expect("program output is UTF-8");
                    if actual == expected {
                        passed += 1;
                    } else {
                        failures.push(format!(
                            "{name}: output differs\n  expected: {expected:?}\n  actual:   {actual:?}"
                        ));
                    }
                }
                Err(diagnostic) => failures.push(format!(
                    "{name}: expected the program to run, but it failed with {} at {}: {}",
                    diagnostic.code,
                    {
                        let (line, column) = source.line_col(diagnostic.span.start);
                        format!("{line}:{column}")
                    },
                    diagnostic.message
                )),
            }
        } else {
            failures.push(format!(
                "{name}: no expectation; add {name}.out or {name}.err"
            ));
        }
    }

    if !failures.is_empty() {
        panic!(
            "{} of {} conformance cases failed:\n{}",
            failures.len(),
            cases.len(),
            failures.join("\n")
        );
    }

    assert_eq!(passed, cases.len());
}

/// The isolation is what makes the suite honest on a machine where a previous run left a file
/// behind, so it is checked rather than assumed: the borrowed read passes because the program
/// writes the file it reads, and with that write dropped it must fail. If it still printed what
/// the expectation says, the suite would be reading a file it did not write in this execution.
#[test]
fn a_case_that_does_not_write_what_it_reads_fails() {
    let path = cases_dir().join("a_borrow_reads_a_handle_without_moving_it.yev");
    let text = fs::read_to_string(&path).expect("the case is readable");
    let dropped = text.replace("    write_text(out, \"read through a borrow\");\n", "");
    assert_ne!(dropped, text, "the write is gone from the case");
    let directory = case_directory();
    let source = case_source_text(&path, &directory, &dropped);
    let mut output = Vec::new();
    yev::run_in(&source, std::path::Path::new(directory.path()), &mut output)
        .expect("the program runs, and reads the file it made");
    let expected =
        fs::read_to_string(cases_dir().join("a_borrow_reads_a_handle_without_moving_it.out"))
            .expect("the expectation is readable");
    assert_eq!(
        String::from_utf8_lossy(&output),
        "\n\n",
        "the program made an empty file and read it twice, so both prints are empty"
    );
    assert_ne!(
        String::from_utf8_lossy(&output),
        expected,
        "a case that does not write what it reads printed what was expected, so the suite is reading a file an earlier run left behind"
    );
}

/// Every `.out` and `.err` file belongs to a case. A leftover expectation is a
/// case someone deleted and a rule nobody is checking any more.
#[test]
fn every_expectation_belongs_to_a_case() {
    let dir = cases_dir();
    let mut cases = BTreeSet::new();
    let mut expectations = Vec::new();
    for entry in fs::read_dir(&dir).expect("the cases directory is readable") {
        let path = entry.expect("a readable directory entry").path();
        let stem = path
            .file_stem()
            .expect("every file has a name")
            .to_string_lossy()
            .to_string();
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("yev" | "notutf8") => {
                cases.insert(stem);
            }
            Some("out" | "err") => expectations.push((stem, path)),
            _ => {}
        }
    }
    for (stem, path) in expectations {
        assert!(
            cases.contains(&stem),
            "{} has no matching .yev case",
            path.display()
        );
    }
}

/// One program runs on one thread and one queue, so what this sweep can prove is that every
/// program that runs prints the same output on a second execution. It says nothing about two
/// programs running at once: that is the suite's own arrangement and not the language's, and
/// what keeps it honest is that every execution writes in a directory of its own (see
/// `case_directory`). That is the reading the phase's race-detection acceptance item has here,
/// stated as what it is rather than as a race detector (part 13 §13.4.1, §13.4.9).
#[test]
fn every_program_that_runs_produces_the_same_output_twice() {
    let dir = cases_dir();
    let mut cases: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("the cases directory is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| common::is_program(path))
        .collect();
    cases.sort();
    // The sweep has to compare every program that has an expectation, not most of them: the
    // count is taken from the directory, so a case that stops being compared fails the sweep
    // rather than sitting under a floor.
    let expected: usize = fs::read_dir(&dir)
        .expect("the cases directory is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "out"))
        .count();
    let mut failures: Vec<String> = Vec::new();
    let mut compared = 0usize;
    for path in &cases {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        if !dir.join(format!("{name}.out")).exists() {
            continue;
        }
        let mut first = Vec::new();
        let mut second = Vec::new();
        let first_directory = case_directory();
        let source = case_source(path, &first_directory);
        yev::run_in(
            &source,
            std::path::Path::new(first_directory.path()),
            &mut first,
        )
        .expect("the case runs");
        drop(first_directory);
        let second_directory = case_directory();
        let source = case_source(path, &second_directory);
        yev::run_in(
            &source,
            std::path::Path::new(second_directory.path()),
            &mut second,
        )
        .expect("the case runs a second time");
        if first != second {
            failures.push(format!(
                "{name}: {:?} then {:?}",
                String::from_utf8_lossy(&first),
                String::from_utf8_lossy(&second)
            ));
        }
        compared += 1;
    }
    assert!(
        failures.is_empty(),
        "these programs printed different output on a second run: {}",
        failures.join("; ")
    );
    assert_eq!(
        compared, expected,
        "the sweep compared {compared} programs and {expected} have an expectation"
    );
}

/// The shapes the review will run against this rule: three that climb out and one absolute path
/// outside the run's directory, refused, and the shapes a case actually uses, accepted.
#[test]
fn a_case_cannot_name_a_file_outside_the_directory_it_runs_in() {
    let directory = "/tmp/yev-conformance-1234-5/";
    for outside in [
        "../x",
        "a/../../x",
        "./../x",
        "/tmp/other.txt",
        "/yev/this/file",
    ] {
        assert!(
            !name_stays_inside(outside, directory),
            "`{outside}` leaves the directory the run was given"
        );
    }
    for inside in [
        "borrow.txt",
        "a/b.txt",
        "./borrow.txt",
        "/tmp/yev-conformance-1234-5/x.txt",
    ] {
        assert!(
            name_stays_inside(inside, directory),
            "`{inside}` stays inside the directory the run was given"
        );
    }
}
