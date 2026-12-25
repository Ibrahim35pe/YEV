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

use yev::source::Source;

/// The directory holding the cases.
fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases")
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
        if path
            .extension()
            .is_some_and(|extension| extension == "yev" || extension == "notutf8")
        {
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
        let text = fs::read_to_string(path).expect("a case file is readable");
        let source = Source::new(path.to_string_lossy().as_ref(), &text);
        let mut output = Vec::new();
        let result = yev::run(&source, &mut output);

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

/// The build is one thread and one queue, so a case program cannot race with itself: what
/// this sweep can prove is that every program that runs prints the same output on a second
/// run. That is the reading the phase's race-detection acceptance item has here, and it is
/// stated as what it is rather than as a race detector (part 13 §13.4.1, §13.4.9).
#[test]
fn every_program_that_runs_produces_the_same_output_twice() {
    let dir = cases_dir();
    let mut cases: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("the cases directory is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "yev"))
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
        let text = fs::read_to_string(path).expect("a case file is readable");
        let mut first = Vec::new();
        let mut second = Vec::new();
        let source = Source::new(path.to_string_lossy().as_ref(), &text);
        yev::run(&source, &mut first).expect("the case runs");
        let source = Source::new(path.to_string_lossy().as_ref(), &text);
        yev::run(&source, &mut second).expect("the case runs a second time");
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
