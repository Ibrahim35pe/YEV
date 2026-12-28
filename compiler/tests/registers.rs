//! The register allocator, held to the two things it can get wrong.
//!
//! The allocator keeps a value in `%r11` between its definition and its one use instead of in its
//! frame slot (part 16 §16.3). Two things can go wrong and only two: a value it keeps in the
//! register is read from the slot anyway, which reads a slot nothing wrote, or the register is
//! clobbered between the definition and the use, which reads whatever the clobbering instruction
//! left there. The first is held here by the shape of the emitted code and by the whole corpus
//! answering what the interpreter answers; the second by the rule that nothing but a constant, a
//! copy, a `not` and a binary operation may stand between the two, and by the corpus run through
//! both profiles, because the debug profile does not run the passes that would otherwise have moved
//! the code around.

use std::path::{Path, PathBuf};
use std::process::Command;

use yev::source::Source;

#[path = "common/mod.rs"]
mod common;

/// The part of the assembly that is the program: everything before the runtime's first routine.
fn program_part(assembly: &str) -> &str {
    match assembly.find("\nyev_write:") {
        Some(at) => &assembly[..at],
        None => assembly,
    }
}

/// The assembly a case emits, or why the emitter refused it.
fn assembly_of(text: &str, name: &str) -> Option<String> {
    let source = Source::new(name, text);
    let compiled = yev::compile(&source).ok()?;
    let module = yev::lower_optimised(&compiled).ok()?;
    yev::native::assembly(&module).ok()
}

#[test]
fn a_constant_kept_in_a_register_is_written_once_and_read_from_there() {
    let assembly = assembly_of("print(5);\n", "five.yev").expect("the emitter accepts it");
    let program = program_part(&assembly);
    assert!(
        program.contains("mov $5, %r11"),
        "the constant is written straight into the register the allocator keeps it in, not through \
         `%rax` and its slot: {program}"
    );
    // From the instruction after the frame-word write, not from the top of the function: every
    // function's prologue stores the identity it runs in, which is a `mov %rax, ` to a slot and not
    // this constant's. The clause is about the constant, so it is read from where the constant is
    // written onwards, and the frame word is out of its scope by construction rather than by name.
    let after_the_constant = program
        .split_once("mov $5, %r11")
        .map(|(_, rest)| rest)
        .expect("the constant is written once");
    assert!(
        !after_the_constant.contains("mov %rax, "),
        "and nothing writes it to a slot on the way: {program}"
    );
}

/// Build a program the way a user does, through the compiler, and run it: what it wrote, and the
/// assembly the build left beside the binary.
fn build_and_run(program: &str, name: &str, profile: &str) -> (String, String) {
    let directory = std::env::temp_dir().join(format!("yev-registers-{profile}-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory of its own is creatable");
    let source_path = directory.join(name);
    std::fs::write(&source_path, program).expect("the program is written");
    let binary = directory.join("program");
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .args([
            "build",
            &source_path.to_string_lossy(),
            "-o",
            &binary.to_string_lossy(),
            "--profile",
            profile,
        ])
        .output()
        .expect("the compiler runs");
    assert!(
        output.status.success(),
        "{name}: the {profile} build should succeed, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let assembly = std::fs::read_to_string(binary.with_extension("s")).unwrap_or_default();
    let ran = common::output(&binary, Some(&std::env::temp_dir())).expect("the program runs");
    let _ = std::fs::remove_dir_all(&directory);
    (String::from_utf8_lossy(&ran.stdout).into_owned(), assembly)
}

#[test]
fn a_constant_whose_use_follows_a_call_keeps_its_slot() {
    // `%r11` is caller-saved and the runtime's own routines use it, so a value read after a call
    // cannot live there. The call has to be one the optimiser cannot inline away and the constant
    // one it cannot fold into the call, or the rule is never consulted: `f(1)` is a call with a
    // parameter, `a + 2` is read after it, and the debug profile emits the call before the
    // constant. The answer is the test's teeth: with the between-check disabled the debug build
    // answers a number that is not `42`, because the register holds whatever the call left in it.
    // The value is not written down here on purpose - it is a leftover, and it moved between two
    // trees that differed only in the lowering's frame.
    let program =
        "fn f(n: Int64) -> Int64 { return n; }\nlet a = 40;\nprint(f(1));\nprint(a + 2);\n";
    for profile in ["debug", "release"] {
        let (stdout, _) = build_and_run(program, "after_a_call.yev", profile);
        assert_eq!(
            stdout, "1\n42\n",
            "{profile}: the constant read after a call keeps its slot, so the sum is 42"
        );
    }
}

/// Every case the allocator changed, built and run through both profiles, must answer what the
/// interpreter answers. The allocator writes code in both profiles and the debug profile skips the
/// passes that would have shaken a defect loose, so the release run of the corpus is not enough.
#[test]
fn every_case_the_allocator_changed_answers_the_same_in_both_profiles() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|other| other.to_str()) == Some("yev"))
        .collect();
    cases.sort();
    let yev = env!("CARGO_BIN_EXE_yev");
    let mut changed = 0usize;
    for path in cases {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).expect("a case is readable");
        let Some(assembly) = assembly_of(&text, &name) else {
            continue;
        };
        if !program_part(&assembly).contains("%r11") {
            continue;
        }
        changed += 1;
        let source = Source::new(&name, &text);
        let run_directory = std::env::temp_dir().join(format!("yev-registers-interpreted-{name}"));
        let _ = std::fs::remove_dir_all(&run_directory);
        std::fs::create_dir_all(&run_directory).expect("a directory of its own is creatable");
        let mut expected = Vec::new();
        let stopped = yev::run_in(&source, &run_directory, &mut expected)
            .err()
            .map(|diagnostic| diagnostic.code)
            .unwrap_or_default();
        let _ = std::fs::remove_dir_all(&run_directory);
        for profile in ["debug", "release"] {
            let built = std::env::temp_dir().join(format!("yev-registers-{profile}-{name}"));
            // `yev` is the compiler itself, from `env!`, not a program this test built.
            let output = Command::new(yev) // guard: a program a variable names
                .args([
                    "build",
                    &path.to_string_lossy(),
                    "-o",
                    &built.to_string_lossy(),
                    "--profile",
                    profile,
                ])
                .output()
                .expect("the compiler runs");
            assert!(
                output.status.success(),
                "{name}: the {profile} build should succeed, stderr: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let ran =
                common::output(&built, Some(&std::env::temp_dir())).expect("the program runs");
            assert_eq!(
                String::from_utf8_lossy(&ran.stdout),
                String::from_utf8_lossy(&expected),
                "{name}: the {profile} build of a case the allocator changed writes what the \
                 interpreter writes"
            );
            let Some(code) = ran.status.code() else {
                panic!("{name}: the {profile} build was killed by a signal and answered nothing");
            };
            assert_eq!(
                code,
                i32::from(!stopped.is_empty()),
                "{name}: the {profile} build stops where the interpreter stops"
            );
            if !stopped.is_empty() {
                let words = String::from_utf8_lossy(&ran.stderr).into_owned();
                assert!(
                    words.contains(&format!("error[{stopped}]")),
                    "{name}: the {profile} build stops with `error[{stopped}]`, and it said: \
                     {words}"
                );
            }
            let _ = std::fs::remove_dir_all(&built);
        }
    }
    assert!(
        changed > 0,
        "the allocator changed no case at all, so this test guards nothing"
    );
}
