//! The questions a tool asks about a program, answered from the resolve pass's own record.
//!
//! Nothing here resolves a name again: `resolver::Record` is what the compiler found, and these are
//! lookups in it. A position is a 1-based line and a 1-based character column, the way the compiler
//! reports one, so a caller that speaks another convention converts once, at its own edge.

use crate::ast::Program;
use crate::resolver::{Record, ScopeRecord};
use crate::source::Source;
use crate::span::Span;

/// Where a 1-based line and character column falls, as a byte offset into the source.
///
/// The column counts characters, not bytes, because that is what a reader and the compiler's own
/// diagnostics count; a line with an emoji before the position lands where a person would point.
pub fn offset_at(source: &Source, line: usize, column: usize) -> Option<usize> {
    if line == 0 || column == 0 {
        return None;
    }
    let mut current_line = 1;
    let mut start = 0;
    for (offset, character) in source.text.char_indices() {
        if current_line == line {
            break;
        }
        if character == '\n' {
            current_line += 1;
            start = offset + 1;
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

/// Where the name at `offset` is declared.
///
/// A use answers with the declaration of the binding it resolved to; a declaration answers with
/// itself. A name that is a function, a builtin or a case has no declaration in this file, and the
/// answer says so rather than pointing at the use.
pub fn definition(record: &Record, offset: usize) -> Option<Span> {
    let (_, scope, binding) = binding_at(record, offset)?;
    record
        .scopes
        .get(scope)
        .and_then(|scope| scope.bindings.get(binding))
        .map(|binding| binding.declaration)
}

/// Every place the name at `offset` is read, and where it is declared.
pub fn references(record: &Record, offset: usize) -> Vec<Span> {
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

/// The names in scope at `offset`, sorted, each once.
///
/// A name is in scope only from the line that binds it, in every scope including the file's own: the
/// resolver refuses a read above the `let` that binds a global just as it refuses one above the `let`
/// that binds a block's name, so completion must not offer a name bound after the position. Offering
/// it would suggest a program the checker refuses.
///
/// Functions, types and builtins are not in the record's bindings - a use of one resolves with no
/// binding - so completion does not offer them yet.
pub fn completion(record: &Record, offset: usize) -> Vec<String> {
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

/// The record for a program, or an empty one when the program did not resolve.
pub fn record_for(program: &Program) -> Record {
    crate::resolver::resolve_with_record(program).unwrap_or_default()
}
