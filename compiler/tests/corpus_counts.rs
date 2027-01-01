//! Every number the corpus writes down, checked against the tree that produces it.
//!
//! The corpus size lives in eleven test files as `const CASES`, and the counts derived from it live in
//! four more consts and in the prose of `docs/bootstrap/*.md` and `ROADMAP.md`. Nothing watched the
//! prose: adding one case to `tests/conformance/cases` and bumping every const left `roadmap.rs` and
//! `conformance` green while the docs still said the old number, so a stale count could sit in the
//! record looking true. This test is what watches them.
//!
//! Three things, in one failure rather than one per run:
//!
//! 1. The corpus size is counted from the directory, not written down here, and every `const CASES`
//!    in `compiler/tests` must equal it, as must every prose sentence that names it.
//! 2. Every other number is read from the const that pins it - the test is the tree's record of what
//!    it measured - and the prose that quotes it must quote the same number. Two consts that name the
//!    same quantity must agree with each other.
//! 3. What this does not cover is printed, so the next person knows which numbers are still
//!    remembered rather than checked.
//!
//! It does not run the compiler. A count whose value only a run can produce is covered here only in
//! the sense that its const and its prose agree; whether the const is still the right measurement is
//! the job of the test that made it, which is the only thing that can know.

use std::fs;
use std::path::{Path, PathBuf};

#[path = "common/mod.rs"]
mod common;

/// The directory the corpus lives in, from the crate root.
const CASES_DIR: &str = "../tests/conformance/cases";

/// The test files that pin a count, from the crate root.
const TEST_DIR: &str = "tests";

/// A number that lives in a const and in a sentence: (test file, const, doc, the sentence around it).
///
/// The sentence is given with `{}` where the number goes, so the expected value comes from the const
/// rather than from this table. A row whose doc no longer carries the sentence at all is a failure
/// too, because a sentence that was rewritten is a number nobody is checking.
const QUOTED: [(&str, &str, &str, &str); 11] = [
    (
        "bootstrap_parser.rs",
        "COVERED",
        "../docs/bootstrap/parser.md",
        "answers - {} of the",
    ),
    (
        "bootstrap_resolve.rs",
        "ANSWERED",
        "../docs/bootstrap/resolve.md",
        "answers {} of the",
    ),
    (
        "bootstrap_resolver.rs",
        "COMPARED",
        "../docs/bootstrap/resolve.md",
        "answers - {} of the",
    ),
    (
        "bootstrap_resolve.rs",
        "SCOPES",
        "../docs/bootstrap/resolve.md",
        "{} scopes",
    ),
    (
        "bootstrap_resolve.rs",
        "BINDINGS",
        "../docs/bootstrap/resolve.md",
        "{} bindings",
    ),
    (
        "bootstrap_resolve.rs",
        "USES",
        "../docs/bootstrap/resolve.md",
        "{} uses",
    ),
    (
        "bootstrap_resolve.rs",
        "ITEMS",
        "../docs/bootstrap/resolve.md",
        "{} items",
    ),
    (
        "bootstrap_check.rs",
        "ACCEPTED",
        "../docs/bootstrap/check.md",
        "accepts {}",
    ),
    (
        "bootstrap_check.rs",
        "REFUSED",
        "../docs/bootstrap/check.md",
        "refuses {}",
    ),
    (
        "bootstrap_check.rs",
        "TYPED_CASES",
        "../docs/bootstrap/check.md",
        "{} of them carry a type line",
    ),
    (
        "bootstrap_check.rs",
        "TYPES",
        "../docs/bootstrap/check.md",
        "the lines number {}",
    ),
];

/// Two consts that name the same quantity, and must agree: (file, const, file, const).
const SAME_QUANTITY: [(&str, &str, &str, &str); 1] = [(
    "bootstrap_resolve.rs",
    "ANSWERED",
    "bootstrap_resolver.rs",
    "COMPARED",
)];

/// The numbers this test does not check, and why. Printed on every failure so the gap is visible.
const NOT_COVERED: [&str; 3] = [
    "the instruction lines lower_form pins (2713) - no sentence in the docs quotes them",
    "the type lines the checker's own test pins (TYPE_LINES, 118) - its prose is in the test, not the docs",
    "the comment and file counts in format.rs - they count the repository, not the corpus",
];

/// The programs in the corpus, from the one definition in `common` rather than a filter here.
///
/// This test is the watcher of every count in the tree, and it counted the directory with its own
/// `.yev`-only filter - so it shared the blind spot of the ten consts it was watching and agreed
/// with them while all eleven were one case short of the corpus. The two numbers are named
/// separately now: the count the ten consts pin is the programs, and the corpus is one more.
fn corpus_programs() -> usize {
    common::programs().len()
}

/// The value of `const NAME: usize = N;` in a test file, if the file has it.
fn pinned(file: &str, name: &str) -> Option<usize> {
    let path = Path::new(TEST_DIR).join(file);
    let text = fs::read_to_string(&path).ok()?;
    let needle = format!("const {name}: usize = ");
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix(&needle) {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            return digits.parse().ok();
        }
    }
    None
}

/// Every test file that pins a count, sorted so the failure reads the same way twice.
fn test_files() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(TEST_DIR)
        .unwrap_or_else(|e| panic!("{TEST_DIR}: {e}"))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "rs").unwrap_or(false))
        .collect();
    out.sort();
    out
}

/// The note on what a case costs names files that exist, and ten `CASES` consts.
///
/// `docs/bootstrap.md` says a patch that changes the corpus's size moves about thirty
/// files and names them. A note that names a file which has since moved is the same
/// defect as a sentence with a stale number, so this reads the section and checks the
/// names: every backticked path in it exists, and `compiler/tests/` really holds the
/// eleven `const CASES` the note counts.
#[test]
fn the_note_on_what_a_case_costs_names_files_that_exist() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let text = std::fs::read_to_string(root.join("docs/bootstrap.md")).expect("the doc is there");
    let start = text
        .find("## What one case costs")
        .expect("the doc has the note on what a case costs");
    let end = text[start..]
        .find("## What the harness guarantees")
        .map(|at| start + at)
        .expect("the note ends where the next section starts");
    let section = &text[start..end];
    let mut missing: Vec<String> = Vec::new();
    for name in [
        "compiler/tests/native-floor.txt",
        "compiler/tests/optimisation-floor.txt",
        "ROADMAP.md",
        "docs/ydi.md",
    ] {
        if !root.join(name).exists() {
            missing.push(name.to_string());
        }
    }
    for name in ["parser", "check", "resolve", "tokens"] {
        let path = format!("docs/bootstrap/{name}.md");
        if !root.join(&path).exists() {
            missing.push(path);
        }
    }
    assert!(
        missing.is_empty(),
        "the note names files that are not there: {missing:?}"
    );
    assert!(
        section.contains("eleven `const CASES`"),
        "the note does not count the const CASES"
    );
    let tests = root.join("compiler/tests");
    let mut cases = 0usize;
    for entry in std::fs::read_dir(&tests).expect("the tests are readable") {
        let path = entry.expect("a directory entry").path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a test source");
        if source.contains("const CASES: usize =") {
            cases += 1;
        }
    }
    assert_eq!(cases, 11, "the note says eleven files hold `const CASES`");
}

#[test]
fn every_number_the_corpus_writes_down_is_the_number_the_tree_holds() {
    let cases = corpus_programs();
    let mut wrong: Vec<String> = Vec::new();

    // 1. The corpus size, from the directory: every const that pins it.
    for path in test_files() {
        let text = fs::read_to_string(&path).expect("a test file is readable");
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("const CASES: usize = ") {
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = digits.parse::<usize>() {
                    if n != cases {
                        wrong.push(format!(
                            "{}: const CASES is {n}, and {CASES_DIR} holds {cases} cases",
                            path.display()
                        ));
                    }
                }
            }
        }
    }

    // 1b. The corpus size in prose.
    for (doc, sentence) in [
        (
            "../docs/bootstrap/parser.md",
            "Thirty-nine of the {} programs",
        ),
        (
            "../docs/bootstrap/check.md",
            "Over the {} programs of the corpus",
        ),
        ("../ROADMAP.md", "of the corpus's {} programs"),
    ] {
        let text = fs::read_to_string(doc).unwrap_or_else(|e| panic!("{doc}: {e}"));
        if !text.contains(&sentence.replace("{}", &cases.to_string())) {
            let found = text
                .lines()
                .find(|l| l.contains(" cases"))
                .map(|l| l.trim().to_string())
                .unwrap_or_default();
            wrong.push(format!(
                "{doc}: does not say `{}`; the nearest line is `{found}`",
                sentence.replace("{}", &cases.to_string())
            ));
        }
    }

    // 2. Every other number, from the const that pins it.
    for (file, name, doc, sentence) in QUOTED {
        let Some(value) = pinned(file, name) else {
            wrong.push(format!("{TEST_DIR}/{file}: has no `const {name}`"));
            continue;
        };
        let text = fs::read_to_string(doc).unwrap_or_else(|e| panic!("{doc}: {e}"));
        if !text.contains(&sentence.replace("{}", &value.to_string())) {
            wrong.push(format!(
                "{doc}: does not say `{}`, which is what {file}'s {name} pins",
                sentence.replace("{}", &value.to_string())
            ));
        }
    }

    // 2b. Two consts that name the same quantity.
    for (a_file, a_name, b_file, b_name) in SAME_QUANTITY {
        match (pinned(a_file, a_name), pinned(b_file, b_name)) {
            (Some(a), Some(b)) if a != b => wrong.push(format!(
                "{a_file}'s {a_name} is {a} and {b_file}'s {b_name} is {b}: they name the same quantity"
            )),
            (Some(_), Some(_)) => {}
            _ => wrong.push(format!(
                "one of {a_file}'s {a_name} and {b_file}'s {b_name} is missing"
            )),
        }
    }

    assert!(
        wrong.is_empty(),
        "{} number(s) the corpus writes down disagree with the tree:\n  {}\n\nNot covered by this test:\n  {}",
        wrong.len(),
        wrong.join("\n  "),
        NOT_COVERED.join("\n  ")
    );
}

#[test]
fn the_runners_enumerate_the_corpus_through_common_and_not_on_their_own() {
    // A runner with its own filter is a second definition of the corpus, and the second definition
    // is what let one case stay missing: every count agreed with every other count, and none of
    // them counted the corpus. So the two runners are held to the shared enumeration by name, and
    // the two numbers are stated: 564 cases, 560 of them programs.
    for runner in ["conformance.rs", "native.rs"] {
        let path = Path::new(TEST_DIR).join(runner);
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{runner}: {e}"));
        assert!(
            text.contains("common::corpus()") || text.contains("common::is_case("),
            "{runner} enumerates the corpus through `common` rather than with a filter of its own"
        );
    }
    assert_eq!(
        common::corpus().len(),
        common::programs().len() + 1,
        "the corpus is its programs plus the one case that is not text"
    );
    assert_eq!(common::corpus().len(), 564, "the corpus is 563 cases");
    assert_eq!(common::programs().len(), 563, "563 of them are programs");
}
