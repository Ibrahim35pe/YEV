//! The eighteen interfaces of part 32 §32.7, fixed in `docs/mobile/api.md` before implementation.
//!
//! YEV-MOB-15 says the names §32.7 lists are "preliminary design names" and that "the signatures,
//! the error types and the cancellation policies MUST be fixed in a separate API specification
//! before implementation". A document is the one kind of artifact nothing in this tree fails on,
//! so this test is what makes the fixing real: every name in the specification's table appears in
//! the document, every name in the document appears in the table, and each row carries a
//! signature, an outcome and a cancellation policy rather than a purpose sentence.
//!
//! What it does not hold: that any of the eighteen exists. None of them does, and the document says
//! so in its first paragraph.

use std::path::{Path, PathBuf};

/// The cell with its requirement identifiers removed: `YEV-CLAIM-01` names a rule, not a result.
fn regex_free(cell: &str) -> String {
    let mut out = String::new();
    let mut rest = cell;
    while let Some(at) = rest.find("YEV-") {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let end = tail
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '-'))
            .unwrap_or(tail.len());
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

/// The interface names in a table's first column, in the order the table writes them, with the
/// backticks and the call parentheses taken off so the two documents compare as names.
fn names(text: &str, start: &str, end: &str) -> Vec<String> {
    let from = text.find(start).expect("the table begins");
    let to = text[from..]
        .find(end)
        .map(|at| at + from)
        .unwrap_or(text.len());
    text[from..to]
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if !line.starts_with('|') {
                return None;
            }
            let first = line.trim_matches('|').split('|').next()?.trim();
            let name = first.trim_matches('`');
            let name = name.split('(').next()?.trim();
            (!name.is_empty()
                && name != "Interface"
                && name != "The proposed YEV interface"
                && !name.starts_with("---"))
            .then(|| name.to_string())
        })
        .collect()
}

#[test]
fn every_interface_the_specification_names_is_fixed_in_the_document() {
    let spec = std::fs::read_to_string(root().join("docs/spec/32-mobile-platform.md"))
        .expect("part 32 is readable");
    let specification = names(&spec, "## 32.7", "## 32.8");
    assert_eq!(
        specification.len(),
        18,
        "§32.7's table names eighteen interfaces, and this test is built on that number: \
         {specification:?}"
    );

    let document = std::fs::read_to_string(root().join("docs/mobile/api.md"))
        .expect("the API document is readable");
    let fixed = names(
        &document,
        "## The eighteen",
        "## What this document does not do",
    );
    assert_eq!(
        fixed, specification,
        "the document fixes the eighteen in the specification's order: a name in the table and \
         not in the document is an interface nobody has fixed, and a name in the document and not \
         in the table is an interface the specification does not ask for"
    );

    // Each row carries the three things YEV-MOB-15 requires, and a row that carries a purpose
    // sentence instead fails here rather than reading as complete.
    let from = document.find("## The eighteen").expect("the table begins");
    let to = document
        .find("## What this document does not do")
        .expect("the table ends");
    let mut rows = 0;
    for line in document[from..to].lines() {
        let line = line.trim();
        if !line.starts_with("| `") {
            continue;
        }
        rows += 1;
        let cells: Vec<&str> = line
            .trim_matches('|')
            .split('|')
            .map(|cell| cell.trim())
            .collect();
        assert_eq!(
            cells.len(),
            4,
            "row {rows} is `<interface> | <signature> | <answers> | <cancellation>`: {line}"
        );
        // The signature's function is the interface's own name in the language's spelling:
        // `App.saveState` is `fn save_state`, `Permissions.request` is `fn request`. A row whose
        // signature named a different function would be a document that fixes one thing and
        // describes another, and nothing else here would catch it.
        let interface = cells[0].trim_matches('`');
        let method = interface
            .split('.')
            .nth(1)
            .unwrap_or(interface)
            .split('(')
            .next()
            .unwrap_or("");
        let mut expected = String::new();
        for (index, character) in method.chars().enumerate() {
            if character.is_ascii_uppercase() {
                if index > 0 {
                    expected.push('_');
                }
                expected.extend(character.to_lowercase());
            } else {
                expected.push(character);
            }
        }
        // The library is one namespace, so a signature may carry its service as a prefix -
        // `camera_open` for `Camera.open` - and the check is that the declared name ends with the
        // interface's own method. A row whose signature named a different function fails here.
        let declared = cells[1]
            .split("fn ")
            .nth(1)
            .unwrap_or("")
            .split('(')
            .next()
            .unwrap_or("")
            .trim();
        assert!(
            declared == expected || declared.ends_with(&format!("_{expected}")),
            "row {rows} fixes a signature for `{interface}`, which is `fn {expected}(...)` or \
             `fn <service>_{expected}(...)` in the language's spelling, and the row declares \
             `{declared}`: {line}"
        );
        // Three of the eighteen are values rather than operations and do not answer `Outcome`:
        // the document names them, and a fourth appearing here fails.
        let structural = [
            "App.lifecycle()",
            "Device.capabilities()",
            "Permissions.request(capability, reason)",
        ]
        .iter()
        .any(|name| cells[0].contains(name));
        assert!(
            structural || cells[2].contains("Done"),
            "row {rows} names what the interface answers, in the one error type: {line}"
        );
        assert!(
            ["immediate", "bounded", "none"].contains(&cells[3]),
            "row {rows} names a cancellation policy from the three the document defines: {line}"
        );
    }
    assert_eq!(rows, 18, "the table has a row per interface: {rows}");

    // Every failure a row names is one of the five: a cell that answered `Panicked` would be a
    // sixth result the type does not declare, and nothing above would notice because it only looks
    // for `Done`.
    const FIVE: [&str; 5] = ["Done", "Refused", "Cancelled", "Unavailable", "Failed"];
    let mut declared: Vec<String> = Vec::new();
    for line in document[from..to].lines() {
        let line = line.trim();
        if !line.starts_with("| `") {
            continue;
        }
        let cells: Vec<&str> = line
            .trim_matches('|')
            .split('|')
            .map(|cell| cell.trim())
            .collect();
        // A requirement's identifier is not a result name, so the `YEV-...` tokens are taken out
        // before the cell is scanned.
        let answers = regex_free(cells[2]);
        for word in answers.split(|character: char| !character.is_ascii_alphanumeric()) {
            if word.len() > 1
                && word
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_uppercase())
            {
                assert!(
                    FIVE.contains(&word) || word == "Answer",
                    "`{word}` in the answers cell is not one of the five results the type declares \
                     (nor the broker's `Answer`, which the three structural rows carry): {line}"
                );
            }
        }
        // Two rows may not fix the same function: the suffix rule alone would let any row declare
        // any function ending in its method name.
        let name = cells[1]
            .split("fn ")
            .nth(1)
            .unwrap_or("")
            .split('(')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        assert!(
            !declared.contains(&name),
            "`{name}` is fixed by two rows: each interface answers a function of its own"
        );
        declared.push(name);
    }

    // And the document's own declaration of the type is read, so the block and the rows cannot
    // drift: the block declares the five, once, and the rows answer with them.
    let block = document
        .find("enum Outcome {")
        .expect("the document declares the type");
    let end = document[block..].find('}').expect("the declaration ends") + block;
    let cases: Vec<String> = document[block..end]
        .lines()
        .filter_map(|line| {
            let name = line.trim().trim_end_matches(',');
            let name = name.split('(').next().unwrap_or("").trim();
            (!name.is_empty()
                && name != "enum Outcome {"
                && name
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric()))
            .then(|| name.to_string())
        })
        .collect();
    assert_eq!(
        cases,
        FIVE.iter()
            .map(|name| name.to_string())
            .collect::<Vec<String>>(),
        "the document declares YEV-MOB-01's five results once, in the order the requirement names \
         them, and the rows answer with those names"
    );
}
