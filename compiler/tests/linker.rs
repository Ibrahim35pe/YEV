//! The linker's first part, held to the platform's reader (part 31 §31.4 and §31.6).
//!
//! A linker begins by reading the objects it was given. This test reads back an object the YEV
//! assembler wrote and compares every section, every symbol and every relocation with what
//! `readelf` prints for the same file, so a reader that agreed with the writer's own idea of the
//! format rather than with the format would fail here.

use std::process::Command;

use yev::yma;

/// A program in YMA: code that calls a name, a text in `.rodata`, a counter in `.data`, and a frame.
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
    call helper
    mov rax, [rip+counter]
    lea rsi, [rip+message]
    mov rdx, 6
    mov rax, 1
    syscall
    pop rbp
    .cfi_def_cfa rsp, 8
    .cfi_restore rbp
    ret
    .cfi_endproc
    .rodata
message:
    .ascii "hello\n"
    .data
counter:
    .quad 7
"#;

fn object() -> Vec<u8> {
    let assembly = yma::parse(PROGRAM).expect("it parses");
    yev::elf::object(&assembly).expect("it assembles")
}

fn readelf(args: &[&str], path: &std::path::Path) -> String {
    let output = Command::new("readelf")
        .args(args)
        .arg(path)
        .output()
        .expect("readelf runs");
    assert!(
        output.status.success(),
        "readelf {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

#[test]
fn every_section_the_reader_finds_is_the_section_the_host_reads() {
    let directory = std::env::temp_dir().join("yev-linker-read");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("program.o");
    std::fs::write(&path, object()).expect("it is writable");

    let read = yev::linker::read(&std::fs::read(&path).expect("it is there")).expect("it reads");
    let dump = readelf(&["-S", "-W"], &path);
    let mut compared = 0;
    for section in &read.sections {
        if section.name.is_empty() {
            continue;
        }
        let line = dump
            .lines()
            .find(|line| line.split_whitespace().any(|field| field == section.name))
            .unwrap_or_else(|| panic!("no `{}` in:\n{dump}", section.name));
        let fields: Vec<&str> = line.split_whitespace().collect();
        let at = fields
            .iter()
            .position(|field| *field == section.name)
            .expect("the name");
        let size = u64::from_str_radix(fields[at + 4], 16).expect("a size");
        assert_eq!(size, section.size, "the size of `{}`: {line}", section.name);
        let align: u64 = fields
            .last()
            .expect("an alignment")
            .parse()
            .expect("an alignment");
        assert_eq!(
            align.max(1),
            section.align,
            "the alignment of `{}`: {line}",
            section.name
        );
        assert_eq!(
            section.is_executable(),
            fields[at + 6].contains('X'),
            "`{}` is executable exactly when the host says so: {line}",
            section.name
        );
        assert_eq!(
            section.is_empty_of_bytes(),
            fields[at + 1] == "NOBITS",
            "`{}` holds no bytes exactly when the host says so: {line}",
            section.name
        );
        compared += 1;
    }
    assert!(compared >= 6, "the reader found {compared} sections");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn every_symbol_the_reader_finds_is_the_symbol_the_host_reads() {
    let directory = std::env::temp_dir().join("yev-linker-symbols");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("program.o");
    std::fs::write(&path, object()).expect("it is writable");

    let read = yev::linker::read(&std::fs::read(&path).expect("it is there")).expect("it reads");
    let dump = readelf(&["-s", "-W"], &path);
    // Every named symbol the object holds, against the line the host prints for it.
    let mut compared = 0;
    for symbol in read.symbols.iter().filter(|symbol| !symbol.name.is_empty()) {
        let line = dump
            .lines()
            .find(|line| line.split_whitespace().last() == Some(symbol.name.as_str()))
            .unwrap_or_else(|| panic!("no `{}` in:\n{dump}", symbol.name));
        let fields: Vec<&str> = line.split_whitespace().collect();
        let value = u64::from_str_radix(fields[1], 16).expect("a value");
        let section: usize = if fields[6] == "UND" {
            0
        } else {
            fields[6]
                .parse()
                .unwrap_or_else(|_| panic!("a section index in `{line}`:\n{dump}"))
        };
        assert_eq!(
            value, symbol.value,
            "the value of `{}`: {line}",
            symbol.name
        );
        assert_eq!(
            section,
            symbol.section.map(|section| section + 1).unwrap_or(0),
            "the section of `{}`: {line}",
            symbol.name
        );
        assert_eq!(
            symbol.global,
            fields[4] == "GLOBAL",
            "the binding of `{}`: {line}",
            symbol.name
        );
        compared += 1;
    }
    assert!(compared >= 3, "the reader found {compared} named symbols");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn every_relocation_the_reader_finds_is_the_relocation_the_host_reads() {
    let directory = std::env::temp_dir().join("yev-linker-relocations");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("program.o");
    std::fs::write(&path, object()).expect("it is writable");

    let read = yev::linker::read(&std::fs::read(&path).expect("it is there")).expect("it reads");
    let dump = readelf(&["-r", "-W"], &path);
    let mut compared = 0;
    for relocation in &read.relocations {
        let section = &read.sections[relocation.section];
        let line = dump
            .lines()
            .find(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                fields.len() > 3
                    && u64::from_str_radix(fields[0], 16).ok() == Some(relocation.offset)
            })
            .unwrap_or_else(|| {
                panic!(
                    "no relocation at {:x} in {}:\n{dump}",
                    relocation.offset, section.name
                )
            });
        let fields: Vec<&str> = line.split_whitespace().collect();
        let kind = yev::linker::relocation_name(relocation.kind);
        assert_eq!(
            fields[2], kind,
            "the type at {:x}: {line}",
            relocation.offset
        );
        let symbol = &read.symbols[relocation.symbol];
        let name = fields[4];
        assert!(
            name.starts_with(symbol.name.as_str()) || symbol.name.is_empty(),
            "the symbol at {:x} is `{}` and the host says `{name}`: {line}",
            relocation.offset,
            symbol.name
        );
        let addend: i64 = match fields.get(4..) {
            Some([_, sign, number]) if *sign == "-" || *sign == "+" => {
                let value: i64 = number.parse().expect("an addend");
                if *sign == "-" {
                    -value
                } else {
                    value
                }
            }
            _ => 0,
        };
        assert_eq!(
            addend, relocation.addend,
            "the addend at {:x}: {line}",
            relocation.offset
        );
        compared += 1;
    }
    assert!(compared >= 4, "the reader found {compared} relocations");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_file_that_is_not_an_object_is_refused_by_name() {
    for bytes in [
        b"not an object".to_vec(),
        vec![0u8; 64],
        {
            let mut object = object();
            object[4] = 1; // a 32-bit class
            object
        },
        {
            let mut object = object();
            object[16] = 2; // an executable, not a relocatable
            object
        },
    ] {
        let refusal = yev::linker::read(&bytes).expect_err("it is refused");
        assert_eq!(
            refusal.code,
            yev::linker::NOT_AN_OBJECT,
            "{}",
            refusal.message
        );
    }
}

/// One object, assembled from a YMA text and read back the way a linker reads it.
fn object_of(text: &str) -> yev::linker::Object {
    let assembly = yma::parse(text).expect("it parses");
    let bytes = yev::elf::object(&assembly).expect("it assembles");
    yev::linker::read(&bytes).expect("it reads")
}

/// A program that calls a name it does not define.
const CALLER: &str = r#"
    .text
    .globl _start
_start:
    call helper
    ret
"#;

/// The name the caller wants.
const CALLEE: &str = r#"
    .text
    .globl helper
helper:
    ret
"#;

#[test]
fn a_name_one_object_defines_and_another_refers_to_resolves_to_the_object_that_defines_it() {
    let objects = [object_of(CALLER), object_of(CALLEE)];
    let map = yev::linker::resolve(&objects).expect("it resolves");
    let helper = map.find("helper").expect("the name is resolved");
    assert_eq!(helper.object, 1, "`helper` comes from the second object");
    assert_eq!(helper.section, 0, "`helper` sits in that object's `.text`");
    let start = map.find("_start").expect("the entry is resolved");
    assert_eq!(start.object, 0, "`_start` comes from the first object");
    let report = map.report(&["caller.o".to_string(), "callee.o".to_string()]);
    assert!(report.contains("helper"), "{report}");
    assert!(
        report.contains("callee.o"),
        "the map names the object: {report}"
    );
    assert!(
        report.contains("caller.o"),
        "the map names the object of every name: {report}"
    );
}

#[test]
fn a_name_defined_in_two_objects_is_refused_by_name() {
    let objects = [object_of(CALLEE), object_of(CALLEE)];
    let refusal = yev::linker::resolve(&objects).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::DUPLICATE_DEFINITION,
        "{}",
        refusal.message
    );
    assert!(refusal.message.contains("helper"), "{}", refusal.message);
    assert!(
        refusal.message.contains('0') && refusal.message.contains('1'),
        "the message names both objects: {}",
        refusal.message
    );
}

#[test]
fn a_name_no_object_defines_is_refused_with_the_object_that_wants_it() {
    let mut caller = CALLER.to_string();
    caller = caller.replace("call helper", "call missing");
    let objects = [object_of(&caller), object_of(CALLEE)];
    let refusal = yev::linker::resolve(&objects).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::UNDEFINED_SYMBOL,
        "{}",
        refusal.message
    );
    assert!(refusal.message.contains("missing"), "{}", refusal.message);
    assert!(
        refusal.message.contains("object 0"),
        "the message names the object that wants it: {}",
        refusal.message
    );
}
