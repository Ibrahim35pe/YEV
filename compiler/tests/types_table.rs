//! The table of expression types (`yev typetable`), held over the corpus.
//!
//! A lowering written against the tree and the source has no way to ask what type an expression
//! has: the tree prints where an expression is, not what it is. This is the third input - one line
//! an expression, the range it covers and the type the checker gave it - and it holds the property
//! the lowering leans on: one range names one expression, so a type read by range is that
//! expression's type and not another's.

#[path = "common/mod.rs"]
mod common;

use std::path::PathBuf;

use yev::source::Source;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 550;

/// The cases the checker accepts, pinned: the table is only written for a program that compiled, so
/// a case that starts or stops compiling moves how much of the corpus the guard below covers.
const CHECKED: usize = 291;

/// The cases where one range is recorded twice, and how many ranges in each.
///
/// Every one of them uses `@derive`, and that is the reason: the function a derive writes is
/// generated source whose ranges are the template's, so the derived body records a range the
/// declaration it was written from already recorded. The test asserts that reason rather than
/// stating it - each case below must contain a `@derive` - and requires every other case to have
/// none, so a hand-written collision fails here instead of reaching a lowering.
const SHARED: [(&str, usize); 4] = [
    ("a_derived_equal_compares_every_field.yev", 3),
    ("a_derived_equal_is_a_method_of_the_type_that_asked.yev", 2),
    ("a_plain_struct_before_a_derived_one.yev", 1),
    ("a_plain_struct_between_two_derived_ones.yev", 2),
];

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// No range names two expressions, over every case the checker accepts.
///
/// This is the measurement that made the table worth building, written as a guard: the day a range
/// covers two expressions - a generic body checked at two types, say - this fails with the case and
/// the range rather than a lowering quietly reading the wrong one.
#[test]
fn no_range_names_two_expressions() {
    let mut checked = 0usize;
    let mut shared: Vec<(String, usize)> = Vec::new();
    let mut derived: Vec<String> = Vec::new();
    for path in cases() {
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        let source = Source::new("case.yev", &text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        checked += 1;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let count = compiled.checked().shared_spans.len();
        if count > 0 {
            shared.push((name.clone(), count));
            if text.contains("@derive") {
                derived.push(name);
            }
        }
    }
    assert_eq!(checked, CHECKED, "the cases the checker accepts");
    assert_eq!(CASES, cases().len(), "the corpus is the corpus");
    let found: Vec<(&str, usize)> = shared.iter().map(|(name, n)| (name.as_str(), *n)).collect();
    assert_eq!(
        found, SHARED,
        "the cases where one range names two expressions"
    );
    assert_eq!(
        derived.len(),
        SHARED.len(),
        "every case where a range is recorded twice is one a `@derive` wrote: {derived:?}"
    );
}

/// The table answers the type an instruction needs and the tree does not carry.
///
/// `get(m, "a")` is the case: the form writes `map_get 3f496e743634`, and `?Int64` appears nowhere
/// in the tree - not on the call, not on the map. The table has it at the call's own range, and the
/// map literal's type is spelled the way the local line spells it, with the space a generic type is
/// written with.
#[test]
fn the_table_answers_a_type_the_tree_does_not_carry() {
    let text = "let m: Map<String, Int64> = [\"a\": 1];\nprint(get(m, \"a\") ?? 0);\n";
    let source = Source::new("table.yev", text);
    let compiled = yev::compile(&source).expect("the program compiles");
    let written = yev::check_form::write_all_types(compiled.checked());
    assert!(
        written.contains("type 44..55 3f496e743634\n"),
        "the call's own range answers ?Int64:\n{written}"
    );
    assert!(
        written.contains("type 28..36 4d61703c537472696e672c20496e7436343e\n"),
        "the map literal answers the type the local line writes:\n{written}"
    );
}
