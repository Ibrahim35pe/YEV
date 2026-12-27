//! Reading a relocatable object, which is the first thing a linker does.
//!
//! Part 31 §31.4 makes the YEV Linker responsible for collecting objects, resolving their symbols,
//! applying their relocations and producing a file. None of that can be done from a text, so this
//! module reads back the object §31.6 describes: the header, the section headers, the symbol table
//! and the relocation sections, into the shape the rest of the linker works on.
//!
//! The reader is held to the platform's reader rather than to the writer that produced the bytes:
//! `compiler/tests/linker.rs` reads an object this assembler wrote and compares every section,
//! every symbol and every relocation with what `readelf` prints for the same file. A reader tested
//! only against its own writer would agree with a shared mistake.

use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;

/// A file that is not an ELF64 relocatable object.
pub const NOT_AN_OBJECT: &str = "YEV6014";

/// The relocation numbers the target defines (part 31 §31.6), with the names a link map uses.
pub const R_X86_64_64: u32 = 1;
pub const R_X86_64_PC32: u32 = 2;
pub const R_X86_64_PLT32: u32 = 4;

const SHT_SYMTAB: u32 = 2;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;

const SHF_ALLOC: u64 = 0x2;
const SHF_WRITE: u64 = 0x1;
const SHF_EXECINSTR: u64 = 0x4;

const ET_REL: u16 = 1;
const EM_X86_64: u16 = 62;

/// One section of an object: its name, what it holds, and the bytes it holds.
#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    pub kind: u32,
    pub flags: u64,
    pub align: u64,
    /// The bytes, and for a section of no bytes the size it occupies.
    pub data: Vec<u8>,
    pub size: u64,
}

impl Section {
    pub fn is_allocated(&self) -> bool {
        self.flags & SHF_ALLOC != 0
    }

    pub fn is_executable(&self) -> bool {
        self.flags & SHF_EXECINSTR != 0
    }

    pub fn is_writable(&self) -> bool {
        self.flags & SHF_WRITE != 0
    }

    pub fn is_empty_of_bytes(&self) -> bool {
        self.kind == SHT_NOBITS
    }
}

/// Where a name lives, in the terms the format states it.
///
/// The section index is the file's own numbering, in which the null section is 0, and the two
/// numbers a name can carry instead of an index are their own cases rather than an index with
/// arithmetic done to it: an absolute name is a number, not a place, and a name this object does not
/// define is not a place either. Folding them into an index is how a reader turns "absolute" into
/// "the section after the last one".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A place in a section, by the file's numbering.
    Section(usize),
    /// A name this object refers to and does not define.
    Undefined,
    /// A name whose value is a number rather than an address.
    Absolute,
    /// A name whose place the linker decides; this linker refuses it rather than guessing.
    Common,
}

/// One entry of the symbol table, as the object records it.
#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: String,
    pub place: Place,
    pub value: u64,
    pub size: u64,
    pub global: bool,
    /// A section symbol, which stands for a place in a section rather than a name.
    pub section_symbol: bool,
}

/// One relocation, as the object records it.
#[derive(Debug, Clone)]
pub struct Relocation {
    /// The section the field lives in, by the object's own numbering.
    pub section: usize,
    pub offset: u64,
    /// The symbol table entry the field names.
    pub symbol: usize,
    /// The target's relocation number.
    pub kind: u32,
    pub addend: i64,
}

/// An object, read.
#[derive(Debug, Clone)]
pub struct Object {
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
    pub relocations: Vec<Relocation>,
}

impl Object {
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|section| section.name == name)
    }

    /// The section a place names, by the file's own numbering.
    pub fn place(&self, place: Place) -> Option<&Section> {
        match place {
            Place::Section(index) => self.sections.get(index),
            _ => None,
        }
    }

    /// The relocations that apply to one section, in the order the object lists them.
    pub fn relocations_in(&self, section: usize) -> Vec<&Relocation> {
        self.relocations
            .iter()
            .filter(|relocation| relocation.section == section)
            .collect()
    }
}

/// Read an ELF64 relocatable object.
pub fn read(bytes: &[u8]) -> Result<Object, Diagnostic> {
    let refusal = |message: String| -> Diagnostic {
        Diagnostic::new(
            Phase::Assemble,
            NOT_AN_OBJECT,
            message,
            Span {
                start: 0,
                end: bytes.len().max(1),
            },
        )
    };
    if bytes.len() < 64 || &bytes[0..4] != b"\x7fELF" {
        return Err(refusal(
            "the file does not begin with the four bytes an ELF file begins with".to_string(),
        ));
    }
    if bytes[4] != 2 {
        return Err(refusal(format!(
            "the file is class {} and this linker reads 64-bit objects",
            bytes[4]
        )));
    }
    if bytes[5] != 1 {
        return Err(refusal(format!(
            "the file is byte order {} and this linker reads little-endian objects",
            bytes[5]
        )));
    }
    let kind = u16(bytes, 16);
    if kind != ET_REL {
        return Err(refusal(format!(
            "the file is of type {kind} and a linker takes relocatable objects, which are type {ET_REL}"
        )));
    }
    let machine = u16(bytes, 18);
    if machine != EM_X86_64 {
        return Err(refusal(format!(
            "the file is for machine {machine} and this linker links {EM_X86_64}"
        )));
    }
    let shoff = u64(bytes, 40) as usize;
    let shentsize = u16(bytes, 58) as usize;
    let shnum = u16(bytes, 60) as usize;
    let shstrndx = u16(bytes, 62) as usize;
    if shentsize != 64 || shnum == 0 || shoff + shnum * shentsize > bytes.len() {
        return Err(refusal(
            "the section headers are not where the header says they are".to_string(),
        ));
    }
    let header = |index: usize| -> Vec<u8> {
        bytes[shoff + index * shentsize..shoff + (index + 1) * shentsize].to_vec()
    };
    let names_at = u64(&header(shstrndx), 24) as usize;
    let name_of = |entry: &[u8]| -> String {
        let at = names_at + u32(entry, 0) as usize;
        let end = bytes[at..]
            .iter()
            .position(|byte| *byte == 0)
            .map(|length| at + length)
            .unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[at..end]).to_string()
    };

    let mut sections: Vec<Section> = Vec::new();
    for index in 0..shnum {
        let entry = header(index);
        let kind = u32(&entry, 4);
        let size = u64(&entry, 32);
        let offset = u64(&entry, 24) as usize;
        let data = if kind == SHT_NOBITS || size == 0 {
            Vec::new()
        } else {
            if offset + size as usize > bytes.len() {
                return Err(refusal(format!(
                    "section {} says it is {size} bytes at {offset}, and the file is {} bytes",
                    name_of(&entry),
                    bytes.len()
                )));
            }
            bytes[offset..offset + size as usize].to_vec()
        };
        sections.push(Section {
            name: name_of(&entry),
            kind,
            flags: u64(&entry, 8),
            align: u64(&entry, 48).max(1),
            data,
            size,
        });
    }

    let mut symbols: Vec<Symbol> = Vec::new();
    let mut relocations: Vec<Relocation> = Vec::new();
    for index in 0..shnum {
        let entry = header(index);
        match u32(&entry, 4) {
            SHT_SYMTAB => {
                let link = u32(&entry, 40) as usize;
                let names = u64(&header(link), 24) as usize;
                let offset = u64(&entry, 24) as usize;
                let size = u64(&entry, 32) as usize;
                for at in (offset..offset + size).step_by(24) {
                    if at + 24 > bytes.len() {
                        return Err(refusal("the symbol table runs past the file".to_string()));
                    }
                    let name_at = names + u32(bytes, at) as usize;
                    let end = bytes[name_at..]
                        .iter()
                        .position(|byte| *byte == 0)
                        .map(|length| name_at + length)
                        .unwrap_or(bytes.len());
                    let info = bytes[at + 4];
                    let shndx = u16(bytes, at + 6);
                    symbols.push(Symbol {
                        name: String::from_utf8_lossy(&bytes[name_at..end]).to_string(),
                        place: match shndx {
                            0 => Place::Undefined,
                            0xfff1 => Place::Absolute,
                            0xfff2 => Place::Common,
                            index => Place::Section(index as usize),
                        },
                        value: u64(bytes, at + 8),
                        size: u64(bytes, at + 16),
                        global: info >> 4 != 0,
                        section_symbol: (info & 0xf) == 3,
                    });
                }
            }
            SHT_RELA => {
                let target = u32(&entry, 44) as usize;
                let offset = u64(&entry, 24) as usize;
                let size = u64(&entry, 32) as usize;
                for at in (offset..offset + size).step_by(24) {
                    if at + 24 > bytes.len() {
                        return Err(refusal(
                            "a relocation section runs past the file".to_string(),
                        ));
                    }
                    let info = u64(bytes, at + 8);
                    relocations.push(Relocation {
                        section: target,
                        offset: u64(bytes, at),
                        symbol: (info >> 32) as usize,
                        kind: (info & 0xffff_ffff) as u32,
                        addend: u64(bytes, at + 16) as i64,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(Object {
        sections,
        symbols,
        relocations,
    })
}

/// The name of a relocation type, as a link map writes it.
pub fn relocation_name(kind: u32) -> String {
    match kind {
        R_X86_64_64 => "R_X86_64_64".to_string(),
        R_X86_64_PC32 => "R_X86_64_PC32".to_string(),
        R_X86_64_PLT32 => "R_X86_64_PLT32".to_string(),
        other => format!("R_X86_64_{other}"),
    }
}

fn u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64(bytes: &[u8], at: usize) -> u64 {
    let mut eight = [0u8; 8];
    eight.copy_from_slice(&bytes[at..at + 8]);
    u64::from_le_bytes(eight)
}

/// A name defined twice across objects.
pub const DUPLICATE_DEFINITION: &str = "YEV6015";
/// A name an object refers to and no object defines.
pub const UNDEFINED_SYMBOL: &str = "YEV6016";
/// A relocation type this linker does not apply.
pub const RELOCATION_TYPE: &str = "YEV6017";
/// A constructor array, which the startup this linker produces does not call.
pub const CONSTRUCTOR_ARRAY: &str = "YEV6018";
/// A common block, whose place this linker does not decide.
pub const COMMON_BLOCK: &str = "YEV6019";
/// A program with no entry point.
pub const NO_ENTRY: &str = "YEV6020";

/// The name a program's entry point has, which is the place the kernel is given.
pub const ENTRY: &str = "_start";

/// A name and the place it was defined.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub name: String,
    /// The object the definition came from, by the order the linker was given them.
    pub object: usize,
    /// The section of that object, by its own numbering; `None` for a name whose value is a number
    /// rather than a place, which is what an absolute definition is.
    pub section: Option<usize>,
    /// The place in that section, or the number an absolute name stands for.
    pub value: u64,
}

/// What every name means once the objects are together, and where each one came from.
#[derive(Debug, Default)]
pub struct LinkMap {
    pub symbols: Vec<Resolved>,
}

impl LinkMap {
    pub fn find(&self, name: &str) -> Option<&Resolved> {
        self.symbols.iter().find(|symbol| symbol.name == name)
    }

    /// The map as a link map writes it: one line per name, the object and the place it came from.
    pub fn report(&self, names: &[String]) -> String {
        let mut out = String::new();
        for symbol in &self.symbols {
            let object = names.get(symbol.object).map(String::as_str).unwrap_or("?");
            match symbol.section {
                Some(section) => out.push_str(&format!(
                    "{:24} {object}  section {section} + {:#x}\n",
                    symbol.name, symbol.value
                )),
                None => out.push_str(&format!(
                    "{:24} {object}  absolute {:#x}\n",
                    symbol.name, symbol.value
                )),
            }
        }
        out
    }
}

/// Resolve every name the objects refer to.
///
/// A name defined in two objects is refused, because a link that quietly picked one would run a
/// different program than the one written. A name an object refers to and no object defines is
/// refused too, and the message names both the name and the object that wants it, which is what
/// part 31 §31.4 asks a linker's errors to show.
pub fn resolve(objects: &[Object], names: &[String]) -> Result<LinkMap, Diagnostic> {
    let name_of = |index: usize| -> String {
        names
            .get(index)
            .cloned()
            .unwrap_or_else(|| format!("object {index}"))
    };
    let mut map = LinkMap::default();
    for (index, object) in objects.iter().enumerate() {
        for symbol in &object.symbols {
            if symbol.name.is_empty() || symbol.section_symbol {
                continue;
            }
            if !symbol.global {
                continue;
            }
            // A global name is one of three things here. A place in a section is a definition with
            // a section and an offset. An absolute name is a definition whose value is a number, and
            // it is entered with no section so that a relocation against it adds the number rather
            // than looking for a place. A common block is neither: its place is the linker's to
            // decide, and this linker does not decide it.
            let section = match symbol.place {
                Place::Section(section) => Some(section),
                Place::Absolute => None,
                Place::Common => {
                    return Err(Diagnostic::new(
                        Phase::Assemble,
                        COMMON_BLOCK,
                        format!(
                            "{} defines `{}` as a common block, and this linker does not decide \
                             where a common block lives",
                            name_of(index),
                            symbol.name
                        ),
                        Span { start: 0, end: 1 },
                    ))
                }
                Place::Undefined => continue,
            };
            if let Some(previous) = map.find(&symbol.name) {
                return Err(Diagnostic::new(
                    Phase::Assemble,
                    DUPLICATE_DEFINITION,
                    format!(
                        "`{}` is defined in {} and again in {}, and a link that picked one would \
                         run a different program than the one written",
                        symbol.name,
                        name_of(previous.object),
                        name_of(index)
                    ),
                    Span { start: 0, end: 1 },
                ));
            }
            map.symbols.push(Resolved {
                name: symbol.name.clone(),
                object: index,
                section,
                value: symbol.value,
            });
        }
    }
    for (index, object) in objects.iter().enumerate() {
        // A section whose contents the startup this linker produces would not run. An object that
        // carries one is refused rather than linked, because a program whose constructor never ran
        // would behave differently from the same program built by the host, and dropping the call
        // quietly is the defect that refusal exists to prevent.
        if let Some(section) = object
            .sections
            .iter()
            .find(|section| section.name == ".init_array" || section.name == ".fini_array")
        {
            return Err(Diagnostic::new(
                Phase::Assemble,
                CONSTRUCTOR_ARRAY,
                format!(
                    "{} carries `{}`, and the startup this linker produces does not call a \
                     constructor array, so the section would be placed and never called",
                    name_of(index),
                    section.name
                ),
                Span { start: 0, end: 1 },
            ));
        }
        for relocation in &object.relocations {
            if !matches!(
                relocation.kind,
                R_X86_64_64 | R_X86_64_PC32 | R_X86_64_PLT32
            ) {
                let section = &object.sections[relocation.section];
                return Err(Diagnostic::new(
                    Phase::Assemble,
                    RELOCATION_TYPE,
                    format!(
                        "{} needs {} at {:#x} in `{}`, and this linker applies R_X86_64_64, \
                         R_X86_64_PC32 and R_X86_64_PLT32 only",
                        name_of(index),
                        relocation_name(relocation.kind),
                        relocation.offset,
                        section.name
                    ),
                    Span { start: 0, end: 1 },
                ));
            }
            let symbol = &object.symbols[relocation.symbol];
            if symbol.place != Place::Undefined || symbol.section_symbol {
                continue;
            }
            if map.find(&symbol.name).is_none() {
                return Err(Diagnostic::new(
                    Phase::Assemble,
                    UNDEFINED_SYMBOL,
                    format!(
                        "{} refers to `{}`, and no object given to the linker defines it",
                        name_of(index),
                        symbol.name
                    ),
                    Span { start: 0, end: 1 },
                ));
            }
        }
    }
    // A program with no entry point would link with an entry of zero, and the kernel would jump to
    // address zero: a quiet failure that looks like a compiler bug rather than a link error. The
    // undefined-name refusal cannot catch it, because nothing has to refer to `_start` for a program
    // to be written.
    if map.find(ENTRY).is_none() {
        return Err(Diagnostic::new(
            Phase::Assemble,
            NO_ENTRY,
            format!(
                "no object defines `{ENTRY}`, which is the name a program's entry point has and the \
                 only place the kernel can be given"
            ),
            Span { start: 0, end: 1 },
        ));
    }
    Ok(map)
}
