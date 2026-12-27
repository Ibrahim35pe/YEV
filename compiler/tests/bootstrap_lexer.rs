//! The lexer in YEV, held to Stage 0's token stream over the corpus (docs/bootstrap/tokens.md).
//!
//! The comparison's unit is a token, not a line of this test's own: the program writes the written
//! form itself - the kind, its payload where it has one, and the span - and this holds its output to
//! `yev tokens`' output for the same case, line for line. A disagreement is therefore a real one,
//! and the test has no opinion about how a line is spelled.
//!
//! What the scan writes so far: keywords, identifiers, the operators and the punctuation, and `Eof`.
//! Numbers and strings are not written yet - a number's payload needs `float_parse` in the compiled
//! path, which the module refuses by name today, and a string's payload is its decoded bytes, which
//! needs the escape rules. So the cases this holds are the ones whose stream carries no number and
//! no string, and the count of those is pinned: a case that gains one is a case this stops holding,
//! and the number moving is how that gets noticed.

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

const SCAN: &str = include_str!("../../bootstrap/lexer/scan.yev");

/// The cases this holds today, by name: the ones whose stream carries no number and no string. A
/// count would have to be reverse-engineered when it moves; the names say which case changed, and a
/// case that gains a number or a string, or a case that appears or disappears, is named here.
const COVERED: [&str; 10] = [
    "a_group_cannot_be_compared.yev",
    "a_group_is_not_a_return_type.yev",
    "a_question_mark_needs_a_result.yev",
    "a_question_mark_needs_a_result_returning_function.yev",
    "a_type_parameter_cannot_be_a_type_the_language_has.yev",
    "a_type_parameter_without_a_clause_has_no_method.yev",
    "an_implementation_of_a_generic_trait_writes_the_element_type.yev",
    "none_needs_a_type.yev",
    "option_type_arguments.yev",
    "undefined_variable.yev",
];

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

/// What `yev tokens` writes for a case, or the code it refused with.
fn tokens(path: &Path) -> Result<Vec<String>, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("tokens")
        .arg(path)
        .output()
        .expect("the compiler runs");
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.to_string())
        .collect())
}

/// Whether the written form carries a number or a string, which the scan does not write yet.
fn has_an_unwritten_payload(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        line.starts_with("Int ")
            || line.starts_with("IntTyped ")
            || line.starts_with("Float ")
            || line.starts_with("FloatTyped ")
            || line.starts_with("Str ")
    })
}

#[test]
fn the_scan_writes_the_written_form_of_every_case_it_covers() {
    let directory = std::env::temp_dir().join("yev-bootstrap-lexer");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let case = directory.join("case.yev");
    // The scan reads one path, so it is built once for this file and every case is written there.
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut covered: Vec<String> = Vec::new();
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Ok(expected) = tokens(&path) else {
            // A case Stage 0 refuses writes no stream. The scan refuses one thing so far - a `$`
            // with no name after it - and the corpus has no case for it, so the rest are skipped
            // here and the rule is held by its own input below. Holding all twenty-three would mean
            // claiming every refusal Stage 0 makes, and the scan makes one.
            continue;
        };
        if has_an_unwritten_payload(&expected) {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        covered.push(name.clone());
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        std::fs::write(&case, &text).expect("the case is copied");
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        if written != expected {
            defects.push(format!(
                "{name}: the scan wrote {written:?}, Stage 0 wrote {expected:?}"
            ));
        }
    }
    // The rule the scan refuses with, held by an input of its own because the corpus has no case
    // for it: a `$` with no name after it is `YEV1024` in Stage 0, and the scan stops instead of
    // writing a `MacroParam` with an empty payload.
    std::fs::write(&case, "let x = $;\n").expect("the case is written");
    let refused = common::output(&binary, None).expect("the scan runs");
    assert!(
        !refused.status.success(),
        "a `$` with no name after it stops the scan"
    );
    // Stage 0 writes no stream at all, because it collects the tokens before printing any. The scan
    // streams, so what it wrote before the refusal is already out; what it must not do is write a
    // token for the construct it refused, and that is what this holds.
    let written = String::from_utf8_lossy(&refused.stdout).to_string();
    assert!(
        !written.contains("MacroParam"),
        "no token is written for the refused `$`: {written:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        defects.is_empty(),
        "{} of {} cases disagree:\n{}",
        defects.len(),
        covered.len(),
        defects.join("\n")
    );
    assert_eq!(
        covered,
        COVERED.iter().map(|name| name.to_string()).collect::<Vec<String>>(),
        "the cases whose stream carries no number and no string: a case that gains one, appears or \
         disappears is named here rather than counted"
    );
}

/// The words the scan treats as keywords, as `(word, kind name)` pairs, read out of the program.
fn scan_keywords() -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in SCAN.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("if (run_is(bytes, start, end, \"") else {
            continue;
        };
        let Some((word, rest)) = rest.split_once("\")) { return \"") else {
            continue;
        };
        let Some((name, _)) = rest.split_once("\"; }") else {
            continue;
        };
        pairs.push((word.to_string(), name.to_string()));
    }
    pairs
}

/// The words Stage 0 treats as keywords, as `(word, kind name)` pairs, read out of the table.
fn stage_zero_keywords() -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/token.rs");
    let text = std::fs::read_to_string(&path).expect("the token table is readable");
    let start = text
        .find("pub fn keyword(word: &str) -> Option<TokenKind> {")
        .expect("the keyword table is where it was");
    let table = &text[start..];
    let mut pairs = Vec::new();
    for line in table.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let Some((word, rest)) = rest.split_once("\" => TokenKind::") else {
            continue;
        };
        let Some((name, _)) = rest.split_once(',') else {
            continue;
        };
        pairs.push((word.to_string(), name.to_string()));
    }
    pairs
}

/// A YEV function cannot ask a Rust one, so the scan carries its own copy of Stage 0's keyword
/// table - and a copy that nothing compares is how two tables drift. This holds the copy in
/// `scan.yev` to the table in `token.rs`, word for word and name for name: a word added, removed or
/// renamed in either place fails here, and the failure says which.
#[test]
fn the_scan_keyword_table_is_stage_zeros_keyword_table() {
    let mut ours = scan_keywords();
    let mut theirs = stage_zero_keywords();
    assert!(
        theirs.len() > 20,
        "the table read {} words out of token.rs, which is too few to be reading it",
        theirs.len()
    );
    ours.sort();
    theirs.sort();
    assert_eq!(
        ours, theirs,
        "the scan's keyword table and Stage 0's are not the same table"
    );
}
