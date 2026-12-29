//! The resolver in YEV, held to the form `docs/bootstrap/resolve.md` describes.
//!
//! The resolver's input is the token form, the same one the parser reads, and its answer is the
//! written form of what the pass found. This file holds the first section of that form - the file's
//! own scope, and the items it declares - over the corpus: for every case `yev resolve` answers, the
//! `scope 0` line and the `item` lines the resolver in YEV writes are the ones Stage 0 writes, in the
//! same order.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 548;

/// The cases `yev resolve` answers and this comparison covers, pinned.
const COMPARED: usize = 450;

/// The file scopes the resolver writes over those cases, pinned: one for each.
const SCOPES: usize = 450;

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

#[test]
fn the_resolver_writes_the_items_stage_zero_writes() {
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
    let mut scopes = 0usize;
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
        // The file's scope is the first line of the form, and the items follow it: a resolver that
        // wrote the items and no scope would be answering half the question the form asks, so the
        // scope is compared rather than skipped.
        let expected: Vec<&str> = form
            .lines()
            .filter(|line| line.starts_with("scope 0 ") || line.starts_with("item "))
            .collect();
        let got: Vec<&str> = written
            .lines()
            .filter(|line| line.starts_with("scope 0 ") || line.starts_with("item "))
            .collect();
        let got_scopes = got
            .iter()
            .filter(|line| line.starts_with("scope 0 "))
            .count();
        let want_scopes = expected
            .iter()
            .filter(|line| line.starts_with("scope 0 "))
            .count();
        scopes += got_scopes;
        items += got.len() - got_scopes;
        if want_scopes != 1 {
            defects.push(format!(
                "{name}: the form has {want_scopes} lines for the file's scope, and this comparison reads one"
            ));
            continue;
        }
        if got_scopes != 1 {
            defects.push(format!(
                "{name}: the resolver wrote {got_scopes} lines for the file's scope where the form has one"
            ));
            continue;
        }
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
        if got != expected {
            let first = expected
                .iter()
                .zip(got.iter())
                .position(|(want, have)| want != have);
            match first {
                Some(index) => defects.push(format!(
                    "{name}: line {} is {:?} where Stage 0 says {:?}",
                    index + 1,
                    got.get(index).unwrap_or(&""),
                    expected.get(index).unwrap_or(&"")
                )),
                None => defects.push(format!(
                    "{name}: the resolver wrote {} lines where Stage 0 has {}",
                    got.len(),
                    expected.len()
                )),
            }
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
    assert_eq!(scopes, SCOPES, "the file scopes the resolver writes moved");
    assert_eq!(items, ITEMS, "the item lines the resolver writes moved");
}
