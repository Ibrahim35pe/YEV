//! The requirement-to-case map.
//!
//! `docs/spec/conformance/README.md` claims that every rule in part 06 §6.1 to
//! §6.3 has a positive and a negative case in the conformance suite, or a stated
//! reason why it has neither. This test is what makes that claim checkable: it
//! reads the specification, reads the table, and fails when the two disagree or
//! when the table names a case that does not exist.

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

/// One row of the map: a rule, its positive case and its negative case.
struct Row {
    rule: String,
    positive: String,
    negative: String,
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
            positive: cells[3].to_string(),
            negative: cells[4].to_string(),
        });
    }
    rows
}

/// The case names a cell names, or an empty list when the cell gives a reason.
fn cases_in(cell: &str) -> Vec<String> {
    if cell.starts_with("none") {
        return Vec::new();
    }
    cell.split(',')
        .map(|name| name.trim().to_string())
        .collect()
}

#[test]
fn the_map_names_every_rule_and_only_real_rules() {
    let stated = rules_in_part_06();
    let mapped: BTreeSet<String> = rows().into_iter().map(|row| row.rule).collect();
    assert!(
        !stated.is_empty(),
        "part 06 states no rules the map could name"
    );
    let missing: Vec<&String> = stated.difference(&mapped).collect();
    assert!(missing.is_empty(), "rules with no map row: {missing:?}");
    let extra: Vec<&String> = mapped.difference(&stated).collect();
    assert!(
        extra.is_empty(),
        "map rows for rules part 06 no longer states: {extra:?}"
    );
    assert_eq!(rows().len(), stated.len(), "a rule is listed twice");
}

#[test]
fn every_case_the_map_names_exists() {
    let cases = repo().join("tests/conformance/cases");
    let mut missing = Vec::new();
    for row in rows() {
        for name in cases_in(&row.positive)
            .into_iter()
            .chain(cases_in(&row.negative))
        {
            let program = cases.join(format!("{name}.yev"));
            let expectation_out = cases.join(format!("{name}.out"));
            let expectation_err = cases.join(format!("{name}.err"));
            if !program.exists() {
                missing.push(format!("{name}.yev"));
            }
            if !expectation_out.exists() && !expectation_err.exists() {
                missing.push(format!("{name}.out or {name}.err"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "cases the map names but the suite lacks: {missing:?}"
    );
}

#[test]
fn every_rule_has_a_positive_and_a_negative_side() {
    for row in rows() {
        for (side, cell) in [("positive", &row.positive), ("negative", &row.negative)] {
            if cell.starts_with("none") {
                let reason = cell
                    .split_once(':')
                    .map(|(_, reason)| reason.trim())
                    .unwrap_or("");
                assert!(
                    reason.len() > 40,
                    "{}: the {side} side says none without a reason that explains it",
                    row.rule
                );
            } else {
                assert!(
                    !cases_in(cell).is_empty(),
                    "{}: the {side} side names no case",
                    row.rule
                );
            }
        }
    }
}
