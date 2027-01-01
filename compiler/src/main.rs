//! The `yev` command line interface.
//!
//! ```text
//! yev run <file>    compile and run a program
//! yev run <dir>     compile and run a project: every module its `yev.toml` names
//! yev build <file>  compile a program to a machine-code executable
//! yev build <dir>   compile a project: every module its `yev.toml` names, as one program
//! yev build <file> --profile <name>  build it for `debug` or `release` (part 16 §16.4)
//! yev check <file>  compile a program without running it
//! yev check <dir>   compile a project without running it
//! yev derive <file> print the source `@derive` generates, and nothing else
//! yev metadata <file> print the description the types that ask for one emit
//! yev tokens <file> print the tokens the lexer answers, one to a line
//! ```

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use yev::source::Source;
use yev::{
    compile, compile_path, compile_reporting, execute as run_compiled, Diagnostic, Failure,
    CHANNEL, COMPILER_VERSION, LANGUAGE_EDITION, LANGUAGE_VERSION,
};

/// Exit code for a successful run.
const EXIT_OK: u8 = 0;
/// Exit code for a program that failed to compile or run.
const EXIT_ERROR: u8 = 1;
/// Exit code for a mistake in how `yev` itself was called.
const EXIT_USAGE: u8 = 2;
/// Exit code for a file `yev format --check` would change.
///
/// Its own code, because an editor has to be able to tell "this file is untidy" from "this file does
/// not lex": a file the lexer refuses exits with `EXIT_ERROR`, the code every other command gives a
/// diagnostic.
const EXIT_WOULD_CHANGE: u8 = 3;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The two limits a run can be given more room under: the interpreter's statement budget and the
    // arena a build gives a program. Both default to the numbers the language states, so a command
    // that asks for nothing runs exactly as it did before these existed.
    if let Some(asked) = limit(&args, "--max-steps") {
        match asked.parse::<u64>() {
            Ok(steps) if steps > 0 => yev::interp::set_max_steps(Some(steps)),
            _ => {
                eprintln!("error: `--max-steps` needs a positive number of statements");
                return ExitCode::from(EXIT_USAGE);
            }
        }
    }
    if args.iter().any(|arg| arg == "--count-pushes") {
        yev::native::set_count_pushes(true);
    }
    if let Some(asked) = limit(&args, "--arena-bytes") {
        match asked.parse::<usize>() {
            Ok(bytes) if bytes > 0 && bytes <= yev::native::MAX_ARENA => {
                yev::native::set_arena_bytes(Some(bytes))
            }
            // A size above what a reference can encode is refused here rather than at the link,
            // and the reason is not speed: a build that spends its whole compile and then says no
            // is a refusal someone works around. Nothing has to be laid out to know this one - a
            // reference to the arena is PC-relative with a 32-bit signed displacement, so no
            // program, however small, can reach past this number.
            Ok(bytes) if bytes > yev::native::MAX_ARENA => {
                eprintln!(
                    "error: `--arena-bytes` {bytes} cannot be encoded: a reference to the arena is \
                     PC-relative with a 32-bit signed displacement, so the most any program can be \
                     given is {} bytes",
                    yev::native::MAX_ARENA
                );
                return ExitCode::from(EXIT_USAGE);
            }
            _ => {
                eprintln!("error: `--arena-bytes` needs a positive number of bytes");
                return ExitCode::from(EXIT_USAGE);
            }
        }
    }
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
        Some("tokens") => match args.get(1) {
            Some(path) => print_tokens(path),
            None => {
                eprintln!("error: `yev tokens` needs a file to work on");
                eprintln!("usage: yev tokens <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some("ast") => match args.get(1) {
            Some(path) => print_ast(path),
            None => {
                eprintln!("error: `yev ast` needs a file to work on");
                eprintln!("usage: yev ast <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some("typetable") => match args.get(1) {
            Some(path) => print_all_types(path),
            None => {
                eprintln!("error: `yev typetable` needs a file to work on");
                eprintln!("usage: yev typetable <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some("lower") => match args.get(1) {
            Some(path) => print_lower(path),
            None => {
                eprintln!("error: `yev lower` needs a file to work on");
                eprintln!("usage: yev lower <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some("resolve") => match args.get(1) {
            Some(path) => print_resolve(path),
            None => {
                eprintln!("error: `yev resolve` needs a file to work on");
                eprintln!("usage: yev resolve <file>");
                ExitCode::from(EXIT_USAGE)
            }
        },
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
        Some("format") => {
            let mut check = false;
            let mut to_stdout = false;
            let mut path: Option<&str> = None;
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--check" => check = true,
                    "--stdout" => to_stdout = true,
                    other if path.is_none() => path = Some(other),
                    other => {
                        eprintln!("error: `{other}` is not an argument `yev format` takes");
                        eprintln!("usage: yev format [--check | --stdout] <file>");
                        return ExitCode::from(EXIT_USAGE);
                    }
                }
                position += 1;
            }
            let Some(path) = path else {
                eprintln!("error: `yev format` needs a file to work on");
                eprintln!("usage: yev format [--check | --stdout] <file>");
                return ExitCode::from(EXIT_USAGE);
            };
            if check && to_stdout {
                eprintln!("error: `--check` and `--stdout` ask for different things");
                eprintln!("usage: yev format [--check | --stdout] <file>");
                return ExitCode::from(EXIT_USAGE);
            }
            if check {
                format_check(path)
            } else if to_stdout {
                format_stdout(path)
            } else {
                format_in_place(path)
            }
        }
        Some("doc") => {
            let mut out: Option<&str> = None;
            let mut check = false;
            let mut paths: Vec<&str> = Vec::new();
            let usage = "usage: yev doc <file|dir>... [--out <dir>] [--check]";
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--check" => check = true,
                    "--out" => {
                        position += 1;
                        match args.get(position) {
                            Some(directory) => out = Some(directory),
                            None => {
                                eprintln!("error: `--out` needs a directory");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    other if other.starts_with("--") => {
                        eprintln!("error: `{other}` is not an argument `yev doc` takes");
                        eprintln!("{usage}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                    other => paths.push(other),
                }
                position += 1;
            }
            if paths.is_empty() {
                eprintln!("error: `yev doc` needs a file or a directory to work on");
                eprintln!("{usage}");
                return ExitCode::from(EXIT_USAGE);
            }
            doc(&paths, out, check)
        }
        Some("lsp") => {
            let mut path: Option<&str> = None;
            let mut file: Option<&str> = None;
            let mut text: Option<&str> = None;
            let mut at: Option<(usize, usize)> = None;
            let mut question: Option<&str> = None;
            let usage = "usage: yev lsp <file|project> [--file <module>] [--text <file>] --at <line:column> (--definition | --references | --completion)";
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--at" => {
                        position += 1;
                        match args.get(position).and_then(|value| parse_position(value)) {
                            Some(place) => at = Some(place),
                            None => {
                                eprintln!("error: `--at` needs a position as `line:column`");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--file" => {
                        position += 1;
                        match args.get(position) {
                            Some(value) => file = Some(value),
                            None => {
                                eprintln!("error: `--file` needs the path of a module");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--text" => {
                        position += 1;
                        match args.get(position) {
                            Some(value) => text = Some(value),
                            None => {
                                eprintln!(
                                    "error: `--text` needs the path of a file holding the buffer"
                                );
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--stdio" => question = Some("stdio"),
                    "--definition" => question = Some("definition"),
                    "--references" => question = Some("references"),
                    "--completion" => question = Some("completion"),
                    other if other.starts_with("--") => {
                        eprintln!("error: `{other}` is not an argument `yev lsp` takes");
                        eprintln!("{usage}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                    other => path = Some(other),
                }
                position += 1;
            }
            if question == Some("stdio") {
                return lsp_stdio(path.unwrap_or("."));
            }
            let (Some(path), Some(at), Some(question)) = (path, at, question) else {
                eprintln!("error: `yev lsp` needs a file, a position and a question");
                eprintln!("{usage}");
                return ExitCode::from(EXIT_USAGE);
            };
            lsp(path, file, text, at, question)
        }
        Some("profile") => {
            let mut path: Option<&str> = None;
            let mut top: usize = 20;
            let usage = "usage: yev profile <file> [--top <n>]";
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--top" => {
                        position += 1;
                        match args
                            .get(position)
                            .and_then(|value| value.parse::<usize>().ok())
                        {
                            Some(value) => top = value,
                            None => {
                                eprintln!("error: `--top` needs a number of functions");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    other if other.starts_with("--") => {
                        eprintln!("error: `{other}` is not an argument `yev profile` takes");
                        eprintln!("{usage}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                    other => path = Some(other),
                }
                position += 1;
            }
            let Some(path) = path else {
                eprintln!("error: `yev profile` needs a file to run");
                eprintln!("{usage}");
                return ExitCode::from(EXIT_USAGE);
            };
            profile(path, top)
        }
        Some("test") => {
            let mut paths: Vec<&str> = Vec::new();
            let mut only: Option<&str> = None;
            let mut filter: Option<&str> = None;
            let usage = "usage: yev test <file|dir>... [--test <name>] [--filter <text>]";
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--test" => {
                        position += 1;
                        match args.get(position) {
                            Some(value) => only = Some(value),
                            None => {
                                eprintln!("error: `--test` needs the name of a test");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--filter" => {
                        position += 1;
                        match args.get(position) {
                            Some(value) => filter = Some(value),
                            None => {
                                eprintln!("error: `--filter` needs some text to match");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    other if other.starts_with("--") => {
                        eprintln!("error: `{other}` is not an argument `yev test` takes");
                        eprintln!("{usage}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                    other => paths.push(other),
                }
                position += 1;
            }
            if paths.is_empty() {
                eprintln!("error: `yev test` needs a file or a directory to look in");
                eprintln!("{usage}");
                return ExitCode::from(EXIT_USAGE);
            }
            tests(&paths, only, filter)
        }
        Some("lint") => {
            let mut allow: Vec<String> = Vec::new();
            let mut deny: Vec<String> = Vec::new();
            let mut paths: Vec<&str> = Vec::new();
            let usage = "usage: yev lint <file|dir>... [--allow <code>]... [--deny <code>]...";
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--allow" | "--deny" => {
                        let denying = args[position] == "--deny";
                        position += 1;
                        match args.get(position) {
                            Some(code) => {
                                if denying {
                                    deny.push(code.clone());
                                } else {
                                    allow.push(code.clone());
                                }
                            }
                            None => {
                                eprintln!("error: `--allow` and `--deny` need a code");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    other if other.starts_with("--") => {
                        eprintln!("error: `{other}` is not an argument `yev lint` takes");
                        eprintln!("{usage}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                    other => paths.push(other),
                }
                position += 1;
            }
            if paths.is_empty() {
                eprintln!("error: `yev lint` needs a file or a directory to work on");
                eprintln!("{usage}");
                return ExitCode::from(EXIT_USAGE);
            }
            lint_paths(&paths, &allow, &deny)
        }
        Some("debug") => {
            let mut path: Option<&str> = None;
            let mut breaks: Vec<usize> = Vec::new();
            let mut prints: Vec<String> = Vec::new();
            let mut watches: Vec<String> = Vec::new();
            let mut step: usize = 0;
            let mut tasks = false;
            let mut script: Option<String> = None;
            let usage = "usage: yev debug <file> [--break <line>]... [--print <name>]... \
                         [--watch <name>]... [--step <count>] [--tasks] [--script <file|->]";
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--break" => {
                        position += 1;
                        match args
                            .get(position)
                            .and_then(|value| value.parse::<usize>().ok())
                        {
                            Some(line) => breaks.push(line),
                            None => {
                                eprintln!("error: `--break` needs a line number");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--print" => {
                        position += 1;
                        match args.get(position) {
                            Some(name) => prints.push(name.clone()),
                            None => {
                                eprintln!("error: `--print` needs a name");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--watch" => {
                        position += 1;
                        match args.get(position) {
                            Some(name) => watches.push(name.clone()),
                            None => {
                                eprintln!("error: `--watch` needs a name");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--step" => {
                        position += 1;
                        match args
                            .get(position)
                            .and_then(|value| value.parse::<usize>().ok())
                        {
                            Some(count) if count > 0 => step = count,
                            Some(_) => {
                                eprintln!(
                                    "error: `--step` needs a count of at least one statement"
                                );
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                            None => {
                                eprintln!("error: `--step` needs a count of statements");
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--script" => {
                        position += 1;
                        match args.get(position) {
                            Some(source) => script = Some(source.clone()),
                            None => {
                                eprintln!(
                                    "error: `--script` needs a file, or `-` for standard input"
                                );
                                eprintln!("{usage}");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--tasks" => tasks = true,
                    other if path.is_none() => path = Some(other),
                    other => {
                        eprintln!("error: `{other}` is not an argument `yev debug` takes");
                        eprintln!("{usage}");
                        return ExitCode::from(EXIT_USAGE);
                    }
                }
                position += 1;
            }
            match path {
                Some(path) => debug(path, breaks, watches, prints, step, tasks, script),
                None => {
                    eprintln!("error: `yev debug` needs a file to work on");
                    eprintln!("{usage}");
                    ExitCode::from(EXIT_USAGE)
                }
            }
        }
        Some("release") => {
            let mut readiness: Option<String> = None;
            let mut tree: Option<String> = None;
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    "--readiness" | "--tree" => {
                        let name = args[position].clone();
                        position += 1;
                        match args.get(position) {
                            Some(value) if name == "--readiness" => readiness = Some(value.clone()),
                            Some(value) => tree = Some(value.clone()),
                            None => {
                                eprintln!("error: `{name}` needs a value");
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    other => {
                        eprintln!("error: `{other}` is not an argument `yev release` takes");
                        return ExitCode::from(EXIT_USAGE);
                    }
                }
                position += 1;
            }
            // A release is not described as ready without a passing report (part 25, YEV-PLAT-10).
            let Some(name) = readiness else {
                let refused = yev::release::refusal_without_report();
                eprintln!("error[{}]: {}", refused.code, refused.message);
                return ExitCode::from(EXIT_ERROR);
            };
            // The tree is measured where the report is produced, never taken from the caller: a
            // report that claimed a tree it did not measure is the defect this line exists to stop.
            let dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            // The report verifies the compiler it ships with, so the probe runs this binary.
            let this = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("yev"));
            let probe = || yev::release::probe_linux(&this);
            let (measured, lines) = match yev::release::report(&name, tree.as_deref(), &dir, &probe)
            {
                Ok(report) => report,
                Err(refused) => {
                    eprintln!("error[{}]: {}", refused.code, refused.message);
                    return ExitCode::from(EXIT_ERROR);
                }
            };
            print!("{}", yev::release::text(&name, &measured.commit, &lines));
            if let Some(line) = lines.iter().find(|line| !line.passed) {
                let refused = yev::release::refusal_not_ready(&name, line);
                eprintln!("error[{}]: {}", refused.code, refused.message);
                return ExitCode::from(EXIT_ERROR);
            }
            ExitCode::from(EXIT_OK)
        }
        Some("build") => {
            let mut path: Option<&str> = None;
            let mut output: Option<&str> = None;
            // The lines a breakpoint stops at, in the order they were asked for: a cooperative trap
            // before the first instruction of each, written by the emitter (part 31 §31.7).
            let mut breaks: Vec<u32> = Vec::new();
            // Stepping is the same mechanism with a trap on every line the module carries: a stop is a
            // line reached, and a resume is a return, so the program runs to its end printing them.
            let mut stepping = false;
            // The names a watchpoint checks after every store: a stop is the value changing, not the
            // line that assigns it (part 31 §31.7).
            let mut watches: Vec<String> = Vec::new();
            // What `yev build` builds when nothing is asked for: the profile that runs the
            // optimisation passes, which is what this command has always done (part 16 §16.4).
            let mut profile = Profile::Release;
            // Whether this build is given an arena at all (part 17 §17.2, YEV-RUN-02).
            let mut freestanding = false;
            // The machine this build produces code for. The default is the target this compiler has
            // always built for; `--target` names the other one and nothing else changes it. It is a
            // setting of the build rather than an argument threaded through every call, the way the
            // arena a build was asked for is.
            let mut position = 1;
            while position < args.len() {
                match args[position].as_str() {
                    // The two limits are read once, at startup, and applied there: the command
                    // only has to let their value past.
                    "--arena-bytes" | "--max-steps" => {
                        position += 1;
                    }
                    // A switch with no value: the build counts its pushes and prints both counts.
                    "--count-pushes" => {}
                    // A program given no arena: the runtime's memory is the part YEV-RUN-02 lets a
                    // freestanding build omit, and a program that allocates is refused by name
                    // rather than left to stop inside the allocator.
                    "--freestanding" => freestanding = true,
                    // The target a build produces for. One target is built, and it is named here
                    // rather than assumed: a build asked for another one is refused by name
                    // instead of producing a binary for a different machine with nothing said
                    // (part 25 §25.1, the matrix).
                    "--target" => {
                        position += 1;
                        match args.get(position) {
                            Some(name) => {
                                if *name == yev::native::TARGET {
                                    MACHINE.store(0, std::sync::atomic::Ordering::Relaxed);
                                } else if *name == yev::native_arm64::TARGET {
                                    MACHINE.store(1, std::sync::atomic::Ordering::Relaxed);
                                } else {
                                    let refused = yev::native::unsupported_target(name);
                                    eprintln!("error[{}]: {}", refused.code, refused.message);
                                    eprintln!(
                                        "the targets it produces: {} and {} (part 25 §25.1 names eight platforms; the other six need a back end this bootstrap does not carry)",
                                        yev::native::TARGET,
                                        yev::native_arm64::TARGET
                                    );
                                    return ExitCode::from(EXIT_USAGE);
                                }
                            }
                            None => {
                                eprintln!("error: `--target` needs a target name");
                                eprintln!(
                                    "the targets this compiler produces: {}",
                                    yev::native::TARGET
                                );
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "-o" | "--output" => {
                        position += 1;
                        match args.get(position) {
                            Some(value) => output = Some(value.as_str()),
                            None => {
                                eprintln!("error: `{}` needs a path", args[position - 1]);
                                eprintln!(
                                    "usage: yev build <file|dir> [-o <path>] [--profile <name>]"
                                );
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--step" => stepping = true,
                    "--watch" => {
                        position += 1;
                        match args.get(position) {
                            Some(name) => {
                                if !watches.contains(name) {
                                    watches.push(name.clone());
                                }
                            }
                            None => {
                                eprintln!("error: `--watch` needs a name to watch");
                                eprintln!(
                                    "usage: yev build <file|dir> [-o <path>] [--profile <name>] [--break <line>]... [--watch <name>]..."
                                );
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--break" => {
                        position += 1;
                        match args
                            .get(position)
                            .and_then(|value| value.parse::<u32>().ok())
                        {
                            Some(line) => {
                                if !breaks.contains(&line) {
                                    breaks.push(line);
                                }
                            }
                            None => {
                                eprintln!(
                                    "error: `--break` needs a line number, and `{}` is not one",
                                    args.get(position).map(String::as_str).unwrap_or("")
                                );
                                eprintln!(
                                    "usage: yev build <file|dir> [-o <path>] [--profile <name>] [--break <line>]..."
                                );
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    "--profile" => {
                        position += 1;
                        match args.get(position).map(String::as_str) {
                            Some("debug") => profile = Profile::Debug,
                            Some("release") => profile = Profile::Release,
                            Some(other) => {
                                eprintln!(
                                    "error: `{other}` is not a profile this back end builds: `debug` \
                                     and `release` are, and the `profile`, `sanitized` and \
                                     `reproducible` profiles of part 16 §16.4 are not built yet"
                                );
                                return ExitCode::from(EXIT_USAGE);
                            }
                            None => {
                                eprintln!("error: `--profile` needs a name");
                                eprintln!(
                                    "usage: yev build <file|dir> [-o <path>] [--profile <name>]"
                                );
                                return ExitCode::from(EXIT_USAGE);
                            }
                        }
                    }
                    other if path.is_none() => path = Some(other),
                    other => {
                        eprintln!("error: `{other}` is not an argument `yev build` takes");
                        eprintln!("usage: yev build <file|dir> [-o <path>] [--profile <name>]");
                        return ExitCode::from(EXIT_USAGE);
                    }
                }
                position += 1;
            }
            match path {
                Some(path) => build(
                    path,
                    output,
                    profile,
                    &breaks,
                    stepping,
                    &watches,
                    freestanding,
                ),
                None => {
                    eprintln!("error: `yev build` needs a file to work on");
                    eprintln!("usage: yev build <file|dir> [-o <path>] [--profile <name>]");
                    ExitCode::from(EXIT_USAGE)
                }
            }
        }
        Some("ydi") => match args.get(1) {
            Some(path) => read_ydi(path),
            None => {
                eprintln!("error: `yev ydi` needs a program or a YDI file to work on");
                eprintln!("usage: yev ydi <program|file.ydi>");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some("types") => match args.get(1) {
            Some(path) => print_types(path),
            None => {
                eprintln!("error: `yev types` needs a file to work on");
                eprintln!("usage: yev types <file>");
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

/// The value written after `name` in the arguments, when it is written there.
fn limit(args: &[String], name: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == name)?;
    args.get(at + 1).cloned()
}

fn execute(command: &str, path: &str) -> ExitCode {
    if Path::new(path).is_dir() {
        return execute_project(command, Path::new(path));
    }
    // A file that cannot be read has no text to point into, so the message alone has to say
    // which file it is; every other failure renders against the text its span is in.
    if let Err(diagnostic) = read_source(path) {
        report_unreadable(&diagnostic, path);
        return ExitCode::from(EXIT_ERROR);
    }

    if command == "check" {
        // Every error the checker found, in the order it found them: fixing a file is one
        // pass over the whole list, not one build per mistake.
        return match compile_path(Path::new(path)) {
            Ok(compiled) => {
                report_warnings(compiled.warnings(), compiled.source());
                ExitCode::from(EXIT_OK)
            }
            Err(failure) => {
                report_failure(&failure);
                ExitCode::from(EXIT_ERROR)
            }
        };
    }

    // A warning is a property of the program, not of the run, so it is reported
    // before the program starts.
    let compiled = match compile_path(Path::new(path)) {
        Ok(compiled) => compiled,
        Err(failure) => {
            report_failure(&failure);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    report_warnings(compiled.warnings(), compiled.source());

    // `Stdout` is `Send`, so the interpreter can write to it from its own
    // thread; a locked handle is not, and the interpreter runs on a thread with
    // a stack big enough to guarantee its call-depth limit.
    let mut out = io::stdout();
    let result = run_compiled(&compiled, &mut out);
    // Flush whatever the program printed before reporting a runtime error.
    let flush = out.flush();
    if let Err(diagnostic) = result {
        report(&diagnostic, compiled.source());
        return ExitCode::from(EXIT_ERROR);
    }
    if let Err(error) = flush {
        eprintln!("error: could not write program output: {error}");
        return ExitCode::from(EXIT_ERROR);
    }
    ExitCode::from(EXIT_OK)
}

/// Compile a program to a machine-code executable (part 31 §31.2).
///
/// The target is fixed by the back end: `x86_64-unknown-linux-gnu`. The emitted assembly is
/// assembled and linked by this repository's own assembler and linker (part 31 §31.3 to §31.6), so
/// a build needs no host toolchain - `as` and `ld` are not consulted.
/// The profile a build is made for (part 16 §16.4). Two of the five are built: `debug` lowers
/// without the optimisation passes, and `release` lowers and then runs them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Debug,
    Release,
}

/// The machine this build produces code for.
///
/// A build has one target, and it is chosen once, at the command line. It is held here rather than
/// threaded through every call for the same reason the arena is: the value belongs to the build,
/// and a parameter that every caller passes the same value of is a parameter that says nothing.
static MACHINE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The target this build produces for.
fn machine() -> yev::target::Machine {
    match MACHINE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => yev::target::Machine::AArch64,
        _ => yev::target::Machine::X86_64,
    }
}

fn build(
    path: &str,
    output: Option<&str>,
    profile: Profile,
    breaks: &[u32],
    stepping: bool,
    watches: &[String],
    freestanding: bool,
) -> ExitCode {
    // A directory is a project, and a project builds the same way a file does once it is compiled:
    // `yev run <dir>` already resolves one, so what differs is where the compiled program comes from
    // and where the binary lands when `-o` does not say. Stage 1 is a project and Stage 2 builds it,
    // so a project that cannot be built is a hole on the path of the bootstrap's fixed point rather
    // than a convenience this command is missing.
    let target = Path::new(path);
    if target.is_dir() {
        let project = match yev::project::read_project(target) {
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
        // The binary a project builds without `-o` is the project's name in its own directory,
        // which is what a reader who typed `yev build .` will look for.
        let binary = match output {
            Some(path) => Path::new(path).to_path_buf(),
            None => target.join(&project.name),
        };
        return emit(
            &compiled,
            &project.source,
            None,
            profile,
            &binary,
            breaks,
            stepping,
            watches,
            freestanding,
        );
    }
    if let Err(diagnostic) = read_source(path) {
        report_unreadable(&diagnostic, path);
        return ExitCode::from(EXIT_ERROR);
    }
    let compiled = match compile_path(Path::new(path)) {
        Ok(compiled) => compiled,
        Err(failure) => {
            report_failure(&failure);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    report_warnings(compiled.warnings(), compiled.source());
    let binary = match output {
        Some(path) => Path::new(path).to_path_buf(),
        None => Path::new(path).with_extension(""),
    };
    // A debug build carries the line table, and the release build carries none (part 16 §16.4).
    let debug_file = match profile {
        Profile::Debug => Some(path),
        Profile::Release => None,
    };
    emit(
        &compiled,
        compiled.source(),
        debug_file,
        profile,
        &binary,
        breaks,
        stepping,
        watches,
        freestanding,
    )
}

/// Print what a program's YDI says (part 31 §31.7, `docs/ydi.md`).
///
/// The argument is a program or a `.ydi` file: a program is read as the file beside it, which is
/// where a debug build writes it. The parse is the one a debugger would make, so a file this command
/// prints is a file a reader can read, and a file it refuses is refused with the line's own reason.
fn read_ydi(path: &str) -> ExitCode {
    let given = Path::new(path);
    let ydi_path = if given
        .extension()
        .is_some_and(|extension| extension == "ydi")
    {
        given.to_path_buf()
    } else {
        given.with_extension("ydi")
    };
    let text = match std::fs::read_to_string(&ydi_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("error: could not read {}: {error}", ydi_path.display());
            eprintln!(
                "note: YDI is written by a debug build, `yev build <file> --profile debug -o <program>`"
            );
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let ydi = match yev::ydi::parse(&text) {
        Ok(ydi) => ydi,
        Err(reason) => {
            eprintln!("error: {} is not a YDI file: {reason}", ydi_path.display());
            return ExitCode::from(EXIT_ERROR);
        }
    };
    println!("file {}", ydi.file);
    for function in &ydi.functions {
        let lines: Vec<u32> = function
            .lines
            .iter()
            .map(|(_, line)| *line)
            .filter(|line| *line != 0)
            .collect();
        let first = lines.first().copied().unwrap_or(0);
        let last = lines.last().copied().unwrap_or(0);
        println!(
            "function {} {} instructions, lines {first}..{last}, {} scopes, {} names, {} tasks",
            function.name,
            function.instructions,
            function.scopes.len(),
            function.variables.len(),
            function.tasks.len()
        );
    }
    ExitCode::from(EXIT_OK)
}

/// Lower a compiled program and write the executable: the part a file and a project share.
// The debugger's three questions are separate arguments here because each is a flag of its own on the
// command line, and bundling them for the linter would put a struct between a flag and the field it sets.
#[allow(clippy::too_many_arguments)]
fn emit(
    compiled: &yev::Compiled,
    source: &Source,
    debug_file: Option<&str>,
    profile: Profile,
    binary: &Path,
    breaks: &[u32],
    stepping: bool,
    watches: &[String],
    freestanding: bool,
) -> ExitCode {
    if machine() == yev::target::Machine::AArch64 {
        // What this build asked the x86-64 debugger for, named so the refusal can name it back.
        let mut asked: Vec<&str> = Vec::new();
        if profile == Profile::Debug {
            asked.push("a line table (a debug build)");
        }
        if !breaks.is_empty() {
            asked.push("a breakpoint");
        }
        if stepping {
            asked.push("a step count");
        }
        if !watches.is_empty() {
            asked.push("a watch");
        }
        if freestanding {
            asked.push("a freestanding build");
        }
        return emit_arm64(compiled, source, binary, &asked);
    }
    let lowered = match profile {
        Profile::Debug => yev::lower::lower(compiled.program(), compiled.source()),
        Profile::Release => yev::lower_optimised(compiled),
    };
    let module = match lowered {
        Ok(module) => module,
        Err(diagnostic) => {
            report(&diagnostic, source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    // A debug build writes YDI beside the program, after the assembler has run and before the
    // linker does. The file says where each slot's bytes begin, and those numbers are the object's:
    // the compiler's own assembler and `as` do not place a branch at the same offset, so counting
    // them from the text would describe a placement nobody runs. An object exists only once `as`
    // has written one, so a build the assembler refuses leaves no `.ydi` - there is nothing for it
    // to describe.
    // A breakpoint is a trap before the first instruction of its line, and a trap needs the line
    // table: a release build carries none, so the pair is refused rather than silently ignored.
    if (!breaks.is_empty() || stepping || !watches.is_empty()) && debug_file.is_none() {
        eprintln!(
            "error: a breakpoint needs the line table a debug build carries: build with `--profile debug`"
        );
        return ExitCode::from(EXIT_USAGE);
    }
    // Stepping asks for every line the module carries, so the traps it writes are the same ones a
    // breakpoint on each of those lines would write.
    let mut stops: Vec<u32> = breaks.to_vec();
    if stepping {
        for function in &module.functions {
            for block in &function.blocks {
                for line in &block.lines {
                    if *line != 0 && !stops.contains(line) {
                        stops.push(*line);
                    }
                }
            }
        }
        stops.sort_unstable();
    }
    // A breakpoint on a line no instruction carries would never fire, and a debugger that quietly
    // stops nowhere is worse than one that refuses: the lines the module carries are the ones a stop
    // can be asked for.
    if !breaks.is_empty() {
        let mut carried: Vec<u32> = Vec::new();
        for function in &module.functions {
            for block in &function.blocks {
                carried.extend(block.lines.iter().copied());
            }
        }
        if let Some(missing) = stops.iter().find(|line| !carried.contains(line)) {
            eprintln!(
                "error: line {missing} carries no instruction, so a breakpoint there would never fire: it is a blank line, a comment, or a declaration that compiles to nothing"
            );
            return ExitCode::from(EXIT_ERROR);
        }
    }
    let assembly = match yev::native::assembly_with_watches(&module, debug_file, &stops, watches) {
        Ok(assembly) => assembly,
        Err(diagnostic) => {
            report(&diagnostic, source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let assembly_text = if freestanding {
        match yev::native::freestanding_text(&module, assembly.text.clone()) {
            Ok(text) => text,
            Err(diagnostic) => {
                report(&diagnostic, source);
                return ExitCode::from(EXIT_ERROR);
            }
        }
    } else {
        assembly.text.clone()
    };
    let assembly_path = binary.with_extension("s");
    let object_path = binary.with_extension("o");
    // Both side files are written under a temporary name and renamed once the build has produced
    // them both. A failure between the two writes would otherwise leave a new `.s` beside the
    // previous build's `.o`, and that pair is exactly what a person opens when a build fails - two
    // files that disagree about the program they describe. Nothing reads them, which is why the
    // disagreement would never be noticed.
    let assembly_temporary = binary.with_extension("s.new");
    let object_temporary = binary.with_extension("o.new");
    if let Err(error) = std::fs::write(&assembly_temporary, &assembly_text) {
        eprintln!(
            "error: could not write {}: {error}",
            assembly_temporary.display()
        );
        return ExitCode::from(EXIT_ERROR);
    }
    // The object is written by this repository's own assembler (part 31 §31.3 to §31.5): the
    // text is read as YMA, each instruction is encoded to its bytes, and the whole is wrapped in
    // an ELF64 relocatable. The host's `as` is not consulted, and that is the point - a build that
    // ran it could only ever produce code for the machine the build runs on.
    let yma_text = yev::dialect::to_yma(&assembly_text);
    let object = match yev::yma::parse(&yma_text)
        .and_then(|assembly| yev::elf::object_keeping_locals(&assembly))
    {
        Ok(bytes) => bytes,
        Err(diagnostic) => {
            eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    if let Err(error) = std::fs::write(&object_temporary, &object) {
        eprintln!(
            "error: could not write {}: {error}",
            object_temporary.display()
        );
        return ExitCode::from(EXIT_ERROR);
    }
    // Both are complete, so both take their real names together.
    for (temporary, final_path) in [
        (&assembly_temporary, &assembly_path),
        (&object_temporary, &object_path),
    ] {
        if let Err(error) = std::fs::rename(temporary, final_path) {
            eprintln!("error: could not name {}: {error}", final_path.display());
            return ExitCode::from(EXIT_ERROR);
        }
    }
    // Where every slot's bytes begin, read back from the object: the file describes the object a
    // debugger opens, so its offsets are the object's and not a count taken from the text.
    let slots = match yev::ydi::places(&object_path, &module) {
        Ok(slots) => slots,
        Err(reason) => {
            eprintln!("error: could not read the object's places: {reason}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    if let Some(file) = debug_file {
        let ydi_path = binary.with_extension("ydi");
        let text = match yev::ydi::write(&module, file, &assembly.frames, &slots) {
            Ok(text) => text,
            Err(reason) => {
                eprintln!("error: could not write {}: {reason}", ydi_path.display());
                eprintln!(
                    "note: an instruction with no source line after one that has a line is a \
                     defect in the compiler's own lowering, not in the program"
                );
                return ExitCode::from(EXIT_ERROR);
            }
        };
        if let Err(error) = std::fs::write(&ydi_path, text) {
            eprintln!("error: could not write {}: {error}", ydi_path.display());
            return ExitCode::from(EXIT_ERROR);
        }
    }
    // And the linker is this repository's too (part 31 §31.4 and §31.6): it reads the object it
    // just wrote, resolves the names, applies the relocations and lays the sections out. `ld` is
    // not consulted for the same reason `as` is not.
    let linked =
        yev::linker::open(&object, "the object").and_then(|read| yev::linker::link(&[read], &[]));
    match linked {
        Ok(bytes) => {
            if let Err(error) = std::fs::write(binary, &bytes) {
                eprintln!("error: could not write {}: {error}", binary.display());
                return ExitCode::from(EXIT_ERROR);
            }
            // A linker marks the file it writes executable; this one writes the bytes and leaves
            // the mode alone, so it is set here. A build nobody can run is not a build.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Err(error) =
                    std::fs::set_permissions(binary, std::fs::Permissions::from_mode(0o755))
                {
                    eprintln!("error: could not mark {}: {error}", binary.display());
                    return ExitCode::from(EXIT_ERROR);
                }
            }
        }
        Err(diagnostic) => {
            eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
            return ExitCode::from(EXIT_ERROR);
        }
    }
    // A build that fails leaves the previous program at `-o` in place. Every compiler does that,
    // the exit code says the build failed, and deleting a working program because this run could
    // not produce a better one would surprise more people than it helps - so it is left alone
    // deliberately rather than by omission.
    // The object stays beside the program: the compiler produces object files, and a build that
    // threw its own away would leave nothing to link by hand (part 31 §31.2).
    println!("{}", binary.display());
    ExitCode::from(EXIT_OK)
}

/// Compile a program for AArch64 Linux.
///
/// The same four steps the x86-64 build takes - lower, emit, assemble, link - with the target's own
/// emitter, assembler and object writer. What it does not carry is named rather than ignored: the
/// debugger's line table, a breakpoint, a step count, a watch and a freestanding build are all
/// x86-64's in this tree, and a build asked for one of them on this target is refused before
/// anything is written.
fn emit_arm64(
    compiled: &yev::Compiled,
    source: &Source,
    binary: &Path,
    asked: &[&str],
) -> ExitCode {
    if !asked.is_empty() {
        eprintln!(
            "error: this back end does not write {}: {} is the x86-64 build's, and a build asked \
             for it here is refused rather than built without it",
            asked.join(" or "),
            if asked.len() == 1 { "it" } else { "they" }
        );
        return ExitCode::from(EXIT_USAGE);
    }
    let lowered = yev::lower_optimised(compiled);
    let module = match lowered {
        Ok(module) => module,
        Err(diagnostic) => {
            report(&diagnostic, source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let text = match yev::native_arm64::assembly(&module) {
        Ok(text) => text,
        Err(diagnostic) => {
            report(&diagnostic, source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let assembly = match yev::aarch64::parse(&text) {
        Ok(assembly) => assembly,
        Err(diagnostic) => {
            eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let object = match yev::elf::object_for(yev::target::Machine::AArch64, &assembly) {
        Ok(bytes) => bytes,
        Err(diagnostic) => {
            eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let assembly_path = binary.with_extension("s");
    let object_path = binary.with_extension("o");
    if let Err(error) = std::fs::write(&assembly_path, &text) {
        eprintln!(
            "error: could not write {}: {error}",
            assembly_path.display()
        );
        return ExitCode::from(EXIT_ERROR);
    }
    if let Err(error) = std::fs::write(&object_path, &object) {
        eprintln!("error: could not write {}: {error}", object_path.display());
        return ExitCode::from(EXIT_ERROR);
    }
    let linked = yev::linker::open_for(yev::target::Machine::AArch64, &object, "the object")
        .and_then(|read| {
            yev::linker::link_for(
                yev::target::Machine::AArch64,
                &[read],
                &["the object".to_string()],
            )
        });
    match linked {
        Ok(bytes) => {
            if let Err(error) = std::fs::write(binary, &bytes) {
                eprintln!("error: could not write {}: {error}", binary.display());
                return ExitCode::from(EXIT_ERROR);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Err(error) =
                    std::fs::set_permissions(binary, std::fs::Permissions::from_mode(0o755))
                {
                    eprintln!("error: could not mark {}: {error}", binary.display());
                    return ExitCode::from(EXIT_ERROR);
                }
            }
        }
        Err(diagnostic) => {
            eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
            return ExitCode::from(EXIT_ERROR);
        }
    }
    println!("{}", binary.display());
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

/// Report every diagnostic a compile from a path found, against the text their spans are in.
///
/// A file that imports its siblings is compiled from one merged source, so the text to render
/// against is the failure's own, not the entry file's: a span rendered against the wrong text
/// names the wrong file and the wrong line, and a diagnostic that states a false cause is a defect.
fn report_failure(failure: &Failure) {
    match &failure.source {
        Some(source) => {
            for diagnostic in &failure.diagnostics {
                report(diagnostic, source);
            }
        }
        None => {
            for diagnostic in &failure.diagnostics {
                eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
            }
        }
    }
}

fn report_warnings(warnings: &[yev::checker::Warning], source: &Source) {
    for warning in warnings {
        eprint!("{}", warning.render(source));
    }
}

/// `yev debug <file>`: run the program with a debugger that stops where it is told to.
///
/// The trace goes to standard error and the program's own output is untouched, so a run under the
/// debugger writes byte for byte what the same run writes without one. What each breakpoint answered
/// is reported at the end, because a breakpoint that never stopped is the thing a person needs to be
/// told and it is not an error in the program.
fn debug(
    path: &str,
    breaks: Vec<usize>,
    watches: Vec<String>,
    prints: Vec<String>,
    step: usize,
    tasks: bool,
    script: Option<String>,
) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let compiled = match yev::compile(&source) {
        Ok(compiled) => compiled,
        Err(diagnostic) => {
            report(&diagnostic, &source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let directory = std::env::temp_dir().join(format!("yev-debug-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    if let Err(error) = std::fs::create_dir_all(&directory) {
        eprintln!("error: a directory for the run was not made: {error}");
        return ExitCode::from(EXIT_ERROR);
    }
    // A scripted run reads its commands from a file or from standard input, and every command is
    // one the flags also spell: the loop is the same debugger, not a second one.
    let mut commands = String::new();
    if let Some(source) = &script {
        let read = if source == "-" {
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut commands)
        } else {
            std::fs::read_to_string(source).map(|text| {
                commands = text;
                commands.len()
            })
        };
        if let Err(error) = read {
            eprintln!("error: the commands in {source} could not be read: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    }
    let mut trace = std::io::stderr();
    let mut debugger = match &script {
        Some(_) => yev::debugger::Debugger::scripted(&commands, &mut trace),
        None => yev::debugger::Debugger::new(breaks, watches, prints, step, tasks, &mut trace),
    };
    let mut out = std::io::stdout();
    let result = yev::run_observed(&source, &directory, &mut out, &mut debugger);
    let _ = std::fs::remove_dir_all(&directory);
    for (number, answer) in debugger
        .report(compiled.program(), compiled.source())
        .iter()
        .enumerate()
    {
        match answer {
            yev::debugger::Breakpoint::Fired(count) => {
                eprintln!("breakpoint {number}: stopped {count} times")
            }
            yev::debugger::Breakpoint::NeverRan => eprintln!(
                "breakpoint {number}: never ran; the line holds statements and none of them ran"
            ),
            yev::debugger::Breakpoint::NoStatement => {
                eprintln!("breakpoint {number}: no statement on that line")
            }
        }
    }
    for (number, answer) in debugger.watched().iter().enumerate() {
        match answer {
            yev::debugger::Watchpoint::Changed(count) => {
                eprintln!("watchpoint {number}: changed {count} times")
            }
            yev::debugger::Watchpoint::NeverChanged => eprintln!(
                "watchpoint {number}: never changed; the name was bound and its value never differed \
                 at a statement boundary"
            ),
        }
    }
    match result {
        Ok(()) => ExitCode::from(EXIT_OK),
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// `yev doc <file|dir>... [--out <dir>] [--check]`: write a page per source file and an index.
///
/// The order is stated so two runs make the same bytes: the files in the order the arguments name
/// them, a directory's files in sorted path order, and the index last. `--check` is the formatter's
/// contract - 0 when the pages on disk are what it would write, 3 with the paths when they are not,
/// 1 when a file cannot be read or compiled - and it never writes: a check that wrote would be a
/// check that could not be run twice.
fn doc(paths: &[&str], out: Option<&str>, check: bool) -> ExitCode {
    // Each file, with the directory its page's path is relative to: the directory it was found
    // under, or the file's own directory, so two files of the same name in two directories get two
    // pages rather than one page written twice.
    let mut files: Vec<(std::path::PathBuf, std::path::PathBuf)> = Vec::new();
    for path in paths {
        let given = std::path::Path::new(path);
        if given.is_dir() {
            let found = source_files(given);
            for file in found {
                files.push((file, given.to_path_buf()));
            }
        } else {
            let base = given
                .parent()
                .map(|parent| parent.to_path_buf())
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            files.push((given.to_path_buf(), base));
        }
    }
    // Where the pages' paths are relative to: the deepest directory the arguments have in common,
    // so two files of the same name in two directories get two pages and an index reads the same
    // wherever the output directory is.
    let current = common_root(paths).or_else(|| std::env::current_dir().ok());
    let mut pages: Vec<yev::doc::Page> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for (file, base) in &files {
        let name = file.display().to_string();
        let source = match read_source(&name) {
            Ok(source) => source,
            Err(diagnostic) => {
                report_unreadable(&diagnostic, &name);
                refused.push(name);
                continue;
            }
        };
        // A page rests on the parse, not on the check: a module of a library is a program's worth of
        // declarations and not a program on its own - it imports other modules, and a file by itself
        // has no other file - so checking it would refuse exactly the files that most need a page.
        let program = match yev::lexer::tokenize(&source).and_then(yev::parser::parse) {
            Ok(program) => program,
            Err(diagnostic) => {
                report(&diagnostic, &source);
                refused.push(name);
                continue;
            }
        };
        let mut made = yev::doc::page(&source, &program);
        // The page's path is relative to the output directory, so the file's own place under the
        // directory it was found in is what names it: `a/b.yev` is `a/b.md`.
        // The page's path is the file's path under the directory the command was run in, so two
        // files of the same name in two directories get two pages, and an index reads the same
        // wherever the output directory is. A file outside that directory keeps its own name.
        let relative = current
            .as_ref()
            .and_then(|current| file.strip_prefix(current).ok())
            .map(|relative| relative.to_path_buf())
            .or_else(|| {
                file.strip_prefix(base)
                    .ok()
                    .map(|relative| relative.to_path_buf())
            })
            .unwrap_or_else(|| {
                std::path::PathBuf::from(
                    file.file_name()
                        .unwrap_or_else(|| std::ffi::OsStr::new("page")),
                )
            });
        // The index names a page by the path it was given, which is the path the page is written
        // under, so an index reads the same wherever the output directory is.
        made.title = relative.display().to_string();
        made.path = relative.with_extension("md").display().to_string();
        pages.push(made);
    }
    if pages.len() > 1 {
        let index = yev::doc::index(&pages);
        pages.push(index);
    }
    let directory = match out {
        Some(directory) => std::path::PathBuf::from(directory),
        None => files
            .first()
            .map(|(_, base)| base.clone())
            .filter(|base| !base.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::PathBuf::from(".")),
    };
    if check {
        let mut differs = false;
        for page in &pages {
            let target = directory.join(&page.path);
            match std::fs::read_to_string(&target) {
                Ok(text) if text == page.text => {}
                _ => {
                    println!("{}", target.display());
                    differs = true;
                }
            }
        }
        if differs {
            return ExitCode::from(EXIT_WOULD_CHANGE);
        }
        return refused_exit(&refused);
    }
    for page in &pages {
        let target = directory.join(&page.path);
        if let Some(parent) = target.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!("error: {} was not made: {error}", parent.display());
                return ExitCode::from(EXIT_ERROR);
            }
        }
        if let Err(error) = std::fs::write(&target, &page.text) {
            eprintln!("error: {} was not written: {error}", target.display());
            return ExitCode::from(EXIT_ERROR);
        }
        println!("{}", target.display());
    }
    refused_exit(&refused)
}

/// What the command answers when some files were refused: 1, with each of them named.
///
/// A refusal does not stop the run - one file a person cannot document is no reason to leave the
/// other five hundred undocumented - and it is not silent either, because a page that was not made
/// is a thing the person who asked for pages needs to know.
/// The deepest directory every argument is under: a file's own directory, a directory itself.
fn common_root(paths: &[&str]) -> Option<std::path::PathBuf> {
    let mut root: Option<std::path::PathBuf> = None;
    for path in paths {
        let given = std::path::Path::new(path);
        let base = if given.is_dir() {
            given.to_path_buf()
        } else {
            given.parent()?.to_path_buf()
        };
        root = Some(match root {
            None => base,
            Some(current) => {
                let mut shared = std::path::PathBuf::new();
                for (left, right) in current.components().zip(base.components()) {
                    if left != right {
                        break;
                    }
                    shared.push(left);
                }
                shared
            }
        });
    }
    root.filter(|root| !root.as_os_str().is_empty())
}

fn refused_exit(refused: &[String]) -> ExitCode {
    if refused.is_empty() {
        return ExitCode::from(EXIT_OK);
    }
    for name in refused {
        eprintln!("error: {name} was not documented");
    }
    ExitCode::from(EXIT_ERROR)
}

/// Every `.yev` file under a directory, in sorted path order, without descending into a cache.
///
/// A directory below the root that holds `CACHEDIR.TAG` is skipped: that file is the marker the cache
/// convention defines, cargo writes one into its build output, and a build output is not a person's
/// source. The rule is the marker and not the name, because a person may have a source folder called
/// `target`; and the root itself is always walked, tag or not, so `yev doc target` on a folder someone
/// named that still documents what is in it.
///
/// The walk is one function so there is one rule: `yev doc` and `yev lint` both read directories
/// through it.
fn source_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found: Vec<std::path::PathBuf> = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    // Every directory the walk has entered, by the path it resolves to. A symlink that points at an
    // ancestor, or a bind mount of one, is the same directory under another name: entering it again
    // is a walk with no end, and a person with a vendored checkout linked into `src/` would watch
    // `yev doc` never return. The set is what makes the walk terminate whatever the filesystem says.
    let mut entered: std::collections::HashSet<std::path::PathBuf> =
        std::collections::HashSet::new();
    while let Some(directory) = pending.pop() {
        let resolved = std::fs::canonicalize(&directory).unwrap_or_else(|_| directory.clone());
        if !entered.insert(resolved) {
            continue;
        }
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("error: {directory:?} was not read: {error}");
                continue;
            }
        };
        for entry in entries {
            let path = match entry {
                Ok(entry) => entry.path(),
                Err(error) => {
                    eprintln!("error: {directory:?} was not read: {error}");
                    continue;
                }
            };
            if path.is_dir() {
                // A symlinked directory is not descended into at all: a link is a name for a
                // directory that is either already in this tree, where it will be walked under its
                // own name, or outside it, where it is not this repository's source. The rule is
                // the walk's answer to a link, and the set above is its answer to everything else
                // that can point a directory at another.
                let linked = std::fs::symlink_metadata(&path)
                    .map(|metadata| metadata.file_type().is_symlink())
                    .unwrap_or(false);
                if linked {
                    continue;
                }
                if path != root && path.join("CACHEDIR.TAG").is_file() {
                    continue;
                }
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "yev") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// `yev lint <file|dir>... [--allow <code>]... [--deny <code>]...`: report what the linter finds.
///
/// A lint is not a refusal: the program checks, the linter says what it sees, and the run answers 0
/// unless a lint was denied with `--deny`, which makes that code an error and the run answer 1. A file
/// the compiler refuses is reported as the compiler reports it, with the same answer 1, because a lint
/// is a statement about a program that was accepted.
fn lint_paths(paths: &[&str], allow: &[String], deny: &[String]) -> ExitCode {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for path in paths {
        let given = std::path::Path::new(path);
        if given.is_dir() {
            files.extend(source_files(given));
        } else {
            files.push(given.to_path_buf());
        }
    }
    let mut failed = false;
    for file in &files {
        let name = file.display().to_string();
        let source = match read_source(&name) {
            Ok(source) => source,
            Err(diagnostic) => {
                report_unreadable(&diagnostic, &name);
                failed = true;
                continue;
            }
        };
        let compiled = match yev::compile(&source) {
            Ok(compiled) => compiled,
            Err(diagnostic) => {
                eprint!("{}", diagnostic.render(&source));
                failed = true;
                continue;
            }
        };
        for lint in yev::lint::lint(&source, compiled.program()) {
            if allow.iter().any(|code| code == lint.code) {
                continue;
            }
            let denied = deny.iter().any(|code| code == lint.code);
            let diagnostic = yev::diagnostic::Diagnostic::new(
                yev::diagnostic::Phase::Lint,
                lint.code,
                lint.message,
                lint.span,
            );
            let severity = if denied { "error" } else { "warning" };
            eprint!("{}", diagnostic.render_as(severity, &source));
            if denied {
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::from(EXIT_ERROR)
    } else {
        ExitCode::SUCCESS
    }
}

/// `yev lsp <file|project> [--file <module>] --at <line:column> (--definition | --references |
/// --completion)`: answer a question about a position, from the record the resolve pass returns.
///
/// A file inside a project is answered from the project, because an imported name is not in the file
/// alone. `--file` names the module a position is in when the target is the project's directory.
fn lsp(
    path: &str,
    file: Option<&str>,
    text: Option<&str>,
    at: (usize, usize),
    question: &str,
) -> ExitCode {
    let target = Path::new(path);
    let root = if target.is_dir() {
        Some(target.to_path_buf())
    } else {
        target.parent().and_then(|parent| {
            parent
                .ancestors()
                .find(|directory| directory.join("yev.toml").is_file())
                .map(|directory| directory.to_path_buf())
        })
    };
    let compiled = match root {
        Some(root) => {
            if text.is_some() {
                eprintln!(
                    "error: `--text` is for a single file; a project is read from its own files, so pass the file the buffer belongs to"
                );
                return ExitCode::from(EXIT_USAGE);
            }
            let project = match yev::project::read_project(&root) {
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
            match yev::compile_project(&project) {
                Ok(compiled) => compiled,
                Err(diagnostic) => {
                    report(&diagnostic, &project.source);
                    return ExitCode::from(EXIT_ERROR);
                }
            }
        }
        None => {
            // The buffer the caller has in hand is what the question is about: an editor asks about what
            // is on the screen, which is not what the file says while it is being typed.
            let source = match text {
                Some(buffer) => match std::fs::read_to_string(buffer) {
                    Ok(text) => yev::source::Source::new(path, text),
                    Err(error) => {
                        eprintln!("error: the buffer `{buffer}` was not read: {error}");
                        return ExitCode::from(EXIT_ERROR);
                    }
                },
                None => match read_source(path) {
                    Ok(source) => source,
                    Err(diagnostic) => {
                        report_unreadable(&diagnostic, path);
                        return ExitCode::from(EXIT_ERROR);
                    }
                },
            };
            match yev::compile(&source) {
                Ok(compiled) => compiled,
                Err(diagnostic) => {
                    // A buffer that does not parse still answers a completion, from a scan of its own
                    // text and marked partial: a file being typed is not a file that compiles, and the
                    // answer says so rather than refusing to answer.
                    if question == "completion" && text.is_some() {
                        let Some(offset) = yev::lsp::offset_at(&source, at.0, at.1) else {
                            eprintln!("error: {path} has no position {}:{}", at.0, at.1);
                            return ExitCode::from(EXIT_USAGE);
                        };
                        let names: Vec<String> = yev::lsp::scanned_names(&source.text, offset)
                            .into_iter()
                            .map(|name| quoted(&name))
                            .collect();
                        println!(
                            "{{\"path\":{},\"question\":\"completion\",\"answer\":[{}],\"partial\":true}}",
                            quoted(path),
                            names.join(",")
                        );
                        return ExitCode::SUCCESS;
                    }
                    eprint!("{}", diagnostic.render(&source));
                    return ExitCode::from(EXIT_ERROR);
                }
            }
        }
    };
    let source = compiled.source().clone();
    let record = yev::lsp::record_for(compiled.program());
    let asked = file.unwrap_or(path);
    let from = if source.regions().is_empty() {
        0
    } else {
        match region_start(&source, Path::new(asked)) {
            Some(start) => start,
            None => {
                eprintln!(
                    "error: `{asked}` is not a module of `{path}`; `--file` names one, as in `--file src/main.yev`"
                );
                return ExitCode::from(EXIT_USAGE);
            }
        }
    };
    let region_end = source
        .regions()
        .iter()
        .map(|region| region.start)
        .find(|start| *start > from)
        .unwrap_or(source.text.len());
    let region = (from, region_end);
    let Some(offset) = yev::lsp::offset_at_from(&source, from, at.0, at.1) else {
        eprintln!("error: {asked} has no position {}:{}", at.0, at.1);
        return ExitCode::from(EXIT_USAGE);
    };
    // The file the question was asked in, as the project names it: a project's regions carry the paths
    // the modules were read from, which is not always the path on the command line.
    let asked = source.name_at(offset).to_string();
    let asked = asked.as_str();
    // Every answer names the file it is in, because a project's answer may be in another module than
    // the one the question was asked in.
    let place = |span: yev::span::Span| -> String {
        let (line, column) = yev::lsp::position(&source, span);
        format!(
            "{{\"path\":{},\"line\":{line},\"column\":{column}}}",
            quoted(source.name_at(span.start))
        )
    };
    match question {
        "definition" => match yev::lsp::definition(&record, offset) {
            Some(span) => println!(
                "{{\"path\":{},\"question\":\"definition\",\"answer\":{}}}",
                quoted(asked),
                place(span)
            ),
            None => println!(
                "{{\"path\":{},\"question\":\"definition\",\"answer\":null}}",
                quoted(asked)
            ),
        },
        "references" => {
            let places: Vec<String> = yev::lsp::references(&record, offset)
                .into_iter()
                .map(place)
                .collect();
            println!(
                "{{\"path\":{},\"question\":\"references\",\"answer\":[{}]}}",
                quoted(asked),
                places.join(",")
            );
        }
        _ => {
            let names: Vec<String> = yev::lsp::completion(&record, offset, region)
                .into_iter()
                .map(|name| quoted(&name))
                .collect();
            println!(
                "{{\"path\":{},\"question\":\"completion\",\"answer\":[{}]}}",
                quoted(asked),
                names.join(",")
            );
        }
    }
    ExitCode::SUCCESS
}

/// `yev profile <file> [--top <n>]`: run the program and report what its functions cost.
///
/// The numbers are the interpreter's, not the machine's: time is read at the statement boundary, so what is
/// measured is what the interpreter spends. A run too short for the clock to attribute is still reported, with
/// the statement counts standing in for the times and a line above the table saying so.
fn profile(path: &str, top: usize) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let compiled = match yev::compile(&source) {
        Ok(compiled) => compiled,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(&source));
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let mut profiler = yev::profile::Profiler::new();
    let mut out = std::io::stdout();
    let stopped = yev::interp::run_observed(
        compiled.program(),
        compiled.checked(),
        &source,
        Path::new("."),
        &mut out,
        &mut profiler,
    );
    let profile = profiler.finish();
    if profile.too_few_statements() {
        eprintln!(
            "note: the run executed {} {}, fewer than the {} its shares need before they are the program's, so the times below are not attributable: the statement counts are the honest number",
            profile.statements,
            if profile.statements == 1 { "statement" } else { "statements" },
            yev::profile::STATEMENT_FLOOR
        );
    } else if profile.clock_too_coarse() {
        // The resolution is printed in the unit that does not round it to zero: this machine's clock
        // answers in tens of nanoseconds, and `{:.3}ms` of that is `0.000ms`, which is a clock that
        // cannot exist. A note that names the resolution it used has to name it truly.
        let resolution = if profile.resolution < std::time::Duration::from_micros(1) {
            format!("{}ns", profile.resolution.as_nanos())
        } else {
            format!("{:.3}ms", profile.resolution.as_secs_f64() * 1000.0)
        };
        eprintln!(
            "note: the run took {:.3}ms against a clock that answers in {}, so the times below are the clock's noise: the statement counts are the honest number",
            profile.total.as_secs_f64() * 1000.0,
            resolution
        );
    }
    let ranked = profile.ranked();
    println!(
        "{:<24} {:>7} {:>9} {:>9} {:>8} {:>10}",
        "function", "calls", "total", "self", "share", "statements"
    );
    for (name, entry) in ranked.iter().take(top) {
        let share = if profile.total.is_zero() {
            0.0
        } else {
            entry.total.as_secs_f64() / profile.total.as_secs_f64() * 100.0
        };
        println!(
            "{:<24} {:>7} {:>9} {:>9} {:>7.1}% {:>10}",
            name,
            entry.calls,
            format!("{:.3}s", entry.total.as_secs_f64()),
            format!("{:.3}s", entry.own.as_secs_f64()),
            share,
            entry.statements
        );
    }
    if ranked.len() > top {
        eprintln!(
            "{} more function(s) not shown; `--top` raises the count",
            ranked.len() - top
        );
    }
    println!(
        "{:.3}s and {} statements in {} function(s)",
        profile.total.as_secs_f64(),
        profile.statements,
        ranked.len()
    );
    match stopped {
        Ok(()) => ExitCode::SUCCESS,
        Err(diagnostic) => {
            eprint!("{}", diagnostic.render(&source));
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// `yev test <file|dir>... [--test <name>] [--filter <text>]`: find the tests under the paths and run them.
///
/// A suite that finds nothing is a usage error rather than a pass, because a path with a typo in it and a
/// suite that passes look the same from an exit code.
fn tests(paths: &[&str], only: Option<&str>, filter: Option<&str>) -> ExitCode {
    let (found, files) = match yev::test_runner::discover(paths) {
        Ok(found) => found,
        Err(diagnostic) => {
            eprintln!("error[{}]: {}", diagnostic.code, diagnostic.message);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let selected: Vec<yev::test_runner::Test> = match (only, filter) {
        (Some(name), _) => {
            let matching: Vec<&yev::test_runner::Test> =
                found.iter().filter(|test| test.name == name).collect();
            if matching.is_empty() {
                eprintln!("error: no test is called `{name}`; {files} file(s) were read");
                return ExitCode::from(EXIT_USAGE);
            }
            if matching.len() > 1 {
                eprintln!(
                    "error: `{name}` is the name of {} tests, and one name has to be one test:",
                    matching.len()
                );
                for test in &matching {
                    eprintln!("  {}:{}", test.path.display(), test.line);
                }
                return ExitCode::from(EXIT_USAGE);
            }
            vec![yev::test_runner::Test {
                path: matching[0].path.clone(),
                name: matching[0].name.clone(),
                line: matching[0].line,
            }]
        }
        (None, Some(text)) => {
            let matching: Vec<yev::test_runner::Test> = found
                .iter()
                .filter(|test| test.name.contains(text))
                .map(|test| yev::test_runner::Test {
                    path: test.path.clone(),
                    name: test.name.clone(),
                    line: test.line,
                })
                .collect();
            eprintln!("{} of {} tests match `{text}`", matching.len(), found.len());
            if matching.is_empty() {
                eprintln!(
                    "error: nothing matched, and a filter that matches nothing is not a pass"
                );
                return ExitCode::from(EXIT_USAGE);
            }
            matching
        }
        (None, None) => found
            .iter()
            .map(|test| yev::test_runner::Test {
                path: test.path.clone(),
                name: test.name.clone(),
                line: test.line,
            })
            .collect(),
    };
    if selected.is_empty() {
        eprintln!(
            "error: {files} file(s) were read and none of them carries a `@test` function, so there is nothing to run"
        );
        return ExitCode::from(EXIT_USAGE);
    }
    // The program's own statements run before any test does, and a program whose statements stop has
    // stopped before the suite: reporting that as every test's failure would bury the one cause.
    let mut checked: Vec<&std::path::Path> = Vec::new();
    for test in &selected {
        if checked.contains(&test.path.as_path()) {
            continue;
        }
        checked.push(&test.path);
        if let Err(report) = yev::test_runner::run_before_the_tests(&test.path) {
            eprintln!(
                "error: the suite could not run: `{}` stops before any test does",
                test.path.display()
            );
            eprintln!("{report}");
            return ExitCode::from(EXIT_ERROR);
        }
    }
    let mut out = std::io::stderr();
    let outcome = match yev::test_runner::run(&selected, files, &mut out) {
        Ok(outcome) => outcome,
        Err(error) => {
            eprintln!("error: the report could not be written: {error}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    eprintln!(
        "{} passed, {} failed in {} file(s)",
        outcome.passed, outcome.failed, outcome.files
    );
    if outcome.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_ERROR)
    }
}

/// `yev lsp --stdio [<project-dir>]`: speak the protocol on standard input and output until the client
/// exits, and answer with the exit code the protocol asks for.
fn lsp_stdio(path: &str) -> ExitCode {
    let root = Path::new(path);
    let root = if root.is_dir() {
        Some(root.to_path_buf())
    } else {
        None
    };
    let input = std::io::stdin();
    let output = std::io::stdout();
    match yev::lsp_stdio::serve(input.lock(), output.lock(), root) {
        Ok(code) => ExitCode::from(code as u8),
        Err(error) => {
            eprintln!("error: the protocol streams could not be used: {error}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// Where a module's text begins in a project's source.
///
/// The regions name the modules by the paths the project was read from; a path on the command line may
/// be written another way, so the two are compared as resolved paths and, failing that, as the same
/// path from its end.
fn region_start(source: &yev::source::Source, wanted: &Path) -> Option<usize> {
    let resolved = std::fs::canonicalize(wanted).ok();
    for region in source.regions() {
        if let Some(resolved) = &resolved {
            if std::fs::canonicalize(&region.name).ok().as_ref() == Some(resolved) {
                return Some(region.start);
            }
        }
        let here = Path::new(&region.name);
        let same_end = here
            .components()
            .rev()
            .zip(wanted.components().rev())
            .all(|(left, right)| left == right);
        if same_end {
            return Some(region.start);
        }
    }
    None
}

/// A string as a JSON string: quotes and backslashes escaped, and nothing else interpreted.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A position written `line:column`, both 1-based.
fn parse_position(text: &str) -> Option<(usize, usize)> {
    let (line, column) = text.split_once(':')?;
    Some((line.parse().ok()?, column.parse().ok()?))
}

fn print_usage() {
    eprintln!("usage: yev <run|check> <file>");
    eprintln!("       yev ydi <program|file.ydi>");
    eprintln!("       yev types <file>");
    eprintln!("       yev typetable <file>");
    eprintln!("       yev format (--check | --stdout) <file>");
    eprintln!("       yev doc <file|dir>... [--out <dir>] [--check]");
    eprintln!(
        "       yev release --readiness <platform> --tree <commit>
       yev debug <file> [--break <line>]... [--print <name>]... [--watch <name>]... \
         [--step <count>] [--tasks]"
    );
    eprintln!("       yev --version");
    eprintln!("       yev --help");
}

/// What `yev format --check` answers about one file: nothing at all when the file is already formatted,
/// the file's name when it is not, and the lexer's own diagnostic when the file cannot be read.
fn format_check(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match yev::format::format(&source) {
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
        Ok(text) if text == source.text => ExitCode::from(EXIT_OK),
        Ok(_) => {
            println!("{path}");
            ExitCode::from(EXIT_WOULD_CHANGE)
        }
    }
}

/// `yev format <file>`: write the formatted text back over the file, and only when there is
/// something to write.
///
/// Three guards, and each is a way a formatter can break the file it was asked to tidy. A file it
/// refuses is never written, so a refusal cannot truncate a program. A file it would not change is
/// never written, so running it twice touches nothing the second time. And the write goes through a
/// temporary in the same directory and a rename, so a machine that dies mid-write leaves the old file
/// whole rather than a program with its second half missing.
fn format_in_place(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let text = match yev::format::format(&source) {
        Ok(text) => text,
        Err(diagnostic) => {
            report(&diagnostic, &source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    if text == source.text {
        return ExitCode::from(EXIT_OK);
    }
    match replace_file(Path::new(path), &text) {
        Ok(()) => ExitCode::from(EXIT_OK),
        Err(error) => {
            eprintln!("error: {path} was not written: {error}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// Replace `path` with `text`, through a temporary file in the same directory.
///
/// The temporary is beside the file rather than in the system's temporary directory, because a rename
/// across filesystems is not a rename; it carries the old file's permissions, because a formatter has
/// no business changing them; and it is removed if anything fails before the rename, so a failed write
/// leaves no `.name.pid.format` beside the file.
fn replace_file(path: &Path, text: &str) -> std::io::Result<()> {
    let directory = match path.parent() {
        Some(directory) if !directory.as_os_str().is_empty() => directory,
        _ => Path::new("."),
    };
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("formatted"));
    let temporary = directory.join(format!(".{name}.{}.format", std::process::id()));
    let written = std::fs::write(&temporary, text).and_then(|()| {
        let permissions = std::fs::metadata(path)?.permissions();
        std::fs::set_permissions(&temporary, permissions)
    });
    if let Err(error) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

/// What `yev format --stdout` answers: the formatted file, and nothing else.
fn format_stdout(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match yev::format::format(&source) {
        Ok(text) => {
            print!("{text}");
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// `yev derive <file>`: the source the program's `@derive` attributes generate, printed as YEV
/// source and nothing else, so a build can be compared with another byte for byte
/// (part 14 §14.4, YEV-META-05).
/// Prints the tokens a file lexes to, in the written form the bootstrap comparison reads
/// (`docs/bootstrap/tokens.md`): the kind and payload, a tab, and the span.
fn print_tokens(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match yev::lexer::tokenize(&source) {
        Ok(tokens) => {
            for token in &tokens {
                println!("{}", token.written());
            }
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// Prints the tree the parser built, in the written form the bootstrap comparison reads
/// (`docs/bootstrap/ast.md`): one line a node, its facts, and its span.
/// Print the lowering, as `docs/bootstrap/lower.md` writes it.
/// What `yev types` prints: every expression's type, one line each, in the form
/// `docs/bootstrap/lower.md` describes. A third input for a lowering written against the tree
/// alone: the tree prints where an expression is, not what type it has.
fn print_all_types(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let compiled = match compile_reporting(&source) {
        Ok(compiled) => compiled,
        Err(diagnostics) => {
            print!("{}", yev::check_form::write(&diagnostics));
            return ExitCode::from(EXIT_ERROR);
        }
    };
    print!("{}", yev::check_form::write_all_types(compiled.checked()));
    ExitCode::from(EXIT_OK)
}

fn print_lower(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let compiled = match yev::compile(&source) {
        Ok(compiled) => compiled,
        Err(diagnostic) => {
            report(&diagnostic, &source);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match yev::lower::lower(compiled.program(), compiled.source()) {
        Ok(module) => {
            print!("{}", yev::lower_form::write_module(&module));
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn print_ast(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let parsed = yev::lexer::tokenize(&source).and_then(yev::parser::parse);
    match parsed {
        Ok(program) => {
            print!("{}", yev::ast_form::write(&program.items));
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

/// Prints what the resolve pass found about names, in the written form the bootstrap comparison
/// reads (`docs/bootstrap/resolve.md`): the scopes and what each binds, then every place a name is
/// read and the binding it resolved to, then the items the file declares.
fn print_types(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match compile_reporting(&source) {
        Ok(compiled) => {
            print!("{}", yev::check_form::write_types(compiled.checked()));
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostics) => {
            print!("{}", yev::check_form::write(&diagnostics));
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn print_resolve(path: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(diagnostic) => {
            report_unreadable(&diagnostic, path);
            return ExitCode::from(EXIT_ERROR);
        }
    };
    let resolved = yev::lexer::tokenize(&source)
        .and_then(yev::parser::parse)
        .and_then(|program| yev::resolver::resolve_with_record(&program));
    match resolved {
        Ok(record) => {
            print!("{}", yev::resolve_form::write(&record));
            ExitCode::from(EXIT_OK)
        }
        Err(diagnostic) => {
            report(&diagnostic, &source);
            ExitCode::from(EXIT_ERROR)
        }
    }
}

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
    println!("    yev build <file>    compile a YEV program to a machine-code executable");
    println!("    yev build <dir>     compile a project: every module its `yev.toml` names, as one program");
    println!(
        "    yev check <file>    compile a YEV program without running it
    yev types <file>    print the diagnostics the compiler raises, one to a line"
    );
    println!("    yev check <dir>     compile a project without running it");
    println!("    yev derive <file>   print the source `@derive` generates");
    println!("    yev metadata <file> print the description `@reflect` emits");
    println!("    yev tokens <file>   print the tokens the lexer answers, one to a line");
    println!("    yev ast <file>      print the tree the parser builds, one node to a line");
    println!(
        "    yev debug <file>    run the program with a debugger, stopping on the lines given"
    );
    println!("    yev format <file>   write the formatted file back over itself");
    println!("    yev format --check <file>  say whether the formatter would change the file");
    println!("    yev format --stdout <file> print the formatted file");
    println!("    yev --version       print the language, compiler and edition versions");
    println!("    yev --help          print this help");
    println!();
    println!("EXIT CODES:");
    println!("    0    the program compiled, and ran if `run` was given");
    println!("    1    the program failed to compile, or failed while running");
    println!("    2    `yev` was called incorrectly");
    println!("    3    `yev format --check` found a file the formatter would change");
}
