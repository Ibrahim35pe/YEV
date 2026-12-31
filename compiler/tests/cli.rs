//! End-to-end tests of the `yev` command line interface.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "common/mod.rs"]
mod common;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

fn yev(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yev"))
        .args(args)
        .output()
        .expect("the yev binary should run")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn fixture(name: &str) -> String {
    root()
        .join("tests/fixtures")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

#[test]
fn run_prints_the_program_output_and_exits_zero() {
    let output = yev(&["run", &fixture("hello.yev")]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "hello from a fixture\n");
    assert!(stderr(&output).is_empty());
}

#[test]
fn run_executes_an_example_and_matches_its_golden_output() {
    let example = root().join("examples/primes.yev");
    let expected = fs::read_to_string(root().join("examples/expected/primes.out"))
        .expect("the golden file should be readable");
    let output = yev(&["run", &example.to_string_lossy()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);
}

#[test]
fn check_accepts_a_valid_program_without_running_it() {
    let output = yev(&["check", &fixture("hello.yev")]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
}

#[test]
fn check_reports_a_parse_error() {
    let output = yev(&["check", &fixture("parse_error.yev")]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("error[YEV2"), "stderr: {message}");
    assert!(message.contains("parse_error.yev:4:5"), "stderr: {message}");
}

#[test]
fn check_reports_a_check_error() {
    let output = yev(&["check", &fixture("check_error.yev")]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("error[YEV3"), "stderr: {message}");
    assert!(
        message.contains("undefined variable `missing`"),
        "stderr: {message}"
    );
}

#[test]
fn run_reports_a_runtime_error_and_keeps_the_output_printed_so_far() {
    let output = yev(&["run", &fixture("runtime_error.yev")]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "before\n");
    let message = stderr(&output);
    assert!(message.contains("error[YEV4"), "stderr: {message}");
    assert!(message.contains("division by zero"), "stderr: {message}");
}

#[test]
fn a_missing_file_is_reported() {
    let output = yev(&["run", "does-not-exist.yev"]);
    assert_eq!(output.status.code(), Some(1));
    let message = stderr(&output);
    assert!(message.contains("error[YEV1000]"), "stderr: {message}");
    assert!(message.contains("could not be read"), "stderr: {message}");
}

#[test]
fn an_unknown_command_is_a_usage_error() {
    let output = yev(&["frobnicate", "file.yev"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("unknown command `frobnicate`"));
}

#[test]
fn a_command_without_a_file_is_a_usage_error() {
    let output = yev(&["run"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("needs a file"));
}

#[test]
fn version_and_help_are_available() {
    let version = yev(&["--version"]);
    assert!(version.status.success());
    let text = stdout(&version);
    // The exact output, not a substring: the four identities are what the version
    // policy promises, so a change to any of them has to fail this test.
    let expected = format!(
        "language 0.1\ncompiler {}\nedition 2026\nchannel nightly\n",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(text, expected);

    let help = yev(&["--help"]);
    assert!(help.status.success());
    let text = stdout(&help);
    assert!(text.contains("yev run <file>"));
    assert!(text.contains("yev check <file>"));
}

#[test]
fn build_writes_a_program_that_runs() {
    let directory = common::scratch();
    let source = directory.join("program.yev");
    fs::write(&source, "print(6 * 7);\n").expect("a file");
    let binary = directory.join("program");
    let output = yev(&[
        "build",
        source.to_str().expect("a path"),
        "-o",
        binary.to_str().expect("a path"),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let ran = common::output(&binary, None).expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "42\n");
    fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn build_takes_a_project_and_writes_one_program_from_its_modules() {
    // A project is a directory with a manifest, and `yev build` on one compiles every module into
    // one program - the path the bootstrap's fixed point needs, because Stage 1 is a project and
    // Stage 2 builds it. The binary without `-o` lands in the project's directory under its name.
    let directory = common::scratch();
    fs::create_dir_all(directory.join("src")).expect("a directory");
    fs::write(
        directory.join("yev.toml"),
        "name = \"demo\"\nentry = \"src/main.yev\"\n",
    )
    .expect("a manifest");
    fs::write(
        directory.join("src/lib.yev"),
        "pub fn twice(n: Int64) -> Int64 {\n    return n * 2;\n}\n",
    )
    .expect("a module");
    fs::write(
        directory.join("src/main.yev"),
        "import lib.{twice};\nprint(twice(21));\n",
    )
    .expect("the entry module");
    let output = yev(&["build", directory.to_str().expect("a path")]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let binary = directory.join("demo");
    let ran = common::output(&binary, None).expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "42\n",
        "the module's function is in the program the build wrote"
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn build_takes_a_file_that_imports_its_siblings() {
    // A file that imports a module beside it is a directory of modules with this file as the entry,
    // with no manifest: `yev check`, `yev build` and the binary are one path, and the module's
    // function is a symbol in the program the build wrote. The symbol is the check that matters,
    // because a call the back end eliminated would leave the exit code green and prove nothing.
    let directory = common::scratch();
    fs::write(
        directory.join("lib.yev"),
        "pub fn twice(n: Int64) -> Int64 {\n    return n * 2;\n}\n",
    )
    .expect("a module");
    let source = directory.join("main.yev");
    fs::write(&source, "import lib.{twice};\nprint(twice(21));\n").expect("the entry");
    let checked = yev(&["check", source.to_str().expect("a path")]);
    assert!(
        checked.status.success(),
        "check accepts it, stderr: {}",
        stderr(&checked)
    );
    let binary = directory.join("prog");
    let output = yev(&[
        "build",
        source.to_str().expect("a path"),
        "-o",
        binary.to_str().expect("a path"),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let ran = common::output(&binary, None).expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "42\n");
    let bytes = fs::read(&binary).expect("the program the build wrote");
    let symbol = b"yev_lib__twice";
    assert!(
        bytes.windows(symbol.len()).any(|window| window == symbol),
        "the module's function is a symbol in the binary, not a call that was eliminated"
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn build_refuses_a_file_whose_import_has_no_sibling() {
    let directory = common::scratch();
    let source = directory.join("main.yev");
    fs::write(&source, "import gone;\nprint(1);\n").expect("the entry");
    let output = yev(&["build", source.to_str().expect("a path")]);
    assert!(!output.status.success(), "the import has no module to read");
    assert!(
        stderr(&output).contains("gone"),
        "the refusal names the module: {}",
        stderr(&output)
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn build_refuses_a_construct_the_back_end_cannot_emit() {
    let directory = common::scratch();
    // A comparison of two lists is refused by name; `print` of a `Float64` was the construct this
    // test named until the formatter landed (part 16 §16.5).
    let source = directory.join("program.yev");
    fs::write(&source, "let xs = [1, 2];\nprint(xs == xs);\n").expect("a file");
    let output = yev(&["build", source.to_str().expect("a path")]);
    assert!(!output.status.success(), "the build is refused");
    assert!(
        stderr(&output).contains("YEV5028"),
        "the refusal names the code: {}",
        stderr(&output)
    );
    fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_build_takes_a_profile_and_the_two_built_ones_differ_where_the_passes_do() {
    // Part 16 §16.4 names five profiles and this back end builds two of them: `debug` lowers
    // without the optimisation passes and `release` lowers and runs them. The difference is not a
    // comment in a header, it is the code: a program whose answer the folder can know costs an
    // instruction in `debug` and none in `release`, and both binaries answer the same thing.
    let directory = common::scratch();
    let program = directory.join("folds.yev");
    fs::write(&program, "var n = 2;\nprint(n * 3);\n").expect("the program is written");
    let debug = directory.join("folds-debug");
    let release = directory.join("folds-release");
    for (profile, binary) in [("debug", &debug), ("release", &release)] {
        let output = yev(&[
            "build",
            &program.to_string_lossy(),
            "-o",
            &binary.to_string_lossy(),
            "--profile",
            profile,
        ]);
        assert!(
            output.status.success(),
            "the {profile} build should succeed, stderr: {}",
            stderr(&output)
        );
        let ran = common::output(binary, None).expect("the program runs");
        assert_eq!(
            stdout(&ran),
            "6\n",
            "the {profile} build answers what the interpreter answers"
        );
    }
    let assembly = |binary: &PathBuf| {
        fs::read_to_string(binary.with_extension("s")).expect("the assembly is left beside it")
    };
    let multiplied = |text: &str| {
        text.lines()
            .filter(|line| line.trim_start().starts_with("imul"))
            .count()
    };
    // The count is over the whole file, and the runtime routines carry multiplies of their own, so
    // what the profiles are held to is the difference: the program's own multiplication is an
    // instruction in `debug` and a constant in `release`, one instruction either way.
    let debug_multiplies = multiplied(&assembly(&debug));
    let release_multiplies = multiplied(&assembly(&release));
    assert_eq!(
        debug_multiplies,
        release_multiplies + 1,
        "the release build folded the program's multiplication and the debug build did not: \
         {debug_multiplies} against {release_multiplies}"
    );
}

#[test]
fn a_profile_this_back_end_does_not_build_is_refused_by_name() {
    // Three of the five profiles of part 16 §16.4 have no implementation in this back end, and a
    // build asked for one is refused by name rather than quietly built as another profile.
    let output = yev(&["build", &fixture("hello.yev"), "--profile", "sanitized"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "a profile that is not built is a mistake in how `yev` was called"
    );
    let words = stderr(&output);
    assert!(
        words.contains("`sanitized` is not a profile this back end builds"),
        "the message names the profile: {words}"
    );
    assert!(
        words.contains("`profile`, `sanitized` and `reproducible`"),
        "the message names the ones that are not built: {words}"
    );
}

#[test]
fn the_build_leaves_an_object_file_that_links_and_runs_on_its_own() {
    // Phase 11's acceptance names this: the compiler produces object files, and a test links and runs
    // them. The file the emitter's assembly becomes is a real object, not a step inside one command,
    // so it is linked here by hand, without `yev` in the loop, and the program it makes answers what
    // the program says (part 31 §31.2).
    let directory = common::scratch();
    let program = directory.join("object.yev");
    fs::write(&program, "print(6 * 7);\n").expect("the program is written");
    let built = directory.join("object");
    let output = yev(&[
        "build",
        &program.to_string_lossy(),
        "-o",
        &built.to_string_lossy(),
    ]);
    assert!(
        output.status.success(),
        "the build should succeed, stderr: {}",
        stderr(&output)
    );
    let object = built.with_extension("o");
    assert!(
        object.is_file(),
        "the build leaves an object file beside the program: {}",
        object.display()
    );
    let linked = directory.join("object-relinked");
    let linking = Command::new("ld")
        .args(["-o", &linked.to_string_lossy(), &object.to_string_lossy()])
        .output()
        .expect("the host linker runs");
    assert!(
        linking.status.success(),
        "the object links on its own, stderr: {}",
        String::from_utf8_lossy(&linking.stderr)
    );
    let ran = common::output(&linked, None).expect("the linked program runs");
    assert_eq!(
        stdout(&ran),
        "42\n",
        "the program the object makes answers what the source says"
    );
}

#[test]
fn a_built_object_describes_the_frame_of_every_function() {
    // Part 31 §31.2 puts unwind tables among the back end's units, and an entry at an address is not
    // one: a table that says a function has no frame unwinds to the wrong place, and a table that
    // describes the frame one instruction late does too. What is checked here is the row sequence
    // the host's reader decodes - `rsp+8` before the push, `rsp+16` with the caller's frame pointer
    // at `c-16` once it has run, `rbp+16` once the frame pointer is the frame address, and `rsp+8`
    // again in the epilogue after the pop - for a function the program declares and for a routine of
    // the runtime, because every print and every stop goes through one of those.
    let directory = common::scratch();
    let program = directory.join("unwind.yev");
    fs::write(
        &program,
        "fn twice(n: Int64) -> Int64 { return n * 2; }\nvar a = 1;\nprint(twice(a));\n",
    )
    .expect("the program is written");
    let binary = directory.join("unwind");
    let output = yev(&[
        "build",
        &program.to_string_lossy(),
        "-o",
        &binary.to_string_lossy(),
        "--profile",
        "release",
    ]);
    assert!(
        output.status.success(),
        "the build should succeed, stderr: {}",
        stderr(&output)
    );
    let object = binary.with_extension("o");
    let frames = Command::new("readelf")
        .args(["--debug-dump=frames-interp", &object.to_string_lossy()])
        .output()
        .expect("readelf runs");
    let table = String::from_utf8_lossy(&frames.stdout).into_owned();
    // Each entry: the address its code starts at, and the rows it decodes to, as (address, CFA).
    let mut entries: Vec<(u64, Vec<(u64, String)>)> = Vec::new();
    for line in table.lines() {
        if let Some(rest) = line.split("pc=").nth(1) {
            let from = rest.split("..").next().unwrap_or("0");
            let address = u64::from_str_radix(from, 16).unwrap_or(0);
            entries.push((address, Vec::new()));
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 2 && fields[0].starts_with("0000") {
            if let (Some(entry), Ok(address)) =
                (entries.last_mut(), u64::from_str_radix(fields[0], 16))
            {
                entry.1.push((address, fields[1].to_string()));
            }
        }
    }
    let symbols = Command::new("readelf")
        .args(["-s", &object.to_string_lossy()])
        .output()
        .expect("readelf runs");
    let listing = String::from_utf8_lossy(&symbols.stdout).into_owned();
    let address_of = |wanted: &str| -> u64 {
        listing
            .lines()
            .find(|line| line.trim_end().ends_with(&format!(" {wanted}")))
            .and_then(|line| {
                let mut fields = line.split_whitespace();
                fields.next()?;
                u64::from_str_radix(fields.next()?, 16).ok()
            })
            .unwrap_or_else(|| panic!("the object defines `{wanted}`: {listing}"))
    };
    for function in ["yev_main", "yev_print_i64"] {
        let address = address_of(function);
        let rows = entries
            .iter()
            .find(|(from, _)| *from == address)
            .map(|(_, rows)| rows)
            .unwrap_or_else(|| panic!("the object describes `{function}`'s frame: {table}"));
        let has = |cfa: &str| rows.iter().any(|(_, value)| value == cfa);
        assert!(
            has("rsp+8"),
            "`{function}` starts with the frame the caller left: {table}"
        );
        assert!(
            has("rsp+16"),
            "`{function}` describes the address after its push, where the canonical frame address \
             has moved and the caller's frame pointer is saved: {table}"
        );
        assert!(
            has("rbp+16"),
            "`{function}` describes the frame once the frame pointer is the frame address: {table}"
        );
        let epilogue = rows
            .iter()
            .position(|(_, value)| value == "rbp+16")
            .map(|at| &rows[at..])
            .expect("the frame is described");
        assert!(
            epilogue.iter().any(|(_, value)| value == "rsp+8"),
            "`{function}` describes its epilogue, where the frame is gone again: {table}"
        );
    }
}

/// The frame the rows describe at an address, against the frame the instructions actually build
/// there. This is the guard the unwind tables needed: a table is right when a walker reading any
/// address of any routine lands where the machine is, and checking the routines someone thought to
/// name leaves the ones nobody named - which is where the two frameless float routines were.
#[test]
fn every_address_of_every_routine_is_described_as_the_machine_stands_there() {
    let directory = common::scratch();
    let program = directory.join("walk.yev");
    // Floats reach the runtime's own frame-carrying routines, and the print reaches the rest.
    fs::write(&program, "print(1.5);\nprint(2);\npanic(\"no\");\n")
        .expect("the program is written");
    let binary = directory.join("walk");
    let output = yev(&[
        "build",
        &program.to_string_lossy(),
        "-o",
        &binary.to_string_lossy(),
        "--profile",
        "release",
    ]);
    assert!(
        output.status.success(),
        "the build should succeed, stderr: {}",
        stderr(&output)
    );
    let object = binary.with_extension("o");
    let frames = Command::new("readelf")
        .args(["--debug-dump=frames-interp", &object.to_string_lossy()])
        .output()
        .expect("readelf runs");
    let table = String::from_utf8_lossy(&frames.stdout).into_owned();
    // An entry: where its code starts and ends, the register names its header lists, and its rows
    // as an address and the value the row prints for the canonical frame address and for each of
    // those names in order - a row prints values and not names, so the names are kept beside them.
    type Columns = Vec<(String, String)>;
    struct Entry {
        start: u64,
        end: u64,
        rows: Vec<(u64, String, Columns)>,
        registers: Vec<String>,
    }
    let mut entries: Vec<Entry> = Vec::new();
    for line in table.lines() {
        if let Some(rest) = line.split("pc=").nth(1) {
            let mut range = rest.split("..");
            let from = range.next().unwrap_or("0");
            let to = range
                .next()
                .unwrap_or("0")
                .split_whitespace()
                .next()
                .unwrap_or("0");
            entries.push(Entry {
                start: u64::from_str_radix(from, 16).unwrap_or(0),
                end: u64::from_str_radix(to, 16).unwrap_or(0),
                rows: Vec::new(),
                registers: Vec::new(),
            });
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.first() == Some(&"LOC") {
            if let Some(entry) = entries.last_mut() {
                entry.registers = fields
                    .iter()
                    .skip_while(|field| **field != "CFA")
                    .skip(1)
                    .map(|field| field.to_string())
                    .collect();
            }
            continue;
        }
        if fields.len() >= 2 && fields[0].starts_with("0000") {
            if let (Some(entry), Ok(address)) =
                (entries.last_mut(), u64::from_str_radix(fields[0], 16))
            {
                let cfa = fields[1].to_string();
                let values = entry
                    .registers
                    .iter()
                    .enumerate()
                    .map(|(column, name)| {
                        let value = fields
                            .get(2 + column)
                            .map(|value| value.to_string())
                            .unwrap_or_else(|| "u".to_string());
                        (name.clone(), value)
                    })
                    .collect();
                entry.rows.push((address, cfa, values));
            }
        }
    }
    // Where the labels are. A label is where a jump lands, and a jump lands with the routine's
    // frame intact: the second epilogue of a routine that has two is reached that way, after the
    // `ret` of the first, and a walker that reads the block after the `ret` as the state at entry
    // would look for a frame the machine still has. The symbols are the labels the assembler kept.
    let symbols = Command::new("nm")
        .args(["--defined-only", &object.to_string_lossy()])
        .output()
        .expect("nm runs");
    // Every symbol the object defines: its address, the letter `nm` prints between the address and
    // the name, and the name.
    let mut defined: Vec<(u64, char, String)> = String::from_utf8_lossy(&symbols.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let address = u64::from_str_radix(fields.next()?, 16).ok()?;
            let kind = fields.next()?.chars().next()?;
            let name = fields.next()?.to_string();
            Some((address, kind, name))
        })
        .collect();
    defined.sort_unstable();
    // A label in the text is a place a jump lands; a label in the data sections shares an address
    // with whatever code happens to sit there and is not a label at all. `nm` says which by the
    // letter it prints between the address and the name.
    let mut labels: Vec<u64> = defined
        .iter()
        .filter(|(_, kind, _)| matches!(kind, 't' | 'T'))
        .map(|(address, _, _)| *address)
        .collect();
    labels.sort_unstable();
    // The filter has work to do, and this holds both sides of it: the object has symbols outside
    // the text whose addresses fall inside a routine - every section of a relocatable object starts
    // at zero, so the data's addresses are offsets into the data and an address alone does not say
    // which section it is in - and every address the walk takes is a symbol in the text.
    let outside: Vec<&(u64, char, String)> = defined
        .iter()
        .filter(|(address, kind, _)| {
            !matches!(kind, 't' | 'T')
                && entries
                    .iter()
                    .any(|entry| entry.start < *address && *address < entry.end)
        })
        .collect();
    assert!(
        !outside.is_empty(),
        "the object has symbols outside the text inside a routine, which is what the filter is for"
    );
    let text: Vec<u64> = defined
        .iter()
        .filter(|(_, kind, _)| matches!(kind, 't' | 'T'))
        .map(|(address, _, _)| *address)
        .collect();
    for address in &labels {
        assert!(
            text.contains(address),
            "the walk takes {address:#x}, which is a symbol in the text: a symbol in the data can \
             print the same address and is not a place a jump lands"
        );
    }
    let disassembly = Command::new("objdump")
        .args(["-d", "--no-show-raw-insn", &object.to_string_lossy()])
        .output()
        .expect("objdump runs");
    let code = String::from_utf8_lossy(&disassembly.stdout).into_owned();
    // The instructions by address, as (address, mnemonic and operands).
    let mut instructions: Vec<(u64, String)> = Vec::new();
    for line in code.lines() {
        let trimmed = line.trim_start();
        let Some((address, rest)) = trimmed.split_once(':') else {
            continue;
        };
        let Ok(address) = u64::from_str_radix(address.trim(), 16) else {
            continue;
        };
        let instruction = rest.trim();
        if instruction.is_empty() {
            continue;
        }
        instructions.push((address, instruction.to_string()));
    }
    let mut checked = 0usize;
    for Entry {
        start, end, rows, ..
    } in &entries
    {
        let mut below: i64 = 8;
        let mut framed = false;
        // Whether the routine has a frame at all: a label restores the frame of a routine that
        // pushed one, and there is nothing to restore in a routine that did not.
        let mut has_frame = false;
        // Every register the routine has saved, and how far below the canonical frame address its
        // slot is: the caller's frame pointer is one of them and not the only one.
        let mut saved: Vec<(String, i64)> = Vec::new();
        for (address, instruction) in instructions
            .iter()
            .filter(|(address, _)| address >= start)
            .take_while(|(address, _)| address <= end)
        {
            // A label inside this routine and not the start of another: the first instruction of
            // the next routine shares its address with the end of this one's range.
            let starts_another = entries.iter().any(|entry| entry.start == *address);
            if address > start
                && address < end
                && !starts_another
                && labels.contains(address)
                && has_frame
            {
                // A jump lands inside the frame the routine built, whatever the `ret` of another
                // epilogue said the state was: the frame pointer still holds the frame and the
                // caller's frame pointer is still saved sixteen below it.
                framed = true;
                below = 16;
                saved.retain(|(name, _)| name != "rbp");
                saved.push(("rbp".to_string(), 16));
            }
            let expected = if framed {
                "rbp+16".to_string()
            } else {
                format!("rsp{below:+}")
            };
            // An entry with no rows says nothing and the CIE's default stands: the address is the
            // stack pointer's plus eight and no register is saved. A routine that moves the stack
            // without saying so is exactly what this walk is for.
            let row = rows.iter().rev().find(|(at, _, _)| at <= address);
            let (cfa, columns) = match row {
                Some((_, cfa, columns)) => (cfa.clone(), columns.clone()),
                None => ("rsp+8".to_string(), Vec::new()),
            };
            assert_eq!(
                cfa, expected,
                "the table describes the frame at {address:#x} as {cfa} and the machine stands at \
                 {expected} after `{instruction}`: {table}"
            );
            for (name, value) in &columns {
                let expected = if name == "ra" {
                    "c-8".to_string()
                } else {
                    match saved.iter().find(|(register, _)| register == name) {
                        Some((_, offset)) => format!("c-{offset}"),
                        None => "u".to_string(),
                    }
                };
                assert_eq!(
                    *value, expected,
                    "the table describes `{name}` at {address:#x} as {value} and the machine has \
                     it {expected} after `{instruction}`: {table}"
                );
            }
            checked += 1;
            // What the instruction does to the frame.
            let instruction = instruction.as_str();
            if instruction.starts_with("push") {
                below += 8;
                let register = instruction.trim_start_matches("push").trim();
                saved.push((register.trim_start_matches('%').to_string(), below));
            } else if instruction.starts_with("pop") {
                below -= 8;
                let register = instruction.trim_start_matches("pop").trim();
                saved.retain(|(name, _)| name != register.trim_start_matches('%'));
                if register == "%rbp" {
                    // The frame is gone with the pop: the address is the stack pointer's again.
                    framed = false;
                    below = 8;
                    saved.clear();
                }
            } else if let Some(rest) = instruction.strip_prefix("sub ") {
                if let Some(size) = rest
                    .split(',')
                    .next()
                    .and_then(|size| size.trim().strip_prefix('$'))
                {
                    below += size.parse::<i64>().unwrap_or(0);
                }
            } else if let Some(rest) = instruction.strip_prefix("add ") {
                if let Some(size) = rest
                    .split(',')
                    .next()
                    .and_then(|size| size.trim().strip_prefix('$'))
                {
                    below -= size.parse::<i64>().unwrap_or(0);
                }
            } else if instruction.starts_with("mov")
                && instruction.ends_with("%rbp")
                && instruction.contains("%rsp")
            {
                framed = true;
                has_frame = true;
            } else if instruction.starts_with("ret") {
                below = 8;
                framed = false;
                saved.clear();
            }
        }
    }
    assert!(
        checked > 100,
        "the walk covered the object's instructions and not a handful: {checked}"
    );
}

#[test]
fn a_debug_build_maps_an_address_back_to_the_line_it_was_written_on() {
    // Part 31 §31.2 puts debug information among the back end's units, and the claim is not that a
    // table exists: `readelf` prints rows for a program whether the lines are right or not. What is
    // required is the specific line at a specific address, decoded by the host's own reader from the
    // object the build left behind, and the release build carrying no such section at all.
    let directory = common::scratch();
    let program = directory.join("lines.yev");
    fs::write(
        &program,
        "fn twice(n: Int64) -> Int64 { return n * 2; }\nvar a = 1;\nprint(twice(a));\nprint(a + 1);\n",
    )
    .expect("the program is written");
    let debug = directory.join("lines-debug");
    let release = directory.join("lines-release");
    for (profile, binary) in [("debug", &debug), ("release", &release)] {
        let output = yev(&[
            "build",
            &program.to_string_lossy(),
            "-o",
            &binary.to_string_lossy(),
            "--profile",
            profile,
        ]);
        assert!(
            output.status.success(),
            "the {profile} build should succeed, stderr: {}",
            stderr(&output)
        );
    }
    let decoded = Command::new("readelf")
        .args([
            "--debug-dump=decodedline",
            &debug.with_extension("o").to_string_lossy(),
        ])
        .output()
        .expect("readelf runs");
    let table = String::from_utf8_lossy(&decoded.stdout).into_owned();
    // `readelf` prints the address of a row at the start of a section as a bare `0`, not `0x0`, so
    // the parser takes the address field as hex with or without the prefix and keeps every row whose
    // line number is a number. The row at address 0 is the one that matters most here, and a filter
    // for `0x` would drop exactly it.
    let rows: Vec<(&str, u64)> = table
        .lines()
        .filter(|line| line.contains("lines.yev"))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let _file = fields.next()?;
            let number = fields.next()?;
            let address = fields.next()?;
            number.parse::<u32>().ok()?;
            let value = u64::from_str_radix(address.trim_start_matches("0x"), 16).ok()?;
            Some((number, value))
        })
        .collect();
    let lines: Vec<&str> = rows.iter().map(|(number, _)| *number).collect();
    for wanted in ["2", "3"] {
        assert!(
            lines.contains(&wanted),
            "the table names line {wanted} of the program: {table}"
        );
    }
    // The address of line 2 comes before the address of line 3, and neither is the entry point: the
    // table maps the code the lines were written for, not one address for the whole function.
    let address_of = |wanted: &str| {
        rows.iter()
            .find(|(number, _)| *number == wanted)
            .map(|(_, address)| *address)
            .expect("the line is in the table")
    };
    assert!(
        address_of("2") < address_of("3"),
        "line 3 comes after line 2 in the code as it does in the source"
    );
    assert!(
        address_of("2") > 0,
        "line 2 has an address of its own rather than the start of the function"
    );
    // The table covers the program and nothing else: it starts at `yev_main`, so no runtime routine
    // is attributed to a line of the program, and it ends where the program's code ends.
    let symbols = Command::new("readelf")
        .args(["-s", &debug.with_extension("o").to_string_lossy()])
        .output()
        .expect("readelf runs");
    let symbols_listing = String::from_utf8_lossy(&symbols.stdout).into_owned();
    let main_address = symbols_listing
        .lines()
        .find(|line| line.trim_end().ends_with(" yev_main"))
        .and_then(|line| {
            let mut fields = line.split_whitespace();
            fields.next()?;
            let value = fields.next()?;
            u64::from_str_radix(value, 16).ok()
        })
        .expect("the object defines `yev_main`");
    // The table lives in the program's own code: it starts at or after the first function of the
    // module and before the runtime, whatever order the functions were emitted in.
    let first = rows
        .first()
        .map(|(_, address)| *address)
        .expect("the table has a first row");
    assert!(
        first <= main_address,
        "the table starts at the program's code, not after it: {first:#x} against `yev_main` at \
         {main_address:#x}"
    );
    // The sequence ends where the program's code ends and not at the end of all the code: the
    // runtime is its own section, so its routines are not attributed to the program's last line.
    // The sequence ends at the end of the program's own section, not at the end of all the code:
    // the runtime is `.text.yev_runtime`, so its routines are not lines of the program. The
    // comparison is against `.text`'s size, because an object's symbols are section-relative.
    // `-W` keeps each section on one line: without it `readelf` splits a section over two, and the
    // size lands on the next line.
    let sections = Command::new("readelf")
        .args(["-SW", &debug.with_extension("o").to_string_lossy()])
        .output()
        .expect("readelf runs");
    let listing = String::from_utf8_lossy(&sections.stdout).into_owned();
    let section_size = |name: &str| {
        listing
            .lines()
            .find(|line| line.contains(&format!(" {name} ")))
            .and_then(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let kind = fields.iter().position(|field| *field == "PROGBITS")?;
                u64::from_str_radix(fields.get(kind + 3)?, 16).ok()
            })
    };
    let text_size = section_size(".text").expect("the object has a `.text` section");
    let end = table
        .lines()
        .filter(|line| line.contains("lines.yev") && line.contains("0x") && line.contains(" - "))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            fields.next()?;
            fields.next()?;
            let address = fields.next()?;
            u64::from_str_radix(address.trim_start_matches("0x"), 16).ok()
        })
        .next()
        .expect("the table ends its sequence");
    assert_eq!(
        end, text_size,
        "the sequence ends where the program's code ends, at the size of `.text`: {end:#x} \
         against {text_size:#x}"
    );
    // And that comparison has to move when the fix is removed: with the runtime in `.text` the
    // sequence would end at the end of all the code, which is `.text` plus the runtime's own
    // section. This is the assertion that fails when the directive goes.
    let runtime_size = section_size(".text.yev_runtime").unwrap_or(0);
    assert!(
        end < text_size + runtime_size,
        "the sequence ends before the end of all the code in the object: {end:#x} against \
         {:#x} of code",
        text_size + runtime_size
    );
    // The program's own code carries lines, and the frame carries none: a function's frame belongs
    // to no line a person wrote, so the table has no row at the function's own address, and the
    // first row after it names the line the body is written on. `twice` takes a parameter, so the
    // copy of that parameter sits between the frame and the body and has no line either. A prologue
    // attributed to the body's opening line puts a row at the function's own address naming line 1,
    // which is what the assertion below refuses.
    let symbol_address = |wanted: &str| -> u64 {
        symbols_listing
            .lines()
            .find(|line| line.trim_end().ends_with(&format!(" {wanted}")))
            .and_then(|line| {
                let mut fields = line.split_whitespace();
                fields.next()?;
                u64::from_str_radix(fields.next()?, 16).ok()
            })
            .unwrap_or_else(|| panic!("the object defines `{wanted}`: {symbols_listing}"))
    };
    let twice_address = symbol_address("yev_twice");
    assert!(
        !rows.iter().any(|(_, address)| *address == twice_address),
        "the frame at {twice_address:#x} has no line, so no row names that address: {table}"
    );
    let first_after = rows
        .iter()
        .filter(|(_, address)| *address > twice_address)
        .min_by_key(|(_, address)| *address);
    assert_eq!(
        first_after.map(|(number, _)| *number),
        Some("1"),
        "the first row after the frame at {twice_address:#x} names line 1, where the body is \
         written: {table}"
    );
    assert!(
        listing.contains(".text.yev_runtime"),
        "the runtime is a section of its own in a debug build: {listing}"
    );
    let sections = Command::new("readelf")
        .args(["-S", &release.with_extension("o").to_string_lossy()])
        .output()
        .expect("readelf runs");
    let listing = String::from_utf8_lossy(&sections.stdout).into_owned();
    assert!(
        !listing.contains(".debug_line"),
        "the release build carries no line table, and the check is on the object: {listing}"
    );
}

/// Every program a test wrote is started through `common`, and nothing else is.
///
/// The refusal a raw spawn meets is `ETXTBSY`: the kernel will not `exec` a file another thread
/// still holds open for writing, and under parallel test threads that lands on whichever test loses
/// the race. `common` retries it; a site that spawns on its own does not, and it fails a green
/// commit at random. This reads the suite's own sources, so a new test that spawns a binary directly
/// is refused here rather than in CI.
///
/// Any `Command::new` whose argument is not a literal and not `env!` is refused, so the spelling a
/// new test happens to use does not matter: `&path`, `binary`, `built.clone()`, `name.as_path()` are
/// all the same thing to this check. A site that starts a program named by a variable is exempt only
/// if its own line carries the marker, and the marker is allowed once per file: the exemption names
/// a line a reader can look at, not a file and a variable name, so a second spawn in the same file
/// with the same variable is refused like any other.
#[test]
fn every_program_a_test_runs_goes_through_the_helper() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    // Built here so this guard's own source does not contain them: a guard that read itself would
    // report itself.
    let call = format!("Command::new{}", "(");
    let marker = ["// guard:", " a program", " a variable names"].concat();
    let mut offenders = Vec::new();
    let mut checked = 0usize;
    let mut entries: Vec<_> = std::fs::read_dir(&tests)
        .expect("the suite's sources are there")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if !path.extension().is_some_and(|extension| extension == "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source reads");
        checked += 1;
        let mut marked = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.starts_with("//") {
                continue;
            }
            let spawns = line.find(&call);
            if line.contains(&marker) {
                marked.push((number + 1, spawns.is_some()));
            }
            let Some(at) = spawns else {
                continue;
            };
            let rest = line[at + call.len()..].trim();
            // An argument on the next line is still an argument.
            let rest = if rest.is_empty() {
                text.lines().nth(number + 1).unwrap_or_default().trim()
            } else {
                rest
            };
            // The argument up to the `)` that closes the call, or, when the argument is a call of
            // its own, the name it is called on: `built.clone())` reads `built.clone`.
            let head = rest.split(')').next().unwrap_or(rest).trim();
            let argument = if head.contains('(') {
                head.split_whitespace()
                    .next()
                    .unwrap_or(head)
                    .trim_end_matches('(')
            } else {
                head
            };
            // A literal names another program entirely (`as`, `ld`, `readelf`, `objcopy`), and the
            // compiler's own binary comes from `env!`, not from a path a test wrote.
            if argument.starts_with('"') || argument.starts_with("env!(") {
                continue;
            }
            if line.contains(&marker) {
                continue;
            }
            offenders.push(format!(
                "{}:{}: starts `{argument}`: {line}",
                path.display(),
                number + 1
            ));
        }
        // The marker is for one site, and it has to sit on a line that spawns: a marker anywhere
        // else is a claim about a line that does not do the thing it is exempting.
        if marked.len() > 1 {
            offenders.push(format!(
                "{}: the marker is on {} lines, and it is one site per file: {:?}",
                path.display(),
                marked.len(),
                marked.iter().map(|(line, _)| *line).collect::<Vec<_>>()
            ));
        }
        if let Some((line, false)) = marked.first() {
            offenders.push(format!(
                "{}:{line}: the marker is on a line that starts no program",
                path.display()
            ));
        }
    }
    assert!(checked > 10, "the guard read the suite: {checked} sources");
    assert!(
        offenders.is_empty(),
        "a program a test wrote is started through `common::output` or `common::status`, which \
         retries a busy executable, and these do not:\n{}",
        offenders.join("\n")
    );
}

/// `--max-steps` is a parameter and the default is unchanged.
///
/// Two runs of the same program: the one that asks for five statements stops on `YEV4042` naming
/// five, and the one that asks for nothing finishes. The pair is the guard - a flag that was parsed
/// and then ignored would fail the first, and a default that had moved would fail the second.
#[test]
fn max_steps_is_a_parameter_and_the_default_is_the_default() {
    let directory = common::scratch();
    let program = directory.join("steps.yev");
    fs::write(
        &program,
        "var i = 0;\nwhile (i < 100) {\n  i = i + 1;\n}\nprint(i);\n",
    )
    .expect("the program is written");
    let path = program.to_string_lossy().into_owned();

    let stopped = yev(&["run", &path, "--max-steps", "5"]);
    assert!(!stopped.status.success(), "five statements is not enough");
    assert!(
        stderr(&stopped).contains("YEV4042") && stderr(&stopped).contains("5 statements"),
        "the stop names the budget that was asked for: {}",
        stderr(&stopped)
    );

    let finished = yev(&["run", &path]);
    assert!(
        finished.status.success(),
        "the default budget finishes this program: {}",
        stderr(&finished)
    );
    assert_eq!(stdout(&finished).trim(), "100");
}

#[test]
fn a_build_asked_for_another_target_is_refused_by_name() {
    // Part 25 §25.1 names eight platforms; this compiler carries a back end for one. A build
    // asked for another must say so rather than write a binary for the machine it is on, which
    // is a program that runs here and nowhere the caller asked for.
    let dir = std::env::temp_dir().join(format!("yev-target-name-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let source = dir.join("case.yev");
    std::fs::write(&source, "let x: Int64 = 1;\nprint(int_text(x));\n").expect("the case");
    // The name this test used was `aarch64-unknown-linux-gnu`, which this compiler now builds for;
    // the case it is about is a target it does not, so the name moved rather than the test.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source)
        .args(["--target", "aarch64-apple-darwin"])
        .output()
        .expect("the command runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the build is refused: {stderr}");
    assert!(
        stderr.contains("YEV6027"),
        "the refusal carries its own code: {stderr}"
    );
    assert!(
        stderr.contains("aarch64-apple-darwin"),
        "the refusal names the target that was asked for: {stderr}"
    );
    assert!(
        stderr.contains("x86_64-unknown-linux-gnu") && stderr.contains("aarch64-unknown-linux-gnu"),
        "the refusal names what this compiler builds: {stderr}"
    );
}

#[test]
fn a_build_asked_for_the_target_it_produces_builds() {
    let dir = std::env::temp_dir().join(format!("yev-target-same-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let source = dir.join("case.yev");
    std::fs::write(&source, "let x: Int64 = 1;\nprint(int_text(x));\n").expect("the case");
    let binary = dir.join("case.bin");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source)
        .args(["--target", "x86_64-unknown-linux-gnu"])
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the command runs");
    assert!(
        out.status.success(),
        "the target it produces is accepted: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&binary).expect("the build wrote its program");
    assert_eq!(
        u16::from_le_bytes([bytes[18], bytes[19]]),
        62,
        "the program says it is for x86-64, which is the target it was asked for"
    );
}

#[test]
fn every_instruction_address_resolves_to_the_line_and_function_it_came_from() {
    // A table that exists and is wrong passes a test that only asks whether the section is there.
    // This one asks every address: each instruction in `.text` has a row, the row's line is the
    // line the source wrote that instruction on, and no row lands inside a function it does not
    // belong to.
    let directory = common::scratch();
    let program = directory.join("every.yev");
    // Four lines, two functions and two calls: each function's body is one line, so a row that
    // names the wrong function is a row that names the wrong line.
    fs::write(
        &program,
        "fn plus_one(n: Int64) -> Int64 { return n + 1; }\nfn minus_one(n: Int64) -> Int64 { return n - 1; }\nprint(plus_one(1));\nprint(minus_one(1));\n",
    )
    .expect("the program is written");
    let binary = directory.join("every");
    let output = yev(&[
        "build",
        &program.to_string_lossy(),
        "-o",
        &binary.to_string_lossy(),
        "--profile",
        "debug",
    ]);
    assert!(
        output.status.success(),
        "the build should succeed: {}",
        stderr(&output)
    );
    let object = binary.with_extension("o");
    let decoded = Command::new("readelf")
        .args(["--debug-dump=decodedline", &object.to_string_lossy()])
        .output()
        .expect("readelf runs");
    let table = String::from_utf8_lossy(&decoded.stdout).into_owned();
    let rows: Vec<(u64, u32)> = table
        .lines()
        .filter(|line| line.contains("every.yev"))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            fields.next()?;
            let number = fields.next()?.parse::<u32>().ok()?;
            let address = fields.next()?;
            let value = u64::from_str_radix(address.trim_start_matches("0x"), 16).ok()?;
            Some((value, number))
        })
        .collect();
    assert!(!rows.is_empty(), "the table has rows: {table}");
    // The functions' ranges, from the object's own symbols: the emitter names a function's first
    // block `yev_<name>_b0`, and a function ends where the next one's first block begins.
    let listing = Command::new("readelf")
        .args(["-sW", &object.to_string_lossy()])
        .output()
        .expect("readelf runs");
    let symbols = String::from_utf8_lossy(&listing.stdout).into_owned();
    let mut starts: Vec<(String, u64)> = symbols
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let name = fields.last()?;
            let value = u64::from_str_radix(fields.get(1)?, 16).ok()?;
            (name.starts_with("yev_") && name.ends_with("_b0")).then(|| (name.to_string(), value))
        })
        .collect();
    starts.sort_by_key(|(_, value)| *value);
    let range = |function: &str| -> (u64, u64) {
        let wanted = format!("yev_{function}_b0");
        let at = starts
            .iter()
            .position(|(name, _)| *name == wanted)
            .unwrap_or_else(|| {
                panic!(
                    "the object has `{wanted}`: {:?}",
                    starts.iter().map(|(n, _)| n).collect::<Vec<_>>()
                )
            });
        let start = starts[at].1;
        let end = starts
            .get(at + 1)
            .map(|(_, value)| *value)
            .unwrap_or(u64::MAX);
        (start, end)
    };
    let plus = range("plus_one");
    let minus = range("minus_one");
    let mut checked = 0;
    for (address, line) in &rows {
        if *address >= plus.0 && *address < plus.1 {
            assert_eq!(*line, 1, "an address inside `plus_one` names the line its body is on: {address:#x} says {line}");
            checked += 1;
        }
        if *address >= minus.0 && *address < minus.1 {
            assert_eq!(*line, 2, "an address inside `minus_one` names the line its body is on: {address:#x} says {line}");
            checked += 1;
        }
    }
    assert!(
        checked > 4,
        "the walk covered the instructions of both functions, not a handful: {checked}"
    );
}

/// `yev build --target aarch64-unknown-linux-gnu` from a source file, with no test harness in the
/// way: the same route a person takes, and the binary it produces is for the machine it names.
#[test]
fn build_produces_an_aarch64_binary_from_a_source_file() {
    let directory = std::env::temp_dir().join(format!("yev-cli-arm64-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("a directory to build in");
    let source = directory.join("hello.yev");
    fs::write(&source, "print(7);\n").expect("the program is written");
    let binary = directory.join("hello");
    let output = yev(&[
        "build",
        &source.to_string_lossy(),
        "--target",
        "aarch64-unknown-linux-gnu",
        "-o",
        &binary.to_string_lossy(),
    ]);
    assert!(
        output.status.success(),
        "the build succeeds: {}",
        stderr(&output)
    );
    let bytes = fs::read(&binary).expect("the binary is written");
    assert_eq!(
        u16::from_le_bytes([bytes[18], bytes[19]]),
        183,
        "the program says it is for AArch64"
    );
    // The machine the build runs on cannot execute it, so the run is the runner's: it is asked for
    // by name and the test fails rather than skipping when there is none.
    let runner =
        std::env::var("YEV_QEMU_AARCH64").unwrap_or_else(|_| "/usr/bin/qemu-aarch64".to_string());
    let ran = Command::new(&runner) // guard: a program a variable names
        .arg(&binary)
        .output()
        .unwrap_or_else(|error| {
            panic!("this test runs an AArch64 program and needs {runner}: {error}")
        });
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        // The line end `print` writes after its values (part 16:55): the AArch64 back end did not
        // write one until it was given the whole instruction, so this assertion changed with the
        // language rather than to make a test pass.
        "7\n",
        "the program the command line built writes its number"
    );
    // And the flags that belong to the x86-64 debugger are refused by name rather than ignored.
    let refused = yev(&[
        "build",
        &source.to_string_lossy(),
        "--target",
        "aarch64-unknown-linux-gnu",
        "--profile",
        "debug",
        "-o",
        &binary.to_string_lossy(),
    ]);
    assert!(!refused.status.success(), "a debug build is refused");
    assert!(
        stderr(&refused).contains("does not write a line table"),
        "the refusal says what is missing: {}",
        stderr(&refused)
    );
    let _ = fs::remove_dir_all(&directory);
}
