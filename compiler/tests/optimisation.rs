//! The optimisation passes, held to YEV-CMP-05 over every program the suite already runs.
//!
//! The rule part 16 §16.3 states is that an optimisation must not change what a program answers,
//! and a mismatch between an optimised and an unoptimised build is a compiler defect. The tests in
//! `optimise.rs` check the folds one at a time; this file checks the property over the conformance
//! corpus, which is 507 programs written to exercise the language rather than the ones the pass's
//! author thought of. A pass that changes an answer here has found its counter-example.

use std::path::{Path, PathBuf};

/// Every case of the conformance corpus.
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

/// Where the stored floor lives, beside the test that holds it.
fn floor_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/optimisation-floor.txt")
}

/// The floors: how many conformance programs reached a module when they were last raised, and the
/// parts of the specification that have conformance cases and none that reaches a module.
fn stored_floor() -> (usize, std::collections::BTreeSet<String>) {
    let text = std::fs::read_to_string(floor_path()).expect("the floor file is there");
    let mut compared = None;
    let mut unreached = std::collections::BTreeSet::new();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("compared ") {
            compared = Some(rest.trim().parse().expect("the floor is a number"));
        } else if let Some(rest) = line.strip_prefix("unreached ") {
            unreached = rest.split_whitespace().map(str::to_string).collect();
        }
    }
    (compared.expect("the floor file holds a number"), unreached)
}

/// Write the floors, which is a change to a file whose header says how it is written.
fn write_floor(compared: usize, unreached: &std::collections::BTreeSet<String>) {
    let parts: Vec<&String> = unreached.iter().collect();
    let text = format!(
        "# The coverage floors of the optimisation comparison, generated: do not edit by hand.\n\
         # Both are floors, not counts. A fall is a regression in the lowering or in the\n\
         # comparison; a rise, or a part leaving the second line, is written here in the same\n\
         # commit that earns it, with\n\
         #   YEV_BLESS=1 cargo test --test optimisation\n\
         compared {compared}\n\
         unreached {}\n",
        parts
            .iter()
            .map(|part| part.as_str())
            .collect::<Vec<&str>>()
            .join(" ")
    );
    std::fs::write(floor_path(), text).expect("the floor file is writable");
}

/// The parts of the specification a case cites, as `part 08` gives them.
fn parts_cited(text: &str) -> std::collections::BTreeSet<String> {
    let mut parts = std::collections::BTreeSet::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 7 <= bytes.len() {
        if &bytes[i..i + 5] == b"part "
            && bytes[i + 5].is_ascii_digit()
            && bytes[i + 6].is_ascii_digit()
        {
            parts.insert(text[i + 5..i + 7].to_string());
            i += 7;
        } else {
            i += 1;
        }
    }
    parts
}

/// How many instructions in a module compute something from values rather than being a value.
fn operations(module: &yev::yir::Module) -> usize {
    module
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.insts)
        .filter(|inst| {
            matches!(
                inst,
                yev::yir::Inst::Bin { .. }
                    | yev::yir::Inst::Not { .. }
                    | yev::yir::Inst::Convert { .. }
            )
        })
        .count()
}

/// What a run of one program answered, whether it stopped, and what it stopped with.
struct Answer {
    output: String,
    stopped: Option<String>,
}

impl Answer {
    fn same_as(&self, other: &Answer) -> bool {
        self.output == other.output && self.stopped == other.stopped
    }
}

#[test]
fn every_corpus_program_answers_the_same_with_the_passes_on_and_off() {
    // The interpreter recurses once per call and once per nested expression, and the corpus holds a
    // program that recurses to the documented depth: it runs on a thread with the stack the
    // compiler gives it, so the comparison runs there too (part 16 §16.1).
    let handle = std::thread::Builder::new()
        .name("optimisation-corpus".to_string())
        .stack_size(64 * 1024 * 1024)
        .spawn(compare_the_corpus)
        .expect("the thread starts");
    if let Err(panic) = handle.join() {
        // The comparison's own failure is the one worth reading, so it is raised here.
        std::panic::resume_unwind(panic);
    }
}

fn compare_the_corpus() {
    let cases = cases();
    assert!(
        cases.len() >= 400,
        "the corpus was read as {} programs, so this test would pass on nothing",
        cases.len()
    );
    let mut compared = 0;
    let mut changed = 0;
    let mut compilable = 0;
    let mut differed = Vec::new();
    for path in &cases {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(path).expect("a case is readable");
        let source = yev::source::Source::new(&name, &text);
        // A case the checker or the lowering refuses has no module to run, and a case that does not
        // lower is a case this build does not reach yet: neither is the pass's business.
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        compilable += 1;
        let Ok(plain) = yev::lower::lower(compiled.program()) else {
            continue;
        };
        let optimised = yev::lower_optimised(compiled.program()).expect("it lowers the same way");
        // A fold replaces one instruction with one instruction, so what moves is not the count of
        // instructions but the count of the ones that compute something: a module the pass touched
        // has fewer operations and more constants.
        if operations(&optimised) < operations(&plain) {
            changed += 1;
        }
        compared += 1;
        // The interpreter is the reference, and the two module paths have to agree with it and with
        // each other: the same output, and stopping on the same programs.
        let mut interpreted = Vec::new();
        let interpreted_stopped = yev::execute(&compiled, &mut interpreted)
            .err()
            .map(|diagnostic| diagnostic.message);
        let mut plain_out = Vec::new();
        let plain_stopped = yev::run_module(&plain, &mut plain_out)
            .err()
            .map(|fault| fault.message);
        let mut optimised_out = Vec::new();
        let optimised_stopped = yev::run_module(&optimised, &mut optimised_out)
            .err()
            .map(|fault| fault.message);
        let with = Answer {
            output: String::from_utf8(optimised_out).expect("UTF-8"),
            stopped: optimised_stopped,
        };
        let without = Answer {
            output: String::from_utf8(plain_out).expect("UTF-8"),
            stopped: plain_stopped,
        };
        let reference = Answer {
            output: String::from_utf8(interpreted).expect("UTF-8"),
            stopped: interpreted_stopped,
        };
        if !with.same_as(&without) {
            differed.push(format!("{name}: the passes changed the answer"));
        } else if with.output != reference.output
            || with.stopped.is_some() != reference.stopped.is_some()
        {
            differed.push(format!("{name}: the module and the interpreter disagree"));
        }
    }
    assert!(
        differed.is_empty(),
        "{} of {compared} programs did not answer the same: {differed:?}",
        differed.len()
    );
    // Two floors, both stored as numbers in a generated file so a fall is a one-line diff rather
    // than a ratio nobody reads: the programs that reach a module may not fall, and every part of
    // the specification that a conformance case cites may not lose its last case that reaches one.
    let (stored, unreached) = stored_floor();
    if std::env::var_os("YEV_BLESS").is_some() {
        // Written below, once the parts are known.
    } else {
        assert!(
            compared >= stored,
            "only {compared} programs reached a module, and the floor is {stored}: the lowering or \
             the comparison lost coverage"
        );
    }
    let mut cited: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut reached: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for path in &cases {
        let text = std::fs::read_to_string(path).expect("a case is readable");
        let parts = parts_cited(&text);
        let source = yev::source::Source::new("case.yev", &text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        cited.extend(parts.iter().cloned());
        if yev::lower::lower(compiled.program()).is_ok() {
            reached.extend(parts);
        }
    }
    let gap: std::collections::BTreeSet<String> = cited.difference(&reached).cloned().collect();
    if std::env::var_os("YEV_BLESS").is_some() {
        write_floor(compared.max(stored), &gap);
    } else {
        // The list may only shrink: a part that loses its last case reaching a module is a part
        // whose coverage went backwards, and that is what this asserts.
        let added: Vec<&String> = gap.difference(&unreached).collect();
        assert!(
            added.is_empty(),
            "these parts of the specification have conformance cases and no case of theirs reaches \
             a module, which they did before: {added:?}"
        );
    }
    assert!(
        compared > 0 && compilable >= compared,
        "the comparison counted {compared} of {compilable}"
    );
    assert!(
        changed > 0,
        "the pass changed no module in {compared} programs, so it is not folding anything"
    );
}
