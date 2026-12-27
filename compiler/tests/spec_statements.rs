//! Every numbered statement in the specification is defined once.
//!
//! A statement's identifier is how the rest of the record points at it - a part quotes
//! `YEV-STD-14`, a code's row cites it, a test names it - so two statements under one identifier
//! means a reference reaches whichever one the reader happens to find. That is how two different
//! statements came to share `YEV-STD-03` and `YEV-STD-04` while both were being written: nothing
//! checked, so nothing noticed.
//!
//! The check counts definitions, not mentions: a statement is defined where its identifier is
//! bolded and followed by a full stop, which is how every part writes one, and a bare mention in
//! prose is not a definition.

use std::collections::BTreeMap;
use std::path::Path;

fn parts() -> Vec<std::path::PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/spec");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
        .expect("the specification is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "md").then_some(path)
        })
        .collect();
    paths.sort();
    paths
}

/// The identifier starting at `at`, when one does: `YEV-`, a run of capitals and dashes, digits.
fn identifier(text: &str, at: usize) -> Option<&str> {
    let rest = &text[at..];
    if !rest.starts_with("YEV-") {
        return None;
    }
    let end = rest
        .find(|character: char| {
            !(character.is_ascii_uppercase() || character == '-' || character.is_ascii_digit())
        })
        .unwrap_or(rest.len());
    let found = &rest[..end];
    let digits = found.rsplit('-').next()?;
    if digits.is_empty() || !digits.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some(found)
}

#[test]
fn every_statement_is_defined_once() {
    let mut definitions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in parts() {
        let text = std::fs::read_to_string(&path).expect("a part is readable");
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut from = 0;
        while let Some(found) = text[from..].find("YEV-") {
            let at = from + found;
            if let Some(identifier) = identifier(&text, at) {
                let bolded = text[..at].ends_with("**")
                    && text[at..].starts_with(&format!("{identifier}.**"));
                if bolded {
                    definitions
                        .entry(identifier.to_string())
                        .or_default()
                        .push(name.clone());
                }
            }
            from = at + 4;
        }
    }
    assert!(
        definitions.len() > 100,
        "the check found {} statements, which is too few to be reading the parts",
        definitions.len()
    );
    let twice: Vec<String> = definitions
        .iter()
        .filter(|(_, places)| places.len() > 1)
        .map(|(identifier, places)| format!("{identifier} in {places:?}"))
        .collect();
    assert!(
        twice.is_empty(),
        "these statements are defined more than once, so a reference to one reaches the other:\n{}",
        twice.join("\n")
    );
}
