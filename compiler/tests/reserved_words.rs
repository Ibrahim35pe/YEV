//! The reserved-word list of part 06 §6.2, held against the specification.
//!
//! Part 06 YEV-LEX-08 says the list is fixed before release 1.0, and YEV-LEX-09
//! says a new reserved word must not break a valid program. Neither is a property
//! of one program, so neither can be a conformance case: they are properties of
//! the compiler's vocabulary. This test is where they are checked. It reads the
//! specification's own table and fails if the compiler's list differs from it in
//! either direction, so a word added to one side and not the other is a red test
//! rather than a program that stops compiling later.

use std::collections::BTreeSet;

use yev::lexer::reserved_words;
use yev::token::TokenKind;
use yev::Source;

/// The words part 06 §6.2 lists, read from the specification itself.
fn words_in_part_06() -> BTreeSet<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/spec/06-lexical-structure.md"
    );
    let text = std::fs::read_to_string(path).expect("part 06 is readable");
    let section = text
        .split("## 6.2")
        .nth(1)
        .expect("part 06 has a section 6.2")
        .split("## 6.3")
        .next()
        .expect("section 6.2 ends before 6.3");
    let mut words = BTreeSet::new();
    let mut rest = section;
    while let Some(open) = rest.find('`') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('`') else { break };
        let word = &after[..close];
        if !word.is_empty() && word.chars().all(|character| character.is_alphabetic()) {
            words.insert(word.to_string());
        }
        rest = &after[close + 1..];
    }
    words
}

#[test]
fn the_reserved_list_matches_part_06_section_6_2() {
    let stated = words_in_part_06();
    let compiler: BTreeSet<String> = reserved_words()
        .iter()
        .map(|word| word.to_string())
        .collect();
    assert!(!stated.is_empty(), "part 06 §6.2 lists no words");
    let missing: Vec<&String> = stated.difference(&compiler).collect();
    assert!(
        missing.is_empty(),
        "part 06 reserves words the compiler does not: {missing:?}"
    );
    let extra: Vec<&String> = compiler.difference(&stated).collect();
    assert!(
        extra.is_empty(),
        "the compiler reserves words part 06 does not: {extra:?}"
    );
}

#[test]
fn a_reserved_word_cannot_be_a_name() {
    let mut checked = 0;
    for word in reserved_words() {
        if TokenKind::keyword(word).is_some() {
            // An implemented keyword is rejected by the parser as a statement
            // start; the reserved-for-later words are rejected by the lexer.
            continue;
        }
        let source = Source::new("reserved.yev", format!("let {word} = 1;"));
        let error =
            yev::lexer::tokenize(&source).expect_err(&format!("`{word}` was accepted as a name"));
        // `sealed` has a message of its own, because it moves to the phase that brings
        // modules rather than waiting for a later build of this one (part 09 YEV-OBJ-14).
        let wanted = if word == "sealed" {
            "YEV1025"
        } else {
            "YEV1010"
        };
        assert_eq!(
            error.code, wanted,
            "`{word}` is rejected with {} instead of {wanted}",
            error.code
        );
        assert!(
            error.message.contains(word),
            "the diagnostic for `{word}` does not name it: {}",
            error.message
        );
        checked += 1;
    }
    // The count comes from the specification rather than from a number written here: every
    // word part 06 §6.2 lists that is not an implemented keyword has to be refused as a name,
    // so a word that stops being checked fails this test instead of sitting under a floor.
    let expected = words_in_part_06()
        .into_iter()
        .filter(|word| TokenKind::keyword(word).is_none())
        .count();
    assert_eq!(
        checked, expected,
        "{checked} reserved words were checked and part 06 §6.2 lists {expected} that are not keywords"
    );
}
