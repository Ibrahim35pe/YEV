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

/// The words the new forms encode to, each with the manual page it comes from. A wrong field here
/// is a program that runs and computes something else, so every one of these is stated as a number
/// rather than checked by running it.
#[test]
fn the_arithmetic_forms_encode_the_words_the_manual_gives() {
    let cases: [(&str, u32, &str); 20] = [
        // ADD (immediate), C6.2.4: `sf=1, op=0, S=0, 100010, sh=0, imm12=64, Rn=31 (SP), Rd=31`.
        ("sub sp, sp, #64", 0xD101_03FF, "SUB (immediate), C6.2.266"),
        ("add sp, sp, #64", 0x9101_03FF, "ADD (immediate), C6.2.4"),
        // `MOV Xd, SP` is the ADD (immediate) alias with `imm12=0` and `Rn=31`.
        ("mov x29, sp", 0x9100_03FD, "MOV (to/from SP), C6.2.202"),
        ("mov sp, x29", 0x9100_03BF, "MOV (to/from SP), C6.2.202"),
        // `MOV Xd, Xm` is ORR (shifted register), C6.2.206: `opc=01, 01010, Rm, Rn=31 (ZR), Rd`.
        (
            "mov x10, x0",
            0xAA00_03EA,
            "ORR (shifted register), C6.2.206",
        ),
        ("add x9, sp, #63", 0x9100_FFE9, "ADD (immediate), C6.2.4"),
        ("sub x9, x9, #1", 0xD100_0529, "SUB (immediate), C6.2.266"),
        // SUB (shifted register), C6.2.267: `sf=1, op=1, S=0, 01011, shift=00, 0, Rm, imm6=0, Rn, Rd`.
        (
            "sub x2, x2, x9",
            0xCB09_0042,
            "SUB (shifted register), C6.2.267",
        ),
        // `ADDS` and `SUBS` are the same two forms with `S=1`: C6.2.5 and C6.2.281. The overflow
        // guard reads their flags, so the bit that makes them flag-setting is pinned here - an
        // `adds` encoded as an `add` sets nothing and the guard would never fire.
        (
            "adds x9, x9, x10",
            0xAB0A_0129,
            "ADD (shifted register), C6.2.5 with S=1",
        ),
        (
            "subs x9, x9, x10",
            0xEB0A_0129,
            "SUB (shifted register), C6.2.281 with S=1",
        ),
        // SDIV, C6.2.253: `sf=1, 0, 0, 11010, 00001, Rm, 000011, Rn, Rd`. Signed, so the quotient
        // rounds toward zero, which is the division the interpreter does.
        ("sdiv x9, x9, x10", 0x9ACA_0D29, "SDIV, C6.2.253"),
        // SMULH, C6.2.268: `sf=1, 0, 0, 11011, 010, Rm, o0=0, Ra=11111, Rn, Rd`.
        ("smulh x11, x9, x10", 0x9B4A_7D2B, "SMULH, C6.2.268"),
        // `CMP Xn, #imm` is SUBS with `Rd=31`, which is the zero register in that field.
        ("cmp x10, #0", 0xF100_015F, "SUBS (immediate), C6.2.268"),
        // A non-zero immediate is the case that pins `sh=0`: with the shift field set, this
        // encodes a comparison against 10 << 12 and nothing in the routine would notice.
        (
            "cmp x10, #10",
            0xF100_295F,
            "SUBS (immediate) with a non-zero immediate",
        ),
        (
            "cmp sp, #0",
            0xF100_03FF,
            "SUBS (immediate) with Rn=SP, C6.2.268",
        ),
        // `NEG Xd, Xm` is SUB (shifted register) with `Rn=31`, the zero register.
        (
            "neg x10, x10",
            0xCB0A_03EA,
            "SUB (shifted register) with Rn=ZR, C6.2.267",
        ),
        // UDIV, C6.2.490: three general-purpose fields, none of them `|SP`.
        ("udiv x13, x10, x12", 0x9ACC_094D, "UDIV, C6.2.490"),
        // MSUB, C6.2.199: `Ra - Rn*Rm`.
        ("msub x14, x13, x12, x10", 0x9B0C_A9AE, "MSUB, C6.2.199"),
        // STRB, C6.2.300: `size=00, 111001, opc=00, imm12=0, Rn=9, Rt=14`.
        ("strb w14, [x9]", 0x3900_012E, "STRB (immediate), C6.2.300"),
        // LDRB, C6.2.157: the same with `opc=01`.
        ("ldrb w14, [x9]", 0x3940_012E, "LDRB (immediate), C6.2.157"),
    ];
    for (line, expected, source) in cases {
        let text = format!(".text\n.globl _start\n_start:\n    {line}\n");
        let assembly = yev::aarch64::parse(&text).expect("the assembler reads the form");
        let object = yev::elf::object_for(yev::target::Machine::AArch64, &assembly)
            .expect("the object writer writes it");
        let read = yev::linker::open_for(yev::target::Machine::AArch64, &object, "the object")
            .expect("the linker reads it back");
        let section = read
            .sections
            .iter()
            .find(|section| section.name == ".text")
            .expect("a text section");
        let word = u32::from_le_bytes([
            section.data[0],
            section.data[1],
            section.data[2],
            section.data[3],
        ]);
        assert_eq!(
            word, expected,
            "`{line}` is {expected:#010X} from {source}, and the assembler wrote {word:#010X}"
        );
    }
}

/// The floating-point forms, pinned to the manual the same way the arithmetic forms are.
///
/// There is no host assembler for this target, so a base word that is wrong is a valid encoding of a
/// different instruction and nothing else would notice. The fields are named in the case's source
/// comment so a reader can check the shift: `FSUB Dd, Dn, Dm` puts the right operand in `Rm`, the
/// left in `Rn` and the destination in `Rd`, and a form that swapped the first two would compute the
/// reciprocal of what the source says.
#[test]
fn the_floating_point_forms_encode_the_words_the_manual_gives() {
    let cases: [(&str, u32, &str); 10] = [
        (
            "fadd d0, d1, d2",
            0x1E622820,
            "FADD (scalar, double), C6.2.85",
        ),
        ("fsub d3, d4, d5", 0x1E653883, "FSUB, C6.2.90"),
        ("fmul d6, d7, d8", 0x1E6808E6, "FMUL, C6.2.99"),
        ("fdiv d9, d10, d11", 0x1E6B1949, "FDIV, C6.2.93"),
        ("fcmp d12, d13", 0x1E6D2180, "FCMP (register), C6.2.91"),
        (
            "fcmp d14, #0",
            0x1E6021C8,
            "FCMP (against zero), C6.2.91, imm8=0",
        ),
        (
            "fmov d15, x16",
            0x9E67020F,
            "FMOV (general), C6.2.96: Xn to Dd",
        ),
        ("fmov x17, d18", 0x9E660251, "FMOV (general): Dn to Xd"),
        ("scvtf d19, x20", 0x9E620293, "SCVTF, C6.2.246"),
        ("fcvtzs x21, d22", 0x9E7802D5, "FCVTZS, C6.2.92"),
    ];
    for (line, expected, source) in cases {
        let text = format!(".text\n.globl _start\n_start:\n    {line}\n");
        let assembly = yev::aarch64::parse(&text).expect("the assembler reads the form");
        let object = yev::elf::object_for(yev::target::Machine::AArch64, &assembly)
            .expect("the object writer writes it");
        let read = yev::linker::open_for(yev::target::Machine::AArch64, &object, "the object")
            .expect("the linker reads it back");
        let section = read
            .sections
            .iter()
            .find(|section| section.name == ".text")
            .expect("a text section");
        let word = u32::from_le_bytes([
            section.data[0],
            section.data[1],
            section.data[2],
            section.data[3],
        ]);
        assert_eq!(
            word, expected,
            "`{line}` is {expected:#010X} from {source}, and the assembler wrote {word:#010X}"
        );
    }
}

/// A register from the wrong file is refused by name, in both directions: an integer form given a
/// `d` register, and a floating-point form given an `x` one. `d1` and `x1` are one index in two
/// files, so an assembler that let either through would encode the instruction on the other register
/// and produce a number that looks like a result.
#[test]
fn a_register_from_the_other_file_is_refused_by_name() {
    for (line, named) in [
        ("add x0, d1, x2", "d1"),
        ("fadd d0, d1, x2", "x2"),
        ("fcmp d0, d1, d2", "fcmp"),
        ("fmov d0, d1", "fmov"),
    ] {
        let text = format!(".text\n.globl _start\n_start:\n    {line}\n");
        // The class belongs to the form rather than to the line, so the line reads and the refusal
        // comes where the operands are matched to a form: the encoder is where a test has to look.
        let assembly = yev::aarch64::parse(&text).expect("the line reads as an instruction");
        let refused = yev::elf::object_for(yev::target::Machine::AArch64, &assembly)
            .expect_err("the form is refused");
        let sentence = format!("{refused:?}");
        assert!(
            sentence.contains(named),
            "`{line}` is refused without naming `{named}`: {sentence}"
        );
    }
}

/// The two names register 31 has are refused where the field holds the other one.
///
/// The refusal comes where the form is matched rather than where the line is read: the class
/// belongs to a field, and only the form knows which field an operand lands in. This is the case a
/// global choice gets wrong - if `sp` were admitted wherever a register is, `sub x2, sp, x9` would
/// encode a subtraction from the zero register, and if `xzr` were admitted in a stack-pointer field
/// then `add x0, xzr, #1` would encode `add x0, sp, #1`. Both assemble, and both run.
#[test]
fn a_register_31_name_from_the_wrong_class_is_refused_by_name() {
    for (line, what) in [
        (
            "add x0, xzr, #1",
            "the zero register in a stack-pointer field",
        ),
        (
            "cmp xzr, #0",
            "the zero register where the compared register is the stack-pointer class",
        ),
        ("str x0, [xzr]", "the zero register as an address"),
    ] {
        let refused = refused_message(line);
        assert!(
            refused.contains("stack-pointer class") || refused.contains("not an address"),
            "`{line}` names {what} and the refusal says why: {refused}"
        );
    }
    // And the other direction: `sp` in a form whose fields are general-purpose registers.
    for line in ["udiv x0, sp, x1", "neg x0, sp", "sub x2, sp, x9"] {
        let refused = refused_message(line);
        assert!(
            refused.contains("computes with"),
            "`{line}` is refused because those fields are general-purpose registers: {refused}"
        );
    }
}

/// The message one line is refused with, wherever the refusal is raised: a name that is wrong for
/// an address is caught while the line is read, and a name that is wrong for a form's field is
/// caught where the form is matched.
fn refused_message(line: &str) -> String {
    let text = format!(".text\n.globl _start\n_start:\n    {line}\n");
    let assembly = match yev::aarch64::parse(&text) {
        Ok(assembly) => assembly,
        Err(refusal) => return refusal.message,
    };
    yev::elf::object_for(yev::target::Machine::AArch64, &assembly)
        .expect_err("it is refused")
        .message
}

/// A comment can be deleted in the same commit as a "cleanup"; a test cannot.
///
/// The assembler's comment cut skips an escaped character inside a string rather than toggling on
/// every quote, which is what `yma::strip_comment` does. That difference is invisible to every
/// other test in the suite: a string that ends in a backslash before a `//` is the only case that
/// tells them apart.
#[test]
fn a_string_ending_in_a_backslash_does_not_open_a_comment() {
    let assembly = yev::aarch64::parse(".text\n.ascii \"a\\\\\" // note\n")
        .expect("the escaped backslash closes nothing and the comment is a comment");
    let object = yev::elf::object_for(yev::target::Machine::AArch64, &assembly)
        .expect("the object writer writes it");
    let read = yev::linker::open_for(yev::target::Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let section = read
        .sections
        .iter()
        .find(|section| section.name == ".text")
        .expect("a text section");
    assert_eq!(
        section.data, b"a\\",
        "the directive keeps its one backslash"
    );
}

/// The address offset counts transfers, not bytes, and the width of a register is honoured.
///
/// Both were latent until a frame slot put a value at a nonzero offset: the splitter refused
/// `[x9, #8]` before the encoder saw it, so the missing scale could not be exercised, and nothing
/// the emitter wrote named a `w` register. A green gate over either is a gate over code that never
/// ran.
#[test]
fn an_address_offset_counts_transfers_and_a_32_bit_name_is_refused() {
    // Eight bytes is one transfer in a 64-bit form, so `imm12` is 1 and the word is the base plus
    // 1 << 10. The manual's field, C6.2.156: `imm12` is scaled by the access size.
    let text = ".text\n.globl _start\n_start:\n    str x9, [sp, #8]\n    ldr x0, [sp, #16]\n";
    let assembly = yev::aarch64::parse(text).expect("the bracket is one operand");
    let object = yev::elf::object_for(yev::target::Machine::AArch64, &assembly).expect("assembles");
    let read =
        yev::linker::open_for(yev::target::Machine::AArch64, &object, "the object").expect("reads");
    let section = read
        .sections
        .iter()
        .find(|section| section.name == ".text")
        .expect("a text section");
    let word = |at: usize| {
        u32::from_le_bytes([
            section.data[at],
            section.data[at + 1],
            section.data[at + 2],
            section.data[at + 3],
        ])
    };
    // The expected words are built here from the manual's field layout - C6.2.299 for the store and
    // C6.2.156 for the load: `size` at 31:30, `111001` at 29:24, `opc` at 23:22, `imm12` at 21:10,
    // `Rn` at 9:5, `Rt` at 4:0 - rather than from a constant the encoder also uses. A shared base
    // would let a wrong one hide behind agreement.
    let immediate = |size: u32, opc: u32, imm12: u32, rn: u32, rt: u32| -> u32 {
        (size << 30) | (0b111001 << 24) | (opc << 22) | (imm12 << 10) | (rn << 5) | rt
    };
    assert_eq!(
        word(0),
        immediate(0b11, 0b00, 1, 31, 9),
        "a store of eight bytes is one transfer, not eight"
    );
    assert_eq!(
        word(4),
        immediate(0b11, 0b01, 2, 31, 0),
        "a load of sixteen bytes is two transfers"
    );
    // A displacement the scale does not divide has no encoding at all.
    let refused = yev::aarch64::parse(".text\n_start:\n    str x9, [sp, #7]\n")
        .and_then(|assembly| yev::elf::object_for(yev::target::Machine::AArch64, &assembly))
        .expect_err("seven bytes is not a multiple of eight");
    assert!(
        refused.message.contains("not a multiple of 8"),
        "the refusal names the scale: {}",
        refused.message
    );
    // And a 32-bit name in a 64-bit form is refused rather than encoded as the 64-bit one.
    for line in ["mov w0, w1", "cmp w0, #0", "cbz w0, 1f", "add w0, w0, #1"] {
        let text = format!(".text\n_start:\n    {line}\n1:\n");
        let assembly = yev::aarch64::parse(&text).expect("the line is read");
        let refused = yev::elf::object_for(yev::target::Machine::AArch64, &assembly)
            .expect_err("it is refused");
        assert!(
            refused.message.contains("64-bit one"),
            "`{line}` names a 32-bit register in a 64-bit form: {}",
            refused.message
        );
    }
}

/// A buffer a program can write into: a `.bss` section, and a `.space` that reserves bytes in it.
///
/// The object says the section holds no bytes and the linker maps it writable, which is the pair a
/// read into a buffer needs. Both are read out of the object the assembler wrote, not out of the
/// text it was given.
#[test]
fn a_bss_section_is_nobits_and_the_program_maps_it_writable() {
    let text = ".text\n.globl _start\n_start:\n    ret\n.bss\nbuffer:\n.space 16\n";
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the section");
    let object = yev::elf::object_for(yev::target::Machine::AArch64, &assembly).expect("assembles");
    let read = yev::linker::open_for(yev::target::Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let bss = read
        .sections
        .iter()
        .find(|section| section.name == ".bss")
        .expect("the object has the section the text asked for");
    assert_eq!(
        bss.kind, 8,
        "SHT_NOBITS, so the file carries no bytes for it"
    );
    assert_eq!(
        bss.size, 16,
        "and it holds the sixteen bytes the `.space` reserved"
    );
    assert_eq!(
        bss.data.len(),
        0,
        "a section of no bytes has none in the file"
    );
    assert!(
        bss.flags & 0x1 != 0,
        "SHF_WRITE: the program can write into it"
    );

    // And in the program: the segment that carries it is writable.
    let binary = yev::linker::link_for(
        yev::target::Machine::AArch64,
        &[read],
        &["the object".to_string()],
    )
    .expect("the linker links it");
    let phoff = u64::from_le_bytes(binary[32..40].try_into().expect("eight bytes"));
    let phentsize = u16::from_le_bytes(binary[54..56].try_into().expect("two bytes")) as usize;
    let phnum = u16::from_le_bytes(binary[56..58].try_into().expect("two bytes")) as usize;
    let mut tail = 0u64;
    for index in 0..phnum {
        let at = phoff as usize + index * phentsize;
        let kind = u32::from_le_bytes(binary[at..at + 4].try_into().expect("four bytes"));
        let flags = u32::from_le_bytes(binary[at + 4..at + 8].try_into().expect("four bytes"));
        let filesz = u64::from_le_bytes(binary[at + 32..at + 40].try_into().expect("eight bytes"));
        let memsz = u64::from_le_bytes(binary[at + 40..at + 48].try_into().expect("eight bytes"));
        // PT_LOAD is 1 and PF_W is 2. The section takes no room in the file, so the segment that
        // carries it is the writable one whose memory is longer than its bytes.
        if kind == 1 && flags & 2 != 0 && memsz > filesz {
            tail = tail.max(memsz - filesz);
        }
    }
    assert!(
        tail >= 16,
        "a writable segment is at least the buffer longer in memory than in the file: {tail}"
    );
}

/// Every diagnostic the arm raises is a source-level refusal, filed as one.
///
/// The emitter raises two: the unending loop, which is refused before a line is written, and
/// `refusal()`, which every arm without an instruction for its construct calls - 84 sites, one
/// constructor. Both were checked by reading the source rather than by running a program, because
/// the fault was not in what the diagnostics said: every one of them said the right thing and was
/// filed under `YEV6005`, "a line is a label, a directive or an instruction, and this one is none of
/// the three", with `Phase::Assemble`. A program refused for a construct it contains was told it
/// was a broken line of assembly text. The two sites are pinned by count and by the code each
/// passes, so a third one built by hand, or one that goes back to the assembler's code, fails here.
#[test]
fn every_diagnostic_the_arm_raises_is_filed_as_a_refusal() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("native_arm64.rs");
    let source = std::fs::read_to_string(&path).expect("this test reads the emitter's source");
    let sites: Vec<usize> = source
        .match_indices("Diagnostic::new(")
        .map(|(at, _)| at)
        .collect();
    assert_eq!(
        sites.len(),
        2,
        "the emitter raises {} diagnostics; this guard knows two, the unending loop and `refusal()`: \
         a diagnostic built anywhere else is one nobody has read",
        sites.len()
    );
    // The code is named at each site rather than followed through the constant: a site that passes
    // a different constant, or `crate::yma::MALFORMED_LINE`, is what this refuses.
    for (number, at) in sites.iter().enumerate() {
        let site = &source[*at..(*at + 400).min(source.len())];
        assert!(
            site.contains("crate::lower::NOT_COMPILED"),
            "site {} passes a code that is not `YEV5028`, the native back end's refusal: {site}",
            number + 1
        );
        assert!(
            site.contains("Phase::Lower"),
            "site {} is filed under a phase that is not the lowering: {site}",
            number + 1
        );
    }
    // Comments are dropped before the search, for the reason the slot guard drops them: a comment
    // that names the old code is not a site that passes it, and a guard that reads comments fails
    // on the sentence that explains the fix.
    let code: String = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<&str>>()
        .join("\n");
    assert!(
        !code.contains("MALFORMED_LINE"),
        "the emitter names the assembler's malformed-line code, which is a line of assembly text \
         and not a construct in a program"
    );
    assert!(
        !code.contains("Phase::Assemble"),
        "the emitter files a diagnostic under the assembling phase, and everything it refuses is \
         refused before a line exists"
    );
}

/// Every instruction this emitter stores a value from is in the pass that gives it a slot.
///
/// The pre-pass is a hand-written list and the compiler cannot check it, so this reads the emitter's
/// own source: the arms that bind `dst` are the instructions that answer a value, and each one has to
/// appear in the list that allocates a slot for it. `Inst::Open` was missing from that list, and the
/// handle it answered had nowhere to live - the failure showed up later, as a write refused for
/// being "not a text this back end writes".
#[test]
fn every_instruction_that_answers_a_value_has_a_slot() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("native_arm64.rs");
    let source = std::fs::read_to_string(&path).expect("this test reads the emitter's source");
    // The arms are parsed as patterns rather than read off one line at a time: an arm that binds
    // `dst` may be written across several lines, and a search that reads only the line the `Inst::`
    // is on finds fewer arms than the emitter has - a guard that fails open.
    let mut arms: Vec<String> = Vec::new();
    let mut at = 0;
    while let Some(found) = source[at..].find("Inst::") {
        let name_at = at + found + "Inst::".len();
        let name: String = source[name_at..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let after = name_at + name.len();
        if name.is_empty() {
            at = after;
            continue;
        }
        let rest = &source[after..];
        let trimmed = rest.trim_start();
        if !trimmed.starts_with('{') {
            at = after;
            continue;
        }
        let open = after + (rest.len() - trimmed.len());
        let mut depth = 0i32;
        let mut close = open;
        for (offset, character) in source[open..].char_indices() {
            match character {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + offset;
                        break;
                    }
                }
                _ => {}
            }
        }
        let fields = &source[open..close];
        if fields.contains("dst") && !arms.contains(&name) {
            arms.push(name);
        }
        at = after;
    }
    assert!(!arms.is_empty(), "the emitter's arms were not read at all");
    // Forty-five, because `Spawn` answers the identity it was given: this guard refused the patch
    // until the number moved, which is what it exists for - the twenty-first time it has caught an
    // arm added without its slot. Earlier arms:
    // refused the patch until the number moved, which is what it exists for - the twelfth time it
    // has caught an arm added without its slot. `Case`, `IsCase`, `CaseField`, `IntText`, `Closure`,
    // `Func` and `CallValue` moved it before it, and `Build`, `Case`, `Some` and a wide `Param` are
    // the arms that take more than one slot.
    assert_eq!(
        arms.len(),
        45,
        "the emitter has more patterns that bind a value than this guard found: {arms:?}"
    );
    let start = source
        .find("for block in &function.blocks")
        .expect("the slot pass is in the emitter");
    let end = source[start..]
        .find("let frame =")
        .map(|at| start + at)
        .expect("the slot pass ends before the frame is sized");
    // Commented lines are dropped before the search: a line that names the instruction inside a
    // comment is not a line that gives it a slot, and a guard that counts comments fails open -
    // which is how this read green with the pass line commented out.
    let pass: String = source[start..end]
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<&str>>()
        .join("\n");
    let mut missing: Vec<String> = Vec::new();
    for arm in &arms {
        if !pass.contains(&format!("Inst::{arm}")) {
            missing.push(arm.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "these arms answer a value and the slot pass does not give them one: {missing:?}"
    );
    // A slot is not a width: the pass gives each value a slot and then the number of slots it takes,
    // and the second list is written by hand beside the first. An arm in the slot list and not in
    // the width list takes zero slots, so the next value takes the slot it is in. `Inst::Tuple` and
    // `Inst::Element` were in the first list and not the second, and on 84ca906
    // `let nested = (1, (2, 3)); print((nested.1).0);` answered `1` where the interpreter answers
    // `2` - a wrong answer, not a refusal, and this guard is what would have said so.
    let width_at = pass
        .find("let width = match instruction {")
        .expect("the pass gives each value a width");
    let width_end = pass[width_at..]
        .find("_ => 0,")
        .map(|at| width_at + at)
        .expect("the width match ends with a default");
    let widths = &pass[width_at..width_end];
    let mut no_width: Vec<String> = Vec::new();
    for arm in &arms {
        if !widths.contains(&format!("Inst::{arm}")) {
            no_width.push(arm.clone());
        }
    }
    assert!(
        no_width.is_empty(),
        "these arms answer a value and the slot pass gives them no width, so the next value takes \
         the slot they are in: {no_width:?}"
    );
}

/// The task queue's tables are the size the constant says, and the size is read out of the emitted
/// section rather than written twice: a table that is one entry short is a spawn that writes past
/// the table it indexes, and an identity indexes all three.
#[test]
fn the_task_tables_are_as_long_as_the_constant_says() {
    let text = yev::native_arm64::heap();
    let entries = yev::native::TASKS + 1;
    let mut sizes: Vec<(&str, usize)> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let name = line.trim_end_matches(':');
        if !["yev_task_site", "yev_task_done", "yev_task_parent"].contains(&name) {
            continue;
        }
        let space = lines
            .get(at + 1)
            .unwrap_or_else(|| panic!("`{name}` has no size"));
        let bytes: usize = space
            .trim()
            .strip_prefix(".space ")
            .unwrap_or_else(|| panic!("`{name}` is not a `.space`: {space}"))
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("`{name}`'s size is not a number: {space}"));
        sizes.push((name, bytes));
    }
    assert_eq!(
        sizes.len(),
        3,
        "the queue's three per-task tables are not all in the emitted section: {sizes:?}"
    );
    for (name, bytes) in &sizes {
        assert_eq!(
            *bytes,
            8 * entries,
            "`{name}` is {bytes} bytes and an identity indexes {entries} entries of eight"
        );
    }
    assert!(
        text.contains("yev_task:\n")
            && text.contains("yev_task_head:\n")
            && text.contains("yev_task_tail:\n"),
        "the current task and the queue's two ends are not in the emitted section"
    );
}

/// The allocator's contract is one sentence - the path that returns writes `x0` and `x9` to `x13` -
/// and every routine that calls it keeps what it needs in `x14` to `x17` because of it. A version
/// that wrote one of those would corrupt a caller's text mid-copy rather than fail, so the sentence
/// is read out of the emitted function here instead of being trusted.
#[test]
fn the_allocator_writes_the_registers_its_contract_names() {
    let text = yev::native_arm64::allocator();
    let allowed = ["x0", "x9", "x10", "x11", "x12", "x13"];
    // The instructions whose first operand is the register they write. `str`, `cmp`, `cbnz`, `bl`,
    // `svc` and `ret` write no register, and the labels are skipped.
    let writing = ["mov", "add", "sub", "udiv", "mul", "adr", "ldr"];
    let mut checked = 0;
    for line in text.lines() {
        let line = line.trim();
        // The path that stops writes `x0`, `x1` and `x2` and exits: nothing after the label can be
        // seen by a caller, so the contract is about what comes before it.
        if line == "yev_alloc_full:" {
            break;
        }
        let mut parts = line.split(|character: char| character.is_whitespace() || character == ',');
        let mnemonic = parts.next().unwrap_or("");
        if !writing.contains(&mnemonic) {
            continue;
        }
        let destination = parts.next().unwrap_or("");
        checked += 1;
        assert!(
            allowed.contains(&destination),
            "`{line}` writes `{destination}`, and the allocator's contract says it writes `x0` and \
             `x9` to `x13`: a caller keeping a text in `{destination}` across this call loses it"
        );
    }
    assert!(
        checked > 5,
        "the allocator's instructions were not read: {checked} of them write a register"
    );
}
