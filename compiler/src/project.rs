//! A project: its manifest, and the names its modules answer to (part 05 §5.6).
//!
//! A project is a directory with a `yev.toml` in it. The bootstrap reads exactly two
//! keys and refuses every other one, because a key this compiler does not use is a
//! promise nobody keeps. A module is one file, named by its path under the source root
//! with the separators written as dots.
//!
//! The mapping between a name and a file runs both ways, and §5.6 says it is a
//! function: one name, one file. So a name that is not a chain of plain identifiers is
//! refused before any path is built from it, and two files that would answer to one
//! name are refused rather than one of them silently winning.

use std::path::{Component, Path, PathBuf};

use crate::diagnostic::{Diagnostic, Phase};
use crate::lexer::{is_ident_continue, is_ident_start};
use crate::source::Source;
use crate::span::Span;

/// The directory a project's modules live in, under the project directory.
pub const SOURCE_ROOT: &str = "src";

/// What a `yev.toml` says, as far as this compiler reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The package's name.
    pub name: String,
    /// The source file the build starts from, as the manifest writes it.
    pub entry: String,
}

/// A module of a project: the name it answers to, and the file it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    /// The name, with dots between its parts.
    pub name: String,
    /// The file.
    pub path: PathBuf,
}

/// Whether `text` is a plain identifier, by the rule part 06 gives one.
pub fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if is_ident_start(first) => chars.all(is_ident_continue),
        _ => false,
    }
}

/// Whether `text` is a module name: a chain of plain identifiers with dots between.
///
/// An empty name, an empty part, a separator or a `..` is not a module name, so a name
/// that would climb out of the source root never becomes a path at all.
pub fn is_module_name(text: &str) -> bool {
    !text.is_empty() && text.split('.').all(is_identifier)
}

/// Whether `text` is a package name: it starts with a letter, and holds letters, digits,
/// `-` and `_`.
pub fn is_package_name(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_alphabetic() => {
            chars.all(|ch| ch.is_alphanumeric() || ch == '-' || ch == '_')
        }
        _ => false,
    }
}

/// Read the manifest in a directory, and the entry it names.
pub fn read_manifest(directory: &Path) -> Result<Manifest, Diagnostic> {
    let path = directory.join("yev.toml");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        Diagnostic::new(
            Phase::Parse,
            "YEV2016",
            format!(
                "cannot read `{}`: {error}; a project is a directory with a `yev.toml` in it",
                path.display()
            ),
            Span::new(0, 0),
        )
    })?;
    let source = Source::new(path.display().to_string(), text);
    let manifest = parse_manifest(&source)?;
    let entry = directory.join(&manifest.entry);
    if is_symlink(&entry) {
        return Err(link_diagnostic(&entry, Span::new(0, 0)));
    }
    if !entry.is_file() {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2027",
            format!(
                "`entry` names `{}`, and there is no such file in the project",
                manifest.entry
            ),
            Span::new(0, 0),
        ));
    }
    Ok(manifest)
}

/// Read a manifest's text.
///
/// The format is one `key = "value"` per line, comments from `#` on a line of their own,
/// and nothing else: no sections, no nesting, and no comment after a value.
pub fn parse_manifest(source: &Source) -> Result<Manifest, Diagnostic> {
    let mut name: Option<(String, Span)> = None;
    let mut entry: Option<(String, Span)> = None;
    let mut offset = 0usize;
    for line in source.text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let span = Span::new(start, start + line.trim_end().len());
        let Some((key, value)) = trimmed.split_once('=') else {
            return Err(Diagnostic::new(
                Phase::Parse,
                "YEV2017",
                "a line of `yev.toml` is `key = \"value\"`".to_string(),
                span,
            ));
        };
        let key = key.trim();
        let value = value.trim();
        let quoted = value.starts_with('"') && value.ends_with('"') && value.len() >= 2;
        if !quoted {
            return Err(Diagnostic::new(
                Phase::Parse,
                "YEV2019",
                format!("`{key}` takes a value in double quotes, as in `{key} = \"...\"`"),
                span,
            ));
        }
        let value = value[1..value.len() - 1].to_string();
        // A key written twice is refused rather than the later line quietly winning: the
        // rest of this compiler refuses a name bound twice, and a manifest is no place to
        // start picking.
        let slot = match key {
            "name" => &mut name,
            "entry" => &mut entry,
            other => {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2015",
                    format!(
                        "`{other}` is not a key this compiler reads: `yev.toml` declares `name` and `entry`, and a key it does not use is a promise nobody keeps"
                    ),
                    span,
                ))
            }
        };
        if slot.is_some() {
            return Err(Diagnostic::new(
                Phase::Parse,
                "YEV2022",
                format!("`yev.toml` declares `{key}` twice, and a key written twice is refused rather than the later line winning"),
                span,
            ));
        }
        *slot = Some((value, span));
    }
    let Some((name, name_span)) = name else {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2018",
            "`yev.toml` declares no `name`".to_string(),
            Span::new(0, 0),
        ));
    };
    if !is_package_name(&name) {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2023",
            format!(
                "`{name}` is not a package name: a name starts with a letter and holds letters, digits, `-` and `_`"
            ),
            name_span,
        ));
    }
    let Some((entry, entry_span)) = entry else {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2020",
            "`yev.toml` declares no `entry`, so the build does not know where to start".to_string(),
            name_span,
        ));
    };
    check_entry(&entry, entry_span)?;
    Ok(Manifest { name, entry })
}

/// An entry is a path inside the project, under the source root, and it names a module.
fn check_entry(entry: &str, span: Span) -> Result<(), Diagnostic> {
    let path = Path::new(entry);
    let inside = !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if !inside {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2024",
            format!(
                "`entry` is `{entry}`, which is not a path inside the project: it is written relative to `yev.toml` and does not climb out of the project"
            ),
            span,
        ));
    }
    let relative = path.strip_prefix(SOURCE_ROOT).map_err(|_| {
        Diagnostic::new(
            Phase::Parse,
            "YEV2031",
            format!(
                "`entry` is `{entry}`, and the build starts from a module under `{SOURCE_ROOT}/`"
            ),
            span,
        )
    })?;
    if relative.extension().and_then(|text| text.to_str()) != Some("yev") {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2032",
            format!("`entry` is `{entry}`, and a module is a `.yev` file under `{SOURCE_ROOT}/`"),
            span,
        ));
    }
    // The entry is a module like any other, so it answers to a module name: its parts are
    // plain identifiers. `src/a.b.yev` is not the module `a.b`, because a dot in a name
    // separates directories.
    if module_name(Path::new(SOURCE_ROOT), path).is_none() {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2030",
            format!(
                "`entry` is `{entry}`, and a module name is a chain of plain identifiers, as in `domain.User`"
            ),
            span,
        ));
    }
    Ok(())
}

/// Whether a path is a symbolic link, rather than following it.
fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// A link where a file of the project is expected.
fn link_diagnostic(path: &Path, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Parse,
        "YEV2035",
        format!(
            "`{}` is a symbolic link, and a project is read through its files: a link can name a file outside the project, or one file under many names",
            path.display()
        ),
        span,
    )
}

/// The name a module answers to: its path under the source root, with dots between the
/// directories and the extension dropped.
///
/// `None` when the file is not a module: outside the root, not a `.yev` file, or named by
/// something that is not a plain identifier. A file called `b.c.yev` is not the module
/// `a.b.c`, because the dots in a name are directories.
pub fn module_name(root: &Path, file: &Path) -> Option<String> {
    let relative = file.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for part in relative.components() {
        match part {
            Component::Normal(text) => parts.push(text.to_str()?.to_string()),
            _ => return None,
        }
    }
    let last = parts.pop()?;
    let last = last.strip_suffix(".yev")?;
    if !is_identifier(last) || !parts.iter().all(|part| is_identifier(part)) {
        return None;
    }
    parts.push(last.to_string());
    Some(parts.join("."))
}

/// The file a module name answers to.
///
/// `None` when the name is not a module name, so a name that is empty, holds an empty
/// part, or would climb out of the root never becomes a path.
pub fn module_path(root: &Path, name: &str) -> Option<PathBuf> {
    if !is_module_name(name) {
        return None;
    }
    let mut path = root.to_path_buf();
    for part in name.split('.') {
        path.push(part);
    }
    path.set_extension("yev");
    Some(path)
}

/// Every module of a project, by name, in name order.
///
/// The mapping is one-to-one by construction rather than by a check: a name's parts are
/// plain identifiers, so the only file that answers to `a.b.c` is `a/b/c.yev`, and a file
/// whose name holds a dot (`a/b.c.yev`) is not a module at all. A check for two files
/// sharing a name would be a rule nothing could reach.
pub fn modules(root: &Path) -> Result<Vec<Module>, Diagnostic> {
    // The root is checked like every entry under it: a `src` that is a link to a
    // directory elsewhere would read a project whose modules live outside it.
    if is_symlink(root) {
        return Err(link_diagnostic(root, Span::new(0, 0)));
    }
    let mut found: Vec<Module> = Vec::new();
    walk(root, root, &mut found)?;
    found.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(found)
}

fn walk(root: &Path, directory: &Path, found: &mut Vec<Module>) -> Result<(), Diagnostic> {
    let entries = std::fs::read_dir(directory).map_err(|error| {
        Diagnostic::new(
            Phase::Parse,
            "YEV2029",
            format!(
                "cannot read the directory `{}`: {error}",
                directory.display()
            ),
            Span::new(0, 0),
        )
    })?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            Diagnostic::new(
                Phase::Parse,
                "YEV2029",
                format!(
                    "cannot read the directory `{}`: {error}",
                    directory.display()
                ),
                Span::new(0, 0),
            )
        })?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        // A link is refused rather than followed: `src/a/loop -> src` would make one file
        // answer to a name for every turn of the loop, and a link out of `src/` would put a
        // module's file outside the project, which is the one-name-one-file rule undone.
        if is_symlink(&path) {
            return Err(link_diagnostic(&path, Span::new(0, 0)));
        }
        if path.is_dir() {
            walk(root, &path, found)?;
            continue;
        }
        if path.extension().and_then(|text| text.to_str()) != Some("yev") {
            continue;
        }
        let Some(name) = module_name(root, &path) else {
            return Err(Diagnostic::new(
                Phase::Parse,
                "YEV2028",
                format!(
                    "`{}` is not a module: a module's file name is a plain identifier, so `b.c.yev` is not the module `a.b.c`",
                    path.display()
                ),
                Span::new(0, 0),
            ));
        };
        found.push(Module { name, path });
    }
    Ok(())
}

/// A whole project, read: its manifest, every module's text, and the program they make.
#[derive(Debug)]
pub struct Project {
    /// The package's name.
    pub name: String,
    /// The module the build starts from.
    pub entry: String,
    /// Every module's text in one source, each file with its own region.
    pub source: Source,
    /// The modules, each one after the modules it imports.
    pub modules: Vec<crate::modules::ModuleSource>,
    /// The module each declaration belongs to, by the name it is known by.
    pub declaration_modules: std::collections::HashMap<String, String>,
}

impl Project {
    /// The module each declaration belongs to, as the linker recorded it.
    pub fn modules_of_declarations(&self) -> &std::collections::HashMap<String, String> {
        &self.declaration_modules
    }

    /// The program the modules make together.
    pub fn program(&self) -> Result<crate::ast::Program, Diagnostic> {
        let ordered: Vec<&crate::modules::ModuleSource> = self.modules.iter().collect();
        crate::modules::merge(&ordered, &self.entry)
    }
}

/// Why a project could not be read, and the text to point the error at when there is one.
#[derive(Debug)]
pub struct ProjectError {
    /// What went wrong.
    pub diagnostic: Box<Diagnostic>,
    /// Every module's text, when the failure happened after the files were read, so the
    /// error can be shown against the module it is in.
    pub source: Option<Box<Source>>,
}

impl ProjectError {
    fn without_source(diagnostic: Diagnostic) -> Self {
        Self {
            diagnostic: Box::new(diagnostic),
            source: None,
        }
    }
}

/// Read a project from its directory: the manifest, the modules, and the program.
/// The diagnostic for a file the loader could not read.
///
/// The code belongs to the module layer, so a caller that loads modules - `compile_path` in
/// `lib.rs` - raises it through this function rather than with a literal of its own: one condition
/// has one code, and the code lives where the condition does.
pub fn unreadable(path: &Path, error: &std::io::Error) -> Diagnostic {
    Diagnostic::new(
        Phase::Parse,
        "YEV2047",
        format!("the module `{}` could not be read: {error}", path.display()),
        Span::new(0, 0),
    )
}

pub fn read_project(directory: &Path) -> Result<Project, ProjectError> {
    read_project_with(directory, &crate::library_module)
}

/// Read a project against a standard library given as a function from a module name to its
/// text, which is how the build carries one and how a test hands over a library of its own.
pub fn read_project_with(
    directory: &Path,
    library: &dyn Fn(&str) -> Option<&'static str>,
) -> Result<Project, ProjectError> {
    read_project_reading(directory, library, &|_| None)
}

/// Read a project with some of its modules' text given rather than read from disk.
///
/// This is what a language server needs: the text of a module the client has open is the text the client
/// sent, and the rest of the project is read as it is on disk.
pub fn read_project_with_text(
    directory: &Path,
    text_of: &dyn Fn(&Path) -> Option<String>,
) -> Result<Project, ProjectError> {
    read_project_reading(directory, &crate::library_module, text_of)
}

fn read_project_reading(
    directory: &Path,
    library: &dyn Fn(&str) -> Option<&'static str>,
    text_of: &dyn Fn(&Path) -> Option<String>,
) -> Result<Project, ProjectError> {
    let manifest = read_manifest(directory).map_err(ProjectError::without_source)?;
    let root = directory.join(SOURCE_ROOT);
    let files = modules(&root).map_err(ProjectError::without_source)?;
    let entry = module_name(&root, &directory.join(&manifest.entry)).ok_or_else(|| ProjectError::without_source({
        Diagnostic::new(
            Phase::Parse,
            "YEV2030",
            format!(
                "`entry` is `{}`, and a module name is a chain of plain identifiers, as in `domain.User`",
                manifest.entry
            ),
            Span::new(0, 0),
        )
    }))?;
    if !files.iter().any(|file| file.name == entry) {
        return Err(ProjectError::without_source(Diagnostic::new(
            Phase::Parse,
            "YEV2038",
            format!(
                "`entry` names `{}`, and it is not one of the project's modules",
                manifest.entry
            ),
            Span::new(0, 0),
        )));
    }
    // The project's own modules, and every standard library module they reach through an
    // import. The library is read the way a module of the project is, so a library
    // function is YEV code rather than a second kind of thing.
    let mut all: Vec<Module> = files.clone();
    // A name the project itself holds belongs to the project's module, whatever the name
    // is: the library fills a name the project lacks and never replaces one it has
    // (part 20 §20.18). A project may therefore write `src/yev/math.yev` and mean its own.
    let held: Vec<String> = files.iter().map(|file| file.name.clone()).collect();
    let from_library = |name: &str| -> Option<&'static str> {
        if held.iter().any(|module| module == name) {
            None
        } else {
            library(name)
        }
    };
    let (source, parsed) = loop {
        let mut sources = Vec::new();
        for file in &all {
            let text = match from_library(&file.name) {
                Some(text) => text.to_string(),
                None => text_of(&file.path)
                    .map(Ok)
                    .unwrap_or_else(|| std::fs::read_to_string(&file.path))
                    .map_err(|error| {
                        ProjectError::without_source(Diagnostic::new(
                            Phase::Parse,
                            "YEV2047",
                            format!(
                                "the module `{}` could not be read: {error}",
                                file.path.display()
                            ),
                            Span::new(0, 0),
                        ))
                    })?,
            };
            sources.push(Source::new(
                if from_library(&file.name).is_some() {
                    format!("<{}>", file.name)
                } else {
                    file.path.display().to_string()
                },
                text,
            ));
        }
        let source = Source::merge(sources);
        let parsed =
            crate::modules::parse_modules(&source, &all).map_err(|diagnostic| ProjectError {
                diagnostic: Box::new(diagnostic),
                source: Some(Box::new(source.clone())),
            })?;
        // An import that names a standard library module the build has not read yet is
        // added, and the loop runs again so its own imports are read too.
        let mut missing: Vec<Module> = Vec::new();
        for module in &parsed {
            for import in module.program.imports() {
                let known = all.iter().any(|file| file.name == import.module);
                if known || missing.iter().any(|file| file.name == import.module) {
                    continue;
                }
                if library(&import.module).is_some() {
                    missing.push(Module {
                        name: import.module.clone(),
                        path: PathBuf::from(format!("<{}>", import.module)),
                    });
                }
            }
        }
        if missing.is_empty() {
            break (source, parsed);
        }
        missing.sort_by(|left, right| left.name.cmp(&right.name));
        all.extend(missing);
    };
    let ordered = crate::modules::order(&parsed).map_err(|diagnostic| ProjectError {
        diagnostic: Box::new(diagnostic),
        source: Some(Box::new(source.clone())),
    })?;
    // `@derive` is expanded here, module by module and before the linker runs, so a generated
    // method carries the module it belongs to and the name the linker gives its type: a project
    // that derives `Eq` in a module is a program the module's own callers can reach
    // (part 14 §14.4).
    let mut with_derives = Vec::with_capacity(ordered.len());
    for module in ordered {
        let mut program = module.program.clone();
        crate::macros::expand(&mut program).map_err(|diagnostic| ProjectError {
            diagnostic: Box::new(diagnostic),
            source: Some(Box::new(source.clone())),
        })?;
        crate::derive::expand(&mut program.items).map_err(|diagnostic| ProjectError {
            diagnostic: Box::new(diagnostic),
            source: Some(Box::new(source.clone())),
        })?;
        with_derives.push(crate::modules::ModuleSource {
            name: module.name.clone(),
            program,
        });
    }
    let ordered: Vec<crate::modules::ModuleSource> = with_derives;
    // What every name means once the modules are one program, and then the rewrite that
    // makes the tree say it.
    let link = crate::link::analyse(&ordered, &entry).map_err(|diagnostic| ProjectError {
        diagnostic: Box::new(diagnostic),
        source: Some(Box::new(source.clone())),
    })?;
    let modules = crate::link::rewrite(&ordered, &link).map_err(|diagnostic| ProjectError {
        diagnostic: Box::new(diagnostic),
        source: Some(Box::new(source.clone())),
    })?;
    // The module each declaration belongs to, which the checker needs to know whether a
    // method of a private extension is reachable where it is called.
    let declaration_modules = modules
        .iter()
        .flat_map(|module| {
            crate::link::declared_names(&module.program)
                .into_iter()
                .map(move |name| (name.to_string(), module.name.clone()))
        })
        .collect();
    Ok(Project {
        name: manifest.name,
        entry,
        source,
        modules,
        declaration_modules,
    })
}
