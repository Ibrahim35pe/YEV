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
//! function "add" 12
//! line 0 3
//! line 4 4
//! ```
//!
//! The number after `YDI` is the format's version, and it changes when the meaning of a line changes.
//! `function` names a symbol and how many instruction slots it has; a `line` line gives the source
//! line of an instruction index and appears only where the line changes from the one before it.

use crate::yir::Module;

/// The version of the form this module writes. It is not the compiler's version: it changes when the
/// meaning of what is written changes, and not when the language or the back end changes.
pub const YDI_VERSION: u32 = 1;

/// One function's entry in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name, which is the symbol a call names.
    pub name: String,
    /// How many instruction slots it has.
    pub instructions: usize,
    /// The source line of an instruction index, in index order, one entry per line that changes.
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
pub fn write(module: &Module, file: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("YDI {YDI_VERSION}\n"));
    out.push_str(&format!("file {file:?}\n"));
    for function in &module.functions {
        let mut table: Vec<(usize, u32)> = Vec::new();
        let mut index = 0usize;
        for block in &function.blocks {
            for line in &block.lines {
                if table.last().map(|(_, previous)| previous) != Some(line) {
                    table.push((index, *line));
                }
                index += 1;
            }
        }
        out.push_str(&format!("function {:?} {index}\n", function.name));
        for (at, line) in table {
            out.push_str(&format!("line {at} {line}\n"));
        }
    }
    out
}

/// Read a YDI file back.
///
/// The parse is strict: a line that is not one of the three forms, a version this module does not
/// write, or a `line` before the `function` it belongs to is an error, because a reader that guessed
/// would be a reader that silently reads a different format.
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
                    .map_err(|_| format!("the instruction index is not a number: {at:?}"))?;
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
    Ok(Ydi { file, functions })
}

fn unquote(text: &str) -> Result<String, String> {
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        Ok(text[1..text.len() - 1].to_string())
    } else {
        Err(format!("a quoted name was expected: {text:?}"))
    }
}
