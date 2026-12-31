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

/// A register by name, with the number the encoding uses.
fn register(name: &str) -> Option<Register> {
    let index = REGISTERS.iter().position(|candidate| *candidate == name)?;
    Some(Register {
        name: REGISTERS[index],
        width: Width::W64,
        index: index as u8,
    })
}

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
                    } else {
                        Ok(Argument::Symbol(argument.to_string()))
                    }
                })
                .collect::<Result<_, _>>()?;
            let name: &'static str = match name {
                "text" => ".text",
                "globl" => ".globl",
                "ascii" => ".ascii",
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
        rest.split(',').map(str::trim).collect()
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
            } else if let Some(register) = register(operand) {
                Ok(Operand::Register(register))
            } else if operand
                .chars()
                .next()
                .is_some_and(|first| first.is_alphabetic() || first == '_')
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
        "svc" => "svc",
        "bl" => "bl",
        "ret" => "ret",
        "adr" => "adr",
        other => {
            return Err(fault(
                format!("`{other}` is not an instruction this assembler has yet"),
                at,
                at + body.len(),
            ))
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
