//! What a rename changes, and what it refuses to change.
//!
//! A rename is the references of a name plus three checks on the new name. The checks are the part
//! worth testing: a rename that quietly changes which binding a line means looks successful, so the
//! capture case refuses rather than performing it.

use yev::lsp;
use yev::resolver::resolve_with_record;
use yev::source::Source;

fn record_of(text: &str) -> yev::resolver::Record {
    let source = Source::new("rename.yev", text);
    let tokens = yev::lexer::tokenize(&source).expect("the case lexes");
    let program = yev::parser::parse(tokens).expect("the case parses");
    resolve_with_record(&program).expect("the case resolves")
}

/// The offset of the `nth` (0-based) occurrence of `needle`, inside the word.
fn at(text: &str, needle: &str, nth: usize) -> usize {
    let mut from = 0;
    for _ in 0..=nth {
        let found = text[from..]
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` does not appear {} times", nth + 1));
        from += found + 1;
    }
    from - 1
}

const SHADOWED: &str =
    "fn f() -> Int64 {\n    let a = 1;\n    let g = 2;\n    return a;\n}\n\nprint(f());\n";

#[test]
fn a_rename_changes_the_binding_and_its_uses_and_nothing_else() {
    let text = SHADOWED;
    let record = record_of(text);
    let renaming = lsp::rename(&record, at(text, "a", 0), "answer").expect("the rename is allowed");
    assert_eq!(renaming.from, "a");
    assert_eq!(
        renaming.places.len(),
        2,
        "the binding is declared once and read once: {:?}",
        renaming.places
    );
}

#[test]
fn a_shadowed_name_renames_only_the_binding_that_was_asked_for() {
    let text = "fn f() -> Int64 {\n    let a = 1;\n    if (a > 0) {\n        let a = 2;\n        print(a);\n    }\n    return a;\n}\n\nprint(f());\n";
    let record = record_of(text);
    let outer =
        lsp::rename(&record, at(text, "a", 0), "count").expect("the outer rename is allowed");
    let inner =
        lsp::rename(&record, at(text, "a", 3), "other").expect("the inner rename is allowed");
    assert_eq!(
        outer.places.len(),
        3,
        "the outer binding is declared once and read twice: {:?}",
        outer.places
    );
    assert_eq!(
        inner.places.len(),
        2,
        "the inner binding is declared once and read once: {:?}",
        inner.places
    );
    for place in &outer.places {
        assert!(
            !inner.places.contains(place),
            "the two bindings share a place, so one rename would change the other's lines"
        );
    }
}

#[test]
fn a_rename_that_would_capture_is_refused() {
    let text = "fn f() -> Int64 {\n    let a = 1;\n    let b = 2;\n    print(a);\n    return b;\n}\n\nprint(f());\n";
    let record = record_of(text);
    let refused = lsp::rename(&record, at(text, "a", 0), "b");
    let message = refused.expect_err("renaming onto a live name is refused");
    assert!(
        message.contains("already names something"),
        "the refusal does not say why: {message}"
    );
}

#[test]
fn a_word_the_language_keeps_for_itself_is_not_a_name() {
    let text = SHADOWED;
    let record = record_of(text);
    for word in ["let", "return", "when", "struct"] {
        let refused = lsp::rename(&record, at(text, "a", 0), word);
        assert!(
            refused.is_err(),
            "`{word}` was accepted as a name: {:?}",
            refused.map(|renaming| renaming.places.len())
        );
    }
}

#[test]
fn a_new_name_that_is_not_a_name_is_refused_before_anything_is_written() {
    let text = SHADOWED;
    let record = record_of(text);
    for bad in ["2bad", "a b", "a\"b", "a\nb", "", "a-b"] {
        let refused = lsp::rename(&record, at(text, "a", 0), bad);
        assert!(refused.is_err(), "`{bad}` was accepted as a name");
    }
}

#[test]
fn a_position_that_names_nothing_is_refused() {
    let text = SHADOWED;
    let record = record_of(text);
    // The `1` literal, and the `fn` keyword.
    let refused = lsp::rename(&record, at(text, "1", 0), "one");
    assert!(refused.is_err(), "a literal was treated as a name");
    let refused = lsp::rename(&record, at(text, "fn", 0), "def");
    assert!(refused.is_err(), "a keyword was treated as a name");
}
