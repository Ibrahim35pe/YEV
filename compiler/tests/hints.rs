//! The optimisation hints, held to their promise: a hint does not change what a program
//! does (part 08 §8.4).
//!
//! A hint is a promise about cost, not about meaning, so the only honest test of one is
//! that the same program with the hint and without it produces the same output. That is
//! what this file checks, for each hint the language names.

use yev::{run, source::Source};

/// Run a program and answer everything it printed.
fn output_of(text: &str) -> String {
    let source = Source::new("hints.yev", text);
    let mut output = Vec::new();
    run(&source, &mut output).expect("the program runs");
    String::from_utf8(output).expect("program output is UTF-8")
}

/// The body of the program, written once so that the two runs differ only in the hints.
const BODY: &str = r#"
fn double(value: Int64) -> Int64 { return value * 2; }
fn count(value: Int64, left: Int64) -> Int64 {
    guard left > 0 else {
        return value;
    }
    return count(value + 1, left - 1);
}
print(double(4));
print(count(0, 3));
"#;

#[test]
fn every_hint_leaves_the_output_alone() {
    let without = output_of(BODY);
    for hint in ["inline", "noinline", "tailrec"] {
        let hinted = BODY.replace("fn double", &format!("{hint} fn double"));
        assert_eq!(
            output_of(&hinted),
            without,
            "`{hint}` changed what the program printed"
        );
    }
    assert_eq!(without, "8\n3\n");
}
