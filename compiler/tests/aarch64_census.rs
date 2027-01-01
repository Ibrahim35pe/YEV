//! What the AArch64 back end refuses, case by case, as an instrument rather than a test.
//!
//! It reports and does not judge. The only thing it asserts is that it produced a row for every case
//! the arm refuses: the numbers it prints are not held to what they were yesterday, because the arm
//! moves and this census is supposed to move with it. A census that asserted its own totals would
//! turn every step forward into an edit, and the point of this file is to answer "what would the arm
//! need next" without anyone maintaining a list by hand.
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
        // happens before a line is written, and its code is the only thing that identifies it.
        if code == "YEV5028" {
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

#[test]
fn the_census_reports_where_the_arm_stops_and_holds_nothing_else() {
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let mut built = 0usize;
    let mut written: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut refusals = 0usize;
    let mut refused_variants: Vec<(String, std::collections::BTreeSet<String>)> = Vec::new();
    for path in common::programs() {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let source = yev::Source::new(format!("{name}.yev"), &text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        let Ok(module) = yev::lower_optimised(&compiled) else {
            continue;
        };
        match yev::native_arm64::assembly(&module) {
            Ok(_) => {
                built += 1;
                written.extend(variants(&module));
            }
            Err(refusal) => {
                refusals += 1;
                let message = refusal
                    .message
                    .split_once(" (at ")
                    .map(|(before, _)| before)
                    .unwrap_or(refusal.message.as_str())
                    .to_string();
                refused_variants.push((name.clone(), variants(&module)));
                rows.push((name, refusal.code.to_string(), message));
            }
        }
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
    // `distinct_kinds` is `by_refusal.len()`: the number of construct kinds the arm refused,
    // where a kind comes from `kind_of` above - the instruction a sentence quotes, the operation it
    // names, the opening words it uses, or, failing all three, its diagnostic code. It is not a
    // count of sentences and not a count of cases.
    //
    // It has already moved for a reason that was not a construct arriving. When the map and set
    // instructions still fell to the catch-all, their sentences quoted the instruction, and
    // `kind_of` read `Map` from `Map { dst: ValueId(4), ... }` and `Set` from `Set { ... }`: five
    // cases and one case, however many ValueIds they carried, because the classifier stops at the
    // first identifier inside the ticks. Measured on f6d2ea5: `Map` 5, `Set` 1, `YEV6005` 2. When
    // those instructions got sentences of their own, the sentences stopped quoting an instruction
    // and the classifier stopped being able to name them: measured on 7424e4a before the openings
    // below were added, there was no `Map` row and no `Set` row, and `YEV6005` held 8. Two kinds
    // became one because the census lost the ability to say which construct it was looking at.
    //
    // The openings below are what puts that back: the classifier reads the words a refusal opens
    // with, so an honest sentence costs nothing and the count still names the construct. A new
    // refusal in plain words needs its opening added here, or it lands in its code's row and this
    // number falls for a reason that has nothing to do with the arm.
    println!(
        "CENSUS-TOTAL reached_the_arm={} built={} refused={} distinct_kinds={}",
        rows.len() + built,
        built,
        rows.len(),
        by_refusal.len()
    );
    // The one assertion: every case the arm refused has a row. Nothing about the numbers - the counts
    // below are what the arm does today, and a census that pinned them would go red the moment the arm
    // gained a construct, which is the day it is most useful.
    assert_eq!(
        rows.len(),
        refusals,
        "every case the arm refused has a row: {} refusals, {} rows",
        refusals,
        rows.len()
    );
    assert!(
        !rows.is_empty(),
        "the arm refused nothing at all, which would mean the census measured nothing"
    );
}
