//! End-to-end tests of the `yev` command line interface.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
    let directory = std::env::temp_dir().join("yev-build-cli");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("a directory");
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
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "42\n");
    fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn build_refuses_a_construct_the_back_end_cannot_emit() {
    let directory = std::env::temp_dir().join("yev-build-refusal");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("a directory");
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
    let directory = std::env::temp_dir().join("yev-profile-test");
    fs::create_dir_all(&directory).expect("the test directory is writable");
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
        let ran = Command::new(binary).output().expect("the program runs");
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
    let directory = std::env::temp_dir().join("yev-object-test");
    fs::create_dir_all(&directory).expect("the test directory is writable");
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
    let ran = Command::new(&linked)
        .output()
        .expect("the linked program runs");
    assert_eq!(
        stdout(&ran),
        "42\n",
        "the program the object makes answers what the source says"
    );
}

#[test]
fn a_debug_build_maps_an_address_back_to_the_line_it_was_written_on() {
    // Part 31 §31.2 puts debug information among the back end's units, and the claim is not that a
    // table exists: `readelf` prints rows for a program whether the lines are right or not. What is
    // required is the specific line at a specific address, decoded by the host's own reader from the
    // object the build left behind, and the release build carrying no such section at all.
    let directory = std::env::temp_dir().join("yev-lines-test");
    fs::create_dir_all(&directory).expect("the test directory is writable");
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
    // The program's own code carries lines: a function that opens with a parameter copy still has
    // its prologue attributed to the line the body opens on. `twice` takes a parameter, so the first
    // instruction of its entry block is the copy of that parameter, which carries no line of its
    // own. The row at the function's own address must name line 1, where the body is written: that
    // is the row the emitter's choice of the first line the body carries puts there, and a table
    // that named line 0 at that address prints no row at all, so this fails when the choice is
    // reverted.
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
    let at_twice = rows
        .iter()
        .find(|(_, address)| *address == twice_address)
        .map(|(number, _)| *number);
    assert_eq!(
        at_twice,
        Some("1"),
        "the function that opens with a parameter copy carries the line its body is written on at \
         its own address {twice_address:#x}, not no row and not line 0: {table}"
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
