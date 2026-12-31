//! The resolve pass's answer in the written form `docs/bootstrap/resolve.md` describes, held over the
//! corpus: what the form says about the scopes, the names they bind and the places names are read.
//!
//! This is the resolver's target before the resolver in YEV exists, in the same way `yev ast` is the
//! parser's target: the comparison is against a form, not against a second implementation of the
//! pass. What it holds today is that the form is complete and self-consistent - every use names a
//! scope that exists and a binding that scope holds, every binding is declared inside the scope that
//! binds it - and that the numbers it answers over the corpus are the ones recorded here.

#[path = "common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 550;

/// The cases `yev resolve` answers, pinned.
const ANSWERED: usize = 452;

/// The scopes, bindings, uses and items the form carries over every case answered, pinned: a form
/// that stops carrying one of them, or carries more than the pass found, moves these.
const SCOPES: usize = 1019;
const BINDINGS: usize = 844;
const USES: usize = 3544;
const ITEMS: usize = 342;

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// What `yev resolve` writes for a case, or nothing when it refuses it.
fn resolve(path: &Path) -> Option<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("resolve")
        .arg(path)
        .output()
        .expect("the compiler runs");
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

fn span_of(text: &str) -> (usize, usize) {
    let (start, end) = text.split_once("..").expect("a span is two numbers");
    (
        start.parse().expect("a span starts with a number"),
        end.parse().expect("a span ends with a number"),
    )
}

#[test]
fn the_form_carries_every_scope_and_every_name_the_pass_resolved() {
    let mut answered = 0usize;
    let mut scopes = 0usize;
    let mut bindings = 0usize;
    let mut uses = 0usize;
    let mut items = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Some(written) = resolve(&path) else {
            continue;
        };
        answered += 1;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        let mut bound: Vec<usize> = Vec::new();
        for line in written.lines() {
            if let Some(rest) = line.strip_prefix("scope ") {
                let (_, range) = rest
                    .split_once(' ')
                    .expect("a scope has an index and a range");
                ranges.push(span_of(range));
                bound.push(0);
                scopes += 1;
            } else if let Some(rest) = line.trim_start().strip_prefix("binding ") {
                let (_, declaration) = rest
                    .split_once(' ')
                    .expect("a binding has a name and a span");
                let declared = span_of(declaration);
                let Some((start, end)) = ranges.last().copied() else {
                    defects.push(format!("{name}: a binding before any scope"));
                    continue;
                };
                // A name is bound by the scope it is written in, so its declaration is inside that
                // scope's range. The record kept every scope it opened and never closed one, and it
                // used to append a name to the last scope it had OPENED rather than to the one the
                // name was bound in: a `let` written after a block or a lambda was recorded against
                // that block, outside the block's own range.
                if declared.0 < start || declared.1 > end {
                    defects.push(format!(
                        "{name}: a binding declared at {}..{} in a scope that covers {start}..{end}",
                        declared.0, declared.1
                    ));
                }
                if let Some(count) = bound.last_mut() {
                    *count += 1;
                }
                bindings += 1;
            } else if let Some(rest) = line.strip_prefix("use ") {
                // `use <name hex> <start>..<end> scope <index> binding <index|none>`.
                let facts: Vec<&str> = rest.split(' ').collect();
                if facts.len() != 6 || facts[2] != "scope" || facts[4] != "binding" {
                    defects.push(format!("{name}: a use line that is not the form's: {line}"));
                    continue;
                }
                let scope: usize = facts[3].parse().expect("a scope index is a number");
                let binding = facts[5];
                if scope >= ranges.len() {
                    defects.push(format!(
                        "{name}: a use in scope {scope}, which does not exist"
                    ));
                } else if binding != "none" {
                    let index: usize = binding.parse().unwrap_or(usize::MAX);
                    if index >= bound[scope] {
                        defects.push(format!(
                            "{name}: a use of binding {index} in scope {scope}, which binds {}",
                            bound[scope]
                        ));
                    }
                }
                uses += 1;
            } else if line.starts_with("item ") {
                items += 1;
            }
        }
    }
    assert!(
        defects.is_empty(),
        "the form is not self-consistent:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        cases().len(),
        CASES,
        "the corpus is not the size it was measured at"
    );
    assert_eq!(answered, ANSWERED, "the cases `yev resolve` answers moved");
    assert_eq!(scopes, SCOPES, "the scopes the form carries moved");
    assert_eq!(bindings, BINDINGS, "the bindings the form carries moved");
    assert_eq!(uses, USES, "the uses the form carries moved");
    assert_eq!(items, ITEMS, "the items the form carries moved");
}
