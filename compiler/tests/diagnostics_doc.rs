//! The diagnostics documentation and the compiler must agree.
//!
//! `docs/diagnostics.md` is the published list of stable error codes. A code that
//! exists in the compiler and not in the document is an error a programmer cannot
//! look up; a row in the document that no longer exists is a promise the compiler
//! does not keep. A code used twice is the defect that writing the conformance
//! suite found in the lexer, so it is checked here rather than left to review.

use std::collections::BTreeSet;

const SOURCES: [(&str, &str); 5] = [
    ("source.rs", include_str!("../src/source.rs")),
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

/// The first string literal in `text`, which is where a diagnostic's message
/// starts once its code has been read.
fn first_literal(text: &str) -> Option<String> {
    let open = text.find('"')?;
    let mut message = String::new();
    let mut escaped = false;
    for character in text[open + 1..].chars() {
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

/// A message with its format placeholders flattened, so the same format string
/// compares equal to itself whatever the arguments are.
fn flatten_placeholders(message: &str) -> String {
    let mut flat = String::new();
    let mut inside = false;
    for character in message.chars() {
        match character {
            '{' => inside = true,
            '}' => {
                if inside {
                    flat.push_str("{}");
                }
                inside = false;
            }
            other if !inside => flat.push(other),
            _ => {}
        }
    }
    flat
}

/// Every message a code is given in one piece of source, in the order they
/// appear. Reading each occurrence separately is the point: an earlier version
/// of this test looked up the first message for the code and then compared every
/// occurrence against it, so a second, different condition under the same code
/// went unnoticed.
fn messages_for(text: &str, code: &str) -> Vec<String> {
    let mut messages = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..].find(code) {
        // `find` lands inside the code's own string literal, so step over the
        // quote that closes it before reading the message.
        let start = from + offset + code.len();
        let after_code = &text[start..];
        if let Some(close) = after_code.find('"') {
            if let Some(message) = first_literal(&after_code[close + 1..]) {
                messages.push(flatten_placeholders(&message));
            }
            from = start + close + 1;
        } else {
            break;
        }
    }
    messages
}

/// The detector itself has to work, or the test above is decoration.
#[test]
fn two_conditions_under_one_code_are_noticed() {
    let text = r#"
        Diagnostic::new(Phase::Lex, "YEV1003", "one condition", span),
        Diagnostic::new(Phase::Lex, "YEV1003", "a different condition", span),
        Diagnostic::new(Phase::Lex, "YEV1003", format!("one condition {value}"), span),
    "#;
    let messages = messages_for(text, "YEV1003");
    assert_eq!(
        messages,
        vec![
            "one condition".to_string(),
            "a different condition".to_string(),
            "one condition {}".to_string()
        ]
    );
    assert_ne!(messages[0], messages[1], "two conditions are two messages");
    assert_eq!(
        messages[0],
        messages[2].replace(" {}", ""),
        "a format string with arguments is the same condition as the same text"
    );
}

#[test]
fn one_condition_gets_one_code() {
    let mut messages: std::collections::BTreeMap<String, (String, String)> =
        std::collections::BTreeMap::new();
    let mut conflicts = Vec::new();
    for (file, source) in SOURCES {
        let mut seen_here: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        for code in codes_in(source) {
            for message in messages_for(source, &code) {
                // Two uses inside one file must agree with each other...
                if let Some(first) = seen_here.get(&code) {
                    if *first != message {
                        conflicts.push(format!("{code}: {message:?} and {first:?} both in {file}"));
                    }
                } else {
                    seen_here.insert(code.clone(), message.clone());
                }
                // ...and with every other file.
                match messages.get(&code) {
                    Some((seen, seen_in)) if *seen != message => {
                        conflicts.push(format!(
                            "{code}: {message:?} in {file} but {seen:?} in {seen_in}"
                        ));
                    }
                    Some(_) => {}
                    None => {
                        messages.insert(code.clone(), (message, file.to_string()));
                    }
                }
            }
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
            "source.rs" | "lexer.rs" => '1',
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

/// The code pairs `docs/diagnostics.md` lists under its cross-phase section.
fn listed_pairs() -> Vec<(String, String)> {
    let section = DOC
        .split("## The code pairs")
        .nth(1)
        .expect("the document has a section on the code pairs")
        .split("\n## ")
        .next()
        .expect("the section ends");
    let mut pairs = Vec::new();
    for line in section.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let codes: Vec<String> = codes_in(line);
        if codes.len() >= 2 {
            pairs.push((codes[0].clone(), codes[1].clone()));
        }
    }
    pairs
}

#[test]
fn the_cross_phase_table_lists_the_pairs_the_compiler_has() {
    let pairs = listed_pairs();
    assert!(
        pairs.len() >= 4,
        "the cross-phase table lists {} pairs; parsing it has probably broken",
        pairs.len()
    );

    // One message, one code: collect every code that reports each message.
    let mut codes_by_message: std::collections::BTreeMap<String, BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for (_, source) in SOURCES {
        for code in codes_in(source) {
            for message in messages_for(source, &code) {
                codes_by_message
                    .entry(message)
                    .or_default()
                    .insert(code.clone());
            }
        }
    }

    let mut unlisted = Vec::new();
    for (message, codes) in codes_by_message {
        if codes.len() < 2 {
            continue;
        }
        let covered = pairs
            .iter()
            .all(|(first, second)| codes.contains(first) && codes.contains(second))
            || codes.iter().all(|code| {
                pairs
                    .iter()
                    .any(|(first, second)| code == first || code == second)
            });
        if !covered {
            unlisted.push(format!("{message:?} is reported by {codes:?}"));
        }
    }
    assert!(
        unlisted.is_empty(),
        "one condition, one code, except the pairs the document lists; these are unlisted:\n{}",
        unlisted.join("\n")
    );
}
