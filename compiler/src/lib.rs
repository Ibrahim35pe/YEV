//! The YEV compiler and interpreter.
//!
//! The pipeline is:
//!
//! ```text
//! source text -> lexer -> tokens -> parser -> AST -> resolver -> interpreter
//! ```
//!
//! [`compile`] runs everything up to and including the resolver, which is what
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
pub mod diagnostic;
pub mod interp;
pub mod lexer;
pub mod parser;
pub mod resolver;
pub mod source;
pub mod span;
pub mod token;
pub mod value;

use std::io::Write;

pub use diagnostic::{Diagnostic, Phase};
pub use source::Source;

/// The language version this compiler implements, reported by `yev --version`.
pub const LANGUAGE_VERSION: &str = "0.1";

/// Lex, parse and check a program without running it.
pub fn compile(source: &Source) -> Result<ast::Program, Diagnostic> {
    let tokens = lexer::tokenize(source)?;
    let program = parser::parse(tokens)?;
    resolver::resolve(&program)?;
    Ok(program)
}

/// Compile and run a program, writing everything `print` produces to `out`.
pub fn run(source: &Source, out: &mut dyn Write) -> Result<(), Diagnostic> {
    let program = compile(source)?;
    interp::run(&program, out)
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
