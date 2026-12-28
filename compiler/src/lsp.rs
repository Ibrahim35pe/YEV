//! The questions a tool asks about a program, answered from the resolve pass's own record.
//!
//! Nothing here resolves a name again: `resolver::Record` is what the compiler found, and these are
//! lookups in it. A position is a 1-based line and a 1-based character column, the way the compiler
//! reports one, so a caller that speaks another convention converts once, at its own edge.

use crate::ast::Program;
use crate::resolver::{ItemRecord, Record, ScopeRecord, UseRecord};
use crate::source::Source;
use crate::span::Span;

/// Where a 1-based line and character column falls, as a byte offset into the source.
///
/// The column counts characters, not bytes, because that is what a reader and the compiler's own
/// diagnostics count; a line with an emoji before the position lands where a person would point.
pub fn offset_at(source: &Source, line: usize, column: usize) -> Option<usize> {
    offset_at_from(source, 0, line, column)
}

/// Where a 1-based line and character column falls, counting the line from `from`.
///
/// `from` is the first byte of the file the question is asked about, when the source holds a whole
/// project: the line a person means is the line in their file, not the line in the project's text.
pub fn offset_at_from(source: &Source, from: usize, line: usize, column: usize) -> Option<usize> {
    if line == 0 || column == 0 {
        return None;
    }
    let mut current_line = 1;
    let mut start = from;
    for (offset, character) in source.text[from..].char_indices() {
        if current_line == line {
            break;
        }
        if character == '\n' {
            current_line += 1;
            start = from + offset + 1;
        }
    }
    if current_line != line {
        return None;
    }
    let end = source.text[start..]
        .find('\n')
        .map(|at| start + at)
        .unwrap_or(source.text.len());
    let mut seen = 0;
    for (count, _) in source.text[start..end].char_indices() {
        seen += 1;
        if seen == column {
            return Some(start + count);
        }
    }
    // The column just past the last character of the line is the end of the line.
    if column == seen + 1 {
        return Some(end);
    }
    None
}

/// The binding a use at `offset` resolved to: the scope and the binding index, and the name.
fn binding_at(record: &Record, offset: usize) -> Option<(String, usize, usize)> {
    for used in &record.uses {
        if used.span.start <= offset && offset < used.span.end {
            let binding = used.binding?;
            return Some((used.name.clone(), used.scope, binding));
        }
    }
    for (index, scope) in record.scopes.iter().enumerate() {
        for (position, binding) in scope.bindings.iter().enumerate() {
            if binding.declaration.start <= offset && offset < binding.declaration.end {
                return Some((binding.name.clone(), index, position));
            }
        }
    }
    None
}

/// The use written at `offset`, when the offset is inside one.
fn use_at(record: &Record, offset: usize) -> Option<&UseRecord> {
    record
        .uses
        .iter()
        .find(|used| used.span.start <= offset && offset < used.span.end)
}

/// The item whose name is written at `offset`.
fn item_at(record: &Record, offset: usize) -> Option<&ItemRecord> {
    record
        .items
        .iter()
        .find(|item| item.declaration.start <= offset && offset < item.declaration.end)
}

/// The item called `name`.
fn item_named<'a>(record: &'a Record, name: &str) -> Option<&'a ItemRecord> {
    record.items.iter().find(|item| item.name == name)
}

/// Every place an item's name is read, and where it is declared.
///
/// A use of a function or a type resolves with no binding, because no scope binds one: that is what
/// tells the uses of an item apart from the uses of a name a scope binds.
fn item_places(record: &Record, item: &ItemRecord) -> Vec<Span> {
    let mut found = vec![item.declaration];
    found.extend(
        record
            .uses
            .iter()
            .filter(|used| used.name == item.name && used.binding.is_none())
            .map(|used| used.span),
    );
    found.sort_by_key(|span| span.start);
    found
}

/// Where the name at `offset` is declared.
///
/// A use answers with the declaration of the binding it resolved to; a declaration answers with
/// itself. A use of a function or a type answers with the item's name, and a builtin or a case has no
/// declaration in this file, so the answer says so rather than pointing at the use.
pub fn definition(record: &Record, offset: usize) -> Option<Span> {
    if let Some(item) = item_at(record, offset) {
        return Some(item.declaration);
    }
    if let Some(used) = use_at(record, offset) {
        if used.binding.is_none() {
            return item_named(record, &used.name).map(|item| item.declaration);
        }
    }
    let (_, scope, binding) = binding_at(record, offset)?;
    record
        .scopes
        .get(scope)
        .and_then(|scope| scope.bindings.get(binding))
        .map(|binding| binding.declaration)
}

/// Every place the name at `offset` is read, and where it is declared.
pub fn references(record: &Record, offset: usize) -> Vec<Span> {
    if let Some(item) = item_at(record, offset) {
        return item_places(record, item);
    }
    if let Some(used) = use_at(record, offset) {
        if used.binding.is_none() {
            if let Some(item) = item_named(record, &used.name) {
                return item_places(record, item);
            }
        }
    }
    let Some((_, scope, binding)) = binding_at(record, offset) else {
        return Vec::new();
    };
    let mut found: Vec<Span> = record
        .uses
        .iter()
        .filter(|used| used.scope == scope && used.binding == Some(binding))
        .map(|used| used.span)
        .collect();
    if let Some(declaration) = record
        .scopes
        .get(scope)
        .and_then(|scope| scope.bindings.get(binding))
    {
        found.push(declaration.declaration);
    }
    found.sort_by_key(|span| span.start);
    found
}

/// A rename the record supports: the name as it is written, and every place it is written.
#[derive(Debug)]
pub struct Renaming {
    /// The name as the program writes it now.
    pub from: String,
    /// The declaration and every use, in source order.
    pub places: Vec<Span>,
}

/// Every place the name at `offset` would change if it were renamed to `to`, or why it will not be.
///
/// A rename is the references of a name plus the new name checked three ways: it has to be a name at
/// all, it must not be a word the language keeps for itself, and it must not be a name that is
/// already live where the old one is used. The third is the one that matters: a rename that quietly
/// changes which binding a line means is worse than any refusal, because the edit looks successful.
pub fn rename(record: &Record, offset: usize, to: &str) -> Result<Renaming, String> {
    let Some(from) = name_at(record, offset) else {
        return Err(
            "there is no name here to rename: rename works on a name this file binds or declares"
                .to_string(),
        );
    };
    if !is_identifier(to) {
        return Err(format!(
            "`{to}` is not a name: a name starts with a letter or `_`, and continues with letters, digits or `_`"
        ));
    }
    if crate::lexer::reserved_words().contains(&to) {
        return Err(format!(
            "`{to}` is a word the language keeps for itself, so it cannot be a name"
        ));
    }
    let places = references(record, offset);
    if places.is_empty() {
        return Err(format!(
            "`{from}` has no place in this file that a rename could change"
        ));
    }
    if from == to {
        return Err(format!("the name is already `{to}`"));
    }
    for place in &places {
        for scope in &record.scopes {
            if !covers(scope, place.start) {
                continue;
            }
            for binding in &scope.bindings {
                if binding.name == to && !places.contains(&binding.declaration) {
                    return Err(format!(
                        "`{to}` already names something where `{from}` is used, so renaming would change what this line means"
                    ));
                }
            }
        }
    }
    Ok(Renaming { from, places })
}

/// The span of the name written at `offset`, if the position is inside a name at all.
///
/// This is what `prepareRename` answers: an editor shows the range before the user types, and a position
/// on a keyword, a literal or a comment has no name to show, so it is refused here rather than after the
/// new name has been typed.
pub fn name_span(record: &Record, offset: usize) -> Option<Span> {
    references(record, offset)
        .into_iter()
        .find(|span| span.start <= offset && offset < span.end)
}

/// The name written at `offset`: a declaration of this file, a use, or a name a scope binds.
fn name_at(record: &Record, offset: usize) -> Option<String> {
    if let Some(item) = item_at(record, offset) {
        return Some(item.written.clone());
    }
    if let Some(used) = use_at(record, offset) {
        return Some(used.name.clone());
    }
    let (_, scope, binding) = binding_at(record, offset)?;
    record
        .scopes
        .get(scope)?
        .bindings
        .get(binding)
        .map(|binding| binding.name.clone())
}

/// Whether `text` is a name the language would read as one identifier.
fn is_identifier(text: &str) -> bool {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) if first.is_alphabetic() || first == '_' => {}
        _ => return false,
    }
    characters.all(|character| character.is_alphanumeric() || character == '_')
}

/// The names in scope at `offset`, sorted, each once.
///
/// A name is in scope only from the line that binds it, in every scope including the file's own: the
/// resolver refuses a read above the `let` that binds a global just as it refuses one above the `let`
/// that binds a block's name, so completion must not offer a name bound after the position. Offering
/// it would suggest a program the checker refuses.
///
/// Functions, types and builtins are not in the record's bindings - a use of one resolves with no
/// binding - so completion does not offer them yet.
pub fn completion(record: &Record, offset: usize, region: (usize, usize)) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for scope in &record.scopes {
        if !covers(scope, offset) {
            continue;
        }
        for binding in &scope.bindings {
            if binding.declaration.start >= offset {
                continue;
            }
            names.push(binding.name.clone());
        }
    }
    // A function or a type is visible through the whole file, above the line that declares it, so an item
    // of the file the question is asked in is offered wherever the question is asked. An item of another
    // module is offered only when it says `pub`, because that is what another module may reach.
    for item in &record.items {
        let here = region.0 <= item.declaration.start && item.declaration.start < region.1;
        if !here && !item.public {
            continue;
        }
        names.push(item.written.clone());
    }
    names.sort();
    names.dedup();
    names
}

/// Whether a scope's range covers an offset.
fn covers(scope: &ScopeRecord, offset: usize) -> bool {
    scope.range.start <= offset && offset <= scope.range.end
}

/// The line and column of a span's start, 1-based, for an answer that speaks the same convention the
/// question did.
pub fn position(source: &Source, span: Span) -> (usize, usize) {
    source.line_col(span.start)
}

/// The names written in a buffer that does not parse, for a completion that says it is partial.
///
/// A file that does not parse has no scopes to ask, so the names come from the text: every identifier
/// written before the position, and every name the buffer binds with `let`, `var`, `const` or `fn`,
/// wherever it is written, because a name bound below the position is one the writer is typing toward.
/// Keywords are not names and are not offered.
pub fn scanned_names(text: &str, offset: usize) -> Vec<String> {
    const KEYWORDS: [&str; 24] = [
        "let",
        "var",
        "const",
        "fn",
        "return",
        "if",
        "else",
        "while",
        "for",
        "in",
        "break",
        "continue",
        "struct",
        "enum",
        "trait",
        "extension",
        "import",
        "pub",
        "async",
        "match",
        "case",
        "true",
        "false",
        "none",
    ];
    let mut words: Vec<(String, usize)> = Vec::new();
    let mut current: Option<(String, usize)> = None;
    for (index, character) in text.char_indices() {
        let part = character.is_alphanumeric() || character == '_';
        match (&mut current, part) {
            (Some((word, _)), true) => word.push(character),
            (Some((word, start)), false) => {
                let start = *start;
                let word = std::mem::take(word);
                words.push((word, start));
                current = None;
            }
            (None, true) => current = Some((character.to_string(), index)),
            (None, false) => {}
        }
    }
    if let Some((word, start)) = current {
        words.push((word, start));
    }
    let binds = |word: &str| matches!(word, "let" | "var" | "const" | "fn");
    let mut names: Vec<String> = Vec::new();
    for (index, (word, start)) in words.iter().enumerate() {
        if KEYWORDS.contains(&word.as_str()) || word.starts_with(|c: char| c.is_numeric()) {
            continue;
        }
        let bound = index > 0 && binds(&words[index - 1].0);
        if bound || *start < offset {
            names.push(word.clone());
        }
    }
    names.sort();
    names.dedup();
    names
}

/// The record for a program, or an empty one when the program did not resolve.
pub fn record_for(program: &Program) -> Record {
    crate::resolver::resolve_with_record(program).unwrap_or_default()
}
