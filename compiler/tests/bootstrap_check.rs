//! The diagnostics form `docs/bootstrap/check.md` describes, held over the corpus.
//!
//! This is the checker's target before the checker in YEV exists, in the same way `yev ast` is the
//! parser's target and `yev resolve` the resolver's: the comparison is against a form rather than
//! against a second implementation. What it holds today is that the form names every diagnostic the
//! human report names and no other, in the same order, and that every line of it is a code and a span
//! the source has.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 548;

/// The cases the compiler refuses, pinned.
const REFUSED: usize = 259;

/// The diagnostics it raises over them, pinned: a form that stops carrying one, or carries one twice,
/// moves this.
const DIAGNOSTICS: usize = 269;

fn cases() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "yev").then_some(path)
        })
        .collect();
    paths.sort();
    paths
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
const ACCEPTED: usize = 289;

/// The cases that carry a type line, and the lines they carry, pinned: a form that stopped writing
/// the type of an expression, or wrote one the checker did not answer, moves these.
const TYPED_CASES: usize = 97;
const TYPES: usize = 143;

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
    assert_eq!(accepted, ACCEPTED, "the cases the compiler accepts moved");
    assert_eq!(
        typed_cases, TYPED_CASES,
        "the cases that carry a type moved"
    );
    assert_eq!(lines, TYPES, "the type lines the form writes moved");
    assert_eq!(distinct.len(), DISTINCT_TYPES, "the distinct types moved");
}
