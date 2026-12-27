//! `float_parse`'s boundaries, held byte for byte on the interpreter.
//!
//! The rule is part 20 §20.2: an optional sign, digits with an optional point, an optional exponent,
//! and `none` for anything else - every spelling of infinity and NaN included - and for a decimal
//! whose nearest `Float64` leaves the finite range. A `Float64` holds finite values only (part 07
//! YEV-TYPE-20), and the fault that rule names belongs to a computation, not to a conversion that
//! cannot answer.
//!
//! The table holds the ends of the type and the shapes a lexer meets, and the same table is run
//! against the compiled path once the back end emits the runtime's own parse, so the two paths are
//! compared on the entries that decide the rule rather than on the easy ones.

use std::process::Command;

/// What the program prints when the parse answers nothing: a sentinel no entry in the table answers,
/// because this build has no `is_some` to ask with and `??` is the way an optional is read.
const ABSENT: &str = "-1.0";

/// Each entry is the text given to `float_parse` and the line the program prints for it: the value
/// as `float_text` writes it, or the sentinel when the parse answers nothing.
const TABLE: [(&str, &str); 30] = [
    // The ends of the type: the largest value answers, the next decimal past it does not, and the
    // smallest subnormal answers from both sides of the digit string that names it.
    ("1.7976931348623157e308", "1.7976931348623157e308"),
    ("1.7976931348623159e308", ABSENT),
    ("5e-324", "5e-324"),
    ("4.9e-324", "5e-324"),
    ("1e400", ABSENT),
    ("-1e400", ABSENT),
    ("1e309", ABSENT),
    // Spellings that are not decimals, and shapes that are almost one.
    ("inf", ABSENT),
    ("infinity", ABSENT),
    ("-inf", ABSENT),
    ("nan", ABSENT),
    ("NaN", ABSENT),
    (" 1.5", ABSENT),
    ("1.5 ", ABSENT),
    ("0x10", ABSENT),
    ("", ABSENT),
    ("+", ABSENT),
    ("-", ABSENT),
    (".", ABSENT),
    ("1e", ABSENT),
    ("1e+", ABSENT),
    ("1e-", ABSENT),
    ("1.5.5", ABSENT),
    ("1_000", ABSENT),
    // Decimals that are numbers, and the ones whose nearest float is not the digits written.
    ("0", "0.0"),
    ("-2.5", "-2.5"),
    ("1e300", "1e300"),
    ("9007199254740993", "9007199254740992.0"),
    ("0.1", "0.1"),
    ("1.79769313486231570e308", "1.7976931348623157e308"),
];

/// The program that asks each entry and prints its answer as one line.
fn program() -> String {
    let mut text = String::new();
    for (given, _) in TABLE {
        text.push_str(&format!(
            "let answer: ?Float64 = float_parse(\"{given}\");\n\
             let value: Float64 = answer ?? -1.0;\n\
             print(float_text(value));\n"
        ));
    }
    text
}

#[test]
fn the_interpreter_answers_the_boundaries_of_the_parse() {
    let directory = std::env::temp_dir().join("yev-float-parse");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("parse.yev");
    std::fs::write(&path, program()).expect("the program is written");
    let ran = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(&path)
        .output()
        .expect("the compiler runs");
    let printed = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(
        ran.status.success(),
        "the program runs: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), TABLE.len(), "one line an entry: {printed}");
    let mut wrong: Vec<String> = Vec::new();
    for ((given, expected), answered) in TABLE.iter().zip(&lines) {
        if answered != expected {
            wrong.push(format!(
                "float_parse({given:?}) answered {answered:?} and the rule says {expected:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        TABLE.len(),
        wrong.join("\n")
    );
    let _ = std::fs::remove_dir_all(&directory);
}
