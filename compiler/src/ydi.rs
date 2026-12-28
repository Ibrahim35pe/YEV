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

use crate::yir::Module;

/// The version of the form this module writes. It is not the compiler's version: it changes when the
/// meaning of what is written changes, and not when the language or the back end changes.
pub const YDI_VERSION: u32 = 1;

/// One function's entry in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name as the source wrote it: `add`, where the object's symbol is `yev_add`.
    pub name: String,
    /// How many instruction slots it has, the frame's slot included.
    pub instructions: usize,
    /// The source line of an instruction slot, in slot order, one entry per line that changes.
    pub lines: Vec<(usize, u32)>,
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
pub fn write(module: &Module, file: &str) -> Result<String, String> {
    let mut out = String::new();
    out.push_str(&format!("YDI {YDI_VERSION}\n"));
    out.push_str(&format!("file {}\n", quote(file)));
    for function in &module.functions {
        // The frame is slot 0 of every function and it has no source line, so the table opens with
        // it and opens with 0 (part 31 §31.2). A writer that gave it the line of the function's
        // first statement would put the frame on a line a person wrote, and a debugger would show
        // that line for a frame that is nobody's.
        let mut table: Vec<(usize, u32)> = vec![(0, 0)];
        let mut index = 1usize;
        let mut a_line_has_been_written = false;
        for block in &function.blocks {
            for line in &block.lines {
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
                index += 1;
            }
        }
        out.push_str(&format!("function {} {index}\n", quote(&function.name)));
        for (at, line) in table {
            out.push_str(&format!("line {at} {line}\n"));
        }
    }
    Ok(out)
}

/// Read a YDI file back.
///
/// The parse is strict: a line that is not one of the three forms, a version this module does not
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
            other => return Err(format!("a kind this reader does not know: {other:?}")),
        }
    }
    let file = file.ok_or("the file has no `file` line")?;
    for function in &functions {
        hold_the_table(function)?;
    }
    Ok(Ydi { file, functions })
}

/// Hold one function's table to the shape the format gives it: the frame's slot first and at line 0,
/// no other line 0, slots in order, and no slot past the count the function line gave.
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
                name: "f".to_string(),
                params: Vec::new(),
                result: Type::Unit,
                blocks: vec![Block {
                    id: BlockId(0),
                    insts: instructions,
                    lines: lines.to_vec(),
                    scopes: Vec::new(),
                }],
                scopes: vec![None],
                variables: Vec::new(),
            }],
        }
    }

    /// A lineless instruction after one that has a line is refused, and the refusal names the
    /// function and the slot. The module is built, not written as text: the writer is what has to
    /// hold the rule, and a hand-written string would only show that the parse can read one.
    #[test]
    fn an_instruction_with_no_line_after_one_that_has_a_line_is_refused() {
        let refused = write(&a_module_written_on(&[5, 0]), "a.yev")
            .expect_err("the writer refuses a lineless instruction after a line");
        assert!(
            refused.contains("the function \"f\"") && refused.contains("slot 2"),
            "the refusal names the function and the slot: {refused}"
        );
        // The same shape without the lineless instruction writes, and the frame is slot 0.
        let written = write(&a_module_written_on(&[5]), "a.yev").expect("this writes");
        assert!(
            written.contains("function \"f\" 2\nline 0 0\nline 1 5\n"),
            "the table opens with the frame: {written}"
        );
        // A parameter copy before the first line is not refused: it shares the frame's entry.
        let written = write(&a_module_written_on(&[0, 5]), "a.yev").expect("this writes too");
        assert!(
            written.contains("function \"f\" 3\nline 0 0\nline 2 5\n"),
            "a copy at the front shares the frame's entry: {written}"
        );
    }

    /// The writer's table opens with the frame, and the parse holds that shape rather than guessing.
    #[test]
    fn a_table_that_does_not_open_with_the_frame_is_refused() {
        for text in [
            "YDI 1\nfile \"a.yev\"\nfunction \"f\" 2\n",
            "YDI 1\nfile \"a.yev\"\nfunction \"f\" 2\nline 0 5\n",
            "YDI 1\nfile \"a.yev\"\nfunction \"f\" 2\nline 1 0\nline 2 0\n",
            "YDI 1\nfile \"a.yev\"\nfunction \"f\" 2\nline 0 0\nline 0 1\n",
            "YDI 1\nfile \"a.yev\"\nfunction \"f\" 2\nline 0 0\nline 1 0\n",
            "YDI 1\nfile \"a.yev\"\nfunction \"f\" 1\nline 0 0\nline 1 2\n",
        ] {
            assert!(parse(text).is_err(), "this should not parse: {text:?}");
        }
    }
}
