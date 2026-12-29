//! The resolver in YEV, held to the form `docs/bootstrap/resolve.md` describes.
//!
//! The resolver's input is the token form, the same one the parser reads, and its answer is the
//! written form of what the pass found. This file holds the first section of that form - the file's
//! own scope, the scope each function's body opens, and the items a file declares - over the corpus.
//!
//! The items are compared for every case `yev resolve` answers. The scopes are compared for the cases
//! whose form has no scope inside a function: the resolver in YEV opens the file's scope and one scope
//! per function, and a case with a block, a loop or a branch of its own has a scope it does not write
//! yet. That boundary is computed from the form and the token stream rather than from the resolver's
//! output - a comparison that skipped the cases its own answer did not match would pass by matching
//! itself.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 548;

/// The cases `yev resolve` answers and this comparison covers, pinned.
const COMPARED: usize = 450;

/// The cases whose scopes this comparison covers: the form has no scope inside a function in them,
/// so the file's scope and one scope per function are all of them. Pinned.
const SCOPED: usize = 278;

/// The `item` lines the resolver writes over those cases, pinned.
const ITEMS: usize = 339;

fn cases() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "yev").then_some(path)
        })
        .collect();
    paths.sort();
    paths
}

fn resolver() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/resolver/resolve.yev"),
    )
    .expect("the resolver is there")
}

/// What `yev <command>` writes for a case, or nothing when it refuses it.
fn run(compiler: &str, path: &Path) -> Option<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg(compiler)
        .arg(path)
        .output()
        .expect("the compiler runs");
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

/// The functions written at the top of the file that declare an item, and whether the file has a
/// lambda at the top level.
///
/// A `fn` at bracket depth zero is either an item or a lambda written in a statement - `let f = fn ()
/// { .. }` - and a lambda opens a scope of its own that this resolver does not write yet. An item is
/// recognised by its name: the token after the keyword is the name the item line carries, and the item
/// lines are compared for every case, so this reads a fact about the file that Stage 0 already agrees
/// with rather than an opinion of the resolver's.
fn functions_at_the_top(tokens: &str, item_spans: &[String]) -> (usize, bool) {
    let lines: Vec<&str> = tokens.lines().collect();
    let mut depth = 0i64;
    let mut items = 0usize;
    let mut lambda = false;
    for (index, line) in lines.iter().enumerate() {
        let mut fields = line.split(' ');
        let kind = fields.next().unwrap_or_default();
        match kind {
            "LParen" | "LBracket" | "LBrace" => depth += 1,
            "RParen" | "RBracket" | "RBrace" => depth -= 1,
            "Fn" if depth == 0 => {
                let next = lines.get(index + 1).copied().unwrap_or_default();
                let mut next_fields = next.split(' ');
                let _ = next_fields.next();
                let _ = next_fields.next();
                let span = next_fields.next().unwrap_or_default();
                if item_spans.iter().any(|item| item == span) {
                    items += 1;
                } else {
                    lambda = true;
                }
            }
            _ => {}
        }
    }
    (items, lambda)
}

#[test]
fn the_resolver_writes_the_scopes_and_items_stage_zero_writes() {
    let directory = common::scratch("bootstrap-resolve");
    let stream = directory.join("tokens.txt");
    let program = directory.join("resolve.yev");
    std::fs::write(
        &program,
        resolver().replace("/yev/resolver/tokens.txt", &stream.display().to_string()),
    )
    .expect("the resolver is written");
    let binary = directory.join("resolve");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the resolver builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut compared = 0usize;
    let mut scoped = 0usize;
    let mut items = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Some(form) = run("resolve", &path) else {
            continue;
        };
        let Some(tokens) = run("tokens", &path) else {
            continue;
        };
        compared += 1;
        std::fs::write(&stream, &tokens).expect("the stream is written");
        let answered = common::output(&binary, None).expect("the resolver runs");
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !answered.status.success() {
            defects.push(format!(
                "{name}: the resolver stopped: {}",
                String::from_utf8_lossy(&answered.stderr)
                    .lines()
                    .next()
                    .unwrap_or_default()
            ));
            continue;
        }
        let lines = |text: &str, prefix: &str| -> Vec<String> {
            text.lines()
                .filter(|line| line.starts_with(prefix))
                .map(|line| line.to_string())
                .collect()
        };
        // The items are compared for every case the pass answers.
        let want_items = lines(&form, "item ");
        let got_items = lines(&written, "item ");
        items += got_items.len();
        if got_items != want_items {
            defects.push(difference(&name, "item", &want_items, &got_items));
        }
        // The scopes are compared for the cases whose form has no scope inside a function. The
        // boundary is the form's own count against the file's top-level functions, so a case is
        // excluded because of what it contains and not because the resolver got it wrong.
        let want_scopes = lines(&form, "scope ");
        let item_spans: Vec<String> = want_items
            .iter()
            .filter_map(|line| line.split(' ').nth(2).map(|span| span.to_string()))
            .collect();
        let (functions, lambda) = functions_at_the_top(&tokens, &item_spans);
        if lambda || want_scopes.len() != functions + 1 {
            continue;
        }
        scoped += 1;
        let got_scopes = lines(&written, "scope ");
        let mut want_all = want_scopes.clone();
        want_all.extend(want_items.iter().cloned());
        let mut got_all = got_scopes.clone();
        got_all.extend(got_items.iter().cloned());
        if got_all != want_all {
            defects.push(difference(&name, "scope and item", &want_all, &got_all));
        }
    }
    assert!(
        defects.is_empty(),
        "the resolver does not answer what Stage 0 answers:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        cases().len(),
        CASES,
        "the corpus is not the size it was measured at"
    );
    assert_eq!(compared, COMPARED, "the cases this comparison covers moved");
    assert_eq!(
        scoped, SCOPED,
        "the cases whose scopes are compared moved, which means the corpus or the pass's scopes did"
    );
    assert_eq!(items, ITEMS, "the item lines the resolver writes moved");
}

/// The first line that differs, named by the section it is in: a comparison that collected nothing
/// from one side would otherwise pass, and the line that stopped agreeing is the one worth reading.
fn difference(name: &str, section: &str, want: &[String], got: &[String]) -> String {
    match want
        .iter()
        .zip(got.iter())
        .position(|(want, got)| want != got)
    {
        Some(index) => format!(
            "{name}: {section} line {} is {:?} where Stage 0 says {:?}",
            index + 1,
            got.get(index).map(String::as_str).unwrap_or(""),
            want.get(index).map(String::as_str).unwrap_or("")
        ),
        None => format!(
            "{name}: the resolver wrote {} {section} lines where Stage 0 has {}",
            got.len(),
            want.len()
        ),
    }
}
