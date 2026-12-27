//! The object the assembler writes, held to the platform's own reader and linker (part 31 §31.6).
//!
//! An object only YEV could read would pass a test of its own and fail the phase, so every guard here
//! asks a tool that has never heard of YEV: `readelf` decodes the file, `ld` links it, the linked
//! program runs and answers, and the frames the object describes are the frames `readelf` prints for
//! the same text assembled by the host.

use std::path::{Path, PathBuf};
use std::process::Command;

use yev::yma;

#[path = "common/mod.rs"]
mod common;

/// A directory of this test's own, so two cases cannot see each other's files.
fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("yev-elf-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory of its own");
    path
}

/// Assembles a YMA text into an object, or reports the refusal the text earned.
fn object(text: &str) -> Result<Vec<u8>, yev::Diagnostic> {
    let assembly = yma::parse(text)?;
    yev::elf::object(&assembly)
}

/// A program written in YMA: a text, a counter in `.data`, a pointer to the text, a scratch run in
/// `.bss`, and a frame described from its first instruction to its last.
const PROGRAM: &str = r#"
    .text
    .globl _start
_start:
    .cfi_startproc
    push rbp
    .cfi_def_cfa_offset 16
    .cfi_offset rbp, -16
    mov rbp, rsp
    .cfi_def_cfa_register rbp
    sub rsp, 16
    mov rdi, 1
    lea rsi, [rip+message]
    mov rdx, 6
    mov rax, 1
    syscall
    mov rax, [rip+counter]
    add rax, 1
    mov [rip+counter], rax
    mov rax, 60
    xor rdi, rdi
    syscall
    pop rbp
    .cfi_def_cfa rsp, 8
    .cfi_restore rbp
    ret
    .cfi_endproc
    .section .rodata
message:
    .ascii "hello\n"
    .section .data
counter:
    .quad 7
pointer:
    .quad message
    .section .bss
scratch:
    .space 64
"#;

/// The same program in the host's own spelling, so the frames it describes can be compared with the
/// frames this assembler describes for the same instructions.
const PROGRAM_ATT: &str = r#"
    .text
    .globl _start
_start:
    .cfi_startproc
    push %rbp
    .cfi_def_cfa_offset 16
    .cfi_offset %rbp, -16
    mov %rsp, %rbp
    .cfi_def_cfa_register %rbp
    sub $16, %rsp
    mov $1, %rdi
    lea message(%rip), %rsi
    mov $6, %rdx
    mov $1, %rax
    syscall
    mov counter(%rip), %rax
    add $1, %rax
    mov %rax, counter(%rip)
    mov $60, %rax
    xor %rdi, %rdi
    syscall
    pop %rbp
    .cfi_def_cfa %rsp, 8
    .cfi_restore %rbp
    ret
    .cfi_endproc
    .section .rodata
message:
    .ascii "hello\n"
    .section .data
counter:
    .quad 7
pointer:
    .quad message
    .section .bss
scratch:
    .space 64
"#;

fn run(command: &mut Command, what: &str) -> String {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("{what}: {error}"));
    assert!(
        output.status.success(),
        "{what} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

/// The four section names the object always carries are directives the assembler reads, so a text
/// that says `.rodata` between two stretches of code means the section it names.
///
/// The back end writes `.section .rodata`, and a reader who has learned `.text`, `.data` and `.bss`
/// will try the fourth by name. This guard asks the host's reader where the label landed rather than
/// asking the assembler whether it accepted the line.
#[test]
fn a_bare_rodata_directive_puts_what_follows_it_in_rodata() {
    let text = r#"
    .text
    .globl _start
_start:
    mov rax, 60
    xor rdi, rdi
    syscall
    .rodata
message:
    .ascii "bye\n"
"#;
    let directory = directory("rodata-directive");
    let path = directory.join("program.o");
    std::fs::write(&path, object(text).expect("it assembles")).expect("it is writable");

    let sections = run(
        Command::new("readelf").arg("-S").arg("-W").arg(&path),
        "readelf -S",
    );
    let line = sections
        .lines()
        .find(|line| line.split_whitespace().any(|field| field == ".rodata"))
        .unwrap_or_else(|| panic!("no .rodata section:\n{sections}"));
    let fields: Vec<&str> = line.split_whitespace().collect();
    let at = fields
        .iter()
        .position(|field| *field == ".rodata")
        .expect("the name is on its own line");
    assert_eq!(fields[at + 1], "PROGBITS", "{line}");
    assert!(
        fields[at + 6].contains('A') && !fields[at + 6].contains('X'),
        "`.rodata` is allocated and not executable: {line}"
    );

    let symbols = run(
        Command::new("readelf").arg("-s").arg("-W").arg(&path),
        "readelf -s",
    );
    let message = symbols
        .lines()
        .find(|line| line.split_whitespace().last() == Some("message"))
        .unwrap_or_else(|| panic!("no symbol `message`:\n{symbols}"));
    let index: usize = message
        .split_whitespace()
        .nth(6)
        .expect("a section index")
        .parse()
        .expect("a number");
    let named: usize = fields[1].trim_end_matches(']').parse().expect("the index");
    assert_eq!(
        index, named,
        "`message` sits in the object's `.rodata`: {message}"
    );

    let contents = run(
        Command::new("readelf").arg("-x").arg(".rodata").arg(&path),
        "readelf -x",
    );
    assert!(
        contents.contains("62 79 65 0a") || contents.contains("6279650a"),
        "`.rodata` holds the text: {contents}"
    );
}

#[test]
fn the_hosts_reader_decodes_the_object() {
    let directory = directory("readelf");
    let path = directory.join("program.o");
    std::fs::write(&path, object(PROGRAM).expect("it assembles")).expect("it is writable");

    let header = run(Command::new("readelf").arg("-h").arg(&path), "readelf -h");
    assert!(header.contains("REL (Relocatable file)"), "{header}");
    assert!(header.contains("Advanced Micro Devices X86-64"), "{header}");

    let sections = run(Command::new("readelf").arg("-S").arg(&path), "readelf -S");
    for section in [
        ".text",
        ".rodata",
        ".data",
        ".bss",
        ".eh_frame",
        ".rela.text",
        ".rela.data",
        ".symtab",
        ".strtab",
        ".shstrtab",
    ] {
        assert!(
            sections.contains(section),
            "the object has no `{section}`: {sections}"
        );
    }

    let symbols = run(Command::new("readelf").arg("-s").arg(&path), "readelf -s");
    assert!(
        symbols.contains("_start") && symbols.contains("GLOBAL"),
        "the exported name is in the table: {symbols}"
    );
    assert!(
        symbols.contains("message") && symbols.contains("LOCAL"),
        "a name the text did not export is local: {symbols}"
    );

    let relocations = run(Command::new("readelf").arg("-r").arg(&path), "readelf -r");
    assert!(
        relocations.contains("R_X86_64_PC32"),
        "a RIP-relative operand is a PC32 relocation: {relocations}"
    );
    assert!(
        relocations.contains("R_X86_64_64"),
        "a `.quad name` is an absolute 64-bit relocation: {relocations}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_hosts_linker_links_it_and_the_program_runs() {
    let directory = directory("link");
    let path = directory.join("program.o");
    let binary = directory.join("program");
    std::fs::write(&path, object(PROGRAM).expect("it assembles")).expect("it is writable");
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary)
        .arg(&path)
        .output()
        .expect("ld runs");
    assert!(
        linked.status.success(),
        "ld refused the object: {}",
        String::from_utf8_lossy(&linked.stderr)
    );
    let ran = Command::new(&binary).output().expect("the program runs");
    assert!(ran.status.success(), "the program stopped: {ran:?}");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "hello\n",
        "the program writes what its `.rodata` holds"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The rows of a `readelf --debug-dump=frames-interp` dump, without the headers: one row per address
/// the description changes at, with the frame address and the registers saved there.
fn frame_rows(dump: &str) -> Vec<String> {
    dump.lines()
        .filter(|line| {
            let line = line.trim_start();
            line.len() > 16
                && line[..16].chars().all(|c| c.is_ascii_hexdigit())
                && line.as_bytes()[16] == b' '
        })
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

#[test]
fn the_frames_are_the_frames_the_host_describes_for_the_same_text() {
    // Both objects are linked into an executable before their frames are read: a pointer that names a
    // function is filled in by the linker, so an object read on its own describes a location the
    // linker has not written yet. The comparison is therefore of the two linked programs, which is
    // the thing a debugger would actually walk.
    let directory = directory("frames");
    let mine = directory.join("mine.o");
    let theirs = directory.join("theirs.o");
    std::fs::write(&mine, object(PROGRAM).expect("it assembles")).expect("it is writable");
    let source = directory.join("program.s");
    std::fs::write(&source, PROGRAM_ATT).expect("it is writable");
    run(
        Command::new("as")
            .arg("--64")
            .arg("-o")
            .arg(&theirs)
            .arg(&source),
        "as",
    );
    let our_binary = directory.join("mine");
    let their_binary = directory.join("theirs");
    run(
        Command::new("ld").arg("-o").arg(&our_binary).arg(&mine),
        "ld on the YEV object",
    );
    run(
        Command::new("ld").arg("-o").arg(&their_binary).arg(&theirs),
        "ld on the host's object",
    );
    let our_dump = run(
        Command::new("readelf")
            .arg("--debug-dump=frames-interp")
            .arg(&our_binary),
        "readelf on the YEV program",
    );
    let their_dump = run(
        Command::new("readelf")
            .arg("--debug-dump=frames-interp")
            .arg(&their_binary),
        "readelf on the host's program",
    );
    let ours = frame_rows(&our_dump);
    let host = frame_rows(&their_dump);
    assert!(
        !host.is_empty(),
        "the host's program describes a frame: {their_dump}"
    );
    assert_eq!(
        ours, host,
        "the frame the object describes is not the one the host describes for the same text:\n\
         YEV:\n{our_dump}\nhost:\n{their_dump}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_label_defined_twice_is_refused_by_name() {
    let error = object("    .text\nfirst:\n    ret\nfirst:\n    ret\n").expect_err("it is refused");
    assert_eq!(error.code, yev::elf::DUPLICATE_LABEL);
    assert!(error.message.contains("first"), "{}", error.message);
}

#[test]
fn bytes_written_into_a_section_of_no_bytes_are_refused() {
    let error = object("    .bss\nhere:\n    .ascii \"x\"\n").expect_err("it is refused");
    assert_eq!(error.code, yev::elf::DATA_IN_BSS);
    assert!(error.message.contains(".bss"), "{}", error.message);
}

#[test]
fn a_register_an_address_cannot_be_made_of_is_refused() {
    for (text, register) in [
        ("    mov rax, [rbp+rsp*8]\n", "rsp"),
        ("    mov rax, [eax]\n", "eax"),
    ] {
        let error = object(text).expect_err("it is refused");
        assert_eq!(error.code, yma::MEMORY_REGISTER, "{text}");
        assert!(
            error.message.contains(register),
            "the message names the register: {}",
            error.message
        );
    }
}

#[test]
fn a_directive_argument_of_the_wrong_kind_is_refused() {
    for text in [
        "    .text\n    .byte \"x\"\n",
        "    .text\n    .space \"x\"\n",
        "    .text\n    .quad \"x\"\n",
        "    .text\n    .globl 3\n",
        "    .section\n",
    ] {
        let error = object(text).expect_err("it is refused");
        assert_eq!(error.code, yev::elf::ARGUMENT_KIND, "{text}");
    }
}

#[test]
fn a_section_whose_flags_or_type_are_not_the_targets_is_refused() {
    for text in [
        "    .section .weird, \"aq\", @progbits\n",
        "    .section .weird, \"a\", @note\n",
    ] {
        let error = object(text).expect_err("it is refused");
        assert_eq!(error.code, yev::elf::SECTION_FLAGS, "{text}");
    }
}

#[test]
fn a_space_of_no_size_is_refused() {
    let error = object("    .bss\n    .space -8\n").expect_err("it is refused");
    assert_eq!(error.code, yev::elf::SPACE_SIZE);
}

#[test]
fn a_frame_that_names_no_code_is_refused() {
    let error = object("    .text\n    .cfi_startproc\n    ret\n    .cfi_endproc\n")
        .expect_err("it is refused");
    assert_eq!(error.code, yev::elf::UNNAMED_FRAME);
}

#[test]
fn a_frame_directive_outside_a_frame_is_refused() {
    let error =
        object("    .text\nhere:\n    .cfi_def_cfa_offset 16\n").expect_err("it is refused");
    assert_eq!(error.code, yev::elf::UNNAMED_FRAME);
}

/// The object's own bytes are the platform's header: this reads them without a tool, so a field the
/// reader above would tolerate is still checked here.
#[test]
fn the_header_names_the_target_and_the_section_table() {
    let bytes = object("    .text\nname:\n    ret\n").expect("it assembles");
    assert_eq!(&bytes[0..4], &[0x7f, b'E', b'L', b'F']);
    assert_eq!(bytes[4], 2, "a 64-bit object");
    assert_eq!(bytes[5], 1, "little-endian");
    let kind = u16::from_le_bytes([bytes[16], bytes[17]]);
    assert_eq!(kind, 1, "ET_REL");
    let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    assert_eq!(machine, 62, "EM_X86_64");
    let count = u16::from_le_bytes([bytes[60], bytes[61]]) as usize;
    let shstrtab = u16::from_le_bytes([bytes[62], bytes[63]]) as usize;
    assert!(
        shstrtab < count,
        "the section-name table is one of the sections"
    );
    let shoff = u64::from_le_bytes(bytes[40..48].try_into().expect("eight bytes")) as usize;
    assert_eq!(
        shoff + count * 64,
        bytes.len(),
        "the section headers end the file"
    );
    let _ = Path::new(".");
}
