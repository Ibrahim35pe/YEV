//! The requirement-to-case map.
//!
//! `docs/spec/conformance/README.md` claims that every rule in part 06 §6.1 to
//! §6.3 has a positive and a negative check in the conformance suite. This test is
//! what makes that claim checkable: it reads the specification, reads the table, and
//! fails when the two disagree, when a named case or test does not exist, or when a
//! case sits on the wrong side of its own expectation.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The repository root.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(relative: &str) -> String {
    let path = repo().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// One check named by a cell: a conformance case or a test in this crate.
#[derive(Debug, PartialEq)]
enum Check {
    Case(String),
    Test(String),
}

/// One row of the map: a rule and the checks on each side.
struct Row {
    rule: String,
    positive: Vec<Check>,
    negative: Vec<Check>,
}

/// The rules part 06 states, in the order it states them.
fn rules_in_part_06() -> BTreeSet<String> {
    let text = read("docs/spec/06-lexical-structure.md");
    let mut rules = BTreeSet::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("**YEV-LEX-") {
        let after = &rest[start + 2..];
        let Some(end) = after.find(".**") else { break };
        rules.insert(after[..end].to_string());
        rest = &after[end..];
    }
    rules
}

/// The checks a cell names, as `case: <name>` or `test: <name>` entries.
fn checks_in(rule: &str, side: &str, cell: &str) -> Vec<Check> {
    let mut checks = Vec::new();
    for entry in cell.split(',') {
        let entry = entry.trim();
        let (kind, name) = entry.split_once(':').unwrap_or_else(|| {
            panic!("{rule}: the {side} entry `{entry}` is not `case: name` or `test: name`")
        });
        let name = name.trim();
        assert!(
            !name.is_empty(),
            "{rule}: the {side} entry `{entry}` names nothing"
        );
        match kind.trim() {
            "case" => checks.push(Check::Case(name.to_string())),
            "test" => checks.push(Check::Test(name.to_string())),
            other => panic!("{rule}: `{other}` is not `case` or `test`"),
        }
    }
    assert!(
        !checks.is_empty(),
        "{rule}: the {side} side names no check at all"
    );
    checks
}

/// The rows of the map table.
fn rows() -> Vec<Row> {
    let text = read("docs/spec/conformance/README.md");
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with("| YEV-LEX-") {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        assert_eq!(
            cells.len(),
            6,
            "the map row `{line}` does not have five columns"
        );
        rows.push(Row {
            rule: cells[1].to_string(),
            positive: checks_in(cells[1], "positive", cells[3]),
            negative: checks_in(cells[1], "negative", cells[4]),
        });
    }
    rows
}

/// The names of the tests in this crate's test files.
fn test_names() -> BTreeSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(&dir).expect("the tests directory is readable") {
        let path = entry.expect("a readable entry").path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            let text = fs::read_to_string(&path).expect("a test file is readable");
            for line in text.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("fn ") {
                    if let Some(name) = rest.split('(').next() {
                        names.insert(name.to_string());
                    }
                }
            }
        }
    }
    names
}

#[test]
fn the_map_names_every_rule_and_only_real_rules() {
    let stated = rules_in_part_06();
    let rows = rows();
    assert!(
        !stated.is_empty(),
        "part 06 states no rules the map could name"
    );
    let mapped: BTreeSet<String> = rows.iter().map(|row| row.rule.clone()).collect();
    let missing: Vec<&String> = stated.difference(&mapped).collect();
    assert!(missing.is_empty(), "rules with no map row: {missing:?}");
    let extra: Vec<&String> = mapped.difference(&stated).collect();
    assert!(
        extra.is_empty(),
        "map rows for rules part 06 no longer states: {extra:?}"
    );
    assert_eq!(rows.len(), stated.len(), "a rule is listed twice");
}

#[test]
fn every_named_case_exists_on_the_side_it_is_named() {
    let cases = repo().join("tests/conformance/cases");
    let mut problems = Vec::new();
    for row in rows() {
        for (side, checks) in [("positive", &row.positive), ("negative", &row.negative)] {
            for check in checks {
                let Check::Case(name) = check else { continue };
                let program = [
                    cases.join(format!("{name}.yev")),
                    cases.join(format!("{name}.notutf8")),
                ];
                let accepted = [cases.join(format!("{name}.out"))];
                let rejected = [cases.join(format!("{name}.err"))];
                if !program.iter().any(|path| path.exists()) {
                    problems.push(format!("{}: no case file for `{name}`", row.rule));
                    continue;
                }
                let has_out = accepted.iter().any(|path| path.exists());
                let has_err = rejected.iter().any(|path| path.exists());
                match (side, has_out, has_err) {
                    (_, false, false) => {
                        problems.push(format!("{}: `{name}` has no expectation", row.rule))
                    }
                    ("positive", false, true) => problems.push(format!(
                        "{}: `{name}` is on the positive side but its expectation is a rejection",
                        row.rule
                    )),
                    ("negative", true, false) => problems.push(format!(
                        "{}: `{name}` is on the negative side but it is a program that must run",
                        row.rule
                    )),
                    _ => {}
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "the map and the suite disagree:\n{}",
        problems.join("\n")
    );
}

#[test]
fn every_named_test_exists() {
    let names = test_names();
    let mut missing = Vec::new();
    for row in rows() {
        for check in row.positive.iter().chain(row.negative.iter()) {
            if let Check::Test(name) = check {
                if !names.contains(name) {
                    missing.push(format!("{}: no test named `{name}`", row.rule));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "the map names tests that do not exist: {missing:?}"
    );
}
