//! Each encoding pinned to the architecture manual, because there is no host assembler for this
//! target to compare bytes against.

#[test]
fn movz_takes_its_bytes_from_the_manual() {
    // C6.2.202 MOVZ: sf=1 opc=10 100101 hw=00 imm16 Rd
    //   1101 0010 100 imm16(16) Rd(5)  ->  0xD2800000 | imm16 << 5 | Rd
    assert_eq!(yev::aarch64::movz_x(0, 0), 0xD280_0000);
    assert_eq!(yev::aarch64::movz_x(8, 93), 0xD280_0BA8);
    // Field by field, so a reader can check the shift rather than trust it: 93 = 0x5D, and
    // 0x5D << 5 = 0xBA0, and Rd 8 sets the bottom three bits.
    assert_eq!(0x5Du32 << 5, 0xBA0);
    assert_eq!(0xD280_0000u32 | 0xBA0 | 8, 0xD280_0BA8);
}

#[test]
fn svc_takes_its_bytes_from_the_manual() {
    // C6.2.245 SVC: 11010100 000 imm16 00001  ->  0xD4000001 | imm16 << 5
    assert_eq!(yev::aarch64::svc(0), 0xD400_0001);
}

#[test]
fn the_exit_program_is_three_words_in_the_order_the_kernel_expects() {
    let text = yev::aarch64::exit_program(0);
    assert_eq!(text.len(), 12);
    assert_eq!(&text[0..4], &[0x00, 0x00, 0x80, 0xD2]); // mov x0, #0
    assert_eq!(&text[4..8], &[0xA8, 0x0B, 0x80, 0xD2]); // mov x8, #93
    assert_eq!(&text[8..12], &[0x01, 0x00, 0x00, 0xD4]); // svc #0
}

#[test]
fn an_immediate_that_does_not_fit_the_field_is_refused_at_the_site() {
    let text = ".text\n_start:\n    mov x0, #65536\n";
    let refused = yev::aarch64::parse(text).expect_err("65536 does not fit a 16-bit field");
    let sentence = format!("{refused:?}");
    assert!(
        sentence.contains("65536") && sentence.contains("65535"),
        "the refusal names the value and the range: {sentence}"
    );
    // The span is the operand's place in the text, not the file's first byte.
    assert!(
        sentence.contains("start: 18"),
        "the span points at the instruction: {sentence}"
    );
    // The control: the largest value that does fit is accepted.
    yev::aarch64::parse(".text\n_start:\n    mov x0, #65535\n").expect("65535 fits");
}

#[test]
fn a_quoted_string_keeps_its_spaces_and_reads_its_escapes() {
    use yev::yma::{Argument, Item};
    let assembly = yev::aarch64::parse(".text\n.ascii \"hello world\"\n").expect("it parses");
    let Item::Directive(directive) = &assembly.items[1] else {
        panic!("the second item is the directive");
    };
    assert_eq!(
        directive.arguments,
        vec![Argument::Text("hello world".to_string())],
        "the space is inside the string, not a second argument"
    );
    // An escape is one byte, not two characters.
    let assembly = yev::aarch64::parse(".text\n.ascii \"hi\\n\"\n").expect("it parses");
    let Item::Directive(directive) = &assembly.items[1] else {
        panic!("the second item is the directive");
    };
    assert_eq!(
        directive.arguments,
        vec![Argument::Text("hi\n".to_string())],
        "the newline is a newline"
    );
}

#[test]
fn an_escape_this_assembler_does_not_read_is_refused() {
    let refused = yev::aarch64::parse(".text\n.ascii \"a\\qb\"\n").expect_err("q is not an escape");
    let sentence = format!("{refused:?}");
    assert!(
        sentence.contains('q') && sentence.contains("escape"),
        "the refusal names the character: {sentence}"
    );
    // A string that opens and does not close is refused too, rather than taking the rest of the
    // line as its body.
    let refused =
        yev::aarch64::parse(".text\n.ascii \"unterminated\n").expect_err("no closing quote");
    assert!(format!("{refused:?}").contains("does not close"));
}

#[test]
fn a_comment_does_not_start_inside_a_quoted_string() {
    use yev::yma::{Argument, Item};
    let assembly =
        yev::aarch64::parse(".text\n.ascii \"see http://example.com/x\"\n").expect("it parses");
    let Item::Directive(directive) = &assembly.items[1] else {
        panic!("the second item is the directive, not a label that swallowed the line");
    };
    assert_eq!(
        directive.arguments,
        vec![Argument::Text("see http://example.com/x".to_string())],
        "a URL inside a string survives the comment cut"
    );
    // And a comment after an instruction is still a comment.
    let assembly = yev::aarch64::parse(".text\n    mov x0, #0 // the status\n").expect("it parses");
    let Item::Instruction(instruction) = &assembly.items[1] else {
        panic!("the second item is the instruction");
    };
    assert_eq!(instruction.mnemonic, "mov", "the instruction survives");
}
