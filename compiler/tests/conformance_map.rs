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

/// The rules one part states, in the order it states them: a rule is a bolded
/// identifier such as `**YEV-TYPE-06.**`.
fn rules_in(relative: &str, prefix: &str) -> BTreeSet<String> {
    let text = read(relative);
    let mut rules = BTreeSet::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find(&format!("**{prefix}")) {
        let after = &rest[start + 2..];
        // A rule is written `**YEV-OBJ-09.**` or `**YEV-OBJ-09 (what a trait
        // declares).**`: the identifier runs up to the first character that cannot
        // be part of one.
        let id: String = after
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
            .collect();
        rules.insert(id);
        rest = &after[1..];
    }
    rules
}

/// The rules part 06 states, in the order it states them.
fn rules_in_part_06() -> BTreeSet<String> {
    rules_in("docs/spec/06-lexical-structure.md", "YEV-LEX-")
}

/// The rules part 07 states, in the order it states them.
fn rules_in_part_07() -> BTreeSet<String> {
    rules_in("docs/spec/07-types-and-values.md", "YEV-TYPE-")
}

/// The rules part 08 states, in the order it states them.
fn rules_in_part_08() -> BTreeSet<String> {
    rules_in("docs/spec/08-functions-and-expressions.md", "YEV-FN-")
}

/// The rules part 09 states, in the order it states them.
fn rules_in_part_09() -> BTreeSet<String> {
    rules_in("docs/spec/09-object-model.md", "YEV-OBJ-")
}

/// The rules part 12 states, in the order it states them.
fn rules_in_part_12() -> BTreeSet<String> {
    rules_in("docs/spec/12-errors-and-contracts.md", "YEV-ERR-")
}

/// The rules part 10 states, in the order it states them.
fn rules_in_part_10() -> BTreeSet<String> {
    rules_in("docs/spec/10-control-flow-and-patterns.md", "YEV-FLOW-")
}

/// The rules the map puts in its table of rules no program can yet exercise, read
/// from the table's first column. `heading` names the section that table is under.
fn rules_without_cases(heading: &str, prefix: &str) -> BTreeSet<String> {
    let text = read("docs/spec/conformance/README.md");
    let section = text.split(heading).nth(1).unwrap_or_default();
    let mut rules = BTreeSet::new();
    for line in section.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let first = line.split('|').nth(1).unwrap_or_default().trim();
        if first.starts_with(prefix) {
            rules.insert(first.to_string());
        }
    }
    rules
}

/// The rules of part 07 the map puts in its table of rules no program can yet
/// exercise.
fn rules_without_cases_in_part_07() -> BTreeSet<String> {
    rules_without_cases(
        "## The rules of part 07 that no program can yet exercise",
        "YEV-TYPE-",
    )
}

/// The rules of part 10 the map puts in its table of rules no program can yet
/// exercise.
fn rules_without_cases_in_part_10() -> BTreeSet<String> {
    rules_without_cases(
        "## The rules of part 10 that no program can yet exercise",
        "YEV-FLOW-",
    )
}

/// The rules of part 08 the map puts in its table of rules no program can yet
/// exercise.
fn rules_without_cases_in_part_08() -> BTreeSet<String> {
    rules_without_cases(
        "## The rules of part 08 that no program can yet exercise",
        "YEV-FN-",
    )
}

/// The rules of part 09 the map puts in its table of rules no program can yet
/// exercise.
fn rules_without_cases_in_part_09() -> BTreeSet<String> {
    rules_without_cases(
        "## The rules of part 09 that no program can yet exercise",
        "YEV-OBJ-",
    )
}

/// The rules of part 12 the map puts in its table of rules no program can yet exercise.
fn rules_without_cases_in_part_12() -> BTreeSet<String> {
    rules_without_cases(
        "## The rules of part 12 that no program can yet exercise",
        "YEV-ERR-",
    )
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
    // The table of rules no program can yet exercise lists rule names too, and it
    // is not a table of checks.
    let text = text
        .split("## The rules of part 07 that no program can yet exercise")
        .next()
        .unwrap_or_default()
        .to_string();
    let text = text
        .split("## The rules of part 10 that no program can yet exercise")
        .next()
        .unwrap_or_default()
        .to_string();
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !(line.starts_with("| YEV-LEX-")
            || line.starts_with("| YEV-TYPE-")
            || line.starts_with("| YEV-FLOW-")
            || line.starts_with("| YEV-FN-")
            || line.starts_with("| YEV-OBJ-")
            || line.starts_with("| YEV-ERR-"))
        {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        // Part 06's rows carry five columns and part 07's carry four; the checks
        // are the last two in either shape.
        assert!(
            cells.len() == 5 || cells.len() == 6,
            "the map row `{line}` has {} cells",
            cells.len()
        );
        let positive = cells[cells.len() - 3];
        let negative = cells[cells.len() - 2];
        rows.push(Row {
            rule: cells[1].to_string(),
            positive: checks_in(cells[1], "positive", positive),
            negative: checks_in(cells[1], "negative", negative),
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
    let rows: Vec<Row> = rows()
        .into_iter()
        .filter(|row| row.rule.starts_with("YEV-LEX-"))
        .collect();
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
fn the_map_names_every_rule_of_part_07() {
    let stated = rules_in_part_07();
    assert!(
        !stated.is_empty(),
        "part 07 states no rules the map could name"
    );
    let mapped: BTreeSet<String> = rows()
        .iter()
        .map(|row| row.rule.clone())
        .filter(|rule| rule.starts_with("YEV-TYPE-"))
        .collect();
    let without_cases = rules_without_cases_in_part_07();
    let mut missing: Vec<&String> = stated
        .difference(&mapped)
        .filter(|rule| !without_cases.contains(*rule))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "rules of part 07 with no map row and no stated gap: {missing:?}"
    );
    for rule in &without_cases {
        assert!(
            stated.contains(rule),
            "the gap table names {rule}, which part 07 does not state"
        );
        assert!(
            !mapped.contains(rule),
            "{rule} is in both the map and the gap table"
        );
    }
    let extra: Vec<&String> = mapped.difference(&stated).collect();
    assert!(
        extra.is_empty(),
        "map rows for rules part 07 no longer states: {extra:?}"
    );
}

#[test]
fn the_map_names_every_rule_of_part_10() {
    let stated = rules_in_part_10();
    assert!(
        !stated.is_empty(),
        "part 10 states no rules the map could name"
    );
    let mapped: BTreeSet<String> = rows()
        .iter()
        .map(|row| row.rule.clone())
        .filter(|rule| rule.starts_with("YEV-FLOW-"))
        .collect();
    let without_cases = rules_without_cases_in_part_10();
    let mut missing: Vec<&String> = stated
        .difference(&mapped)
        .filter(|rule| !without_cases.contains(*rule))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "rules of part 10 with no map row and no stated gap: {missing:?}"
    );
    for rule in &without_cases {
        assert!(
            stated.contains(rule),
            "the gap table names {rule}, which part 10 does not state"
        );
        assert!(
            !mapped.contains(rule),
            "{rule} is in both the map and the gap table"
        );
    }
    let extra: Vec<&String> = mapped.difference(&stated).collect();
    assert!(
        extra.is_empty(),
        "map rows for rules part 10 no longer states: {extra:?}"
    );
}

/// The claim the map makes for one part: every rule it states has a row with both
/// sides named, and every rule in the gap table is one the part still states and no
/// row covers.
fn the_map_covers(
    part: &str,
    prefix: &str,
    stated: BTreeSet<String>,
    without_cases: BTreeSet<String>,
) {
    assert!(
        !stated.is_empty(),
        "{part} states no rules the map could name"
    );
    let mapped: BTreeSet<String> = rows()
        .iter()
        .map(|row| row.rule.clone())
        .filter(|rule| rule.starts_with(prefix))
        .collect();
    let mut missing: Vec<&String> = stated
        .difference(&mapped)
        .filter(|rule| !without_cases.contains(*rule))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "rules of {part} with no map row and no stated gap: {missing:?}"
    );
    for rule in &without_cases {
        assert!(
            stated.contains(rule),
            "the gap table names {rule}, which {part} does not state"
        );
        assert!(
            !mapped.contains(rule),
            "{rule} is in both the map and the gap table"
        );
    }
    let extra: Vec<&String> = mapped.difference(&stated).collect();
    assert!(
        extra.is_empty(),
        "map rows for rules {part} no longer states: {extra:?}"
    );
}

#[test]
fn the_map_names_every_rule_of_part_08() {
    the_map_covers(
        "part 08",
        "YEV-FN-",
        rules_in_part_08(),
        rules_without_cases_in_part_08(),
    );
}

#[test]
fn the_map_names_every_rule_of_part_09() {
    the_map_covers(
        "part 09",
        "YEV-OBJ-",
        rules_in_part_09(),
        rules_without_cases_in_part_09(),
    );
}

#[test]
fn the_map_names_every_rule_of_part_12() {
    the_map_covers(
        "part 12",
        "YEV-ERR-",
        rules_in_part_12(),
        rules_without_cases_in_part_12(),
    );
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
