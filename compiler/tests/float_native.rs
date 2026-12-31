//! The back end's float text, held to the answers the interpreter has always given.
//!
//! Two comparisons, and they are not equal in weight. The anchor is the host's own shortest
//! round-trip text (`f64::to_string`, with `-0.0` written as `0`): a mistake would have to fool
//! YEV's algorithm and the host's at once to pass. The second comparison is the two paths against
//! each other, which catches a back end that has drifted from the interpreter but cannot catch a
//! mistake the two share, so it is the weaker of the two and is kept only because a drift between
//! the paths is the defect this project keeps meeting.
//!
//! The gate runs a few thousand patterns. The long sweep is `#[ignore]`d and run once per
//! increment, because assembling and linking is slow and the property does not change between
//! increments (part 16 §16.5).

use std::process::Command;

use yev::source::Source;

#[path = "common/mod.rs"]
mod common;

/// What the interpreter answers for a program.
fn interpreted(source: &Source) -> String {
    let directory = common::scratch();
    let mut output = Vec::new();
    yev::run_in(source, &directory, &mut output).expect("the program runs to its end");
    let _ = std::fs::remove_dir_all(&directory);
    String::from_utf8(output).expect("the program writes text")
}

/// What the compiled program answers.
fn compiled(source: &Source) -> String {
    let directory = common::scratch();
    let compiled = yev::compile(source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the back end emits it");
    let assembly_path = directory.join("program.s");
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&assembly_path, assembly).expect("the assembly is written");
    for (program, arguments) in [
        (
            "as",
            vec![
                "-o".to_string(),
                object_path.display().to_string(),
                assembly_path.display().to_string(),
            ],
        ),
        (
            "ld",
            vec![
                "-o".to_string(),
                binary_path.display().to_string(),
                object_path.display().to_string(),
            ],
        ),
    ] {
        // The host tools this walks are `as` and `ld`, named by the array above rather than by a
        // path a test wrote, so they are not a program this suite built.
        let finished = Command::new(program) // guard: a program a variable names
            .args(&arguments)
            .output()
            .expect("the host toolchain runs");
        assert!(
            finished.status.success(),
            "{program} refused the program: {}",
            String::from_utf8_lossy(&finished.stderr)
        );
    }
    let finished = common::output(&binary_path, None).expect("the program runs");
    let _ = std::fs::remove_dir_all(&directory);
    assert!(finished.status.success(), "the program ran to its end");
    String::from_utf8(finished.stdout).expect("the program writes text")
}

/// The whole check: the back end's text is the anchor's, and the two paths agree.
fn agrees(count: usize, seed: u64) {
    let values = common::values(count, seed);
    let source = Source::new("float_text.yev", common::program(&values));
    let ours = compiled(&source);
    let theirs = interpreted(&source);
    let lines: Vec<&str> = ours.lines().collect();
    assert_eq!(lines.len(), values.len(), "one line for each value");
    for (value, line) in values.iter().zip(lines.iter()) {
        assert_eq!(
            *line,
            common::anchor(*value),
            "the back end writes {value:?} ({:#018x}) as {line}",
            value.to_bits()
        );
    }
    assert_eq!(ours, theirs, "the two paths answer the same text");
}

#[test]
fn a_few_thousand_patterns_are_written_as_the_host_writes_them() {
    agrees(2_000, 0x2545_f491_4f6c_dd1d);
}

#[test]
#[ignore = "the long sweep: run once per increment with --ignored"]
fn two_hundred_thousand_patterns_are_written_as_the_host_writes_them() {
    agrees(common::sweep_patterns(), 0x9e37_79b9_7f4a_7c15);
}
