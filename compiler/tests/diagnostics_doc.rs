//! The diagnostics documentation and the compiler must agree.
//!
//! `docs/diagnostics.md` is the published list of stable error codes. A code that
//! exists in the compiler and not in the document is an error a programmer cannot
//! look up; a row in the document that no longer exists is a promise the compiler
//! does not keep. A code used twice is the defect that writing the conformance
//! suite found in the lexer, so it is checked here rather than left to review.

use std::collections::BTreeSet;

const SOURCES: [(&str, &str); 4] = [
    ("lexer.rs", include_str!("../src/lexer.rs")),
    ("parser.rs", include_str!("../src/parser.rs")),
    ("resolver.rs", include_str!("../src/resolver.rs")),
    ("interp.rs", include_str!("../src/interp.rs")),
];

const DOC: &str = include_str!("../../docs/diagnostics.md");

/// Every `YEVnnnn` in a piece of text.
fn codes_in(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut codes = Vec::new();
    let mut i = 0;
    while i + 7 <= bytes.len() {
        if &bytes[i..i + 3] == b"YEV" && bytes[i + 3..i + 7].iter().all(u8::is_ascii_digit) {
            codes.push(text[i..i + 7].to_string());
            i += 7;
        } else {
            i += 1;
        }
    }
    codes
}

#[test]
fn every_code_the_compiler_raises_is_documented() {
    let documented: BTreeSet<String> = codes_in(DOC).into_iter().collect();
    let mut missing = Vec::new();
    for (file, source) in SOURCES {
        for code in codes_in(source) {
            if !documented.contains(&code) {
                missing.push(format!("{code} (in {file})"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "these codes are not documented in docs/diagnostics.md: {}",
        missing.join(", ")
    );
}

#[test]
fn every_documented_code_still_exists() {
    let mut in_compiler: BTreeSet<String> = BTreeSet::new();
    for (_, source) in SOURCES {
        in_compiler.extend(codes_in(source));
    }
    let mut stale = Vec::new();
    for code in codes_in(DOC) {
        // A retired code is documented on purpose, in a sentence that says so.
        if !in_compiler.contains(&code) && !DOC.contains(&format!("`{code}` is retired")) {
            stale.push(code);
        }
    }
    assert!(
        stale.is_empty(),
        "docs/diagnostics.md lists codes the compiler does not raise: {}",
        stale.join(", ")
    );
}

/// The message that follows a code in the source, so two uses of one code can be
/// compared: the same code may sit on two code paths that report one condition,
/// but never on two different conditions.
fn message_after(text: &str, code: &str) -> Option<String> {
    let start = text.find(code)? + code.len();
    let rest = &text[start..];
    let open = rest.find('"')?;
    let mut message = String::new();
    let mut escaped = false;
    for character in rest[open + 1..].chars() {
        if escaped {
            message.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            return Some(message);
        } else {
            message.push(character);
        }
    }
    None
}

#[test]
fn one_condition_gets_one_code() {
    let mut messages: std::collections::BTreeMap<String, (String, String)> =
        std::collections::BTreeMap::new();
    let mut conflicts = Vec::new();
    for (file, source) in SOURCES {
        let mut from = 0;
        while let Some(found) = source[from..].find("YEV").map(|offset| from + offset) {
            if found + 7 > source.len() {
                break;
            }
            let code = &source[found..found + 7];
            if !code[3..]
                .chars()
                .all(|character| character.is_ascii_digit())
            {
                from = found + 3;
                continue;
            }
            if let Some(message) = message_after(source, code) {
                match messages.get(code) {
                    Some((seen, seen_in)) if *seen != message => {
                        conflicts.push(format!(
                            "{code}: {message:?} in {file} but {seen:?} in {seen_in}"
                        ));
                    }
                    Some(_) => {}
                    None => {
                        messages.insert(code.to_string(), (message, file.to_string()));
                    }
                }
            }
            from = found + 7;
        }
    }
    assert!(
        conflicts.is_empty(),
        "one condition, one code; these codes report two different messages:\n{}",
        conflicts.join("\n")
    );
}

#[test]
fn every_code_carries_its_phase_prefix() {
    for (file, source) in SOURCES {
        let expected = match file {
            "lexer.rs" => '1',
            "parser.rs" => '2',
            "resolver.rs" => '3',
            "interp.rs" => '4',
            other => panic!("unknown source {other}"),
        };
        for code in codes_in(source) {
            assert_eq!(
                code.chars().nth(3),
                Some(expected),
                "{code} is raised in {file}, which must use the {expected}xxx range"
            );
        }
    }
}
