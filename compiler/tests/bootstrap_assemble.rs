//! The assembler's reader in YEV, held to Stage 0's reading case by case.
//!
//! `bootstrap/assemble/read.yev` reads a line of YMA into its parts: the mnemonic, whether the line
//! carries a prefix, and each operand as the assembler classifies it. `tests/yma-reads.txt` is what
//! Stage 0's reader answers for the 2,125 instruction lines the back end emits, and this holds the
//! file to it a line at a time.
//!
//! The bytes have a guard of their own (`tests/yma-bytes.txt`, and the host assembler behind it), and
//! it cannot stand in for this one: a line read as the wrong register, the wrong scale or the wrong
//! displacement can still encode to bytes another case in the table holds. What the bytes cannot say
//! is which parts the line was read into, and that is the whole of what this file checks.

use std::path::{Path, PathBuf};

mod common;

/// The cases: one YMA instruction a line, every distinct line the back end writes.
fn cases() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("yma-cases.txt"),
    )
    .expect("the cases are there")
}

/// The readings Stage 0 answers for them, without the table's own comment lines.
fn readings() -> String {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("yma-reads.txt"),
    )
    .expect("the readings are there");
    let mut out = String::new();
    for line in text.lines() {
        if !line.starts_with('#') {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn program() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/assemble/read.yev"),
    )
    .expect("the reader is there")
}

/// The reader in YEV, built with the path of the file it reads written into it.
fn built() -> (common::Scratch, PathBuf) {
    let directory = common::scratch();
    let cases_path = directory.join("cases.txt");
    std::fs::write(&cases_path, cases()).expect("the cases are written");
    let program_path = directory.join("read.yev");
    std::fs::write(
        &program_path,
        program().replace("/yev/assemble/cases.txt", &cases_path.display().to_string()),
    )
    .expect("the reader is written");
    let binary = directory.join("read");
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program_path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the reader builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    (directory, binary)
}

/// How two readings differ: the count that agree, and the first few that do not.
fn difference(got: &str, want: &str) -> Option<String> {
    if got == want {
        return None;
    }
    let mine: Vec<&str> = got.lines().collect();
    let theirs: Vec<&str> = want.lines().collect();
    let mut differ: Vec<String> = Vec::new();
    for (index, (mine, theirs)) in mine.iter().zip(theirs.iter()).enumerate() {
        if mine != theirs {
            differ.push(format!(
                "case {index}: the reader wrote `{mine}`, the table has `{theirs}`"
            ));
        }
    }
    let mut message = format!(
        "{} of {} cases read differently, and the reader wrote {} lines where the table has {}",
        differ.len(),
        theirs.len(),
        mine.len(),
        theirs.len()
    );
    for line in differ.iter().take(10) {
        message.push('\n');
        message.push_str(line);
    }
    Some(message)
}

#[test]
fn the_reader_in_yev_reads_every_case_as_the_table_records() {
    let (_directory, binary) = built();
    let run = common::output(&binary, None).expect("the reader runs");
    assert!(
        run.status.success(),
        "the reader runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let got = String::from_utf8_lossy(&run.stdout).to_string();
    let want = readings();
    assert_eq!(
        got.lines().count(),
        want.lines().count(),
        "the reader answers a line a case"
    );
    if let Some(message) = difference(&got, &want) {
        panic!("{message}");
    }
}
