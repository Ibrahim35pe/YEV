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
fn stored_floor() -> (
    std::collections::BTreeSet<String>,
    std::collections::BTreeSet<String>,
    std::collections::BTreeSet<String>,
) {
    let text = std::fs::read_to_string(floor_path()).expect("the floor file is there");
    let mut reached = std::collections::BTreeSet::new();
    let mut unreached = std::collections::BTreeSet::new();
    let mut uncited = std::collections::BTreeSet::new();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("case ") {
            reached.insert(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("unreached ") {
            unreached = rest.split_whitespace().map(str::to_string).collect();
        } else if let Some(rest) = line.strip_prefix("uncited ") {
            uncited.insert(rest.trim().to_string());
        }
    }
    (reached, unreached, uncited)
}

/// Write the floors, which is a change to a file whose header says how it is written.
fn write_floor(
    reached: &std::collections::BTreeSet<String>,
    unreached: &std::collections::BTreeSet<String>,
    uncited: &std::collections::BTreeSet<String>,
) {
    let mut text = String::from(
        "# The coverage floors of the optimisation comparison, generated: do not edit by hand.\n\
         # Both are sets, not counts, so a fall is a diff that names the case or the part that\n\
         # fell rather than a number nobody reads. A case joins the first list, or a part leaves\n\
         # the second, in the same commit that earns it, with\n\
         #   YEV_BLESS=1 cargo test --test optimisation\n",
    );
    for case in reached {
        text.push_str(&format!("case {case}\n"));
    }
    for case in uncited {
        text.push_str(&format!("uncited {case}\n"));
    }
    text.push_str(&format!(
        "unreached {}\n",
        unreached
            .iter()
            .map(|part| part.as_str())
            .collect::<Vec<&str>>()
            .join(" ")
    ));
    std::fs::write(floor_path(), text).expect("the floor file is writable");
}

/// The parts of the specification a case cites, from its header line.
///
/// The first line of a case is its citation, `// part 08` or `// part 07, part 10`: reading the
/// whole file would count a part named in passing as a citation, would miss a case that cites
/// nothing, and would credit a part to a case that never meant it.
fn parts_cited(text: &str) -> std::collections::BTreeSet<String> {
    let first = text.lines().next().unwrap_or_default().trim();
    let Some(rest) = first.strip_prefix("// part ") else {
        return std::collections::BTreeSet::new();
    };
    rest.split(',')
        .map(str::trim)
        .filter_map(|part| {
            part.strip_prefix("part ")
                .unwrap_or(part)
                .trim()
                .to_string()
                .into()
        })
        .filter(|part| part.len() == 2 && part.chars().all(|digit| digit.is_ascii_digit()))
        .collect()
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
    let mut reached_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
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
        reached_names.insert(name.clone());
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
    let (stored_names, unreached, stored_uncited) = stored_floor();
    if std::env::var_os("YEV_BLESS").is_some() {
        // Written below, once the parts are known.
    } else {
        // The floor is the set of cases that reached a module, not how many there were: a case
        // that stops reaching one is named, and the file cannot be lowered by editing a number.
        let lost: Vec<&String> = stored_names.difference(&reached_names).collect();
        assert!(
            lost.is_empty(),
            "these cases reached a module before and do not now, so the lowering or the \
             comparison lost coverage: {lost:?}"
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
    // Every case cites the part it tests in its first line, and a case that cites none is on the
    // stored list of the ones that do not yet: a case that tests nothing in particular is worth
    // knowing about, and the list may only shrink.
    let mut uncited_cases: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for path in &cases {
        let text = std::fs::read_to_string(path).expect("a case is readable");
        if parts_cited(&text).is_empty() {
            uncited_cases.insert(path.file_name().unwrap().to_string_lossy().to_string());
        }
    }
    let gap: std::collections::BTreeSet<String> = cited.difference(&reached).cloned().collect();
    if std::env::var_os("YEV_BLESS").is_some() {
        write_floor(&reached_names, &gap, &uncited_cases);
    } else {
        // The list may only shrink: a part that loses its last case reaching a module is a part
        // whose coverage went backwards, and that is what this asserts.
        let uncited: Vec<&String> = uncited_cases.difference(&stored_uncited).collect();
        assert!(
            uncited.is_empty(),
            "these cases cite no part in their first line and were not on the list of cases that \
             do not: {uncited:?}"
        );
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
