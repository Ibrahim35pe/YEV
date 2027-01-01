//! The diagnostics documentation and the compiler must agree.
//!
//! `docs/diagnostics.md` is the published list of stable error codes. A code that
//! exists in the compiler and not in the document is an error a programmer cannot
//! look up; a row in the document that no longer exists is a promise the compiler
//! does not keep. A code used twice is the defect that writing the conformance
//! suite found in the lexer, so it is checked here rather than left to review.

use std::collections::BTreeSet;

const SOURCES: [(&str, &str); 21] = [
    ("source.rs", include_str!("../src/source.rs")),
    ("elf.rs", include_str!("../src/elf.rs")),
    ("linker.rs", include_str!("../src/linker.rs")),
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
    ("lint.rs", include_str!("../src/lint.rs")),
    ("yma.rs", include_str!("../src/yma.rs")),
    ("lib.rs", include_str!("../src/lib.rs")),
    ("test_runner.rs", include_str!("../src/test_runner.rs")),
    ("release.rs", include_str!("../src/release.rs")),
];

/// The back end's own source. It raises `YEV5029` for a run that exhausts its arena, and that code is
/// documented like the rest, but its faults are sentences a compiled program prints rather than
/// diagnostics the compiler reports, so it is read for the codes it raises and nothing else.
const BACK_END: &str = include_str!("../src/native.rs");

const DOC: &str = include_str!("../../docs/diagnostics.md");

/// The codes each part of the specification quotes, in `docs/spec/quoted-codes.txt`.
///
/// The list lives in a data file rather than in this test so that trimming it is a visible change to
/// a file whose header says when it was generated, and it is a floor per part rather than a count:
/// a code listed for a part has to stay quoted by that part, so a deleted paragraph names the codes
/// it took with it. The file and the parts have to agree exactly, in both directions, so a floor
/// cannot be lowered without the file changing, and a part cannot gain a code without the file
/// changing either.
const QUOTED_FILE: &str = include_str!("../../docs/spec/quoted-codes.txt");

/// Every part of the specification: the `.md` files under `docs/spec`, by name, in order.
///
/// The list is read from the directory rather than from `quoted-codes.txt`, so a part with no line
/// in that file is a part the test notices instead of a part with no floor: a line deleted from the
/// data file used to mean "this part is not checked", which is the one thing it must not mean.
fn parts() -> Vec<String> {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/spec");
    let mut parts: Vec<String> = std::fs::read_dir(&directory)
        .expect("the specification directory is there")
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?.to_string();
            (path.extension().and_then(|other| other.to_str()) == Some("md")).then_some(name)
        })
        .collect();
    parts.sort();
    parts
}

/// The data file the specification's quotes generate, byte for byte.
///
/// This is the snapshot `quoted-codes.txt` has to be: the header, then one line per part with the
/// codes it quotes, sorted. A paragraph deleted with the codes it quoted taken out of the data file
/// as well is a change to both and a reviewer sees it in the diff; a paragraph deleted without them
/// is a change to one, and this comparison names the codes that went missing.
fn generated(parts: &[String]) -> String {
    let mut out = String::from(
        "# The codes each file of the specification quotes, one line per file.\n\
         # Generated from docs/spec, never edited by hand: run\n\
         #   YEV_BLESS=1 cargo test --test diagnostics_doc the_quoted_codes_file\n\
         # to write it. A code that stops being quoted is usually a paragraph that was deleted\n\
         # rather than edited, so the test regenerates this file and compares it with what is here,\n\
         # and a code that went missing is named in the diff. A commit that moves this file says\n\
         # which codes left and why.\n",
    );
    for part in parts {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/spec")
            .join(part);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let codes: BTreeSet<String> = codes_in(&text).into_iter().collect();
        out.push_str(part);
        for code in codes {
            out.push(' ');
            out.push_str(&code);
        }
        out.push('\n');
    }
    out
}

/// The floors: each part, and the codes it quotes.
fn floors() -> Vec<(String, BTreeSet<String>)> {
    QUOTED_FILE
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split_whitespace();
            let part = fields.next().expect("a line names a part").to_string();
            let codes: BTreeSet<String> = fields.map(str::to_string).collect();
            (part, codes)
        })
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
            // `quoted-codes.txt` is the data this test reads, not part of the specification: reading
            // it as specification would let it vouch for itself.
            let is_data = path
                .file_name()
                .and_then(|other| other.to_str())
                .is_some_and(|name| name == "quoted-codes.txt");
            if wanted && !is_data {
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
    let floors = floors();
    let parts = parts();
    assert!(
        parts.len() >= 10,
        "the specification has {} parts, so this test would pass on an empty directory",
        parts.len()
    );
    let listed: BTreeSet<&String> = floors.iter().map(|(part, _)| part).collect();
    let without: Vec<&String> = parts.iter().filter(|part| !listed.contains(part)).collect();
    assert!(
        without.is_empty(),
        "these parts have no line in docs/spec/quoted-codes.txt, and a part with no line is a part \
         nothing holds to its codes: {without:?}"
    );
    // Each part quotes exactly the codes the file lists for it, in both directions: a code the part
    // stopped quoting fails, and a code the part quotes that the file does not list for it fails, so
    // a deleted paragraph cannot be hidden by trimming the file or by another part quoting the code.
    let mut wrong = Vec::new();
    for (part, listed) in &floors {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/spec")
            .join(part);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let here: BTreeSet<String> = codes_in(&text).into_iter().collect();
        for code in listed.difference(&here) {
            wrong.push(format!("{part}: {code} is listed and no longer quoted"));
        }
        for code in here.difference(listed) {
            wrong.push(format!("{part}: {code} is quoted and not listed"));
        }
    }
    assert!(
        wrong.is_empty(),
        "these files and docs/spec/quoted-codes.txt disagree, and a file that lost a paragraph is \
         the usual reason: {wrong:?}"
    );
    // Every code a part quotes is one the document lists.
    let undocumented: Vec<&String> = quoted
        .iter()
        .filter(|code| !documented.contains(*code))
        .collect();
    assert!(
        undocumented.is_empty(),
        "these codes are quoted by a part and are not in docs/diagnostics.md: {undocumented:?}"
    );
}

#[test]
fn the_quoted_codes_file_is_what_the_specification_quotes() {
    let parts = parts();
    let expected = generated(&parts);
    // One command regenerates the file, so it is never hand-edited: the header names this one.
    if std::env::var_os("YEV_BLESS").is_some() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/spec/quoted-codes.txt");
        std::fs::write(&path, &expected).expect("the data file is writable");
        return;
    }
    if expected == QUOTED_FILE {
        return;
    }
    // Name what moved, per part, so the failure is the diff a reader needs rather than two walls of
    // text: a code that stopped being quoted and a code that started.
    let before: std::collections::BTreeMap<String, BTreeSet<String>> =
        floors().into_iter().collect();
    let mut moved = Vec::new();
    for part in &parts {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/spec")
            .join(part);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let now: BTreeSet<String> = codes_in(&text).into_iter().collect();
        let then = before.get(part).cloned().unwrap_or_default();
        for code in then.difference(&now) {
            moved.push(format!("{part}: {code} is no longer quoted"));
        }
        for code in now.difference(&then) {
            moved.push(format!("{part}: {code} is quoted and not in the file"));
        }
    }
    assert!(
        moved.is_empty(),
        "docs/spec/quoted-codes.txt is not what the specification generates: {moved:?}"
    );
    panic!(
        "docs/spec/quoted-codes.txt differs from what the specification generates in its header or \
         order, and no code moved: write it with `YEV_BLESS=1 cargo test --test diagnostics_doc \
         the_quoted_codes_file`"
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
    in_compiler.extend(codes_in(BACK_END));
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
            "source.rs" | "lexer.rs" | "test_runner.rs" => '1',
            "parser.rs" | "project.rs" | "modules.rs" => '2',
            "resolver.rs" | "checker.rs" | "derive.rs" | "macros.rs" | "link.rs" | "lib.rs" => '3',
            "interp.rs" => '4',
            "yir.rs" | "yir_eval.rs" | "lower.rs" => '5',
            "yma.rs" | "elf.rs" | "linker.rs" | "release.rs" => '6',
            "lint.rs" => '7',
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

/// Every row says which modules raise its code, and the column is what the source says.
///
/// The column was added because a code's meaning and the module that raises it were only ever
/// adjacent in prose: `YEV5034` was documented twice, once for a file larger than a run's bytes and
/// once for a file a run cannot open, and the second meaning was a different module's sentence. A
/// column that has to name the module makes that visible - one code, two rows, two modules - and
/// this test is the check: the cell is exactly the set of `compiler/src` files whose text names the
/// code, or `none` for a code that is retired and raised nowhere.
///
/// The scan is textual, the same `codes_in` the other guards use, so a file that names a code in a
/// comment counts as naming it. That is the property this can check; which module *raises* a code
/// through a constant is a question a text scan cannot answer, and the rows that matter for that
/// are held by the tests beside the code.
#[test]
fn every_row_says_which_modules_raise_its_code() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sources: Vec<(String, String)> = Vec::new();
    for entry in std::fs::read_dir(&directory).expect("the compiler's source is readable") {
        let path = entry.expect("a directory entry").path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .expect("a file name")
            .to_string();
        sources.push((name, std::fs::read_to_string(&path).expect("a source file")));
    }
    sources.sort();
    assert!(
        sources.len() > 20,
        "the compiler's source was not read: {sources:?}"
    );
    let mut wrong: Vec<String> = Vec::new();
    for line in DOC.lines() {
        let Some(rest) = line.strip_prefix("| <a id=\"yev") else {
            continue;
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let code = format!("YEV{digits}");
        let cells: Vec<&str> = line.split('|').collect();
        // `| code | message | notes | raised by |` splits into a leading empty cell and a trailing
        // one, so the column this test reads is the second from the end.
        let Some(cell) = cells.iter().rev().nth(1) else {
            wrong.push(format!("{code}: the row has no raised-by cell"));
            continue;
        };
        let named: Vec<String> = cell
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect();
        let mut expected: Vec<String> = sources
            .iter()
            .filter(|(_, text)| codes_in(text).contains(&code))
            .map(|(name, _)| name.clone())
            .collect();
        expected.sort();
        if named != expected {
            wrong.push(format!(
                "{code}: the row says {named:?}, the source says {expected:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "these rows name a different module than the one that names the code:\n  {}",
        wrong.join("\n  ")
    );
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

/// The directory the compiler's own source is in.
fn source_directory() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every code a source file raises outside its tests, and the file it is in.
///
/// A file's own `#[cfg(test)]` region is cut before the codes are read: a test that builds a diagnostic
/// to render it names a code that nothing raises, and `diagnostic.rs` has one. Reading the directory
/// rather than a list is the point - a list of files is how two codes came to be checked in neither
/// direction.
fn raised_codes() -> std::collections::BTreeMap<String, Vec<String>> {
    let mut found: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let entries = std::fs::read_dir(source_directory()).expect("the source directory is readable");
    for entry in entries {
        let path = entry.expect("an entry").path();
        if path.extension().map_or(true, |extension| extension != "rs") {
            continue;
        }
        let mut text = std::fs::read_to_string(&path).expect("a source file is readable");
        without_tests(&mut text);
        let name = path
            .file_name()
            .expect("a file name")
            .to_string_lossy()
            .into_owned();
        let mut codes: Vec<String> = Vec::new();
        let bytes = text.as_bytes();
        let mut at = 0;
        while let Some(offset) = text[at..].find("YEV") {
            let start = at + offset;
            if start + 7 <= bytes.len() {
                let code = &text[start..start + 7];
                if code[3..].bytes().all(|byte| byte.is_ascii_digit()) {
                    codes.push(code.to_string());
                }
            }
            at = start + 3;
        }
        if !codes.is_empty() {
            found.insert(name, codes);
        }
    }
    found
}

/// A code a reader sees in a terminal has a row to look it up in, and a row exists only for a code the
/// compiler raises or a code retired on purpose.
#[test]
fn every_code_the_compiler_raises_has_a_row_to_look_it_up_in() {
    let doc = DOC;
    let raised = raised_codes();
    let mut missing = Vec::new();
    for (file, codes) in &raised {
        for code in codes {
            let anchor = format!("<a id=\"{}\"></a>", code.to_lowercase());
            if !doc.contains(&anchor) {
                missing.push(format!("{code} ({file})"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "these codes are raised and no row carries their anchor: {missing:?}"
    );

    // The other direction: a row nothing can reach is a promise the compiler does not keep, unless the
    // row says the code is retired - the document's own rule that a retired code stays listed.
    let mut unreachable = Vec::new();
    for line in doc.lines() {
        let Some(start) = line.find("<a id=\"yev") else {
            continue;
        };
        let rest = &line[start + "<a id=\"".len()..];
        let Some(end) = rest.find('"') else {
            continue;
        };
        let code = rest[..end].to_uppercase();
        let is_raised = raised.values().flatten().any(|raised| *raised == code);
        let is_retired = line.contains("is retired");
        if !is_raised && !is_retired {
            unreachable.push(code);
        }
    }
    assert!(
        unreachable.is_empty(),
        "these rows name codes the compiler does not raise and do not say they are retired: {unreachable:?}"
    );
}

/// Whether a text writes a code of its own, `YEV` and four digits, rather than passing one through.
fn names_a_code(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(offset) = text[at..].find("YEV") {
        let start = at + offset;
        if start + 7 <= bytes.len() && bytes[start + 3..start + 7].iter().all(u8::is_ascii_digit) {
            return true;
        }
        at = start + 3;
    }
    false
}

/// Remove the test module from a source file's text, and nothing else.
///
/// Cutting at the first `#[cfg(test)]` to the end of the file hid a diagnostic written after a test
/// module - `token.rs` has one - from both directions of the check. This removes the attribute and the
/// block it is on, by counting braces from the block's opening one, so code below it is still read.
fn without_tests(text: &mut String) {
    let Some(attribute) = text.find("#[cfg(test)]") else {
        return;
    };
    let Some(open) = text[attribute..].find('{').map(|at| attribute + at) else {
        return;
    };
    let mut depth = 0usize;
    for (offset, character) in text[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    text.replace_range(attribute..open + offset + 1, "");
                    return;
                }
            }
            _ => {}
        }
    }
}

/// A source file that raises a diagnostic is a file this test reads: the list cannot fall behind
/// silently.
///
/// The test asks for a file that both builds a diagnostic and names a code, not for the text of a code
/// alone: three files name codes in prose - `diagnostic.rs` in the renderer's own doc comment,
/// `format.rs` and `token.rs` where a comment says which code refuses a file - and none of them raises
/// one; and `main.rs` builds the linter's diagnostics from codes `lint.rs` owns.
#[test]
fn every_source_file_that_raises_a_diagnostic_is_one_this_test_reads() {
    let listed: BTreeSet<String> = SOURCES
        .iter()
        .map(|(name, _)| (*name).to_string())
        .chain(std::iter::once("native.rs".to_string()))
        // The AArch64 back end raises YEV6033 for a displacement its `adr` cannot reach, so it is a
        // file with codes of its own and this test reads its rows too.
        .chain(std::iter::once("native_arm64.rs".to_string()))
        // The assembler's parser names YEV6016 where it explains what a numeric local label that
        // finds no target does, so it is a file with codes of its own and this test reads its rows.
        .chain(std::iter::once("aarch64.rs".to_string()))
        .collect();
    let entries = std::fs::read_dir(source_directory()).expect("the source directory is readable");
    let mut unlisted = Vec::new();
    for entry in entries {
        let path = entry.expect("an entry").path();
        if path.extension().map_or(true, |extension| extension != "rs") {
            continue;
        }
        let mut text = std::fs::read_to_string(&path).expect("a source file is readable");
        if let Some(cut) = text.find("#[cfg(test)]") {
            text.truncate(cut);
        }
        // A file that builds a diagnostic from a code it did not write is not a file with codes of its
        // own: `main.rs` builds the linter's diagnostics, and the linter's codes are `lint.rs`'s.
        if !text.contains("Diagnostic::new(") || !names_a_code(&text) {
            continue;
        }
        let name = path
            .file_name()
            .expect("a file name")
            .to_string_lossy()
            .into_owned();
        if !listed.contains(&name) {
            unlisted.push(name);
        }
    }
    assert!(
        unlisted.is_empty(),
        "these files raise a diagnostic and are on no list this test reads: {unlisted:?}"
    );
}

/// A rendered report names the row that explains it.
#[test]
fn a_rendered_report_names_the_row_that_explains_it() {
    use yev::diagnostic::{Diagnostic, Phase};
    use yev::source::Source;
    use yev::span::Span;

    let source = Source::new("bad.yev", "let x = ;\n");
    let diagnostic = Diagnostic::new(
        Phase::Parse,
        "YEV2001",
        "expected expression",
        Span::new(8, 9),
    );
    let rendered = diagnostic.render(&source);
    let link = diagnostic.link();
    assert!(
        rendered.contains(&link),
        "the report does not carry the link: {rendered}"
    );
    assert!(
        link.ends_with("#yev2001"),
        "the anchor is not the code in lower case: {link}"
    );
    assert!(
        DOC.contains("<a id=\"yev2001\"></a>"),
        "the link points at an anchor the document does not carry"
    );
}
