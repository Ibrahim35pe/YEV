//! The object writer in YEV, held to Stage 0's object for the same program.
//!
//! `docs/bootstrap/object.md` describes what the writer has to produce. The oracle is
//! `yev::elf::object_for` - the writer `yev build` uses - on the same input, so the comparison is
//! Stage 0's own bytes and not a second reading of the format.
//!
//! The first slice is the empty program: the header, the section headers, the three tables and the
//! one section that has bytes without any instruction (the unwind description). Every later slice
//! adds a part and keeps this comparison.

#[path = "common/mod.rs"]
mod common;

use std::path::PathBuf;

use yev::target::Machine;

/// The writer, built with the path of the file it writes written into it.
fn built() -> (common::Scratch, PathBuf, PathBuf) {
    let directory = common::scratch();
    let program_path = directory.join("write.yev");
    let object_path = directory.join("empty.o");
    std::fs::write(
        &program_path,
        program().replace("/yev/object/empty.o", &object_path.display().to_string()),
    )
    .expect("the writer is written");
    let binary = directory.join("write");
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program_path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the writer builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    (directory, binary, object_path)
}

fn program() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bootstrap/object/write.yev"
    ))
    .expect("the writer's source is there")
}

#[test]
fn the_object_a_program_with_no_instructions_gets_is_stage_zeros_object() {
    let (directory, binary, object_path) = built();
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&object_path).expect("the object is written");
    let empty = yev::yma::Assembly { items: vec![] };
    let theirs = yev::elf::object_for(Machine::X86_64, &empty).expect("Stage 0 writes it");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        mine.len(),
        theirs.len(),
        "the object is {} bytes where Stage 0's is {}",
        mine.len(),
        theirs.len()
    );
    let first = mine
        .iter()
        .zip(theirs.iter())
        .position(|(a, b)| a != b)
        .unwrap_or(mine.len());
    assert_eq!(
        first,
        mine.len(),
        "the first byte that differs is {first}: the writer has {:?}, Stage 0 has {:?}",
        mine.get(first),
        theirs.get(first)
    );
}
