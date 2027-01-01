//! The diagnostics form `docs/bootstrap/check.md` describes, held over the corpus.
//!
//! This is the checker's target before the checker in YEV exists, in the same way `yev ast` is the
//! parser's target and `yev resolve` the resolver's: the comparison is against a form rather than
//! against a second implementation. What it holds today is that the form names every diagnostic the
//! human report names and no other, in the same order, and that every line of it is a code and a span
//! the source has.

#[path = "common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// What a moved type pin most often means, in the failure text rather than in a comment.
///
/// `compiler/src/check_form.rs` prints these lines twice - once for `yev types`, which this test
/// holds, and once for the type table the lowering reads - and the two loops have the same shape, so
/// a text replace meant for one has moved this number before now. The reader of a failed assertion
/// needs that sentence at the moment they have broken it; a comment above the test would be read by
/// someone browsing, which is not the same person.
const HINT: &str =
    "check whether a text replace in `compiler/src/check_form.rs` was meant for one \
     of its two same-shaped printers and matched both";

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 560;

/// The cases the compiler refuses, pinned.
const REFUSED: usize = 259;

/// The diagnostics it raises over them, pinned: a form that stops carrying one, or carries one twice,
/// moves this.
const DIAGNOSTICS: usize = 269;

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// What `yev <command>` writes for a case.
fn run(command: &str, path: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg(command)
        .arg(path)
        .output()
        .expect("the compiler runs");
    // Both streams: the report writes to standard error when it is asked for a file it refuses, and a
    // test that read one of them would call a refusal a pass.
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    text
}

/// The code and the span of every line of the form.
fn form(path: &Path) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    for line in run("types", path)
        .lines()
        .filter(|line| line.starts_with("error "))
    {
        let words: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(
            words.len(),
            3,
            "a line of the form is three words: {line:?}"
        );
        assert_eq!(
            words[0], "error",
            "a line of the form begins with its kind: {line:?}"
        );
        let bytes: Vec<u8> = (0..words[1].len() / 2)
            .map(|at| u8::from_str_radix(&words[1][at * 2..at * 2 + 2], 16).expect("hex"))
            .collect();
        let code = String::from_utf8(bytes).expect("a code is text");
        let (start, end) = words[2].split_once("..").expect("a span is two numbers");
        out.push((
            code,
            start.parse().expect("a start is a number"),
            end.parse().expect("an end is a number"),
        ));
    }
    out
}

/// The codes `yev check` reports for a case, in the order it reports them.
fn reported(path: &Path) -> Vec<String> {
    run("check", path)
        .lines()
        .filter(|line| line.starts_with("error["))
        .map(|line| {
            line.trim_start_matches("error[")
                .split(']')
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

#[test]
fn the_form_names_every_diagnostic_the_report_names() {
    let mut refused = 0usize;
    let mut diagnostics = 0usize;
    let mut disagreements: Vec<String> = Vec::new();
    for path in cases() {
        let written = form(&path);
        let reported = reported(&path);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !reported.is_empty() {
            refused += 1;
        }
        diagnostics += written.len();
        let codes: Vec<String> = written.iter().map(|(code, _, _)| code.clone()).collect();
        if codes != reported {
            disagreements.push(format!(
                "{name}: the form names {codes:?} and the report names {reported:?}"
            ));
        }
    }
    assert!(
        disagreements.is_empty(),
        "the form and the report are not the same list:\n{}",
        disagreements.join("\n")
    );
    assert_eq!(
        cases().len(),
        CASES,
        "the corpus is not the size it was measured at"
    );
    assert_eq!(refused, REFUSED, "the cases the compiler refuses moved");
    assert_eq!(
        diagnostics, DIAGNOSTICS,
        "the diagnostics the form carries moved"
    );
}

#[test]
fn every_line_of_the_form_is_a_code_and_a_span_the_source_has() {
    let mut wrong: Vec<String> = Vec::new();
    for path in cases() {
        let source = std::fs::read_to_string(&path).expect("the case is readable");
        for (code, start, end) in form(&path) {
            if !code.starts_with("YEV")
                || code.len() != 7
                || !code[3..].chars().all(|c| c.is_ascii_digit())
            {
                wrong.push(format!("{code} is not a YEVnnnn code"));
            }
            if start > end || end > source.len() {
                wrong.push(format!(
                    "{}: {code} at {start}..{end} is not a span of a {}-byte source",
                    path.display(),
                    source.len()
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "the form carries a line that is not a diagnostic:\n{}",
        wrong.join("\n")
    );
}

/// The cases the compiler accepts, pinned.
const ACCEPTED: usize = 301;

/// The cases that carry a type line, and the lines they carry, pinned: a form that stopped writing
/// the type of an expression, or wrote one the checker did not answer, moves these.
const TYPED_CASES: usize = 102;
const TYPES: usize = 151;

/// The distinct types the form names, pinned: the corpus's arithmetic reaches nine of them.
const DISTINCT_TYPES: usize = 9;

/// The type lines `yev types` writes for a case, in the order it writes them.
fn types(path: &Path) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for line in run("types", path)
        .lines()
        .filter(|line| line.starts_with("type "))
    {
        let words: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(words.len(), 3, "a type line is three words: {line:?}");
        let (start, end) = words[1].split_once("..").expect("a span is two numbers");
        let bytes: Vec<u8> = (0..words[2].len() / 2)
            .map(|at| u8::from_str_radix(&words[2][at * 2..at * 2 + 2], 16).expect("hex"))
            .collect();
        out.push((
            start.parse().expect("a start is a number"),
            end.parse().expect("an end is a number"),
            String::from_utf8(bytes).expect("a type is text"),
        ));
    }
    out
}

#[test]
fn the_form_writes_a_type_for_every_expression_the_checker_typed() {
    let mut accepted = 0usize;
    let mut typed_cases = 0usize;
    let mut lines = 0usize;
    let mut distinct: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut wrong: Vec<String> = Vec::new();
    for path in cases() {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !reported(&path).is_empty() {
            // A refused program has diagnostics and no types: the two sections are answers to
            // different questions and a case that carried both would be a form that answered neither.
            if !types(&path).is_empty() {
                wrong.push(format!("{name}: refused and carries a type line"));
            }
            continue;
        }
        accepted += 1;
        let written = types(&path);
        if !written.is_empty() {
            typed_cases += 1;
        }
        lines += written.len();
        let source = std::fs::read_to_string(&path).expect("the case is readable");
        let mut previous: Option<(usize, usize)> = None;
        for (start, end, kind) in &written {
            distinct.insert(kind.clone());
            if start > end || *end > source.len() {
                wrong.push(format!(
                    "{name}: a type at {start}..{end} is not a span of a {}-byte source",
                    source.len()
                ));
            }
            if let Some(before) = previous {
                if (*start, *end) < before {
                    wrong.push(format!(
                        "{name}: the type at {start}..{end} comes after {before:?} and starts before it"
                    ));
                }
            }
            previous = Some((*start, *end));
        }
    }
    assert!(
        wrong.is_empty(),
        "the form's type lines are not what the checker answered:\n{}",
        wrong.join("\n")
    );
    assert_eq!(
        accepted, ACCEPTED,
        "the cases the compiler accepts moved: {HINT}"
    );
    assert_eq!(
        typed_cases, TYPED_CASES,
        "the cases that carry a type moved: {HINT}"
    );
    assert_eq!(lines, TYPES, "the type lines the form writes moved: {HINT}");
    assert_eq!(
        distinct.len(),
        DISTINCT_TYPES,
        "the distinct types moved: {HINT}"
    );
}

/// The codes a walk with names, scopes, signatures and the item table can decide: the checker in YEV
/// answers these first, and every other code waits for types.
const REACHED: [&str; 22] = [
    "YEV3005", "YEV3010", "YEV3011", "YEV3037", "YEV3043", "YEV3045", "YEV3049", "YEV3059",
    "YEV3064", "YEV3066", "YEV3086", "YEV3092", "YEV3094", "YEV3098", "YEV3125", "YEV3152",
    "YEV3153", "YEV3160", "YEV3161", "YEV3165", "YEV3166", "YEV3167",
];

/// The cases whose every code is one of those, pinned by name: the list the checker in YEV is held to
/// first, and the one the document counts.
const FIRST: [&str; 40] = [
    "a_call_to_a_deprecated_function_is_refused.yev",
    "a_clause_names_the_traits_argument.yev",
    "a_closure_parameter_is_bound_once.yev",
    "a_file_on_its_own_cannot_import.yev",
    "a_guard_whose_else_falls_through_is_refused.yev",
    "a_macro_call_names_a_macro_the_program_declares.yev",
    "a_macro_is_declared_once.yev",
    "a_macro_takes_the_arguments_its_template_uses.yev",
    "a_main_function_beside_statements_is_refused.yev",
    "a_main_function_nothing_calls_is_refused.yev",
    "a_map_literal_of_pairs.yev",
    "a_named_argument_is_refused.yev",
    "a_negative_position_is_refused_when_compiled.yev",
    "a_range_held_by_let_cannot_be_rebound.yev",
    "a_type_carries_one_derive_for_each_comparison.yev",
    "a_type_is_reflected_once.yev",
    "a_type_parameter_without_a_clause_has_no_method.yev",
    "a_use_of_the_deprecated_name_beside_a_shadowing_one_is_refused.yev",
    "an_implementation_of_a_generic_trait_writes_the_element_type.yev",
    "array_position_out_of_range.yev",
    "builtin_case_collision.yev",
    "builtin_function_collision.yev",
    "builtin_struct_collision.yev",
    "builtin_type_name_collision.yev",
    "call_through_a_value_arity_mismatch.yev",
    "case_sensitive_negative.yev",
    "deprecated_is_written_once_on_a_declaration.yev",
    "field_of_a_case.yev",
    "field_of_a_number.yev",
    "let_reassignment.yev",
    "list_held_by_let_cannot_be_rebound.yev",
    "match_on_a_number.yev",
    "match_unknown_case.yev",
    "method_arity_mismatch.yev",
    "method_on_a_value_that_has_no_method.yev",
    "parameter_is_bound_once.yev",
    "the_name_of_a_deprecated_function_may_not_be_passed.yev",
    "trait_method_wrong_signature.yev",
    "tuple_position_out_of_range.yev",
    "undefined_variable.yev",
];

/// The refusals the front end answers before the checker sees the program, pinned: 23 the lexer and
/// 16 the parser.
const FRONT_END: usize = 39;

/// The checker's refusals the checker in YEV does not claim, pinned: 180 of its 220, which is what
/// keeps the first 40 from being read as the checker being done.
const UNCLAIMED: usize = 180;

#[test]
fn the_refusals_the_checker_in_yev_claims_first_are_the_ones_named() {
    let mut first: Vec<String> = Vec::new();
    let mut unclaimed = 0usize;
    let mut front_end = 0usize;
    for path in cases() {
        let codes = reported(&path);
        if codes.is_empty() {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        // A refusal the lexer or the parser makes never reaches the checker, so it is neither claimed
        // nor unclaimed here: the two implementations in YEV already answer those.
        if codes
            .iter()
            .all(|code| code.starts_with("YEV1") || code.starts_with("YEV2"))
        {
            front_end += 1;
        } else if codes.iter().all(|code| REACHED.contains(&code.as_str())) {
            first.push(name);
        } else {
            unclaimed += 1;
        }
    }
    let mut named: Vec<String> = FIRST.iter().map(|name| name.to_string()).collect();
    named.sort();
    let mut found = first.clone();
    found.sort();
    assert_eq!(
        found, named,
        "the cases whose codes a name-and-scope walk can decide are not the ones named"
    );
    assert_eq!(
        front_end, FRONT_END,
        "the refusals the front end makes moved"
    );
    assert_eq!(
        unclaimed, UNCLAIMED,
        "the refusals the checker in YEV does not claim moved"
    );
}
