//! `float_parse`'s boundaries, held byte for byte on the interpreter and on the compiled path.
//!
//! The rule is part 20 §20.2, YEV-STD-16: an optional sign, digits with an optional point, an
//! optional exponent, and `none` for anything else - every spelling of infinity and NaN included -
//! and for a decimal whose nearest `Float64` leaves the finite range. A `Float64` holds finite
//! values only (part 07 YEV-TYPE-20), and the fault that rule names belongs to a computation, not to
//! a conversion that cannot answer.
//!
//! The table holds the ends of the type and the shapes a lexer meets, and one program is run twice:
//! once through `yev run` and once built and run, so the two paths are compared on the entries that
//! decide the rule rather than on the easy ones.
//!
//! What the table can and cannot distinguish: this build has no `is_some` to ask an optional with,
//! so a program reads one with `??` and a fallback. One fallback cannot tell `none` from a value
//! that happens to equal it, so each entry reads the optional twice with two different fallbacks.
//! A `none` prints both fallbacks, in order, which no single value can print - a parse that answered
//! either fallback would print it twice - so the pair is the tag, observed through the language. The
//! one thing it does not prove is that a value answering exactly `-1.0` or `-2.0` is not `none`:
//! that would print `-1.0` then `-1.0`, which is the pair a present `-1.0` prints, so an entry whose
//! answer is one of the fallbacks cannot be told from a `none` by this table. No entry here answers
//! either fallback, and the table would fail on any parse that answered one of them for a `none`.

mod common;

use std::process::Command;

/// The two fallbacks an absent answer prints, in this order: no entry in the table answers either.
const ABSENT: &str = "absent";
const ABSENT_FIRST: &str = "-1.0";
const ABSENT_SECOND: &str = "-2.0";

/// Each entry is the text given to `float_parse` and the line the program prints for it: the value
/// as `float_text` writes it, twice, or the two fallbacks in order when the parse answers nothing.
const TABLE: [(&str, &str); 31] = [
    // The ends of the type: the largest value answers, the next decimal past it does not, and the
    // smallest subnormal answers from both sides of the digit string that names it.
    ("1.7976931348623157e308", "1.7976931348623157e308"),
    ("1.7976931348623159e308", "absent"),
    ("5e-324", "5e-324"),
    ("4.9e-324", "5e-324"),
    ("1e400", "absent"),
    ("-1e400", "absent"),
    ("1e309", "absent"),
    // Spellings that are not decimals, and shapes that are almost one.
    ("inf", "absent"),
    ("infinity", "absent"),
    ("-inf", "absent"),
    ("nan", "absent"),
    ("NaN", "absent"),
    (" 1.5", "absent"),
    ("1.5 ", "absent"),
    ("0x10", "absent"),
    ("", "absent"),
    ("+", "absent"),
    ("-", "absent"),
    (".", "absent"),
    ("1e", "absent"),
    ("1e+", "absent"),
    ("1e-", "absent"),
    ("1.5.5", "absent"),
    ("1_000", "absent"),
    // Decimals that are numbers, and the ones whose nearest float is not the digits written. A point
    // with a digit on one side only is a decimal here: `.5` and `5.` are, because this is a
    // conversion of arbitrary text and the lexer's own rule for a source file is the stricter one.
    ("0", "0.0"),
    ("-2.5", "-2.5"),
    (".5", "0.5"),
    ("5.", "5.0"),
    ("9007199254740993", "9007199254740992.0"),
    ("0.1", "0.1"),
    ("1.79769313486231570e308", "1.7976931348623157e308"),
];

/// The program that asks each entry and prints its answer as two lines.
fn program() -> String {
    let mut text = String::new();
    for (given, _) in TABLE {
        text.push_str(&format!(
            "let answer: ?Float64 = float_parse(\"{given}\");\n\
             let first: Float64 = answer ?? {ABSENT_FIRST};\n\
             let second: Float64 = answer ?? {ABSENT_SECOND};\n\
             print(float_text(first));\n\
             print(float_text(second));\n"
        ));
    }
    text
}

/// The lines the table says the program prints, two for each entry.
fn expected() -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for (_, answer) in TABLE {
        if answer == ABSENT {
            lines.push(ABSENT_FIRST.to_string());
            lines.push(ABSENT_SECOND.to_string());
        } else {
            lines.push((*answer).to_string());
            lines.push((*answer).to_string());
        }
    }
    lines
}

/// What the program printed, as lines, or why it did not run.
fn printed(output: std::process::Output) -> Vec<String> {
    assert!(
        output.status.success(),
        "the program runs: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.to_string())
        .collect()
}

/// Compare the lines a path printed with the table, naming every entry that disagrees.
fn holds(lines: &[String], path: &str) {
    let expected = expected();
    assert_eq!(
        lines.len(),
        expected.len(),
        "{path}: one pair of lines an entry, and it printed {} lines",
        lines.len()
    );
    let mut wrong: Vec<String> = Vec::new();
    for (index, (given, answer)) in TABLE.iter().enumerate() {
        let answered = &lines[index * 2..index * 2 + 2];
        if answered != [expected[index * 2].clone(), expected[index * 2 + 1].clone()] {
            wrong.push(format!(
                "{path}: float_parse({given:?}) printed {answered:?} and the rule says {:?}",
                &expected[index * 2..index * 2 + 2]
            ));
        }
        let _ = answer;
    }
    assert!(
        wrong.is_empty(),
        "{} of {} entries disagree:\n{}",
        wrong.len(),
        TABLE.len(),
        wrong.join("\n")
    );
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
    holds(&printed(ran), "the interpreter");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_compiled_path_answers_the_boundaries_of_the_parse() {
    let directory = std::env::temp_dir().join("yev-float-parse-compiled");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("parse.yev");
    let binary = directory.join("parse");
    std::fs::write(&path, program()).expect("the program is written");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the program builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ran = common::output(&binary, None).expect("the program runs");
    holds(&printed(ran), "the compiled path");
    let _ = std::fs::remove_dir_all(&directory);
}
