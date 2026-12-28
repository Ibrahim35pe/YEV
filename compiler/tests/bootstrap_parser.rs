//! The parser's front door: the token form read back, over the whole corpus (`docs/bootstrap/tokens.md`).
//!
//! The parser written in YEV takes the token stream Stage 0 writes as its input, so the first thing
//! that has to be true is that it can read that stream and keep every field of every line: the kind,
//! the payload where there is one, and the span. `bootstrap/parser/tokens.yev` reads it and writes it
//! back, and this test holds the two streams to each other byte for byte over every case Stage 0
//! lexes.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

/// The cases in `tests/conformance/cases`, pinned: a case that appears or disappears without this
/// number moving is a change to what the reader is held to, and it says so here.
const CASES: usize = 545;

/// The cases whose stream the reader is held to, pinned for the same reason. Every case Stage 0 lexes
/// is one of them: the reader has no reason to skip a stream it can read.
const COVERED: usize = 522;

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

/// What `yev tokens` writes for a case, or nothing when Stage 0 refuses it.
fn tokens_of(path: &Path) -> Option<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("tokens")
        .arg(path)
        .output()
        .expect("the compiler runs");
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

fn reader() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/parser/tokens.yev"),
    )
    .expect("the reader is there")
}

#[test]
fn the_reader_keeps_every_field_of_every_stream_it_reads() {
    let directory = common::scratch("bootstrap-parser");
    let stream = directory.join("tokens.txt");
    // The reader reads one path, so it is built once and every case's stream is written there.
    let program = directory.join("tokens.yev");
    std::fs::write(
        &program,
        reader().replace("/yev/parser/tokens.txt", &stream.display().to_string()),
    )
    .expect("the reader is written");
    let binary = directory.join("tokens");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the reader builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    assert_eq!(
        cases().len(),
        CASES,
        "the corpus is not the size the reader was measured over"
    );
    let mut covered: Vec<String> = Vec::new();
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Some(expected) = tokens_of(&path) else {
            continue;
        };
        std::fs::write(&stream, &expected).expect("the stream is written");
        let run = common::output(&binary, None).expect("the reader runs");
        let written = String::from_utf8_lossy(&run.stdout).to_string();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !run.status.success() {
            defects.push(format!(
                "{name}: the reader stopped: {}",
                String::from_utf8_lossy(&run.stderr)
                    .lines()
                    .next()
                    .unwrap_or_default()
            ));
            continue;
        }
        if written != expected {
            let first = expected
                .lines()
                .zip(written.lines())
                .position(|(want, got)| want != got);
            match first {
                Some(index) => defects.push(format!(
                    "{name}: line {} reads {:?} where the stream says {:?}",
                    index + 1,
                    written.lines().nth(index).unwrap_or_default(),
                    expected.lines().nth(index).unwrap_or_default()
                )),
                None => defects.push(format!(
                    "{name}: the reader wrote {} lines where the stream has {}",
                    written.lines().count(),
                    expected.lines().count()
                )),
            }
            continue;
        }
        covered.push(name);
    }
    assert!(
        defects.is_empty(),
        "the reader does not keep the streams it reads:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        covered.len(),
        COVERED,
        "the streams the reader keeps are not the number the corpus holds"
    );
}
