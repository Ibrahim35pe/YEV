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
use crate::elf::{ET_REL, SHF_ALLOC, SHF_EXECINSTR, SHF_WRITE, SHT_NOBITS, SHT_RELA, SHT_SYMTAB};
use crate::span::Span;
use crate::target::Machine;

/// A file that is not an ELF64 relocatable object.
pub const NOT_AN_OBJECT: &str = "YEV6014";

/// The relocation numbers are `elf`'s: they are the format's, not the linker's, and one binding
/// each is what makes a correction one edit. They are re-exported here because a link map names
/// them, and a name is the linker's vocabulary rather than the format's.
pub use crate::elf::{
    R_AARCH64_ADR_PREL_LO21, R_AARCH64_CALL26, R_AARCH64_CONDBR19, R_AARCH64_JUMP26, R_X86_64_64,
    R_X86_64_PC32, R_X86_64_PLT32,
};

/// One section of an object: its name, what it holds, and the bytes it holds.
#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    /// The address the object gives the section. A relocatable object's sections are placed by the
    /// linker, so this is zero for every section of a well-formed input.
    pub address: u64,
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
    /// The format version the object said it was written in, once that has been checked; `None`
    /// for an object read without the check, which a link refuses because it cannot be dated.
    version: Option<u32>,
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
    pub relocations: Vec<Relocation>,
}

impl Object {
    /// The format version the object was read at, if it was read through the check.
    pub fn version(&self) -> Option<u32> {
        self.version
    }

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
    read_for(Machine::X86_64, bytes)
}

/// The same, for a named machine: an object built for another one is refused with its number.
pub fn read_for(machine: Machine, bytes: &[u8]) -> Result<Object, Diagnostic> {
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
    let found = u16(bytes, 18);
    if found != machine.number() {
        return Err(refusal(format!(
            "the file is for machine {found} and this linker links {} ({})",
            machine.number(),
            machine.name()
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
            address: u64(&entry, 16),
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
        version: None,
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
        R_AARCH64_CALL26 => "R_AARCH64_CALL26".to_string(),
        R_AARCH64_CONDBR19 => "R_AARCH64_CONDBR19".to_string(),
        R_AARCH64_JUMP26 => "R_AARCH64_JUMP26".to_string(),
        R_AARCH64_ADR_PREL_LO21 => "R_AARCH64_ADR_PREL_LO21".to_string(),
        // A number this linker does not know is printed as a number. Naming it `R_X86_64_n` would
        // put an x86-64 prefix on an AArch64 relocation in the one message a reader gets.
        other => format!("relocation type {other}"),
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
/// A branch that cannot reach the name it names.
pub const RELOCATION_RANGE: &str = "YEV6033";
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
            let known = matches!(
                relocation.kind,
                R_X86_64_64 | R_X86_64_PC32 | R_X86_64_PLT32
            ) || matches!(
                relocation.kind,
                R_AARCH64_CALL26 | R_AARCH64_ADR_PREL_LO21 | R_AARCH64_CONDBR19 | R_AARCH64_JUMP26
            );
            if !known {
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

/// Where the executable is loaded: the target's conventional base, and the one the host's linker
/// uses (part 31 §31.4).
pub const BASE: u64 = 0x400000;
/// The page the executable sections start on, leaving the first page for the headers.
const TEXT_PAGE: u64 = 0x401000;

const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const ET_EXEC: u16 = 2;
const SHT_STRTAB: u32 = 3;

/// One section of the executable, placed at an address.
#[derive(Debug, Clone)]
pub struct Placed {
    pub name: String,
    pub address: u64,
    pub bytes: Vec<u8>,
    pub size: u64,
    pub executable: bool,
    pub writable: bool,
    pub align: u64,
}

/// The sections of one object, placed.
struct Placement {
    /// The address of every section of the object, by the file's own numbering.
    addresses: Vec<u64>,
}

/// Link objects into an executable that the kernel loads at `BASE` and starts at `_start`.
pub fn link(objects: &[Object], names: &[String]) -> Result<Vec<u8>, Diagnostic> {
    link_for(Machine::X86_64, objects, names)
}

/// The same, for a named machine: the header says which one.
pub fn link_for(
    machine: Machine,
    objects: &[Object],
    names: &[String],
) -> Result<Vec<u8>, Diagnostic> {
    for (index, object) in objects.iter().enumerate() {
        if object.version != Some(crate::elf::OBJECT_VERSION) {
            let name = names
                .get(index)
                .cloned()
                .unwrap_or_else(|| format!("object {index}"));
            let reason = "it was read without its note, and a link refuses an object it cannot \
                          date; read it through `linker::open`";
            return Err(Diagnostic::new(
                Phase::Assemble,
                NOT_DATED,
                format!(
                    "{name} is not an object of the format version this linker reads: {reason}"
                ),
                Span { start: 0, end: 1 },
            ));
        }
    }
    // A section that arrives with an address is a section that would overlap whatever the linker
    // puts where it claims to be: the linker places the sections of a relocatable object, so an
    // input that has already placed one is refused rather than laid out on top of something.
    for (index, object) in objects.iter().enumerate() {
        for section in object.sections.iter() {
            if section.is_allocated() && section.address != 0 && section.size > 0 {
                let name = names
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| format!("object {index}"));
                return Err(Diagnostic::new(
                    Phase::Assemble,
                    PLACED_SECTION,
                    format!(
                        "{name} gives `{}` the address {:#x}, and a relocatable object's sections are placed by the linker: the address is ignored, because honouring it would put the section wherever it asked rather than where the layout puts it",
                        section.name, section.address
                    ),
                    Span { start: 0, end: 1 },
                ));
            }
        }
    }
    let map = resolve(objects, names)?;
    let mut placed: Vec<Placed> = Vec::new();
    let mut placements: Vec<Placement> = Vec::new();

    // The sections are placed by permission in ascending address order: the executable ones first,
    // then the read-only ones, then the writable ones. Two sections of the same permission keep the
    // order the objects were given in, so the layout is a function of the inputs and nothing else.
    let mut order: Vec<(usize, usize)> = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        for (section, entry) in object.sections.iter().enumerate() {
            if entry.is_allocated() && !entry.name.is_empty() && entry.size > 0 {
                order.push((index, section));
            }
        }
    }
    order.sort_by_key(|(index, section)| {
        let entry = &objects[*index].sections[*section];
        let rank = if entry.is_executable() {
            0
        } else if !entry.is_writable() {
            1
        } else {
            2
        };
        (rank, *index, *section)
    });

    let mut cursor = TEXT_PAGE;
    let mut permission = 0;
    for (index, section) in &order {
        let entry = &objects[*index].sections[*section];
        let rank = if entry.is_executable() {
            0
        } else if !entry.is_writable() {
            1
        } else {
            2
        };
        if rank != permission {
            cursor = align_up(cursor, 0x1000)
                .ok_or_else(|| not_fitting(names, *index, &entry.name, entry.size, entry.align))?;
            permission = rank;
        }
        cursor = align_up(cursor, entry.align.max(1))
            .ok_or_else(|| not_fitting(names, *index, &entry.name, entry.size, entry.align))?;
        if placements.len() <= *index {
            placements.resize_with(*index + 1, || Placement {
                addresses: Vec::new(),
            });
        }
        let addresses = &mut placements[*index].addresses;
        if addresses.len() <= *section {
            addresses.resize(objects[*index].sections.len(), 0);
        }
        addresses[*section] = cursor;
        placed.push(Placed {
            name: entry.name.clone(),
            address: cursor,
            bytes: entry.data.clone(),
            size: entry.size,
            executable: entry.is_executable(),
            writable: entry.is_writable(),
            align: entry.align,
        });
        // The cursor is monotone: it only ever moves forward, and every move is checked, so a
        // section whose size or alignment would take it past the end of the address space is
        // refused rather than wrapped. A wrapped cursor places two sections at one address, which
        // in a release build is a linked program that is silently wrong.
        cursor = cursor
            .checked_add(entry.size.max(entry.data.len() as u64))
            .ok_or_else(|| not_fitting(names, *index, &entry.name, entry.size, entry.align))?;
    }

    // The relocations, written into the placed bytes.
    let address_of = |place: &Placement, section: usize, value: u64| -> u64 {
        place.addresses.get(section).copied().unwrap_or(0) + value
    };
    for (index, object) in objects.iter().enumerate() {
        for relocation in &object.relocations {
            let symbol = &object.symbols[relocation.symbol];
            let target = match symbol.place {
                Place::Section(section) => address_of(&placements[index], section, symbol.value),
                Place::Absolute => symbol.value,
                Place::Undefined => {
                    let resolved = map.find(&symbol.name).expect("resolution found it");
                    match resolved.section {
                        Some(section) => {
                            address_of(&placements[resolved.object], section, resolved.value)
                        }
                        None => resolved.value,
                    }
                }
                Place::Common => unreachable!("a common block is refused by resolution"),
            };
            let field = address_of(&placements[index], relocation.section, relocation.offset);
            let placed_section = placed
                .iter_mut()
                .find(|placed| placed.address <= field && field < placed.address + placed.size)
                .expect("the field is in a placed section");
            let at = (field - placed_section.address) as usize;
            let value = target.wrapping_add_signed(relocation.addend);
            match relocation.kind {
                R_X86_64_64 => {
                    placed_section.bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
                }
                R_X86_64_PC32 | R_X86_64_PLT32 => {
                    // The field is 32 bits, signed, so a reference that reaches further than that
                    // wraps: it names an address on the other side of the one it meant, and the
                    // program is written and dies at that address. The host `ld` refused this
                    // (`relocation truncated to fit: R_X86_64_PC32`); this linker used to truncate
                    // in silence, which is how an arena of two gibibytes became a program that
                    // built and segfaulted on its first arena access.
                    let distance = value as i64 - field as i64;
                    if !(-(1 << 31)..(1 << 31)).contains(&distance) {
                        return Err(Diagnostic::new(
                            Phase::Assemble,
                            RELOCATION_RANGE,
                            format!(
                                "the reference at {field:#x} reaches {distance} bytes, and a \
                                 PC-relative reference reaches -2147483648 to 2147483647"
                            ),
                            Span { start: 0, end: 1 },
                        ));
                    }
                    let relative = distance as i32;
                    placed_section.bytes[at..at + 4].copy_from_slice(&relative.to_le_bytes());
                }
                R_AARCH64_ADR_PREL_LO21 if machine != Machine::AArch64 => {
                    return Err(Diagnostic::new(
                        Phase::Assemble,
                        RELOCATION_TYPE,
                        format!(
                            "an object for {} carries an `ADR` relocation at {field:#x}, and that \
                             relocation is AArch64's",
                            machine.name()
                        ),
                        Span { start: 0, end: 1 },
                    ));
                }
                R_AARCH64_ADR_PREL_LO21 => {
                    // The offset is a byte distance from the instruction, and it is split: its low
                    // two bits go in `immlo` (bits 30-29) and bits 20-2 in `immhi` (bits 23-5).
                    let distance = value as i64 - field as i64;
                    if !(-(1 << 20)..(1 << 20)).contains(&distance) {
                        return Err(Diagnostic::new(
                            Phase::Assemble,
                            RELOCATION_RANGE,
                            format!(
                                "the `adr` at {field:#x} reaches {distance} bytes, and an `ADR` \
                                 reaches -1048576 to 1048575"
                            ),
                            Span { start: 0, end: 1 },
                        ));
                    }
                    let word = u32::from_le_bytes([
                        placed_section.bytes[at],
                        placed_section.bytes[at + 1],
                        placed_section.bytes[at + 2],
                        placed_section.bytes[at + 3],
                    ]);
                    let offset = distance as u32;
                    let word = (word & 0x9F00_001F)
                        | ((offset & 0x3) << 29)
                        | (((offset >> 2) & 0x7_FFFF) << 5);
                    placed_section.bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
                }
                R_AARCH64_CALL26 if machine != Machine::AArch64 => {
                    return Err(Diagnostic::new(
                        Phase::Assemble,
                        RELOCATION_TYPE,
                        format!(
                            "an object for {} carries a call relocation at {field:#x}, and that \
                             relocation is AArch64's",
                            machine.name()
                        ),
                        Span { start: 0, end: 1 },
                    ));
                }
                R_AARCH64_CALL26 => {
                    // The field is a word offset counted from the instruction, so the distance has
                    // to be a multiple of four, and it has to fit a signed 26-bit word count. A
                    // truncated offset is a jump to the wrong place that links cleanly, so both
                    // are refusals rather than masks.
                    let distance = value as i64 - field as i64;
                    if distance % 4 != 0 {
                        return Err(Diagnostic::new(
                            Phase::Assemble,
                            RELOCATION_RANGE,
                            format!(
                                "the call at {field:#x} reaches a name {distance} bytes away, \
                                 and a branch is counted in words"
                            ),
                            Span { start: 0, end: 1 },
                        ));
                    }
                    let words = distance / 4;
                    if !(-(1 << 25)..(1 << 25)).contains(&words) {
                        return Err(Diagnostic::new(
                            Phase::Assemble,
                            RELOCATION_RANGE,
                            format!(
                                "the call at {field:#x} reaches {words} words, and a `BL` reaches \
                                 -33554432 to 33554431 words"
                            ),
                            Span { start: 0, end: 1 },
                        ));
                    }
                    let word = u32::from_le_bytes([
                        placed_section.bytes[at],
                        placed_section.bytes[at + 1],
                        placed_section.bytes[at + 2],
                        placed_section.bytes[at + 3],
                    ]);
                    let word = (word & 0xFC00_0000) | ((words as u32) & 0x03FF_FFFF);
                    placed_section.bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
                }
                R_AARCH64_CONDBR19 | R_AARCH64_JUMP26 if machine != Machine::AArch64 => {
                    return Err(Diagnostic::new(
                        Phase::Assemble,
                        RELOCATION_TYPE,
                        format!(
                            "an object for {} carries a branch relocation at {field:#x}, and that \
                             relocation is AArch64's",
                            machine.name()
                        ),
                        Span { start: 0, end: 1 },
                    ));
                }
                // A `B.cond`, a `CBZ` or a `CBNZ` reaches nineteen bits of words, and a `B` reaches
                // twenty-six. The arithmetic is the call's - a word offset from the instruction -
                // and the two differ only in the field they are written into and the range they
                // can reach, so both are checked rather than masked.
                R_AARCH64_CONDBR19 | R_AARCH64_JUMP26 => {
                    let distance = value as i64 - field as i64;
                    if distance % 4 != 0 {
                        return Err(Diagnostic::new(
                            Phase::Assemble,
                            RELOCATION_RANGE,
                            format!(
                                "the branch at {field:#x} reaches a name {distance} bytes away, \
                                 and a branch is counted in words"
                            ),
                            Span { start: 0, end: 1 },
                        ));
                    }
                    let words = distance / 4;
                    let (bits, mask, keep, name) = if relocation.kind == R_AARCH64_CONDBR19 {
                        (
                            18,
                            0x7_FFFFu32,
                            0xFF00_001Fu32,
                            "a conditional branch reaches -262144 to 262143 words",
                        )
                    } else {
                        (
                            25,
                            0x03FF_FFFFu32,
                            0xFC00_0000u32,
                            "a `B` reaches -33554432 to 33554431 words",
                        )
                    };
                    if !(-(1 << bits)..(1 << bits)).contains(&words) {
                        return Err(Diagnostic::new(
                            Phase::Assemble,
                            RELOCATION_RANGE,
                            format!("the branch at {field:#x} reaches {words} words, and {name}"),
                            Span { start: 0, end: 1 },
                        ));
                    }
                    let word = u32::from_le_bytes([
                        placed_section.bytes[at],
                        placed_section.bytes[at + 1],
                        placed_section.bytes[at + 2],
                        placed_section.bytes[at + 3],
                    ]);
                    let shifted = if relocation.kind == R_AARCH64_CONDBR19 {
                        5
                    } else {
                        0
                    };
                    let word = (word & keep) | (((words as u32) & mask) << shifted);
                    placed_section.bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
                }
                other => unreachable!("relocation {other} is refused by resolution"),
            }
        }
    }

    let entry_symbol = map.find(ENTRY).expect("resolution found the entry");
    let entry = match entry_symbol.section {
        Some(section) => address_of(
            &placements[entry_symbol.object],
            section,
            entry_symbol.value,
        ),
        None => entry_symbol.value,
    };
    // The names the executable carries, so that a reader can say which address is which name: the
    // entry point above all, since that is the place the kernel is given.
    let symbols: Vec<(String, u64)> = map
        .symbols
        .iter()
        .map(|symbol| {
            let address = match symbol.section {
                Some(section) => address_of(&placements[symbol.object], section, symbol.value),
                None => symbol.value,
            };
            (symbol.name.clone(), address)
        })
        .collect();
    Ok(write_executable(machine, &placed, entry, &symbols))
}

fn align_up(value: u64, align: u64) -> Option<u64> {
    let align = align.max(1);
    let rounded = value.checked_add(align - 1)?;
    Some(rounded / align * align)
}

/// The refusal for a section the layout cannot reach.
fn not_fitting(names: &[String], index: usize, section: &str, size: u64, align: u64) -> Diagnostic {
    let name = names
        .get(index)
        .cloned()
        .unwrap_or_else(|| format!("object {index}"));
    Diagnostic::new(
        Phase::Assemble,
        ADDRESS_SPACE,
        format!(
            "{name} asks for a layout that does not fit the address space: `{section}` is {size} \
             bytes at alignment {align}, and placing it would take the cursor past the last address"
        ),
        Span { start: 0, end: 1 },
    )
}

/// The file: a header, the segments, the placed sections, and the headers that describe them.
fn write_executable(
    machine: Machine,
    placed: &[Placed],
    entry: u64,
    symbols: &[(String, u64)],
) -> Vec<u8> {
    // The segments, by permission. The headers are the first one, and the three that follow are the
    // sections that share a permission and an address range.
    let mut ranges: Vec<(u32, u64, usize, usize)> = Vec::new(); // flags, vaddr, first section, last
    for (index, section) in placed.iter().enumerate() {
        let flags = PF_R
            | if section.executable { PF_X } else { 0 }
            | if section.writable { PF_W } else { 0 };
        match ranges.last_mut() {
            Some((last, _, _, last_index))
                if *last == flags
                    && section.address
                        <= placed[*last_index].address + placed[*last_index].size + 0x1000 =>
            {
                *last_index = index;
            }
            _ => ranges.push((flags, section.address, index, index)),
        }
    }
    let header_bytes = 64 + 56 * (ranges.len() as u64 + 2);
    let mut out = vec![0u8; header_bytes as usize];
    // The sections, in address order, at the offset their address implies from the base.
    for section in placed {
        let want = (section.address - BASE) as usize;
        if want > out.len() {
            out.resize(want, 0);
        }
        out.extend_from_slice(&section.bytes);
    }
    while out.len() % 8 != 0 {
        out.push(0);
    }
    // The names of the sections, for the section headers.
    let mut names = vec![0u8];
    let mut name_at: Vec<u64> = Vec::new();
    for section in placed {
        name_at.push(names.len() as u64);
        names.extend_from_slice(section.name.as_bytes());
        names.push(0);
    }
    let symtab_name = names.len() as u64;
    names.extend_from_slice(b".symtab\0");
    let strtab_name = names.len() as u64;
    names.extend_from_slice(b".strtab\0");
    let shstrtab_at = names.len() as u64;
    names.extend_from_slice(b".shstrtab\0");

    // The names: one string table for the symbols, and the table itself, so that `readelf -s` on
    // the executable can say which address is `_start`.
    let mut strings = vec![0u8];
    let mut symbol_names: Vec<u32> = Vec::new();
    for (name, _) in symbols {
        symbol_names.push(strings.len() as u32);
        strings.extend_from_slice(name.as_bytes());
        strings.push(0);
    }
    let mut symtab = vec![0u8; 24];
    for (index, (_, address)) in symbols.iter().enumerate() {
        let section = placed.iter().position(|placed| {
            *address >= placed.address && *address < placed.address + placed.size
        });
        let mut entry = vec![0u8; 24];
        entry[0..4].copy_from_slice(&symbol_names[index].to_le_bytes());
        entry[4] = 1 << 4; // STB_GLOBAL, STT_NOTYPE
        entry[6..8].copy_from_slice(
            &((section.map(|section| section + 1).unwrap_or(0)) as u16).to_le_bytes(),
        );
        entry[8..16].copy_from_slice(&address.to_le_bytes());
        symtab.extend_from_slice(&entry);
    }
    let symtab_at = out.len() as u64;
    out.extend_from_slice(&symtab);
    let strings_at = out.len() as u64;
    out.extend_from_slice(&strings);
    let names_offset = out.len() as u64;
    out.extend_from_slice(&names);

    // The section headers: the null one, the placed sections, the symbol table, its strings, and
    // the section names.
    let mut headers = vec![0u8; 64];
    for (index, section) in placed.iter().enumerate() {
        let mut header = vec![0u8; 64];
        header[0..4].copy_from_slice(&(name_at[index] as u32).to_le_bytes());
        let kind = if section.size > section.bytes.len() as u64 {
            8u32 // SHT_NOBITS
        } else {
            1u32 // SHT_PROGBITS
        };
        header[4..8].copy_from_slice(&kind.to_le_bytes());
        let flags = 0x2u64
            | if section.executable { 0x4 } else { 0 }
            | if section.writable { 0x1 } else { 0 };
        header[8..16].copy_from_slice(&flags.to_le_bytes());
        header[16..24].copy_from_slice(&section.address.to_le_bytes());
        let at = section.address - BASE;
        header[24..32].copy_from_slice(&at.to_le_bytes());
        header[32..40].copy_from_slice(&section.size.to_le_bytes());
        header[48..56].copy_from_slice(&section.align.max(1).to_le_bytes());
        headers.extend_from_slice(&header);
    }
    let symtab_index = (placed.len() + 1) as u64;
    let mut symtab_header = vec![0u8; 64];
    symtab_header[0..4].copy_from_slice(&(symtab_name as u32).to_le_bytes());
    symtab_header[4..8].copy_from_slice(&2u32.to_le_bytes()); // SHT_SYMTAB
    symtab_header[24..32].copy_from_slice(&symtab_at.to_le_bytes());
    symtab_header[32..40].copy_from_slice(&(symtab.len() as u64).to_le_bytes());
    symtab_header[40..44].copy_from_slice(&((symtab_index + 1) as u32).to_le_bytes());
    symtab_header[44..48].copy_from_slice(&1u32.to_le_bytes()); // the first global
    symtab_header[48..56].copy_from_slice(&8u64.to_le_bytes());
    symtab_header[56..64].copy_from_slice(&24u64.to_le_bytes());
    headers.extend_from_slice(&symtab_header);
    let mut strtab_header = vec![0u8; 64];
    strtab_header[0..4].copy_from_slice(&(strtab_name as u32).to_le_bytes());
    strtab_header[4..8].copy_from_slice(&SHT_STRTAB.to_le_bytes());
    strtab_header[24..32].copy_from_slice(&strings_at.to_le_bytes());
    strtab_header[32..40].copy_from_slice(&(strings.len() as u64).to_le_bytes());
    strtab_header[48..56].copy_from_slice(&1u64.to_le_bytes());
    headers.extend_from_slice(&strtab_header);
    let mut names_header = vec![0u8; 64];
    names_header[0..4].copy_from_slice(&(shstrtab_at as u32).to_le_bytes());
    names_header[4..8].copy_from_slice(&SHT_STRTAB.to_le_bytes());
    names_header[24..32].copy_from_slice(&names_offset.to_le_bytes());
    names_header[32..40].copy_from_slice(&(names.len() as u64).to_le_bytes());
    names_header[48..56].copy_from_slice(&1u64.to_le_bytes());
    headers.extend_from_slice(&names_header);
    let shoff = out.len() as u64;
    out.extend_from_slice(&headers);

    // The segments: the headers, one per permission range, and the stack.
    let mut phdrs: Vec<u8> = Vec::new();
    let mut push =
        |kind: u32, flags: u32, vaddr: u64, offset: u64, file: u64, memory: u64, align: u64| {
            let mut phdr = vec![0u8; 56];
            phdr[0..4].copy_from_slice(&kind.to_le_bytes());
            phdr[4..8].copy_from_slice(&flags.to_le_bytes());
            phdr[8..16].copy_from_slice(&offset.to_le_bytes());
            phdr[16..24].copy_from_slice(&vaddr.to_le_bytes());
            phdr[32..40].copy_from_slice(&file.to_le_bytes());
            phdr[40..48].copy_from_slice(&memory.to_le_bytes());
            phdr[48..56].copy_from_slice(&align.to_le_bytes());
            phdrs.extend_from_slice(&phdr);
        };
    push(PT_LOAD, PF_R, BASE, 0, header_bytes, header_bytes, 0x1000);
    for (flags, _, first, last) in &ranges {
        let start = placed[*first].address;
        let end = placed[*last].address + placed[*last].size;
        // The file carries the bytes of the sections that have bytes; the memory range runs to the
        // end of the last section, `.bss` included. One size for both would claim file bytes the
        // file does not have, and a program that wrote into its `.bss` past the file's end would
        // take SIGBUS from the page the kernel could not fill.
        let with_bytes = placed[*first..=*last]
            .iter()
            .filter(|section| section.size == section.bytes.len() as u64 && section.size > 0)
            .map(|section| section.address + section.size)
            .max()
            .unwrap_or(start);
        push(
            PT_LOAD,
            *flags,
            start,
            start - BASE,
            with_bytes - start,
            end - start,
            0x1000,
        );
    }
    push(PT_GNU_STACK, PF_R | PF_W, 0, 0, 0, 0, 16);

    // The header.
    out[0..4].copy_from_slice(b"\x7fELF");
    out[4] = 2;
    out[5] = 1;
    out[6] = 1;
    out[16..18].copy_from_slice(&ET_EXEC.to_le_bytes());
    out[18..20].copy_from_slice(&machine.number().to_le_bytes());
    out[20..24].copy_from_slice(&1u32.to_le_bytes());
    out[24..32].copy_from_slice(&entry.to_le_bytes());
    out[32..40].copy_from_slice(&64u64.to_le_bytes());
    out[40..48].copy_from_slice(&shoff.to_le_bytes());
    out[52..54].copy_from_slice(&64u16.to_le_bytes());
    out[54..56].copy_from_slice(&56u16.to_le_bytes());
    let phnum = (ranges.len() as u16) + 2;
    out[56..58].copy_from_slice(&phnum.to_le_bytes());
    out[58..60].copy_from_slice(&64u16.to_le_bytes());
    let shnum = (placed.len() as u16) + 4;
    out[60..62].copy_from_slice(&shnum.to_le_bytes());
    out[62..64].copy_from_slice(&((placed.len() as u16) + 3).to_le_bytes());
    let phdr_bytes = phdrs.clone();
    out[64..64 + phdr_bytes.len()].copy_from_slice(&phdr_bytes);
    out
}

/// Read an object the linker was given: the format's version first, then the object.
///
/// The note is checked before anything else, so an object of another format version is refused by
/// its version rather than by a parse failure three steps in. An object with no note at all is its
/// own sentence: an object that does not say which version it is, a note that is not a version
/// note, a note owned by someone else and a version that is wrong are four things to report.
pub fn open(bytes: &[u8], name: &str) -> Result<Object, Diagnostic> {
    open_for(Machine::X86_64, bytes, name)
}

/// The same, for a named machine: an object for another machine is refused with its number.
pub fn open_for(machine: Machine, bytes: &[u8], name: &str) -> Result<Object, Diagnostic> {
    // The file's own checks come first: a file that is not an object of the target at all is
    // reader's own refusal, and saying anything about its version note would be a false sentence.
    let mut object = read_for(machine, bytes)?;
    let refused = |reason: String| -> Diagnostic {
        Diagnostic::new(
            Phase::Assemble,
            NOT_DATED,
            format!("{name} is not an object of the format version this linker reads: {reason}"),
            Span {
                start: 0,
                end: bytes.len().max(1),
            },
        )
    };
    match note_of(bytes) {
        None => Err(refused(format!(
            "it carries no `.note.yev`, and this linker reads format version {}",
            crate::elf::OBJECT_VERSION
        ))),
        Some(Err(reason)) => Err(refused(format!(
            "its `.note.yev` is not a version note: {reason}"
        ))),
        Some(Ok((owner, version))) => {
            if owner != "YEV" {
                return Err(refused(format!(
                    "its note is owned by `{owner}`, and this linker reads the note `YEV` writes"
                )));
            }
            if version != crate::elf::OBJECT_VERSION {
                return Err(refused(format!(
                    "it is format version {version}, and this linker reads version {}",
                    crate::elf::OBJECT_VERSION
                )));
            }
            object.version = Some(version);
            Ok(object)
        }
    }
}

/// The owner and the version word of the object format's note.
///
/// `None` when the file carries no section of that name; a reason when it carries one that is not a
/// version note - the type is checked, and the lengths, because a note the writer would not write is
/// not one this linker can read a version out of.
fn note_of(bytes: &[u8]) -> Option<Result<(String, u32), String>> {
    if bytes.len() < 64 || &bytes[0..4] != b"\x7fELF" {
        return None;
    }
    let shoff = u64(bytes, 40) as usize;
    let shentsize = u16(bytes, 58) as usize;
    let shnum = u16(bytes, 60) as usize;
    let shstrndx = u16(bytes, 62) as usize;
    if shentsize != 64 || shnum == 0 || shoff + shnum * shentsize > bytes.len() {
        return None;
    }
    let entry = |index: usize| -> &[u8] { &bytes[shoff + index * shentsize..] };
    let names = u64(entry(shstrndx), 24) as usize;
    for index in 0..shnum {
        let header = entry(index);
        let name_at = names + u32(header, 0) as usize;
        let end = bytes[name_at..]
            .iter()
            .position(|byte| *byte == 0)
            .map(|length| name_at + length)
            .unwrap_or(bytes.len());
        if &bytes[name_at..end] != b".note.yev" {
            continue;
        }
        let at = u64(header, 24) as usize;
        if at + 12 > bytes.len() {
            return Some(Err(
                "the note's header is past the end of the file".to_string()
            ));
        }
        let name_length = u32(bytes, at) as usize;
        let description_length = u32(bytes, at + 4) as usize;
        let kind = u32(bytes, at + 8);
        if kind != 1 {
            return Some(Err(format!(
                "its type is {kind} and a version note's type is 1"
            )));
        }
        if description_length != 4 {
            return Some(Err(format!(
                "its descriptor is {description_length} bytes and a version word is four"
            )));
        }
        let owner_at = at + 12;
        let owner_end = owner_at + name_length;
        if owner_end > bytes.len() {
            return Some(Err("its owner name is past the end of the file".to_string()));
        }
        let owner = String::from_utf8_lossy(&bytes[owner_at..owner_end])
            .trim_end_matches('\0')
            .to_string();
        let description_at = owner_at + name_length.div_ceil(4) * 4;
        if description_at + description_length > bytes.len() {
            return Some(Err("its descriptor is past the end of the file".to_string()));
        }
        return Some(Ok((owner, u32(bytes, description_at))));
    }
    None
}

/// An object that does not say which format version it was written in.
pub const NOT_DATED: &str = "YEV6021";
/// A section an object placed at an address.
pub const PLACED_SECTION: &str = "YEV6025";
/// A layout that does not fit the address space.
pub const ADDRESS_SPACE: &str = "YEV6026";
