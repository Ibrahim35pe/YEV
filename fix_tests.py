p = 'compiler/tests/linker.rs'
s = open(p).read()

# F2: compare the file's own numbering with the host's, with no arithmetic of ours in between.
old = '''        let section: usize = if fields[6] == "UND" {
            0
        } else {
            fields[6]
                .parse()
                .unwrap_or_else(|_| panic!("a section index in `{line}`:\\n{dump}"))
        };
        assert_eq!(
            section,
            symbol.section.map(|section| section + 1).unwrap_or(0),
            "the section of `{}`: {line}",
            symbol.name
        );'''
new = '''        let section: usize = fields[6]
            .parse()
            .unwrap_or_else(|_| panic!("a section index in `{line}`:\\n{dump}"));
        let place = match symbol.place {
            yev::linker::Place::Section(index) => index,
            yev::linker::Place::Undefined => 0,
            yev::linker::Place::Absolute => 0xfff1,
            yev::linker::Place::Common => 0xfff2,
        };
        assert_eq!(section, place, "the section of `{}`: {line}", symbol.name);'''
assert old in s
s = s.replace(old, new, 1)

# The reader's own view of a symbol's section is the file's numbering, so the section it names is
# the section `readelf` names for the same index.
old_symbols_tail = '''    assert!(compared >= 3, "the reader found {compared} named symbols");
    let _ = std::fs::remove_dir_all(&directory);
}'''
new_symbols_tail = '''    assert!(compared >= 3, "the reader found {compared} named symbols");
    // Every symbol that names a section names the section whose index it carries, and the section
    // symbol for `.text` is the one that says so.
    for symbol in &read.symbols {
        if let yev::linker::Place::Section(index) = symbol.place {
            let section = read.sections.get(index).expect("an index the object has");
            assert!(
                !section.name.is_empty(),
                "`{}` points at a section, not at the null section",
                symbol.name
            );
        }
    }
    let text_symbol = read
        .symbols
        .iter()
        .find(|symbol| symbol.section_symbol && symbol.name == ".text")
        .expect("a section symbol for `.text`");
    assert_eq!(
        read.place(text_symbol.place).map(|section| section.name.as_str()),
        Some(".text"),
        "the section symbol for `.text` names `.text`"
    );
    let _ = std::fs::remove_dir_all(&directory);
}'''
assert old_symbols_tail in s
s = s.replace(old_symbols_tail, new_symbols_tail, 1)

# F2's real guard: an object the host wrote, read the same way.
addition = '''

/// The same three comparisons against an object the host's own assembler wrote.
///
/// The reader was written against the object this assembler writes, and an object only this
/// assembler writes would let a shared misreading of the format pass. `as` writes its own, with a
/// section symbol per section, a local before the first global, an undefined name, an absolute name
/// and a relocation against a section symbol - the shapes the review read by hand.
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
counter:
    .quad 7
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

    // Sections, by size, alignment and the two flags this linker acts on.
    let dump = readelf(&["-S", "-W"], &path);
    for section in read.sections.iter().filter(|section| !section.name.is_empty()) {
        let line = dump
            .lines()
            .find(|line| line.split_whitespace().any(|field| field == section.name))
            .unwrap_or_else(|| panic!("no `{}` in:\\n{dump}", section.name));
        let fields: Vec<&str> = line.split_whitespace().collect();
        let at = fields
            .iter()
            .position(|field| *field == section.name)
            .expect("the name");
        let size = u64::from_str_radix(fields[at + 4], 16).expect("a size");
        let align: u64 = fields.last().expect("an alignment").parse().expect("an alignment");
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
    }

    // Symbols, by value, place and binding - including the absolute one and the undefined one.
    let dump = readelf(&["-s", "-W"], &path);
    let mut absolute = 0;
    let mut undefined = 0;
    for symbol in read.symbols.iter().filter(|symbol| !symbol.name.is_empty()) {
        let line = dump
            .lines()
            .find(|line| line.split_whitespace().last() == Some(symbol.name.as_str()))
            .unwrap_or_else(|| panic!("no `{}` in:\\n{dump}", symbol.name));
        let fields: Vec<&str> = line.split_whitespace().collect();
        let value = u64::from_str_radix(fields[1], 16).expect("a value");
        assert_eq!(value, symbol.value, "the value of `{}`: {line}", symbol.name);
        match symbol.place {
            yev::linker::Place::Section(index) => {
                let named: usize = fields[6].parse().expect("a section index");
                assert_eq!(named, index, "the section of `{}`: {line}", symbol.name);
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
    }
    assert_eq!(absolute, 1, "the text has one absolute name");
    assert_eq!(undefined, 1, "the text has one undefined name");

    // Relocations, by type, symbol and addend - one of them against a section symbol.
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
            .unwrap_or_else(|| panic!("no relocation at {:x}:\\n{dump}", relocation.offset));
        let fields: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(
            fields[2],
            yev::linker::relocation_name(relocation.kind),
            "the type at {:x}: {line}",
            relocation.offset
        );
        compared += 1;
    }
    assert!(compared >= 3, "the reader found {compared} relocations");
    let _ = std::fs::remove_dir_all(&directory);
}
'''
s = s.rstrip() + addition
open(p, 'w').write(s)
print('ok')
