//! Stage 0's token stream in a written form, over the whole corpus (docs/bootstrap/tokens.md).
//!
//! The bootstrap's second item is a lexer written in YEV, held to Stage 0's tokens one at a time.
//! That comparison needs something exact to be held to, and this is it: `yev tokens <file>` writes
//! one line a token - the kind, its payload where it has one, one space, and the span - and this
//! test holds that form to the source it came from over every case in the corpus. A case the lexer
//! refuses is held to refusing with a code, because the YEV lexer has to refuse it with the same one.

#[path = "common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// The cases in `tests/conformance/cases`, pinned: a case that appears or disappears without this
/// number moving is a change to what the bootstrap is held to, and it says so here.
const CASES: usize = 556;

/// The cases whose text the lexer refuses, pinned for the same reason: these are the ones the YEV
/// lexer has to refuse with the same code rather than tokenise.
const REFUSED_BY_THE_LEXER: usize = 23;

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// What one case answered: its lines when it lexed, or the code it was refused with.
enum Answer {
    Tokens(Vec<String>),
    Refused(String),
}

fn tokens(path: &Path) -> Answer {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("tokens")
        .arg(path)
        .output()
        .expect("the compiler runs");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if output.status.success() {
        return Answer::Tokens(stdout.lines().map(str::to_string).collect());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let first = stderr.lines().next().unwrap_or_default().to_string();
    assert!(
        first.starts_with("error[YEV"),
        "a refusal carries a code: {}: {stderr}",
        path.display()
    );
    Answer::Refused(first)
}

/// `kind[ payload]` and `start..end`, the two halves of a written token, which the last space
/// separates because neither a kind, a decimal number nor a hex payload holds one.
fn split(line: &str) -> (&str, usize, usize) {
    let (kind, span) = line
        .rsplit_once(' ')
        .unwrap_or_else(|| panic!("a written token has a space before its span: {line:?}"));
    let (start, end) = span
        .split_once("..")
        .unwrap_or_else(|| panic!("a written span is `start..end`: {line:?}"));
    (
        kind,
        start.parse().expect("a written start is a number"),
        end.parse().expect("a written end is a number"),
    )
}

#[test]
fn every_case_lexes_to_a_stream_that_is_the_source_it_came_from() {
    let mut lexed = 0;
    let mut refused: Vec<String> = Vec::new();
    let mut defects = Vec::new();
    for path in cases() {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let source = std::fs::read(&path).expect("the case is readable");
        let lines = match tokens(&path) {
            Answer::Refused(reason) => {
                refused.push(format!("{name}: {reason}"));
                continue;
            }
            Answer::Tokens(lines) => lines,
        };
        lexed += 1;
        if lines.is_empty() {
            defects.push(format!("{name}: the stream is empty"));
            continue;
        }
        let last = lines.last().expect("a stream has a last line");
        if !last.starts_with("Eof") {
            defects.push(format!(
                "{name}: the stream does not end with `Eof`: {last:?}"
            ));
        }
        let mut previous = 0;
        for line in &lines {
            let (kind, start, end) = split(line);
            if start < previous {
                defects.push(format!(
                    "{name}: a token starts before the one before it: {line:?}"
                ));
            }
            if end < start || end > source.len() {
                defects.push(format!(
                    "{name}: a span leaves the source, whose length is {}: {line:?}",
                    source.len()
                ));
            }
            previous = start;
            if let Some(payload) = kind.strip_prefix("Ident ") {
                let bytes: Option<Vec<u8>> = (0..payload.len() / 2)
                    .map(|index| u8::from_str_radix(&payload[index * 2..index * 2 + 2], 16).ok())
                    .collect();
                match bytes {
                    Some(bytes) if bytes == source[start..end] => {}
                    Some(_) => defects.push(format!(
                        "{name}: an identifier's payload is not the text its span names: {line:?}"
                    )),
                    None => defects.push(format!(
                        "{name}: an identifier's payload is not hex: {line:?}"
                    )),
                }
            }
        }
    }
    assert!(
        defects.is_empty(),
        "the written stream is not the source it came from:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        lexed + refused.len(),
        CASES,
        "the corpus holds {CASES} cases: {lexed} lexed and {} refused, which are {refused:#?}",
        refused.len()
    );
    assert_eq!(
        refused.len(),
        REFUSED_BY_THE_LEXER,
        "the cases the lexer refuses are the ones the corpus says it refuses; each is named here \
         with the code and the reason it gave: {refused:#?}"
    );
}

/// The record says what the corpus holds, and it says it in the file the lexer is written against:
/// `docs/bootstrap/tokens.md` names both counts. A record that lags the corpus is a defect of the
/// same class as a test that cannot fail, so the two numbers it names are read here and held to the
/// pinned ones rather than left for a reader to notice.
#[test]
fn the_record_names_the_counts_the_corpus_holds() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/bootstrap/tokens.md");
    let text = std::fs::read_to_string(&path).expect("the record is readable");
    // The words, not the lines: the record is wrapped prose, so a count is the word after
    // `pinned` wherever the line happens to break.
    let words: Vec<&str> = text.split_whitespace().collect();
    // The prose says `pinned` in other places too ("the two counts are pinned and not floored"), so
    // a count is a word after `pinned` that starts with a digit, and the two of them are all of
    // them: a third would be a number this test is not holding to anything.
    let named: Vec<usize> = words
        .iter()
        .enumerate()
        .filter(|(_, word)| **word == "pinned")
        .filter_map(|(at, _)| words.get(at + 1))
        .filter(|next| next.starts_with(|c: char| c.is_ascii_digit()))
        .map(|next| {
            let digits: String = next.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().expect("the digits are a number")
        })
        .collect();
    assert_eq!(
        named,
        vec![CASES, REFUSED_BY_THE_LEXER],
        "the record names the cases the corpus holds and the ones the lexer refuses, in that order"
    );
}
