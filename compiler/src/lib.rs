//! The YEV compiler and interpreter.
//!
//! The pipeline is:
//!
//! ```text
//! source text -> lexer -> tokens -> parser -> AST -> resolver -> checker -> interpreter
//! ```
//!
//! [`compile`] runs everything up to and including the checker, which is what
//! `yev check` reports. [`run`] compiles and then executes the program.
//!
//! ```
//! use yev::{run, source::Source};
//!
//! let source = Source::new("example.yev", "print(1 + 2);");
//! let mut output = Vec::new();
//! run(&source, &mut output).expect("the program runs");
//! assert_eq!(String::from_utf8(output).unwrap(), "3\n");
//! ```

pub mod ast;
pub mod ast_form;
pub mod check_form;
pub mod checker;
pub mod debugger;
pub mod derive;
pub mod diagnostic;
pub mod dialect;
pub mod doc;
pub mod elf;
pub mod float_parse;
pub mod float_text;
pub mod format;
pub mod interp;
pub mod lexer;
pub mod link;
pub mod linker;
pub mod lint;
pub mod lower;
pub mod lower_form;
pub mod lsp;
pub mod lsp_stdio;
pub mod macros;
pub mod modules;
pub mod native;
pub mod optimise;
pub mod parser;
pub mod profile;
pub mod project;
pub mod reflect;
pub mod release;
pub mod resolve_form;
pub mod resolver;
pub mod source;
pub mod span;
pub mod test_runner;
pub mod token;
pub mod types;
pub mod unique;
pub mod value;
pub mod ydi;
pub mod yir;
pub mod yir_eval;
pub mod yma;

use std::io::Write;

pub use diagnostic::{Diagnostic, Phase};
pub use source::{read as read_source, Source};

/// The standard library, as the modules this build carries (part 20 §20.18).
///
/// Each entry is a module name and its text, and the build reads one the same way it
/// reads a module of the project: a library function is YEV code, not a second kind of
/// thing that only the compiler can see.
pub const LIBRARY: &[(&str, &str)] = &[
    ("yev.core", include_str!("../library/yev/core.yev")),
    (
        "yev.collections",
        include_str!("../library/yev/collections.yev"),
    ),
    ("yev.math", include_str!("../library/yev/math.yev")),
    ("yev.text", include_str!("../library/yev/text.yev")),
];

/// The text of a standard library module, when the build carries one by that name.
pub fn library_module(name: &str) -> Option<&'static str> {
    LIBRARY
        .iter()
        .find(|(module, _)| *module == name)
        .map(|(_, text)| *text)
}

/// The version of the language this compiler implements.
///
/// It moves when the language's rules change, independently of the compiler's
/// own version and of the edition below (specification part 26, YEV-GOV-02).
pub const LANGUAGE_VERSION: &str = "0.1";

/// The version of this compiler, as a piece of software.
pub const COMPILER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The language edition this compiler implements: the fixed reading of the
/// rules that a program written for it is entitled to.
pub const LANGUAGE_EDITION: &str = "2026";

/// The release channel this build belongs to (part 26 §26.2).
///
/// The bootstrap compiler is a `nightly` build: it is built from the development
/// branch, it may change between commits, and two builds of it are not promised to
/// behave identically. The stable, beta and preview channels arrive with release
/// management, which is Phase 13's work.
pub const CHANNEL: &str = "nightly";

/// A program that compiled, and what the checker noticed without refusing it.
#[derive(Debug)]
pub struct Compiled {
    program: ast::Program,
    checked: checker::Checked,
    /// The source the program came from: a panic reports the line each call in its
    /// stack is written on, and that needs the text (part 12 §12.8).
    source: Source,
}

impl Compiled {
    /// The program, as the parser produced it.
    pub fn program(&self) -> &ast::Program {
        &self.program
    }

    /// The text the program came from: a report names the line each call in its stack is written
    /// on, and a project's text names the file too (part 12 §12.8).
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// What the checker decided about it.
    pub fn checked(&self) -> &checker::Checked {
        &self.checked
    }

    /// What the checker reported without refusing the program (part 10
    /// YEV-FLOW-03).
    pub fn warnings(&self) -> &[checker::Warning] {
        &self.checked.warnings
    }
}

/// Lex, parse and check a program without running it.
pub fn compile(source: &Source) -> Result<Compiled, Diagnostic> {
    compile_reporting(source).map_err(|errors| {
        errors
            .into_iter()
            .next()
            .expect("a compile that found nothing also found no error")
    })
}

/// Compile a single file, answering every error the checker found rather than only the first.
/// What `yev check` reports: a person fixing a file wants the whole list, not one per build.
pub fn compile_reporting(source: &Source) -> Result<Compiled, Vec<Diagnostic>> {
    let one = |diagnostic: Diagnostic| vec![diagnostic];
    let tokens = lexer::tokenize(source).map_err(one)?;
    let mut program = parser::parse(tokens).map_err(one)?;
    // A macro call is replaced by the macro's template before anything reads the program, and
    // `@derive(Eq)` is expanded into the function it names: from this point on the program is
    // the one that runs (part 14 §14.2, §14.4).
    macros::expand(&mut program).map_err(one)?;
    derive::expand(&mut program.items).map_err(one)?;
    // A file on its own has no other file to import: a name from another module arrives
    // in a project, where the build reads every module and resolves the import.
    if let Some(import) = program.imports().next() {
        return Err(one(Diagnostic::new(
            Phase::Resolve,
            "YEV3125",
            format!(
                "`import {}` names another module, and a file on its own has no other file: a project is built with `yev run <dir>`",
                import.module
            ),
            import.span,
        )));
    }
    resolver::resolve(&program).map_err(one)?;
    let (checked, errors) = checker::check_in(&program, &std::collections::HashMap::new(), "");
    let checked = match checked {
        Some(checked) => checked,
        None => return Err(errors),
    };
    Ok(Compiled {
        program,
        checked,
        source: source.clone(),
    })
}

/// Compile a file, reading the modules beside it when it imports one.
///
/// A file with no import is compiled exactly as before. A file that imports its siblings is a
/// directory of modules with this file as the entry: the modules are read from the file's own
/// directory, merged in the order their imports give, and the file's statements run last. That is
/// the shape a library is - `bootstrap/ui/` is one - and it is why `import` no longer means "a
/// project, and nothing else".
pub fn compile_path(path: &std::path::Path) -> Result<Compiled, Vec<Diagnostic>> {
    let one = |diagnostic: Diagnostic| vec![diagnostic];
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => return Err(one(project::unreadable(path, &error))),
    };
    let source = Source::new(path.display().to_string(), text);
    let tokens = lexer::tokenize(&source).map_err(one)?;
    let mut program = parser::parse(tokens).map_err(one)?;
    macros::expand(&mut program).map_err(one)?;
    derive::expand(&mut program.items).map_err(one)?;
    if program.imports().next().is_none() {
        return compile_reporting(&source);
    }
    // The modules beside this file, with this file as the entry.
    let directory = match path.parent() {
        Some(directory) if !directory.as_os_str().is_empty() => directory.to_path_buf(),
        _ => std::path::PathBuf::from("."),
    };
    let files = project::modules(&directory).map_err(one)?;
    let here = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let entry = files
        .iter()
        .find(|file| {
            std::fs::canonicalize(&file.path).unwrap_or_else(|_| file.path.clone()) == here
        })
        .map(|file| file.name.clone());
    // A file that is not one of the modules beside it - a name the walk does not reach - takes the
    // single-file path, which refuses the import with the code it already has.
    let Some(entry) = entry else {
        return compile_reporting(&source);
    };
    let mut sources = Vec::new();
    for file in &files {
        let text = match std::fs::read_to_string(&file.path) {
            Ok(text) => text,
            Err(error) => return Err(one(project::unreadable(&file.path, &error))),
        };
        sources.push(Source::new(file.path.display().to_string(), text));
    }
    let merged = Source::merge(sources);
    let parsed = modules::parse_modules(&merged, &files).map_err(one)?;
    let ordered = modules::order(&parsed).map_err(one)?;
    let program = modules::merge(&ordered, &entry).map_err(one)?;
    resolver::resolve(&program).map_err(one)?;
    let (checked, errors) = checker::check_in(&program, &std::collections::HashMap::new(), &entry);
    let checked = match checked {
        Some(checked) => checked,
        None => return Err(errors),
    };
    Ok(Compiled {
        program,
        checked,
        source: merged,
    })
}

/// Run a lowered module's entry. The entry point gives the run a thread with the stack it needs, so
/// this is the whole of what a caller has to do (part 16 §16.2).
pub fn run_module<W>(
    module: &yir::Module,
    source: &Source,
    out: &mut W,
) -> Result<(), yir_eval::Fault>
where
    W: Write + Send,
{
    yir_eval::run(module, "main", &[], Some(source), out).map(|_| ())
}

/// Run a module with a directory of its own, which is what a relative path is a path in: the same
/// rule the interpreter takes, so one program names one file on either path (part 11 §11.5).
pub fn run_module_in<W>(
    module: &yir::Module,
    source: &Source,
    base: &std::path::Path,
    out: &mut W,
) -> Result<(), yir_eval::Fault>
where
    W: Write + Send,
{
    yir_eval::run_in(module, "main", &[], Some(source), base, out).map(|_| ())
}

/// Lower a checked program to YIR and apply the optimisation passes of part 16 §16.3: what a module
/// is run through when the passes are on, as against `lower::lower` for a run with them off.
pub fn lower_optimised(compiled: &Compiled) -> Result<yir::Module, Diagnostic> {
    let program = compiled.program();
    // The passes of part 16 §16.3 run in this order: the constants are folded first, so the values
    // a later pass sees are the ones a run would have; then a constant is propagated to the places
    // that name it, which is what a `phi` and a copy hide; then folding runs again, because a value
    // that has just become a constant may fold with the one beside it; and last the instructions
    // nothing reads are removed.
    let module = optimise::fold(&lower::lower(program, compiled.source())?);
    let module = optimise::propagate(&module);
    let module = optimise::fold(&module);
    // A call whose callee is small, pure and cannot stop the run becomes the callee's body, and the
    // function it left behind goes when nothing else calls it; the folds and the propagation run
    // once more, because an inlined body brings constants of its own.
    let module = optimise::inline(&module);
    let module = optimise::propagate(&module);
    let module = optimise::fold(&module);
    Ok(optimise::dead_code(&module))
}

/// Lex, parse and check a whole project, module by module (part 05 §5.6).
///
/// The modules are read in an order the names decide, merged into one program, and then
/// checked the way a single file is: a module is a unit of compilation, and what runs is
/// the entry module's statements with every module's declarations in scope.
pub fn compile_project(project: &project::Project) -> Result<Compiled, Diagnostic> {
    // The derivations were expanded module by module when the project was read, before the
    // linker gave each declaration its module, so nothing is expanded here.
    let program = project.program()?;
    resolver::resolve(&program)?;
    let (checked, errors) =
        checker::check_in(&program, project.modules_of_declarations(), &project.entry);
    let checked = match checked {
        Some(checked) => checked,
        None => {
            return Err(errors
                .into_iter()
                .next()
                .expect("a walk with nothing checked found an error"))
        }
    };
    Ok(Compiled {
        program,
        checked,
        source: project.source.clone(),
    })
}

/// The stack the interpreter runs on.
///
/// The interpreter recurses once per nested expression and once per call, so its
/// stack use grows with the program. Running it on a thread with a stack this
/// large is what makes the documented call-depth limit a guarantee instead of a
/// hope: the interpreter's own limit is reached long before the host stack is,
/// in a debug build as well as a release build.
pub use interp::RUN_STACK_BYTES as INTERPRETER_STACK_BYTES;

/// Compile and run a program, writing everything `print` produces to `out`.
///
/// Output is written as the program produces it, not collected and written at
/// the end: the interpreter runs on its own thread and writes through to `out`.
pub fn run<W>(source: &Source, out: &mut W) -> Result<(), Diagnostic>
where
    W: Write + Send,
{
    let compiled = compile(source)?;
    execute(&compiled, out)
}

/// Run a program with a working directory of its own: a relative path it writes is resolved
/// against `base` rather than the process's own, so several runs in one process each have a
/// directory nothing else writes to (part 11 §11.5).
/// Run a program with a debugger watching it, in a directory of its own.
///
/// `run_in` is the same run with nothing watching, and its signature does not change for this.
pub fn run_observed<W>(
    source: &Source,
    base: &std::path::Path,
    out: &mut W,
    observer: &mut (dyn interp::Observer + Send),
) -> Result<(), Diagnostic>
where
    W: Write + Send,
{
    let compiled = compile(source)?;
    interp::run_observed(
        &compiled.program,
        &compiled.checked,
        &compiled.source,
        base,
        out,
        observer,
    )
}

pub fn run_in<W>(source: &Source, base: &std::path::Path, out: &mut W) -> Result<(), Diagnostic>
where
    W: Write + Send,
{
    let compiled = compile(source)?;
    interp::run_in(
        &compiled.program,
        &compiled.checked,
        &compiled.source,
        base,
        out,
    )
}

/// Run a program and answer how many files it left open: the interpreter's own count,
/// for the test that a scope releases what it opened (part 11 §11.5).
pub fn run_counting_handles<W>(source: &Source, out: &mut W) -> Result<usize, Diagnostic>
where
    W: Write + Send,
{
    let compiled = compile(source)?;
    interp::run_counting_handles(&compiled.program, &compiled.checked, &compiled.source, out)
}

/// Run a program that has already compiled, writing everything `print` produces
/// to `out`.
pub fn execute<W>(compiled: &Compiled, out: &mut W) -> Result<(), Diagnostic>
where
    W: Write + Send,
{
    interp::run(&compiled.program, &compiled.checked, &compiled.source, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compile_accepts_a_valid_program() {
        let source = Source::new("test.yev", "let x = 1; print(x);");
        assert!(compile(&source).is_ok());
    }

    #[test]
    fn compile_reports_a_parse_error() {
        let source = Source::new("test.yev", "let x = ;");
        let error = compile(&source).expect_err("should not compile");
        assert_eq!(error.phase, Phase::Parse);
    }

    #[test]
    fn compile_reports_a_check_error() {
        let source = Source::new("test.yev", "print(missing);");
        let error = compile(&source).expect_err("should not compile");
        assert_eq!(error.phase, Phase::Resolve);
    }

    #[test]
    fn run_writes_program_output() {
        let source = Source::new("test.yev", "print(\"hi\");");
        let mut output = Vec::new();
        run(&source, &mut output).expect("should run");
        assert_eq!(String::from_utf8(output).unwrap(), "hi\n");
    }
}
