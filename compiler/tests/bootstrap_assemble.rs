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

use yev::target::Machine;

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
/// the 2,169 cases on the tree this row produces, the nearest failing value is 10,027,008 (the run
/// reaches the end of the arena and stops with YEV5029, 10,027,006 of 10,027,008) and the nearest
/// passing one is 10,092,544, probed in steps of 65,536. The ten cases the fault path added moved
/// the pair by one step from the 2,159-case tree, where the pair was 9,961,472 and 10,027,008. A
/// measurement is only comparable with another one taken at the same size.
const ARENA: usize = 10_092_544;

/// The encoder in YEV, built with the path of the file it reads written into it.
fn built() -> (common::Scratch, PathBuf) {
    built_with(&cases())
}

/// The same project, given another cases text: the encoder does not care where a line came from, and
/// the translation's own test hands it the lines the translation wrote.
fn built_with(cases_text: &str) -> (common::Scratch, PathBuf) {
    let directory = common::scratch();
    let cases_path = directory.join("cases.txt");
    std::fs::write(&cases_path, cases_text).expect("the cases are written");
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
    for name in ["walk.yev", "dialect.yev"] {
        std::fs::write(
            project.join("src").join(name),
            std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../bootstrap/assemble/src")
                    .join(name),
            )
            .expect("the module is there"),
        )
        .expect("the module is written");
    }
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

// ---- the walk ----

/// The assembler's project, built with `MODE` set to `walk` and the two paths written in: the program
/// it reads and the lines it writes. The project is the one that ships - its own `yev.toml`, its own
/// two modules - and only the constants move, which is how the language passes an argument.
/// Which class a refusal falls in. Read once per refusal, so the printed counts and the assertion
/// are the same classification rather than two expressions that happen to agree today.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// The compiler refuses the program: the case's point is the refusal.
    Refused,
    /// The lowering does not reach the construct yet (YEV5016).
    Unlowered,
    /// The emitter does not compile the construct yet (YEV5028).
    Unemitted,
    /// The walk or the writer refuses it, which is a defect in this chain.
    Chain,
}

fn class_of(line: &str) -> Refusal {
    if line.contains("the compiler refuses it") {
        Refusal::Refused
    } else if line.contains("it does not lower") {
        Refusal::Unlowered
    } else if line.contains("the emitter does not write it") {
        Refusal::Unemitted
    } else {
        Refusal::Chain
    }
}

/// The first line of a message, short enough to group refusals by it.
fn short(message: &str) -> String {
    let line = message.lines().next().unwrap_or("");
    let cut: String = line.chars().take(110).collect();
    if cut.len() < line.len() {
        format!("{cut}...")
    } else {
        cut
    }
}

fn walk_built(directory: &common::Scratch) -> PathBuf {
    walk_built_with(directory, ARENA)
}

/// The walk, built with the arena it runs in: a corpus program's lines are larger than the cases
/// file the encoder is measured on, and the walk holds a program's sections as it reads it.
fn walk_built_with(directory: &common::Scratch, arena: usize) -> PathBuf {
    let project = directory.join("assembler");
    std::fs::create_dir_all(project.join("src")).expect("the project is there");
    let toml = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/assemble/yev.toml"),
    )
    .expect("the project's toml is there");
    std::fs::write(project.join("yev.toml"), toml).expect("the project is written");
    std::fs::write(
        project.join("src/assemble.yev"),
        program()
            .replace(
                "let MODE: String = \"cases\";",
                "let MODE: String = \"walk\";",
            )
            .replace(
                "/yev/assemble/units.txt",
                &directory.join("units.txt").display().to_string(),
            )
            .replace(
                "/yev/assemble/lines.txt",
                &directory.join("lines.txt").display().to_string(),
            ),
    )
    .expect("the entry is written");
    std::fs::write(project.join("src/encode.yev"), module()).expect("the encoder is written");
    for module in ["walk.yev", "dialect.yev"] {
        std::fs::write(
            project.join("src").join(module),
            std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../bootstrap/assemble/src")
                    .join(module),
            )
            .expect("the module is there"),
        )
        .expect("the module is written");
    }
    let binary = directory.join("walk");
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&project)
        .arg("-o")
        .arg(&binary)
        .arg("--arena-bytes")
        .arg(arena.to_string())
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the walk builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    binary
}

/// What the walk must answer for a program, one case a shape of the object: a label, a fixup, a frame
/// and the unwind rules, and a numeric label - which is not a symbol at all, so the line names the
/// section's own symbol and carries the label's offset in the addend.
const WALKED: [(&str, &str); 4] = [
    (
        "start:\n    ret\n",
        "text\tc3\nrodata\t\ndata\t\nbss\t0\nsym\tstart\t1\t0\tl\n",
    ),
    (
        "    call start\nstart:\n    ret\n",
        "text\te800000000c3\nrodata\t\ndata\t\nbss\t0\nsym\tstart\t1\t5\tl\nrel\t1\t1\t4\t#7\t-4\n",
    ),
    (
        "    .globl main\nmain:\n    .cfi_startproc\n    .cfi_def_cfa_offset 16\n    ret\n    .cfi_endproc\n",
        "text\tc3\nrodata\t\ndata\t\nbss\t0\nsym\tmain\t1\t0\tg\nframe\tmain\t0\t1\t0e10\n",
    ),
    (
        "    .text\nstart:\n    jmp 1f\n    ret\n1:\n    ret\n",
        "text\te900000000c3c3\nrodata\t\ndata\t\nbss\t0\nsym\tstart\t1\t0\tl\nrel\t1\t1\t4\t@1\t2\n",
    ),
];

#[test]
fn the_walk_writes_the_lines_the_writer_reads() {
    let directory = common::scratch();
    let binary = walk_built(&directory);
    for (text, expected) in WALKED {
        std::fs::write(directory.join("program.txt"), text).expect("the program is written");
        std::fs::write(
            directory.join("units.txt"),
            format!(
                "{}\t{}\n",
                directory.join("program.txt").display(),
                text.len()
            ),
        )
        .expect("the unit list is written");
        let run = common::output(&binary, Some(&directory)).expect("the walk runs");
        assert!(
            run.status.success(),
            "the walk runs on `{text}`: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let got =
            std::fs::read_to_string(directory.join("lines.txt")).expect("the lines are written");
        assert_eq!(got, expected, "the walk of `{text}`");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// The unwind rules, held to the ABI's register numbers rather than to the encoder's: `%rbp` is 6 in
/// DWARF and 5 in the encoding, so a walk that reused the encoder's index would write 0x85 where the
/// frame table needs 0x86 and describe a frame that unwinds through the wrong register.
#[test]
fn the_walk_writes_a_saved_register_by_its_dwarf_number() {
    let directory = common::scratch();
    let binary = walk_built(&directory);
    let text = "    .globl main\nmain:\n    .cfi_startproc\n    .cfi_offset %rbp, -16\n    .cfi_restore %rbx\n    .cfi_def_cfa_register %rbp\n    ret\n    .cfi_endproc\n";
    std::fs::write(directory.join("program.txt"), text).expect("the program is written");
    std::fs::write(
        directory.join("units.txt"),
        format!(
            "{}\t{}\n",
            directory.join("program.txt").display(),
            text.len()
        ),
    )
    .expect("the unit list is written");
    let run = common::output(&binary, Some(&directory)).expect("the walk runs");
    assert!(
        run.status.success(),
        "the walk runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let got = std::fs::read_to_string(directory.join("lines.txt")).expect("the lines are written");
    let _ = std::fs::remove_dir_all(&directory);
    // The whole output, not only the line the name is about: the frame's rules are 0x86 (rbp, 6),
    // 0x02 (16/8), 0xc3 (rbx, 3), 0x0d 0x06 (rbp, 6), and the five lines beside it are held with them
    // so that a change anywhere in this program's output is this test's to answer for.
    assert_eq!(
        got,
        "text\tc3\nrodata\t\ndata\t\nbss\t0\nsym\tmain\t1\t0\tg\nframe\tmain\t0\t1\t8602c30d06\n",
        "the walk's six lines for the saved-register program"
    );
}

/// The same program walked as one unit and as two: the offsets, the labels and the frame carry across
/// the boundary, because a unit is where the reading stops and not where the program does. A program
/// larger than a text is read a unit at a time, so the boundary must change nothing.
#[test]
fn the_walk_answers_the_same_lines_for_a_program_split_into_units() {
    let directory = common::scratch();
    let binary = walk_built(&directory);
    let text = "    .globl main\nmain:\n    .cfi_startproc\n    .cfi_def_cfa_offset 16\n    ret\n    .cfi_endproc\n";
    std::fs::write(directory.join("program.txt"), text).expect("the program is written");
    std::fs::write(
        directory.join("units.txt"),
        format!(
            "{}\t{}\n",
            directory.join("program.txt").display(),
            text.len()
        ),
    )
    .expect("the unit list is written");
    let run = common::output(&binary, Some(&directory)).expect("the walk runs");
    assert!(
        run.status.success(),
        "the walk runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let whole =
        std::fs::read_to_string(directory.join("lines.txt")).expect("the lines are written");

    let (head, tail) = text.split_at(text.find("    ret\n").expect("the split point"));
    let first = directory.join("first.txt");
    let second = directory.join("second.txt");
    std::fs::write(&first, head).expect("the first unit is written");
    std::fs::write(&second, tail).expect("the second unit is written");
    std::fs::write(
        directory.join("units.txt"),
        format!(
            "{}\t{}\n{}\t{}\n",
            first.display(),
            head.len(),
            second.display(),
            tail.len()
        ),
    )
    .expect("the unit list is written");
    let run = common::output(&binary, Some(&directory)).expect("the walk runs");
    assert!(
        run.status.success(),
        "the walk runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let split =
        std::fs::read_to_string(directory.join("lines.txt")).expect("the lines are written");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        split, whole,
        "a program walked in two units answers other lines than in one"
    );
}

// ---- the translation ----

/// Every assembly the back end writes over the conformance corpus: the text the translation has to
/// read, and the text `yma-cases.txt` was taken from.
fn emitted() -> Vec<String> {
    use yev::source::Source;
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|other| other.to_str()),
                Some("yev" | "notutf8")
            )
        })
        .collect();
    cases.sort();
    let mut assemblies = Vec::new();
    for path in cases {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let source = Source::new(path.to_string_lossy().to_string(), text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        let Ok(module) = yev::lower_optimised(&compiled) else {
            continue;
        };
        if let Ok(assembly) = yev::native::assembly(&module) {
            assemblies.push(assembly);
        }
    }
    assemblies
}

/// The assembler's project, built with `MODE` set to `translate`.
fn translate_built(directory: &common::Scratch) -> PathBuf {
    let project = directory.join("translator");
    std::fs::create_dir_all(project.join("src")).expect("the project is there");
    let toml = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/assemble/yev.toml"),
    )
    .expect("the project's toml is there");
    std::fs::write(project.join("yev.toml"), toml).expect("the project is written");
    std::fs::write(
        project.join("src/assemble.yev"),
        program()
            .replace(
                "let MODE: String = \"cases\";",
                "let MODE: String = \"translate\";",
            )
            .replace(
                "/yev/assemble/units.txt",
                &directory.join("units.txt").display().to_string(),
            )
            .replace(
                "/yev/assemble/lines.txt",
                &directory.join("lines.txt").display().to_string(),
            ),
    )
    .expect("the entry is written");
    std::fs::write(project.join("src/encode.yev"), module()).expect("the encoder is written");
    for name in ["walk.yev", "dialect.yev"] {
        std::fs::write(
            project.join("src").join(name),
            std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../bootstrap/assemble/src")
                    .join(name),
            )
            .expect("the module is there"),
        )
        .expect("the module is written");
    }
    let binary = directory.join("translate");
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
        "the translator builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    binary
}

/// The translation, held to the case file the way the emitter's lines were: every instruction line the
/// back end writes, translated, must be a case line - and the encoder must give it the bytes the table
/// records. The first half is the translation's; the second is that the line it wrote is the line the
/// encoder already knows.
#[test]
fn the_translation_reads_every_line_the_emitter_writes() {
    let directory = common::scratch();
    let binary = translate_built(&directory);
    let program_path = directory.join("program.txt");
    let mut translated: Vec<String> = Vec::new();
    for text in emitted() {
        std::fs::write(&program_path, &text).expect("the program is written");
        std::fs::write(
            directory.join("units.txt"),
            format!("{}\t{}\n", program_path.display(), text.len()),
        )
        .expect("the unit list is written");
        let run = common::output(&binary, Some(&directory)).expect("the translation runs");
        assert!(
            run.status.success(),
            "the translation runs: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let got =
            std::fs::read_to_string(directory.join("lines.txt")).expect("the lines are written");
        for line in got.lines() {
            translated.push(line.to_string());
        }
    }
    let cases: Vec<String> = table("yma-cases.txt").lines().map(str::to_string).collect();
    let known: std::collections::BTreeSet<&str> = cases.iter().map(String::as_str).collect();
    let mut missing: Vec<&String> = Vec::new();
    let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for line in &translated {
        let body = line.trim();
        if body.is_empty() || body.starts_with('.') || body.ends_with(':') {
            continue;
        }
        if !known.contains(body) && seen.insert(body) {
            missing.push(line);
        }
    }
    assert!(
        missing.is_empty(),
        "{} translated lines are not case lines: {:?}",
        missing.len(),
        missing.iter().take(10).collect::<Vec<_>>()
    );

    // The second half: the lines the translation wrote, in the case file's order, through the encoder.
    let mut ordered = String::new();
    for case in &cases {
        ordered.push_str(case);
        ordered.push('\n');
    }
    let (_other, encoder) = built_with(&ordered);
    let run = common::output(&encoder, None).expect("the assembler runs");
    assert!(
        run.status.success(),
        "the assembler runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let got = String::from_utf8_lossy(&run.stdout).to_string();
    let bytes: Vec<String> = table("yma-bytes.txt").lines().map(str::to_string).collect();
    let mine: Vec<String> = got
        .lines()
        .map(|line| format!("{}\t{}", field(line, 1), field(line, 2)))
        .collect();
    let _ = std::fs::remove_dir_all(&directory);
    if let Some(difference) = differences(&mine, &bytes, "bytes") {
        panic!("{difference}");
    }
}

/// The writer, built with the paths of the files it reads and writes written into it.
fn writer_built(directory: &common::Scratch) -> PathBuf {
    writer_built_with(directory, ARENA)
}

/// The writer, built with the arena it runs in: a program the corpus keeps is larger than the cases
/// file the encoder is measured on, and the writer holds its program's lines while it writes.
fn writer_built_with(directory: &common::Scratch, arena: usize) -> PathBuf {
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/object/write.yev"),
    )
    .expect("the writer is there");
    let path = directory.join("write.yev");
    std::fs::write(
        &path,
        source
            .replace(
                "/yev/object/empty.o",
                &directory.join("out.o").display().to_string(),
            )
            .replace(
                "/yev/object/empty-arm.o",
                &directory.join("out-arm.o").display().to_string(),
            )
            .replace(
                "/yev/object/program.txt",
                &directory.join("writer-units.txt").display().to_string(),
            ),
    )
    .expect("the writer is written");
    let binary = directory.join("write");
    let build = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .arg("--arena-bytes")
        .arg(arena.to_string())
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the writer builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    binary
}

/// The whole chain for one program: the text the back end writes, walked into the lines the writer
/// reads, written into an object - and that object held to Stage 0's byte for byte. The eight object
/// tests prove the writer against a program's lines; this proves the lines the walk actually writes,
/// which is where the relocation's symbol changed from a name to an index.
#[test]
fn the_walk_and_the_writer_make_stage_zeros_object_for_a_framed_program() {
    let directory = common::scratch();
    let walk = walk_built(&directory);
    let writer = writer_built(&directory);
    // A frame and a fixup in one program: the frame is the unwind description the writer builds from
    // the walk's lines, and the call is the relocation whose symbol the walk now writes as an index.
    // The `.rodata` at the end is the other thing the walk has to read the way the assembler does:
    // a `.byte` line is a list of values, and a walk that reads only the first one writes an object
    // whose read-only data is short by the rest.
    let text = "    .globl main\nmain:\n    .cfi_startproc\n    .cfi_def_cfa_offset 16\n    call start\nstart:\n    ret\n    .cfi_endproc\n    .section .rodata\n    .byte 1, 2, 3\n    .byte 4, 5\n    .text\n";
    let program_path = directory.join("program.txt");
    std::fs::write(&program_path, text).expect("the program is written");
    std::fs::write(
        directory.join("units.txt"),
        format!("{}\t{}\n", program_path.display(), text.len()),
    )
    .expect("the unit list is written");
    let run = common::output(&walk, Some(&directory)).expect("the walk runs");
    assert!(
        run.status.success(),
        "the walk runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let lines = std::fs::read(directory.join("lines.txt")).expect("the lines are written");
    std::fs::write(
        directory.join("writer-units.txt"),
        format!(
            "{}\t{}\n",
            directory.join("lines.txt").display(),
            lines.len()
        ),
    )
    .expect("the writer's unit list is written");
    let run = common::output(&writer, Some(&directory)).expect("the writer runs");
    assert!(
        run.status.success(),
        "the writer runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let mine = std::fs::read(directory.join("out.o")).expect("the object is written");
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
        "the first byte that differs is {first}: the walk and the writer have {:?}, Stage 0 has {:?}",
        mine.get(first),
        theirs.get(first)
    );
}

/// The corpus: every case the conformance suite keeps, by path, in a fixed order.
fn corpus() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is there")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().map(|kind| kind == "yev").unwrap_or(false))
        .collect();
    paths.sort();
    paths
}

/// The whole chain over every program in the corpus, one line a program: the text the back end
/// writes, walked into the lines the writer reads, written into an object, and that object held to
/// Stage 0's for the same text - both files through the length check that says a file ends where its
/// own section header table says it does.
///
/// A case the compiler refuses is not a program this chain can be held to: the conformance suite
/// keeps those for their diagnostics, and they are counted and named rather than dropped quietly.
#[test]
fn the_chain_writes_stage_zeros_object_for_every_program_in_the_corpus() {
    let directory = common::scratch();
    let walk = walk_built_with(&directory, 268_435_456);
    let writer = writer_built_with(&directory, 268_435_456);
    let mut compared = 0usize;
    let mut matched = 0usize;
    let mut refused: Vec<String> = Vec::new();
    let mut differed: Vec<String> = Vec::new();
    for path in corpus() {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_default();
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(_) => {
                refused.push(format!("{name}: the file could not be read"));
                continue;
            }
        };
        let source = yev::Source::new(&name, source);
        let compiled = match yev::compile(&source) {
            Ok(compiled) => compiled,
            Err(diagnostic) => {
                refused.push(format!(
                    "{name}: the compiler refuses it, {}: {}",
                    diagnostic.code,
                    short(&diagnostic.message)
                ));
                continue;
            }
        };
        let module = match yev::lower_optimised(&compiled) {
            Ok(module) => module,
            Err(diagnostic) => {
                refused.push(format!(
                    "{name}: it does not lower, {}: {}",
                    diagnostic.code,
                    short(&diagnostic.message)
                ));
                continue;
            }
        };
        let text = match yev::native::assembly(&module) {
            Ok(text) => text,
            Err(diagnostic) => {
                refused.push(format!(
                    "{name}: the emitter does not write it, {}: {}",
                    diagnostic.code,
                    short(&diagnostic.message)
                ));
                continue;
            }
        };
        let assembly = match yev::yma::parse(&yev::dialect::to_yma(&text)) {
            Ok(assembly) => assembly,
            Err(diagnostic) => {
                refused.push(format!(
                    "{name}: the assembler does not read it, {}: {}",
                    diagnostic.code,
                    short(&diagnostic.message)
                ));
                continue;
            }
        };
        let theirs = match yev::elf::object_keeping_locals(&assembly) {
            Ok(bytes) => bytes,
            Err(diagnostic) => {
                refused.push(format!(
                    "{name}: Stage 0 does not write it, {}: {}",
                    diagnostic.code,
                    short(&diagnostic.message)
                ));
                continue;
            }
        };
        let program = directory.join("program.txt");
        std::fs::write(&program, &text).expect("the program is written");
        std::fs::write(
            directory.join("units.txt"),
            format!("{}\t{}\n", program.display(), text.len()),
        )
        .expect("the walk's unit list is written");
        let _ = std::fs::remove_file(directory.join("lines.txt"));
        let run = common::output(&walk, Some(&directory)).expect("the walk runs");
        assert!(
            run.status.success(),
            "{name}: the walk runs: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let lines = std::fs::read(directory.join("lines.txt")).expect("the lines are written");
        std::fs::write(
            directory.join("writer-units.txt"),
            format!(
                "{}\t{}\n",
                directory.join("lines.txt").display(),
                lines.len()
            ),
        )
        .expect("the writer's unit list is written");
        let run = common::output(&writer, Some(&directory)).expect("the writer runs");
        assert!(
            run.status.success(),
            "{name}: the writer runs: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let mine = std::fs::read(directory.join("out.o")).expect("the object is written");
        for (whose, bytes) in [("the walked object", &mine), ("Stage 0's object", &theirs)] {
            assert_object_length(whose, &name, bytes);
        }
        let width = mine.len().min(theirs.len());
        let first = mine
            .iter()
            .zip(theirs.iter())
            .position(|(a, b)| a != b)
            .unwrap_or(width);
        compared += width;
        matched += first;
        if first == mine.len() && mine.len() == theirs.len() {
            println!("{name}: compared {} matched {}", mine.len(), mine.len());
        } else {
            println!(
                "{name}: compared {width} matched {first}, differs at byte {first}: walked {:?}, Stage 0 {:?}",
                mine.get(first),
                theirs.get(first)
            );
            differed.push(format!("{name}: first difference at byte {first}"));
        }
    }
    // One classification, read three times: the counts printed, the counts the assertion tests and
    // the rows of the table below all come from this vector, so a summary cannot print a number the
    // assertion has already contradicted.
    let classified: Vec<(Refusal, &String)> =
        refused.iter().map(|line| (class_of(line), line)).collect();
    let negative = classified
        .iter()
        .filter(|(class, _)| *class == Refusal::Refused)
        .count();
    let unlowered = classified
        .iter()
        .filter(|(class, _)| *class == Refusal::Unlowered)
        .count();
    let unemitted = classified
        .iter()
        .filter(|(class, _)| *class == Refusal::Unemitted)
        .count();
    let chain: Vec<&String> = classified
        .iter()
        .filter(|(class, _)| *class == Refusal::Chain)
        .map(|(_, line)| *line)
        .collect();
    println!(
        "{} refused: {negative} the compiler refuses, a case whose point is the refusal; {unlowered} a construct the lowering does not reach yet; {unemitted} a construct the emitter does not compile yet; {} the walk or the writer refuses",
        classified.len(),
        chain.len()
    );
    assert_eq!(
        negative + unlowered + unemitted + chain.len(),
        refused.len(),
        "every refusal is counted once"
    );
    assert!(
        chain.is_empty(),
        "no program the corpus keeps is refused by the walk or by the writer: {chain:?}"
    );
    let mut reasons: std::collections::BTreeMap<String, (usize, Vec<String>)> =
        std::collections::BTreeMap::new();
    for (_, line) in &classified {
        let (name, reason) = line.split_once(": ").expect("a name and a reason");
        let row = reasons.entry(reason.to_string()).or_default();
        row.0 += 1;
        if row.1.len() < 3 {
            row.1.push(name.to_string());
        }
    }
    let mut rows: Vec<_> = reasons.into_iter().collect();
    rows.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
    for (reason, (count, examples)) in &rows {
        println!(
            "{count} refused, {reason} (such as {})",
            examples.join(", ")
        );
    }
    println!(
        "{} programs compared, {} bytes compared, {} bytes matched, {} refused, {} differing",
        corpus().len() - refused.len(),
        compared,
        matched,
        refused.len(),
        differed.len()
    );
    for line in &refused {
        println!("refused: {line}");
    }
    assert!(
        differed.is_empty(),
        "the chain does not write Stage 0's object for {} program(s): {}",
        differed.len(),
        differed.join("; ")
    );
}

/// A file is an object when the section header table it declares ends where the file ends.
fn assert_object_length(whose: &str, name: &str, bytes: &[u8]) {
    assert!(
        bytes.len() >= 64,
        "{name}: {whose} is {} bytes",
        bytes.len()
    );
    let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"));
    let half =
        |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().expect("two bytes")) as usize;
    let table = word(40) as usize;
    let count = half(60);
    let entry = half(58);
    assert_eq!(
        bytes.len(),
        table + count * entry,
        "{name}: {whose} is {} bytes where its own section header table ends at {}",
        bytes.len(),
        table + count * entry
    );
}
