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
pub mod checker;
pub mod derive;
pub mod diagnostic;
pub mod interp;
pub mod lexer;
pub mod link;
pub mod lower;
pub mod macros;
pub mod modules;
pub mod parser;
pub mod project;
pub mod reflect;
pub mod resolver;
pub mod source;
pub mod span;
pub mod token;
pub mod types;
pub mod value;
pub mod yir;
pub mod yir_eval;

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
    let tokens = lexer::tokenize(source)?;
    let mut program = parser::parse(tokens)?;
    // A macro call is replaced by the macro's template before anything reads the program, and
    // `@derive(Eq)` is expanded into the function it names: from this point on the program is
    // the one that runs (part 14 §14.2, §14.4).
    macros::expand(&mut program)?;
    derive::expand(&mut program.items)?;
    // A file on its own has no other file to import: a name from another module arrives
    // in a project, where the build reads every module and resolves the import.
    if let Some(import) = program.imports().next() {
        return Err(Diagnostic::new(
            Phase::Resolve,
            "YEV3125",
            format!(
                "`import {}` names another module, and a file on its own has no other file: a project is built with `yev run <dir>`",
                import.module
            ),
            import.span,
        ));
    }
    resolver::resolve(&program)?;
    let checked = checker::check(&program)?;
    Ok(Compiled {
        program,
        checked,
        source: source.clone(),
    })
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
    let checked = checker::check_in(&program, project.modules_of_declarations(), &project.entry)?;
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
const INTERPRETER_STACK_BYTES: usize = 32 * 1024 * 1024;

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
pub fn run_in<W>(source: &Source, base: &std::path::Path, out: &mut W) -> Result<(), Diagnostic>
where
    W: Write + Send,
{
    let compiled = compile(source)?;
    let program = &compiled.program;
    let checked = &compiled.checked;
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("yev-interpreter".to_string())
            .stack_size(INTERPRETER_STACK_BYTES)
            .spawn_scoped(scope, || {
                interp::run_in(program, checked, &compiled.source, base, out)
            })
            .expect("the interpreter thread starts");
        match handle.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// Run a program and answer how many files it left open: the interpreter's own count,
/// for the test that a scope releases what it opened (part 11 §11.5).
pub fn run_counting_handles<W>(source: &Source, out: &mut W) -> Result<usize, Diagnostic>
where
    W: Write + Send,
{
    let compiled = compile(source)?;
    let program = &compiled.program;
    let checked = &compiled.checked;
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("yev-interpreter".to_string())
            .stack_size(INTERPRETER_STACK_BYTES)
            .spawn_scoped(scope, || {
                interp::run_counting_handles(program, checked, &compiled.source, out)
            })
            .expect("the interpreter thread starts");
        match handle.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// Run a program that has already compiled, writing everything `print` produces
/// to `out`.
pub fn execute<W>(compiled: &Compiled, out: &mut W) -> Result<(), Diagnostic>
where
    W: Write + Send,
{
    let program = &compiled.program;
    let checked = &compiled.checked;
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("yev-interpreter".to_string())
            .stack_size(INTERPRETER_STACK_BYTES)
            .spawn_scoped(scope, || {
                interp::run(program, checked, &compiled.source, out)
            })
            .expect("the interpreter thread starts");
        match handle.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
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
