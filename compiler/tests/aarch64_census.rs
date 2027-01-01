//! What the AArch64 back end refuses, case by case, as an instrument rather than a test.
//!
//! It reports and does not judge. The two things it asserts are that every case in the corpus has
//! exactly one fate - not a program, refused by the checker, refused by the lowering, refused by the
//! arm, or built - and that a case the arm refused has a row: the counts it prints are not held to
//! what they were yesterday, because the arm moves and this census is supposed to move with it. A
//! census that pinned its own totals would turn every step forward into an edit, and the point of
//! this file is to answer "what would the arm need next" without anyone maintaining a list by hand.
//!
//! The fates are what it did not have. It walked the programs and `continue`d past every case the
//! checker or the lowering refused, so it reported `reached_the_arm=150` against a corpus of 560: four
//! hundred and ten cases had no fate in its own numbers, and the residue was read as the population.
//! A case that dies in the lowering is a case no back end has ever seen, which is exactly the case a
//! census of a back end must not drop.
//!
//! It reports the kinds a case **refuses**, not the kinds a case **needs**. The arm stops at the first
//! construct it does not write, so a case whose refusal names one construct may need three more behind
//! it, and nothing here says otherwise. Read a row as "this is where the arm stopped on this case",
//! which is what a person choosing the next construct actually wants to know.
//!
//! The rows come from the emitter's own diagnostic, so the list moves when the arm moves: no table of
//! kinds is kept here, and adding a construct to the back end changes these rows without an edit.

use std::collections::BTreeMap;

#[path = "common/mod.rs"]
mod common;

/// The names of the instruction variants a module holds, as the emitter's own diagnostic writes them.
///
/// The name comes from the instruction's `Debug`, which is the same rendering the refusal sentence
/// quotes, so this list moves with the IR and nothing here has to be kept by hand.
fn variants(module: &yev::yir::Module) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    for function in &module.functions {
        for block in &function.blocks {
            for inst in &block.insts {
                let text = format!("{inst:?}");
                let name: String = text
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    names.insert(name);
                }
            }
        }
    }
    names
}

/// The construct a refusal names.
///
/// Three of these come from the sentence rather than from the module, because the emitter refuses three
/// things an instruction census cannot see: an operator the arm does not write (`the operation Rem`), a
/// list whose element takes more than one slot, and a loop that cannot leave, which is refused before a
/// line is written. Those three are a second rule beside the variant walk, and they can drift from the
/// emitter: the walk asks the module what it holds, and this asks the sentence what it said. What keeps
/// them aligned is that both are the emitter's own output - the variant names in the sentence are the
/// IR's `Debug`, and the operator and shape sentences come from the same match that refuses them - but a
/// new refusal that names neither an instruction nor an operation will land in its code's row.
fn kind_of(code: &str, message: &str) -> String {
    // Only a sentence that opens by quoting an instruction names one. A refusal that opens with its
    // own words ("a loop that cannot leave ...") is grouped by its code, because the name it quotes
    // later is the function it stopped in, not the construct it could not write.
    // An operator is not an instruction: the arm refuses `Rem` by naming the operation, and a
    // classifier that reads instruction variants has no kind for it at all.
    if let Some(rest) = message.split("the operation ").nth(1) {
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            return name;
        }
    }
    if !message.starts_with('`') {
        // A refusal that names no instruction and no operation: the unending loop is the one that
        // happens before a line is written, and its sentence is what identifies it. The code was
        // the identifier until every arm refusal carried `YEV5028`, at which point the code named
        // all 84 of them as a loop; the sentence is the construct's own words and does not move.
        if message.starts_with("a loop that cannot leave on its condition") {
            return "loop".to_string();
        }
        // A sentence that opens with its own words still names a construct, and the classifier
        // reads the opening rather than falling to the code: a construct that is refused in plain
        // words is not less identifiable than one refused by quoting its IR. Longest opening
        // first, because "a map's keys in" also begins "a map".
        for (opening, kind) in [
            // A panic a task can run is refused by name until the report names the task and its
            // parent, so the construct it refuses is the report's own.
            ("a panic in", "Panic"),
            ("a map's keys in", "MapKeys"),
            ("a map's values in", "MapValues"),
            ("a map lookup in", "MapGet"),
            ("a map in", "Map"),
            ("a key test in", "MapHas"),
            ("a set's values in", "SetValues"),
            ("a set lookup in", "SetHas"),
            ("a set in", "Set"),
            ("a print of a list of", "list-element-size"),
            ("a list of", "list-element-size"),
            // Two sentences that were landing in their code's row until this table named them: a
            // copy whose value's kind the back end cannot name, and a case's field that takes more
            // than one slot.
            ("a copy in", "copy-kind"),
            ("field ", "case-field-size"),
        ] {
            if message.starts_with(opening) {
                return kind.to_string();
            }
        }
        return code.to_string();
    }
    let after_tick = message.split('`').nth(1).unwrap_or("");
    let name: String = after_tick
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        code.to_string()
    } else {
        name
    }
}

/// Where a case stopped on its way to a running program.
///
/// The five are exhaustive over the pipeline, and that is the point of them: the census before this
/// one walked `programs()` and `continue`d past every case the checker or the lowering refused, so it
/// reported `reached_the_arm=150` against a corpus of 560 and called the residue a population. A case
/// with no fate is the fault this enum exists to make impossible.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fate {
    /// The one case whose bytes are not UTF-8, so there is no source text to compile.
    NotAProgram,
    /// Refused by the reader or the checker: the case never becomes a module.
    Checker,
    /// Refused by the lowering: the module it would have become is not one YIR holds.
    Lowering,
    /// Refused by the back end, by name, with a code.
    Arm,
    /// Built: the back end wrote every line of it.
    Built,
}

impl Fate {
    fn name(self) -> &'static str {
        match self {
            Fate::NotAProgram => "not-a-program",
            Fate::Checker => "checker",
            Fate::Lowering => "lowering",
            Fate::Arm => "arm",
            Fate::Built => "built",
        }
    }
}

/// What the suite expects of a case: the file beside it says so, and the census reads it rather than
/// guessing from the fate. A must-run case that stops before the arm is the gap this census is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expectation {
    Run,
    Refused,
    Neither,
    Both,
}

impl Expectation {
    fn name(self) -> &'static str {
        match self {
            Expectation::Run => "run",
            Expectation::Refused => "refused",
            Expectation::Neither => "neither",
            Expectation::Both => "both",
        }
    }
}

fn expectation_of(path: &std::path::Path) -> Expectation {
    match (
        path.with_extension("out").exists(),
        path.with_extension("err").exists(),
    ) {
        (true, false) => Expectation::Run,
        (false, true) => Expectation::Refused,
        (false, false) => Expectation::Neither,
        (true, true) => Expectation::Both,
    }
}

/// Where one case stopped, what stopped it, and the module it had reached.
struct Stop {
    fate: Fate,
    code: Option<String>,
    message: Option<String>,
    module: Option<yev::yir::Module>,
}

/// Walk one case as far as it goes, and say where it stopped.
///
/// This is the whole of the census's instrument: the pipeline in the order a case takes it, with a
/// fate at each step and no step that can end without one.
fn classify(path: &std::path::Path) -> Stop {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Stop {
            fate: Fate::NotAProgram,
            code: None,
            message: None,
            module: None,
        };
    };
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let source = yev::Source::new(format!("{name}.yev"), &text);
    let compiled = match yev::compile(&source) {
        Ok(compiled) => compiled,
        Err(diagnostic) => {
            return Stop {
                fate: Fate::Checker,
                code: Some(diagnostic.code.to_string()),
                message: Some(diagnostic.message.clone()),
                module: None,
            }
        }
    };
    let module = match yev::lower_optimised(&compiled) {
        Ok(module) => module,
        Err(diagnostic) => {
            return Stop {
                fate: Fate::Lowering,
                code: Some(diagnostic.code.to_string()),
                message: Some(diagnostic.message.clone()),
                module: None,
            }
        }
    };
    match yev::native_arm64::assembly(&module) {
        Ok(_) => Stop {
            fate: Fate::Built,
            code: None,
            message: None,
            module: Some(module),
        },
        Err(refusal) => Stop {
            fate: Fate::Arm,
            code: Some(refusal.code.to_string()),
            message: Some(refusal.message.clone()),
            module: Some(module),
        },
    }
}

/// The construct a lowering refusal names: the sentence opens with the shape it could not lower, in
/// backticks, and ends that shape at ` is not lowered to YIR yet`.
fn lowered_construct(message: &str) -> Option<String> {
    let opening = message.strip_prefix('`')?;
    let (construct, _) = opening.split_once("` is not lowered to YIR yet")?;
    Some(construct.to_string())
}

#[test]
fn the_census_reports_where_the_arm_stops_and_holds_nothing_else() {
    let cases = common::corpus();
    let mut fates: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut lowered_by_construct: BTreeMap<String, usize> = BTreeMap::new();
    let mut must_run = 0usize;
    let mut must_run_by_fate: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut no_expectation: Vec<String> = Vec::new();
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let mut built = 0usize;
    let mut written: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut refused_variants: Vec<(String, std::collections::BTreeSet<String>)> = Vec::new();
    for path in &cases {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let expectation = expectation_of(path);
        if !matches!(expectation, Expectation::Run | Expectation::Refused) {
            no_expectation.push(name.clone());
        }
        if expectation == Expectation::Run {
            must_run += 1;
        }
        let stop = classify(path);
        let fate = stop.fate;
        let code = stop.code.clone();
        *fates.entry(fate.name()).or_default() += 1;
        if expectation == Expectation::Run {
            *must_run_by_fate.entry(fate.name()).or_default() += 1;
        }
        println!(
            "CENSUS-CASE {name}\t{}\t{}\t{}",
            expectation.name(),
            fate.name(),
            code.as_deref().unwrap_or("-")
        );
        match fate {
            Fate::Built => {
                built += 1;
                if let Some(module) = &stop.module {
                    written.extend(variants(module));
                }
            }
            Fate::Arm => {
                let module = stop.module.as_ref().expect("a refused case has a module");
                refused_variants.push((name.clone(), variants(module)));
                rows.push((
                    name,
                    code.unwrap_or_default(),
                    stop.message.unwrap_or_default(),
                ));
            }
            Fate::Lowering => {
                if let Some(what) = stop.message.as_deref().and_then(lowered_construct) {
                    *lowered_by_construct.entry(what).or_default() += 1;
                }
            }
            Fate::Checker | Fate::NotAProgram => {}
        }
    }
    let sum: usize = fates.values().sum();
    // The corpus is not the programs: it is the programs plus the one case whose bytes are not text.
    // The two are printed apart because a total that adds a case to a non-case is the fault this
    // table exists to remove, one level down, and because the fate that says "not a program" has to
    // be the directory's own answer rather than a count that happens to match.
    let programs = common::programs().len();
    println!(
        "CENSUS-FATES cases={} programs={} not_a_program={} checker={} lowering={} arm={} built={} sum={}",
        cases.len(),
        programs,
        fates.get("not-a-program").copied().unwrap_or(0),
        fates.get("checker").copied().unwrap_or(0),
        fates.get("lowering").copied().unwrap_or(0),
        fates.get("arm").copied().unwrap_or(0),
        fates.get("built").copied().unwrap_or(0),
        sum
    );
    println!(
        "CENSUS-MUST-RUN must_run={must_run} built={} stopped_before_the_arm={} checker={} lowering={}",
        must_run_by_fate.get("built").copied().unwrap_or(0),
        must_run_by_fate.get("checker").copied().unwrap_or(0)
            + must_run_by_fate.get("lowering").copied().unwrap_or(0),
        must_run_by_fate.get("checker").copied().unwrap_or(0),
        must_run_by_fate.get("lowering").copied().unwrap_or(0)
    );
    for (construct, count) in &lowered_by_construct {
        println!("CENSUS-LOWERING-KIND {count}\t{construct}");
    }
    let mut by_refusal: BTreeMap<String, usize> = BTreeMap::new();
    // Grouped by the construct the refusal names, not by the whole sentence: the sentence carries the
    // value numbers of the one case it came from, so grouping by it would report one row per case and
    // call that a census of kinds.
    for (_, code, message) in &rows {
        *by_refusal.entry(kind_of(code, message)).or_default() += 1;
    }
    for (name, code, message) in &rows {
        println!("CENSUS {name}\t{code}\t{message}");
    }
    for (kind, count) in &by_refusal {
        println!("CENSUS-BY-KIND {count}\t{kind}");
    }
    // A row named by its diagnostic code is a refusal the census could not name a construct for.
    // That is right for the catch-all, whose sentence opens by quoting the instruction it could not
    // write, and wrong for a sentence in plain words: the opening table is then out of step with
    // what the emitter writes, and the construct silently joins its code's row - which is what
    // happened to six map and set cases when their refusals stopped quoting an instruction.
    let mut unclassified: Vec<(&str, &str)> = Vec::new();
    for (name, code, message) in &rows {
        let kind = kind_of(code, message);
        if kind == *code && !message.starts_with('`') {
            unclassified.push((name.as_str(), message.as_str()));
        }
    }
    assert!(
        unclassified.is_empty(),
        "the census could not name the construct of {} refusal(s), so they landed in their code's \
         row: {unclassified:?} - add the sentence's opening to `kind_of`",
        unclassified.len()
    );
    // The column that says what a patch buys: a case whose module holds exactly one variant the arm
    // never writes closes outright when that variant is written, and a case that holds three closes
    // only after all three. A variant the arm writes somewhere but refused here is counted apart,
    // because the difference of two sets cannot see a shape it refuses and writes elsewhere.
    let mut single: BTreeMap<String, usize> = BTreeMap::new();
    let mut shape_refusals: BTreeMap<String, usize> = BTreeMap::new();
    for (name, held) in &refused_variants {
        let missing: std::collections::BTreeSet<String> =
            held.difference(&written).cloned().collect();
        let code = rows
            .iter()
            .find(|(row, _, _)| row == name)
            .map(|(_, code, _)| code.clone())
            .unwrap_or_default();
        match missing.len() {
            0 => {
                let kind = rows
                    .iter()
                    .find(|(row, _, _)| row == name)
                    .map(|(_, _, message)| kind_of(&code, message))
                    .unwrap_or_else(|| "unknown".to_string());
                *shape_refusals.entry(kind.clone()).or_default() += 1;
                // Nothing in the module is missing, so the shape is the only reason the arm gave:
                // writing that shape closes the case. The exception is the refusal that is not a
                // build target at all - a loop that never ends is meant to be refused, so "writing
                // that kind" is the wrong question for it.
                if kind != "loop" {
                    *single.entry(kind).or_default() += 1;
                }
            }
            1 => {
                for kind in missing {
                    *single.entry(kind).or_default() += 1;
                }
            }
            _ => {}
        }
    }
    let mut first: BTreeMap<String, usize> = BTreeMap::new();
    for (_, code, message) in &rows {
        *first.entry(kind_of(code, message)).or_default() += 1;
    }
    let mut kinds: Vec<&String> = first.keys().chain(single.keys()).collect();
    kinds.sort();
    kinds.dedup();
    for kind in kinds {
        println!(
            "CENSUS-KIND {kind}\tfirst_refusals={}\tsingle_kind_cases={}\tshape_refusals={}",
            first.get(kind).copied().unwrap_or(0),
            single.get(kind).copied().unwrap_or(0),
            shape_refusals.get(kind).copied().unwrap_or(0)
        );
    }
    println!(
        "CENSUS-TOTAL reached_the_arm={} built={} refused={} distinct_kinds={}",
        rows.len() + built,
        built,
        rows.len(),
        by_refusal.len()
    );
    // The gate, and it is the sum rather than any of its parts: a case with no fate is the fault
    // this census was rebuilt for. The census before it walked `programs()` and `continue`d past
    // every case the checker or the lowering refused, so it reported `reached_the_arm=150` against
    // a corpus of 560 and called the residue a population. The counts themselves are still not
    // pinned - the arm moves and this census is supposed to move with it - but they must add up.
    assert_eq!(
        sum,
        cases.len(),
        "every case in the corpus has exactly one fate: {sum} classified, {} in the corpus",
        cases.len()
    );
    assert_eq!(
        fates.get("not-a-program").copied().unwrap_or(0),
        cases.len() - programs,
        "the cases that are not programs are the ones the directory says are not: {} in the fates, \
         {} in the corpus",
        fates.get("not-a-program").copied().unwrap_or(0),
        cases.len() - programs
    );
    assert!(
        no_expectation.is_empty(),
        "{} case(s) hold neither a `.out` nor an `.err`, so what the suite expects of them is not \
         written down: {no_expectation:?}",
        no_expectation.len()
    );
    assert_eq!(
        rows.len(),
        fates.get("arm").copied().unwrap_or(0),
        "every case the arm refused has a row: {} refusals, {} rows",
        fates.get("arm").copied().unwrap_or(0),
        rows.len()
    );
    assert!(
        !rows.is_empty(),
        "the arm refused nothing at all, which would mean the census measured nothing"
    );
}
