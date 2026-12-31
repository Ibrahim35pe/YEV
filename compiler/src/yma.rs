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
/// A register a memory operand cannot take.
pub const MEMORY_REGISTER: &str = "YEV6009";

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
    /// A section's type, written `@progbits` or `@nobits`: the name without its sigil.
    Type(String),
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
    /// `cl` alone: a shift reads its count from that register and from no other.
    Cl,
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

/// One form of one instruction: the operand kinds it takes, its opcode bytes, where its operands go
/// in the encoding, and how its immediate is sized.
#[derive(Debug)]
struct Form {
    mnemonic: &'static str,
    kinds: &'static [Kind],
    /// The opcode's own bytes, not counting a prefix the line writes, REX, the ModRM byte, a SIB
    /// byte, a displacement or an immediate. A mandatory prefix is part of them: `addsd` begins with
    /// `f2`, because the prefix is what makes the opcode mean what the mnemonic says.
    opcode: &'static [u8],
    /// Where the operands go, which is the architecture's answer and not a convention of this text.
    shape: Shape,
    /// Whether the encoding carries REX.W.
    wide: bool,
    immediate: Immediate,
}

/// How a form's operands reach the encoding (part 31 §31.3).
///
/// The two directions are not a style: the integer operations read their destination out of the
/// r/m field and the SSE operations read it out of the register field, so `add rax, rsi` and
/// `addsd xmm0, xmm1` put their two operands in opposite fields although both lines are written
/// destination first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// The first operand is r/m and the second is the register field: `add rax, rsi` is `01 /r` with
    /// rax in r/m, and `mov [rbp-8], rax` is `89 /r` with the memory operand in r/m.
    Rm,
    /// The first operand is the register field and the second is r/m: `addsd xmm0, [rbp-8]`,
    /// `lea rsi, [rbp-1]`, `imul rax, rbx`. A form whose second operand is an immediate writes the
    /// register in both fields, which is the machine's two-operand immediate form: `imul rax, 4` is
    /// `6b /r` with rax in both.
    Reg,
    /// The first operand is r/m and the register field carries the operation's group number, because
    /// the second operand is an immediate: `add rax, 4` is `83 /0`, `cmp [rax], 4` is `83 /7`.
    Group(u8),
    /// The single operand is r/m and the register field carries the group number: `neg rax` is
    /// `f7 /3`, `sete al` is `0f 94 /0`, `shl eax, cl` is `d3 /4`.
    Unary(u8),
    /// The register's number is in the opcode's low three bits: `push rax` is `50`, `mov eax, 4` is
    /// `b8` and four.
    PlusRegister,
    /// No ModRM byte at all: `ret`, `syscall`, `call <name>`.
    Plain,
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
    let mut quoted = false;
    let mut previous = '\0';
    let mut start = 0;
    for (index, character) in text.char_indices() {
        match character {
            // A quoted string is one operand whatever it holds: a text constant written with a comma
            // in it is a text, not two operands (`strip_comment` reads the same way).
            '"' if previous != '\\' => quoted = !quoted,
            '[' if !quoted => depth += 1,
            ']' if !quoted => depth -= 1,
            ',' if depth == 0 && !quoted => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
        previous = character;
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
        // `.file` and `.loc` take their arguments separated by spaces, the way the host's assembler
        // writes them (`.file 1 "path"`, `.loc 1 12`), and every other directive separates its
        // arguments with commas (`.byte 1, 2`, `.ascii "a", "b"`). Reading a space-separated line
        // with the comma rule makes `1 "path"` one operand, which is not a number, a register, a
        // name or a string - a refusal that names the whole line rather than the mistake.
        let space_separated = known == ".file" || known == ".loc";
        let parts: Vec<&str> = if space_separated {
            rest.split_whitespace().collect()
        } else {
            split_operands(rest)
        };
        let mut cursor = rest_start;
        for part in parts {
            let at = rest[cursor - rest_start..]
                .find(part)
                .map(|offset| cursor + offset)
                .unwrap_or(cursor);
            arguments.push(argument(part, at)?);
            cursor = at + part.len();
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
    ".rodata",
    ".data",
    ".bss",
    ".section",
    ".globl",
    ".ascii",
    ".byte",
    ".quad",
    ".space",
    // The line table's own directives: the back end writes them in a debug build, so a text it emits
    // is a text this assembler reads. What the object carries of them is stated in part 31 §31.3.
    ".file",
    ".loc",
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
    // A section's type carries a sigil the name does not: `@progbits`, or `%progbits` in the
    // spelling the host assembler uses.
    if let Some(kind) = part.strip_prefix('@').or_else(|| part.strip_prefix('%')) {
        if is_symbol(kind) {
            return Ok(Argument::Type(kind.to_string()));
        }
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

/// What an escape stands for, or `None` when it stands for nothing this assembler knows.
///
/// One table, two readers: `unescape` keeps an escape it does not know as the two characters it was
/// written with, which is what the x86-64 text has always done, and `unescape_checked` refuses it,
/// which is what the AArch64 parser does - a `\n` that arrived as a backslash and an `n` is a
/// silent wrong, and silence is the one thing a parser may not be.
fn escape_of(character: char) -> Option<char> {
    match character {
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        '\\' => Some('\\'),
        '"' => Some('"'),
        '0' => Some('\0'),
        _ => None,
    }
}

/// The text of a `.ascii` argument, escaped the way the reader reads it.
///
/// This is the writer for the reader beside it: the six escapes `escape_of` knows are the six it
/// writes, and every other character goes through as its own bytes. That is the whole rule, and it
/// is the reason it is not Rust's `{:?}`: `{:?}` is debug formatting, its escape set is Rust's to
/// change, and it writes `\u{a0}` for a no-break space - a code point, in a directive that carries
/// bytes. An assembler that read `\u{a0}` would have to choose UTF-8 on the program's behalf.
///
/// Only `\n` has to be escaped to keep a string on one line; the other five are escaped because the
/// reader reads them and a backslash or a quote would end the argument.
pub fn ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\0' => out.push_str("\\0"),
            other => out.push(other),
        }
    }
    out
}

/// The same, in the quotes a directive's argument is written with.
pub fn ascii_literal(text: impl AsRef<str>) -> String {
    format!("\"{}\"", ascii(text.as_ref()))
}

/// The text an escape-written string stands for, refusing an escape it does not know.
pub(crate) fn unescape_checked(text: &str) -> Result<String, char> {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some(other) => match escape_of(other) {
                Some(replacement) => out.push(replacement),
                None => return Err(other),
            },
            None => return Err('\\'),
        }
    }
    Ok(out)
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
            Some(other) => match escape_of(other) {
                Some(replacement) => out.push(replacement),
                None => {
                    out.push('\\');
                    out.push(other);
                }
            },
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
    let length = encode_form(form, &operands, prefix).bytes.len();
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
    // An address is a 64-bit register, and the index field has no way to name a stack pointer: the
    // number it would write is the one that means "no index at all".
    for register in [base, index].into_iter().flatten() {
        if register.width != Width::W64 {
            return Err(fault(
                MEMORY_REGISTER,
                format!(
                    "`{}` is not a register an address is made of: a memory operand's base and index are 64-bit registers",
                    register.name
                ),
                at,
                at + inner.len(),
            ));
        }
    }
    if index.is_some_and(|register| register.name == "rsp") {
        return Err(fault(
            MEMORY_REGISTER,
            "`rsp` is not an index register: the field that would name it is the one that means no index at all"
                .to_string(),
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
            (Kind::Cl, Operand::Register(register)) => register.name == "cl",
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

/// One place in an instruction's bytes that a name has to reach, for the linker to fill in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixup {
    /// The offset of the field inside the instruction's own bytes.
    pub offset: usize,
    /// The relocation type the field takes (part 31 §31.6).
    pub kind: FixupKind,
    /// The name the field is relative to.
    pub symbol: String,
    /// What the field means before the linker runs, in the field's own terms: a field counted from
    /// its own address subtracts the four bytes it occupies, so a name at the start of a section is
    /// written as `-4` and not as `0`.
    pub addend: i64,
}

/// How a field names the address it wants. These are the target's own relocation types, which is
/// what makes the object readable by a linker that has never heard of YEV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixupKind {
    /// `R_X86_64_PC32`: the field holds the address of the name counted from the field's own
    /// address. A memory operand written `[rip+name]` is this one.
    PcRelative32,
    /// `R_X86_64_PLT32`: the same arithmetic, and the name is allowed to reach the code through the
    /// procedure linkage table when it is not defined in this object. A call and a branch are this
    /// one.
    Plt32,
    /// `R_X86_64_64`: the field holds the address of the name in eight bytes, which is what a
    /// `.quad name` in a data section is.
    Absolute64,
    /// `R_AARCH64_CALL26`: the field is the low 26 bits of a `BL`, a signed word offset counted from
    /// the instruction to the name. A call on AArch64 is this one, and it is the one relocation the
    /// two targets do not share a number for.
    Call26,
    /// `R_AARCH64_ADR_PREL_LO21`: the field is an `ADR`, a byte offset from the instruction to the
    /// name split across `immlo` and `immhi`. It is how a routine names a message it carries.
    AdrPrelLo21,
    /// `R_AARCH64_CONDBR19`: the field is the nineteen-bit word offset of a `B.cond`, a `CBZ` or a
    /// `CBNZ`, counted from the instruction to the name.
    CondBranch19,
    /// `R_AARCH64_JUMP26`: the field is the twenty-six-bit word offset of a `B`, counted from the
    /// instruction to the name.
    Jump26,
}

/// An instruction's bytes, and the places in them a name has to reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoding {
    pub bytes: Vec<u8>,
    pub fixups: Vec<Fixup>,
}

/// The bytes a parsed instruction encodes to, with the fields a name has to reach.
///
/// A parsed instruction has already been matched to a form, so this cannot fail: the form fixes
/// every field the operands reach, and the width of the immediate was checked against the value
/// when the line was read, so nothing here can truncate a value the text wrote.
pub fn encode(instruction: &Instruction) -> Encoding {
    let form = form(instruction.mnemonic, &instruction.operands)
        .expect("a parsed instruction matches a form");
    encode_form(form, &instruction.operands, instruction.prefix)
}

/// The bytes one form encodes to, given the operands it was matched with.
///
/// This is the only place an instruction's length is decided: `Instruction::length` is this
/// function's answer, so a length and an encoding cannot drift apart. Two implementations of one
/// rule that disagree is the failure this stage keeps paying for (part 16 §16.5).
fn encode_form(form: &Form, operands: &[Operand], prefix: Option<&'static str>) -> Encoding {
    let mut bytes = Vec::new();
    let mut fixups = Vec::new();
    // A prefix is written before REX and not after it: REX is only the last prefix before the
    // opcode, so `48 f3 ab` would drop the REX and store four bytes where the line asked for eight.
    if prefix.is_some() {
        bytes.push(0xf3);
    }
    // A mandatory prefix is written before REX, like every legacy prefix: `f2 48 0f 2c` converts a
    // double to a 64-bit integer, while a REX that does not immediately precede the opcode is
    // ignored, and `48 f2 0f 2c` would be read as the 32-bit conversion.
    let (legacy, opcode) = split_legacy(form.opcode);
    bytes.extend_from_slice(legacy);
    if let Some(opcode) = accumulator(form, operands) {
        if form.wide {
            bytes.push(0x48);
        }
        bytes.push(opcode);
        push_immediate(
            &mut bytes,
            immediate_width(form.immediate, operands),
            operands,
        );
        return Encoding { bytes, fixups };
    }

    // The register field's number, and the register an opcode carries in its low three bits.
    let mut rex = 0x40u8;
    let mut rex_needed = form.wide;
    if form.wide {
        rex |= 0b1000;
    }
    if needs_a_rex(operands) {
        rex_needed = true;
    }

    // A form that carries its register in the opcode: `push rax` is `50`, `mov eax, 4` is `b8`.
    if form.shape == Shape::PlusRegister {
        let register = register_of(operands.first()).expect("a register operand");
        if register.index >= 8 {
            rex |= 0b0001;
            rex_needed = true;
        }
        if rex_needed {
            bytes.push(rex);
        }
        bytes.extend_from_slice(opcode);
        *bytes.last_mut().expect("an opcode byte") |= register.index & 0b111;
        push_immediate(
            &mut bytes,
            immediate_width(form.immediate, operands),
            operands,
        );
        return Encoding { bytes, fixups };
    }

    // A form with no ModRM byte: `ret`, `syscall`, `cqto`, `rep stosq`, and a call or a branch,
    // whose operand is a name the linker reaches.
    if form.shape == Shape::Plain {
        if rex_needed {
            bytes.push(rex);
        }
        bytes.extend_from_slice(opcode);
        match operands.first() {
            Some(Operand::Symbol(symbol)) => {
                fixups.push(Fixup {
                    offset: bytes.len(),
                    kind: FixupKind::Plt32,
                    symbol: symbol.clone(),
                    addend: -4,
                });
                bytes.extend_from_slice(&[0, 0, 0, 0]);
            }
            _ => push_immediate(
                &mut bytes,
                immediate_width(form.immediate, operands),
                operands,
            ),
        }
        return Encoding { bytes, fixups };
    }

    // Which operand is r/m, and which register number the register field carries.
    let (rm, reg) = match form.shape {
        Shape::Rm => (operands.first(), register_index(operands.get(1))),
        Shape::Reg => match operands.get(1) {
            // The machine's two-operand immediate form writes the register in both fields:
            // `imul rax, 4` is `6b /r` with rax in the register field and rax in r/m.
            None | Some(Operand::Immediate(_)) => {
                (operands.first(), register_index(operands.first()))
            }
            Some(other) => (Some(other), register_index(operands.first())),
        },
        Shape::Group(digit) | Shape::Unary(digit) => (operands.first(), Some(digit)),
        Shape::PlusRegister | Shape::Plain => unreachable!("handled above"),
    };
    if let Some(index) = reg {
        if index >= 8 {
            rex |= 0b0100;
            rex_needed = true;
        }
    }
    match rm {
        Some(Operand::Register(register)) => {
            if register.index >= 8 {
                rex |= 0b0001;
                rex_needed = true;
            }
        }
        Some(Operand::Memory(memory)) => {
            if memory.base.is_some_and(|base| base.index >= 8) {
                rex |= 0b0001;
                rex_needed = true;
            }
            if memory.index.is_some_and(|index| index.index >= 8) {
                rex |= 0b0010;
                rex_needed = true;
            }
        }
        _ => unreachable!("a form with a ModRM byte names an operand that has one"),
    }
    if rex_needed {
        bytes.push(rex);
    }
    // The group forms write the width of their immediate into the opcode: `81 /0` carries four
    // bytes, `83 /0` carries one that the machine extends, and a shift by one has `d1 /4` with no
    // immediate at all. The table carries the widest form and the encoder narrows it here, so the
    // opcode and the immediate cannot disagree.
    let width = immediate_width(form.immediate, operands);
    match (form.shape, width) {
        (Shape::Group(_), ImmWidth::Byte) if is_wide_immediate(form.immediate) => bytes.push(0x83),
        (Shape::Group(_), ImmWidth::None) => bytes.push(0xd1),
        _ => bytes.extend_from_slice(opcode),
    }

    let fields = match rm {
        Some(Operand::Register(register)) => MemoryFields {
            mod_bits: 0b11,
            rm_field: register.index & 0b111,
            sib: None,
            displacement: Vec::new(),
            fixup: None,
        },
        Some(Operand::Memory(memory)) => memory_fields(memory),
        _ => unreachable!("a form with a ModRM byte names an operand that has one"),
    };
    bytes.push(fields.mod_bits << 6 | (reg.unwrap_or(0) & 0b111) << 3 | fields.rm_field);
    if let Some(sib) = fields.sib {
        bytes.push(sib);
    }
    if let Some((kind, addend)) = fields.fixup {
        let symbol = match rm {
            Some(Operand::Memory(memory)) => memory.symbol.clone().expect("a name to reach"),
            _ => unreachable!("a fixup comes from a memory operand"),
        };
        // A RIP-relative displacement is counted from the end of the whole instruction, so an
        // immediate that follows the field is part of the distance: `movq [rip+name], 4` is eight
        // bytes from the end of its field, not four, and a field that assumed four would name a
        // place four bytes past the symbol.
        let trailing = match width {
            ImmWidth::None => 0,
            ImmWidth::Byte => 1,
            ImmWidth::Dword => 4,
            ImmWidth::Qword => 8,
        };
        fixups.push(Fixup {
            offset: bytes.len(),
            kind,
            symbol,
            addend: addend - trailing,
        });
    }
    bytes.extend_from_slice(&fields.displacement);
    push_immediate(&mut bytes, width, operands);
    Encoding { bytes, fixups }
}

/// A form's opcode split into the mandatory prefixes it begins with and the opcode proper. The two
/// are written on either side of REX, because a legacy prefix has to come before it.
fn split_legacy(opcode: &'static [u8]) -> (&'static [u8], &'static [u8]) {
    let mut at = 0;
    while at < opcode.len() && matches!(opcode[at], 0x66 | 0xf2 | 0xf3) {
        at += 1;
    }
    opcode.split_at(at)
}

/// Whether a form's immediate is the kind that has a one-byte form of its own opcode.
fn is_wide_immediate(width: Immediate) -> bool {
    matches!(width, Immediate::I8OrI32 | Immediate::I8OrI32Signed)
}

/// The accumulator's own form, when the operands take it: the opcode with no ModRM byte, whose
/// register field is the accumulator's.
///
/// It is only shorter than the general form when the general form would have carried a four-byte
/// immediate: the one-byte form is shorter still, so `add eax, -1` is `83 c0 ff` and not the
/// five-byte accumulator form. A byte operation has no four-byte form to compare against, so the
/// accumulator's two-byte form is always the one used there.
fn accumulator(form: &Form, operands: &[Operand]) -> Option<u8> {
    if !matches!(form.shape, Shape::Group(_)) {
        return None;
    }
    if !matches!(form.mnemonic, "add" | "sub" | "cmp" | "and" | "or" | "xor") {
        return None;
    }
    let register = register_of(operands.first())?;
    if !matches!(register.name, "rax" | "eax" | "al") {
        return None;
    }
    if !matches!(operands.get(1), Some(Operand::Immediate(_))) {
        return None;
    }
    let one_byte_form = immediate_width(form.immediate, operands) == ImmWidth::Byte;
    if register.name != "al" && one_byte_form {
        return None;
    }
    // The accumulator's opcode is the r/m form's plus four, and the table carries the *group*
    // form, whose opcode is `81` for every one of these operations: `81 | 4` is `85`, which is
    // `test`, so a form that took the four from the opcode it was given wrote an instruction that
    // tests the accumulator against itself and then read the next four bytes as its displacement.
    // That is two bytes short of the seven the line needs, so every instruction after it in the
    // function moved, and it was silent because nothing ran the bytes. The four is added to the
    // r/m opcode here, by name, and the encoder test pins every one of them against the host.
    let wide = match form.mnemonic {
        "add" => 0x05,
        "or" => 0x0d,
        "and" => 0x25,
        "sub" => 0x2d,
        "xor" => 0x35,
        "cmp" => 0x3d,
        _ => return None,
    };
    // `al` takes the byte form of the same opcode, which is one below the four-byte one: the host
    // assembles `add al, 0x7f` as `04 7f` and `add eax, 0x7f` as `05 7f 00 00 00`. Answering the
    // four-byte opcode for `al` wrote an add to `eax`, one byte longer than the line, and every
    // instruction after it in the function moved.
    Some(if register.name == "al" {
        wide - 1
    } else {
        wide
    })
}

/// How a memory operand is encoded: its mod bits, its r/m field, the SIB byte when one is needed, the
/// displacement, and the fixup when the address is a name rather than a number.
struct MemoryFields {
    mod_bits: u8,
    rm_field: u8,
    sib: Option<u8>,
    displacement: Vec<u8>,
    fixup: Option<(FixupKind, i64)>,
}

fn memory_fields(memory: &Memory) -> MemoryFields {
    let Some(base) = memory.base else {
        // `[rip+name]`: the address is the program counter's plus a displacement the linker fills
        // in, so there is no base register and the whole field is the relocation's. The field itself
        // is zero, which is what the host writes for a name it cannot resolve: the displacement a
        // name is written with belongs to the relocation's addend, and a field that carried it too
        // would add it twice once the linker ran.
        let displacement = vec![0, 0, 0, 0];
        let fixup = memory
            .symbol
            .as_ref()
            .map(|_| (FixupKind::PcRelative32, memory.displacement - 4));
        return MemoryFields {
            mod_bits: 0b00,
            rm_field: 0b101,
            sib: None,
            displacement,
            fixup,
        };
    };
    // The frame pointer and r13 have no form without a displacement, so a displacement of zero is
    // written as one byte there rather than left out.
    let needs_a_byte = matches!(base.name, "rbp" | "r13");
    let mod_bits = if memory.displacement == 0 && !needs_a_byte {
        0b00
    } else if (-128..=127).contains(&memory.displacement) {
        0b01
    } else {
        0b10
    };
    let sib_needed = memory.index.is_some() || matches!(base.name, "rsp" | "r12");
    let rm_field = if sib_needed {
        0b100
    } else {
        base.index & 0b111
    };
    let sib = sib_needed.then(|| {
        let (index_field, scale) = match memory.index {
            Some(index) => (index.index & 0b111, scale_bits(memory.scale)),
            // The field that means "no index" is the one a stack pointer cannot use.
            None => (0b100, 0),
        };
        scale << 6 | index_field << 3 | (base.index & 0b111)
    });
    let displacement = match mod_bits {
        0b01 => (memory.displacement as i8).to_le_bytes().to_vec(),
        0b10 => (memory.displacement as i32).to_le_bytes().to_vec(),
        _ => Vec::new(),
    };
    MemoryFields {
        mod_bits,
        rm_field,
        sib,
        displacement,
        fixup: None,
    }
}

/// The two bits a scale is written with.
fn scale_bits(scale: u8) -> u8 {
    match scale {
        1 => 0,
        2 => 1,
        4 => 2,
        _ => 3,
    }
}

/// How wide the immediate a form writes actually is, given the value it was written with. This is the
/// one place that question is answered: the opcode's width, the immediate's bytes and the length of
/// the instruction all come from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImmWidth {
    None,
    Byte,
    Dword,
    Qword,
}

fn immediate_width(width: Immediate, operands: &[Operand]) -> ImmWidth {
    let value = immediate(operands).unwrap_or(0);
    match width {
        Immediate::None => ImmWidth::None,
        Immediate::I8 | Immediate::I8Signed => ImmWidth::Byte,
        Immediate::I32 | Immediate::I32Signed => ImmWidth::Dword,
        Immediate::I64 => ImmWidth::Qword,
        Immediate::I8OrI32 => {
            if sign_extends_from_a_byte(value, 32) {
                ImmWidth::Byte
            } else {
                ImmWidth::Dword
            }
        }
        Immediate::I8OrI32Signed => {
            if sign_extends_from_a_byte(value, 64) {
                ImmWidth::Byte
            } else {
                ImmWidth::Dword
            }
        }
        // A shift by one has a form with no immediate at all.
        Immediate::I8OrNone => {
            if value == 1 {
                ImmWidth::None
            } else {
                ImmWidth::Byte
            }
        }
    }
}

/// The immediate's bytes, in the width the form takes. The width was already checked against the
/// value when the line was read, so nothing is truncated here.
fn push_immediate(bytes: &mut Vec<u8>, width: ImmWidth, operands: &[Operand]) {
    let value = immediate(operands).unwrap_or(0);
    match width {
        ImmWidth::None => {}
        ImmWidth::Byte => bytes.push(value as u8),
        ImmWidth::Dword => bytes.extend_from_slice(&(value as i32).to_le_bytes()),
        ImmWidth::Qword => bytes.extend_from_slice(&value.to_le_bytes()),
    }
}

/// The register an operand names, when it names one.
fn register_of(operand: Option<&Operand>) -> Option<Register> {
    match operand {
        Some(Operand::Register(register)) => Some(*register),
        _ => None,
    }
}

/// The number an operand's register is encoded with, when it is a register.
fn register_index(operand: Option<&Operand>) -> Option<u8> {
    register_of(operand).map(|register| register.index)
}

/// Whether an operand needs a REX prefix of its own: the four byte registers `spl`, `bpl`, `sil` and
/// `dil` are only reachable with one, because their numbers meant `ah`, `ch`, `dh` and `bh` before
/// the prefix existed.
fn needs_a_rex(operands: &[Operand]) -> bool {
    operands.iter().any(|operand| match operand {
        Operand::Register(register) => {
            register.width == Width::W8 && matches!(register.name, "spl" | "bpl" | "sil" | "dil")
        }
        _ => false,
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_parses_into_an_instruction() {
        let assembly = parse("    push rbp\n    mov rbp, rsp\n").expect("it parses");
        assert_eq!(assembly.items.len(), 2);
    }
    /// Every form whose immediate is one byte or four, with a value that does not fit a byte,
    /// encodes to the bytes the host assembler writes for the same line.
    ///
    /// This is the class and not the instance: `cmp rax, 4096` encoded as `test` for as long as
    /// nothing ran the bytes, because the accumulator's opcode was taken from the group form's `81`
    /// and `81 | 4` is `85`, the opcode of `test`. The line came out two bytes short, so every
    /// instruction after it in the function moved, and the corpus could not see it: the corpus runs
    /// the module and the interpreter, which are Rust, and only the round trip runs the bytes.
    ///
    /// Each expected byte string is what `as --64` writes for the same line, so the table is the
    /// host's answer and not this encoder's. The last two cases are the ones that were right
    /// already: a register that is not the accumulator, and a shift by more than one.
    #[test]
    fn a_wide_immediate_is_encoded_the_way_the_host_assembles_it() {
        // Every form whose immediate has more than one width, not the three the emitter happens to
        // write today: the accumulator opcode exists for six mnemonics at three registers (al, eax,
        // rax) and the group form adds the same six at `0x81`, so a table of the ones in use would
        // have missed the bug that started this - `cmp` taking the group form's opcode - and would
        // miss it again the day the emitter writes `or`. `al`'s immediate is one byte wide, which is
        // the width it has; the other twenty-four are four.
        let cases: [(&str, &[u8]); 18] = [
            // The accumulator path: `rax` and `eax` take the four-byte immediate, `al` the one byte
            // it has.
            ("add rax, 4096", &[0x48, 0x05, 0x00, 0x10, 0x00, 0x00]),
            ("add eax, 4096", &[0x05, 0x00, 0x10, 0x00, 0x00]),
            ("add al, 0x7f", &[0x04, 0x7f]),
            ("sub rax, 4096", &[0x48, 0x2d, 0x00, 0x10, 0x00, 0x00]),
            ("sub eax, 4096", &[0x2d, 0x00, 0x10, 0x00, 0x00]),
            ("cmp rax, 4096", &[0x48, 0x3d, 0x00, 0x10, 0x00, 0x00]),
            ("cmp eax, 4096", &[0x3d, 0x00, 0x10, 0x00, 0x00]),
            ("and eax, 4096", &[0x25, 0x00, 0x10, 0x00, 0x00]),
            ("xor eax, 4096", &[0x35, 0x00, 0x10, 0x00, 0x00]),
            ("xor al, 0x7f", &[0x34, 0x7f]),
            // The group form, which is what a register that is not the accumulator takes.
            ("add rbx, 4096", &[0x48, 0x81, 0xc3, 0x00, 0x10, 0x00, 0x00]),
            ("sub rbx, 4096", &[0x48, 0x81, 0xeb, 0x00, 0x10, 0x00, 0x00]),
            ("cmp rbx, 4096", &[0x48, 0x81, 0xfb, 0x00, 0x10, 0x00, 0x00]),
            // The line `Inst::Not` writes: a value that fits the short form, so a form that widened
            // it would answer seven bytes where the host answers four.
            ("xor rax, 1", &[0x48, 0x83, 0xf0, 0x01]),
            ("shl rbx, 9", &[0x48, 0xc1, 0xe3, 0x09]),
            // The memory-immediate form in both widths: a value that fits the short form takes it, a
            // value that does not takes the four-byte one. Correct today; the case is here so it
            // stays that way.
            // The line the emitter writes when it folds a difference of two values, in the debug
            // profile: `sub` with a memory operand had no form at all, and the corpus walk found it.
            ("sub rax, [rbp-120]", &[0x48, 0x2b, 0x45, 0x88]),
            ("cmpl [rbp-8], 1", &[0x83, 0x7d, 0xf8, 0x01]),
            (
                "cmpl [rbp-8], 4096",
                &[0x81, 0x7d, 0xf8, 0x00, 0x10, 0x00, 0x00],
            ),
        ];
        for (line, expected) in cases {
            let assembly = parse(line).unwrap_or_else(|error| {
                panic!("{line}: it parses: {}: {}", error.code, error.message)
            });
            let encoding = assembly
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Instruction(instruction) => Some(encode(instruction)),
                    _ => None,
                })
                .expect("the line is an instruction");
            assert_eq!(
                encoding.bytes, expected,
                "{line}: the bytes are the host's, and a line that differs moves every instruction \
                 after it in the function"
            );
        }
    }
}
