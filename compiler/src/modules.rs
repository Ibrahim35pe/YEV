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
use crate::span::Span;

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
        by_name.insert(module.name.as_str(), module);
    }

    // Every module's imports, resolved to modules of the project, in name order so the
    // walk below cannot depend on the order the files were read in.
    let mut edges: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, module) in &by_name {
        let mut imports: Vec<&str> = Vec::new();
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
            if !imports.contains(&target.name.as_str()) {
                imports.push(target.name.as_str());
            }
        }
        imports.sort_unstable();
        edges.insert(name, imports);
    }

    let mut order: Vec<&ModuleSource> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    let mut stack: Vec<&str> = Vec::new();
    for name in edges.keys().copied() {
        visit(name, &edges, &by_name, &mut order, &mut done, &mut stack)?;
    }
    Ok(order)
}

fn visit<'a>(
    name: &'a str,
    edges: &BTreeMap<&'a str, Vec<&'a str>>,
    by_name: &BTreeMap<&'a str, &'a ModuleSource>,
    order: &mut Vec<&'a ModuleSource>,
    done: &mut Vec<&'a str>,
    stack: &mut Vec<&'a str>,
) -> Result<(), Diagnostic> {
    if done.contains(&name) {
        return Ok(());
    }
    if let Some(position) = stack.iter().position(|open| *open == name) {
        // The chain from where this module was first opened, back to itself.
        let mut chain: Vec<&str> = stack[position..].to_vec();
        chain.push(name);
        let span = by_name[name]
            .program
            .imports()
            .next()
            .map(|import| import.span)
            .unwrap_or(Span::new(0, 0));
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
    for target in &edges[name] {
        visit(target, edges, by_name, order, done, stack)?;
    }
    stack.pop();
    done.push(name);
    order.push(by_name[name]);
    Ok(())
}
