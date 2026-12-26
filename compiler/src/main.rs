//! The `yev` command line interface.
//!
//! ```text
//! yev run <file>    compile and run a program
//! yev run <dir>     compile and run a project: every module its `yev.toml` names
//! yev check <file>  compile a program without running it
//! yev check <dir>   compile a project without running it
//! yev derive <file> print the source `@derive` generates, and nothing else
//! yev metadata <file> print the description the types that ask for one emit
//! ```

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use yev::source::Source;
use yev::{
    compile, execute as run_compiled, Diagnostic, CHANNEL, COMPILER_VERSION, LANGUAGE_EDITION,
    LANGUAGE_VERSION,
};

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
            println!("channel {CHANNEL}");
            ExitCode::from(EXIT_OK)
        }
        Some("--help" | "-h" | "help") => {
            print_help();
            ExitCode::from(EXIT_OK)
        }
        Some("metadata") => match args.get(1) {
            Some(path) => print_metadata(path),
            None => {
                eprintln!("error: `yev metadata` needs a file to work on");
                eprintln!("usage: yev metadata <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some("derive") => match args.get(1) {
            Some(path) => print_derived(path),
            None => {
                eprintln!("error: `yev derive` needs a file to work on");
                eprintln!("usage: yev derive <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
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
    if Path::new(path).is_dir() {
        return execute_project(command, Path::new(path));
    }
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };

    if command == "check" {
        return match compile(&source) {
            Ok(compiled) => {
                report_warnings(compiled.warnings(), &source);
                ExitCode::from(EXIT_OK)
            }
            Err(diagnostic) => {
                report(&diagnostic, &source);
                ExitCode::from(EXIT_ERROR)
            }
        };
    }

    // A warning is a property of the program, not of the run, so it is reported
    // before the program starts.
    let compiled = match compile(&source) {
        Ok(compiled) => compiled,
        Err(diagnostic) => {
            report(&diagnostic, &source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    report_warnings(compiled.warnings(), &source);

    // `Stdout` is `Send`, so the interpreter can write to it from its own
    // thread; a locked handle is not, and the interpreter runs on a thread with
    // a stack big enough to guarantee its call-depth limit.
    let mut out = io::stdout();
    let result = run_compiled(&compiled, &mut out);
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

fn execute_project(command: &str, directory: &Path) -> ExitCode {
    let project = match yev::project::read_project(directory) {
        Ok(project) => project,
        Err(failure) => {
            match &failure.source {
                Some(source) => report(&failure.diagnostic, source),
                None => eprintln!(
                    "error[{}]: {}",
                    failure.diagnostic.code, failure.diagnostic.message
                ),
            }
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let compiled = match yev::compile_project(&project) {
        Ok(compiled) => compiled,
        Err(diagnostic) => {
            report(&diagnostic, &project.source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    report_warnings(compiled.warnings(), &project.source);
    if command == "check" {
        return ExitCode::from(EXIT_OK);
    }
    let mut out = io::stdout();
    let result = run_compiled(&compiled, &mut out);
    let flush = out.flush();
    if let Err(diagnostic) = result {
        report(&diagnostic, &project.source);
        return ExitCode::from(EXIT_ERROR);
    }
    if let Err(error) = flush {
        eprintln!("error: could not write program output: {error}");
        return ExitCode::from(EXIT_ERROR);
    }
    ExitCode::from(EXIT_OK)
}

fn read_source(path: &str) -> Result<Source, Diagnostic> {
    yev::read_source(Path::new(path))
}

/// Report a file the build could not read, naming it: there is no text to point into, so
/// the message alone would not say which file.
fn report_unreadable(diagnostic: &Diagnostic, path: &str) {
    eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
    eprintln!("  --> {path}");
}

fn report(diagnostic: &Diagnostic, source: &Source) {
    eprint!("{}", diagnostic.render(source));
}

fn report_warnings(warnings: &[yev::checker::Warning], source: &Source) {
    for warning in warnings {
        eprint!("{}", warning.render(source));
    }
}

fn print_usage() {
    eprintln!("usage: yev <run|check> <file>");
    eprintln!("       yev --version");
    eprintln!("       yev --help");
}

/// `yev derive <file>`: the source the program's `@derive` attributes generate, printed as YEV
/// source and nothing else, so a build can be compared with another byte for byte
/// (part 14 §14.4, YEV-META-05).
fn print_derived(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    // The program is compiled before anything is printed: a command that printed a comparison
    // the same file refuses to run would be worse than one that says why it cannot (part 14 §14.4).
    let generated =
        compile(&source).and_then(|compiled| yev::derive::generated(&compiled.program().items));
    match generated {
        Ok(functions) => {
            print!("{}", yev::derive::source(&functions));
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// `yev metadata <file>`: the description the types that write `@reflect` emit, and nothing at
/// all for a program that asks for none (part 14 §14.3, YEV-META-04).
fn print_metadata(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match compile(&source) {
        Ok(compiled) => {
            print!("{}", yev::reflect::source(&compiled.program().items));
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn print_help() {
    println!(
        "yev - the YEV programming language bootstrap compiler (language {LANGUAGE_VERSION}, edition {LANGUAGE_EDITION})"
    );
    println!();
    println!("USAGE:");
    println!("    yev run <file>      compile and run a YEV program");
    println!(
        "    yev run <dir>       compile and run a project: every module its `yev.toml` names"
    );
    println!("    yev check <file>    compile a YEV program without running it");
    println!("    yev check <dir>     compile a project without running it");
    println!("    yev derive <file>   print the source `@derive` generates");
    println!("    yev metadata <file> print the description `@reflect` emits");
    println!("    yev --version       print the language, compiler and edition versions");
    println!("    yev --help          print this help");
    println!();
    println!("EXIT CODES:");
    println!("    0    the program compiled, and ran if `run` was given");
    println!("    1    the program failed to compile, or failed while running");
    println!("    2    `yev` was called incorrectly");
}
