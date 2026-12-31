//! One source, two paths, one answer: every corpus program this target builds is run both ways -
//! through the interpreter and through the binary this repository's own assembler and linker write
//! for AArch64 - and the output and the status have to be the same.
//!
//! The other tests hold the emitted instructions to what the manual says they do. This one holds
//! the two paths to each other, which is the property the stage needs and cannot fake: a wrong
//! answer that both paths share is invisible here, and an answer only one path gives is caught.
//!
//! `yev run` stays interpretive (part 22:13, and the split recorded in
//! `docs/spec/OPEN-QUESTIONS.md`), so this is the correspondence that has to be measured rather
//! than a target flag on the command.

use std::process::Command;

use yev::target::Machine;

#[path = "common/mod.rs"]
mod common;

/// Where a runner for this target can be. The environment names one when the machine has it
/// somewhere unusual; otherwise the two places a Debian install puts it.
fn runner() -> String {
    if let Ok(named) = std::env::var("YEV_QEMU_AARCH64") {
        return named;
    }
    for candidate in ["/usr/bin/qemu-aarch64", "/usr/bin/qemu-aarch64-static"] {
        if std::path::Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    panic!(
        "this test runs an AArch64 program and needs a runner for one: set YEV_QEMU_AARCH64, or \
         install qemu-aarch64. It fails rather than skipping, because a chain nobody ran is a \
         chain nobody checked."
    );
}

fn scratch() -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!(
        "yev-correspondence-{}-{number}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory to run in");
    directory
}

/// Assemble, link, write and run a program's emitted text, answering its status, its output and
/// what it said.
fn run_emitted(
    text: &str,
    name: &str,
    directory: &std::path::Path,
) -> (Option<i32>, String, String, bool) {
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let path = directory.join(format!("program-{name}"));
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    // Through the shared helper, which bounds the run: a program this back end should have refused
    // but did not runs forever, and a test that waits for it waits for the suite. A run the helper
    // had to kill has no exit code, and that is the named outcome the caller counts - neither a
    // difference nor a pass.
    let mut command = Command::new(runner()); // guard: a program a variable names
    command.arg(&path).current_dir(directory);
    let output = common::output_within(&mut command);
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        output.status.code().is_none(),
    )
}

/// Every corpus program the target builds answers what the interpreter answers, and the counts of
/// what each path refuses are pinned here so a floor cannot pass for a set: a case that moves from
/// "the back end refuses it" to "it builds" changes a number in this test, and so does one that
/// moves the other way.
#[test]
fn every_corpus_program_the_target_builds_answers_what_the_interpreter_answers() {
    let mut refused_by_checker = 0usize;
    let mut refused_by_lowering = 0usize;
    let mut refused_by_the_arm: Vec<String> = Vec::new();
    let mut compared = 0usize;
    let mut differ: Vec<String> = Vec::new();
    let mut did_not_finish: Vec<String> = Vec::new();
    let mut not_a_program = 0usize;
    let mut total = 0usize;
    // A range lets the corpus be measured in pieces when one run does not finish inside the
    // tool's budget: `YEV_CORRESPONDENCE_RANGE=0,140`. The counts are printed either way, and the
    // pins below are only checked when the whole corpus was walked, because a range cannot check
    // a total it did not see.
    let cases = common::corpus();
    let whole = std::env::var("YEV_CORRESPONDENCE_RANGE").is_err();
    let (first, last) = match std::env::var("YEV_CORRESPONDENCE_RANGE") {
        Ok(range) => {
            let (first, last) = range.split_once(',').expect("a range is `first,last`");
            (
                first.parse::<usize>().expect("a number"),
                last.parse::<usize>().expect("a number"),
            )
        }
        Err(_) => (0, cases.len()),
    };
    for case in cases.iter().take(last).skip(first) {
        total += 1;
        let text = match std::fs::read_to_string(case) {
            Ok(text) => text,
            // The `.notutf8` file is one of the reader's answers, and not a program.
            Err(_) => {
                not_a_program += 1;
                continue;
            }
        };
        let name = case
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "case".to_string());
        let source = yev::Source::new(format!("{name}.yev"), &text);
        let compiled = match yev::compile(&source) {
            Ok(compiled) => compiled,
            Err(_) => {
                refused_by_checker += 1;
                continue;
            }
        };
        let module = match yev::lower_optimised(&compiled) {
            Ok(module) => module,
            Err(_) => {
                refused_by_lowering += 1;
                continue;
            }
        };
        let emitted = match yev::native_arm64::assembly(&module) {
            Ok(text) => text,
            Err(_) => {
                refused_by_the_arm.push(name);
                continue;
            }
        };
        let directory = scratch();
        let interpreted = {
            let mut output = Vec::new();
            let result = yev::run_in(&source, &directory, &mut output);
            (
                result.as_ref().err().map(|_| 1).or(Some(0)),
                String::from_utf8(output).expect("the interpreter writes text"),
            )
        };
        let (status, written, said, timed_out) = run_emitted(&emitted, &name, &directory);
        let _ = std::fs::remove_dir_all(&directory);
        if timed_out {
            did_not_finish.push(name);
            continue;
        }
        compared += 1;
        let interpreter_stopped = interpreted.0 != Some(0);
        let emitted_stopped = status != Some(0);
        if interpreter_stopped != emitted_stopped || interpreted.1 != written {
            differ.push(format!(
                "{name}: interpreter {:?} {interpreted:?}, target {status:?} {written:?} {said:?}",
                interpreted.0
            ));
        }
    }
    let refused_by_the_arm = refused_by_the_arm.len();
    eprintln!(
        "COUNTS total={total} checker={refused_by_checker} lowering={refused_by_lowering} \
         arm={refused_by_the_arm} compared={compared} not_a_program={not_a_program} \
         did_not_finish={} differ={}",
        did_not_finish.len(),
        differ.len()
    );
    assert!(
        did_not_finish.is_empty(),
        "{} program(s) the target built did not finish in five seconds: {}",
        did_not_finish.len(),
        did_not_finish.join(", ")
    );
    if !whole {
        assert!(differ.is_empty(), "{}", differ.join("\n"));
        return;
    }
    assert_eq!(
        (
            total,
            refused_by_checker
                + refused_by_lowering
                + refused_by_the_arm
                + compared
                + not_a_program
        ),
        (551, 551),
        "every case in the corpus is counted once: refused by the checker, refused by the \
         lowering, refused by the arm, compared, or not a program at all"
    );
    assert!(
        differ.is_empty(),
        "{} of {compared} programs the target builds answer something other than the \
         interpreter:\n{}",
        differ.len(),
        differ.join("\n")
    );
    assert!(
        differ.is_empty(),
        "{} of {compared} programs the target builds answer something other than the \
         interpreter:\n{}",
        differ.len(),
        differ.join("\n")
    );
    assert_eq!(
        (compared, refused_by_the_arm),
        (58, 85),
        "the number of programs this test compares moved, and so did the number the arm refuses"
    );
}
