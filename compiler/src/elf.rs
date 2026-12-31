//! The ELF64 relocatable object: what the assembler writes, and what a system linker reads.
//!
//! Part 31 §31.6 fixes the format for `x86_64-unknown-linux-gnu`: ELF according to the target ABI,
//! which means the file has to be readable by a linker that has never heard of YEV. An object only
//! this assembler could read would pass a test of its own and fail the phase, so every field here is
//! one the platform defines rather than one this file invents:
//!
//! - the sections the back end writes (`.text`, `.rodata`, `.data`, `.bss`, and the `.text.*` a
//!   profile adds), each with the flags and the type its contents need;
//! - a symbol table in the platform's order, local symbols before global ones, with a section symbol
//!   for every section, because a reference to a local label is a reference to a place in a section;
//! - one relocation section per section that has relocations, holding the target's own relocation
//!   types (`R_X86_64_PC32`, `R_X86_64_PLT32`, `R_X86_64_64`) and the addend each field carries;
//! - the two string tables, one for the symbol names and one for the section names;
//! - `.eh_frame`, so the frames the emitter describes are the frames a debugger or a profiler walks.
//!
//! The writer is deliberately not clever. It lays the sections out in one order, writes them, and
//! writes the headers that describe them; nothing is merged, reordered or dropped.

use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;
use crate::target::Machine;
use crate::yma::{self, Argument, Assembly, Directive, FixupKind, Item, Register};

/// The version of the object format this assembler writes and this linker reads.
///
/// It is the format's version, not the compiler's: it changes when the layout of the object changes,
/// and not when the language or the back end changes.
pub const OBJECT_VERSION: u32 = 1;

/// A label written twice in one section.
pub const DUPLICATE_LABEL: &str = "YEV6007";
/// Bytes written into a section that holds none.
pub const DATA_IN_BSS: &str = "YEV6008";
/// A directive given an argument of a kind it does not take.
pub const ARGUMENT_KIND: &str = "YEV6010";
/// A section whose flags or type this assembler does not know.
pub const SECTION_FLAGS: &str = "YEV6011";
/// A `.space` whose size is not a size.
pub const SPACE_SIZE: &str = "YEV6012";
/// A frame that has no name to describe, or a frame directive outside a frame.
pub const UNNAMED_FRAME: &str = "YEV6013";

// Every number below comes from a document, and each group names its own. They live here and
// nowhere else: the writer and the linker read one binding each, so a number that is wrong is wrong
// in one place and a correction is a correction rather than a search.

/// The System V ABI's x86-64 relocation table: 1 `R_X86_64_64`, 2 `R_X86_64_PC32`,
/// 4 `R_X86_64_PLT32`.
pub const R_X86_64_64: u32 = 1;
pub const R_X86_64_PC32: u32 = 2;
pub const R_X86_64_PLT32: u32 = 4;

/// The AArch64 ELF ABI's relocation table, as `include/elf/aarch64.h` in binutils and
/// `arch/arm64/include/asm/elf.h` in the kernel list it: 273 `LD_PREL_LO19`, 274 `ADR_PREL_LO21`,
/// 275 `ADR_PREL_PG_HI21` (the page-relative `ADRP` form, different arithmetic), 277
/// `ADD_ABS_LO12_NC`, 283 `CALL26`. Not the ARM ARM: that is instruction encodings, this is
/// relocation numbers, and they are two documents.
pub const R_AARCH64_ADR_PREL_LO21: u32 = 274;
pub const R_AARCH64_CALL26: u32 = 283;
/// `R_AARCH64_CONDBR19`, for a `B.cond`, a `CBZ` or a `CBNZ`: a signed word offset in the low
/// nineteen bits.
pub const R_AARCH64_CONDBR19: u32 = 280;
/// `R_AARCH64_JUMP26`, for a `B`: a signed word offset in the low twenty-six bits.
pub const R_AARCH64_JUMP26: u32 = 282;

/// The ELF specification's file types and its section header table.
pub const ET_REL: u16 = 1;

/// The section types and the flags.
pub const SHF_WRITE: u64 = 0x1;
pub const SHF_ALLOC: u64 = 0x2;
pub const SHF_EXECINSTR: u64 = 0x4;

pub const SHT_PROGBITS: u32 = 1;
pub const SHT_SYMTAB: u32 = 2;
pub const SHT_NOTE: u32 = 7;
pub const SHT_STRTAB: u32 = 3;
pub const SHT_RELA: u32 = 4;
pub const SHT_NOBITS: u32 = 8;

const STB_LOCAL: u8 = 0;
const STB_GLOBAL: u8 = 1;
const STT_NOTYPE: u8 = 0;
const STT_SECTION: u8 = 3;

/// Assemble a parsed YMA file into an ELF64 relocatable object.
pub fn object(assembly: &Assembly) -> Result<Vec<u8>, Diagnostic> {
    object_for(Machine::X86_64, assembly)
}

/// The same, for a named machine: the number the ELF header carries, and nothing else, changes.
pub fn object_for(machine: Machine, assembly: &Assembly) -> Result<Vec<u8>, Diagnostic> {
    let mut builder = Builder::new();
    builder.machine = machine;
    builder.run(assembly)?;
    Ok(builder.finish())
}

/// The same, with the `.L` labels kept in the symbol table.
///
/// This is `as -L`'s choice and not the default, because a local label is not a name anything
/// outside the object may use: it is a place inside a section. The build asks for them because the
/// debug file names a function by where its text ends - `.L{name}_end` - and a build that dropped
/// them would have no way to say where a function's last instruction is. The labels are local
/// symbols, so they still do not reach a relocation.
pub fn object_keeping_locals(assembly: &Assembly) -> Result<Vec<u8>, Diagnostic> {
    let mut builder = Builder::new();
    builder.keep_locals = true;
    builder.run(assembly)?;
    Ok(builder.finish())
}

/// One symbol read back out of an object: the name it carries, the section it is defined in, and
/// the value it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadSymbol {
    /// The name, from the string table the symbol table names.
    pub name: String,
    /// The section the symbol is defined in, as the table's index.
    pub section: u16,
    /// The value: an offset in that section for a defined symbol.
    pub value: u64,
}

/// The symbols an ELF64 object carries, read back from its bytes.
///
/// The writer above puts the table in the file, and this reads it, so a caller that needs to know
/// where a label landed asks the object rather than the text that produced it. The format is the
/// platform's and the fields are read at the offsets the ABI gives them; a file that is not an
/// ELF64 little-endian object with a symbol table is refused with the reason rather than read as
/// though it were.
pub fn symbols(bytes: &[u8]) -> Result<Vec<ReadSymbol>, String> {
    const HEADER: usize = 64;
    const SECTION: usize = 64;
    const SYMBOL: usize = 24;
    if bytes.len() < HEADER || &bytes[..4] != b"\x7fELF" {
        return Err("the file is not an ELF object".to_string());
    }
    if bytes[4] != 2 || bytes[5] != 1 {
        return Err("the object is not ELF64 little-endian".to_string());
    }
    let word = |at: usize| -> Result<u64, String> {
        let field = bytes
            .get(at..at + 8)
            .ok_or_else(|| format!("the object ends before the field at {at:#x}"))?;
        Ok(u64::from_le_bytes(field.try_into().expect("eight bytes")))
    };
    let half = |at: usize| -> Result<u16, String> {
        let field = bytes
            .get(at..at + 2)
            .ok_or_else(|| format!("the object ends before the field at {at:#x}"))?;
        Ok(u16::from_le_bytes(field.try_into().expect("two bytes")))
    };
    let quarter = |at: usize| -> Result<u32, String> {
        let field = bytes
            .get(at..at + 4)
            .ok_or_else(|| format!("the object ends before the field at {at:#x}"))?;
        Ok(u32::from_le_bytes(field.try_into().expect("four bytes")))
    };
    let sections_at = word(0x28)? as usize;
    let section_size = half(0x3a)? as usize;
    let section_count = half(0x3c)? as usize;
    if section_size != SECTION {
        return Err(format!(
            "a section header is {section_size} bytes, and the ABI's is {SECTION}"
        ));
    }
    let section = |index: usize| -> Result<usize, String> { Ok(sections_at + index * SECTION) };
    let mut table = None;
    for index in 0..section_count {
        let at = section(index)?;
        if quarter(at + 4)? == 2 {
            table = Some(at);
            break;
        }
    }
    let table = table.ok_or_else(|| "the object carries no symbol table".to_string())?;
    let entries_at = word(table + 0x18)? as usize;
    let entries = word(table + 0x20)? as usize;
    let strings_at = section(quarter(table + 0x28)? as usize)?;
    let strings_begin = word(strings_at + 0x18)? as usize;
    let strings_end = strings_begin + word(strings_at + 0x20)? as usize;
    let strings = bytes
        .get(strings_begin..strings_end)
        .ok_or_else(|| "the object ends before its string table".to_string())?;
    let mut symbols = Vec::new();
    for entry in 0..entries / SYMBOL {
        let at = entries_at + entry * SYMBOL;
        let name_at = quarter(at)? as usize;
        let name = match strings.get(name_at..) {
            Some(rest) => match rest.iter().position(|byte| *byte == 0) {
                Some(end) => String::from_utf8_lossy(&rest[..end]).to_string(),
                None => String::new(),
            },
            None => String::new(),
        };
        symbols.push(ReadSymbol {
            name,
            section: half(at + 6)?,
            value: word(at + 8)?,
        });
    }
    Ok(symbols)
}

/// Where a `.L` label landed: its name, the section it is in, and its offset in that section.
pub type PlacedLabel = (String, usize, u64);

/// The same object, and where every `.L` label landed while it was being written.
///
/// A `.L` name is local by the platform's convention and `as` drops it from the symbol table; this
/// writer drops it too, and reports the offset instead. That is the one pass that places the bytes
/// saying where the bytes went, so a caller that needs a place in the text - the debug file's `at`
/// lines - reads it here rather than counting instructions a second time and hoping the two counts
/// agree.
pub fn object_with_labels(assembly: &Assembly) -> Result<(Vec<u8>, Vec<PlacedLabel>), Diagnostic> {
    let mut builder = Builder::new();
    builder.run(assembly)?;
    let labels = builder.labels.clone();
    Ok((builder.finish(), labels))
}

/// One section of the object, before it is written.
struct Section {
    name: String,
    kind: u32,
    flags: u64,
    align: u64,
    data: Vec<u8>,
    /// The size of a section that occupies no bytes in the file.
    size: u64,
}

impl Section {
    fn progbits(name: &str, flags: u64, align: u64) -> Section {
        Section {
            name: name.to_string(),
            kind: SHT_PROGBITS,
            flags,
            align,
            data: Vec::new(),
            size: 0,
        }
    }

    fn nobits(name: &str, flags: u64, align: u64) -> Section {
        Section {
            name: name.to_string(),
            kind: SHT_NOBITS,
            flags,
            align,
            data: Vec::new(),
            size: 0,
        }
    }

    /// How many bytes the section holds, which is where the next thing written goes.
    fn at(&self) -> u64 {
        if self.kind == SHT_NOBITS {
            self.size
        } else {
            self.data.len() as u64
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        if self.kind == SHT_NOBITS {
            self.size += bytes.len() as u64;
        } else {
            self.data.extend_from_slice(bytes);
        }
    }

    fn reserve(&mut self, bytes: u64) {
        if self.kind == SHT_NOBITS {
            self.size += bytes;
        } else {
            self.data.resize(self.data.len() + bytes as usize, 0);
        }
    }

    fn size(&self) -> u64 {
        if self.kind == SHT_NOBITS {
            self.size
        } else {
            self.data.len() as u64
        }
    }
}

/// A name and where it points.
struct Symbol {
    name: String,
    /// `None` for a name this object exports and does not define.
    section: Option<usize>,
    value: u64,
    global: bool,
}

/// One relocation, before its section is written.
struct Relocation {
    section: usize,
    offset: u64,
    /// Where the instruction that carries it starts, which is how a numeric label is resolved.
    instruction: u64,
    symbol: String,
    kind: FixupKind,
    addend: i64,
}

/// A numeric label: `1:` may be written many times in one section, and `1f` and `1b` name the next
/// and the previous one. That is the label the back end writes for a target that lives for a few
/// instructions, so the object has to resolve it rather than carry it.
struct Numeric {
    number: String,
    section: usize,
    value: u64,
}

/// A frame the emitter described, from `.cfi_startproc` to `.cfi_endproc`.
struct Frame {
    symbol: String,
    start: u64,
    end: u64,
    /// The CFI instructions, and the location they are written at.
    instructions: Vec<u8>,
    location: u64,
    /// The frame address's offset, which `cfi_adjust_cfa_offset` moves and `cfi_def_cfa_offset`
    /// sets.
    cfa: u64,
}

struct Builder {
    machine: Machine,
    sections: Vec<Section>,
    symbols: Vec<Symbol>,
    numeric: Vec<Numeric>,
    relocations: Vec<Relocation>,
    frames: Vec<Frame>,
    /// The label defined at the current offset, for a frame that has to be named by the code it
    /// describes.
    last_label: Option<String>,
    /// Every `.L` label and where it landed: the section, the offset in it, and the name.
    labels: Vec<PlacedLabel>,
    /// Whether a `.L` name also becomes a symbol, as `as -L` makes it.
    keep_locals: bool,
    /// The files `.file` named, in the order it named them: DWARF's file numbers start at 1.
    files: Vec<String>,
    /// The file and line `.loc` last named, which the instructions after it belong to.
    current_file: Option<usize>,
    current_line: u32,
    /// One row per instruction a line was named for: the offset in its section, the section, the
    /// DWARF file number and the line.
    line_rows: Vec<(u64, usize, usize, u32)>,
    current: usize,
    open: Option<Frame>,
}

impl Builder {
    fn new() -> Builder {
        Builder {
            machine: Machine::X86_64,
            sections: vec![
                Section::progbits(".text", SHF_ALLOC | SHF_EXECINSTR, 16),
                Section::progbits(".rodata", SHF_ALLOC, 8),
                Section::progbits(".data", SHF_ALLOC | SHF_WRITE, 8),
                Section::nobits(".bss", SHF_ALLOC | SHF_WRITE, 16),
            ],
            symbols: Vec::new(),
            numeric: Vec::new(),
            relocations: Vec::new(),
            frames: Vec::new(),
            last_label: None,
            labels: Vec::new(),
            keep_locals: false,
            files: Vec::new(),
            current_file: None,
            current_line: 0,
            line_rows: Vec::new(),
            current: 0,
            open: None,
        }
    }

    fn run(&mut self, assembly: &Assembly) -> Result<(), Diagnostic> {
        for item in &assembly.items {
            match item {
                Item::Label { name, line } => self.label(name, *line)?,
                Item::Directive(directive) => self.directive(directive)?,
                Item::Instruction(instruction) => {
                    let encoded = match self.machine {
                        Machine::X86_64 => yma::encode(instruction),
                        Machine::AArch64 => crate::aarch64::encode(instruction)?,
                    };
                    let start = self.sections[self.current].at();
                    // An instruction a `.loc` named is a row of the line table: where it starts,
                    // which file and which line. An instruction before any `.loc` belongs to no
                    // line, and a row of line 0 would claim one that nobody wrote.
                    // Only `.text`'s instructions are rows: the line table describes the program's
                    // own code, and the runtime has a section of its own. A row for the runtime
                    // would end the sequence past the end of the code it describes.
                    if self.current == 0 {
                        if let Some(file) = self.current_file {
                            if self.current_line > 0 {
                                self.line_rows
                                    .push((start, self.current, file, self.current_line));
                            }
                        }
                    }
                    for fixup in &encoded.fixups {
                        self.relocations.push(Relocation {
                            section: self.current,
                            offset: start + fixup.offset as u64,
                            instruction: start,
                            symbol: fixup.symbol.clone(),
                            kind: fixup.kind,
                            addend: fixup.addend,
                        });
                    }
                    self.sections[self.current].write(&encoded.bytes);
                    self.last_label = None;
                }
            }
        }
        if self.open.is_some() {
            return Err(fault(
                UNNAMED_FRAME,
                "a frame is opened with `.cfi_startproc` and closed with `.cfi_endproc`, and this text ends with one open"
                    .to_string(),
                0,
            ));
        }
        Ok(())
    }

    fn label(&mut self, name: &str, line: usize) -> Result<(), Diagnostic> {
        let value = self.sections[self.current].at();
        let section = self.current;
        if name.chars().all(|character| character.is_ascii_digit()) {
            // A numeric label is defined as many times as it is written: that is what makes it a
            // label for a target a few instructions away rather than a name for one place.
            self.numeric.push(Numeric {
                number: name.to_string(),
                section,
                value,
            });
            self.last_label = Some(name.to_string());
            return Ok(());
        }
        // A `.L` name is local: `as` keeps it out of the symbol table, and so does this writer. It
        // still has to be placed, because something may need to know where it landed, so it is
        // reported rather than forgotten. Nothing can name it in a relocation - a local label that
        // is referenced would need a symbol - so dropping it here cannot break a fixup.
        if name.starts_with(".L") {
            if self.labels.iter().any(|(existing, _, _)| existing == name) {
                return Err(fault(
                    DUPLICATE_LABEL,
                    format!(
                        "`{name}` is a local label written twice, and a label names one place (line {line})"
                    ),
                    name.len() + 1,
                ));
            }
            self.labels.push((name.to_string(), section, value));
            if self.keep_locals {
                self.symbols.push(Symbol {
                    name: name.to_string(),
                    section: Some(section),
                    value,
                    global: false,
                });
            }
            return Ok(());
        }
        if let Some(existing) = self
            .symbols
            .iter()
            .position(|symbol| symbol.name == name && symbol.section == Some(section))
        {
            let at = self.symbols[existing].value;
            return Err(fault(
                DUPLICATE_LABEL,
                format!(
                    "`{name}` is defined twice in this section, and a label names one place: it is already at {at:#x} and this line puts it at {value:#x} (line {line})"
                ),
                name.len() + 1,
            ));
        }
        // A name `.globl` exported before it was defined is the same name, not a second one.
        match self.symbols.iter().position(|symbol| symbol.name == name) {
            Some(index) => {
                self.symbols[index].section = Some(section);
                self.symbols[index].value = value;
            }
            None => self.symbols.push(Symbol {
                name: name.to_string(),
                section: Some(section),
                value,
                global: false,
            }),
        }
        self.last_label = Some(name.to_string());
        Ok(())
    }

    fn directive(&mut self, directive: &Directive) -> Result<(), Diagnostic> {
        let line = directive.line;
        match directive.name {
            ".text" => self.current = 0,
            ".rodata" => self.current = 1,
            ".data" => self.current = 2,
            ".bss" => self.current = 3,
            ".section" => {
                let name = match directive.arguments.first() {
                    Some(Argument::Symbol(name)) => name.clone(),
                    _ => return Err(self.argument(directive, "a section needs a name")),
                };
                let flags = match directive.arguments.get(1) {
                    Some(Argument::Text(flags)) => Some(flags.clone()),
                    None => None,
                    _ => return Err(self.argument(directive, "the flags are a quoted string")),
                };
                let kind = match directive.arguments.get(2) {
                    Some(Argument::Type(kind)) => Some(kind.clone()),
                    None => None,
                    _ => {
                        return Err(self.argument(
                            directive,
                            "the section's type is written `@progbits` or `@nobits`",
                        ))
                    }
                };
                if let Some(kind) = &kind {
                    if kind != "progbits" && kind != "nobits" {
                        return Err(fault(
                            SECTION_FLAGS,
                            format!(
                                "`{kind}` is not a section type this assembler writes: a section holds bytes or it holds none, and those are `progbits` and `nobits` (line {line})"
                            ),
                            1,
                        ));
                    }
                }
                if let Some(flags) = &flags {
                    if let Some(bad) = flags
                        .chars()
                        .find(|character| !matches!(character, 'a' | 'w' | 'x' | ' ' | '\t'))
                    {
                        return Err(fault(
                            SECTION_FLAGS,
                            format!(
                                "`{bad}` is not a section flag this assembler writes: a section is allocated (`a`), writable (`w`) or executable (`x`) (line {line})"
                            ),
                            1,
                        ));
                    }
                }
                self.current = self.section_index(&name, flags.as_deref(), kind.as_deref());
            }
            ".globl" => {
                let name = match directive.arguments.first() {
                    Some(Argument::Symbol(name)) => name.clone(),
                    _ => return Err(self.argument(directive, "`.globl` names a symbol")),
                };
                match self.symbols.iter_mut().find(|symbol| symbol.name == name) {
                    Some(symbol) => symbol.global = true,
                    None => self.symbols.push(Symbol {
                        name,
                        section: None,
                        value: 0,
                        global: true,
                    }),
                }
            }
            ".ascii" => {
                let mut bytes = Vec::new();
                for argument in &directive.arguments {
                    match argument {
                        Argument::Text(text) => bytes.extend_from_slice(text.as_bytes()),
                        _ => {
                            return Err(self.argument(directive, "`.ascii` writes a quoted string"))
                        }
                    }
                }
                self.write_data(&bytes, directive)?;
            }
            ".byte" => {
                let mut bytes = Vec::new();
                for argument in &directive.arguments {
                    match argument {
                        Argument::Number(value) if (-128..=255).contains(value) => {
                            bytes.push(*value as u8)
                        }
                        Argument::Number(value) => {
                            return Err(fault(
                                ARGUMENT_KIND,
                                format!(
                                    "`{value}` is not a byte: `.byte` writes one value from -128 to 255, and a wider value needs its own bytes spelled out (line {line})"
                                ),
                                1,
                            ))
                        }
                        _ => return Err(self.argument(directive, "`.byte` writes numbers")),
                    }
                }
                self.write_data(&bytes, directive)?;
            }
            ".quad" => {
                let mut bytes = Vec::new();
                for argument in &directive.arguments {
                    match argument {
                        Argument::Number(value) => bytes.extend_from_slice(&value.to_le_bytes()),
                        Argument::Symbol(name) => {
                            let at = self.sections[self.current].at() + bytes.len() as u64;
                            self.relocations.push(Relocation {
                                section: self.current,
                                offset: at,
                                instruction: at,
                                symbol: name.clone(),
                                kind: FixupKind::Absolute64,
                                addend: 0,
                            });
                            bytes.extend_from_slice(&[0u8; 8]);
                        }
                        _ => {
                            return Err(
                                self.argument(directive, "`.quad` writes a number or a name")
                            )
                        }
                    }
                }
                self.write_data(&bytes, directive)?;
            }
            ".space" => {
                let size = match directive.arguments.first() {
                    Some(Argument::Number(size)) if *size >= 0 => *size as u64,
                    Some(Argument::Number(size)) => {
                        return Err(fault(
                            SPACE_SIZE,
                            format!(
                                "`.space {size}` is not a size: a section holds a number of bytes, and a number below zero is not one (line {line})"
                            ),
                            1,
                        ))
                    }
                    _ => return Err(self.argument(directive, "`.space` takes a number of bytes")),
                };
                self.sections[self.current].reserve(size);
            }
            // The line table is not this increment's: the directives are read, so that a debug text
            // is a text this assembler understands, and the object carries no `.debug_line` until
            // the increment that writes the debug information (part 31 §31.7).
            // `.file N "path"` names a source file and `.loc N line` says which line the
            // instructions that follow were written on. Neither is code: they are the inputs to
            // `.debug_line`, which is written at the end from the rows they produce.
            ".file" => {
                let path = match directive.arguments.get(1) {
                    Some(Argument::Text(path)) => path.clone(),
                    _ => return Err(self.argument(directive, "a file needs a path in quotes")),
                };
                self.files.push(path);
                self.current_file = Some(self.files.len());
            }
            ".loc" => {
                let file = self.number(directive, 0)? as usize;
                let line = self.number(directive, 1)? as u32;
                self.current_file = Some(file);
                self.current_line = line;
            }
            ".cfi_startproc" => self.open_frame(directive)?,
            ".cfi_endproc" => self.close_frame(directive)?,
            ".cfi_def_cfa_offset" => {
                let offset = self.number(directive, 0)?;
                self.cfi_advance()?;
                let frame = self.frame(directive)?;
                frame.cfa = offset;
                frame.instructions.push(0x0e);
                uleb(&mut frame.instructions, offset);
            }
            ".cfi_def_cfa_register" => {
                let register = self.register(directive, 0)?;
                self.cfi_advance()?;
                let frame = self.frame(directive)?;
                frame.instructions.push(0x0d);
                uleb(&mut frame.instructions, register);
            }
            ".cfi_def_cfa" => {
                let register = self.register(directive, 0)?;
                let offset = self.number(directive, 1)?;
                self.cfi_advance()?;
                let frame = self.frame(directive)?;
                frame.cfa = offset;
                frame.instructions.push(0x0c);
                uleb(&mut frame.instructions, register);
                uleb(&mut frame.instructions, offset);
            }
            ".cfi_offset" => {
                let register = self.register(directive, 0)?;
                let offset = self.signed(directive, 1)?;
                if offset > 0 || offset % 8 != 0 {
                    return Err(self.argument(
                        directive,
                        "a saved register sits at or below the frame address, in a multiple of eight",
                    ));
                }
                self.cfi_advance()?;
                let frame = self.frame(directive)?;
                // The compact form names a register below 64 in the opcode byte itself, which is the
                // form the host writes and the form a reader of these tables expects to see.
                if register < 64 {
                    frame.instructions.push(0x80 | register as u8);
                } else {
                    frame.instructions.push(0x05);
                    uleb(&mut frame.instructions, register);
                }
                // The data alignment is -8, so the table holds the offset divided by it.
                uleb(&mut frame.instructions, (-offset / 8) as u64);
            }
            ".cfi_restore" => {
                let register = self.register(directive, 0)?;
                self.cfi_advance()?;
                let frame = self.frame(directive)?;
                if register < 64 {
                    frame.instructions.push(0xc0 | register as u8);
                } else {
                    frame.instructions.push(0x06);
                    uleb(&mut frame.instructions, register);
                }
            }
            ".cfi_adjust_cfa_offset" => {
                let delta = self.signed(directive, 0)?;
                self.cfi_advance()?;
                let frame = self.frame(directive)?;
                frame.cfa = frame.cfa.wrapping_add_signed(delta);
                let cfa = frame.cfa;
                frame.instructions.push(0x0e);
                uleb(&mut frame.instructions, cfa);
            }
            other => {
                return Err(fault(
                    crate::yma::UNKNOWN_DIRECTIVE,
                    format!("`{other}` is not a directive this assembler knows (line {line})"),
                    1,
                ))
            }
        }
        Ok(())
    }

    fn write_data(&mut self, bytes: &[u8], directive: &Directive) -> Result<(), Diagnostic> {
        if self.sections[self.current].kind == SHT_NOBITS {
            // A section of no bytes holds zeros, so a zero is not a value written into it: it is the
            // value the file would hold anyway, and `.quad 0` is how the back end reserves a slot it
            // starts at zero. A value that is not zero is a different section's work.
            if bytes.iter().all(|byte| *byte == 0) {
                self.sections[self.current].reserve(bytes.len() as u64);
                return Ok(());
            }
            return Err(fault(
                DATA_IN_BSS,
                format!(
                    "`{}` writes a value other than zero into `{}`, and a section of no bytes holds only zeros: this is where `.space` belongs (line {})",
                    directive.name, self.sections[self.current].name, directive.line
                ),
                1,
            ));
        }
        self.sections[self.current].write(bytes);
        Ok(())
    }

    fn open_frame(&mut self, directive: &Directive) -> Result<(), Diagnostic> {
        let symbol = self.last_label.clone().ok_or_else(|| {
            fault(
                UNNAMED_FRAME,
                format!(
                    "`.cfi_startproc` describes the frame of the name written just before it, and no name is written here (line {})",
                    directive.line
                ),
                1,
            )
        })?;
        let start = self.sections[self.current].at();
        self.open = Some(Frame {
            symbol,
            start,
            end: start,
            instructions: Vec::new(),
            location: 0,
            cfa: 8,
        });
        Ok(())
    }

    fn close_frame(&mut self, directive: &Directive) -> Result<(), Diagnostic> {
        let mut frame = self.open.take().ok_or_else(|| {
            fault(
                UNNAMED_FRAME,
                format!(
                    "`.cfi_endproc` closes a frame, and no frame is open here (line {})",
                    directive.line
                ),
                1,
            )
        })?;
        frame.end = self.sections[self.current].at();
        self.frames.push(frame);
        Ok(())
    }

    fn frame(&mut self, directive: &Directive) -> Result<&mut Frame, Diagnostic> {
        self.open.as_mut().ok_or_else(|| {
            fault(
                UNNAMED_FRAME,
                format!(
                    "`{}` describes a frame, and no frame is open here (line {})",
                    directive.name, directive.line
                ),
                1,
            )
        })
    }

    /// Moves the description to the instruction the next directive is about, which is what
    /// `DW_CFA_advance_loc` is: the row that follows applies from there on.
    fn cfi_advance(&mut self) -> Result<(), Diagnostic> {
        let at = self.sections[self.current].at();
        let Some(frame) = &mut self.open else {
            return Ok(());
        };
        let location = at - frame.start;
        if location > frame.location {
            let delta = location - frame.location;
            frame.location = location;
            if delta < 0x40 {
                frame.instructions.push(0x40 | delta as u8);
            } else if delta < 0x100 {
                frame.instructions.push(0x02);
                frame.instructions.push(delta as u8);
            } else if delta < 0x1_0000 {
                frame.instructions.push(0x03);
                frame
                    .instructions
                    .extend_from_slice(&(delta as u16).to_le_bytes());
            } else {
                frame.instructions.push(0x04);
                frame
                    .instructions
                    .extend_from_slice(&(delta as u32).to_le_bytes());
            }
        }
        Ok(())
    }

    fn signed(&self, directive: &Directive, index: usize) -> Result<i64, Diagnostic> {
        match directive.arguments.get(index) {
            Some(Argument::Number(value)) => Ok(*value),
            _ => Err(self.argument(directive, "this directive takes a number here")),
        }
    }

    fn number(&self, directive: &Directive, index: usize) -> Result<u64, Diagnostic> {
        match directive.arguments.get(index) {
            Some(Argument::Number(value)) if *value >= 0 => Ok(*value as u64),
            _ => Err(self.argument(directive, "this directive takes a number here")),
        }
    }

    fn register(&self, directive: &Directive, index: usize) -> Result<u64, Diagnostic> {
        match directive.arguments.get(index) {
            Some(Argument::Register(register)) => Ok(dwarf_register(*register)),
            _ => Err(self.argument(directive, "this directive takes a register here")),
        }
    }

    fn argument(&self, directive: &Directive, expected: &str) -> Diagnostic {
        fault(
            ARGUMENT_KIND,
            format!(
                "`{}` was given an argument it does not take: {expected} (line {})",
                directive.name, directive.line
            ),
            1,
        )
    }

    fn section_index(&mut self, name: &str, flags: Option<&str>, kind: Option<&str>) -> usize {
        if let Some(index) = self
            .sections
            .iter()
            .position(|section| section.name == name)
        {
            return index;
        }
        // A section this assembler knows by name carries the flags its contents need, which is how
        // `.section .rodata` reads without the flags written out.
        let (flags, kind) = match (flags, kind) {
            (Some(flags), kind) => (flags.to_string(), kind.map(str::to_string)),
            (None, kind) => {
                let (flags, inferred) = match name {
                    _ if name.starts_with(".text") => ("ax", "progbits"),
                    ".rodata" => ("a", "progbits"),
                    ".data" => ("aw", "progbits"),
                    ".bss" => ("aw", "nobits"),
                    _ => ("", "progbits"),
                };
                (
                    flags.to_string(),
                    kind.map(str::to_string).or(Some(inferred.to_string())),
                )
            }
        };
        let mut bits = 0u64;
        for flag in flags.chars() {
            match flag {
                'a' => bits |= SHF_ALLOC,
                'w' => bits |= SHF_WRITE,
                'x' => bits |= SHF_EXECINSTR,
                _ => {}
            }
        }
        let section = if kind.as_deref() == Some("nobits") {
            Section::nobits(name, bits, 8)
        } else {
            Section::progbits(name, bits, 8)
        };
        self.sections.push(section);
        self.sections.len() - 1
    }

    /// Writes the object: the sections, the symbol table, the relocations, the string tables, and
    /// the headers that describe them.
    fn finish(mut self) -> Vec<u8> {
        // `.debug_line`, written from the rows `.file` and `.loc` produced. A text with no `.loc`
        // has no lines to describe and gets no section, which is the release build: the debug
        // information is what the debug profile asked the emitter to write.
        if !self.line_rows.is_empty() {
            let rows = std::mem::take(&mut self.line_rows);
            let files = std::mem::take(&mut self.files);
            let text_end = self.sections[0].at();
            let mut section = Section::progbits(".debug_line", 0, 1);
            section.data = debug_line_bytes(&rows, &files, text_end);
            self.sections.push(section);
        }
        // `.eh_frame`, built before the symbol table because its relocations are symbols too.
        let eh_frame_index = self.sections.len();
        let mut eh_frame = Section::progbits(".eh_frame", SHF_ALLOC, 8);
        let mut eh_relocations: Vec<(u64, String)> = Vec::new();
        let cie = cie_bytes();
        eh_frame.write(&cie);
        let frames = std::mem::take(&mut self.frames);
        for frame in &frames {
            let at = eh_frame.data.len();
            let mut entry = Vec::new();
            entry.extend_from_slice(&[0u8; 4]);
            // The CIE pointer is the distance back to the CIE, counted from the field itself, which
            // is a number here because both are in this section.
            entry.extend_from_slice(&((at as u32) + 4).to_le_bytes());
            // The initial location is a name, so the field is zero and the relocation carries it:
            // the same treatment a RIP-relative operand gets, for the same reason.
            eh_relocations.push((at as u64 + 8, frame.symbol.clone()));
            entry.extend_from_slice(&[0u8; 4]);
            entry.extend_from_slice(&((frame.end - frame.start) as u32).to_le_bytes());
            uleb(&mut entry, 0);
            entry.extend_from_slice(&frame.instructions);
            entry.push(0x00);
            while entry.len() % 8 != 0 {
                entry.push(0x00);
            }
            let length = (entry.len() - 4) as u32;
            entry[0..4].copy_from_slice(&length.to_le_bytes());
            eh_frame.write(&entry);
        }
        self.sections.push(eh_frame);

        // The object format's version, in a note: the one place the format provides for a producer to
        // say something about the file. It is not allocated, because it describes the file and does
        // not live in memory, so it cannot fall into a segment or move an address. The version is
        // the object format's, not the compiler's: it changes when the layout of what is written
        // changes, and not when the language or the back end changes.
        let mut note = Section::progbits(".note.yev", 0, 4);
        note.kind = SHT_NOTE;
        note.write(&4u32.to_le_bytes()); // the name's length, the terminator included
        note.write(&4u32.to_le_bytes()); // the descriptor's length
        note.write(&1u32.to_le_bytes()); // the note's type
        note.write(b"YEV\0");
        note.write(&OBJECT_VERSION.to_le_bytes());
        self.sections.push(note);

        // The symbols, in the platform's order: the empty entry, a section symbol per section, then
        // the local names, then the global ones, and `sh_info` names the first global.
        let section_count = self.sections.len();
        let mut entries: Vec<(String, u8, u16, u64)> = vec![(String::new(), 0, 0, 0)];
        for index in 0..section_count {
            entries.push((
                String::new(),
                STB_LOCAL << 4 | STT_SECTION,
                (index + 1) as u16,
                0,
            ));
        }
        let mut locals: Vec<(String, u8, u16, u64)> = Vec::new();
        let mut globals: Vec<(String, u8, u16, u64)> = Vec::new();
        for symbol in &self.symbols {
            let (shndx, value) = match symbol.section {
                Some(section) => ((section + 1) as u16, symbol.value),
                None => (0, 0),
            };
            let bind = if symbol.global { STB_GLOBAL } else { STB_LOCAL };
            let entry = (symbol.name.clone(), bind << 4 | STT_NOTYPE, shndx, value);
            if symbol.global {
                globals.push(entry);
            } else {
                locals.push(entry);
            }
        }
        let first_global = (entries.len() + locals.len()) as u32;
        entries.extend(locals);
        entries.extend(globals);
        // A name the text only exports is an undefined global, and it has to be in the table for a
        // relocation to name it.
        let index_of = |name: &str, entries: &mut Vec<(String, u8, u16, u64)>| -> u32 {
            if let Some(index) = entries.iter().position(|entry| entry.0 == name) {
                return index as u32;
            }
            entries.push((name.to_string(), STB_GLOBAL << 4 | STT_NOTYPE, 0, 0));
            (entries.len() - 1) as u32
        };

        // The relocations, resolved. A named label is the symbol of that name; a numeric label is a
        // place in a section, so it is the section symbol with the place in the addend, which is
        // what the host writes for one of its own local labels too.
        let mut relocations: Vec<(usize, u64, u32, u32, i64)> = Vec::new();
        for relocation in &self.relocations {
            let (symbol, addend) =
                match numeric_label(&relocation.symbol).and_then(|(number, forward)| {
                    self.numeric
                        .iter()
                        .filter(|numeric| {
                            numeric.number == number && numeric.section == relocation.section
                        })
                        .filter(|numeric| {
                            if forward {
                                numeric.value > relocation.instruction
                            } else {
                                numeric.value <= relocation.instruction
                            }
                        })
                        .min_by_key(|numeric| {
                            if forward {
                                numeric.value
                            } else {
                                u64::MAX - numeric.value
                            }
                        })
                }) {
                    Some(numeric) => (
                        (numeric.section + 1) as u32,
                        relocation.addend + numeric.value as i64,
                    ),
                    None => (
                        index_of(&relocation.symbol, &mut entries),
                        relocation.addend,
                    ),
                };
            let kind = match (self.machine, relocation.kind) {
                (_, FixupKind::Absolute64) => R_X86_64_64,
                (_, FixupKind::PcRelative32) => R_X86_64_PC32,
                (_, FixupKind::Plt32) => R_X86_64_PLT32,
                (Machine::AArch64, FixupKind::Call26) => 283, // R_AARCH64_CALL26
                (Machine::AArch64, FixupKind::CondBranch19) => 280, // R_AARCH64_CONDBR19
                (Machine::AArch64, FixupKind::Jump26) => 282, // R_AARCH64_JUMP26
                // 274: `ADR_PREL_LO21` is 274 and `ADR_PREL_PG_HI21` is 275, per the AArch64 ELF ABI.
                (Machine::AArch64, FixupKind::AdrPrelLo21) => 274, // R_AARCH64_ADR_PREL_LO21
                (Machine::X86_64, FixupKind::AdrPrelLo21) => {
                    unreachable!("an `ADR` relocation on an x86-64 object")
                }
                (Machine::X86_64, FixupKind::CondBranch19)
                | (Machine::X86_64, FixupKind::Jump26) => {
                    // A branch the assembler resolved to a section and an addend is AArch64's: the
                    // x86-64 path writes its own jumps through `yma`, and they are relocations
                    // against a name.
                    unreachable!("a branch relocation on an x86-64 object")
                }
                (Machine::X86_64, FixupKind::Call26) => {
                    // The x86-64 assembler has no form that emits this kind, so an object that
                    // reaches here was not written by it.
                    unreachable!("a call relocation on an x86-64 object")
                }
            };
            relocations.push((relocation.section, relocation.offset, symbol, kind, addend));
        }
        for (offset, symbol) in &eh_relocations {
            let index = index_of(symbol, &mut entries);
            relocations.push((eh_frame_index, *offset, index, R_X86_64_PC32, 0));
        }

        // The two string tables.
        let mut strtab = vec![0u8];
        let mut symbol_names: Vec<u64> = Vec::new();
        for entry in &entries {
            if entry.0.is_empty() {
                symbol_names.push(0);
                continue;
            }
            symbol_names.push(strtab.len() as u64);
            strtab.extend_from_slice(entry.0.as_bytes());
            strtab.push(0);
        }

        // The relocation sections, one per section that has any, and the names they need.
        let mut rela: Vec<(usize, Vec<u8>)> = Vec::new();
        for section in 0..section_count {
            let mut bytes = Vec::new();
            for (target, offset, symbol, kind, addend) in &relocations {
                if *target != section {
                    continue;
                }
                bytes.extend_from_slice(&offset.to_le_bytes());
                bytes.extend_from_slice(&(((*symbol as u64) << 32) | *kind as u64).to_le_bytes());
                bytes.extend_from_slice(&addend.to_le_bytes());
            }
            if !bytes.is_empty() {
                rela.push((section, bytes));
            }
        }

        let mut shstrtab = vec![0u8];
        let mut section_names: Vec<u64> = Vec::new();
        for section in &self.sections {
            section_names.push(shstrtab.len() as u64);
            shstrtab.extend_from_slice(section.name.as_bytes());
            shstrtab.push(0);
        }
        let mut rela_names: Vec<u64> = Vec::new();
        for (target, _) in &rela {
            rela_names.push(shstrtab.len() as u64);
            shstrtab.extend_from_slice(format!(".rela{}", self.sections[*target].name).as_bytes());
            shstrtab.push(0);
        }
        let symtab_name = shstrtab.len() as u64;
        shstrtab.extend_from_slice(b".symtab\0");
        let strtab_name = shstrtab.len() as u64;
        shstrtab.extend_from_slice(b".strtab\0");
        let shstrtab_name = shstrtab.len() as u64;
        shstrtab.extend_from_slice(b".shstrtab\0");

        // The symbol table's bytes.
        let mut symtab = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            symtab.extend_from_slice(&(symbol_names[index] as u32).to_le_bytes());
            symtab.push(entry.1);
            symtab.push(0);
            symtab.extend_from_slice(&entry.2.to_le_bytes());
            symtab.extend_from_slice(&entry.3.to_le_bytes());
            symtab.extend_from_slice(&0u64.to_le_bytes());
        }

        // The file: the header, then every section, then the tables, then the headers that describe
        // them.
        let mut out = vec![0u8; 64];
        let mut offsets: Vec<u64> = Vec::new();
        for section in &self.sections {
            while out.len() % 8 != 0 {
                out.push(0);
            }
            offsets.push(out.len() as u64);
            if section.kind != SHT_NOBITS {
                out.extend_from_slice(&section.data);
            }
        }
        let mut rela_offsets: Vec<u64> = Vec::new();
        for (_, bytes) in &rela {
            while out.len() % 8 != 0 {
                out.push(0);
            }
            rela_offsets.push(out.len() as u64);
            out.extend_from_slice(bytes);
        }
        while out.len() % 8 != 0 {
            out.push(0);
        }
        let symtab_offset = out.len() as u64;
        out.extend_from_slice(&symtab);
        let strtab_offset = out.len() as u64;
        out.extend_from_slice(&strtab);
        let shstrtab_offset = out.len() as u64;
        out.extend_from_slice(&shstrtab);
        while out.len() % 8 != 0 {
            out.push(0);
        }

        let symtab_index = 1 + section_count + rela.len();
        let strtab_index = symtab_index + 1;
        let shstrtab_index = symtab_index + 2;
        let shoff = out.len() as u64;

        let mut headers = vec![0u8; 64];
        for (index, section) in self.sections.iter().enumerate() {
            push_header(
                &mut headers,
                section_names[index] as u32,
                section.kind,
                section.flags,
                offsets[index],
                section.size(),
                0,
                0,
                section.align,
                0,
            );
        }
        for (index, (target, bytes)) in rela.iter().enumerate() {
            push_header(
                &mut headers,
                rela_names[index] as u32,
                SHT_RELA,
                0,
                rela_offsets[index],
                bytes.len() as u64,
                symtab_index as u32,
                (*target + 1) as u32,
                8,
                24,
            );
        }
        push_header(
            &mut headers,
            symtab_name as u32,
            SHT_SYMTAB,
            0,
            symtab_offset,
            symtab.len() as u64,
            strtab_index as u32,
            first_global,
            8,
            24,
        );
        push_header(
            &mut headers,
            strtab_name as u32,
            SHT_STRTAB,
            0,
            strtab_offset,
            strtab.len() as u64,
            0,
            0,
            1,
            0,
        );
        push_header(
            &mut headers,
            shstrtab_name as u32,
            SHT_STRTAB,
            0,
            shstrtab_offset,
            shstrtab.len() as u64,
            0,
            0,
            1,
            0,
        );
        out.extend_from_slice(&headers);

        let shnum = 1 + section_count + rela.len() + 3;
        out[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        out[4] = 2; // ELFCLASS64
        out[5] = 1; // ELFDATA2LSB
        out[6] = 1; // EV_CURRENT
        out[16..18].copy_from_slice(&1u16.to_le_bytes()); // ET_REL
        out[18..20].copy_from_slice(&self.machine.number().to_le_bytes()); // EM_X86_64 or EM_AARCH64
        out[20..24].copy_from_slice(&1u32.to_le_bytes()); // EV_CURRENT
                                                          // e_entry and e_phoff stay zero: a relocatable object is loaded nowhere and has no program
                                                          // headers.
        out[40..48].copy_from_slice(&shoff.to_le_bytes()); // e_shoff
        out[52..54].copy_from_slice(&64u16.to_le_bytes()); // e_ehsize
        out[58..60].copy_from_slice(&64u16.to_le_bytes()); // e_shentsize
        out[60..62].copy_from_slice(&(shnum as u16).to_le_bytes());
        out[62..64].copy_from_slice(&(shstrtab_index as u16).to_le_bytes());
        out
    }
}

#[allow(clippy::too_many_arguments)]
fn push_header(
    out: &mut Vec<u8>,
    name: u32,
    kind: u32,
    flags: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entsize: u64,
) {
    out.extend_from_slice(&name.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // sh_addr: a relocatable object is loaded nowhere
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&link.to_le_bytes());
    out.extend_from_slice(&info.to_le_bytes());
    out.extend_from_slice(&align.to_le_bytes());
    out.extend_from_slice(&entsize.to_le_bytes());
}

/// The DWARF register number a register's name stands for, which is the number the CFI table writes.
fn dwarf_register(register: Register) -> u64 {
    // The x86-64 numbers of the DWARF specification, which are not the encoding numbers of the
    // instruction set: `rdx` is 1 and `rcx` is 2 there, and the stack pointer is 7.
    match register.name {
        "rax" => 0,
        "rdx" => 1,
        "rcx" => 2,
        "rbx" => 3,
        "rsi" => 4,
        "rdi" => 5,
        "rbp" => 6,
        "rsp" => 7,
        "rip" => 16,
        other => match other.strip_prefix('r') {
            Some(number) => number.parse::<u64>().unwrap_or(0),
            None => 0,
        },
    }
}

/// A numeric label's number and its direction, when the name is one.
fn numeric_label(name: &str) -> Option<(&str, bool)> {
    let (number, forward) = match name.strip_suffix('f') {
        Some(number) => (number, true),
        None => (name.strip_suffix('b')?, false),
    };
    if number.is_empty() || !number.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some((number, forward))
}

/// The CIE every FDE of this object points at: what the rows mean before the first instruction runs.
///
/// The frame address starts as the stack pointer plus eight, where the return address is, and the
/// return address column is 16, the program counter. The augmentation `zR` carries one byte of
/// augmentation data, and that byte is the encoding of the pointer each FDE begins with: counted
/// from the field itself, four bytes wide.
fn cie_bytes() -> Vec<u8> {
    let mut entry = Vec::new();
    entry.extend_from_slice(&[0u8; 4]);
    entry.extend_from_slice(&0u32.to_le_bytes());
    entry.push(1); // version
    entry.extend_from_slice(b"zR\0");
    uleb(&mut entry, 1); // code alignment
    entry.push(0x78); // data alignment: -8, as a signed byte
    uleb(&mut entry, 16); // the return address is the program counter
    uleb(&mut entry, 1); // augmentation data length
    entry.push(0x1b); // DW_EH_PE_pcrel | DW_EH_PE_sdata4
    entry.push(0x0c); // DW_CFA_def_cfa
    uleb(&mut entry, 7); // rsp
    uleb(&mut entry, 8);
    // The return address is the row the machine unwinds to, and it sits eight bytes below the frame
    // address in every frame this target builds.
    entry.push(0x90); // DW_CFA_offset for the return address column, 16
    uleb(&mut entry, 1);
    entry.push(0x00);
    while entry.len() % 8 != 0 {
        entry.push(0x00);
    }
    let length = (entry.len() - 4) as u32;
    entry[0..4].copy_from_slice(&length.to_le_bytes());
    entry
}

/// A number in the variable-length form the unwinding tables use.
fn uleb(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn fault(code: &'static str, message: String, span: usize) -> Diagnostic {
    Diagnostic::new(
        Phase::Assemble,
        code,
        message,
        Span {
            start: 0,
            end: span.max(1),
        },
    )
}

/// The bytes of a DWARF version 4 `.debug_line` section for one object.
///
/// The rows are `(offset in section, section, DWARF file number, line)`. The addresses it names are
/// the offsets the object's instructions have, because a relocatable object's addresses are its
/// sections' and the linker adds the base.
///
/// One sequence per row is the simple shape and the legal one: each row sets the address, sets the
/// file, advances the line from the sequence's first line to the row's, copies the row and ends the
/// sequence. A reader sees a row at every address the emitter named, which is what a debugger reads.
fn debug_line_bytes(rows: &[(u64, usize, usize, u32)], files: &[String], text_end: u64) -> Vec<u8> {
    // The standard opcode lengths a version 4 header carries, in opcode order from 1 to 12.
    const STANDARD_OPCODE_LENGTHS: [u8; 12] = [0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1];
    const LINE_BASE: i8 = -5;
    const LINE_RANGE: u8 = 14;
    const OPCODE_BASE: u8 = 13;
    let mut header = Vec::new();
    header.extend_from_slice(&4u16.to_le_bytes()); // version
    let mut body = vec![
        1,               // minimum_instruction_length
        1,               // maximum_operations_per_instruction
        1,               // default_is_stmt
        LINE_BASE as u8, // line_base
        LINE_RANGE,      // line_range
        OPCODE_BASE,     // opcode_base
    ];
    body.extend_from_slice(&STANDARD_OPCODE_LENGTHS);
    body.push(0); // no include directories
    for file in files {
        body.extend_from_slice(file.as_bytes());
        body.push(0);
        body.push(0); // directory index
        body.push(0); // modification time
        body.push(0); // length
    }
    body.push(0); // the end of the file table
    let mut program = Vec::new();
    // The state machine's line only moves by the difference from where it already is: a sequence
    // that advanced by the line's own number each time would drift further from the source with
    // every instruction, which reads as a table that is present and wrong.
    let mut previous_line: i64 = 1;
    for (address, _section, file, line) in rows {
        program.push(0); // DW_LNE_set_address: an extended opcode of nine bytes
        program.push(9);
        program.push(2);
        program.extend_from_slice(&address.to_le_bytes());
        program.push(4); // DW_LNS_set_file
        program.push(*file as u8);
        let mut delta = i64::from(*line) - previous_line;
        previous_line = i64::from(*line);
        while delta != 0 {
            let step = delta.clamp(-128, 127);
            program.push(3); // DW_LNS_advance_line
            program.push(step as i8 as u8);
            delta -= step;
        }
        program.push(1); // DW_LNS_copy
    }
    // The sequence ends where the code ends, not where its last row did: a reader that walks the
    // table to the end has to be told the end of the section the rows describe, or every address
    // after the last named instruction would look like it belongs to no line at all. The address
    // moves there with `DW_LNS_advance_pc`, whose operand is unsigned LEB128.
    let last = rows.last().map(|row| row.0).unwrap_or(0);
    let mut advance = text_end.saturating_sub(last);
    program.push(2); // DW_LNS_advance_pc
    loop {
        let mut byte = (advance & 0x7f) as u8;
        advance >>= 7;
        if advance != 0 {
            byte |= 0x80;
        }
        program.push(byte);
        if advance == 0 {
            break;
        }
    }
    program.push(0); // DW_LNE_end_sequence
    program.push(1);
    program.push(1);
    header.extend_from_slice(&(body.len() as u32).to_le_bytes()); // header_length
    let mut section = header;
    section.extend_from_slice(&body);
    section.extend_from_slice(&program);
    // The length is everything after the field itself: the version, the header and the program.
    let length = section.len() as u32;
    let mut out = Vec::with_capacity(section.len() + 4);
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(&section);
    out
}
