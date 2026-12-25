//! The bound table in part 06 §6.1, held against the conformance cases.
//!
//! That section names the cases that pin each end of each numeric type in one
//! table. This test reads the table and checks every claim in it against the case
//! files, so a case that is renamed, deleted or given a different expectation
//! fails here instead of leaving the specification describing something that is
//! no longer true.

use std::fs;
use std::path::{Path, PathBuf};

/// The repository root.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The table's data rows, as (type name, lowest cell, highest cell).
fn rows() -> Vec<(String, String, String)> {
    let path = repo().join("docs/spec/06-lexical-structure.md");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let mut rows = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("| Type | Lowest value | Highest value |") {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if trimmed.is_empty() {
            break;
        }
        if trimmed.starts_with("| ---") {
            continue;
        }
        let cells: Vec<&str> = trimmed.split('|').map(str::trim).collect();
        // A row is `| type | lowest | highest |`, so splitting leaves an empty
        // first and last cell.
        assert_eq!(cells.len(), 5, "row is not three cells: {trimmed}");
        let name = cells[1].trim_matches('`').to_string();
        rows.push((name, cells[2].to_string(), cells[3].to_string()));
    }
    assert!(!rows.is_empty(), "the bound table is gone from part 06");
    rows
}

/// Every claim in one cell: a case that accepts a value, or refuses one with a code.
fn claims(cell: &str) -> Vec<(String, String, String, Option<String>)> {
    let mut claims = Vec::new();
    for piece in cell.split(';') {
        let piece = piece.trim();
        if !piece.starts_with('`') {
            // Prose, such as the note about `Float64` and `Decimal`.
            continue;
        }
        let parts: Vec<&str> = piece.split('`').collect();
        assert!(
            parts.len() == 5 || parts.len() == 7,
            "not `case` accepts|refuses `value` [with `code`]: {piece}"
        );
        let name = parts[1].to_string();
        let verb = parts[2].trim().to_string();
        let value = parts[3].to_string();
        assert!(
            verb == "accepts" || verb == "refuses",
            "unknown verb `{verb}` in {piece}"
        );
        let code = if parts.len() == 7 {
            assert_eq!(parts[4].trim(), "with", "unexpected text in {piece}");
            Some(parts[5].to_string())
        } else {
            None
        };
        claims.push((name, verb, value, code));
    }
    claims
}

/// The first line of an expectation file's `code:` field.
fn code_of(path: &Path) -> String {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let first = text.lines().next().unwrap_or_default();
    first
        .strip_prefix("code:")
        .unwrap_or_else(|| panic!("{} has no code line", path.display()))
        .trim()
        .to_string()
}

#[test]
fn every_claim_in_the_bound_table_holds_against_the_cases() {
    let cases = repo().join("tests/conformance/cases");
    let mut checked = 0;
    for (type_name, lowest, highest) in rows() {
        for cell in [lowest, highest] {
            for (case, verb, value, code) in claims(&cell) {
                let program = cases.join(format!("{case}.yev"));
                let source = fs::read_to_string(&program).unwrap_or_else(|error| {
                    panic!("{type_name}: case `{case}` does not exist: {error}")
                });
                assert!(
                    source.contains(&value),
                    "{type_name}: case `{case}` does not contain `{value}`"
                );
                if verb == "accepts" {
                    let expected = cases.join(format!("{case}.out"));
                    assert!(
                        expected.exists(),
                        "{type_name}: `{case}` is named as accepting `{value}` but has no .out"
                    );
                } else {
                    let expected = cases.join(format!("{case}.err"));
                    let actual = code_of(&expected);
                    let stated = code.unwrap_or_else(|| {
                        panic!("{type_name}: `{case}` refuses `{value}` without naming a code")
                    });
                    assert_eq!(
                        stated, actual,
                        "{type_name}: `{case}` is named as refusing with `{stated}`"
                    );
                }
                checked += 1;
            }
        }
    }
    // A floor, so a parser that silently stops reading the table fails here.
    assert!(checked > 30, "the table states only {checked} claims");
    let named: Vec<String> = rows().into_iter().map(|(name, _, _)| name).collect();
    for kind in [
        "Int8", "Int16", "Int32", "Int64", "Int128", "UInt8", "UInt16", "UInt32", "UInt64",
        "UInt128", "Float16", "Float32", "Float64", "Decimal",
    ] {
        assert!(
            named.iter().any(|row| row == kind),
            "the bound table has no row for {kind}"
        );
    }
}
