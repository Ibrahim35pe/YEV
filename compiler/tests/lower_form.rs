//! The lowering written down (`docs/bootstrap/lower.md`), over the corpus.
//!
//! The fourth item of phase 13 is the lowering written in YEV, and it is held to Stage 0's the way
//! the lexer is held to its tokens: both sides write the same lines and a test compares them. This
//! is the test of Stage 0's side of that comparison, and it holds two things the form has to be
//! worth comparing against: the spelling of a small program, pinned exactly, and the shape of every
//! case in the corpus, where an instruction's span has to lie inside the file.

#[path = "common/mod.rs"]
mod common;

use std::path::PathBuf;

use yev::source::Source;

/// The cases in `tests/conformance/cases`, pinned: a case that appears or disappears without this
/// number moving is a change to what the comparison is held to.
const CASES: usize = 557;

/// The cases the lowering answers, pinned for the same reason.
const LOWERED: usize = 150;

/// The instructions those cases carry, pinned: the form is worth comparing only if it has lines.
const INSTRUCTIONS: usize = 2852;

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// The form of one program.
fn form(text: &str) -> Option<String> {
    let source = Source::new("case.yev", text);
    let compiled = yev::compile(&source).ok()?;
    let module = yev::lower::lower(compiled.program(), compiled.source()).ok()?;
    Some(yev::lower_form::write_module(&module))
}

#[test]
fn the_spelling_of_a_small_program_is_pinned() {
    let written = form("let a = 1;\nprint(a + 2);\n").expect("the program lowers");
    assert_eq!(
        written,
        "module structs 0 enums 0 functions 1\nfn 6d61696e params () result Unit\n\x20 local 61 496e743634 v0\n\x20 block 0 8..23\n\x20   v0 const int 1 8..9\n\x20   v1 const int 2 21..22\n\x20   v2 bin + v0 v1 17..22\n\x20   print (v2) 11..23\n\x20   v3 const unit 11..23\n\x20   return 11..23\n",
        "the form of a small program"
    );
}

#[test]
fn every_case_that_lowers_writes_a_form_with_its_spans_inside_the_file() {
    let mut lowered = 0usize;
    let mut instructions = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        let Some(written) = form(&text) else {
            continue;
        };
        lowered += 1;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        for line in written.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("fn ")
                || trimmed.starts_with("module ")
                || trimmed.starts_with("local ")
                || trimmed.starts_with("struct ")
                || trimmed.starts_with("enum ")
            {
                continue;
            }
            if trimmed.starts_with("block ") {
                let span = trimmed.rsplit(' ').next().unwrap_or("");
                if !span.contains("..") {
                    defects.push(format!("{name}: `{trimmed}` has no span"));
                }
                continue;
            }
            instructions += 1;
            let Some(span) = trimmed.rsplit(' ').next() else {
                defects.push(format!("{name}: `{trimmed}` has no span"));
                continue;
            };
            let Some((start, end)) = span.split_once("..") else {
                defects.push(format!("{name}: `{trimmed}` ends in `{span}`, not a span"));
                continue;
            };
            let (Ok(start), Ok(end)) = (start.parse::<usize>(), end.parse::<usize>()) else {
                defects.push(format!(
                    "{name}: `{trimmed}` ends in `{span}`, not two numbers"
                ));
                continue;
            };
            if start > end || end > text.len() {
                defects.push(format!(
                    "{name}: `{trimmed}` names {start}..{end} in a file of {} bytes",
                    text.len()
                ));
            }
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert_eq!(cases().len(), CASES, "the corpus moved");
    assert_eq!(lowered, LOWERED, "the cases the lowering answers moved");
    assert_eq!(
        instructions, INSTRUCTIONS,
        "the instructions those cases carry moved"
    );
}

/// A binary instruction is written where the expression that produced it is written: its range
/// starts where its left operand starts and ends where its right operand ends.
///
/// This is the guard the recording fix exists for. Before the fix an instruction carried the range
/// of the last thing lowering it looked at, so `a + 2` at 17..22 was written at 21..22 (the `2`).
#[test]
fn a_binary_instruction_is_written_where_its_expression_is() {
    let mut checked = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        let Some(written) = form(&text) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut ranges: std::collections::HashMap<String, (usize, usize)> =
            std::collections::HashMap::new();
        for line in written.lines() {
            let trimmed = line.trim_start();
            if !line.starts_with("    ") {
                continue;
            }
            let words: Vec<&str> = trimmed.split_whitespace().collect();
            let Some(span) = words.last() else { continue };
            let Some((start, end)) = span.split_once("..") else {
                continue;
            };
            let (Ok(start), Ok(end)) = (start.parse::<usize>(), end.parse::<usize>()) else {
                continue;
            };
            let is_value =
                |word: &str| word.starts_with('v') && word[1..].chars().all(|c| c.is_ascii_digit());
            if words.len() >= 5 && words[1] == "bin" {
                let left = ranges.get(words[3]).copied();
                let right = ranges.get(words[4]).copied();
                if let (Some((left_start, left_end)), Some((right_start, right_end))) =
                    (left, right)
                {
                    // Instructions the lowering invents (the iterator protocol) carry the range
                    // of the construct that invented them, so both operands share it. The defect
                    // this guards is a bin written where its right operand is while its left
                    // operand is written somewhere else - a `+` that names the `2` in `a + 2`.
                    // An invented instruction (the iterator protocol) is written from the range of
                    // the construct that invented it, which contains the real operands it reads.
                    if right_start <= left_start && left_end <= right_end {
                        continue;
                    }
                    checked += 1;
                    if (start, end) == (right_start, right_end) {
                        defects.push(format!(
                            "{name}: `{trimmed}` is written where its right operand is ({right_start}..{right_end}) and its left operand is not"
                        ));
                    }
                }
            }
            if let Some(dst) = words.first().copied() {
                if is_value(dst) {
                    ranges.insert(dst.to_string(), (start, end));
                }
            }
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert!(checked > 0, "the corpus has binary instructions: {checked}");
    println!("{checked} binary instructions checked");
}

/// An instruction carries the range of the construct it was emitted from: a `print` the range of
/// the call, a `return` the range of the statement.
///
/// Read against `yev ast`, which prints the range of every node: the ranges of the `print` calls and
/// of the `return` statements are the ranges the instructions carry. Before the fix the print
/// carried the range of its last argument - 271 of 271 disagreed - and a `return` the range of the
/// expression it returned, 100 of 101.
#[test]
fn a_print_and_a_return_carry_the_range_of_the_construct_they_lower() {
    let mut prints = 0usize;
    let mut returns = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        let source = Source::new("case.yev", &text);
        let Some(tree) = yev::lexer::tokenize(&source)
            .and_then(yev::parser::parse)
            .ok()
            .map(|program| yev::ast_form::write(&program.items))
        else {
            continue;
        };
        let Some(written) = form(&text) else { continue };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut calls: Vec<String> = Vec::new();
        let mut statements: Vec<String> = Vec::new();
        for line in tree.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.len() >= 4 && words[0] == "Expr::Call" && words[2] == "7072696e74" {
                calls.push(words[words.len() - 1].to_string());
            }
            if words.first() == Some(&"Stmt::Return") {
                statements.push(words[words.len() - 1].to_string());
            }
        }
        let mut printed: Vec<String> = Vec::new();
        let mut returned: Vec<String> = Vec::new();
        for line in written.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.first() {
                Some(&"print") => printed.push(words[words.len() - 1].to_string()),
                Some(&"return") => returned.push(words[words.len() - 1].to_string()),
                _ => {}
            }
        }
        // A call the lowering never reaches - a statement after a `return` - has no instruction,
        // so the call's range need not appear; an instruction that appears must name a call.
        for span in &printed {
            prints += 1;
            if !calls.contains(span) {
                defects.push(format!(
                    "{name}: `print` at {span} is not the range of a print call"
                ));
            }
        }
        for span in &statements {
            returns += 1;
            if !returned.contains(span) {
                defects.push(format!(
                    "{name}: a `return` at {span} carries another range"
                ));
            }
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert!(
        prints > 0 && returns > 0,
        "{prints} prints and {returns} returns checked"
    );
    println!("{prints} print instructions and {returns} return statements checked");
}

/// The comparisons a form writes that the IR does not have.
///
/// `YIR` has `<` and `<=` and no `>` or `>=`: a comparison written the other way round is the mirrored
/// instruction with its operands swapped, and `number_ordering.yev` is the case that says so.
fn comparisons_the_ir_does_not_have(written: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in written.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() > 2 && words[1] == "bin" && (words[2] == ">" || words[2] == ">=") {
            found.push(line.trim().to_string());
        }
    }
    found
}

/// The guard rejects what it is for, on forms written here rather than on a case the compiler would
/// have to be able to produce. Without this the guard is a claimed list: it would pass whatever the
/// corpus happened to contain.
#[test]
fn the_guard_rejects_a_comparison_the_ir_does_not_have() {
    let less = "    v2 bin < v0 v1 6..11";
    let greater = "    v2 bin > v0 v1 6..11";
    let at_least = "    v2 bin >= v0 v1 6..11";
    let at_most = "    v2 bin <= v0 v1 6..11";
    assert!(
        comparisons_the_ir_does_not_have(less).is_empty(),
        "`<` is an instruction the IR has"
    );
    assert!(
        comparisons_the_ir_does_not_have(at_most).is_empty(),
        "`<=` is an instruction the IR has"
    );
    assert_eq!(
        comparisons_the_ir_does_not_have(greater),
        vec![greater.trim().to_string()]
    );
    assert_eq!(
        comparisons_the_ir_does_not_have(at_least),
        vec![at_least.trim().to_string()]
    );
    let mixed = format!("{less}\n{greater}\n{at_least}\n");
    assert_eq!(
        comparisons_the_ir_does_not_have(&mixed).len(),
        2,
        "both are found, and only those"
    );
}

/// And the corpus has no such form today.
#[test]
fn the_form_writes_no_comparison_the_ir_does_not_have() {
    let mut comparisons = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        let Some(written) = form(&text) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        comparisons += written
            .lines()
            .filter(|line| {
                let words: Vec<&str> = line.split_whitespace().collect();
                words.len() > 2 && words[1] == "bin"
            })
            .count();
        for found in comparisons_the_ir_does_not_have(&written) {
            defects.push(format!("{name}: `{found}`"));
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert!(comparisons > 0, "{comparisons} binary instructions checked");
    println!("{comparisons} binary instructions checked");
}
