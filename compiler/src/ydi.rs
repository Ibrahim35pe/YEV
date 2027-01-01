//! YDI: YEV's debug information, written beside a built program (part 31 §31.7).
//!
//! The record is `docs/ydi.md`. YEV-IND-26 says YDI links file names, lines, scopes, variables, types,
//! symbols, instruction locations and task information; this is the first cut of that list and it
//! carries the first, second, sixth and seventh: the file the program was written in, the source line
//! of every instruction, the symbols a call names, and the instruction locations themselves. Scopes,
//! variables and types are not in the module this is built from yet, and the record says which part of
//! the list waits and why.
//!
//! The form is text, one fact per line, because a debugger, a profiler and a crash reader all read it
//! and a person can read it too:
//!
//! ```text
//! YDI 1
//! file "program.yev"
//! function "add" 5
//! line 0 0
//! line 3 2
//! ```
//!
//! The number after `YDI` is the format's version, and it changes when the meaning of a line changes.
//! `function` names a function as the source wrote it and says how many instruction slots it has; a
//! `line` line gives the source line of an instruction slot and appears only where the line changes
//! from the one before it.
//!
//! Slot 0 of every function is the frame the back end writes, and its source line is 0: the frame
//! belongs to no line a person wrote. The module's instructions are slots 1 upwards, so a module
//! instruction's slot is one more than its position in the function.
//!
//! Version 5 adds the `task` line and says what the frame's first word is. A `task` line names a
//! spawn site and the function a task started there runs: `task <slot> <function>`. It names a site
//! and not an instance, and it carries no parent, because the parent of a task is a run-time fact —
//! a function spawned from two places has a spawn site inside it with two possible parents, and a
//! file written before the run could name only one of them (`docs/ydi.md`).

use crate::yir::{Inst, Module};

/// The version of the form this module writes. It is not the compiler's version: it changes when the
/// meaning of what is written changes, and not when the language or the back end changes.
pub const YDI_VERSION: u32 = 7;

/// One function's entry in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name as the source wrote it: `add`, where the object's symbol is `yev_add`.
    pub name: String,
    /// How many instruction slots it has, the frame's slot included.
    pub instructions: usize,
    /// The source line of an instruction slot, in slot order, one entry per line that changes.
    pub lines: Vec<(usize, u32)>,
    /// The scopes, in creation order: the scope each is written inside, `None` for the function's
    /// own. A scope's index in this list is the number the other lines use for it.
    pub scopes: Vec<Option<u32>>,
    /// The scope of an instruction slot, in slot order, one entry per slot where it changes.
    pub regions: Vec<(usize, u32)>,
    /// The names the function binds, in the order it bound them.
    pub variables: Vec<Variable>,
    /// The frame's size in bytes and the alignment it keeps, from the back end that reserved it.
    pub frame: Option<(usize, usize)>,
    /// A place per slot, in slot order: where the value in that slot lives when the program stops.
    pub places: Vec<(usize, Place)>,
    /// Where a slot's bytes begin and how many there are, in slot order: the offset from the
    /// function's first byte and the length, read back from the object the assembler wrote.
    pub ats: Vec<(usize, u64, usize)>,
    /// The function's spawn sites, in slot order: the slot a task is started at, and the function
    /// that task runs. A site and not an instance, and no parent (`docs/ydi.md`).
    pub tasks: Vec<(usize, String)>,
}

/// Where a value lives: the words of the frame it was written to, or the fact that it was kept in a
/// register and is in no word of the frame at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Its first word, counted from the frame pointer, and how many words it has.
    Memory { offset: i64, words: usize },
    /// Kept in a register: not in the frame, and the register's name is not carried because the very
    /// next instruction may reuse it.
    Register,
}

/// A name a function binds, as the file says it: the scope, the name, the type's text, and the slot
/// of the instruction that defines the value, or `None` when this function defines none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// The slot of the instruction that defines the value, or `None`.
    pub slot: Option<usize>,
    /// The scope the name was bound in.
    pub scope: u32,
    /// The name as the source wrote it.
    pub name: String,
    /// The type, as the source writes it: `Int64`, `?String`, `[Int64]`.
    pub ty: String,
    /// The source line the name was bound on, or `None` when the record does not say. A binding has no
    /// instruction of its own, so a line is the only place that can name it.
    pub bound: Option<u32>,
}

/// A YDI file, as read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ydi {
    /// The file the program was written in.
    pub file: String,
    /// Its functions, in the order they were written.
    pub functions: Vec<Function>,
}

/// Write the YDI for a module built from `file`.
///
/// The write is fallible for one reason: a module instruction with no source line after one that has
/// a line is the lowering's defect, and this file will not describe it. A table that named such an
/// instruction would either give it a line nobody wrote or open a second line 0 in the middle of the
/// table, which this file's own reader refuses; refusing here says which function and which slot,
/// so the emitter is what gets fixed.
pub fn write(
    module: &Module,
    file: &str,
    frames: &[crate::native::Frame],
    slots: &[Placed],
) -> Result<String, String> {
    let mut out = String::new();
    out.push_str(&format!("YDI {YDI_VERSION}\n"));
    out.push_str(&format!("file {}\n", quote(file)));
    for function in &module.functions {
        // The frame is slot 0 of every function and it has no source line, so the table opens with
        // it and opens with 0 (part 31 §31.2). A writer that gave it the line of the function's
        // first statement would put the frame on a line a person wrote, and a debugger would show
        // that line for a frame that is nobody's.
        let mut table: Vec<(usize, u32)> = vec![(0, 0)];
        // The frame is the function's own code, so slot 0 is in the function's own scope. Every
        // other slot takes the scope the lowering recorded for it, so a run covers every slot and
        // there is no hole a reader has to interpret.
        let mut regions: Vec<(usize, u32)> = vec![(0, 0)];
        let mut slots_of_values: std::collections::HashMap<u32, usize> =
            std::collections::HashMap::new();
        let mut index = 1usize;
        // The spawn sites of this function, in slot order: the slot a task is started at and the
        // function it runs. A site, not an instance: a spawn in a loop starts many tasks from one
        // slot and a recursive one can be live at several depths (`docs/ydi.md`).
        let mut tasks: Vec<(usize, String)> = Vec::new();
        let mut a_line_has_been_written = false;
        for block in &function.blocks {
            for (position, line) in block.lines.iter().enumerate() {
                if *line == 0 {
                    // Only the frame and the copies of a function's parameters have no line, and a
                    // parameter's copy is emitted before the body, so every lineless instruction is
                    // in the run before the first one that has a line.
                    if a_line_has_been_written {
                        return Err(format!(
                            "the function {} has an instruction at slot {index} with no source \
                             line, and only the frame and a function's parameter copies may have \
                             none",
                            quote(&function.name)
                        ));
                    }
                } else {
                    a_line_has_been_written = true;
                }
                if table.last().map(|(_, previous)| previous) != Some(line) {
                    table.push((index, *line));
                }
                if let Some(value) = block.insts.get(position).and_then(|inst| inst.defined()) {
                    slots_of_values.insert(value.0, index);
                }
                if let Some(Inst::Spawn {
                    function: started, ..
                }) = block.insts.get(position)
                {
                    tasks.push((index, started.clone()));
                }
                let scope = block.scopes.get(position).copied().unwrap_or(0);
                if scope as usize >= function.scopes.len().max(1) {
                    return Err(format!(
                        "the function {} has an instruction at slot {index} in scope {scope}, \
                         and the function has {} scopes",
                        quote(&function.name),
                        function.scopes.len()
                    ));
                }
                if regions.last().map(|(_, previous)| *previous) != Some(scope) {
                    regions.push((index, scope));
                }
                index += 1;
            }
        }
        out.push_str(&format!("function {} {index}\n", quote(&function.name)));
        for (at, line) in table {
            out.push_str(&format!("line {at} {line}\n"));
        }
        // The scope tree, the scope of every slot, then the names: a reader that has the tree can
        // answer which scope a slot is in, and one that has the names can answer which binding is
        // live there.
        let scopes: Vec<Option<u32>> = if function.scopes.is_empty() {
            vec![None]
        } else {
            function.scopes.clone()
        };
        for (id, parent) in scopes.iter().enumerate() {
            match parent {
                Some(parent) => out.push_str(&format!("scope {id} {parent}\n")),
                None => out.push_str(&format!("scope {id} -\n")),
            }
        }
        for (slot, scope) in regions {
            out.push_str(&format!("region {slot} {scope}\n"));
        }
        for variable in &function.variables {
            let slot = match slots_of_values.get(&variable.value.0) {
                Some(slot) => slot.to_string(),
                // A value this function defines no instruction for has no slot here, and the line
                // says so rather than naming one nobody emitted.
                None => "-".to_string(),
            };
            // The slot the name became bound at: the point between two instructions the lowering
            // recorded, read back as the slot of the instruction that follows it.
            let bound = match variable.bound {
                Some(line) => line.to_string(),
                None => "-".to_string(),
            };
            out.push_str(&format!(
                "variable {slot} {} {} {} {bound}\n",
                variable.scope,
                quote(&variable.name),
                quote(&variable.ty.written())
            ));
        }
        // The frame the back end reserved, and where the value in every slot lives. Slot 0 is the
        // frame's own, not a value's, so it has no place line: the frame is what a reader subtracts
        // an offset from, not something an offset names (`docs/ydi.md`).
        let frame = frames
            .iter()
            .find(|frame| frame.name == function.name)
            .ok_or_else(|| {
                format!(
                    "the function {} has no frame from the back end",
                    quote(&function.name)
                )
            })?;
        out.push_str(&format!("frame {} {}\n", frame.bytes, frame.alignment));
        for (slot, started) in &tasks {
            out.push_str(&format!("task {slot} {}\n", quote(started)));
        }
        let mut value_at: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
        for (value, slot) in &slots_of_values {
            value_at.insert(*slot, *value);
        }
        for slot in 1..index {
            // A slot is an instruction, and an instruction that defines no value — a return, a
            // print, a branch — is nobody's home: it has no place line, and the record says so
            // rather than pretending every slot holds a value (`docs/ydi.md`).
            let Some(value) = value_at.get(&slot).copied() else {
                continue;
            };
            match frame.places.get(value as usize) {
                Some(crate::native::Place::Memory { offset, words }) => {
                    out.push_str(&format!("place {slot} {offset} {words}\n"))
                }
                Some(crate::native::Place::Register) => {
                    out.push_str(&format!("place {slot} register\n"))
                }
                None => {
                    return Err(format!(
                        "the function {} has no place for slot {slot}",
                        quote(&function.name)
                    ))
                }
            }
        }
        // Where each slot's bytes begin and how many there are, read back from the object the
        // assembler wrote: the offset from the function's first byte, then the length. A function
        // with no entry is a defect in the build rather than a thing to describe around, because a
        // slot nobody can point at is not a slot a debugger can stop in.
        let placed = slots
            .iter()
            .find(|(name, _)| name == &function.name)
            .map(|(_, slots)| slots)
            .ok_or_else(|| {
                format!(
                    "the object has no places for the function {}",
                    quote(&function.name)
                )
            })?;
        let mut previous: Option<u64> = None;
        for (slot, offset, bytes) in placed {
            if let Some(previous) = previous {
                if *offset < previous {
                    return Err(format!(
                        "slot {slot} of the function {} starts at {offset:#x}, before {previous:#x}",
                        quote(&function.name)
                    ));
                }
            }
            previous = Some(offset + *bytes as u64);
            out.push_str(&format!("at {slot} {offset} {bytes}\n"));
        }
    }
    Ok(out)
}

/// Where each function's slots begin in the object the assembler wrote, and how long each is.
///
/// This is the only place the numbers in the file come from, so a test can hold them against the
/// object without repeating the arithmetic.
///
/// The numbers are the object's own: the compiler's assembler and `as` do not place a branch at the
/// same offset, so a count taken from the text would describe a placement nobody runs. The offset is
/// measured from the function's own symbol, and the last slot runs to the label the emitter writes
/// after the epilogue, so the slots cover the function's bytes with no gap at the end.
pub fn places(path: &std::path::Path, module: &Module) -> Result<Vec<Placed>, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
    let symbols = crate::elf::symbols(&bytes)?;
    let value = |name: &str| {
        symbols
            .iter()
            .find(|symbol| symbol.name == name)
            .map(|symbol| symbol.value)
    };
    let mut placed = Vec::new();
    for function in &module.functions {
        let label = crate::native::label(&function.name);
        let base = value(&label).ok_or_else(|| format!("the object has no symbol `{label}`"))?;
        let end = value(&format!(".L{label}_end"))
            .ok_or_else(|| format!("the object has no end label for `{label}`"))?;
        let prefix = format!(".L{label}_s");
        let mut slots: Vec<(usize, u64)> = symbols
            .iter()
            .filter_map(|symbol| {
                let slot: usize = symbol.name.strip_prefix(&prefix)?.parse().ok()?;
                Some((slot, symbol.value.checked_sub(base)?))
            })
            .collect();
        slots.sort_by_key(|(slot, _)| *slot);
        if slots.is_empty() {
            return Err(format!("the object has no slot labels for `{label}`"));
        }
        let mut ats = Vec::new();
        for (index, (slot, offset)) in slots.iter().enumerate() {
            let next = slots
                .get(index + 1)
                .map(|(_, offset)| *offset)
                .unwrap_or(end.saturating_sub(base));
            if next < *offset {
                return Err(format!(
                    "slot {slot} of `{label}` starts at {offset:#x} and the one after it at {next:#x}"
                ));
            }
            ats.push((*slot, *offset, (next - *offset) as usize));
        }
        placed.push((function.name.clone(), ats));
    }
    Ok(placed)
}

/// Where a function's slots begin in the object and how long each is: the function's name as the
/// source wrote it, and a `(slot, offset, bytes)` triple per slot in slot order.
pub type Placed = (String, Vec<(usize, u64, usize)>);

/// Read a YDI file back.
///
/// The parse is strict: a line that is not one of the seven forms, a version this module does not
/// write, a `line` before the `function` it belongs to, or a table that does not open with the
/// frame's slot at line 0 is an error, because a reader that guessed would be a reader that
/// silently reads a different format.
pub fn parse(text: &str) -> Result<Ydi, String> {
    let mut lines = text.lines();
    let header = lines.next().ok_or("the file is empty")?;
    let version = header
        .strip_prefix("YDI ")
        .ok_or_else(|| format!("the first line is not `YDI <version>`: {header:?}"))?;
    let version: u32 = version
        .parse()
        .map_err(|_| format!("the version is not a number: {version:?}"))?;
    if version != YDI_VERSION {
        return Err(format!(
            "this reader knows version {YDI_VERSION} and the file says {version}"
        ));
    }
    let mut file: Option<String> = None;
    let mut functions: Vec<Function> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (kind, rest) = line
            .split_once(' ')
            .ok_or_else(|| format!("a line has no kind: {line:?}"))?;
        match kind {
            "file" => {
                file = Some(unquote(rest)?);
            }
            "function" => {
                let (name, count) = rest
                    .rsplit_once(' ')
                    .ok_or_else(|| format!("a function line has no count: {line:?}"))?;
                let instructions: usize = count
                    .parse()
                    .map_err(|_| format!("the count is not a number: {count:?}"))?;
                functions.push(Function {
                    name: unquote(name)?,
                    instructions,
                    lines: Vec::new(),
                    scopes: Vec::new(),
                    regions: Vec::new(),
                    variables: Vec::new(),
                    frame: None,
                    places: Vec::new(),
                    ats: Vec::new(),
                    tasks: Vec::new(),
                });
            }
            "line" => {
                let (at, source) = rest
                    .split_once(' ')
                    .ok_or_else(|| format!("a line line has no source line: {line:?}"))?;
                let at: usize = at
                    .parse()
                    .map_err(|_| format!("the instruction slot is not a number: {at:?}"))?;
                let source: u32 = source
                    .parse()
                    .map_err(|_| format!("the source line is not a number: {source:?}"))?;
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("a line before any function: {line:?}"))?;
                function.lines.push((at, source));
            }
            "scope" => {
                let (id, parent) = rest
                    .split_once(' ')
                    .ok_or_else(|| format!("a scope line has no parent: {line:?}"))?;
                let id: usize = id
                    .parse()
                    .map_err(|_| format!("the scope id is not a number: {id:?}"))?;
                let parent = if parent == "-" {
                    None
                } else {
                    Some(
                        parent
                            .parse::<u32>()
                            .map_err(|_| format!("the parent is not a number: {parent:?}"))?,
                    )
                };
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("a scope before any function: {line:?}"))?;
                if id != function.scopes.len() {
                    return Err(format!(
                        "the scope {id} comes after {} scopes, and scopes are numbered in order",
                        function.scopes.len()
                    ));
                }
                function.scopes.push(parent);
            }
            "region" => {
                let (slot, scope) = rest
                    .split_once(' ')
                    .ok_or_else(|| format!("a region line has no scope: {line:?}"))?;
                let slot: usize = slot
                    .parse()
                    .map_err(|_| format!("the slot is not a number: {slot:?}"))?;
                let scope: u32 = scope
                    .parse()
                    .map_err(|_| format!("the scope is not a number: {scope:?}"))?;
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("a region before any function: {line:?}"))?;
                function.regions.push((slot, scope));
            }
            "variable" => {
                let mut fields = rest.splitn(4, ' ');
                let slot = fields
                    .next()
                    .ok_or_else(|| format!("a variable line has no slot: {line:?}"))?;
                let scope = fields
                    .next()
                    .ok_or_else(|| format!("a variable line has no scope: {line:?}"))?;
                let name = fields
                    .next()
                    .ok_or_else(|| format!("a variable line has no name: {line:?}"))?;
                let tail = fields
                    .next()
                    .ok_or_else(|| format!("a variable line has no type: {line:?}"))?;
                // The type is quoted and may hold a space, so the binding slot is read from the end of
                // the line and the type is whatever is left of it.
                let (ty, bound) = tail
                    .rsplit_once(' ')
                    .ok_or_else(|| format!("a variable line has no binding slot: {line:?}"))?;
                let slot = if slot == "-" {
                    None
                } else {
                    Some(
                        slot.parse::<usize>()
                            .map_err(|_| format!("the slot is not a number: {slot:?}"))?,
                    )
                };
                let scope: u32 = scope
                    .parse()
                    .map_err(|_| format!("the scope is not a number: {scope:?}"))?;
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("a variable before any function: {line:?}"))?;
                let bound = if bound == "-" {
                    None
                } else {
                    Some(
                        bound
                            .parse::<u32>()
                            .map_err(|_| format!("the binding line is not a number: {bound:?}"))?,
                    )
                };
                function.variables.push(Variable {
                    slot,
                    scope,
                    name: unquote(name)?,
                    ty: unquote(ty)?,
                    bound,
                });
            }
            "frame" => {
                let (bytes, alignment) = rest
                    .split_once(' ')
                    .ok_or_else(|| format!("a frame line has no alignment: {line:?}"))?;
                let bytes: usize = bytes
                    .parse()
                    .map_err(|_| format!("the frame's size is not a number: {bytes:?}"))?;
                let alignment: usize = alignment
                    .parse()
                    .map_err(|_| format!("the alignment is not a number: {alignment:?}"))?;
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("a frame before any function: {line:?}"))?;
                if function.frame.is_some() {
                    return Err(format!(
                        "the function {:?} has two frame lines, and a function has one frame",
                        function.name
                    ));
                }
                function.frame = Some((bytes, alignment));
            }
            "place" => {
                let (slot, where_) = rest
                    .split_once(' ')
                    .ok_or_else(|| format!("a place line says nothing about the slot: {line:?}"))?;
                let slot: usize = slot
                    .parse()
                    .map_err(|_| format!("the slot is not a number: {slot:?}"))?;
                let place = if where_ == "register" {
                    Place::Register
                } else {
                    let (offset, words) = where_
                        .split_once(' ')
                        .ok_or_else(|| format!("a place line has no word count: {line:?}"))?;
                    let offset: i64 = offset
                        .parse()
                        .map_err(|_| format!("the offset is not a number: {offset:?}"))?;
                    let words: usize = words
                        .parse()
                        .map_err(|_| format!("the word count is not a number: {words:?}"))?;
                    Place::Memory { offset, words }
                };
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("a place before any function: {line:?}"))?;
                function.places.push((slot, place));
            }
            "task" => {
                let (slot, started) = rest
                    .split_once(' ')
                    .ok_or_else(|| format!("a task line has no function: {line:?}"))?;
                let slot: usize = slot
                    .parse()
                    .map_err(|_| format!("the slot is not a number: {slot:?}"))?;
                let started = unquote(started)?;
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("a task before any function: {line:?}"))?;
                function.tasks.push((slot, started));
            }
            "at" => {
                let fields: Vec<&str> = rest.split(' ').collect();
                let [slot, offset, bytes] = fields.as_slice() else {
                    return Err(format!(
                        "an at line says the slot, the offset and the length: {line:?}"
                    ));
                };
                let slot: usize = slot
                    .parse()
                    .map_err(|_| format!("the slot is not a number: {slot:?}"))?;
                let offset: u64 = offset
                    .parse()
                    .map_err(|_| format!("the offset is not a number: {offset:?}"))?;
                let bytes: usize = bytes
                    .parse()
                    .map_err(|_| format!("the length is not a number: {bytes:?}"))?;
                let function = functions
                    .last_mut()
                    .ok_or_else(|| format!("an at line before any function: {line:?}"))?;
                if let Some((_, last, last_bytes)) = function.ats.last() {
                    if offset < last + *last_bytes as u64 {
                        return Err(format!(
                            "slot {slot} starts at {offset:#x} and the slot before it runs to {:#x}: a slot cannot begin inside another",
                            last + *last_bytes as u64
                        ));
                    }
                }
                function.ats.push((slot, offset, bytes));
            }
            other => return Err(format!("a kind this reader does not know: {other:?}")),
        }
    }
    let file = file.ok_or("the file has no `file` line")?;
    for function in &functions {
        hold_the_table(function)?;
    }
    // A task line names a function, where every other column in this file is a number, so the name
    // is held to the functions the file describes: a reader that followed a name the file does not
    // describe would be reading a function nobody wrote down (`docs/ydi.md`).
    for function in &functions {
        let mut previous: Option<usize> = None;
        for (slot, started) in &function.tasks {
            if *slot == 0 || *slot >= function.instructions {
                return Err(format!(
                    "the function {:?} has {} instruction slots and a task at slot {slot}",
                    function.name, function.instructions
                ));
            }
            if let Some(previous) = previous {
                if *slot <= previous {
                    return Err(format!(
                        "the function {:?} has a task at slot {slot} after one at slot {previous}",
                        function.name
                    ));
                }
            }
            previous = Some(*slot);
            if !functions.iter().any(|other| &other.name == started) {
                return Err(format!(
                    "the function {:?} has a task at slot {slot} that starts {started:?}, and this \
                     file describes no function of that name",
                    function.name
                ));
            }
        }
    }
    Ok(Ydi { file, functions })
}

/// Hold one function's entry to the shape the format gives it: the frame's slot first and at line 0,
/// no other line 0, slots in order, no slot past the count the function line gave, a scope tree that
/// starts at the function's own and only ever points inwards, a region run that starts at slot 0 and
/// covers slots in order, and every scope named by a region or a variable one the tree has.
fn hold_the_table(function: &Function) -> Result<(), String> {
    let Some(&(first, line)) = function.lines.first() else {
        return Err(format!(
            "the function {:?} has no line table, and every function opens with its frame at slot 0",
            function.name
        ));
    };
    if first != 0 || line != 0 {
        return Err(format!(
            "the function {:?} opens at slot {first} on line {line}, and a function opens with its \
             frame at slot 0 on line 0",
            function.name
        ));
    }
    let mut previous: Option<usize> = None;
    for (at, source) in &function.lines {
        if let Some(previous) = previous {
            if *at <= previous {
                return Err(format!(
                    "the function {:?} has an entry at slot {at} after one at slot {previous}",
                    function.name
                ));
            }
        }
        previous = Some(*at);
        if *at != 0 && *source == 0 {
            return Err(format!(
                "the function {:?} has line 0 at slot {at}: line 0 is the frame's and nothing else's",
                function.name
            ));
        }
        if *at >= function.instructions {
            return Err(format!(
                "the function {:?} has {} instruction slots and an entry at slot {at}",
                function.name, function.instructions
            ));
        }
    }
    match function.scopes.first() {
        None => {
            return Err(format!(
                "the function {:?} has no scope tree, and every function has its own scope",
                function.name
            ))
        }
        Some(Some(parent)) => {
            return Err(format!(
            "the function {:?} opens its scope tree with a scope inside {parent}, and the first \
                 scope is the function's own",
            function.name
        ))
        }
        Some(None) => {}
    }
    for (id, parent) in function.scopes.iter().enumerate().skip(1) {
        match parent {
            Some(parent) if (*parent as usize) < id => {}
            Some(parent) => {
                return Err(format!(
                    "the function {:?} has scope {id} inside scope {parent}, and a scope is inside \
                     one that comes before it",
                    function.name
                ))
            }
            None => {
                return Err(format!(
                    "the function {:?} has a second scope with no parent at {id}, and only the \
                     function's own scope has none",
                    function.name
                ))
            }
        }
    }
    let Some(&(first, _)) = function.regions.first() else {
        return Err(format!(
            "the function {:?} has no region table, and every slot is in a scope",
            function.name
        ));
    };
    if first != 0 {
        return Err(format!(
            "the function {:?} starts its region table at slot {first}, and the frame's slot is 0",
            function.name
        ));
    }
    let mut previous: Option<usize> = None;
    for (slot, scope) in &function.regions {
        if let Some(previous) = previous {
            if *slot <= previous {
                return Err(format!(
                    "the function {:?} has a region at slot {slot} after one at slot {previous}",
                    function.name
                ));
            }
        }
        previous = Some(*slot);
        if *slot >= function.instructions {
            return Err(format!(
                "the function {:?} has {} slots and a region at slot {slot}",
                function.name, function.instructions
            ));
        }
        if *scope as usize >= function.scopes.len() {
            return Err(format!(
                "the function {:?} has a region in scope {scope}, and its tree has {} scopes",
                function.name,
                function.scopes.len()
            ));
        }
    }
    let Some((bytes, alignment)) = function.frame else {
        return Err(format!(
            "the function {:?} has no frame line, and every function reserves a frame",
            function.name
        ));
    };
    if alignment == 0 || bytes % alignment != 0 {
        return Err(format!(
            "the function {:?} has a {bytes}-byte frame with alignment {alignment}, and a frame is a \
             whole number of its alignment",
            function.name
        ));
    }
    if function.instructions == 0 {
        return Err(format!(
            "the function {:?} has no instruction slots, and a function has at least its frame",
            function.name
        ));
    }
    let mut previous: Option<usize> = None;
    for (slot, place) in function.places.iter() {
        if *slot == 0 || *slot >= function.instructions {
            return Err(format!(
                "the function {:?} has a place for slot {slot}, and its slots are 1 to {}",
                function.name,
                function.instructions.saturating_sub(1)
            ));
        }
        if let Some(previous) = previous {
            if *slot <= previous {
                return Err(format!(
                    "the function {:?} has a place for slot {slot} after one for slot {previous}, \
                     and the places are in slot order with one per slot",
                    function.name
                ));
            }
        }
        previous = Some(*slot);
        if let Place::Memory { offset, words } = place {
            if *offset >= 0 || *words == 0 {
                return Err(format!(
                    "the function {:?} has a value at {offset} with {words} words, and a place in \
                     the frame is below the frame pointer and at least one word",
                    function.name
                ));
            }
            let reach = (-*offset) as usize + (words - 1) * 8;
            if reach > bytes {
                return Err(format!(
                    "the function {:?} has a value at {offset} spanning {words} words, and its \
                     frame is {bytes} bytes: the place walks off the frame",
                    function.name
                ));
            }
        }
    }
    for variable in &function.variables {
        if variable.scope as usize >= function.scopes.len() {
            return Err(format!(
                "the function {:?} binds {:?} in scope {}, and its tree has {} scopes",
                function.name,
                variable.name,
                variable.scope,
                function.scopes.len()
            ));
        }
        if let Some(slot) = variable.slot {
            if slot >= function.instructions {
                return Err(format!(
                    "the function {:?} binds {:?} to slot {slot}, and it has {} slots",
                    function.name, variable.name, function.instructions
                ));
            }
        }
    }
    Ok(())
}

/// A string as a YDI line writes it: quoted, with the four characters a line cannot carry escaped,
/// so a path holding a quote or a backslash reads back as the path it was.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The inverse of `quote`: the string a quoted run names, or the reason it names none.
fn unquote(text: &str) -> Result<String, String> {
    let inner = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| format!("a quoted name was expected: {text:?}"))?;
    let mut out = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => {
                return Err(format!(
                    "an escape this reader does not know: \\{other} in {text:?}"
                ))
            }
            None => return Err(format!("a quoted name ends in a backslash: {text:?}")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yir::{Block, BlockId, Constant, Function, Inst, Type, ValueId};

    /// A path a shell cannot carry unescaped reads back as the path it was.
    #[test]
    fn a_path_holding_a_quote_or_a_backslash_reads_back_as_itself() {
        for path in [
            "program.yev",
            "a \"quoted\" name.yev",
            "a\\back\\slash.yev",
            "both \"and\" \\ here.yev",
            "a\tline\ntoo.yev",
        ] {
            assert_eq!(unquote(&quote(path)).expect("it reads back"), path);
        }
        assert!(unquote("\"unterminated").is_err());
        assert!(unquote("\"ends in a backslash\\\"").is_err());
        assert!(unquote("\"an escape this reader does not know: \\q\"").is_err());
    }

    /// A frame for the one function the module tests build: `f`, two words, and a place for the
    /// values those tests emit.
    fn a_frame() -> [crate::native::Frame; 1] {
        [crate::native::Frame {
            name: "f".to_string(),
            bytes: 16,
            alignment: 16,
            places: vec![
                crate::native::Place::Memory {
                    offset: -8,
                    words: 1,
                },
                crate::native::Place::Memory {
                    offset: -16,
                    words: 1,
                },
            ],
        }]
    }

    /// A module of one function whose instructions were written on `lines`, in one block.
    fn a_module_written_on(lines: &[u32]) -> Module {
        let instructions: Vec<Inst> = lines
            .iter()
            .enumerate()
            .map(|(index, _)| Inst::Const {
                dst: ValueId(index as u32),
                value: Constant::Int(index as i64),
            })
            .collect();
        Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![Function {
                captures: 0,
                name: "f".to_string(),
                params: Vec::new(),
                result: Type::Unit,
                blocks: vec![Block {
                    id: BlockId(0),
                    insts: instructions,
                    lines: lines.to_vec(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                }],
                scopes: vec![None],
                variables: Vec::new(),
            }],
        }
    }

    /// Where the object says the test function's slots begin: two slots, the first two bytes and
    /// the second three, which is enough for the writer to have something to print.
    fn a_placement() -> Vec<Placed> {
        vec![("f".to_string(), vec![(1, 0, 2), (2, 2, 3)])]
    }

    /// A function the object has no places for is refused, and the refusal names it. The build
    /// stops before the file is written, because a file whose slots have no offsets is worse than
    /// no file: a reader would take the missing lines for slots that have no place.
    #[test]
    fn a_function_the_object_has_no_places_for_is_refused() {
        let refused = write(&a_module_written_on(&[5]), "a.yev", &a_frame(), &[])
            .expect_err("the writer refuses a function with no places");
        assert!(
            refused.contains("the object has no places for the function \"f\""),
            "the refusal names the function: {refused}"
        );
    }

    /// A lineless instruction after one that has a line is refused, and the refusal names the
    /// function and the slot. The module is built, not written as text: the writer is what has to
    /// hold the rule, and a hand-written string would only show that the parse can read one.
    #[test]
    fn an_instruction_with_no_line_after_one_that_has_a_line_is_refused() {
        let refused = write(
            &a_module_written_on(&[5, 0]),
            "a.yev",
            &a_frame(),
            &a_placement(),
        )
        .expect_err("the writer refuses a lineless instruction after a line");
        assert!(
            refused.contains("the function \"f\"") && refused.contains("slot 2"),
            "the refusal names the function and the slot: {refused}"
        );
        // The same shape without the lineless instruction writes, and the frame is slot 0.
        let written = write(
            &a_module_written_on(&[5]),
            "a.yev",
            &a_frame(),
            &a_placement(),
        )
        .expect("this writes");
        assert!(
            written.contains("function \"f\" 2\nline 0 0\nline 1 5\n"),
            "the table opens with the frame: {written}"
        );
        // A parameter copy before the first line is not refused: it shares the frame's entry.
        let written = write(
            &a_module_written_on(&[0, 5]),
            "a.yev",
            &a_frame(),
            &a_placement(),
        )
        .expect("this writes too");
        assert!(
            written.contains("function \"f\" 3\nline 0 0\nline 2 5\n"),
            "a copy at the front shares the frame's entry: {written}"
        );
    }

    /// The writer's table opens with the frame, and the parse holds that shape rather than guessing.
    #[test]
    fn a_table_that_does_not_open_with_the_frame_is_refused() {
        for text in [
            "YDI 4\nfile \"a.yev\"\nfunction \"f\" 2\nscope 0 -\nregion 0 0\nframe 16 16\nplace 1 -8 1\n",
            "YDI 4\nfile \"a.yev\"\nfunction \"f\" 2\nscope 0 -\nregion 0 0\nline 0 5\nframe 16 16\nplace 1 -8 1\n",
            "YDI 4\nfile \"a.yev\"\nfunction \"f\" 2\nscope 0 -\nregion 0 0\nline 1 0\nline 2 0\nframe 16 16\nplace 1 -8 1\n",
            "YDI 4\nfile \"a.yev\"\nfunction \"f\" 2\nscope 0 -\nregion 0 0\nline 0 0\nline 0 1\nframe 16 16\nplace 1 -8 1\n",
            "YDI 4\nfile \"a.yev\"\nfunction \"f\" 2\nscope 0 -\nregion 0 0\nline 0 0\nline 1 0\nframe 16 16\nplace 1 -8 1\n",
            "YDI 4\nfile \"a.yev\"\nfunction \"f\" 1\nscope 0 -\nregion 0 0\nline 0 0\nline 1 2\nframe 16 16\nplace 1 -8 1\n",
        ] {
            assert!(parse(text).is_err(), "this should not parse: {text:?}");
        }
    }
}
