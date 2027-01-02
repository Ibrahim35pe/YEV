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
fn built(sections: &str) -> (common::Scratch, PathBuf, PathBuf, PathBuf) {
    let directory = common::scratch();
    let program_path = directory.join("program.txt");
    std::fs::write(&program_path, sections).expect("the program is written");
    // The writer reads its program as units, so a small program is one unit.
    let units_path = directory.join("units.txt");
    std::fs::write(
        &units_path,
        format!("{}\t{}\n", program_path.display(), sections.len()),
    )
    .expect("the unit list is written");
    let writer_path = directory.join("write.yev");
    let object_path = directory.join("empty.o");
    let arm_path = directory.join("empty-arm.o");
    std::fs::write(
        &writer_path,
        program()
            .replace("/yev/object/empty.o", &object_path.display().to_string())
            .replace("/yev/object/empty-arm.o", &arm_path.display().to_string())
            .replace("/yev/object/program.txt", &units_path.display().to_string()),
    )
    .expect("the writer is written");
    let binary = directory.join("write");
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&writer_path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the writer builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    (directory, binary, object_path, arm_path)
}

/// The four sections, as the assembler writes them: a name, a tab, and the bytes in hex. `.bss` is the
/// one that carries a size and no bytes.
const EMPTY: &str = "text\t\nrodata\t\ndata\t\nbss\t0\n";

fn program() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bootstrap/object/write.yev"
    ))
    .expect("the writer's source is there")
}

#[test]
fn the_object_a_program_with_no_instructions_gets_is_stage_zeros_object() {
    let (directory, binary, object_path, _arm_path) = built(EMPTY);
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

/// The same object for the other machine: `e_machine` is the one field that moves - its low byte,
/// 0x3e against 0xb7, the high byte being zero on both - and a writer that got it wrong would produce
/// an object that links for the wrong target and says nothing.
#[test]
fn the_same_object_for_the_arm_differs_only_in_its_machine() {
    let (directory, binary, object_path, arm_path) = built(EMPTY);
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&arm_path).expect("the arm object is written");
    let x86 = std::fs::read(&object_path).expect("the x86 object is written");
    let empty = yev::yma::Assembly { items: vec![] };
    let theirs = yev::elf::object_for(Machine::AArch64, &empty).expect("Stage 0 writes it");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        mine, theirs,
        "the arm object is not the one Stage 0 writes for the same program"
    );
    let differing: Vec<usize> = mine
        .iter()
        .zip(x86.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(
        differing,
        vec![18],
        "the two machines' objects differ at bytes other than `e_machine`: {differing:?}"
    );
}

/// A program with one instruction in it: the section sizes and the offsets after them are no longer
/// the empty program's, and the object has to move every one of them. `ret` is one byte, so the
/// sections after it start on the next eight-byte boundary rather than where the header ends.
#[test]
fn the_object_a_program_with_one_instruction_gets_is_stage_zeros_object() {
    let (directory, binary, object_path, _arm_path) = built("text\tc3\nrodata\t\ndata\t\nbss\t0\n");
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&object_path).expect("the object is written");
    let assembly = yev::yma::parse("ret\n").expect("the program parses");
    let theirs = yev::elf::object_for(Machine::X86_64, &assembly).expect("Stage 0 writes it");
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

/// A program that names something: the symbol table carries the label as well as the section
/// symbols, the string table holds its name, and every offset after the symbol table moves.
#[test]
fn the_object_a_program_that_names_a_label_gets_is_stage_zeros_object() {
    let (directory, binary, object_path, _arm_path) =
        built("text\tc3\nrodata\t\ndata\t\nbss\t0\nsym\tstart\t1\t0\tl\n");
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&object_path).expect("the object is written");
    let assembly = yev::yma::parse("start:\n    ret\n").expect("the program parses");
    let theirs = yev::elf::object_for(Machine::X86_64, &assembly).expect("Stage 0 writes it");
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

/// A program with a fixup: the relocation table comes before the symbol table and names it, the
/// section count and every index after it move, and the addend is a negative number written in two's
/// complement - which the writer got wrong until `unsigned_mod` replaced `%` on the bytes.
#[test]
fn the_object_a_program_with_a_fixup_gets_is_stage_zeros_object() {
    let (directory, binary, object_path, _arm_path) = built(
        "text\te800000000c3\nrodata\t\ndata\t\nbss\t0\nsym\tstart\t1\t5\tl\nrel\t1\t1\t4\tstart\t-4\n",
    );
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&object_path).expect("the object is written");
    let assembly =
        yev::yma::parse("    call start\nstart:\n    ret\n").expect("the program parses");
    let theirs = yev::elf::object_for(Machine::X86_64, &assembly).expect("Stage 0 writes it");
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

/// A program with a frame: the unwind description is the CIE and one entry a function, each entry
/// naming its function through a relocation of its own, and the symbol table says which names the
/// linker resolves. `main` is a `.globl`, so it is a global and `sh_info` counts the locals.
#[test]
fn the_object_a_program_with_a_frame_gets_is_stage_zeros_object() {
    let (directory, binary, object_path, _arm_path) =
        built("text\tc3\nrodata\t\ndata\t\nbss\t0\nsym\tmain\t1\t0\tg\nframe\tmain\t0\t1\t0e10\n");
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&object_path).expect("the object is written");
    let text = "    .globl main\nmain:\n    .cfi_startproc\n    .cfi_def_cfa_offset 16\n    ret\n    .cfi_endproc\n";
    let assembly = yev::yma::parse(text).expect("the program parses");
    let theirs = yev::elf::object_for(Machine::X86_64, &assembly).expect("Stage 0 writes it");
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

/// A program with a fixup in `.data`: a name written into a section rather than called. The table is
/// its own, `.rela.data`, and it sits after `.rela.text` in the order the sections are in, so every
/// index after it moves - which is what a writer that only moved the count would get wrong.
#[test]
fn the_object_a_program_with_a_data_fixup_gets_is_stage_zeros_object() {
    let (directory, binary, object_path, _arm_path) = built(
        "text\tc3\nrodata\t\ndata\t0000000000000000\nbss\t0\nsym\tthing\t3\t0\tl\nrel\t3\t0\t1\tthing\t0\n",
    );
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&object_path).expect("the object is written");
    let text = "    .text\n    ret\n    .data\nthing:\n    .quad thing\n";
    let assembly = yev::yma::parse(text).expect("the program parses");
    let theirs = yev::elf::object_for(Machine::X86_64, &assembly).expect("Stage 0 writes it");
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

/// A program with a fixup in each of the two sections that can hold one: both tables exist, in the
/// order the sections are in, and every index after the first of them moves twice. This is the case
/// the bootstrap program is - 11,460 fixups in `.text` and one in `.data` - so it is tested rather
/// than argued from the two single-table tests.
#[test]
fn the_object_a_program_with_a_fixup_in_each_section_gets_is_stage_zeros_object() {
    let (directory, binary, object_path, _arm_path) = built(
        "text\te800000000c3\nrodata\t\ndata\t0000000000000000\nbss\t0\nsym\tstart\t1\t5\tl\nsym\tthing\t3\t0\tl\nrel\t1\t1\t4\tstart\t-4\nrel\t3\t0\t1\tthing\t0\n",
    );
    let run = common::output(&binary, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(&object_path).expect("the object is written");
    let text = "    .text\n    call start\nstart:\n    ret\n    .data\nthing:\n    .quad thing\n";
    let assembly = yev::yma::parse(text).expect("the program parses");
    let theirs = yev::elf::object_for(Machine::X86_64, &assembly).expect("Stage 0 writes it");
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
