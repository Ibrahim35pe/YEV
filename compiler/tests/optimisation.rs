//! The optimisation passes, held to YEV-CMP-05 over every program the suite already runs.
//!
//! The rule part 16 §16.3 states is that an optimisation must not change what a program answers,
//! and a mismatch between an optimised and an unoptimised build is a compiler defect. The tests in
//! `optimise.rs` check the folds one at a time; this file checks the property over the conformance
//! corpus, which is 507 programs written to exercise the language rather than the ones the pass's
//! author thought of. A pass that changes an answer here has found its counter-example.

use std::path::{Path, PathBuf};

mod common;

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

/// The floors, as the file that holds them: the cases that reach a module, the cases that cite no
/// part yet, and the parts that have conformance cases and none that reaches a module.
fn stored_floor() -> String {
    std::fs::read_to_string(floor_path()).expect("the floor file is there")
}

/// The floor file the specification of the corpus generates, byte for byte.
///
/// The file is a snapshot compared against this, not a set of numbers the test reads: trimming a
/// `case` line, padding one, putting an already-cited case on the `uncited` list, or leaving the
/// file stale all fail, because none of them is what a bless would write. The discipline is the one
/// `docs/spec/quoted-codes.txt` already pays for: a commit that changes coverage writes the file in
/// the same edit.
fn generated_floor(
    reached: &std::collections::BTreeSet<String>,
    uncited: &std::collections::BTreeSet<String>,
    unreached: &std::collections::BTreeSet<String>,
) -> String {
    let mut text = String::from(
        "# The coverage floors of the optimisation comparison, generated: do not edit by hand.\n\
         # A snapshot, not a set of numbers the test reads: a case that stops reaching a module, a\n\
         # case that gains a citation, or a part that gains a case reaching a module is written\n\
         # here in the same commit that earns it, with\n\
         #   YEV_BLESS=1 cargo test --test optimisation\n",
    );
    for case in reached {
        text.push_str(&format!("case {case}\n"));
    }
    for case in uncited {
        text.push_str(&format!("uncited {case}\n"));
    }
    // A part no case reaches is named; when every part has one, the line says so rather than
    // trailing off after the word. An empty list is a fact and a blank is a defect in the record.
    let parts: Vec<&str> = unreached.iter().map(|part| part.as_str()).collect();
    let listed = if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(" ")
    };
    text.push_str(&format!("unreached {listed}\n"));
    text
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

/// A module a run is about to use, checked before it runs: a module that is not a YIR module is
/// named as that, with the diagnostic, rather than being read as an answer that changed.
fn checked(module: &yev::yir::Module, which: &str) -> Result<(), String> {
    match yev::yir::validate(module) {
        Ok(()) => Ok(()),
        Err(violation) => Err(format!(
            "the module {which} is not a YIR module: {}: {}",
            violation.code(),
            violation.message
        )),
    }
}

#[test]
fn a_module_that_is_not_a_yir_module_is_named_and_not_read_as_a_changed_answer() {
    // The comparison reads a run with the passes against a run without them, and a module the
    // validator refuses is not a second answer: named as an answer that changed, it sends a reader
    // into the passes when the fault is in the lowering or in a pass's own rewrite. This is the
    // mutation that keeps the naming: a valid module is broken by moving an instruction in front of
    // the ones that define what it uses, and `checked` must say what it is and quote the rule.
    let source = yev::source::Source::new(
        "case.yev",
        "var i = 0;\nwhile (i < 3) { i = i + 1; }\nprint(i);\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let mut module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    assert!(
        checked(&module, "as the lowering writes it").is_ok(),
        "the module the lowering writes is a YIR module"
    );
    let block = module
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("the module declares `main`")
        .blocks
        .first_mut()
        .expect("a function has an entry block");
    let last = block
        .insts
        .pop()
        .expect("the entry block computes something");
    block.insts.insert(0, last);
    let words = checked(&module, "after one instruction moved")
        .expect_err("the validator refuses an instruction that reads a value defined after it");
    assert!(
        words.contains("is not a YIR module"),
        "the message says the module is not a YIR module: {words}"
    );
    assert!(
        words.contains("after one instruction moved"),
        "the message says which module it is: {words}"
    );
    assert!(
        words.len() > "is not a YIR module".len() + 40,
        "the message carries the diagnostic and not only the verdict: {words}"
    );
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
    // A module that is not a YIR module is a defect of its own, named as that: read as an answer
    // that changed, it sends a reader into the passes when the fault is in the lowering or in a
    // pass's own rewrite (part 16 §16.3).
    let mut invalid: Vec<String> = Vec::new();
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
        let Ok(plain) = yev::lower::lower(compiled.program(), compiled.source()) else {
            continue;
        };
        let optimised = yev::lower_optimised(&compiled).expect("it lowers the same way");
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
        // The program runs in a directory of its own, and so does each module path: a case that
        // writes a file at a relative path writes it there, not into the checkout the tests are run
        // from, and the directory is removed after the runs so nothing is left behind.
        let directory = common::scratch(&format!("optimisation-{name}"));
        let mut interpreted = Vec::new();
        let interpreted_stopped = yev::run_in(&source, &directory, &mut interpreted)
            .err()
            .map(|diagnostic| diagnostic.message);
        if let Err(words) = checked(&plain, "without the passes") {
            invalid.push(format!("{name}: {words}"));
            continue;
        }
        let mut plain_out = Vec::new();
        let plain_stopped = yev::run_module_in(&plain, &source, &directory, &mut plain_out)
            .err()
            .map(|fault| fault.report());
        if let Err(words) = checked(&optimised, "with the passes") {
            invalid.push(format!("{name}: {words}"));
            continue;
        }
        let mut optimised_out = Vec::new();
        let optimised_stopped =
            yev::run_module_in(&optimised, &source, &directory, &mut optimised_out)
                .err()
                .map(|fault| fault.report());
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
        let _ = std::fs::remove_dir_all(&directory);
        if !with.same_as(&without) {
            differed.push(format!("{name}: the passes changed the answer"));
        } else if with.output != reference.output
            || with.stopped.is_some() != reference.stopped.is_some()
        {
            differed.push(format!("{name}: the module and the interpreter disagree"));
        }
    }
    assert!(
        invalid.is_empty(),
        "{} of {compared} programs lowered to a module the validator refuses, which is not an \
         answer that changed: {invalid:?}",
        invalid.len()
    );
    assert!(
        differed.is_empty(),
        "{} of {compared} programs did not answer the same: {differed:?}",
        differed.len()
    );
    // The floor file is a snapshot of three sets: the cases that reach a module, the cases that
    // cite no part yet, and the parts that have conformance cases and none that reaches one.
    let mut cited: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut reached_parts: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut uncited_cases: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for path in &cases {
        let text = std::fs::read_to_string(path).expect("a case is readable");
        let parts = parts_cited(&text);
        if parts.is_empty() {
            uncited_cases.insert(path.file_name().unwrap().to_string_lossy().to_string());
        }
        let source = yev::source::Source::new("case.yev", &text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        cited.extend(parts.iter().cloned());
        if yev::lower::lower(compiled.program(), compiled.source()).is_ok() {
            reached_parts.extend(parts);
        }
    }
    let unreached: std::collections::BTreeSet<String> =
        cited.difference(&reached_parts).cloned().collect();
    let expected = generated_floor(&reached_names, &uncited_cases, &unreached);
    if std::env::var_os("YEV_BLESS").is_some() {
        std::fs::write(floor_path(), &expected).expect("the floor file is writable");
    } else {
        let stored = stored_floor();
        assert!(
            stored == expected,
            "the floor file is not what this corpus generates: a case that stopped reaching a \
             module, a case that gained or lost its citation, or a part that gained or lost its \
             last case reaching one. Write it with `YEV_BLESS=1 cargo test --test optimisation` \
             and say in the commit what moved."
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

/// Every instruction of a module, so a test can see what a pass removed.
fn instructions(module: &yev::yir::Module) -> usize {
    module
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .map(|block| block.insts.len())
        .sum()
}

/// The sums a program lowers to, with the passes off and with them on.
fn sums(text: &str) -> (usize, usize) {
    let source = yev::source::Source::new("case.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let count = |module: &yev::yir::Module| {
        module
            .functions
            .iter()
            .flat_map(|function| &function.blocks)
            .flat_map(|block| &block.insts)
            .filter(|inst| {
                matches!(
                    inst,
                    yev::yir::Inst::Bin {
                        op: yev::yir::Op::Add,
                        ..
                    }
                )
            })
            .count()
    };
    (
        count(&yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers")),
        count(&yev::lower_optimised(&compiled).expect("it lowers the same way")),
    )
}

/// A program lowered with the passes off and with them on, and what each answered.
fn both_ways(text: &str) -> (usize, usize, Answer, Answer) {
    let source = yev::source::Source::new("case.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let plain = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let optimised = yev::lower_optimised(&compiled).expect("it lowers the same way");
    // A module that is not a YIR module is named as that here too: read as an answer that changed,
    // it sends a reader into the passes when the fault is a pass dropping an instruction and keeping
    // its line (part 16 §16.2).
    for (module, which) in [
        (&plain, "without the passes"),
        (&optimised, "with the passes"),
    ] {
        if let Err(words) = checked(module, which) {
            panic!("{words}");
        }
    }
    let mut without = Vec::new();
    let without_stopped = yev::run_module(&plain, &source, &mut without)
        .err()
        .map(|fault| fault.report());
    let mut with = Vec::new();
    let with_stopped = yev::run_module(&optimised, &source, &mut with)
        .err()
        .map(|fault| fault.report());
    (
        instructions(&plain),
        instructions(&optimised),
        Answer {
            output: String::from_utf8(without).expect("UTF-8"),
            stopped: without_stopped,
        },
        Answer {
            output: String::from_utf8(with).expect("UTF-8"),
            stopped: with_stopped,
        },
    )
}

#[test]
fn a_comparison_nothing_reads_is_removed_and_the_answer_is_the_same() {
    // A comparison cannot fault, so a comparison nothing reads is dead: it goes, and the program
    // answers what it answered before (part 16 §16.3).
    let text = "fn f(n: Int64) -> Int64 {\n  let unused = n == 1;\n  return n;\n}\nprint(f(2));";
    let (before, after, without, with) = both_ways(text);
    assert!(
        after < before,
        "the pass removed nothing: {before} instructions either way"
    );
    assert!(with.same_as(&without), "the passes changed the answer");
    assert_eq!(with.output, "2\n");
    assert!(with.stopped.is_none());
}

#[test]
fn a_sum_nothing_reads_stays_because_the_fault_is_the_answer() {
    // An `Int64` sum can overflow, and the fault is the answer there, so an instruction that could
    // fault is kept even when nothing reads it: removing it would answer a value where the program
    // stops (YEV-CMP-05).
    let text = "fn f(n: Int64) -> Int64 {\n  let unused = n + 1;\n  return n;\n}\nprint(f(9223372036854775807));";
    let (before, after, without, with) = both_ways(text);
    assert!(
        after < before,
        "the dead unit a `let` leaves behind is removed too"
    );
    assert_eq!(
        sums(text),
        (1, 1),
        "the sum was removed, and it is an instruction that could fault"
    );
    assert!(with.same_as(&without), "the passes changed the answer");
    assert!(
        with.stopped.is_some(),
        "the run stops on the overflow: {:?}",
        with.output
    );
}

/// The instructions of a kind a module holds, so a test can see what a pass propagated.
fn count_of(module: &yev::yir::Module, wanted: fn(&yev::yir::Inst) -> bool) -> usize {
    module
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.insts)
        .filter(|inst| wanted(inst))
        .count()
}

#[test]
fn a_constant_through_a_phi_is_propagated_and_the_answer_is_the_same() {
    // Both paths bring the same constant, so the `phi` answers it, and the division it feeds is a
    // division of two constants: the pass folds it and the program answers what it answered before
    // (part 16 §16.3).
    let text = "fn divide(c: Bool) -> Int64 {\n  var d = 2;\n  if (c) { d = 2; } else { d = 2; }\n  return 10 / d;\n}\nprint(divide(true));";
    let source = yev::source::Source::new("case.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let plain = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let optimised = yev::lower_optimised(&compiled).expect("it lowers the same way");
    assert_eq!(
        count_of(&plain, |inst| matches!(inst, yev::yir::Inst::Phi { .. })),
        1,
        "the program has a phi to propagate through"
    );
    assert_eq!(
        count_of(&optimised, |inst| matches!(
            inst,
            yev::yir::Inst::Phi { .. }
        )),
        0,
        "the phi was not propagated"
    );
    assert_eq!(
        count_of(&optimised, |inst| matches!(
            inst,
            yev::yir::Inst::Bin {
                op: yev::yir::Op::Div,
                ..
            }
        )),
        0,
        "the division of two constants was not folded"
    );
    let mut without = Vec::new();
    let without_stopped = yev::run_module(&plain, &source, &mut without)
        .err()
        .map(|fault| fault.report());
    let mut with = Vec::new();
    let with_stopped = yev::run_module(&optimised, &source, &mut with)
        .err()
        .map(|fault| fault.report());
    assert_eq!(String::from_utf8(without).unwrap(), "5\n");
    assert_eq!(String::from_utf8(with).unwrap(), "5\n");
    assert_eq!(without_stopped, with_stopped);
}

#[test]
fn a_small_pure_function_is_inlined_and_the_answer_is_the_same() {
    // The body is one constant and a return, so the call becomes the constant and the function it
    // left behind has no caller: it goes, and the program answers what it answered before
    // (part 16 §16.3).
    let text = "fn one() -> Int64 {\n  return 1;\n}\nprint(one());";
    let source = yev::source::Source::new("case.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let plain = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let optimised = yev::lower_optimised(&compiled).expect("it lowers the same way");
    assert!(
        plain
            .functions
            .iter()
            .any(|function| function.name == "one"),
        "the program declares the function the call names"
    );
    assert!(
        !optimised
            .functions
            .iter()
            .any(|function| function.name == "one"),
        "the function nothing calls any more is still there"
    );
    assert_eq!(
        count_of(&optimised, |inst| matches!(
            inst,
            yev::yir::Inst::Call { .. }
        )),
        0,
        "the call was not inlined"
    );
    let mut without = Vec::new();
    yev::run_module(&plain, &source, &mut without).expect("the module runs");
    let mut with = Vec::new();
    yev::run_module(&optimised, &source, &mut with).expect("the module runs");
    assert_eq!(String::from_utf8(without).unwrap(), "1\n");
    assert_eq!(String::from_utf8(with).unwrap(), "1\n");
}

#[test]
fn a_function_that_can_fault_is_not_inlined_and_the_report_is_the_same() {
    // Inlining moves a report one frame up, and the report names the call chain: a division that
    // can be by zero is not inlined, so both paths stop naming `divide` (YEV-CMP-05).
    let text =
        "fn divide(a: Int64, b: Int64) -> Int64 {\n  return a / b;\n}\nprint(divide(10, 0));";
    let source = yev::source::Source::new("case.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let optimised = yev::lower_optimised(&compiled).expect("it lowers");
    assert_eq!(
        count_of(&optimised, |inst| matches!(
            inst,
            yev::yir::Inst::Call { function, .. } if function == "divide"
        )),
        1,
        "a function that can fault was inlined"
    );
    assert!(
        optimised
            .functions
            .iter()
            .any(|function| function.name == "divide"),
        "the function the call names is still there"
    );
    let plain = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let mut without = Vec::new();
    let without_stopped = yev::run_module(&plain, &source, &mut without)
        .err()
        .map(|fault| fault.report());
    let mut with = Vec::new();
    let with_stopped = yev::run_module(&optimised, &source, &mut with)
        .err()
        .map(|fault| fault.report());
    assert_eq!(without_stopped, with_stopped);
    let report = with_stopped.expect("the run stops");
    assert!(
        report.contains("divide"),
        "the report names the call chain: {report}"
    );
}

/// No instruction in an optimised module names a function the module does not declare.
///
/// This is the property `optimise::uncalled` has to hold: it drops every function nothing names, and
/// a pass that drops one an instruction still names leaves a module that does not validate, which is
/// what happened to `Spawn` for one release, in the release profile only.
///
/// The oracle is the emitter's validator and not `Inst::names_a_function`: a test that asked the same
/// function the pass asks would be blind in exactly the case it is here to catch, because an
/// instruction missing from that answer is missing from the test's walk too. The validator matches
/// every instruction kind exhaustively, so it cannot be blind to a kind.
///
/// Three programs, because the lowering reaches three ways an instruction can name a function: a
/// call, a spawn and a function value. Watched failing by removing the `Spawn` arm from
/// `names_a_function`: the spawn case then reports `YEV5005` for `work`.
#[test]
fn no_instruction_names_a_function_the_optimised_module_does_not_declare() {
    let programs: [(&str, &str); 3] = [
        (
            "a call",
            "fn work() -> Int64 {\n    return 1;\n}\n\nlet x: Int64 = work();\nprint(x);\n",
        ),
        (
            "a spawn",
            "fn work() {\n    print(\"child\");\n}\n\nlet a = spawn(work);\njoin(a);\n",
        ),
        (
            "a function value",
            "fn work() -> Int64 {\n    return 1;\n}\n\nlet f: () -> Int64 = work;\nprint(f());\n",
        ),
    ];
    for (what, program) in programs {
        let source = yev::source::Source::new("program.yev".to_string(), program.to_string());
        let compiled = yev::compile(&source)
            .unwrap_or_else(|error| panic!("{what}: the program compiles: {}", error.message));
        let module = yev::lower_optimised(&compiled)
            .unwrap_or_else(|error| panic!("{what}: the module lowers: {}", error.message));
        yev::native::assembly(&module).unwrap_or_else(|error| {
            panic!(
                "{what}: the optimised module names a function it does not declare: {}: {}",
                error.code, error.message
            )
        });
    }
}
