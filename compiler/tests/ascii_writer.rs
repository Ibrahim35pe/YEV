//! The writer and the reader of a `.ascii` argument agree, by construction and by test.
//!
//! The emitter used to write a program's strings with Rust's `{:?}`, which is debug formatting: it
//! escapes a no-break space as `\u{a0}`, a code point, in a directive that carries bytes. An
//! assembler that read that would have to choose UTF-8 for the program, and the choice would be
//! Rust's Debug rules rather than this project's. So the writer escapes exactly the six escapes the
//! reader reads and passes every other character through as its own bytes, and this file is the
//! property that says the two agree.

use yev::target::Machine;

/// The bytes the assembler produces for one written string.
fn assembled(written: &str) -> Vec<u8> {
    let text = format!(".text\n.ascii {written}\n");
    let assembly = yev::yma::parse(&text).expect("the assembler reads what the writer wrote");
    let object = yev::elf::object_for(Machine::X86_64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::X86_64, &object, "the object")
        .expect("the linker reads it back");
    read.sections
        .iter()
        .find(|section| section.name == ".text")
        .expect("a text section")
        .data
        .clone()
}

#[test]
fn every_byte_a_program_can_carry_survives_the_writer_and_the_reader() {
    // Every byte value, written as the character that carries it: the assembler reads text, so a
    // byte that is not part of a character cannot be written at all, and the property is over the
    // characters 0 to 255. Above 127 they are two bytes each in UTF-8, and the writer must pass
    // both through untouched - that is the case `{:?}` got wrong.
    for value in 0u32..=0xFF {
        let character = char::from_u32(value).expect("a character in the first page");
        let text = character.to_string();
        let written = yev::yma::ascii_literal(&text);
        let bytes = assembled(&written);
        assert_eq!(
            bytes,
            text.as_bytes(),
            "the character {value:#04X} survives as its own bytes, and the writer wrote {written}"
        );
    }
}

#[test]
fn each_escape_the_reader_knows_is_the_escape_the_writer_writes() {
    for (character, escape) in [
        ('\n', "\\n"),
        ('\t', "\\t"),
        ('\r', "\\r"),
        ('\\', "\\\\"),
        ('"', "\\\""),
        ('\0', "\\0"),
    ] {
        let written = yev::yma::ascii_literal(character.to_string());
        assert_eq!(
            written,
            format!("\"{escape}\""),
            "the writer writes {character:?} as the escape the reader reads"
        );
        assert_eq!(
            assembled(&written),
            character.to_string().as_bytes(),
            "and the reader gives the byte back"
        );
    }
}

#[test]
fn a_no_break_space_is_its_bytes_and_not_a_code_point_escape() {
    // What this changes: `{:?}` wrote `a\u{a0}b`, and `yma`'s reader keeps an escape it does not
    // know, so a program that printed that string printed the eleven characters of `a\u{a0}b`.
    // The writer writes the space itself, and the reader passes its two bytes through.
    let text = "a\u{a0}b";
    let written = yev::yma::ascii_literal(text);
    assert!(
        !written.contains("u{a0}"),
        "the code point escape is not what a byte directive is written with: {written}"
    );
    assert_eq!(
        assembled(&written),
        text.as_bytes(),
        "the no-break space is its two bytes"
    );
}
