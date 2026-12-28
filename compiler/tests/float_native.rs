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

/// What `print` answers for a value: the host's shortest round-trip text, `-0.0` as `0`.
fn anchor(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        value.to_string()
    }
}

/// The program that prints every value, one per line.
fn program(values: &[f64]) -> String {
    let mut text = String::new();
    for value in values {
        text.push_str(&format!("print({value:?});\n"));
    }
    text
}

/// The values the gate and the sweep use: the ends of the type, the powers of ten, both zeros, the
/// whole-number boundaries, and a seeded sweep of bit patterns.
fn values(count: usize, seed: u64) -> Vec<f64> {
    let mut values = vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        -2.5,
        0.1 + 0.2,
        1.0 / 3.0,
        1e-7,
        1e-323,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        9007199254740992.0,
        9007199254740993.0,
        4503599627370495.5,
        123456789012345678.0,
        // A binade bottom, where the lower midpoint is half a step closer: the widening is what
        // decides this value's text, so a formatter that drops it answers differently here.
        f64::from_bits(18014398509481984),
        f64::from_bits(22517998136852480),
    ];
    for power in -320..=308 {
        if let Ok(value) = format!("1e{power}").parse::<f64>() {
            values.push(value);
        }
    }
    for number in [-1000i64, -1, 1, 1000, 1 << 40, -(1 << 40)] {
        values.push(number as f64);
    }
    let mut state = seed;
    while values.len() < count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = f64::from_bits(state);
        if value.is_finite() {
            values.push(value);
        }
    }
    values
}

/// What the interpreter answers for a program.
fn interpreted(source: &Source) -> String {
    let directory = std::env::temp_dir().join("yev-float-native-interpreted");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory of its own is creatable");
    let mut output = Vec::new();
    yev::run_in(source, &directory, &mut output).expect("the program runs to its end");
    let _ = std::fs::remove_dir_all(&directory);
    String::from_utf8(output).expect("the program writes text")
}

/// What the compiled program answers.
fn compiled(source: &Source) -> String {
    let directory = std::env::temp_dir().join("yev-float-native-compiled");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory of its own is creatable");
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
    let values = values(count, seed);
    let source = Source::new("float_text.yev", program(&values));
    let ours = compiled(&source);
    let theirs = interpreted(&source);
    let lines: Vec<&str> = ours.lines().collect();
    assert_eq!(lines.len(), values.len(), "one line for each value");
    for (value, line) in values.iter().zip(lines.iter()) {
        assert_eq!(
            *line,
            anchor(*value),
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

/// How many patterns the long sweep uses: two hundred thousand, or the count named in
/// `YEV_SWEEP_PATTERNS` when the environment sets one. The default is the sweep, which is what the
/// local per-increment run uses; the variable is how the continuous integration job runs a bounded
/// share of it, because the full one costs about two minutes in a debug build and the job runs on
/// every push (part 16 §16.5).
fn sweep_patterns() -> usize {
    std::env::var("YEV_SWEEP_PATTERNS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(200_000)
}

#[test]
#[ignore = "the long sweep: run once per increment with --ignored"]
fn two_hundred_thousand_patterns_are_written_as_the_host_writes_them() {
    agrees(sweep_patterns(), 0x9e37_79b9_7f4a_7c15);
}
