//! The assembler's reader in YEV, held to Stage 0's reading case by case.
//!
//! `bootstrap/assemble/src/encode.yev` reads a line of YMA into its parts - the mnemonic, whether the
//! line carries a prefix, and each operand as the assembler classifies it - and encodes it, and the
//! project's entry `bootstrap/assemble/src/assemble.yev` puts one line out a case. One line
//! of its answer is one case, three fields: the reading, the bytes in hex, and the fields a name in
//! them reaches. `tests/yma-reads.txt` is Stage 0's reading of the 2,159 instruction lines the back
//! end emits and `tests/yma-bytes.txt` is Stage 0's encoding of them; this holds the file to both, a
//! line at a time.
//!
//! The two tables cannot stand in for one another. A line read as the wrong register, the wrong scale
//! or the wrong displacement can still encode to bytes another case in the table holds, so the bytes
//! cannot say which parts the line was read into; and a line read correctly can encode wrongly, so
//! the reading cannot say what the bytes are. Both are compared here.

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

/// One of the two tables Stage 0 answers, without its own comment lines.
fn table(name: &str) -> String {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join(name),
    )
    .expect("the table is there");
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
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/assemble/src/assemble.yev"),
    )
    .expect("the assembler's entry is there")
}

fn module() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/assemble/src/encode.yev"),
    )
    .expect("the encoder is there")
}

/// The arena the encoder is built with. The default 8 MiB is not enough: the arena is never
/// reclaimed, so the run costs a few kilobytes a case, and measured by bisecting this number over
/// the 2,159 cases on the tree this row produces, the nearest failing value is 9,961,472 (the run
/// reaches the end of the arena and stops with YEV5029) and the nearest passing one is 10,027,008,
/// probed in steps of 65,536. A measurement is only comparable with another one taken at the same
/// size.
const ARENA: usize = 10_027_008;

/// The encoder in YEV, built with the path of the file it reads written into it.
fn built() -> (common::Scratch, PathBuf) {
    let directory = common::scratch();
    let cases_path = directory.join("cases.txt");
    std::fs::write(&cases_path, cases()).expect("the cases are written");
    // The assembler is a project now: the encoder is a module and the cases are the entry beside it.
    let project = directory.join("assembler");
    std::fs::create_dir_all(project.join("src")).expect("the project is there");
    std::fs::write(
        project.join("yev.toml"),
        "name = \"assemble\"\nentry = \"src/assemble.yev\"\n",
    )
    .expect("the project is written");
    std::fs::write(
        project.join("src/assemble.yev"),
        program().replace("/yev/assemble/cases.txt", &cases_path.display().to_string()),
    )
    .expect("the assembler's entry is written");
    std::fs::write(project.join("src/encode.yev"), module()).expect("the encoder is written");
    let binary = directory.join("assemble");
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&project)
        .arg("-o")
        .arg(&binary)
        .arg("--arena-bytes")
        .arg(ARENA.to_string())
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the assembler builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    (directory, binary)
}

/// The field a case's line holds, by position: the reading is 0, the bytes 1, the fields 2.
fn field(line: &str, index: usize) -> &str {
    line.split('\t').nth(index).unwrap_or("")
}

/// How a column of the answer differs from its table: the count that agree, and the first few that
/// do not.
fn differences(mine: &[String], theirs: &[String], what: &str) -> Option<String> {
    let mut differ: Vec<String> = Vec::new();
    for (index, (mine, theirs)) in mine.iter().zip(theirs.iter()).enumerate() {
        if mine != theirs {
            differ.push(format!(
                "case {index}: the assembler wrote `{mine}`, the table has `{theirs}`"
            ));
        }
    }
    if differ.is_empty() && mine.len() == theirs.len() {
        return None;
    }
    let mut message = format!(
        "{what}: {} of {} cases differ, and the assembler wrote {} lines where the table has {}",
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
fn the_assembler_in_yev_reads_and_encodes_every_case_as_the_tables_record() {
    let (_directory, binary) = built();
    let run = common::output(&binary, None).expect("the assembler runs");
    assert!(
        run.status.success(),
        "the assembler runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let got = String::from_utf8_lossy(&run.stdout).to_string();
    let readings: Vec<String> = table("yma-reads.txt").lines().map(str::to_string).collect();
    let bytes: Vec<String> = table("yma-bytes.txt").lines().map(str::to_string).collect();
    assert_eq!(
        got.lines().count(),
        readings.len(),
        "the assembler answers a line a case"
    );
    let mine_read: Vec<String> = got.lines().map(|line| field(line, 0).to_string()).collect();
    let mine_bytes: Vec<String> = got
        .lines()
        .map(|line| format!("{}\t{}", field(line, 1), field(line, 2)))
        .collect();
    if let Some(message) = differences(&mine_read, &readings, "readings") {
        panic!("{message}");
    }
    if let Some(message) = differences(&mine_bytes, &bytes, "bytes") {
        panic!("{message}");
    }
}
