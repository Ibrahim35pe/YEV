//! The diagnostics documentation and the compiler must agree.
//!
//! `docs/diagnostics.md` is the published list of stable error codes. A code that
//! exists in the compiler and not in the document is an error a programmer cannot
//! look up; a row in the document that no longer exists is a promise the compiler
//! does not keep. A code used twice is the defect that writing the conformance
//! suite found in the lexer, so it is checked here rather than left to review.

use std::collections::BTreeSet;

const SOURCES: [(&str, &str); 15] = [
    ("source.rs", include_str!("../src/source.rs")),
    ("lexer.rs", include_str!("../src/lexer.rs")),
    ("parser.rs", include_str!("../src/parser.rs")),
    ("resolver.rs", include_str!("../src/resolver.rs")),
    ("checker.rs", include_str!("../src/checker.rs")),
    ("derive.rs", include_str!("../src/derive.rs")),
    ("macros.rs", include_str!("../src/macros.rs")),
    ("yir.rs", include_str!("../src/yir.rs")),
    ("yir_eval.rs", include_str!("../src/yir_eval.rs")),
    ("lower.rs", include_str!("../src/lower.rs")),
    ("interp.rs", include_str!("../src/interp.rs")),
    ("project.rs", include_str!("../src/project.rs")),
    ("modules.rs", include_str!("../src/modules.rs")),
    ("link.rs", include_str!("../src/link.rs")),
    ("lib.rs", include_str!("../src/lib.rs")),
];

const DOC: &str = include_str!("../../docs/diagnostics.md");

/// The codes the parts of the specification quote, one per line, in `docs/spec/quoted-codes.txt`.
///
/// The list lives in a data file rather than in this test so that trimming it is a visible change to
/// a file whose header says when it was generated, rather than an edit inside the check that reads
/// it. The file is not the only guard: `FLOORS` below holds, for each part, how many codes it quotes
/// today, so a commit that deletes a paragraph and trims the list in the same change still fails.
const QUOTED_FILE: &str = include_str!("../../docs/spec/quoted-codes.txt");

/// How many codes each part quotes today, as a floor.
///
/// A part may quote more as it grows; quoting fewer means a code left the part, which is either a
/// paragraph deleted or a rule that moved, and both are worth a failing test and a sentence in the
/// commit that does it.
const FLOORS: [(&str, usize); 14] = [
    ("05-projects-modules-and-imports.md", 13),
    ("06-lexical-structure.md", 11),
    ("07-types-and-values.md", 20),
    ("08-functions-and-expressions.md", 3),
    ("09-object-model.md", 15),
    ("10-control-flow-and-patterns.md", 8),
    ("11-memory-and-ownership.md", 7),
    ("12-errors-and-contracts.md", 3),
    ("13-concurrency.md", 29),
    ("14-metaprogramming-and-reflection.md", 16),
    ("16-compiler-and-ir.md", 27),
    ("17-core-and-runtime.md", 1),
    ("20-standard-library.md", 4),
    ("28-risks-and-open-decisions.md", 2),
];

/// The codes `quoted-codes.txt` lists.
fn quoted_codes() -> Vec<String> {
    QUOTED_FILE
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Every `.md` and `.txt` under `docs/spec`, joined, so a code can be looked for in the whole
/// specification rather than in one part.
fn specification_text() -> String {
    fn walk(directory: &std::path::Path, out: &mut String) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
                continue;
            }
            let wanted = matches!(
                path.extension().and_then(|other| other.to_str()),
                Some("md") | Some("txt")
            );
            if wanted {
                out.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
                out.push('\n');
            }
        }
    }
    let mut text = String::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/spec"),
        &mut text,
    );
    text
}

/// The codes the parts quote have to keep being quoted, and every code a part quotes has to be one
/// the document lists.
#[test]
fn the_parts_still_quote_the_codes_they_quote() {
    let spec = specification_text();
    assert!(
        spec.len() > 100_000,
        "the specification was read as {} bytes, so this test would pass on nothing",
        spec.len()
    );
    let documented: BTreeSet<String> = codes_in(DOC).into_iter().collect();
    let quoted: BTreeSet<String> = codes_in(&spec).into_iter().collect();
    let listed = quoted_codes();
    assert!(
        listed.len() > 100,
        "quoted-codes.txt lists {} codes, so this test would pass on an empty list",
        listed.len()
    );
    let missing: Vec<&String> = listed
        .iter()
        .filter(|code| !quoted.contains(*code))
        .collect();
    assert!(
        missing.is_empty(),
        "these codes are quoted by no part any more, and a part that lost one has probably lost the \
         paragraph it was in: {missing:?}"
    );
    let undocumented: Vec<&String> = quoted
        .iter()
        .filter(|code| !documented.contains(*code))
        .collect();
    assert!(
        undocumented.is_empty(),
        "these codes are quoted by a part and are not in docs/diagnostics.md: {undocumented:?}"
    );
    // The floor, per part, so trimming the list in the same commit does not hide a deleted paragraph.
    let mut below = Vec::new();
    for (part, floor) in FLOORS {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/spec")
            .join(part);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let here: BTreeSet<String> = codes_in(&text).into_iter().collect();
        if here.len() < floor {
            below.push(format!("{part}: {} codes, floor {floor}", here.len()));
        }
    }
    assert!(
        below.is_empty(),
        "these parts quote fewer codes than they did when the floor was written: {below:?}"
    );
}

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
            "parser.rs" | "project.rs" | "modules.rs" => '2',
            "resolver.rs" | "checker.rs" | "derive.rs" | "macros.rs" | "link.rs" | "lib.rs" => '3',
            "interp.rs" => '4',
            "yir.rs" | "yir_eval.rs" | "lower.rs" => '5',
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

/// The code groups `docs/diagnostics.md` lists under its section on the code pairs:
/// every code that reports one message, as one set.
fn listed_groups() -> Vec<BTreeSet<String>> {
    let section = DOC
        .split("## The code pairs")
        .nth(1)
        .expect("the document has a section on the code pairs")
        .split("\n## ")
        .next()
        .expect("the section ends");
    let mut groups = Vec::new();
    for line in section.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        // Only the Codes column: the explanation beside it names the codes too, and
        // reading the whole row would let a row pass while its column is incomplete.
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() < 4 {
            continue;
        }
        let codes: BTreeSet<String> = codes_in(cells[2]).into_iter().collect();
        if codes.len() >= 2 {
            groups.push(codes);
        }
    }
    groups
}

#[test]
fn one_message_gets_one_code_except_the_listed_groups() {
    let groups = listed_groups();
    assert!(
        groups.len() >= 4,
        "the table of code pairs lists {} groups; reading it has probably broken",
        groups.len()
    );

    // Every code that reports each message, from every source file.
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

    // The table may not list a group the compiler does not have...
    for group in &groups {
        let matching: Vec<&String> = codes_by_message
            .iter()
            .filter(|(_, codes)| *codes == group)
            .map(|(message, _)| message)
            .collect();
        assert!(
            !matching.is_empty(),
            "the table lists the codes {group:?}, which do not report one message"
        );
    }

    // ...and every message with more than one code has to be one listed group,
    // exactly. A subset is not enough: the last review found a group of three whose
    // table row named two.
    let mut unlisted = Vec::new();
    for (message, codes) in &codes_by_message {
        if codes.len() > 1 && !groups.iter().any(|group| group == codes) {
            unlisted.push(format!("{message:?} is reported by {codes:?}"));
        }
    }
    assert!(
        unlisted.is_empty(),
        "these messages carry a set of codes the table does not list:\n{}",
        unlisted.join("\n")
    );
}

/// The section a code is filed under must be the range its number belongs to.
#[test]
fn a_code_is_filed_under_the_section_of_its_own_range() {
    let mut section: Option<(String, char)> = None;
    let mut wrong = Vec::new();
    for line in DOC.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            section = heading.split_once("(YEV").and_then(|(name, rest)| {
                rest.chars().next().map(|digit| (name.to_string(), digit))
            });
            continue;
        }
        let Some((name, digit)) = &section else {
            continue;
        };
        // Only the table rows are filings; a sentence may name a code from any range.
        if !line.starts_with("| `YEV") {
            continue;
        }
        // A row is filed for the code in its first cell; the note may name a code from
        // any range.
        let Some(code) = line.split('`').nth(1) else {
            continue;
        };
        if code.chars().nth(3) != Some(*digit) {
            wrong.push(format!(
                "{code} is filed under `{name}`, which is the {digit}xxx section"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A retired code stays in the table with the reason it was retired, and nothing raises it again:
/// a language that publishes a code table cannot recycle a number, and a code that vanished would
/// leave a reader of the table at an earlier head with a row they cannot find.
#[test]
fn a_retired_code_says_so_and_is_not_raised() {
    for code in codes_in(DOC) {
        if !DOC.contains(&format!("`{code}` is retired")) {
            continue;
        }
        for (file, source) in SOURCES {
            assert!(
                !codes_in(source).contains(&code),
                "{code} is retired, and {file} raises it again"
            );
        }
    }
    assert!(
        DOC.contains("`YEV3156` is retired"),
        "YEV3156 was retired and its row says so"
    );
}
