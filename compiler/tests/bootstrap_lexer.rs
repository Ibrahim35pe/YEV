//! The lexer in YEV, held to Stage 0's token stream over the corpus (docs/bootstrap/tokens.md).
//!
//! The comparison's unit is a token, not a line of this test's own: the program writes the written
//! form itself - the kind, its payload where it has one, and the span - and this holds its output to
//! `yev tokens`' output for the same case, line for line. A disagreement is therefore a real one,
//! and the test has no opinion about how a line is spelled.
//!
//! What the scan writes so far: keywords, identifiers, the operators and the punctuation, and `Eof`.
//! Numbers and strings are not written yet - a number's payload needs `float_parse` in the compiled
//! path, which the module refuses by name today, and a string's payload is its decoded bytes, which
//! needs the escape rules. So the cases this holds are the ones whose stream carries no number and
//! no string, and the count of those is pinned: a case that gains one is a case this stops holding,
//! and the number moving is how that gets noticed.

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

const SCAN: &str = include_str!("../../bootstrap/lexer/scan.yev");

/// The cases this holds today, pinned for the reason the token test pins its own counts.
const COVERED: usize = 10;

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

/// What `yev tokens` writes for a case, or the code it refused with.
fn tokens(path: &Path) -> Result<Vec<String>, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("tokens")
        .arg(path)
        .output()
        .expect("the compiler runs");
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.to_string())
        .collect())
}

/// Whether the written form carries a number or a string, which the scan does not write yet.
fn has_an_unwritten_payload(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        line.starts_with("Int ")
            || line.starts_with("IntTyped ")
            || line.starts_with("Float ")
            || line.starts_with("FloatTyped ")
            || line.starts_with("Str ")
    })
}

#[test]
fn the_scan_writes_the_written_form_of_every_case_it_covers() {
    let directory = std::env::temp_dir().join("yev-bootstrap-lexer");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let case = directory.join("case.yev");
    // The scan reads one path, so it is built once for this file and every case is written there.
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut covered = 0;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Ok(expected) = tokens(&path) else {
            continue;
        };
        if has_an_unwritten_payload(&expected) {
            continue;
        }
        covered += 1;
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        std::fs::write(&case, &text).expect("the case is copied");
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        if written != expected {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            defects.push(format!(
                "{name}: the scan wrote {written:?}, Stage 0 wrote {expected:?}"
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        defects.is_empty(),
        "{} of {covered} cases disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
    assert_eq!(
        covered, COVERED,
        "the cases whose stream carries no number and no string, which is what this holds today"
    );
}
