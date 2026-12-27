//! YEV Machine Assembly (YMA), the text the YEV Assembler reads, and the parser that turns it into
//! instructions (part 31 §31.3).
//!
//! YMA is YEV's own low-level syntax, not a spelling of another assembler, and five decisions make
//! it what it is:
//!
//! 1. Operands are written in the order the architecture's manual writes them: the destination
//!    first. Part 31 §31.2 makes the manual the reference for what an instruction means, so the
//!    text reads in the order the manual writes it.
//! 2. Registers are spelled without a sigil (`rax`, `eax`, `al`, `xmm0`), immediates are bare
//!    numbers (`-16`, `0x10`), and a memory operand is bracketed (`[rbp-16]`, `[rip+yev_depth]`,
//!    `[rax+rdx*8+8]`). The three classes are told apart by their spelling alone.
//! 3. A comment runs from `//` to the end of the line, the same spelling the language uses.
//! 4. One width per branch, and it is the near width. An assembler that chooses a short branch by
//!    distance writes different bytes for the same text; YMA fixes the width so the same text is
//!    always the same bytes, which is what lets an object be compared byte for byte (part 31 §31.6).
//! 5. The mnemonic set is exactly the set the back end emits, and a test compares the two sets in
//!    both directions: a mnemonic the back end gains and this table lacks is a break, and one this
//!    table accepts and the back end never emits is surface that will be wrong later.
//!
//! An instruction outside the table, or one whose operands do not fit any of its forms, is refused
//! with the line it is written on rather than encoded into an object nobody should trust
//! (YEV-IND-09, YEV-IND-11).

use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;

/// A mnemonic this target does not have.
pub const UNKNOWN_MNEMONIC: &str = "YEV6001";
/// A mnemonic this target has, with operands no form of it takes.
pub const OPERAND_KINDS: &str = "YEV6002";
/// A register name this target does not have.
pub const UNKNOWN_REGISTER: &str = "YEV6003";
/// A directive this assembler does not know.
pub const UNKNOWN_DIRECTIVE: &str = "YEV6004";
/// A line that is not a label, a directive or an instruction.
pub const MALFORMED_LINE: &str = "YEV6005";
/// An immediate wider than the form it was written for takes.
pub const IMMEDIATE_WIDTH: &str = "YEV6006";

/// A parsed assembly file.
#[derive(Debug, Default)]
pub struct Assembly {
    pub items: Vec<Item>,
}

/// One line's worth of an assembly file.
#[derive(Debug)]
pub enum Item {
    Label { name: String, line: usize },
    Directive(Directive),
    Instruction(Instruction),
}

/// A directive: the assembler's own instruction to itself.
#[derive(Debug)]
pub struct Directive {
    pub name: &'static str,
    pub arguments: Vec<Argument>,
    pub line: usize,
}

/// What a directive was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Argument {
    Symbol(String),
    Number(i64),
    Text(String),
    Register(Register),
}

/// An instruction, with the form it matched and how many bytes that form takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub mnemonic: &'static str,
    /// The prefix the instruction carries, when it has one: `rep stosq` is one instruction.
    pub prefix: Option<&'static str>,
    pub operands: Vec<Operand>,
    /// The bytes this instruction takes on x86-64, from the form it matched and its operands. The
    /// length is a function of the operands and not a constant per mnemonic: a displacement of 0,
    /// 8 or 32 bits and an index register that needs a SIB byte change it.
    pub length: usize,
    pub line: usize,
}

/// An operand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    Register(Register),
    Immediate(i64),
    Memory(Memory),
    Symbol(String),
}

/// A register of the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Register {
    pub name: &'static str,
    pub width: Width,
    /// The number the encoding uses: 0 for `rax`, 8 for `r8`.
    pub index: u8,
}

/// How wide a register is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    W8,
    W16,
    W32,
    W64,
    Xmm,
}

/// A memory operand: a base register, an index and its scale, a displacement, and a symbol when the
/// reference is to a name rather than to an address the program computed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    pub base: Option<Register>,
    pub index: Option<Register>,
    pub scale: u8,
    pub displacement: i64,
    pub symbol: Option<String>,
}

/// What an operand has to be for a form to take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    R8,
    /// `al` alone: the accumulator has short forms the other byte registers do not.
    Al,
    R16,
    R32,
    R64,
    Xmm,
    Imm,
    Mem8,
    Mem16,
    Mem32,
    Mem64,
    MemX,
    Sym,
}

/// How wide the immediate of a form is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Immediate {
    None,
    /// One byte, always.
    I8,
    /// Four bytes, always.
    I32,
    /// Eight bytes, always.
    I64,
    /// One byte when the value fits in one and four when it does not.
    I8OrI32,
    /// One byte when the value fits in one and four when it does not, into a 64-bit destination,
    /// where both forms sign-extend what they write.
    I8OrI32Signed,
    /// One byte, sign-extended into a 64-bit destination: -128 to 127 and no more, because a byte
    /// above that would arrive as a different number.
    I8Signed,
    /// Four bytes, sign-extended into a 64-bit destination.
    I32Signed,
    /// No byte at all for a shift by one, which the encoding has a form for, and one byte otherwise.
    I8OrNone,
}

/// One form of one instruction: the operand kinds it takes, its opcode bytes, and how its immediate
/// is sized.
#[derive(Debug)]
struct Form {
    mnemonic: &'static str,
    kinds: &'static [Kind],
    /// The opcode bytes, not counting REX, the ModRM byte, a SIB byte, a displacement or an
    /// immediate.
    opcode: u8,
    /// Whether the encoding has a ModRM byte.
    modrm: bool,
    /// Whether the encoding carries REX.W.
    wide: bool,
    immediate: Immediate,
}

/// Parse a YMA text into instructions, or refuse it at the line it is wrong on.
pub fn parse(text: &str) -> Result<Assembly, Diagnostic> {
    let mut items = Vec::new();
    let mut offset = 0;
    for (number, raw) in text.split_inclusive('\n').enumerate() {
        let line_number = number + 1;
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches('\n').trim_end_matches('\r');
        let code = strip_comment(line);
        let body = code.trim();
        if body.is_empty() {
            continue;
        }
        let body_start = start + (body.as_ptr() as usize - line.as_ptr() as usize);
        if let Some(name) = body.strip_suffix(':') {
            let name = name.trim();
            if !is_label(name) {
                return Err(fault(
                    MALFORMED_LINE,
                    format!("`{name}:` is not a label: a label is a name and a colon"),
                    body_start,
                    body_start + body.len(),
                ));
            }
            items.push(Item::Label {
                name: name.to_string(),
                line: line_number,
            });
            continue;
        }
        if body.starts_with('.') {
            items.push(Item::Directive(directive(body, body_start, line_number)?));
            continue;
        }
        items.push(Item::Instruction(instruction(
            body,
            body_start,
            line_number,
        )?));
    }
    Ok(Assembly { items })
}

/// The text before a comment, with a `//` inside a quoted string left alone.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut previous = '\0';
    for (index, character) in line.char_indices() {
        match character {
            '"' if previous != '\\' => quoted = !quoted,
            '/' if !quoted && previous == '/' => return &line[..index - 1],
            _ => {}
        }
        previous = character;
    }
    line
}

/// Whether a text is a name: a letter, an underscore or a dot, then letters, digits, underscores,
/// dots and at most one `+` (a symbol plus an offset, which the emitter writes for a text constant).
fn is_symbol(text: &str) -> bool {
    // A numeric local label: `1f` is the next `1:` and `1b` the one before. The back end emits them
    // for a target that lives for a few instructions, and a name invented per branch would only
    // make the text longer.
    if let Some(number) = text.strip_suffix('f').or_else(|| text.strip_suffix('b')) {
        if !number.is_empty() && number.chars().all(|character| character.is_ascii_digit()) {
            return true;
        }
    }
    let mut characters = text.chars();
    match characters.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' || first == '.' => {}
        _ => return false,
    }
    text.chars()
        .all(|character| character.is_ascii_alphanumeric() || "_$.+".contains(character))
}

/// Whether a text can name a label: a name, or the number a local label is written with.
fn is_label(text: &str) -> bool {
    is_symbol(text)
        || (!text.is_empty() && text.chars().all(|character| character.is_ascii_digit()))
}

fn fault(code: &'static str, message: String, start: usize, end: usize) -> Diagnostic {
    Diagnostic::new(
        Phase::Assemble,
        code,
        message,
        Span {
            start,
            end: end.max(start + 1),
        },
    )
}

/// Split a text at the commas that are not inside brackets, so `[rax+rdx*8+8]` stays one operand.
fn split_operands(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        match character {
            '[' => depth += 1,
            ']' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

fn directive(body: &str, body_start: usize, line: usize) -> Result<Directive, Diagnostic> {
    let name_end = body.find(char::is_whitespace).unwrap_or(body.len());
    let name = &body[..name_end];
    let known = DIRECTIVES
        .iter()
        .find(|known| **known == name)
        .copied()
        .ok_or_else(|| {
            fault(
                UNKNOWN_DIRECTIVE,
                format!("`{name}` is not a directive this assembler knows"),
                body_start,
                body_start + name.len(),
            )
        })?;
    let rest = body[name_end..].trim();
    let mut arguments = Vec::new();
    if !rest.is_empty() {
        let rest_start =
            body_start + name_end + (body[name_end..].len() - body[name_end..].trim_start().len());
        let mut cursor = rest_start;
        for part in split_operands(rest) {
            arguments.push(argument(part, cursor)?);
            cursor += part.len() + 1;
        }
    }
    Ok(Directive {
        name: known,
        arguments,
        line,
    })
}

const DIRECTIVES: &[&str] = &[
    ".text",
    ".data",
    ".bss",
    ".section",
    ".globl",
    ".ascii",
    ".byte",
    ".quad",
    ".space",
    ".cfi_startproc",
    ".cfi_endproc",
    ".cfi_def_cfa_offset",
    ".cfi_def_cfa_register",
    ".cfi_def_cfa",
    ".cfi_offset",
    ".cfi_restore",
    ".cfi_adjust_cfa_offset",
];

fn argument(part: &str, at: usize) -> Result<Argument, Diagnostic> {
    let part = part.trim();
    if part.starts_with('"') {
        let inner = part
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or_else(|| {
                fault(
                    MALFORMED_LINE,
                    format!("`{part}` is not a quoted string: it has no closing quote"),
                    at,
                    at + part.len(),
                )
            })?;
        return Ok(Argument::Text(unescape(inner)));
    }
    if let Some(register) = register(part) {
        return Ok(Argument::Register(register));
    }
    if let Some(number) = number(part) {
        return Ok(Argument::Number(number));
    }
    if is_symbol(part) {
        return Ok(Argument::Symbol(part.to_string()));
    }
    Err(fault(
        MALFORMED_LINE,
        format!("`{part}` is not a number, a register, a name or a string"),
        at,
        at + part.len(),
    ))
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('0') => out.push('\0'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn instruction(body: &str, body_start: usize, line: usize) -> Result<Instruction, Diagnostic> {
    let name_end = body.find(char::is_whitespace).unwrap_or(body.len());
    let mut mnemonic = &body[..name_end];
    let mut rest = body[name_end..].trim();
    let mut rest_start =
        body_start + name_end + (body[name_end..].len() - body[name_end..].trim_start().len());
    let mut prefix = None;
    if mnemonic == "rep" {
        // A prefix is part of the instruction it is written on: `rep stosq` is one instruction, and
        // the pair is what the table lists.
        let next_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let next = &rest[..next_end];
        if next.is_empty() {
            return Err(fault(
                UNKNOWN_MNEMONIC,
                "`rep` is a prefix and carries no instruction of its own".to_string(),
                body_start,
                body_start + mnemonic.len(),
            ));
        }
        prefix = Some("rep");
        rest_start += next_end;
        rest = rest[next_end..].trim();
        mnemonic = next;
        rest_start += rest.len().saturating_sub(rest.trim_start().len());
    }
    let mut operands = Vec::new();
    if !rest.is_empty() {
        let mut cursor = rest_start;
        for part in split_operands(rest) {
            operands.push(operand(part, cursor)?);
            cursor += part.len() + 1;
        }
    }
    let form = form(mnemonic, &operands).ok_or_else(|| {
        let known = forms().iter().any(|form| form.mnemonic == mnemonic);
        if !known {
            fault(
                UNKNOWN_MNEMONIC,
                format!("`{mnemonic}` is not an instruction of the x86-64 target this assembler builds for"),
                body_start,
                body_start + mnemonic.len(),
            )
        } else if let Some(form) = form_ignoring_width(mnemonic, &operands) {
            fault(
                IMMEDIATE_WIDTH,
                format!(
                    "the immediate {} does not fit the {} `{mnemonic}` takes here",
                    immediate(&operands).unwrap_or(0),
                    match form.immediate {
                        Immediate::I8 | Immediate::I8OrNone => "8-bit immediate",
                        Immediate::I32 => "32-bit immediate",
                        _ => "immediate",
                    }
                ),
                body_start,
                body_start + body.len(),
            )
        } else if let Some(name) = operands.iter().find_map(|operand| match operand {
            Operand::Symbol(name) => Some(name.clone()),
            _ => None,
        }) {
            // A name where the instruction takes none is a register the target does not have: the
            // spelling alone cannot tell `rbz` from a label, and the mnemonic can.
            let takes_a_name = forms()
                .iter()
                .any(|form| form.mnemonic == mnemonic && form.kinds.contains(&Kind::Sym));
            if takes_a_name {
                fault(
                    OPERAND_KINDS,
                    format!("`{mnemonic}` takes no {} here", describe(&operands)),
                    body_start,
                    body_start + body.len(),
                )
            } else {
                fault(
                    UNKNOWN_REGISTER,
                    format!("`{name}` is not a register of the x86-64 target"),
                    body_start,
                    body_start + body.len(),
                )
            }
        } else {
            fault(
                OPERAND_KINDS,
                format!("`{mnemonic}` takes no {} here", describe(&operands)),
                body_start,
                body_start + body.len(),
            )
        }
    })?;
    let length = length(form, &operands);
    Ok(Instruction {
        mnemonic: form.mnemonic,
        prefix,
        operands,
        length,
        line,
    })
}

fn describe(operands: &[Operand]) -> String {
    if operands.is_empty() {
        return "operands".to_string();
    }
    let kinds: Vec<String> = operands
        .iter()
        .map(|operand| match operand {
            Operand::Register(register) => match register.width {
                Width::W8 => "8-bit register".to_string(),
                Width::W16 => "16-bit register".to_string(),
                Width::W32 => "32-bit register".to_string(),
                Width::W64 => "64-bit register".to_string(),
                Width::Xmm => "vector register".to_string(),
            },
            Operand::Immediate(_) => "immediate".to_string(),
            Operand::Memory(_) => "memory operand".to_string(),
            Operand::Symbol(_) => "name".to_string(),
        })
        .collect();
    kinds.join(" and ")
}

fn operand(part: &str, at: usize) -> Result<Operand, Diagnostic> {
    if let Some(inner) = part.strip_prefix('[') {
        let inner = inner.strip_suffix(']').ok_or_else(|| {
            fault(
                MALFORMED_LINE,
                format!("`{part}` is a memory operand with no closing `]`"),
                at,
                at + part.len(),
            )
        })?;
        return Ok(Operand::Memory(memory(inner, at + 1)?));
    }
    if let Some(register) = register(part) {
        return Ok(Operand::Register(register));
    }
    if let Some(number) = number(part) {
        return Ok(Operand::Immediate(number));
    }
    if is_symbol(part) {
        return Ok(Operand::Symbol(part.to_string()));
    }
    if !part.contains(char::is_whitespace)
        && (part.starts_with('%')
            || part
                .chars()
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic()))
    {
        return Err(fault(
            UNKNOWN_REGISTER,
            format!("`{part}` is not a register of the x86-64 target"),
            at,
            at + part.len(),
        ));
    }
    Err(fault(
        MALFORMED_LINE,
        format!("`{part}` is not an operand: an operand is a register, a number, a name or a memory operand in brackets"),
        at,
        at + part.len(),
    ))
}

fn number(text: &str) -> Option<i64> {
    let text = text.trim();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    // A 64-bit constant is written as the bit pattern it is, so a value above `i64::MAX` is spelled
    // as the unsigned number that has the same bits.
    let value = match digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        Some(hex) => i64::from_str_radix(hex, 16)
            .ok()
            .or_else(|| u64::from_str_radix(hex, 16).ok().map(|value| value as i64))?,
        None => digits
            .parse::<i64>()
            .ok()
            .or_else(|| digits.parse::<u64>().ok().map(|value| value as i64))?,
    };
    Some(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

fn memory(inner: &str, at: usize) -> Result<Memory, Diagnostic> {
    let mut base = None;
    let mut index = None;
    let mut scale = 1u8;
    let mut displacement = 0i64;
    let mut symbol = None;
    let mut sign = 1i64;
    let mut term = String::new();
    let mut terms: Vec<(i64, String)> = Vec::new();
    for (position, character) in inner.char_indices() {
        match character {
            '+' | '-' if position > 0 => {
                terms.push((sign, term.clone()));
                term.clear();
                sign = if character == '-' { -1 } else { 1 };
            }
            _ => term.push(character),
        }
    }
    terms.push((sign, term));
    for (sign, term) in terms {
        let term = term.trim();
        if term.is_empty() {
            continue;
        }
        if let Some((register_text, scale_text)) = term.split_once('*') {
            let register = register(register_text.trim()).ok_or_else(|| {
                fault(
                    UNKNOWN_REGISTER,
                    format!(
                        "`{}` is not a register of the x86-64 target",
                        register_text.trim()
                    ),
                    at,
                    at + inner.len(),
                )
            })?;
            scale = scale_text.trim().parse::<u8>().map_err(|_| {
                fault(
                    MALFORMED_LINE,
                    format!(
                        "`{}` is not a scale: a scale is 1, 2, 4 or 8",
                        scale_text.trim()
                    ),
                    at,
                    at + inner.len(),
                )
            })?;
            if !matches!(scale, 1 | 2 | 4 | 8) {
                return Err(fault(
                    MALFORMED_LINE,
                    format!("`{scale}` is not a scale: a scale is 1, 2, 4 or 8"),
                    at,
                    at + inner.len(),
                ));
            }
            index = Some(register);
            continue;
        }
        if term == "rip" {
            // A RIP-relative reference: the address is the program counter's plus a displacement
            // the linker fills in, so there is no base register to encode.
            continue;
        }
        if let Some(register) = register(term) {
            if base.is_none() {
                base = Some(register);
            } else {
                index = Some(register);
            }
            continue;
        }
        if let Some(value) = number(term) {
            displacement += sign * value;
            continue;
        }
        if is_symbol(term) {
            if base.is_some() && base.map(|register| register.name) != Some("rip") {
                return Err(fault(
                    MALFORMED_LINE,
                    format!(
                        "`{term}` is a name in a memory operand that already has a base register"
                    ),
                    at,
                    at + inner.len(),
                ));
            }
            symbol = Some(term.to_string());
            continue;
        }
        return Err(fault(
            MALFORMED_LINE,
            format!("`{term}` is not part of a memory operand"),
            at,
            at + inner.len(),
        ));
    }
    if base.is_none() && symbol.is_none() {
        return Err(fault(
            MALFORMED_LINE,
            format!("`[{inner}]` names neither a base register nor a name to be relative to"),
            at,
            at + inner.len(),
        ));
    }
    Ok(Memory {
        base,
        index,
        scale,
        displacement,
        symbol,
    })
}

/// The register with this name, when the target has one.
pub fn register(name: &str) -> Option<Register> {
    let name = name.trim();
    registers()
        .iter()
        .find(|register| register.name == name)
        .copied()
}

fn registers_of(width: Width, names: &'static [&'static str]) -> impl Iterator<Item = Register> {
    names.iter().enumerate().map(move |(index, name)| Register {
        name,
        width,
        index: index as u8,
    })
}

fn build_registers() -> Vec<Register> {
    let mut registers = Vec::new();
    registers.extend(registers_of(
        Width::W64,
        &[
            "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11",
            "r12", "r13", "r14", "r15",
        ],
    ));
    registers.extend(registers_of(
        Width::W32,
        &[
            "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d",
            "r12d", "r13d", "r14d", "r15d",
        ],
    ));
    registers.extend(registers_of(
        Width::W16,
        &[
            "ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w", "r12w",
            "r13w", "r14w", "r15w",
        ],
    ));
    registers.extend(registers_of(
        Width::W8,
        &[
            "al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b",
            "r12b", "r13b", "r14b", "r15b",
        ],
    ));
    registers.extend(registers_of(
        Width::Xmm,
        &[
            "xmm0", "xmm1", "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", "xmm7", "xmm8", "xmm9",
            "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15",
        ],
    ));
    registers
}

/// Every register of the target, built once.
fn registers() -> &'static [Register] {
    use std::sync::OnceLock;
    static REGISTERS: OnceLock<Vec<Register>> = OnceLock::new();
    REGISTERS.get_or_init(build_registers)
}

/// Every mnemonic this assembler accepts, once each, in the order the table lists them.
pub fn mnemonics() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = forms().iter().map(|form| form.mnemonic).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// The forms table, and the register file, are built once.
fn forms() -> &'static [Form] {
    FORMS
}

include!("yma_forms.rs");

impl Kind {
    /// Whether an operand is of this kind. A memory operand matches every memory kind: the width it
    /// is read at is the form's, which the mnemonic already fixes (`movb` reads a byte and `mov`
    /// reads a doubleword), so the spelling does not have to say it twice.
    fn matches(self, operand: &Operand) -> bool {
        match (self, operand) {
            (Kind::R8, Operand::Register(register)) => register.width == Width::W8,
            (Kind::Al, Operand::Register(register)) => register.name == "al",
            (Kind::R16, Operand::Register(register)) => register.width == Width::W16,
            (Kind::R32, Operand::Register(register)) => register.width == Width::W32,
            (Kind::R64, Operand::Register(register)) => register.width == Width::W64,
            (Kind::Xmm, Operand::Register(register)) => register.width == Width::Xmm,
            (Kind::Imm, Operand::Immediate(_)) => true,
            (
                Kind::Mem8 | Kind::Mem16 | Kind::Mem32 | Kind::Mem64 | Kind::MemX,
                Operand::Memory(_),
            ) => true,
            (Kind::Sym, Operand::Symbol(_)) => true,
            _ => false,
        }
    }
}

/// The form a mnemonic and its operands match, when this target has one. A form whose immediate is
/// narrower than the value written for it is not a match: the value would be truncated, and a
/// truncated operand is a written value ignored.
fn form(mnemonic: &str, operands: &[Operand]) -> Option<&'static Form> {
    forms().iter().find(|form| {
        form.mnemonic == mnemonic
            && form.kinds.len() == operands.len()
            && form
                .kinds
                .iter()
                .zip(operands)
                .all(|(kind, operand)| kind.matches(operand))
            && immediate_fits(form.immediate, operands)
    })
}

/// The form whose operand kinds match, whether or not its immediate is wide enough: what a refusal
/// asks when it wants to say that the width is the reason.
fn form_ignoring_width(mnemonic: &str, operands: &[Operand]) -> Option<&'static Form> {
    forms().iter().find(|form| {
        form.mnemonic == mnemonic
            && form.kinds.len() == operands.len()
            && form
                .kinds
                .iter()
                .zip(operands)
                .all(|(kind, operand)| kind.matches(operand))
    })
}

/// Whether the immediate the operands carry fits the width a form takes.
///
/// The question is whether the byte pattern the machine would write is the value that was written,
/// and not whether the value is positive or negative: a byte holds `0x80` and `-128`, and they are
/// the same byte. A value that would be truncated is what is refused, so a width takes every value
/// its bytes can spell.
fn immediate_fits(width: Immediate, operands: &[Operand]) -> bool {
    let value = match immediate(operands) {
        Some(value) => value,
        None => return true,
    };
    match width {
        Immediate::None => true,
        // A byte spells -128 to 255: the sign is in the reader's eye, not in the byte.
        Immediate::I8 | Immediate::I8OrNone => (-128..=255).contains(&value),
        // Four bytes spell -2^31 to 2^32-1, for the same reason.
        Immediate::I8OrI32 | Immediate::I32 => (-2_147_483_648..=4_294_967_295).contains(&value),
        // Into a 64-bit destination the machine sign-extends what it writes, so a value outside the
        // signed range would arrive as a different number: `mov rax, 0xFFFFFFFF` is not -1.
        Immediate::I8Signed => (-128..=127).contains(&value),
        Immediate::I8OrI32Signed | Immediate::I32Signed => {
            (-2_147_483_648..=2_147_483_647).contains(&value)
        }
        Immediate::I64 => true,
    }
}

/// How many bytes a form takes, given the operands it was matched with.
fn length(form: &Form, operands: &[Operand]) -> usize {
    let mut bytes = usize::from(rex(form, operands)) + form.opcode as usize;
    if form.modrm {
        bytes += 1;
    }
    for operand in operands {
        if let Operand::Memory(memory) = operand {
            bytes += memory_tail(memory);
        }
    }
    // The accumulator has a form with no ModRM byte for every one of these instructions, and it is
    // a byte shorter than the general form. It is only shorter when the general form carries a
    // four-byte immediate: the one-byte form (three bytes) is shorter still, so `add eax, -1` is
    // `83 c0 ff` and not the five-byte accumulator form. A byte operation has no four-byte form to
    // compare against, so the accumulator's two-byte form is always the one used there.
    if form.modrm
        && matches!(form.mnemonic, "add" | "sub" | "cmp" | "and" | "or" | "xor")
        && operands.first().is_some_and(|operand| {
            matches!(operand, Operand::Register(register) if matches!(register.name, "rax" | "eax" | "al"))
        })
        && operands.get(1).is_some_and(|operand| matches!(operand, Operand::Immediate(_)))
    {
        let one_byte_form = match form.immediate {
            Immediate::I8 => true,
            Immediate::I8OrI32 => immediate(operands)
                .is_some_and(|value| sign_extends_from_a_byte(value, 32)),
            Immediate::I8OrI32Signed => immediate(operands)
                .is_some_and(|value| sign_extends_from_a_byte(value, 64)),
            _ => false,
        };
        let byte_accumulator = operands.first().is_some_and(|operand| {
            matches!(operand, Operand::Register(register) if register.name == "al")
        });
        if byte_accumulator || !one_byte_form {
            bytes -= 1;
        }
    }
    bytes += match form.immediate {
        Immediate::None => 0,
        Immediate::I8 => 1,
        Immediate::I32 => 4,
        Immediate::I64 => 8,
        Immediate::I8OrI32 => match immediate(operands) {
            Some(value) if sign_extends_from_a_byte(value, 32) => 1,
            _ => 4,
        },
        Immediate::I8OrI32Signed => match immediate(operands) {
            Some(value) if sign_extends_from_a_byte(value, 64) => 1,
            _ => 4,
        },
        Immediate::I8Signed => 1,
        Immediate::I32Signed => 4,
        Immediate::I8OrNone => {
            if immediate(operands) == Some(1) {
                0
            } else {
                1
            }
        }
    };
    bytes
}

/// Whether the low byte of a value, sign-extended to the width of the destination, is the value
/// itself. That is the question the one-byte form answers: it writes a byte and the machine extends
/// it, so `0xffffffff` written for a 32-bit destination takes the one-byte form (`-1` extended back
/// is `0xffffffff`), while `0xffffff7f` does not, because its low byte is `0x7f` and extending it
/// gives `127`.
fn sign_extends_from_a_byte(value: i64, destination_bits: u32) -> bool {
    match destination_bits {
        32 => ((value as i32) as i8) as i32 == value as i32,
        _ => ((value as i8) as i64) == value,
    }
}

fn immediate(operands: &[Operand]) -> Option<i64> {
    operands.iter().find_map(|operand| match operand {
        Operand::Immediate(value) => Some(*value),
        _ => None,
    })
}

/// Whether the encoding carries a REX prefix: a 64-bit form, an extended register, or an 8-bit
/// register whose number is only reachable with the prefix.
fn rex(form: &Form, operands: &[Operand]) -> bool {
    if form.wide {
        return true;
    }
    operands.iter().any(|operand| match operand {
        Operand::Register(register) => {
            register.index >= 8
                || (register.width == Width::W8
                    && matches!(register.name, "spl" | "bpl" | "sil" | "dil"))
        }
        Operand::Memory(memory) => {
            memory.base.is_some_and(|register| register.index >= 8)
                || memory.index.is_some_and(|register| register.index >= 8)
        }
        _ => false,
    })
}

/// What a memory operand costs beyond the ModRM byte: a SIB byte when an index or a stack base
/// needs one, and a displacement of none, one byte or four.
fn memory_tail(memory: &Memory) -> usize {
    if memory.base.is_none() && memory.symbol.is_some() {
        // RIP-relative: the displacement is four bytes and the linker fills it in.
        return 4;
    }
    let mut bytes = 0;
    let stack_base = memory
        .base
        .is_some_and(|register| matches!(register.name, "rsp" | "r12"));
    if memory.index.is_some() || stack_base {
        bytes += 1;
    }
    let needs_a_byte = memory
        .base
        .is_some_and(|register| matches!(register.name, "rbp" | "r13"));
    let displacement = if memory.displacement == 0 && !needs_a_byte {
        0
    } else if (-128..=127).contains(&memory.displacement) {
        1
    } else {
        4
    };
    bytes + displacement
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_parses_into_an_instruction() {
        let assembly = parse("    push rbp\n    mov rbp, rsp\n").expect("it parses");
        assert_eq!(assembly.items.len(), 2);
    }
}
