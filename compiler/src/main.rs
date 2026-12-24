//! The `yev` command line interface.
//!
//! ```text
//! yev run <file>    compile and run a program
//! yev check <file>  compile a program without running it
//! ```

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use yev::source::Source;
use yev::{compile, run, Diagnostic, COMPILER_VERSION, LANGUAGE_EDITION, LANGUAGE_VERSION};

/// Exit code for a successful run.
const EXIT_OK: u8 = 0;
/// Exit code for a program that failed to compile or run.
const EXIT_ERROR: u8 = 1;
/// Exit code for a mistake in how `yev` itself was called.
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {
            print_usage();
            ExitCode::from(EXIT_USAGE)
        }
        Some("--version" | "-V") => {
            // Three identities, never one: a program's rules, the software that
            // implements them, and the fixed reading of the rules that a
            // program written for it may rely on (specification part 26).
            println!("language {LANGUAGE_VERSION}");
            println!("compiler {COMPILER_VERSION}");
            println!("edition {LANGUAGE_EDITION}");
            ExitCode::from(EXIT_OK)
        }
        Some("--help" | "-h" | "help") => {
            print_help();
            ExitCode::from(EXIT_OK)
        }
        Some(command @ ("run" | "check")) => match args.get(1) {
            Some(path) => execute(command, path),
            None => {
                eprintln!("error: `yev {command}` needs a file to work on");
                eprintln!("usage: yev {command} <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some(other) => {
            eprintln!("error: unknown command `{other}`");
            print_usage();
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn execute(command: &str, path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(EXIT_ERROR);
        }
    };

    if command == "check" {
        return match compile(&source) {
            Ok(_) => ExitCode::from(EXIT_OK),
            Err(diagnostic) => {
                report(&diagnostic, &source);
                ExitCode::from(EXIT_ERROR)
            }
        };
    }

    // `Stdout` is `Send`, so the interpreter can write to it from its own
    // thread; a locked handle is not, and the interpreter runs on a thread with
    // a stack big enough to guarantee its call-depth limit.
    let mut out = io::stdout();
    let result = run(&source, &mut out);
    // Flush whatever the program printed before reporting a runtime error.
    let flush = out.flush();
    if let Err(diagnostic) = result {
        report(&diagnostic, &source);
        return ExitCode::from(EXIT_ERROR);
    }
    if let Err(error) = flush {
        eprintln!("error: could not write program output: {error}");
        return ExitCode::from(EXIT_ERROR);
    }
    ExitCode::from(EXIT_OK)
}

fn read_source(path: &str) -> Result<Source, String> {
    let path = Path::new(path);
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    Ok(Source::from_path(path, text))
}

fn report(diagnostic: &Diagnostic, source: &Source) {
    eprint!("{}", diagnostic.render(source));
}

fn print_usage() {
    eprintln!("usage: yev <run|check> <file>");
    eprintln!("       yev --version");
    eprintln!("       yev --help");
}

fn print_help() {
    println!(
        "yev - the YEV programming language bootstrap compiler (language {LANGUAGE_VERSION}, edition {LANGUAGE_EDITION})"
    );
    println!();
    println!("USAGE:");
    println!("    yev run <file>      compile and run a YEV program");
    println!("    yev check <file>    compile a YEV program without running it");
    println!("    yev --version       print the language, compiler and edition versions");
    println!("    yev --help          print this help");
    println!();
    println!("EXIT CODES:");
    println!("    0    the program compiled, and ran if `run` was given");
    println!("    1    the program failed to compile, or failed while running");
    println!("    2    `yev` was called incorrectly");
}
