//! The linker's first part, held to the platform's reader (part 31 §31.4 and §31.6).
//!
//! A linker begins by reading the objects it was given. This test reads back an object the YEV
//! assembler wrote and compares every section, every symbol and every relocation with what
//! `readelf` prints for the same file, so a reader that agreed with the writer's own idea of the
//! format rather than with the format would fail here.

use std::process::Command;

use yev::yma;

#[path = "common/mod.rs"]
mod common;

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
    .globl value
value:
    .quad 0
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
        let place = match symbol.place {
            yev::linker::Place::Section(index) => index,
            yev::linker::Place::Undefined => 0,
            yev::linker::Place::Absolute => 0xfff1,
            yev::linker::Place::Common => 0xfff2,
        };
        assert_eq!(section, place, "the section of `{}`: {line}", symbol.name);
        assert_eq!(
            symbol.global,
            fields[4] == "GLOBAL",
            "the binding of `{}`: {line}",
            symbol.name
        );
        compared += 1;
    }
    assert!(compared >= 3, "the reader found {compared} named symbols");
    let text_symbol = read
        .symbols
        .iter()
        .find(|symbol| symbol.section_symbol && symbol.place == yev::linker::Place::Section(1))
        .expect("a section symbol for the section the file numbers 1");
    assert_eq!(
        read.place(text_symbol.place)
            .map(|section| section.name.as_str()),
        Some(".text"),
        "the section symbol the file numbers 1 names `.text`"
    );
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
            object[5] = 2; // big-endian
            object
        },
        {
            let mut object = object();
            object[16] = 2; // an executable, not a relocatable
            object
        },
        {
            let mut object = object();
            object[16] = 3; // a shared object, not a relocatable
            object
        },
        {
            let mut object = object();
            object[18] = 0x28; // a machine that is not x86-64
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
    let map = yev::linker::resolve(&objects, &names()).expect("it resolves");
    let helper = map.find("helper").expect("the name is resolved");
    assert_eq!(helper.object, 1, "`helper` comes from the second object");
    assert_eq!(
        helper.section,
        Some(1),
        "`helper` sits in that object's `.text`, which the file numbers 1"
    );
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
    let refusal = yev::linker::resolve(&objects, &names()).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::DUPLICATE_DEFINITION,
        "{}",
        refusal.message
    );
    assert!(refusal.message.contains("helper"), "{}", refusal.message);
    assert!(
        refusal.message.contains("caller.o") && refusal.message.contains("callee.o"),
        "the message names both files: {}",
        refusal.message
    );
}

#[test]
fn a_name_no_object_defines_is_refused_with_the_object_that_wants_it() {
    let mut caller = CALLER.to_string();
    caller = caller.replace("call helper", "call missing");
    let objects = [object_of(&caller), object_of(CALLEE)];
    let refusal = yev::linker::resolve(&objects, &names()).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::UNDEFINED_SYMBOL,
        "{}",
        refusal.message
    );
    assert!(refusal.message.contains("missing"), "{}", refusal.message);
    assert!(
        refusal.message.contains("caller.o"),
        "the message names the file that wants it: {}",
        refusal.message
    );
}

/// The same comparisons against an object the host's own assembler wrote.
///
/// The reader was written against the object this assembler writes, and a reader that agreed with
/// its own writer would let a shared misreading of the format pass. `as` writes its own: a section
/// symbol per section, a local before the first global, an undefined name, an absolute name and a
/// relocation against a section symbol.
const HOST_TEXT: &str = r#"
    .text
    .globl _start
    .type _start, @function
_start:
    push %rbp
    mov %rsp, %rbp
    call helper
    mov $1, %eax
    pop %rbp
    ret
    .size _start, .-_start
    .local local_before
local_before:
    ret
    .data
    .globl value
value:
    .quad 0
    .quad local_before
    .quad absolute_thing
    .set absolute_thing, 42
    .section .rodata
message:
    .asciz "hi"
"#;

fn host_object(directory: &std::path::Path) -> Vec<u8> {
    let source = directory.join("host.s");
    let object = directory.join("host.o");
    std::fs::write(&source, HOST_TEXT).expect("it is writable");
    let assembled = Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&object)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as refused the text: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    std::fs::read(&object).expect("it is there")
}

#[test]
fn an_object_the_host_wrote_is_read_the_way_the_host_reads_it() {
    let directory = std::env::temp_dir().join("yev-linker-host");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("host.o");
    std::fs::write(&path, host_object(&directory)).expect("it is writable");
    let read = yev::linker::read(&std::fs::read(&path).expect("it is there")).expect("it reads");

    let dump = readelf(&["-S", "-W"], &path);
    let mut sections = 0;
    for section in read
        .sections
        .iter()
        .filter(|section| !section.name.is_empty())
    {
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
        let align: u64 = fields
            .last()
            .expect("an alignment")
            .parse()
            .expect("an alignment");
        assert_eq!(size, section.size, "the size of `{}`: {line}", section.name);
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
        sections += 1;
    }
    assert!(sections >= 4, "the reader found {sections} named sections");

    let dump = readelf(&["-s", "-W"], &path);
    let mut absolute = 0;
    let mut undefined = 0;
    let mut named = 0;
    for symbol in read.symbols.iter().filter(|symbol| !symbol.name.is_empty()) {
        let line = dump
            .lines()
            .find(|line| line.split_whitespace().last() == Some(symbol.name.as_str()))
            .unwrap_or_else(|| panic!("no `{}` in:\n{dump}", symbol.name));
        let fields: Vec<&str> = line.split_whitespace().collect();
        let value = u64::from_str_radix(fields[1], 16).expect("a value");
        assert_eq!(
            value, symbol.value,
            "the value of `{}`: {line}",
            symbol.name
        );
        match symbol.place {
            yev::linker::Place::Section(index) => {
                let stated: usize = fields[6].parse().expect("a section index");
                assert_eq!(stated, index, "the section of `{}`: {line}", symbol.name);
                let section = read.sections.get(index).expect("an index the object has");
                assert!(
                    !section.name.is_empty(),
                    "`{}` points at a section, not at the null section: {line}",
                    symbol.name
                );
            }
            yev::linker::Place::Absolute => {
                assert_eq!(fields[6], "ABS", "`{}` is absolute: {line}", symbol.name);
                absolute += 1;
            }
            yev::linker::Place::Undefined => {
                assert_eq!(fields[6], "UND", "`{}` is undefined: {line}", symbol.name);
                undefined += 1;
            }
            yev::linker::Place::Common => panic!("no common block in this text"),
        }
        assert_eq!(
            symbol.global,
            fields[4] == "GLOBAL",
            "the binding of `{}`: {line}",
            symbol.name
        );
        named += 1;
    }
    assert!(named >= 4, "the reader found {named} named symbols");
    assert_eq!(absolute, 1, "the text has one absolute name");
    assert_eq!(undefined, 1, "the text has one undefined name");

    let dump = readelf(&["-r", "-W"], &path);
    let mut compared = 0;
    for relocation in &read.relocations {
        let line = dump
            .lines()
            .find(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                fields.len() > 3
                    && u64::from_str_radix(fields[0], 16).ok() == Some(relocation.offset)
            })
            .unwrap_or_else(|| panic!("no relocation at {:x}:\n{dump}", relocation.offset));
        let fields: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(
            fields[2],
            yev::linker::relocation_name(relocation.kind),
            "the type at {:x}: {line}",
            relocation.offset
        );
        compared += 1;
    }
    assert!(compared >= 2, "the reader found {compared} relocations");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_relocation_type_the_linker_does_not_apply_is_refused_by_name() {
    // `undef@GOTPCREL` is `R_X86_64_REX_GOTPCRELX`, type 42, which this linker does not apply.
    let directory = std::env::temp_dir().join("yev-linker-type");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let source = directory.join("got.s");
    std::fs::write(
        &source,
        "    .text\n    .globl _start\n_start:\n    movq undef@GOTPCREL(%rip), %rax\n    ret\n",
    )
    .expect("it is writable");
    let path = directory.join("got.o");
    let assembled = Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&path)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as refused the text: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let object = yev::linker::read(&std::fs::read(&path).expect("it is there")).expect("it reads");
    assert!(
        object
            .relocations
            .iter()
            .any(|relocation| relocation.kind == 42),
        "the object carries the type the host wrote"
    );
    let refusal =
        yev::linker::resolve(&[object], &["got.o".to_string()]).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::RELOCATION_TYPE,
        "{}",
        refusal.message
    );
    assert!(
        refusal.message.contains("R_X86_64_42"),
        "the message names the type: {}",
        refusal.message
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_constructor_array_is_refused_rather_than_linked_without_running_it() {
    let directory = std::env::temp_dir().join("yev-linker-init");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let source = directory.join("init.s");
    std::fs::write(
        &source,
        "    .text\n    .globl _start\n_start:\n    ret\n    .section .init_array,\"aw\"\n    .quad _start\n",
    )
    .expect("it is writable");
    let path = directory.join("init.o");
    let assembled = Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&path)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as refused the text: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let object = yev::linker::read(&std::fs::read(&path).expect("it is there")).expect("it reads");
    let refusal =
        yev::linker::resolve(&[object], &["got.o".to_string()]).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::CONSTRUCTOR_ARRAY,
        "{}",
        refusal.message
    );
    assert!(
        refusal.message.contains(".init_array"),
        "the message names the section: {}",
        refusal.message
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The names the linker was given, in the order it was given them.
fn names() -> Vec<String> {
    vec!["caller.o".to_string(), "callee.o".to_string()]
}

/// An object the host assembles from a text, read back.
fn host_object_from(directory: &std::path::Path, name: &str, text: &str) -> yev::linker::Object {
    let source = directory.join(format!("{name}.s"));
    let object = directory.join(format!("{name}.o"));
    std::fs::write(&source, text).expect("it is writable");
    let assembled = Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&object)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as refused the text: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    yev::linker::read(&std::fs::read(&object).expect("it is there")).expect("it reads")
}

#[test]
fn an_absolute_definition_resolves_to_its_number_and_not_to_a_place() {
    let directory = std::env::temp_dir().join("yev-linker-absolute");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let defines = host_object_from(
        &directory,
        "defines",
        "    .globl absolute_thing\n    .set absolute_thing, 42\n    .text\n    .globl helper\nhelper:\n    ret\n",
    );
    let refers = host_object_from(
        &directory,
        "refers",
        "    .text\n    .globl _start\n_start:\n    call helper\n    .quad absolute_thing\n    ret\n",
    );
    let objects = [refers, defines];
    let map = yev::linker::resolve(&objects, &["refers.o".to_string(), "defines.o".to_string()])
        .expect("it resolves");
    let absolute = map
        .find("absolute_thing")
        .expect("the absolute name is in the map");
    assert_eq!(
        absolute.value, 42,
        "the name stands for the number it was set to"
    );
    assert_eq!(
        absolute.section, None,
        "an absolute name has no section, which is what a relocation against it adds"
    );
    let report = map.report(&["refers.o".to_string(), "defines.o".to_string()]);
    assert!(
        report.contains("absolute 0x2a"),
        "the map says the name is absolute: {report}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_common_block_is_refused_because_the_linker_would_have_to_place_it() {
    let directory = std::env::temp_dir().join("yev-linker-common");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let object = host_object_from(
        &directory,
        "common",
        "    .text\n    .globl _start\n_start:\n    ret\n    .comm block, 8\n",
    );
    let refusal =
        yev::linker::resolve(&[object], &["common.o".to_string()]).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::COMMON_BLOCK,
        "{}",
        refusal.message
    );
    assert!(refusal.message.contains("block"), "{}", refusal.message);
    assert!(
        refusal.message.contains("common.o"),
        "the message names the file: {}",
        refusal.message
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_program_with_no_entry_point_is_refused_rather_than_linked_with_an_entry_of_zero() {
    // `CALLEE` defines `helper` and no `_start`, and nothing refers to `_start`, so the
    // undefined-name refusal cannot catch this: without its own refusal the link would succeed with
    // an entry of zero.
    let objects = [object_of(CALLEE)];
    let refusal =
        yev::linker::resolve(&objects, &["callee.o".to_string()]).expect_err("it is refused");
    assert_eq!(refusal.code, yev::linker::NO_ENTRY, "{}", refusal.message);
    assert!(
        refusal.message.contains("_start"),
        "the message names the entry point: {}",
        refusal.message
    );
}

/// A program whose exit status is the memory it touched: it stores 5 into `.data`, stores 7 into
/// `.bss`, and exits with their sum. A `.data` placed in a read-only segment faults; a `.bss` that
/// took file bytes or was not zero reads something other than 7; and a segment with a wrong size
/// faults or truncates. The status is the sum, so every one of those is a wrong status rather than a
/// byte nobody looks at.
const MEMORY: &str = r#"
    .text
    .globl _start
_start:
    mov rax, 5
    mov [rip+cell], rax
    mov rcx, 7
    mov [rip+scratch], rcx
    mov rdx, 3
    mov [rip+arena+524288], rdx
    mov rax, [rip+cell]
    add rax, [rip+scratch]
    add rax, [rip+arena+524288]
    mov rdi, rax
    mov rax, 60
    syscall
    .data
    .globl cell
cell:
    .quad 0
    .bss
    .globl scratch
scratch:
    .space 8
    .globl arena
arena:
    .space 1048576
"#;

fn linked(name: &str, texts: &[&str]) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(format!("yev-linked-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let mut objects = Vec::new();
    let mut names = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let assembly = yma::parse(text).expect("it parses");
        let bytes = yev::elf::object(&assembly).expect("it assembles");
        objects.push(yev::linker::open(&bytes, &format!("input{index}.o")).expect("it opens"));
        names.push(format!("input{index}.o"));
    }
    let binary = yev::linker::link(&objects, &names).expect("it links");
    let path = directory.join("program");
    std::fs::write(&path, binary).expect("it is writable");
    let mut permissions = std::fs::metadata(&path).expect("it is there").permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(&path, permissions).expect("it is executable");
    path
}

#[test]
fn the_executable_is_the_one_the_layout_rule_describes() {
    let path = linked("layout", &[MEMORY]);
    let headers = run(Command::new("readelf").arg("-h").arg(&path), "readelf -h");
    assert!(headers.contains("EXEC (Executable file)"), "{headers}");
    assert!(
        headers.contains("Advanced Micro Devices X86-64"),
        "{headers}"
    );
    let entry = headers
        .lines()
        .find(|line| line.contains("Entry point address"))
        .and_then(|line| line.split("0x").nth(1))
        .map(|value| u64::from_str_radix(value.trim(), 16).expect("an address"))
        .expect("an entry point");
    assert!(
        (yev::linker::BASE..yev::linker::BASE + 0x10000).contains(&entry),
        "the entry point is inside the file: {entry:#x}"
    );

    // The segments, line by line: the headers read-only, one per permission after them, and the
    // stack present and not executable.
    let segments = run(
        Command::new("readelf").arg("-l").arg("-W").arg(&path),
        "readelf -l",
    );
    let loads: Vec<&str> = segments
        .lines()
        .filter(|line| line.trim_start().starts_with("LOAD"))
        .collect();
    assert_eq!(
        loads.len(),
        4,
        "the file has four loadable segments:\n{segments}"
    );
    for (index, line) in loads.iter().enumerate() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let offset =
            u64::from_str_radix(fields[1].trim_start_matches("0x"), 16).expect("an offset");
        let address =
            u64::from_str_radix(fields[2].trim_start_matches("0x"), 16).expect("an address");
        let flags = fields[6..fields.len() - 1].join(" ");
        assert_eq!(
            address - offset,
            yev::linker::BASE,
            "segment {index} maps its file offset where its address says: {line}"
        );
        let expected = ["R", "R E", "R", "RW"][index];
        assert_eq!(
            flags, expected,
            "segment {index} has its permission: {line}"
        );
    }
    let stack = segments
        .lines()
        .find(|line| line.contains("GNU_STACK"))
        .unwrap_or_else(|| panic!("no GNU_STACK segment:\n{segments}"));
    assert!(
        stack.contains("RW") && !stack.contains('E'),
        "the stack is readable and writable and not executable: {stack}"
    );

    // Every segment's file and memory size is the range of the sections it holds: a segment with a
    // size that does not match its sections is the one structural relation a run will not always
    // catch.
    let sections = run(
        Command::new("readelf").arg("-S").arg("-W").arg(&path),
        "readelf -S",
    );
    let mut placed: Vec<(u64, u64, bool)> = Vec::new(); // address, size, is NOBITS
    for line in sections.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let Some(at) = fields.iter().position(|field| field.starts_with('.')) else {
            continue;
        };
        if fields.len() <= at + 4 || at < 2 {
            continue;
        }
        let address = u64::from_str_radix(fields[at + 2], 16).expect("an address");
        let size = u64::from_str_radix(fields[at + 4], 16).expect("a size");
        let kind = fields[at + 1];
        if address == 0 || (size == 0 && kind != "NOBITS") {
            continue;
        }
        placed.push((address, size, kind == "NOBITS"));
    }
    for line in loads.iter() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let address =
            u64::from_str_radix(fields[2].trim_start_matches("0x"), 16).expect("an address");
        let file_size =
            u64::from_str_radix(fields[4].trim_start_matches("0x"), 16).expect("a file size");
        let memory_size =
            u64::from_str_radix(fields[5].trim_start_matches("0x"), 16).expect("a memory size");
        assert!(
            file_size <= memory_size,
            "a segment cannot carry more file bytes than memory bytes: {line}"
        );
        let offset =
            u64::from_str_radix(fields[1].trim_start_matches("0x"), 16).expect("an offset");
        let length = std::fs::metadata(&path).expect("the file").len();
        assert!(
            offset + file_size <= length,
            "a segment's file bytes are in the file ({offset:#x} + {file_size:#x} > {length:#x}): \
             {line}"
        );
        let held: Vec<&(u64, u64, bool)> = placed
            .iter()
            .filter(|(at, size, _)| *at >= address && at + size <= address + memory_size)
            .collect();
        if held.is_empty() {
            continue;
        }
        let end = held
            .iter()
            .map(|(at, size, _)| at + size)
            .max()
            .expect("an end");
        assert_eq!(
            memory_size,
            end - address,
            "the segment at {address:#x} holds the sections it says: {line}"
        );
        let with_bytes: Vec<u64> = held
            .iter()
            .filter(|(_, _, nobits)| !*nobits)
            .map(|(at, size, _)| at + size)
            .collect();
        let file_end = with_bytes.iter().copied().max().unwrap_or(address);
        assert_eq!(
            file_size,
            file_end - address,
            "the segment at {address:#x} carries the bytes of its sections and no more: {line}"
        );
    }

    // The entry point is `_start`, and `_start` is where the executable's own code begins.
    let symbols = run(
        Command::new("readelf").arg("-s").arg("-W").arg(&path),
        "readelf -s",
    );
    let start = symbols
        .lines()
        .find(|line| line.split_whitespace().last() == Some("_start"))
        .unwrap_or_else(|| panic!("no `_start` in:\n{symbols}"));
    let fields: Vec<&str> = start.split_whitespace().collect();
    let address = u64::from_str_radix(fields[1], 16).expect("an address");
    assert_eq!(address, entry, "`e_entry` is `_start`: {start}");

    // And it runs: the program stores into `.data` and `.bss` and exits with what it read back, so
    // a writable section in a read-only segment, a `.bss` with file bytes, or a segment of the wrong
    // size is a wrong status rather than a byte nobody looks at.
    let status = Command::new(&path).status().expect("it runs");
    assert_eq!(
        status.code(),
        Some(15),
        "the program wrote 5 to `.data`, 7 to `.bss` and 3 half a mebibyte into the arena, and read \
         all three back"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("a directory"));
}

/// A command that must succeed, and its output.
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
/// A program that needs all three relocation kinds: a call (`R_X86_64_PLT32`), a RIP-relative load
/// (`R_X86_64_PC32`) and a `.quad` naming a label (`R_X86_64_64`). Its exit status is the value the
/// relocated load found, so a wrong addend is a wrong status rather than a wrong byte nobody reads.
const RELOCATES: &str = r#"
    .text
    .globl _start
_start:
    call helper
    mov rdi, rax
    mov rax, 60
    syscall
    .globl helper
helper:
    movq [rip+value], 2
    mov rax, [rip+value]
    ret
    .data
    .globl value
value:
    .quad 0
    .globl address_of_message
address_of_message:
    .quad message
    .rodata
    .globl message
message:
    .ascii "hi\n"
"#;

#[test]
fn the_relocations_are_written_into_the_placed_bytes() {
    let path = linked("relocations", &[RELOCATES]);
    let status = Command::new(&path).status().expect("it runs");
    assert_eq!(
        status.code(),
        Some(2),
        "the program's status is the value the RIP-relative store and load carried"
    );

    // The absolute relocation names `message`, and the word in `.data` is its address in the
    // executable. `readelf` says what address the symbol has; the file says what was written.
    let symbols = run(
        Command::new("readelf").arg("-s").arg("-W").arg(&path),
        "readelf -s",
    );
    let address_of = |name: &str| -> u64 {
        let line = symbols
            .lines()
            .find(|line| line.split_whitespace().last() == Some(name))
            .unwrap_or_else(|| panic!("no `{name}` in:\n{symbols}"));
        u64::from_str_radix(line.split_whitespace().nth(1).expect("a value"), 16)
            .expect("an address")
    };
    let message = address_of("message");
    let counter = address_of("address_of_message");
    let bytes = std::fs::read(&path).expect("it is there");
    let at = (counter - yev::linker::BASE) as usize;
    let word = u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"));
    assert_eq!(
        word, message,
        "the `.quad message` in `.data` holds `message`'s address"
    );

    // The call is a relative displacement: the four bytes after its opcode take the callee's
    // address minus the field's own address.
    let start = address_of("_start");
    let field = start + 1;
    let at = (field - yev::linker::BASE) as usize;
    let displacement = i32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
    let helper = address_of("helper");
    assert_eq!(
        field as i64 + 4 + displacement as i64,
        helper as i64,
        "the call's displacement lands on `helper`"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("a directory"));
}

/// An object this assembler wrote, opened the way the linker opens one.
fn opened(text: &str) -> yev::linker::Object {
    let assembly = yma::parse(text).expect("it parses");
    let bytes = yev::elf::object(&assembly).expect("it assembles");
    yev::linker::open(&bytes, "program.o").expect("it opens")
}

/// The bytes of an object this assembler wrote, and the offset of the version word in its note.
fn object_and_note(text: &str) -> (Vec<u8>, usize) {
    let assembly = yma::parse(text).expect("it parses");
    let bytes = yev::elf::object(&assembly).expect("it assembles");
    let owner = bytes
        .windows(8)
        .position(|window| &window[0..4] == b"YEV\0" && window[4..8] == 1u32.to_le_bytes())
        .expect("the note is in the file");
    (bytes, owner + 4)
}

#[test]
fn an_object_that_does_not_say_which_version_it_is_is_refused_by_name() {
    let (bytes, _) = object_and_note(MEMORY);
    // The note is renamed rather than cut, so the file is still a well-formed object whose only
    // difference is that it carries no `.note.yev`.
    let mut without = bytes.clone();
    let at = without
        .windows(10)
        .position(|window| window == b".note.yev\0")
        .expect("the name is in the section names");
    without[at..at + 10].copy_from_slice(b".note.yex\0");
    let refusal = yev::linker::open(&without, "old.o").expect_err("it is refused");
    assert_eq!(refusal.code, yev::linker::NOT_DATED, "{}", refusal.message);
    assert!(refusal.message.contains("old.o"), "{}", refusal.message);
    assert!(
        refusal.message.contains("no `.note.yev`"),
        "the message says the marker is missing: {}",
        refusal.message
    );
}

#[test]
fn an_object_whose_note_is_owned_by_someone_else_is_refused_with_the_owner() {
    let (mut bytes, at) = object_and_note(MEMORY);
    let owner = at - 4;
    bytes[owner..owner + 4].copy_from_slice(b"ACME");
    let refusal = yev::linker::open(&bytes, "other.o").expect_err("it is refused");
    assert_eq!(refusal.code, yev::linker::NOT_DATED, "{}", refusal.message);
    assert!(
        refusal.message.contains("ACME"),
        "the message names the owner: {}",
        refusal.message
    );
}

#[test]
fn an_object_of_another_format_version_is_refused_with_both_versions() {
    let (mut bytes, at) = object_and_note(MEMORY);
    bytes[at..at + 4].copy_from_slice(&2u32.to_le_bytes());
    let refusal = yev::linker::open(&bytes, "future.o").expect_err("it is refused");
    assert_eq!(refusal.code, yev::linker::NOT_DATED, "{}", refusal.message);
    assert!(
        refusal.message.contains("version 2") && refusal.message.contains("version 1"),
        "the message names both versions: {}",
        refusal.message
    );
}

#[test]
fn an_object_of_this_format_version_opens_and_links() {
    let object = opened(MEMORY);
    assert!(
        object.section(".note.yev").is_some(),
        "the object carries the note"
    );
    let linked = yev::linker::link(&[object], &["program.o".to_string()]).expect("it links");
    assert!(!linked.is_empty(), "the executable is written");
}

#[test]
fn a_file_that_is_not_an_object_is_refused_as_that_and_not_as_a_version_problem() {
    let refusal = yev::linker::open(b"not", "short.o").expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::NOT_AN_OBJECT,
        "the file's own checks come first: {}",
        refusal.message
    );
}

#[test]
fn a_note_that_is_not_a_version_note_says_so_rather_than_saying_there_is_no_note() {
    let (bytes, at) = object_and_note(MEMORY);
    // The descriptor's length is set to zero: the section is there, and it is not a version note.
    let mut empty_descriptor = bytes.clone();
    empty_descriptor[at - 12..at - 8].copy_from_slice(&0u32.to_le_bytes());
    let refusal = yev::linker::open(&empty_descriptor, "odd.o").expect_err("it is refused");
    assert_eq!(refusal.code, yev::linker::NOT_DATED, "{}", refusal.message);
    assert!(
        refusal.message.contains("not a version note"),
        "the message says the note is not a version note: {}",
        refusal.message
    );
    assert!(
        !refusal.message.contains("carries no"),
        "the file does carry a note: {}",
        refusal.message
    );

    // And the type is checked, because the writer writes it.
    let mut wrong_type = bytes;
    wrong_type[at - 8..at - 4].copy_from_slice(&2u32.to_le_bytes());
    let refusal = yev::linker::open(&wrong_type, "typed.o").expect_err("it is refused");
    assert!(
        refusal.message.contains("type is 2"),
        "the message names the type: {}",
        refusal.message
    );
}

#[test]
fn a_link_refuses_an_object_it_cannot_date() {
    let assembly = yma::parse(MEMORY).expect("it parses");
    let bytes = yev::elf::object(&assembly).expect("it assembles");
    let object = yev::linker::read(&bytes).expect("it reads");
    assert_eq!(object.version(), None, "a plain read dates nothing");
    let refusal =
        yev::linker::link(&[object], &["undated.o".to_string()]).expect_err("it is refused");
    assert_eq!(refusal.code, yev::linker::NOT_DATED, "{}", refusal.message);
    assert!(
        refusal.message.contains("undated.o"),
        "the message names the file: {}",
        refusal.message
    );
}

#[test]
fn a_section_that_arrives_with_an_address_is_refused_rather_than_laid_on_top_of() {
    let assembly = yma::parse(MEMORY).expect("it parses");
    let mut bytes = yev::elf::object(&assembly).expect("it assembles");
    // The object's own `.text` section header is given an address, which a relocatable object does
    // not carry: the linker places the sections, and a section that has placed itself would overlap
    // whatever the linker puts where it claims to be.
    let shoff = u64::from_le_bytes(bytes[40..48].try_into().expect("eight bytes")) as usize;
    let shentsize = u16::from_le_bytes(bytes[58..60].try_into().expect("two bytes")) as usize;
    let shnum = u16::from_le_bytes(bytes[60..62].try_into().expect("two bytes")) as usize;
    let shstrndx = u16::from_le_bytes(bytes[62..64].try_into().expect("two bytes")) as usize;
    let names = u64::from_le_bytes(
        bytes[shoff + shstrndx * shentsize + 24..shoff + shstrndx * shentsize + 32]
            .try_into()
            .expect("eight bytes"),
    ) as usize;
    let mut patched = false;
    for index in 0..shnum {
        let header = shoff + index * shentsize;
        let name_at = names
            + u32::from_le_bytes(bytes[header..header + 4].try_into().expect("four")) as usize;
        let end = bytes[name_at..]
            .iter()
            .position(|byte| *byte == 0)
            .map(|length| name_at + length)
            .unwrap_or(bytes.len());
        if &bytes[name_at..end] == b".text" {
            bytes[header + 16..header + 24].copy_from_slice(&0x401000u64.to_le_bytes());
            patched = true;
        }
    }
    assert!(patched, "the object has a `.text` section");
    let object = yev::linker::open(&bytes, "placed.o").expect("it opens");
    let refusal =
        yev::linker::link(&[object], &["placed.o".to_string()]).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::PLACED_SECTION,
        "{}",
        refusal.message
    );
    assert!(
        refusal.message.contains(".text") && refusal.message.contains("placed.o"),
        "the message names the section and the file: {}",
        refusal.message
    );
}

#[test]
fn a_layout_that_does_not_fit_the_address_space_is_refused_rather_than_wrapped() {
    let assembly = yma::parse(MEMORY).expect("it parses");
    let mut bytes = yev::elf::object(&assembly).expect("it assembles");
    // A `.bss` of nearly the whole address space: placing it would take the cursor past the last
    // address, and a wrapped cursor puts the next section on top of the first one.
    let shoff = u64::from_le_bytes(bytes[40..48].try_into().expect("eight bytes")) as usize;
    let shentsize = u16::from_le_bytes(bytes[58..60].try_into().expect("two bytes")) as usize;
    let shnum = u16::from_le_bytes(bytes[60..62].try_into().expect("two bytes")) as usize;
    let shstrndx = u16::from_le_bytes(bytes[62..64].try_into().expect("two bytes")) as usize;
    let names = u64::from_le_bytes(
        bytes[shoff + shstrndx * shentsize + 24..shoff + shstrndx * shentsize + 32]
            .try_into()
            .expect("eight bytes"),
    ) as usize;
    let mut patched = false;
    for index in 0..shnum {
        let header = shoff + index * shentsize;
        let name_at = names
            + u32::from_le_bytes(bytes[header..header + 4].try_into().expect("four")) as usize;
        let end = bytes[name_at..]
            .iter()
            .position(|byte| *byte == 0)
            .map(|length| name_at + length)
            .unwrap_or(bytes.len());
        if &bytes[name_at..end] == b".bss" {
            bytes[header + 32..header + 40]
                .copy_from_slice(&0xffff_ffff_ffff_dff0u64.to_le_bytes());
            patched = true;
        }
    }
    assert!(patched, "the object has a `.bss` section");
    let object = yev::linker::open(&bytes, "huge.o").expect("it opens");
    let refusal = yev::linker::link(&[object], &["huge.o".to_string()]).expect_err("it is refused");
    assert_eq!(
        refusal.code,
        yev::linker::ADDRESS_SPACE,
        "{}",
        refusal.message
    );
    assert!(
        refusal.message.contains("huge.o") && refusal.message.contains(".bss"),
        "the message names the file and the section: {}",
        refusal.message
    );
}
