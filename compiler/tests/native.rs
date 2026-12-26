//! The native back end, held to the phase's own sentence: every conformance case it compiles answers
//! exactly what the interpreter answers. A program's output is compared byte for byte, and a stop is
//! compared by its message line: `error[<code>]: <message>`. A native binary carries no source text,
//! so its stop names no position and draws no caret, where `yev run` adds both; that difference is
//! stated here rather than hidden by the comparison (part 31 §31.2).
//!
//! The list of cases the back end compiles is a snapshot, `tests/native-floor.txt`, written by
//! `YEV_BLESS=1 cargo test --test native`. It only grows by a case that passes, and a case the back
//! end cannot compile yet is absent rather than skipped, so the gap is visible in the file that
//! records progress (part 31 §31.2, part 16 §16.3).

use std::path::{Path, PathBuf};
use std::process::Command;

use yev::source::Source;

/// The corpus: every program the conformance suite runs.
fn cases() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|other| other.to_str()) == Some("yev"))
        .collect();
    cases.sort();
    cases
}

/// Where the snapshot lives.
fn floor_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/native-floor.txt")
}

/// The snapshot as it is written: the cases the back end compiles, in order.
fn generated_floor(reached: &[String]) -> String {
    let mut text = String::from(
        "# The conformance cases the native back end compiles, generated: do not edit by hand.\n\
         # Every case here answers exactly what the interpreter answers, byte for byte, and the\n\
         # list only grows by a case that passes. A case the back end cannot compile yet is absent\n\
         # rather than skipped, so the gap is this file's silence. Write it with\n\
         #   YEV_BLESS=1 cargo test --test native\n",
    );
    for case in reached {
        text.push_str(&format!("case {case}\n"));
    }
    text
}

/// What a program answered, and what it stopped with.
#[derive(PartialEq, Eq)]
struct Answer {
    output: String,
    stopped: String,
}

/// What the interpreter answers for a program.
fn interpreted(compiled: &yev::Compiled) -> Answer {
    let mut output = Vec::new();
    let stopped = yev::execute(compiled, &mut output)
        .err()
        .map(|diagnostic| format!("error[{}]: {}\n", diagnostic.code, diagnostic.message))
        .unwrap_or_default();
    Answer {
        output: String::from_utf8(output).expect("UTF-8"),
        stopped,
    }
}

/// What a program compiled to machine code answers, or why the back end would not compile it.
fn native(compiled: &yev::Compiled, name: &str) -> Result<Answer, String> {
    let module = yev::lower_optimised(compiled.program()).map_err(|d| d.message)?;
    let assembly =
        yev::native::assembly(&module).map_err(|d| format!("{}: {}", d.code, d.message))?;
    let directory = std::env::temp_dir().join(format!("yev-native-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let assembly_path = directory.join("program.s");
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&assembly_path, &assembly).map_err(|error| error.to_string())?;
    // The host's assembler and linker, as a stopgap: part 31 §31.3 to §31.6 give YEV its own, and
    // nothing in the back end assumes these stay (part 31 §31.2).
    let assembled = Command::new("as")
        .arg("-o")
        .arg(&object_path)
        .arg(&assembly_path)
        .output()
        .map_err(|error| format!("as did not run: {error}"))?;
    if !assembled.status.success() {
        return Err(format!(
            "as refused the module: {}",
            String::from_utf8_lossy(&assembled.stderr)
        ));
    }
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .map_err(|error| format!("ld did not run: {error}"))?;
    if !linked.status.success() {
        return Err(format!(
            "ld refused the module: {}",
            String::from_utf8_lossy(&linked.stderr)
        ));
    }
    let ran = Command::new(&binary_path)
        .output()
        .map_err(|error| format!("the program did not run: {error}"))?;
    let _ = std::fs::remove_dir_all(&directory);
    Ok(Answer {
        output: String::from_utf8_lossy(&ran.stdout).to_string(),
        stopped: String::from_utf8_lossy(&ran.stderr).to_string(),
    })
}

/// The cases the back end accepts, and the ones it accepts and answers as the interpreter does.
fn accepted_and_reached() -> (Vec<String>, Vec<String>) {
    let mut accepted = Vec::new();
    let mut reached = Vec::new();
    for path in cases() {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).expect("a case is readable");
        let source = Source::new(&name, &text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        let Ok(native) = native(&compiled, &name) else {
            continue;
        };
        accepted.push(name.clone());
        if native == interpreted(&compiled) {
            reached.push(name);
        }
    }
    (accepted, reached)
}

#[test]
fn a_case_the_back_end_accepts_but_answers_differently_is_a_defect_not_a_gap() {
    // The snapshot's entry condition is "answers what the interpreter answers", so a case that
    // builds and answers wrongly would simply be absent, and the silence would read as "not
    // compiled yet". This is the floor that closes that: what the back end accepts, it must answer
    // as the interpreter does, and a case it accepts and answers differently is named here
    // (part 31 §31.2).
    let (accepted, reached) = accepted_and_reached();
    let wrong: Vec<&String> = accepted
        .iter()
        .filter(|case| !reached.contains(case))
        .collect();
    assert!(
        wrong.is_empty(),
        "the back end builds these cases and answers differently from the interpreter: {wrong:?}"
    );
}

#[test]
fn every_case_the_back_end_compiles_answers_what_the_interpreter_answers() {
    let (_, reached) = accepted_and_reached();
    assert!(
        !reached.is_empty(),
        "the back end compiled no case at all, so this test would pass on nothing"
    );
    let expected = generated_floor(&reached);
    if std::env::var_os("YEV_BLESS").is_some() {
        std::fs::write(floor_path(), &expected).expect("the snapshot is writable");
        return;
    }
    let stored = std::fs::read_to_string(floor_path()).expect("the snapshot is there");
    assert!(
        stored == expected,
        "the snapshot of the cases the back end compiles is not what this corpus generates: a case \
         that used to answer the same no longer does, or one that now does is missing from the \
         list. Write it with `YEV_BLESS=1 cargo test --test native` and say in the commit what moved."
    );
}

#[test]
fn a_construct_the_back_end_cannot_emit_is_refused_by_name() {
    // A `String` is not part of this stage, and the refusal says which construct and which
    // function rather than emitting something that runs and is wrong (part 31 §31.2).
    let source = Source::new("case.yev", "print(\"a text\");");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(compiled.program()).expect("it lowers");
    let refusal = yev::native::assembly(&module).expect_err("the back end refuses it");
    assert_eq!(refusal.code, yev::native::NOT_COMPILED);
    assert!(
        refusal.message.contains("String") && refusal.message.contains("`main`"),
        "the refusal names the construct and the function: {}",
        refusal.message
    );
}
