//! What the checker does with more than one mistake.
//!
//! The walk used to stop at the first error, so a file with three independent mistakes took three
//! builds to fix and a mistake used five times could look like five. These tests hold the two
//! behaviours that replaced it: independent mistakes are all reported, and one mistake is reported
//! once however many expressions it reaches.

use yev::source::Source;

fn errors(text: &str) -> Vec<yev::Diagnostic> {
    match yev::compile_reporting(&Source::new("test.yev", text)) {
        Ok(_) => Vec::new(),
        Err(errors) => errors,
    }
}

#[test]
fn two_independent_mistakes_report_two() {
    let found = errors(
        "fn f() -> Int64 {\n    let a: Int64 = \"text\";\n    let b: Int64 = true;\n    return 1;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        found.len(),
        2,
        "the walk reported {} of the two mistakes: {:?}",
        found.len(),
        found.iter().map(|d| d.code).collect::<Vec<_>>()
    );
    assert!(
        found.iter().all(|diagnostic| diagnostic.code == "YEV3016"),
        "the two are not both type mismatches: {:?}",
        found.iter().map(|d| d.code).collect::<Vec<_>>()
    );
    assert_ne!(
        found[0].span.start, found[1].span.start,
        "both are reported at the same place, so the second statement was not the one reported"
    );
}

#[test]
fn two_mistakes_in_two_functions_report_two() {
    let found = errors(
        "fn f() -> Int64 {\n    let a: Int64 = \"text\";\n    return 1;\n}\n\nfn g() -> Int64 {\n    let b: Int64 = true;\n    return 2;\n}\n\nprint(f());\nprint(g());\n",
    );
    assert_eq!(
        found.len(),
        2,
        "a mistake in one function hid the mistake in the next: {:?}",
        found.iter().map(|d| d.code).collect::<Vec<_>>()
    );
}

#[test]
fn one_mistake_used_five_times_reports_one() {
    let found = errors(
        "fn f() -> Int64 {\n    let a: Int64 = \"text\";\n    let b = a + a + a + a + a;\n    print(b);\n    return 1;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        found.len(),
        1,
        "the one mistake was reported {} times: {:?}",
        found.len(),
        found.iter().map(|d| d.code).collect::<Vec<_>>()
    );
    assert_eq!(found[0].code, "YEV3016");
}

#[test]
fn a_name_whose_value_failed_is_not_an_undefined_name() {
    let found = errors(
        "fn f() -> Int64 {\n    let a: Int64 = 1 + true;\n    print(a);\n    return 1;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        found.len(),
        1,
        "a binding whose initialiser failed was reported again where it is used: {:?}",
        found.iter().map(|d| d.code).collect::<Vec<_>>()
    );
    assert!(
        found.iter().all(|diagnostic| diagnostic.code != "YEV3005"),
        "a name whose value failed was read as a name the program never wrote: {:?}",
        found.iter().map(|d| d.code).collect::<Vec<_>>()
    );
}

#[test]
fn an_error_never_satisfies_a_written_annotation() {
    let found = errors(
        "fn f() -> Int64 {\n    let a: Int64 = 1 + true;\n    let b: Int64 = a;\n    return 1;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        found.len(),
        2,
        "an annotation was satisfied by an expression whose check failed: {:?}",
        found.iter().map(|d| d.code).collect::<Vec<_>>()
    );
    assert_eq!(
        found[0].code, "YEV3016",
        "the first mistake is not the one that was made"
    );
    assert_ne!(
        found[0].span.start, found[1].span.start,
        "the annotation was not reported where it is written"
    );
}
