//! AArch64 instruction encodings.
//!
//! There is no assembler for this target on the machine this is built on - `as` is x86-64 only and
//! no `aarch64-linux-gnu-as` is installed - so the repository's own encoder is the only way to
//! produce an AArch64 binary at all. That makes every encoding here a claim with nothing behind it
//! but the architecture manual: there is no host tool whose bytes these can be compared against.
//!
//! So each one is pinned by a test that states the bytes and says where they come from in the
//! manual, field by field. A wrong encoding is then caught by a test that runs nothing, and the
//! runner only has to confirm that the ones already derived are the ones that work.

/// A 32-bit AArch64 instruction word, as it goes into `.text` little-endian.
pub type Word = u32;

/// `MOVZ Xd, #imm16` - move a 16-bit immediate into a register, zeroing the rest.
///
/// The encoding (ARM ARM, C6.2.202 `MOVZ`): `sf` 1 for 64-bit, `opc` 10, `100101`, `hw` 00,
/// `imm16`, `Rd`.
pub fn movz_x(register: u8, immediate: u16) -> Word {
    0xD280_0000 | (u32::from(immediate) << 5) | u32::from(register)
}

/// `SVC #imm16` - supervisor call.
///
/// The encoding (ARM ARM, C6.2.245 `SVC`): `11010100 000` `imm16` `00001`.
pub fn svc(immediate: u16) -> Word {
    0xD400_0001 | (u32::from(immediate) << 5)
}

/// `__NR_exit` on AArch64 Linux: `asm-generic/unistd.h` gives 93, and there is no `open` (56 is
/// `openat`), which is the difference the syscall seam exists to carry.
pub const EXIT: u16 = 93;

/// `__NR_write` on AArch64 Linux: 64 in `asm-generic/unistd.h`, beside the 93 that is `__NR_exit`.
pub const WRITE: u16 = 64;

/// The three instructions a program that only exits is made of, on Linux: the status in `x0`, the
/// call's number in `x8` (`__NR_exit`, 93), and the call.
pub fn exit_program(status: u16) -> Vec<u8> {
    let mut text = Vec::with_capacity(12);
    for word in [movz_x(0, status), movz_x(8, EXIT), svc(0)] {
        text.extend_from_slice(&word.to_le_bytes());
    }
    text
}

// ---------------------------------------------------------------------------------------------
// The assembler for this target.
//
// It is a sibling of `yma` rather than a parameter of it. `yma`'s operand model is x86's: a
// `Register` carries a `Width`, `Memory` is base+index*scale+displacement, and an immediate is
// written `$`. AArch64 has none of those - `x3` and `w3` are one register, the address modes are
// `[Xn, #imm]`, `[Xn, Xm]`, `[Xn, Xm, LSL #3]` with pre- and post-index forms that write back to
// the base, and an immediate is `#`. Parameterising that would mean rewriting the x86 path in
// order to leave it working, so the two share the item type, the object writer, the linker and the
// tests, and each has its own grammar and its own encoder.

use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;
use crate::yma::{
    Argument, Assembly, Directive, Encoding, Instruction, Item, Operand, Register, Width,
};

/// The names `x0` to `x30`, so a register's name can be a `&'static str` like `yma`'s are.
static REGISTERS: [&str; 31] = [
    "x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11", "x12", "x13", "x14",
    "x15", "x16", "x17", "x18", "x19", "x20", "x21", "x22", "x23", "x24", "x25", "x26", "x27",
    "x28", "x29", "x30",
];

/// The names `w0` to `w30`: the same registers, seen as 32 bits. A byte load or store writes one
/// of these, because its transfer register is 32 bits wide and the manual's field is `Wt`.
static REGISTERS_W: [&str; 31] = [
    "w0", "w1", "w2", "w3", "w4", "w5", "w6", "w7", "w8", "w9", "w10", "w11", "w12", "w13", "w14",
    "w15", "w16", "w17", "w18", "w19", "w20", "w21", "w22", "w23", "w24", "w25", "w26", "w27",
    "w28", "w29", "w30",
];

/// The names `d0` to `d31`, the double-precision floating-point registers.
///
/// There are thirty-two of them, not thirty-one: unlike the general-purpose file, `d31` is an
/// ordinary register and not a stack pointer or a zero register. `Width::W64` is what the name says
/// about the register's size; what makes it a floating-point register is the letter, and every form
/// below that takes one checks the letter, because a `d` register and an `x` register share an index
/// space in the encoding and nothing else.
static REGISTERS_D: [&str; 32] = [
    "d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9", "d10", "d11", "d12", "d13", "d14",
    "d15", "d16", "d17", "d18", "d19", "d20", "d21", "d22", "d23", "d24", "d25", "d26", "d27",
    "d28", "d29", "d30", "d31",
];

/// Whether this operand is a floating-point register, by the letter its name starts with.
fn is_fp_register(operand: &Operand) -> bool {
    matches!(operand, Operand::Register(register) if register.name.starts_with('d'))
}

/// A register by name, with the number the encoding uses.
fn register(name: &str) -> Option<Register> {
    if let Some(index) = REGISTERS.iter().position(|candidate| *candidate == name) {
        return Some(Register {
            name: REGISTERS[index],
            width: Width::W64,
            index: index as u8,
        });
    }
    if let Some(index) = REGISTERS_D.iter().position(|candidate| *candidate == name) {
        return Some(Register {
            name: REGISTERS_D[index],
            width: Width::W64,
            index: index as u8,
        });
    }
    let index = REGISTERS_W
        .iter()
        .position(|candidate| *candidate == name)?;
    Some(Register {
        name: REGISTERS_W[index],
        width: Width::W32,
        index: index as u8,
    })
}

/// The stack pointer, and the zero register, which are one number and two registers.
///
/// ARM ARM, C1.2.5: "Register 31 is encoded in the same way in all instructions, but its meaning
/// depends on the instruction. In some instructions it is the stack pointer, and in others it is
/// the zero register." So the number is 31 for both and the name decides which one an instruction
/// means: `sub sp, sp, #64` writes the stack pointer, `cmp x0, #0` is `SUBS XZR, X0, #0` and reads
/// the zero register. Neither name is admitted globally. Each form below says which it takes, and
/// refuses the other by name, because a global choice would encode every comparison against the
/// stack pointer - which assembles, runs, and branches on the wrong thing.
fn stack_pointer() -> Register {
    Register {
        name: "sp",
        width: Width::W64,
        index: 31,
    }
}

fn zero_register() -> Register {
    Register {
        name: "xzr",
        width: Width::W64,
        index: 31,
    }
}

/// Whether this operand is the stack pointer, as opposed to a register a program can compute with.
fn is_stack_pointer(operand: &Operand) -> bool {
    matches!(operand, Operand::Register(register) if register.index == 31 && register.name == "sp")
}

/// Whether this operand is the zero register.
fn is_zero_register(operand: &Operand) -> bool {
    matches!(operand, Operand::Register(register) if register.index == 31 && register.name == "xzr")
}

/// The fifteen `B.cond` spellings, each a `&'static str` so a parsed instruction can carry one.
static BRANCH_CONDITIONS: [&str; 15] = [
    "b.eq", "b.ne", "b.hs", "b.lo", "b.mi", "b.pl", "b.vs", "b.vc", "b.hi", "b.ls", "b.ge", "b.lt",
    "b.gt", "b.le", "b.al",
];

/// The condition a `B.cond` names, and the number the encoding carries (ARM ARM, C1.2.4, the
/// condition code table: 0 `EQ`, 1 `NE`, 2 `CS`/`HS`, 3 `CC`/`LO`, 4 `MI`, 5 `PL`, 6 `VS`, 7 `VC`,
/// 8 `HI`, 9 `LS`, 10 `GE`, 11 `LT`, 12 `GT`, 13 `LE`, 14 `AL`).
static CONDITIONS: [(&str, u32); 15] = [
    ("eq", 0),
    ("ne", 1),
    ("hs", 2),
    ("lo", 3),
    ("mi", 4),
    ("pl", 5),
    ("vs", 6),
    ("vc", 7),
    ("hi", 8),
    ("ls", 9),
    ("ge", 10),
    ("lt", 11),
    ("gt", 12),
    ("le", 13),
    ("al", 14),
];

fn fault(message: String, start: usize, end: usize) -> Diagnostic {
    Diagnostic::new(
        Phase::Assemble,
        crate::yma::MALFORMED_LINE,
        message,
        Span { start, end },
    )
}

/// Parse the assembly this target's emitter writes.
///
/// The grammar is the subset the emitter produces, and it grows one form at a time: a line is a
/// label, a directive, or one instruction. Anything else is refused by name rather than skipped,
/// because a line this assembler does not understand is a program it would otherwise assemble into
/// something else.
pub fn parse(text: &str) -> Result<Assembly, Diagnostic> {
    let mut items = Vec::new();
    let mut offset = 0;
    for (number, raw) in text.split_inclusive('\n').enumerate() {
        let line_number = number + 1;
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches('\n').trim_end_matches('\r');
        let body = match comment_at(line) {
            Some(at) => &line[..at],
            None => line,
        }
        .trim();
        if body.is_empty() {
            continue;
        }
        let at = start + (body.as_ptr() as usize - line.as_ptr() as usize);
        if let Some(name) = body.strip_suffix(':') {
            items.push(Item::Label {
                name: name.trim().to_string(),
                line: line_number,
            });
            continue;
        }
        if let Some(directive) = body.strip_prefix('.') {
            let parts = arguments_of(directive);
            let name = parts.first().copied().unwrap_or("");
            let rest: Vec<&str> = parts.iter().skip(1).copied().collect();
            let arguments: Vec<Argument> = rest
                .iter()
                .map(|argument| {
                    if let Some(inner) = argument.strip_prefix('"') {
                        let Some(inner) = inner.strip_suffix('"') else {
                            return Err(fault(
                                format!("`{argument}` opens a quoted string and does not close it"),
                                at,
                                at + body.len(),
                            ));
                        };
                        match crate::yma::unescape_checked(inner) {
                            Ok(text) => Ok(Argument::Text(text)),
                            Err(character) => Err(fault(
                                format!(
                                    "the escape `{character}` is not one this assembler reads: it \
                                     takes n, t, r, a backslash, a quote and 0"
                                ),
                                at,
                                at + body.len(),
                            )),
                        }
                    } else if let Ok(number) = argument.parse::<i64>() {
                        // A count of bytes, which a section's size and a `.space` both are. A name
                        // that happens to be all digits is a number here, and a label cannot be
                        // one: this assembler's labels are `yev_` names.
                        Ok(Argument::Number(number))
                    } else {
                        Ok(Argument::Symbol(argument.to_string()))
                    }
                })
                .collect::<Result<_, _>>()?;
            let name: &'static str = match name {
                "text" => ".text",
                "globl" => ".globl",
                "ascii" => ".ascii",
                // The section a buffer lives in, and the bytes it holds. A `.space` in `.bss`
                // reserves bytes that take no room in the file: the linker maps the section
                // writable and the kernel fills it with zeroes, which is what a program that reads
                // into a buffer needs.
                "bss" => ".bss",
                "data" => ".data",
                "space" => ".space",
                // A length word in front of a text: the object writer has taken `.quad` all along,
                // and the parser is the only thing that did not name it.
                "quad" => ".quad",
                other => {
                    return Err(fault(
                        format!("`.{other}` is not a directive this assembler has"),
                        at,
                        at + body.len(),
                    ))
                }
            };
            items.push(Item::Directive(Directive {
                name,
                arguments,
                line: line_number,
            }));
            continue;
        }
        items.push(Item::Instruction(instruction(body, at, line_number)?));
    }
    Ok(Assembly { items })
}

/// One instruction: a mnemonic and its operands, matched to a form this assembler has.
fn instruction(body: &str, at: usize, line: usize) -> Result<Instruction, Diagnostic> {
    let (mnemonic, rest) = match body.split_once(char::is_whitespace) {
        Some((mnemonic, rest)) => (mnemonic, rest.trim()),
        None => (body, ""),
    };
    let operands: Vec<&str> = if rest.is_empty() {
        Vec::new()
    } else {
        split_operands(rest)
    };
    let parsed: Vec<Operand> = operands
        .iter()
        .map(|operand| {
            if let Some(immediate) = operand.strip_prefix('#') {
                let value = immediate.parse::<i64>().map_err(|_| {
                    fault(format!("`{operand}` is not a number"), at, at + body.len())
                })?;
                // Every immediate this assembler has goes in a 16-bit field. A value that does not
                // fit is refused here, where the site is known, rather than truncated where the
                // field is written: `mov x0, #65536` would otherwise encode MOVZ #0, which is a
                // different number that compiles and runs.
                if !(0..=0xFFFF).contains(&value) {
                    return Err(fault(
                        format!(
                            "`{operand}` does not fit the 16-bit field an immediate is written in: \
                             it takes 0 to 65535"
                        ),
                        at,
                        at + body.len(),
                    ));
                }
                Ok(Operand::Immediate(value))
            } else if *operand == "sp" {
                Ok(Operand::Register(stack_pointer()))
            } else if *operand == "xzr" {
                Ok(Operand::Register(zero_register()))
            } else if let Some(register) = register(operand) {
                Ok(Operand::Register(register))
            } else if let Some(inner) = operand.strip_prefix('[') {
                // `[Xn]` and `[Xn, #imm]`: the unsigned offset form, which is the only address mode
                // the emitter writes so far. The scale is the transfer size and the assembler's
                // forms take it as one, so a displacement here is in bytes.
                let Some(inner) = inner.strip_suffix(']') else {
                    return Err(fault(
                        format!("`{operand}` opens a bracket and does not close it"),
                        at,
                        at + body.len(),
                    ));
                };
                let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
                if parts.first().copied() == Some("xzr") {
                    return Err(fault(
                        "an address is built from a register the program computes with, or from \
                         `sp`, and register 31 there is the stack pointer: `xzr` is not an address"
                            .to_string(),
                        at,
                        at + body.len(),
                    ));
                }
                let Some(base) = parts.first().copied().and_then(|name| {
                    if name == "sp" {
                        Some(stack_pointer())
                    } else {
                        register(name)
                    }
                }) else {
                    return Err(fault(
                        format!("`{operand}` is not an address this assembler has: it takes a base register, optionally with a displacement"),
                        at,
                        at + body.len(),
                    ));
                };
                let displacement = match parts.get(1) {
                    None => 0,
                    Some(offset) => match offset.strip_prefix('#') {
                        Some(value) => value.parse::<i64>().map_err(|_| {
                            fault(
                                format!("`{offset}` is not a number"),
                                at,
                                at + body.len(),
                            )
                        })?,
                        None => {
                            return Err(fault(
                                format!("`{operand}` has a second part that is not a displacement"),
                                at,
                                at + body.len(),
                            ))
                        }
                    },
                };
                if !(0..=0xFFFF).contains(&displacement) {
                    return Err(fault(
                        format!(
                            "`{operand}` has a displacement outside the range an address offset \
                             takes: it takes 0 to 65535 bytes"
                        ),
                        at,
                        at + body.len(),
                    ));
                }
                if parts.len() > 2 {
                    return Err(fault(
                        format!("`{operand}` is not an address this assembler has: a base register and a displacement is the whole of it"),
                        at,
                        at + body.len(),
                    ));
                }
                Ok(Operand::Memory(crate::yma::Memory {
                    base: Some(base),
                    index: None,
                    scale: 1,
                    displacement,
                    symbol: None,
                }))
            } else if operand
                .chars()
                .next()
                .is_some_and(|first| first.is_alphabetic() || first == '_')
                || numeric_label(operand)
            {
                Ok(Operand::Symbol(operand.to_string()))
            } else {
                Err(fault(
                    format!("`{operand}` is neither a register nor a name"),
                    at,
                    at + body.len(),
                ))
            }
        })
        .collect::<Result<_, _>>()?;
    let mnemonic: &'static str = match mnemonic {
        "mov" => "mov",
        "movz" => "movz",
        "movk" => "movk",
        "svc" => "svc",
        "bl" => "bl",
        "blr" => "blr",
        "ret" => "ret",
        "adr" => "adr",
        "add" => "add",
        "adds" => "adds",
        "sub" => "sub",
        "subs" => "subs",
        "smulh" => "smulh",
        "cmp" => "cmp",
        "mul" => "mul",
        "neg" => "neg",
        "udiv" => "udiv",
        "sdiv" => "sdiv",
        "msub" => "msub",
        "str" => "str",
        "strb" => "strb",
        "ldr" => "ldr",
        "ldrb" => "ldrb",
        "b" => "b",
        "cbz" => "cbz",
        "cbnz" => "cbnz",
        "fadd" => "fadd",
        "fsub" => "fsub",
        "fmul" => "fmul",
        "fdiv" => "fdiv",
        "fcmp" => "fcmp",
        "fmov" => "fmov",
        "scvtf" => "scvtf",
        "fcvtzs" => "fcvtzs",
        other => {
            // A conditional branch is one mnemonic per condition, and the condition is the name's
            // tail: `b.eq` is `B.EQ`. The table is the manual's condition codes, so a name that is
            // not in it is refused rather than encoded as some other condition.
            if let Some(condition) = other.strip_prefix("b.") {
                match CONDITIONS.iter().find(|(name, _)| *name == condition) {
                    Some((name, _)) => BRANCH_CONDITIONS
                        .iter()
                        .find(|candidate| candidate.ends_with(&format!(".{name}")))
                        .copied()
                        .unwrap_or("b.eq"),
                    None => {
                        return Err(fault(
                            format!(
                                "`{other}` names a condition this assembler does not have: it has \
                                 eq, ne, hs, lo, mi, pl, vs, vc, hi, ls, ge, lt, gt, le and al"
                            ),
                            at,
                            at + body.len(),
                        ))
                    }
                }
            } else {
                return Err(fault(
                    format!("`{other}` is not an instruction this assembler has yet"),
                    at,
                    at + body.len(),
                ));
            }
        }
    };
    Ok(Instruction {
        mnemonic,
        prefix: None,
        operands: parsed,
        length: 4,
        line,
    })
}

/// The bytes one parsed instruction encodes to.
pub fn encode(instruction: &Instruction) -> Result<Encoding, Diagnostic> {
    // Every form here is the 64-bit one except the byte load and store, whose transfer register is
    // `Wt`. A `w` name anywhere else is refused before any arm sees it, so no form can quietly
    // encode the 64-bit operation a 32-bit one was written as.
    if !matches!(instruction.mnemonic, "strb" | "ldrb") {
        refuse_32_bit(&instruction.operands)?;
    }
    // The floating-point forms take a register class of their own, and the two classes do not
    // overlap: `d1` and `x1` are the same index in two files, so a form that took the wrong one would
    // encode a valid instruction on the wrong register. The dispatch is here, once, rather than in
    // every integer arm.
    if matches!(
        instruction.mnemonic,
        "fadd" | "fsub" | "fmul" | "fdiv" | "fcmp" | "fmov" | "scvtf" | "fcvtzs"
    ) {
        return encode_fp(instruction);
    }
    for operand in &instruction.operands {
        if let Operand::Register(register) = operand {
            if is_fp_register(operand) {
                return Err(fault(
                    format!(
                        "`{}` is a floating-point register and `{}` does not take one: the forms \
                         that do are fadd, fsub, fmul, fdiv, fcmp, fmov, scvtf and fcvtzs",
                        register.name, instruction.mnemonic
                    ),
                    0,
                    1,
                ));
            }
        }
    }
    let word = match (instruction.mnemonic, instruction.operands.as_slice()) {
        // The cast is safe because `parse` refuses an immediate outside 0..=0xFFFF before an
        // `Instruction` exists: the field is 16 bits and a value that did not fit would be written
        // as a different number.
        ("mov", [Operand::Register(register), Operand::Immediate(immediate)]) => {
            movz_x(register.index, *immediate as u16)
        }
        ("svc", [Operand::Immediate(immediate)]) => svc(*immediate as u16),
        ("ret", []) => 0xD65F_03C0, // RET X30: the link register
        ("adr", [Operand::Register(register), Operand::Symbol(name)]) => {
            // ADR Xd, label: a byte offset from the instruction to the name, split into its low two
            // bits (`immlo`) and the rest (`immhi`). The offset is not known until the linker has
            // placed both, so the field carries zero and a relocation says what to put there.
            let word = 0x1000_0000u32 | u32::from(register.index);
            return Ok(Encoding {
                bytes: word.to_le_bytes().to_vec(),
                fixups: vec![crate::yma::Fixup {
                    offset: 0,
                    kind: crate::yma::FixupKind::AdrPrelLo21,
                    symbol: name.clone(),
                    addend: 0,
                }],
            });
        }
        // `ADD`/`SUB` (immediate): ARM ARM, C6.2.4 and C6.2.266, `sf=1, op, S=0, 100010, sh=0,
        // imm12, Rn, Rd`. The displacement is the raw 12-bit field, not scaled: `sh=0` is the byte
        // form, which is the one a frame adjustment and a buffer walk use.
        (
            "add",
            [Operand::Register(destination), Operand::Register(source), Operand::Immediate(immediate)],
        ) if immediate_is_twelve_bits(*immediate) => {
            refuse_zero_register(&[Operand::Register(*destination), Operand::Register(*source)])?;
            add_immediate(
                destination.index,
                source.index,
                *immediate as u32,
                false,
                false,
            )
        }
        (
            "sub",
            [Operand::Register(destination), Operand::Register(source), Operand::Immediate(immediate)],
        ) if immediate_is_twelve_bits(*immediate) => {
            refuse_zero_register(&[Operand::Register(*destination), Operand::Register(*source)])?;
            sub_immediate(
                destination.index,
                source.index,
                *immediate as u32,
                false,
                false,
            )
        }
        // `SUB` (shifted register): ARM ARM, C6.2.267, `sf=1, op=1, S=0, 01011, shift=00, 0, Rm,
        // imm6=0, Rn, Rd`. A 64-bit subtraction of one register from another, which is how the
        // print routine turns two pointers into a length.
        (
            "sub",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0xCB00_0000
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `ADD` (shifted register): ARM ARM, C6.2.5, `sf=1, op=0, S=0, 01011, shift=00, 0, Rm,
        // imm6=0, Rn, Rd`.
        (
            "add",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0x8B00_0000
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `ADDS` is `ADD` with `S=1`, so the flags answer whether the sum left the range: ARM ARM,
        // C6.2.5 with `S=1`. The instruction exists here for the overflow guard, which is the only
        // thing in this back end that reads a flag other than a comparison's.
        (
            "adds",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0xAB00_0000
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `SUBS` is `SUB` with `S=1`: ARM ARM, C6.2.281 with `S=1`. `CMP` above is the same
        // instruction with `Rd` the zero register; this one keeps its difference as well as its
        // flags, which is what the guard needs.
        (
            "subs",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0xEB00_0000
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `SMULH` is the high 64 bits of a signed 128-bit product: ARM ARM, C6.2.268, `sf=1, 0, 0,
        // 11011, 010, Rm, o0=0, Ra=11111, Rn, Rd`. A product that fits has a high half that is the
        // sign of the low half and nothing else, which is what the multiply guard compares.
        (
            "smulh",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0x9B40_7C00
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `MUL` is `MADD Xd, Xn, Xm, XZR`: ARM ARM, C6.2.180, `sf=1, 0, 0, 11011, 000, Rm, o0=0,
        // Ra=11111, Rn, Rd`. Multiplying into a zero addend is the product, and the field for the
        // addend is what the instruction exists for.
        (
            "mul",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0x9B00_7C00
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `SDIV` (register): ARM ARM, C6.2.253, `sf=1, 0, 0, 11010, 00001, Rm, 000011, Rn, Rd`.
        // Signed, so the quotient rounds toward zero, which is what the interpreter's division does.
        (
            "sdiv",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0x9AC0_0C00
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `CMP` (immediate) is `SUBS` with `Rd=31`, and register 31 in `Rd` is the zero register:
        // the comparison's result is the flags alone. ARM ARM, C6.2.268, `sf=1, op=1, S=1, 100010,
        // sh=0, imm12, Rn, Rd=11111`.
        ("cmp", [Operand::Register(source), Operand::Immediate(immediate)])
            if immediate_is_twelve_bits(*immediate) =>
        {
            refuse_zero_register(&[Operand::Register(*source)])?;
            sub_immediate(31, source.index, *immediate as u32, true, false)
        }
        // `CMP` (shifted register) is `SUBS XZR, Xn, Xm`: ARM ARM, C6.2.269, `sf=1, op=1, S=1,
        // 01011, shift=00, 0, Rm, imm6=0, Rn, Rd=11111`.
        ("cmp", [Operand::Register(source), Operand::Register(other)]) => {
            refuse_stack_pointer(operand_list(&[*source, *other]), 0, 1)?;
            0xEB00_001F | (u32::from(other.index) << 16) | (u32::from(source.index) << 5)
        }
        // `NEG` is `SUB Xd, XZR, Xm`: ARM ARM, C6.2.267 with `Rn=31`, which in that instruction is
        // the zero register, so the difference is the negation of the other operand.
        ("neg", [Operand::Register(destination), Operand::Register(source)]) => {
            refuse_stack_pointer(operand_list(&[*destination, *source]), 0, 1)?;
            0xCB00_03E0 | (u32::from(source.index) << 16) | u32::from(destination.index)
        }
        // `UDIV`: ARM ARM, C6.2.312, `sf=1, 0, 0, 11010110, Rm, 000010, Rn, Rd`. Unsigned, which
        // is why the print routine negates a value before dividing it rather than dividing a signed
        // one: the digits are magnitudes.
        (
            "udiv",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other)],
        ) => {
            refuse_stack_pointer(operand_list(&[*destination, *source, *other]), 0, 1)?;
            0x9AC0_0800
                | (u32::from(other.index) << 16)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `MSUB`: ARM ARM, C6.2.199, `sf=1, 0, 0, 11011, 000, Rm, o0=1, Ra, Rn, Rd`, and it
        // computes `Ra - Rn*Rm`. The digit loop needs the remainder of a division by ten, and this
        // is the instruction that gives it without a second divide.
        (
            "msub",
            [Operand::Register(destination), Operand::Register(source), Operand::Register(other), Operand::Register(addend)],
        ) => {
            refuse_stack_pointer(
                operand_list(&[*destination, *source, *other, *addend]),
                0,
                1,
            )?;
            0x9B00_8000
                | (u32::from(other.index) << 16)
                | (u32::from(addend.index) << 10)
                | (u32::from(source.index) << 5)
                | u32::from(destination.index)
        }
        // `STRB`/`LDRB` (immediate, unsigned offset): ARM ARM, C6.2.300 and C6.2.157, `size=00,
        // 111001, opc, imm12, Rn, Rt`. The transfer register is `Wt`, so the register has to be
        // named as 32 bits: a byte written from `x9` would be the same encoding, and the name is
        // what says which register the program meant.
        // `STR`/`LDR` (immediate, unsigned offset), 64-bit: ARM ARM, C6.2.299 and C6.2.156 with
        // `size=11`. The transfer register is `Xt`, so the name has to be an `x` one.
        ("str", [Operand::Register(transfer), Operand::Memory(address)])
            if transfer.width == Width::W64 =>
        {
            0xF900_0000 | address_offset(address, 8, 0, 1)? | transfer_fields(address, transfer)
        }
        ("ldr", [Operand::Register(transfer), Operand::Memory(address)])
            if transfer.width == Width::W64 =>
        {
            0xF940_0000 | address_offset(address, 8, 0, 1)? | transfer_fields(address, transfer)
        }
        ("strb", [Operand::Register(transfer), Operand::Memory(address)])
            if transfer.width == Width::W32 =>
        {
            0x3900_0000 | address_offset(address, 1, 0, 1)? | transfer_fields(address, transfer)
        }
        ("ldrb", [Operand::Register(transfer), Operand::Memory(address)])
            if transfer.width == Width::W32 =>
        {
            0x3940_0000 | address_offset(address, 1, 0, 1)? | transfer_fields(address, transfer)
        }
        // `MOV Xd, Xm` is `ORR Xd, XZR, Xm` (ARM ARM, C6.2.206, `sf=1, opc=01, 01010, shift=00, 0,
        // Rm, imm6=0, Rn=11111, Rd`), and `MOV Xd, SP` is `ADD Xd, SP, #0` (C6.2.4 with `Rn=31` in
        // the stack-pointer sense). Two instructions with one spelling, told apart by what the
        // source is - which is why register 31 cannot have one meaning for the whole assembler.
        ("mov", [Operand::Register(destination), Operand::Register(source)])
            if is_stack_pointer(&Operand::Register(*source)) =>
        {
            refuse_zero_register(&[Operand::Register(*destination)])?;
            add_immediate(destination.index, 31, 0, false, false)
        }
        ("mov", [Operand::Register(destination), Operand::Register(source)])
            if is_stack_pointer(&Operand::Register(*destination)) =>
        {
            refuse_zero_register(&[Operand::Register(*source)])?;
            add_immediate(31, source.index, 0, false, false)
        }
        ("mov", [Operand::Register(destination), Operand::Register(source)]) => {
            0xAA00_03E0 | (u32::from(source.index) << 16) | u32::from(destination.index)
        }
        // `B`: ARM ARM, C6.2.30, `000101, imm26`. `B.cond`: C6.2.31, `0101010, 0, imm19, 0, cond`.
        // `CBZ`/`CBNZ`: C6.2.45 and C6.2.46, `sf=1, 011010, op, imm19, Rt`. All three carry a word
        // offset from the instruction, so all three are a fixup the linker fills once the branch
        // and its target have addresses.
        ("b", [Operand::Symbol(name)]) => {
            return Ok(Encoding {
                bytes: 0x1400_0000u32.to_le_bytes().to_vec(),
                fixups: vec![crate::yma::Fixup {
                    offset: 0,
                    kind: crate::yma::FixupKind::Jump26,
                    symbol: name.clone(),
                    addend: 0,
                }],
            })
        }
        ("cbz" | "cbnz", [Operand::Register(test), Operand::Symbol(name)]) => {
            let op = if instruction.mnemonic == "cbnz" { 1 } else { 0 };
            return Ok(Encoding {
                bytes: (0xB400_0000u32 | (op << 24) | u32::from(test.index))
                    .to_le_bytes()
                    .to_vec(),
                fixups: vec![crate::yma::Fixup {
                    offset: 0,
                    kind: crate::yma::FixupKind::CondBranch19,
                    symbol: name.clone(),
                    addend: 0,
                }],
            });
        }
        (condition, [Operand::Symbol(name)]) if condition.starts_with("b.") => {
            let code = CONDITIONS
                .iter()
                .find(|(spelling, _)| condition.ends_with(&format!(".{spelling}")))
                .map(|(_, code)| *code)
                .expect("a parsed `b.cond` names a condition in the table");
            return Ok(Encoding {
                bytes: (0x5400_0000u32 | code).to_le_bytes().to_vec(),
                fixups: vec![crate::yma::Fixup {
                    offset: 0,
                    kind: crate::yma::FixupKind::CondBranch19,
                    symbol: name.clone(),
                    addend: 0,
                }],
            });
        }
        // `MOVZ` and `MOVK` with a shifted halfword: ARM ARM, C6.2.202 and C6.2.199 (the `hw`
        // field selects the halfword, `hw=0` is the unshifted form `mov` already has). The shift is
        // written as the manual writes it, `lsl #16`, and any other spelling is refused: a shift of
        // 17 would be encoded as `hw=1`, which is a different number in a different halfword.
        ("movz" | "movk", [Operand::Register(destination), Operand::Immediate(immediate)]) => {
            refuse_zero_register(&[Operand::Register(*destination)])?;
            let opc = move_opc(instruction.mnemonic);
            (0x9280_0000 | opc | ((*immediate as u32) << 5)) | u32::from(destination.index)
        }
        (
            "movz" | "movk",
            [Operand::Register(destination), Operand::Immediate(immediate), Operand::Symbol(shift)],
        ) => {
            refuse_zero_register(&[Operand::Register(*destination)])?;
            let halfword = halfword_of(shift, 0, 1)?;
            let opc = move_opc(instruction.mnemonic);
            (0x9280_0000 | opc | (halfword << 21) | ((*immediate as u32) << 5))
                | u32::from(destination.index)
        }
        // A call through a register: the address is the function value's first word, and nothing
        // here knows which function it is. `blr` writes the return address to `x30` exactly as `bl`
        // does, so a routine that calls through a value saves `x30` for the same reason.
        ("blr", [Operand::Register(target)]) => {
            refuse_zero_register(&[Operand::Register(*target)])?;
            return Ok(Encoding {
                bytes: (0xD63F_0000u32 | (u32::from(target.index) << 5))
                    .to_le_bytes()
                    .to_vec(),
                fixups: Vec::new(),
            });
        }
        ("bl", [Operand::Symbol(name)]) => {
            return Ok(Encoding {
                bytes: 0x9400_0000u32.to_le_bytes().to_vec(),
                fixups: vec![crate::yma::Fixup {
                    offset: 0,
                    kind: crate::yma::FixupKind::Call26,
                    symbol: name.clone(),
                    addend: 0,
                }],
            })
        }
        (mnemonic, operands) => {
            return Err(fault(
                format!(
                    "`{mnemonic}` with {} operands is not a form this assembler has",
                    operands.len()
                ),
                0,
                1,
            ))
        }
    };
    Ok(Encoding {
        bytes: word.to_le_bytes().to_vec(),
        fixups: Vec::new(),
    })
}

/// Where a comment starts, counting only a `//` that is outside a quoted string.
///
/// `yma`'s `strip_comment` does the same job for the x86-64 text and is not shared here: it decides
/// whether a quote opens or closes by looking at the character before it, so a string that ends in a
/// backslash leaves it believing the quote is still open. This walk skips an escaped character
/// instead, which is the rule the operand scanner below uses.
///
/// The cut this replaces ran before any of that, so `.ascii "see http://example.com"` lost
/// everything from the `//` on, the remainder ended in `:` and the label branch took it - the
/// directive disappeared and the object built.
fn comment_at(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut quoted = false;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' if quoted => at += 1,
            b'"' => quoted = !quoted,
            b'/' if !quoted && bytes.get(at + 1) == Some(&b'/') => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}

/// An instruction's operands, split at the commas that are not inside a bracket.
///
/// `ldr x0, [sp, #8]` is two operands: the register and one address. Splitting at every comma makes
/// it three, and the address is then a bracket that never closes.
fn split_operands(text: &str) -> Vec<&str> {
    let mut operands = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (at, character) in text.char_indices() {
        match character {
            '[' => depth += 1,
            ']' => depth -= 1,
            ',' if depth == 0 => {
                operands.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    operands.push(text[start..].trim());
    operands
}

/// A directive's arguments, with a quoted string kept whole.
///
/// `split_whitespace` would cut `.ascii "hello world"` into two arguments and the second would be
/// refused, which is right and useless: the first message any program prints has a space in it.
/// A quote opens an argument and the next quote closes it; anything else is a run of non-space.
fn arguments_of(text: &str) -> Vec<&str> {
    let mut arguments = Vec::new();
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= bytes.len() {
            break;
        }
        let start = at;
        if bytes[at] == b'"' {
            at += 1;
            while at < bytes.len() && bytes[at] != b'"' {
                if bytes[at] == b'\\' {
                    at += 1;
                }
                at += 1;
            }
            if at < bytes.len() {
                at += 1;
            }
        } else {
            while at < bytes.len() && !bytes[at].is_ascii_whitespace() {
                at += 1;
            }
        }
        arguments.push(&text[start..at.min(text.len())]);
    }
    arguments
}

/// Whether a displacement fits the twelve bits an `ADD`/`SUB` immediate carries.
fn immediate_is_twelve_bits(immediate: i64) -> bool {
    (0..=0xFFF).contains(&immediate)
}

/// `ADD`/`SUB` (immediate). `s` sets the flags, and `shift` is `sh`: zero for a byte displacement,
/// which is the only one these forms are given.
fn add_immediate(destination: u8, source: u8, immediate: u32, s: bool, shift: bool) -> u32 {
    0x9100_0000
        | ((shift as u32) << 22)
        | ((s as u32) << 29)
        | (immediate << 10)
        | (u32::from(source) << 5)
        | u32::from(destination)
}

/// `SUBS`, which is what a `CMP` encodes, and `SUB` when the flags are not wanted.
fn sub_immediate(destination: u8, source: u8, immediate: u32, s: bool, shift: bool) -> u32 {
    0xD100_0000
        | ((shift as u32) << 22)
        | ((s as u32) << 29)
        | (immediate << 10)
        | (u32::from(source) << 5)
        | u32::from(destination)
}

/// The operands of one instruction as a slice, for the stack-pointer check.
fn operand_list(operands: &[Register]) -> Vec<Register> {
    operands.to_vec()
}

/// Refuse a 32-bit register name in a form that is the 64-bit one.
///
/// `w0` and `x0` are one register, and `mov w0, w1` and `mov x0, x1` are different instructions
/// that leave the upper half differently. Every data-processing form this assembler has is the
/// 64-bit one, so a `w` name in one of them is refused by name rather than encoded as the 64-bit
/// form: the source would name a 32-bit operation and the object would perform the 64-bit one.
/// The words the floating-point forms take, each one the manual's base with its fields cleared.
///
/// ARM ARM C6.2: FADD is `0x1E602800`, FSUB `0x1E603800`, FMUL `0x1E600800`, FDIV `0x1E601800`,
/// FCMP against a register `0x1E602000` and against zero `0x1E602008`, FMOV from a general register
/// `0x9E670000` and to one `0x9E660000`, SCVTF `0x9E620000` and FCVTZS `0x9E780000`. The last four
/// take `Rn` and `Rd` and no `Rm`; the first four and the register form of FCMP take all three.
const FADD: u32 = 0x1E60_2800;
const FSUB: u32 = 0x1E60_3800;
const FMUL: u32 = 0x1E60_0800;
const FDIV: u32 = 0x1E60_1800;
const FCMP_REGISTER: u32 = 0x1E60_2000;
const FCMP_ZERO: u32 = 0x1E60_2008;
const FMOV_TO_FP: u32 = 0x9E67_0000;
const FMOV_FROM_FP: u32 = 0x9E66_0000;
const SCVTF: u32 = 0x9E62_0000;
const FCVTZS: u32 = 0x9E78_0000;

/// One floating-point instruction, encoded.
///
/// The operand order is the manual's and it is the reason this is a function of its own: `FSUB Dd,
/// Dn, Dm` is `Dn - Dm` and `FDIV` is `Dn / Dm`, so the left operand of the source has to land in
/// `Rn`. A form that swapped them for subtraction or division would answer the reciprocal and
/// nothing would refuse it.
fn encode_fp(instruction: &Instruction) -> Result<Encoding, Diagnostic> {
    let word = match (instruction.mnemonic, instruction.operands.as_slice()) {
        (
            "fadd" | "fsub" | "fmul" | "fdiv",
            [Operand::Register(destination), Operand::Register(left), Operand::Register(right)],
        ) => {
            for operand in [
                Operand::Register(*destination),
                Operand::Register(*left),
                Operand::Register(*right),
            ] {
                if !is_fp_register(&operand) {
                    return Err(fault(
                        format!(
                            "`{}` is not a floating-point register, and this form takes three of \
                             them",
                            match operand {
                                Operand::Register(register) => register.name,
                                _ => "the operand",
                            }
                        ),
                        0,
                        1,
                    ));
                }
            }
            let base = match instruction.mnemonic {
                "fadd" => FADD,
                "fsub" => FSUB,
                "fmul" => FMUL,
                _ => FDIV,
            };
            base | (u32::from(right.index) << 16)
                | (u32::from(left.index) << 5)
                | u32::from(destination.index)
        }
        ("fcmp", [Operand::Register(left), Operand::Register(right)]) => {
            if !is_fp_register(&Operand::Register(*left))
                || !is_fp_register(&Operand::Register(*right))
            {
                return Err(fault(
                    "`fcmp` compares two floating-point registers, and this form was given one \
                     that is not"
                        .to_string(),
                    0,
                    1,
                ));
            }
            FCMP_REGISTER | (u32::from(right.index) << 16) | (u32::from(left.index) << 5)
        }
        // `FCMP Dn, #0.0`: the manual's zero form, `imm8=0`. The text writes `#0` because this
        // assembler's immediates are integers, and the field is the same one either way.
        ("fcmp", [Operand::Register(left), Operand::Immediate(0)]) => {
            if !is_fp_register(&Operand::Register(*left)) {
                return Err(fault(
                    "`fcmp` against zero compares a floating-point register, and this one is not"
                        .to_string(),
                    0,
                    1,
                ));
            }
            FCMP_ZERO | (u32::from(left.index) << 5)
        }
        ("fmov", [Operand::Register(destination), Operand::Register(source)])
            if is_fp_register(&Operand::Register(*destination))
                && !is_fp_register(&Operand::Register(*source)) =>
        {
            FMOV_TO_FP | (u32::from(source.index) << 5) | u32::from(destination.index)
        }
        ("fmov", [Operand::Register(destination), Operand::Register(source)])
            if !is_fp_register(&Operand::Register(*destination))
                && is_fp_register(&Operand::Register(*source)) =>
        {
            FMOV_FROM_FP | (u32::from(source.index) << 5) | u32::from(destination.index)
        }
        ("scvtf", [Operand::Register(destination), Operand::Register(source)])
            if is_fp_register(&Operand::Register(*destination)) =>
        {
            SCVTF | (u32::from(source.index) << 5) | u32::from(destination.index)
        }
        ("fcvtzs", [Operand::Register(destination), Operand::Register(source)])
            if is_fp_register(&Operand::Register(*source)) =>
        {
            FCVTZS | (u32::from(source.index) << 5) | u32::from(destination.index)
        }
        _ => {
            return Err(fault(
                format!(
                    "`{}` with these operands is not a floating-point form this assembler has: \
                     it has fadd, fsub, fmul and fdiv of three `d` registers, fcmp of two or of one \
                     and `#0`, fmov between a `d` and an `x` register, scvtf from `x` to `d`, and \
                     fcvtzs from `d` to `x`",
                    instruction.mnemonic
                ),
                0,
                1,
            ))
        }
    };
    Ok(Encoding {
        bytes: word.to_le_bytes().to_vec(),
        fixups: Vec::new(),
    })
}

fn refuse_32_bit(operands: &[Operand]) -> Result<(), Diagnostic> {
    for operand in operands {
        if let Operand::Register(register) = operand {
            if register.width == Width::W32 {
                return Err(fault(
                    format!(
                        "`{}` names the low half of `x{}`, and this form is the 64-bit one: this \
                         back end writes `x` registers in it",
                        register.name, register.index
                    ),
                    0,
                    1,
                ));
            }
        }
    }
    Ok(())
}

/// Refuse the stack pointer in a form that has no place for it.
///
/// The forms that take a register a program computes with are the shifted-register ones, and ARM
/// ARM, C1.2.5 says register 31 there is the zero register. A program that writes `sp` in one of
/// them meant the stack pointer, so the operand is refused by name rather than encoded as `xzr` -
/// which would subtract from zero, or divide by zero, and produce a number that looks like a result.
fn refuse_stack_pointer(
    operands: Vec<Register>,
    at: usize,
    length: usize,
) -> Result<(), Diagnostic> {
    if operands
        .iter()
        .any(|register| register.index == 31 && register.name == "sp")
    {
        return Err(fault(
            "this form takes registers a program computes with, and `sp` is not one of them"
                .to_string(),
            at,
            at + length,
        ));
    }
    Ok(())
}

/// Whether an operand is a numeric local label: `1f` is the next `1:` and `2b` the one before, the
/// spelling the runtime uses for the two loops and the two jumps over a sign.
///
/// Its scope is the whole section, not the routine, and two of its failures are silent. Measured: a
/// `1f` with another `1:` nested between it and its target lands on the inner one, and assembles and
/// links; and a `1f` that finds no `1:` after it in its own routine binds to the next routine's
/// rather than being refused. The only loud failure is a reference with no target anywhere in the
/// section (`YEV6016`). Code this emitter generates therefore names its labels rather than numbering
/// them, and a numeric label is for the hand-written runtime routines that use it in a straight line.
fn numeric_label(operand: &str) -> bool {
    let mut characters = operand.chars();
    let mut digits = 0;
    while let Some(character) = characters.next() {
        if character.is_ascii_digit() {
            digits += 1;
            continue;
        }
        return digits > 0 && matches!(character, 'f' | 'b') && characters.next().is_none();
    }
    false
}

/// The `opc` field of a halfword move: `MOVZ` is 10 and `MOVK` is 11, in bits 30:29 of the word
/// whose `opc` bits are clear (ARM ARM, C6.2.202 and C6.2.198). Written as the field rather than
/// as a whole word so the two forms differ by the number the manual gives them and nothing else.
fn move_opc(mnemonic: &str) -> u32 {
    if mnemonic == "movk" {
        0x6000_0000
    } else {
        0x4000_0000
    }
}

/// The `hw` field a written shift names: `lsl #0`, `#16`, `#32` or `#48`, and nothing else.
fn halfword_of(shift: &str, at: usize, length: usize) -> Result<u32, Diagnostic> {
    let number = shift
        .strip_prefix("lsl #")
        .and_then(|n| n.parse::<u32>().ok());
    match number {
        Some(0) => Ok(0),
        Some(16) => Ok(1),
        Some(32) => Ok(2),
        Some(48) => Ok(3),
        _ => Err(fault(
            format!(
                "`{shift}` is not a shift a halfword move has: it takes lsl #0, #16, #32 or #48"
            ),
            at,
            at + length,
        )),
    }
}

/// Refuse the zero register in a field that is the stack-pointer class.
///
/// The same number, the other register: `add x0, xzr, #1` would encode `add x0, sp, #1`, which is
/// a frame adjustment nobody wrote. ARM ARM, C1.2.5 names the register a field holds, so a name
/// from the other class is refused rather than encoded as the number they share.
fn refuse_zero_register(operands: &[Operand]) -> Result<(), Diagnostic> {
    if operands.iter().any(is_zero_register) {
        return Err(fault(
            "this field is the stack-pointer class, where register 31 is `sp` and not `xzr`"
                .to_string(),
            0,
            1,
        ));
    }
    Ok(())
}

/// The `imm12` field of an unsigned-offset load or store, scaled by the transfer size, which for a
/// byte is one.
fn address_offset(
    address: &crate::yma::Memory,
    scale: i64,
    at: usize,
    length: usize,
) -> Result<u32, Diagnostic> {
    if address.index.is_some() || address.symbol.is_some() {
        return Err(fault(
            "a byte load or store takes a base register and a displacement".to_string(),
            at,
            at + length,
        ));
    }
    // The field counts transfers, not bytes: ARM ARM, C6.2.156 and C6.2.299, `imm12` is scaled by
    // the size of the access, so a displacement of eight bytes is `imm12` 1 for a 64-bit load and
    // 8 for a byte. A displacement the scale does not divide has no encoding at all, and the range
    // is 0 to 4095 transfers rather than 0 to 4095 bytes.
    if address.displacement % scale != 0 {
        return Err(fault(
            format!(
                "the displacement {} is not a multiple of {scale}, the size of the access this \
                 form makes",
                address.displacement
            ),
            at,
            at + length,
        ));
    }
    let transfers = address.displacement / scale;
    if !(0..=0xFFF).contains(&transfers) {
        return Err(fault(
            format!(
                "the displacement {} is {transfers} transfers of {scale} bytes, and the twelve \
                 bits an address offset carries hold 0 to 4095",
                address.displacement
            ),
            at,
            at + length,
        ));
    }
    Ok((transfers as u32) << 10)
}

/// The `Rn` and `Rt` fields of a byte load or store.
fn transfer_fields(address: &crate::yma::Memory, transfer: &Register) -> u32 {
    let base = address.base.expect("a parsed address has a base").index;
    (u32::from(base) << 5) | u32::from(transfer.index)
}
