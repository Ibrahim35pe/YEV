//! The module graph: which module may be built before which (part 05 §5.6).
//!
//! YEV-FILE-07 refuses a cycle between modules, and §5.6 says the refusal names it,
//! because a compiler that read the files in whatever order it found them would answer
//! differently from one that read them in another. The order this module returns is the
//! dependencies first, decided by the names alone: two projects with the same modules
//! get the same order however the files are laid out on disk.

use std::collections::BTreeMap;

use crate::ast::Program;
use crate::diagnostic::{Diagnostic, Phase};
use crate::source::Source;
use crate::span::Span;
use crate::token::{Token, TokenKind};

/// One module of a project, parsed: the name it answers to, and its declarations.
#[derive(Debug)]
pub struct ModuleSource {
    /// The name, with dots between its parts, as [`crate::project::module_name`] gives it.
    pub name: String,
    /// What the module's file declared.
    pub program: Program,
}

/// The modules of a project, each one after the modules it imports.
///
/// An import that names no module of the project is refused, and so is a chain of imports
/// that comes back to where it started, with the chain named.
pub fn order(modules: &[ModuleSource]) -> Result<Vec<&ModuleSource>, Diagnostic> {
    let mut by_name: BTreeMap<&str, &ModuleSource> = BTreeMap::new();
    for module in modules {
        // Two sources with one name would collapse here and one of them would leave the
        // order without a word, so it is refused rather than inserted over.
        if by_name.insert(module.name.as_str(), module).is_some() {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV2037",
                format!(
                    "two sources answer to the module name `{}`, and a name resolves to one file",
                    module.name
                ),
                Span::new(0, 0),
            ));
        }
    }

    // Every module's imports, resolved to modules of the project, in name order so the
    // walk below cannot depend on the order the files were read in.
    let mut edges: BTreeMap<&str, Vec<(&str, Span)>> = BTreeMap::new();
    for (name, module) in &by_name {
        let mut imports: Vec<(&str, Span)> = Vec::new();
        for import in module.program.imports() {
            let target = *by_name.get(import.module.as_str()).ok_or_else(|| {
                Diagnostic::new(
                    Phase::Resolve,
                    "YEV2033",
                    format!(
                        "`{name}` imports `{}`, and no module of this project answers to that name",
                        import.module
                    ),
                    import.span,
                )
            })?;
            if !imports
                .iter()
                .any(|(seen, _)| *seen == target.name.as_str())
            {
                imports.push((target.name.as_str(), import.span));
            }
        }
        imports.sort_unstable_by(|left, right| left.0.cmp(right.0));
        edges.insert(name, imports);
    }

    let mut order: Vec<&ModuleSource> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    let mut stack: Vec<&str> = Vec::new();
    for name in edges.keys().copied() {
        visit(
            name,
            &edges,
            &by_name,
            &mut order,
            &mut done,
            &mut stack,
            Span::new(0, 0),
        )?;
    }
    Ok(order)
}

fn visit<'a>(
    name: &'a str,
    edges: &BTreeMap<&'a str, Vec<(&'a str, Span)>>,
    by_name: &BTreeMap<&'a str, &'a ModuleSource>,
    order: &mut Vec<&'a ModuleSource>,
    done: &mut Vec<&'a str>,
    stack: &mut Vec<&'a str>,
    closing_span: Span,
) -> Result<(), Diagnostic> {
    if done.contains(&name) {
        return Ok(());
    }
    if let Some(position) = stack.iter().position(|open| *open == name) {
        // The chain from where this module was first opened, back to itself, and the
        // import that closed it: the span belongs to that edge, so the caret lands on the
        // line that made the cycle.
        let mut chain: Vec<&str> = stack[position..].to_vec();
        chain.push(name);
        let span = closing_span;
        return Err(Diagnostic::new(
            Phase::Resolve,
            "YEV2034",
            format!(
                "a cycle between modules: {}; a compiler that read the files in whatever order it found them would answer differently from one that read them in another",
                chain
                    .iter()
                    .map(|part| format!("`{part}`"))
                    .collect::<Vec<_>>()
                    .join(" imports ")
            ),
            span,
        ));
    }
    stack.push(name);
    for (target, span) in &edges[name] {
        visit(target, edges, by_name, order, done, stack, *span)?;
    }
    stack.pop();
    done.push(name);
    order.push(by_name[name]);
    Ok(())
}

/// Parse each module of a project out of one merged source.
///
/// The text of every file is lexed once, in one pass, so every span is a byte offset into
/// the merged text and a diagnostic lands in the module it belongs to. Each module's
/// tokens are then parsed as a program of their own, ending at an `Eof` that closes that
/// module rather than the file.
pub fn parse_modules(
    source: &Source,
    files: &[crate::project::Module],
) -> Result<Vec<ModuleSource>, Diagnostic> {
    let tokens = crate::lexer::tokenize(source)?;
    let regions = source.regions();
    let mut parsed = Vec::new();
    for (index, file) in files.iter().enumerate() {
        // The files were merged in this order, so the regions are the files.
        let (start, end) = match regions.get(index) {
            Some(region) => (
                region.start,
                regions
                    .get(index + 1)
                    .map(|next| next.start)
                    .unwrap_or(source.text.len()),
            ),
            None => (0, source.text.len()),
        };
        let mut mine: Vec<Token> = tokens
            .iter()
            .filter(|token| token.span.start >= start && token.span.start < end)
            .cloned()
            .collect();
        // The closing token sits on the last byte of this module, not at the boundary the
        // next module starts at: a boundary offset would name the following file, and an
        // unterminated module would be reported against it.
        mine.push(Token::new(
            TokenKind::Eof,
            Span::new(end.saturating_sub(1).max(start), end),
        ));
        let program = crate::parser::parse(mine)?;
        parsed.push(ModuleSource {
            name: file.name.clone(),
            program,
        });
    }
    Ok(parsed)
}

/// Merge the modules into one program, the entry module's statements last.
///
/// The modules are one namespace until each has its own: a name declared in two of them is
/// refused rather than one of them quietly winning, and a module other than the entry has
/// no top-level statements, because a module is declarations and the program is what the
/// entry runs.
pub fn merge(ordered: &[&ModuleSource], entry: &str) -> Result<Program, Diagnostic> {
    let mut items = Vec::new();
    let mut declared: Vec<(&str, &str)> = Vec::new();
    for module in ordered.iter().filter(|module| module.name != entry) {
        for (name, span) in top_level_names(&module.program) {
            if let Some((_, other)) = declared.iter().find(|(seen, _)| *seen == name) {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV2039",
                    format!(
                        "`{name}` is declared in `{other}` and in `{}`, and a project's modules are one namespace until each module has its own",
                        module.name
                    ),
                    span,
                ));
            }
            declared.push((name, module.name.as_str()));
        }
        if let Some(statement) = module.program.statements().next() {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV2040",
                format!(
                    "`{}` has a statement at the top level, and only the entry module `{entry}` runs: a module is declarations",
                    module.name
                ),
                statement.span(),
            ));
        }
        items.extend(module.program.items.iter().cloned());
    }
    let Some(entry_module) = ordered.iter().find(|module| module.name == entry) else {
        return Err(Diagnostic::new(
            Phase::Resolve,
            "YEV2041",
            format!("the entry module `{entry}` is not one of the project's modules"),
            Span::new(0, 0),
        ));
    };
    for (name, span) in top_level_names(&entry_module.program) {
        if let Some((_, other)) = declared.iter().find(|(seen, _)| *seen == name) {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV2039",
                format!(
                    "`{name}` is declared in `{other}` and in `{entry}`, and a project's modules are one namespace until each module has its own"
                ),
                span,
            ));
        }
        declared.push((name, entry));
    }
    items.extend(entry_module.program.items.iter().cloned());
    Ok(Program { items })
}

/// Every name a module declares at its top level, and where it is written.
fn top_level_names(program: &Program) -> Vec<(&str, Span)> {
    let mut names = Vec::new();
    for item in &program.items {
        match item {
            crate::ast::Item::Fn(declaration) => {
                names.push((declaration.name.as_str(), declaration.name_span))
            }
            crate::ast::Item::Struct(declaration) => {
                names.push((declaration.name.as_str(), declaration.name_span))
            }
            crate::ast::Item::Enum(declaration) => {
                names.push((declaration.name.as_str(), declaration.name_span))
            }
            crate::ast::Item::Trait(declaration) => {
                names.push((declaration.name.as_str(), declaration.name_span))
            }
            crate::ast::Item::Extension(_) | crate::ast::Item::Import(_) => {}
            crate::ast::Item::Stmt(_) => {}
        }
    }
    names
}
