//! The language server over standard input and output.
//!
//! The wire is `Content-Length` framing and JSON. The JSON is read and written by hand because this
//! compiler has no dependencies and adding one is not a decision this module makes. Only the fields the
//! protocol needs are read: a request's `id` and `method`, the `params` it carries, and the text of a
//! document the client has opened.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crate::lsp;
use crate::source::Source;

/// The most bytes one frame may state.
///
/// A client sends a whole file's text with `didOpen`, so this cannot be small: a source file that a person
/// wrote is the size it is. It still has to be a number a client cannot use to hurt the process, because
/// the length arrives before any of the bytes do and is trusted for the allocation. Sixty-four mebibytes
/// holds a source file far larger than any a person types, and it is a number a hostile header cannot turn
/// into an allocation that takes the server down.
pub const MAX_FRAME: usize = 64 * 1024 * 1024;

/// What one read of the wire produced.
pub enum Frame {
    /// A complete body.
    Body(String),
    /// The stream ended cleanly between frames.
    End,
    /// A frame that cannot be read. `resynchronised` says whether the bytes after it can still be read as
    /// the next frame: a frame whose length is known but refused leaves the stream in step, and one whose
    /// length is unknown does not.
    Broken {
        /// What was wrong, for the log and for the answer the client gets.
        why: String,
        /// Whether reading can go on.
        resynchronised: bool,
    },
}

/// Read one frame: its headers, then exactly the body its `Content-Length` promises.
pub fn read_frame(reader: &mut impl BufRead) -> Frame {
    let mut length: Option<usize> = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => return Frame::End,
            Ok(_) => {}
            Err(error) => {
                return Frame::Broken {
                    why: format!("the header was not read: {error}"),
                    resynchronised: false,
                }
            }
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                match value.trim().parse::<usize>() {
                    Ok(parsed) => length = Some(parsed),
                    Err(_) => {
                        return Frame::Broken {
                            why: format!(
                                "`Content-Length: {}` is not a number of bytes",
                                value.trim()
                            ),
                            resynchronised: false,
                        }
                    }
                }
            }
        }
    }
    let Some(length) = length else {
        return Frame::Broken {
            why: "the frame has no `Content-Length`".to_string(),
            resynchronised: false,
        };
    };
    if length > MAX_FRAME {
        // The length is refused before a byte of the body is read or reserved. Nothing is skipped: the
        // stated length is the thing that cannot be trusted, so the bytes after it are read as the next
        // frame rather than a claim of a billion of them being believed twice.
        return Frame::Broken {
            why: format!(
                "the frame states {length} bytes and the most this server reads is {MAX_FRAME}"
            ),
            resynchronised: true,
        };
    }
    let mut body = vec![0u8; length];
    if let Err(error) = reader.read_exact(&mut body) {
        return Frame::Broken {
            why: format!("the body was not read: {error}"),
            resynchronised: false,
        };
    }
    match String::from_utf8(body) {
        Ok(text) => Frame::Body(text),
        Err(_) => Frame::Broken {
            why: "the body is not UTF-8".to_string(),
            resynchronised: false,
        },
    }
}

/// Write one frame: its `Content-Length` header, a blank line, and the body.
pub fn write_frame(out: &mut impl Write, body: &str) -> std::io::Result<()> {
    write!(out, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    out.flush()
}

/// The raw JSON of a field of an object, as it is written.
///
/// The object's own text is searched at its top level only: a field of a nested object is found by
/// handing that object's text to this function, which is what `params` is for.
pub fn field<'a>(object: &'a str, name: &str) -> Option<&'a str> {
    let bytes = object.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index] != b'{' {
        index += 1;
    }
    index += 1;
    loop {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b',') {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'"' {
            return None;
        }
        let start = index + 1;
        let mut end = start;
        let mut escaped = false;
        while end < bytes.len() {
            if escaped {
                escaped = false;
            } else if bytes[end] == b'\\' {
                escaped = true;
            } else if bytes[end] == b'"' {
                break;
            }
            end += 1;
        }
        let key = &object[start..end];
        index = end + 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b':' {
            return None;
        }
        let value = value_after(object, index + 1);
        if key == name {
            return Some(value);
        }
        if value.is_empty() {
            return None;
        }
        index = value.as_ptr() as usize - object.as_ptr() as usize + value.len();
    }
}

/// The value that starts at or after `from`, cut at the comma or bracket that ends it at its own depth.
fn value_after(object: &str, from: usize) -> &str {
    let bytes = object.as_bytes();
    let mut index = from;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if index >= bytes.len() {
        return "";
    }
    if bytes[index] == b'"' {
        let mut end = index + 1;
        let mut escaped = false;
        while end < bytes.len() {
            if escaped {
                escaped = false;
            } else if bytes[end] == b'\\' {
                escaped = true;
            } else if bytes[end] == b'"' {
                end += 1;
                break;
            }
            end += 1;
        }
        return &object[index..end];
    }
    if bytes[index] == b'{' || bytes[index] == b'[' {
        let open = bytes[index];
        let close = if open == b'{' { b'}' } else { b']' };
        let mut depth = 0i32;
        let mut end = index;
        let mut in_string = false;
        let mut escaped = false;
        while end < bytes.len() {
            let byte = bytes[end];
            if in_string {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    in_string = false;
                }
            } else if byte == b'"' {
                in_string = true;
            } else if byte == open {
                depth += 1;
            } else if byte == close {
                depth -= 1;
                if depth == 0 {
                    return &object[index..=end];
                }
            }
            end += 1;
        }
        return &object[index..];
    }
    let mut end = index;
    while end < bytes.len() && bytes[end] != b',' && bytes[end] != b'}' && bytes[end] != b']' {
        end += 1;
    }
    object[index..end].trim()
}

/// The text of a JSON string as written, with the escapes the protocol uses turned back into characters.
pub fn string_value(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next()? {
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '/' => out.push('/'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'u' => {
                let digits: String = characters.by_ref().take(4).collect();
                let code = u32::from_str_radix(&digits, 16).ok()?;
                // A surrogate pair arrives as two `\u` escapes; the first half is held until the second
                // arrives, and a lone surrogate becomes the replacement character rather than a panic.
                if (0xD800..0xDC00).contains(&code) {
                    let rest: String = characters.by_ref().take(6).collect();
                    if let Some(second) = rest.strip_prefix("\\u") {
                        if let Ok(low) = u32::from_str_radix(second, 16) {
                            if (0xDC00..0xE000).contains(&low) {
                                let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                out.push(char::from_u32(combined).unwrap_or('\u{FFFD}'));
                                continue;
                            }
                        }
                    }
                    out.push('\u{FFFD}');
                } else {
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
            }
            other => out.push(other),
        }
    }
    Some(out)
}

/// A string as JSON, with the characters that would end it escaped.
pub fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if (other as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", other as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A document the client has opened, by path, with its text.
#[derive(Default)]
pub struct Buffers {
    texts: HashMap<String, String>,
    /// The version the client gave each text with, so an edit can say which version it was computed
    /// against: an editor that has moved on refuses the edit instead of applying ranges that no longer
    /// mean what they did.
    versions: HashMap<String, i64>,
}

impl Buffers {
    /// The text the client gave for a path, if it has given one.
    pub fn get(&self, path: &str) -> Option<&String> {
        self.texts.get(path)
    }

    /// Record the text a client sent for a path, with the version it sent it as.
    pub fn put(&mut self, path: &str, text: String, version: Option<i64>) {
        self.texts.insert(path.to_string(), text);
        match version {
            Some(version) => {
                self.versions.insert(path.to_string(), version);
            }
            None => {
                self.versions.remove(path);
            }
        }
    }

    /// The version the client last sent for a path, if it sent one.
    pub fn version_of(&self, path: &str) -> Option<i64> {
        self.versions.get(path).copied()
    }

    /// The text the client gave for a path, comparing the path as the project walks it with the one the
    /// client sent.
    pub fn text_for(&self, path: &Path) -> Option<String> {
        let name = path.display().to_string();
        if let Some(text) = self.texts.get(&name) {
            return Some(text.clone());
        }
        let wanted = std::fs::canonicalize(path).ok()?;
        self.texts
            .iter()
            .find(|(held, _)| std::fs::canonicalize(held).ok().as_ref() == Some(&wanted))
            .map(|(_, text)| text.clone())
    }

    /// Forget a path the client closed.
    pub fn remove(&mut self, path: &str) {
        self.texts.remove(path);
    }
}

/// A path from a `file://` URI, as the protocol writes it.
pub fn path_of(uri: &str) -> String {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let mut out = String::new();
    let bytes = rest.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&rest[index + 1..index + 3], 16) {
                out.push(value as char);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index] as char);
        index += 1;
    }
    out
}

/// An answer to one question, ready to be sent: the body of a response, or nothing for a notification.
pub enum Reply {
    /// Nothing is sent.
    Nothing,
    /// One or more response bodies, in order.
    Bodies(Vec<String>),
}

/// The answer to a request the server could not parse at all: an error with a null id, so the client is
/// not left waiting for a reply that will never come.
pub fn parse_error(why: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32700,\"message\":{}}}}}",
        quoted(why)
    )
}

/// An error response for a request whose id is known.
pub fn error_response(id: &str, code: i32, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":{}}}}}",
        quoted(message)
    )
}

/// A successful response.
pub fn result_response(id: &str, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}")
}

/// The line and UTF-16 code-unit character of a byte offset, 0-based, which is what the protocol counts.
pub fn wire_position(source: &Source, offset: usize) -> (usize, usize) {
    let (line, _) = source.line_col(offset);
    let from = source
        .region_at(offset)
        .map(|(_, start, _)| start)
        .unwrap_or(0);
    let line_start = source.text[from..offset]
        .rfind('\n')
        .map(|index| from + index + 1)
        .unwrap_or(from);
    let units: usize = source.text[line_start..offset]
        .chars()
        .map(|c| c.len_utf16())
        .sum();
    (line.saturating_sub(1), units)
}

/// The byte offset a 0-based line and UTF-16 code-unit character names, counting from `from`.
pub fn wire_offset(source: &Source, from: usize, line: usize, character: usize) -> Option<usize> {
    let wanted_line = line + 1;
    let mut offset = lsp::offset_at_from(source, from, wanted_line, 1)?;
    let mut units = 0;
    for (index, ch) in source.text[offset..].char_indices() {
        if units == character {
            return Some(offset + index);
        }
        if ch == '\n' {
            break;
        }
        units += ch.len_utf16();
    }
    if units == character {
        Some(
            offset
                + source.text[offset..]
                    .find('\n')
                    .unwrap_or(source.text.len() - offset),
        )
    } else {
        let _ = &mut offset;
        None
    }
}

/// Serve the protocol on the given streams until the client exits. The number returned is the process's
/// exit code: 0 after a `shutdown` and an `exit`, 1 for an exit without one.
pub fn serve(
    mut input: impl BufRead,
    mut output: impl Write,
    root: Option<PathBuf>,
) -> std::io::Result<i32> {
    let mut buffers = Buffers::default();
    let mut shutting_down = false;
    loop {
        let body = match read_frame(&mut input) {
            Frame::Body(body) => body,
            Frame::End => return Ok(if shutting_down { 0 } else { 1 }),
            Frame::Broken {
                why,
                resynchronised,
            } => {
                // The client is told the frame could not be read either way; whether reading goes on
                // depends on whether the frame's boundary is known.
                write_frame(&mut output, &parse_error(&why))?;
                if resynchronised {
                    eprintln!("yev lsp: {why}");
                    continue;
                }
                eprintln!("yev lsp: {why}; the stream cannot be read further");
                return Ok(1);
            }
        };
        match handle(&body, &mut buffers, &root, &mut shutting_down) {
            Reply::Nothing => {}
            Reply::Bodies(bodies) => {
                for one in bodies {
                    write_frame(&mut output, &one)?;
                }
            }
        }
        if body.contains("\"method\":\"exit\"") {
            return Ok(if shutting_down { 0 } else { 1 });
        }
    }
}

/// Handle one body.
fn handle(
    body: &str,
    buffers: &mut Buffers,
    root: &Option<PathBuf>,
    shutting_down: &mut bool,
) -> Reply {
    let Some(method) = field(body, "method").and_then(string_value) else {
        return Reply::Bodies(vec![parse_error("the request has no `method`")]);
    };
    let id = field(body, "id").map(|raw| raw.trim().to_string());
    let params = field(body, "params").unwrap_or("{}");
    match method.as_str() {
        "initialize" => {
            let Some(id) = id else { return Reply::Nothing };
            Reply::Bodies(vec![result_response(&id, capabilities())])
        }
        "initialized" => Reply::Nothing,
        "shutdown" => {
            *shutting_down = true;
            match id {
                Some(id) => Reply::Bodies(vec![result_response(&id, "null")]),
                None => Reply::Nothing,
            }
        }
        "exit" => Reply::Nothing,
        "textDocument/didOpen" => {
            if let Some(text) = field(params, "textDocument")
                .and_then(|document| field(document, "uri"))
                .and_then(string_value)
                .zip(
                    field(params, "textDocument")
                        .and_then(|document| field(document, "text"))
                        .and_then(string_value),
                )
            {
                let path = path_of(&text.0);
                let version = field(params, "textDocument")
                    .and_then(|document| field(document, "version"))
                    .and_then(|raw| raw.trim().parse::<i64>().ok());
                buffers.put(&path, text.1.clone(), version);
                return Reply::Bodies(published(&path, Some(&text.1), buffers, root));
            }
            Reply::Nothing
        }
        "textDocument/didChange" => {
            let path = field(params, "textDocument")
                .and_then(|document| field(document, "uri"))
                .and_then(string_value)
                .map(|uri| path_of(&uri));
            let text = field(params, "contentChanges")
                .and_then(|changes| field(changes, "text"))
                .and_then(string_value);
            let version = field(params, "textDocument")
                .and_then(|document| field(document, "version"))
                .and_then(|raw| raw.trim().parse::<i64>().ok());
            if let (Some(path), Some(text)) = (path, text) {
                buffers.put(&path, text.clone(), version);
                return Reply::Bodies(published(&path, Some(&text), buffers, root));
            }
            Reply::Nothing
        }
        "textDocument/didClose" => {
            if let Some(path) = field(params, "textDocument")
                .and_then(|document| field(document, "uri"))
                .and_then(string_value)
                .map(|uri| path_of(&uri))
            {
                buffers.remove(&path);
                // The tab is gone, so the squiggles go with it.
                return Reply::Bodies(vec![empty_publish(&path)]);
            }
            Reply::Nothing
        }
        "textDocument/prepareRename" | "textDocument/rename" => {
            let Some(id) = id else { return Reply::Nothing };
            let Some(path) = field(params, "textDocument")
                .and_then(|document| field(document, "uri"))
                .and_then(string_value)
                .map(|uri| path_of(&uri))
            else {
                return Reply::Bodies(vec![error_response(
                    &id,
                    -32602,
                    "the request names no document",
                )]);
            };
            let line = field(params, "position")
                .and_then(|position| field(position, "line"))
                .and_then(|raw| raw.trim().parse::<usize>().ok());
            let character = field(params, "position")
                .and_then(|position| field(position, "character"))
                .and_then(|raw| raw.trim().parse::<usize>().ok());
            let (Some(line), Some(character)) = (line, character) else {
                return Reply::Bodies(vec![error_response(
                    &id,
                    -32602,
                    "the request names no position",
                )]);
            };
            // A rename says what the new name is; a prepare does not have one yet.
            let new_name = field(params, "newName").and_then(string_value);
            match rename_answer(&method, &path, line, character, new_name, buffers, root) {
                Ok(answer) => Reply::Bodies(vec![result_response(&id, &answer)]),
                Err(message) => Reply::Bodies(vec![error_response(&id, -32803, &message)]),
            }
        }
        "textDocument/definition" | "textDocument/references" | "textDocument/completion" => {
            let Some(id) = id else { return Reply::Nothing };
            let Some(path) = field(params, "textDocument")
                .and_then(|document| field(document, "uri"))
                .and_then(string_value)
                .map(|uri| path_of(&uri))
            else {
                return Reply::Bodies(vec![error_response(
                    &id,
                    -32602,
                    "the request names no document",
                )]);
            };
            let line = field(params, "position")
                .and_then(|position| field(position, "line"))
                .and_then(|raw| raw.trim().parse::<usize>().ok());
            let character = field(params, "position")
                .and_then(|position| field(position, "character"))
                .and_then(|raw| raw.trim().parse::<usize>().ok());
            let (Some(line), Some(character)) = (line, character) else {
                return Reply::Bodies(vec![error_response(
                    &id,
                    -32602,
                    "the request names no position",
                )]);
            };
            match answer(&method, &path, line, character, buffers, root) {
                Ok(answer) => Reply::Bodies(vec![result_response(&id, &answer)]),
                Err(message) => Reply::Bodies(vec![error_response(&id, -32803, &message)]),
            }
        }
        other => match id {
            Some(id) => Reply::Bodies(vec![error_response(
                &id,
                -32601,
                &format!("`{other}` is not a method this server has"),
            )]),
            None => Reply::Nothing,
        },
    }
}

/// What the server can do, as `initialize` answers it.
fn capabilities() -> &'static str {
    "{\"capabilities\":{\"definitionProvider\":true,\"referencesProvider\":true,\"renameProvider\":{\"prepareRename\":true},\"completionProvider\":{\"triggerCharacters\":[\".\",\":\"]},\"textDocumentSync\":1},\"serverInfo\":{\"name\":\"yev lsp\"}}"
}

/// Answer a question about a position, from the buffers the client gave and the files on disk.
///
/// A document inside a project is answered from the project, with the client's text for every module it
/// has open: a project's answer depends on the modules together, and the text a module has in the editor
/// is the text the question is about.
fn answer(
    method: &str,
    path: &str,
    line: usize,
    character: usize,
    buffers: &Buffers,
    root: &Option<PathBuf>,
) -> Result<String, String> {
    if let Some(root) = root {
        if root.join("yev.toml").is_file() {
            let text_of = |file: &Path| buffers.text_for(file);
            let project =
                crate::project::read_project_with_text(root, &text_of).map_err(|failure| {
                    format!(
                        "the project at {} was not read: {}",
                        root.display(),
                        failure.diagnostic.message
                    )
                })?;
            let compiled = crate::compile_project(&project)
                .map_err(|diagnostic| diagnostic.message.clone())?;
            let source = compiled.source().clone();
            let from = source
                .regions()
                .iter()
                .find(|region| Path::new(&region.name) == Path::new(path))
                .map(|region| region.start)
                .ok_or_else(|| format!("`{path}` is not a module of {}", root.display()))?;
            let offset = wire_offset(&source, from, line, character)
                .ok_or_else(|| format!("`{path}` has no position {line}:{character}"))?;
            let record = lsp::record_for(compiled.program());
            return Ok(render(method, &source, &record, offset, from));
        }
    }
    let source = match buffers.get(path) {
        Some(text) => Source::new(path, text.clone()),
        None => {
            let text = std::fs::read_to_string(path).map_err(|error| {
                format!("`{path}` is not open in the client and was not read from disk: {error}")
            })?;
            Source::new(path, text)
        }
    };
    let compiled = crate::compile(&source).map_err(|diagnostic| diagnostic.message.clone())?;
    let offset = wire_offset(&source, 0, line, character)
        .ok_or_else(|| format!("`{path}` has no position {line}:{character}"))?;
    let record = lsp::record_for(compiled.program());
    Ok(render(method, &source, &record, offset, 0))
}

/// What a question about a position needed, and why it could not be answered.
enum Looked {
    /// The program the question is about did not check, with the message the compiler gave.
    Unchecked(String),
    /// The question itself does not fit the file: no such position, or no such module.
    Asked(String),
}

/// Where a question about a position is asked: the source, the record, the offset in it, and where the
/// region the question is about begins.
type Place = (Source, crate::resolver::Record, usize, usize);

/// The same lookup `answer` does, keeping why a program could not be checked apart from a question that
/// does not fit the file: a rename refuses differently in each case, and a refusal that states the wrong
/// cause is a defect.
fn looked_at(
    path: &str,
    line: usize,
    character: usize,
    buffers: &Buffers,
    root: &Option<PathBuf>,
) -> Result<Place, Looked> {
    if let Some(root) = root {
        if root.join("yev.toml").is_file() {
            let text_of = |file: &Path| buffers.text_for(file);
            let project = crate::project::read_project_with_text(root, &text_of)
                .map_err(|failure| Looked::Unchecked(failure.diagnostic.message))?;
            let compiled = crate::compile_project(&project)
                .map_err(|diagnostic| Looked::Unchecked(diagnostic.message))?;
            let source = compiled.source().clone();
            let from = source
                .regions()
                .iter()
                .find(|region| Path::new(&region.name) == Path::new(path))
                .map(|region| region.start)
                .ok_or_else(|| {
                    Looked::Asked(format!("`{path}` is not a module of {}", root.display()))
                })?;
            let offset = wire_offset(&source, from, line, character).ok_or_else(|| {
                Looked::Asked(format!("`{path}` has no position {line}:{character}"))
            })?;
            let record = lsp::record_for(compiled.program());
            return Ok((source, record, offset, from));
        }
    }
    let source = match buffers.get(path) {
        Some(text) => Source::new(path, text.clone()),
        None => {
            let text = std::fs::read_to_string(path).map_err(|error| {
                Looked::Asked(format!(
                    "`{path}` is not open in the client and was not read from disk: {error}"
                ))
            })?;
            Source::new(path, text)
        }
    };
    let compiled =
        crate::compile(&source).map_err(|diagnostic| Looked::Unchecked(diagnostic.message))?;
    let offset = wire_offset(&source, 0, line, character)
        .ok_or_else(|| Looked::Asked(format!("`{path}` has no position {line}:{character}")))?;
    let record = lsp::record_for(compiled.program());
    Ok((source, record, offset, 0))
}

/// Answer a rename: the range of the name for `prepareRename`, and the edit for `rename`.
fn rename_answer(
    method: &str,
    path: &str,
    line: usize,
    character: usize,
    new_name: Option<String>,
    buffers: &Buffers,
    root: &Option<PathBuf>,
) -> Result<String, String> {
    let (source, record, offset, _) = looked_at(path, line, character, buffers, root).map_err(
        |looked| match looked {
            // The case a person hits while editing: they rename things precisely when the code is
            // half-broken, so the refusal says what to do next rather than that rename is broken.
            Looked::Unchecked(message) => format!(
                "this file has errors, so there is nothing to rename until they are fixed: {message}"
            ),
            Looked::Asked(message) => message,
        },
    )?;
    let renaming = match method {
        "textDocument/prepareRename" => {
            let span = lsp::name_span(&record, offset).ok_or_else(|| {
                "there is no name here to rename: rename works on a name this file binds or declares"
                    .to_string()
            })?;
            // The word under the cursor, which is what the editor shows as the placeholder.
            let from = source.text[span.start..span.end].to_string();
            return Ok(format!(
                "{{\"range\":{},\"placeholder\":{}}}",
                edit_range(&source, span),
                quoted(&from)
            ));
        }
        _ => {
            let asked = new_name.clone().ok_or_else(|| {
                "the rename names no new name: an editor sends `newName` with the request"
                    .to_string()
            })?;
            lsp::rename(&record, offset, &asked)?
        }
    };
    let new_name = new_name.expect("a rename without a new name was refused above");
    let edits: Vec<String> = renaming
        .places
        .iter()
        .map(|span| {
            format!(
                "{{\"range\":{},\"newText\":{}}}",
                edit_range(&source, *span),
                quoted(&new_name)
            )
        })
        .collect();
    let version = match buffers.version_of(path) {
        Some(version) => version.to_string(),
        None => "null".to_string(),
    };
    Ok(format!(
        "{{\"documentChanges\":[{{\"textDocument\":{{\"uri\":{},\"version\":{}}},\"edits\":[{}]}}]}}",
        quoted(&format!("file://{path}")),
        version,
        edits.join(",")
    ))
}

/// The range of a span as the protocol writes it.
fn edit_range(source: &Source, span: crate::span::Span) -> String {
    let (start_line, start_character) = wire_position(source, span.start);
    let (end_line, end_character) = wire_position(source, span.end);
    format!(
        "{{\"start\":{{\"line\":{start_line},\"character\":{start_character}}},\"end\":{{\"line\":{end_line},\"character\":{end_character}}}}}"
    )
}

/// One answer as the protocol writes it: a location, a list of them, or a list of names.
fn render(
    method: &str,
    source: &Source,
    record: &crate::resolver::Record,
    offset: usize,
    from: usize,
) -> String {
    let location = |span: crate::span::Span| -> String {
        let (line, character) = wire_position(source, span.start);
        format!(
            "{{\"uri\":{},\"range\":{{\"start\":{{\"line\":{line},\"character\":{character}}},\"end\":{{\"line\":{line},\"character\":{character}}}}}}}",
            quoted(&format!("file://{}", source.name_at(span.start)))
        )
    };
    let _ = from;
    match method {
        "textDocument/definition" => match lsp::definition(record, offset) {
            Some(span) => location(span),
            None => "null".to_string(),
        },
        "textDocument/references" => {
            let places: Vec<String> = lsp::references(record, offset)
                .into_iter()
                .map(location)
                .collect();
            format!("[{}]", places.join(","))
        }
        _ => {
            let region_end = source
                .regions()
                .iter()
                .map(|region| region.start)
                .find(|start| *start > from)
                .unwrap_or(source.text.len());
            let items: Vec<String> = lsp::completion(record, offset, (from, region_end))
                .into_iter()
                .map(|name| format!("{{\"label\":{}}}", quoted(&name)))
                .collect();
            format!("[{}]", items.join(","))
        }
    }
}

/// One diagnostic as the protocol carries it: the range from the same two functions the answers use, the
/// severity as a number, the code as a string, its link target in `codeDescription`, and the message alone -
/// no caret art and no code prefix, because an editor draws its own range and shows the link.
fn diagnostic_entry(
    code: &str,
    message: &str,
    span: crate::span::Span,
    source: &Source,
    severity: u8,
) -> String {
    let (start_line, start_character) = wire_position(source, span.start);
    let (end_line, end_character) = wire_position(source, span.end);
    format!(
        "{{\"range\":{{\"start\":{{\"line\":{start_line},\"character\":{start_character}}},\"end\":{{\"line\":{end_line},\"character\":{end_character}}}}},\"severity\":{severity},\"code\":{},\"codeDescription\":{{\"href\":{}}},\"source\":\"yev\",\"message\":{}}}",
        quoted(code),
        quoted(&format!(
            "{}#{}",
            crate::diagnostic::DOCUMENTED_AT,
            code.to_lowercase()
        )),
        quoted(message)
    )
}

/// The bodies that publish a document's diagnostics, grouped by the file each one is written in: a project's
/// error can be in a module other than the one the client asked about.
fn published(
    path: &str,
    text: Option<&String>,
    buffers: &Buffers,
    root: &Option<PathBuf>,
) -> Vec<String> {
    let Some(text) = text else {
        return vec![empty_publish(path)];
    };
    let mut by_file: Vec<(String, Vec<String>)> = Vec::new();
    let mut push =
        |file: String, entry: String| match by_file.iter_mut().find(|(name, _)| name == &file) {
            Some((_, entries)) => entries.push(entry),
            None => by_file.push((file, vec![entry])),
        };
    if let Some(root) = root {
        if root.join("yev.toml").is_file() {
            let project = match crate::project::read_project_with_text(root, &|file: &Path| {
                buffers.text_for(file)
            }) {
                Ok(project) => project,
                Err(_) => return vec![empty_publish(path)],
            };
            match crate::compile_project(&project) {
                Ok(compiled) => {
                    let source = compiled.source();
                    for warning in compiled.warnings() {
                        push(
                            source.name_at(warning.span.start).to_string(),
                            diagnostic_entry(
                                warning.code,
                                &warning.message,
                                warning.span,
                                source,
                                2,
                            ),
                        );
                    }
                    for finding in crate::lint::lint(source, compiled.program()) {
                        push(
                            source.name_at(finding.span.start).to_string(),
                            diagnostic_entry(
                                finding.code,
                                &finding.message,
                                finding.span,
                                source,
                                2,
                            ),
                        );
                    }
                }
                Err(diagnostic) => {
                    let source = &project.source;
                    push(
                        source.name_at(diagnostic.span.start).to_string(),
                        diagnostic_entry(
                            diagnostic.code,
                            &diagnostic.message,
                            diagnostic.span,
                            source,
                            1,
                        ),
                    );
                }
            }
            if by_file.is_empty() {
                by_file.push((path.to_string(), Vec::new()));
            }
            return by_file
                .into_iter()
                .map(|(file, entries)| publish_body(&file, &entries))
                .collect();
        }
    }
    let source = Source::new(path, text.clone());
    match crate::compile(&source) {
        Ok(compiled) => {
            for warning in compiled.warnings() {
                push(
                    path.to_string(),
                    diagnostic_entry(warning.code, &warning.message, warning.span, &source, 2),
                );
            }
            // The linter's findings are what an editor shows as a hint beside the errors: they are not
            // reasons to refuse a program, so they are published as warnings and the build is untouched.
            for finding in crate::lint::lint(&source, compiled.program()) {
                push(
                    path.to_string(),
                    diagnostic_entry(finding.code, &finding.message, finding.span, &source, 2),
                );
            }
        }
        Err(diagnostic) => push(
            path.to_string(),
            diagnostic_entry(
                diagnostic.code,
                &diagnostic.message,
                diagnostic.span,
                &source,
                1,
            ),
        ),
    }
    if by_file.is_empty() {
        by_file.push((path.to_string(), Vec::new()));
    }
    by_file
        .into_iter()
        .map(|(file, entries)| publish_body(&file, &entries))
        .collect()
}

/// A `textDocument/publishDiagnostics` notification.
fn publish_body(path: &str, entries: &[String]) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[{}]}}}}",
        quoted(&format!("file://{path}")),
        entries.join(",")
    )
}

/// The notification that clears a document's diagnostics.
fn empty_publish(path: &str) -> String {
    publish_body(path, &[])
}
