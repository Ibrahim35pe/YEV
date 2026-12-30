//! The formatter, held to the phase's own sentence and to the four assertions behind it.
//!
//! The plan's sentence is "the formatter is idempotent, and a test formats the whole repository and
//! finds no change on the second pass". Two things pass that sentence and must not: an identity
//! formatter is idempotent, and a formatter built on the lexer's tokens alone erases every comment -
//! the lexer discards them - and then finds no change on the second pass either, over a repository it
//! has just stripped. So the sentence is held by four assertions, and each one is watched failing
//! before it is trusted:
//!
//! - the walk covers every `.yev` file in the repository and asserts the count, with a file it
//!   refuses named by path and code rather than skipped;
//! - the comments in the input and in the output are the same texts in the same order, found by a
//!   second scan that shares no code with the formatter's;
//! - the token stream is the same, kind and text, so the meaning is the same;
//! - a badly spaced file comes out different, which is the assertion an identity formatter cannot
//!   pass.
//!
//! The repository is formatted in memory and nothing is written. That is deliberate: the corpus's
//! `.err` expectations name a line and a column, so a first pass that wrote would move every one of
//! them. The plan's sentence is about the second pass, and that is what is asserted here.

mod common;

use std::path::{Path, PathBuf};

use yev::source::Source;

/// The `.yev` files in the repository, pinned. A file that appears or disappears without this number
/// moving is a change to what the formatter is held over, and it says so here.
const FILES: usize = 573;

/// The files that carry at least one comment, pinned. This is the number that makes the comment
/// assertion worth something: a formatter that erased every comment would still agree with itself
/// over the files that have none.
const FILES_WITH_COMMENTS: usize = 528;

/// The comments in the repository, pinned.
///
/// Every pin in this file, and the counts `doc.rs` holds inline, is read in a detached worktree at
/// the commit it describes, never in the tree being edited: three times in one night a working-tree
/// reading disagreed with the clean one, and each time the clean one was right.
///
/// This number moves whenever a `.yev` file's comments change, and reading it wrong is how a stale
/// pin passes: measure it with the pin at `0` and the assertion's own message naming the count,
/// then set the number it names. Measured that way at the commit that last changed it (`480e0c5`
/// plus this patch): 2688.
const COMMENTS: usize = 2736;

/// The files the lexer refuses, by name and code.
///
/// Every one of them is a conformance case whose `.err` file names the same code, so all 23 are
/// fixtures that refuse on purpose - a bad exponent, an unterminated string, a reserved word used as
/// a name - and not a file this formatter cannot read. The list was measured across the whole
/// repository rather than copied from the corpus: 23 of 562 files refuse, and all 23 are these.
const REFUSED: [(&str, &str); 23] = [
    (
        "a_concurrency_keyword_is_reserved_until_the_phase_that_builds_it.yev",
        "YEV1010",
    ),
    (
        "an_actor_is_reserved_until_the_phase_that_builds_it.yev",
        "YEV1010",
    ),
    ("bad_exponent.yev", "YEV1023"),
    ("base_prefix_without_digits.yev", "YEV1013"),
    ("byte_is_not_numeric.yev", "YEV1016"),
    ("digit_separator_misuse.yev", "YEV1011"),
    ("emoji_is_not_a_letter.yev", "YEV1008"),
    ("exponent_too_large.yev", "YEV1003"),
    ("float_too_large.yev", "YEV1003"),
    ("fraction_in_base.yev", "YEV1014"),
    ("int128_minimum.yev", "YEV1021"),
    ("invalid_digit_in_base.yev", "YEV1012"),
    ("number_trailing_dot.yev", "YEV1002"),
    ("reserved_word_as_name.yev", "YEV1010"),
    ("suffix_unknown_type.yev", "YEV1016"),
    ("suffix_without_name.yev", "YEV1019"),
    ("suffix_wrong_kind.yev", "YEV1022"),
    ("uint128_maximum.yev", "YEV1021"),
    ("unexpected_character.yev", "YEV1008"),
    ("unknown_escape.yev", "YEV1005"),
    ("unterminated_block_comment.yev", "YEV1001"),
    ("unterminated_multiline_text.yev", "YEV1018"),
    ("unterminated_string.yev", "YEV1006"),
];

/// The repository the formatter is held over.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the repository")
        .to_path_buf()
}

/// Every `.yev` file in the repository, in one order, with `.git` and any build directory left out.
fn files() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).expect("a directory of the repository") {
            let path = entry.expect("an entry").path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if name.starts_with('.') || name == "target" {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "yev") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// A file's name as the repository names it, which is how a failure here names it.
fn relative(path: &Path) -> String {
    path.strip_prefix(root())
        .expect("inside the repository")
        .display()
        .to_string()
}

fn source_of(path: &Path) -> Source {
    Source::new(
        relative(path),
        std::fs::read_to_string(path).expect("a source reads"),
    )
}

/// The comments in `text`, found by a scan that shares no code with the formatter's.
///
/// Two independent scans are what makes the comment assertion mean something: a comment both of them
/// miss would otherwise be a comment neither of them asks about. This one walks characters rather
/// than bytes and keeps its own state; the test asserts the two agree on every file, so a
/// disagreement is a finding rather than a silent loss.
fn comments_by_hand(text: &str) -> Vec<String> {
    let characters: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut at = 0usize;
    while at < characters.len() {
        match characters[at] {
            '"' => {
                let block =
                    characters.get(at + 1) == Some(&'"') && characters.get(at + 2) == Some(&'"');
                at += if block { 3 } else { 1 };
                loop {
                    match characters.get(at) {
                        None => break,
                        Some('\\') => at += 2,
                        Some('"') if block => {
                            if characters.get(at + 1) == Some(&'"')
                                && characters.get(at + 2) == Some(&'"')
                            {
                                at += 3;
                                break;
                            }
                            at += 1;
                        }
                        Some('"') => {
                            at += 1;
                            break;
                        }
                        Some(_) => at += 1,
                    }
                }
            }
            '/' if characters.get(at + 1) == Some(&'/') => {
                let start = at;
                while at < characters.len() && characters[at] != '\n' {
                    at += 1;
                }
                found.push(characters[start..at].iter().collect());
            }
            '/' if characters.get(at + 1) == Some(&'*') => {
                let start = at;
                at += 2;
                while at + 1 < characters.len()
                    && !(characters[at] == '*' && characters[at + 1] == '/')
                {
                    at += 1;
                }
                at = (at + 2).min(characters.len());
                found.push(characters[start..at].iter().collect());
            }
            _ => at += 1,
        }
    }
    found
}

/// The first assertion: every `.yev` file is walked, and the count is the one the record names.
#[test]
fn every_yev_file_in_the_repository_is_formatted_or_refused_by_name() {
    let files = files();
    assert_eq!(
        files.len(),
        FILES,
        "the repository holds {} `.yev` files where the record names {FILES}: a file that appeared or \
         disappeared is a change to what this test is held over",
        files.len()
    );
    let mut refused: Vec<(String, String)> = Vec::new();
    for path in &files {
        let source = source_of(path);
        if let Err(diagnostic) = yev::format::format(&source) {
            let name = relative(path);
            let name = name.rsplit('/').next().unwrap_or(&name).to_string();
            refused.push((name, diagnostic.code.to_string()));
        }
    }
    refused.sort();
    let mut expected: Vec<(String, String)> = REFUSED
        .iter()
        .map(|(name, code)| (name.to_string(), code.to_string()))
        .collect();
    expected.sort();
    assert_eq!(
        refused, expected,
        "the files the formatter refuses are not the recorded ones: {refused:?}"
    );
}

/// The second assertion: every comment in the input is in the output, once, in order.
///
/// The count is taken over every file, including the ones the lexer refuses: a comment in a file the
/// formatter cannot read is still a comment in the repository, and leaving those out is how a count
/// comes to be smaller than the thing it claims to count.
#[test]
fn every_comment_the_source_has_is_a_comment_the_output_has() {
    let mut files_with_comments = 0usize;
    let mut total = 0usize;
    for path in files() {
        let source = source_of(&path);
        let before = comments_by_hand(&source.text);
        assert_eq!(
            yev::format::comment_texts(&source.text),
            before,
            "{}: the formatter's own comment scan and this one do not agree, so one of them is wrong",
            relative(&path)
        );
        if !before.is_empty() {
            files_with_comments += 1;
        }
        total += before.len();
        let Ok(formatted) = yev::format::format(&source) else {
            continue;
        };
        assert_eq!(
            comments_by_hand(&formatted),
            before,
            "{}: the formatter did not keep the comments it was given",
            relative(&path)
        );
    }
    assert_eq!(
        files_with_comments, FILES_WITH_COMMENTS,
        "{files_with_comments} files carry a comment where the record names {FILES_WITH_COMMENTS}"
    );
    assert_eq!(
        total, COMMENTS,
        "{total} comments in the repository where the record names {COMMENTS}"
    );
}

/// The third assertion: the tokens are the same, so the meaning is the same.
#[test]
fn the_token_stream_is_unchanged() {
    for path in files() {
        let source = source_of(&path);
        let Ok(formatted) = yev::format::format(&source) else {
            continue;
        };
        let before = yev::lexer::tokenize(&source).expect("it lexed to be formatted");
        let output = Source::new(source.name.clone(), formatted.clone());
        let after = yev::lexer::tokenize(&output).expect("the formatted text lexes");
        assert_eq!(
            before.len(),
            after.len(),
            "{}: the formatted text has a different number of tokens",
            relative(&path)
        );
        for (position, (before, after)) in before.iter().zip(after.iter()).enumerate() {
            assert_eq!(
                before.kind,
                after.kind,
                "{}: token {position} changed",
                relative(&path)
            );
            assert_eq!(
                &source.text[before.span.start..before.span.end],
                &formatted[after.span.start..after.span.end],
                "{}: token {position} is the same kind but not the same text",
                relative(&path)
            );
        }
    }
}

/// The plan's own sentence: a second pass finds nothing to change, over every file.
#[test]
fn the_second_pass_finds_nothing_to_change() {
    for path in files() {
        let source = source_of(&path);
        let Ok(first) = yev::format::format(&source) else {
            continue;
        };
        let again = Source::new(source.name.clone(), first.clone());
        let second = yev::format::format(&again).expect("formatted text formats");
        assert_eq!(
            second,
            first,
            "{}: the second pass changed what the first wrote",
            relative(&path)
        );
    }
}

/// The fourth assertion: a badly spaced file comes out different, and then stays.
///
/// Without this one, a formatter that returned its input unchanged passes every other assertion in
/// this file: it keeps the comments, keeps the tokens, and finds nothing to change on a second pass.
#[test]
fn a_badly_spaced_file_is_changed_and_then_stays() {
    let badly = "fn  f( a:Int64 )->Int64{return a;}\n\nprint(  f(2)  );\n";
    let expected = "fn f(a: Int64) -> Int64 {\n    return a;\n}\n\nprint(f(2));\n";
    let source = Source::new("badly.yev", badly);
    let formatted = yev::format::format(&source).expect("it lexes");
    assert_ne!(formatted, badly, "the formatter changed nothing at all");
    assert_eq!(
        formatted, expected,
        "the formatted text is not what the rules say it should be"
    );
    let again = Source::new("badly.yev", formatted.clone());
    assert_eq!(
        yev::format::format(&again).expect("it lexes"),
        formatted,
        "the second pass changed it"
    );
}

/// `yev format --check`: nothing for a file that is already formatted, the file's name for one that is
/// not, and the lexer's own diagnostic for one that cannot be read.
///
/// The three are three different exit codes on purpose: 0, 3 and 1. An editor has to be able to tell
/// "this file is untidy" from "this file does not lex", and a `--check` that answered 0 for a file it
/// could not read would be the same defect as a green test over a file that was never compiled.
#[test]
fn check_answers_nothing_a_name_or_the_lexers_own_refusal() {
    use std::process::Command;

    let directory = common::scratch("format-check");
    let tidy = directory.join("tidy.yev");
    std::fs::write(&tidy, "print(1);\n").expect("a file");
    let untidy = directory.join("untidy.yev");
    std::fs::write(&untidy, "print( 1 );\n").expect("a file");
    let unreadable = root().join("tests/conformance/cases/unterminated_string.yev");

    let run = |path: &Path| {
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("format")
            .arg("--check")
            .arg(path)
            .output()
            .expect("yev format runs")
    };

    let formatted = run(&tidy);
    assert_eq!(
        formatted.status.code(),
        Some(0),
        "a formatted file is not reported: {}",
        String::from_utf8_lossy(&formatted.stdout)
    );
    assert!(
        formatted.stdout.is_empty(),
        "`--check` said something about a formatted file: {}",
        String::from_utf8_lossy(&formatted.stdout)
    );

    let changed = run(&untidy);
    assert_eq!(
        changed.status.code(),
        Some(3),
        "a file the formatter would change does not exit 3: {}",
        String::from_utf8_lossy(&changed.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&changed.stdout).trim(),
        untidy.display().to_string(),
        "`--check` does not name the file it would change"
    );

    let refused = run(&unreadable);
    assert_eq!(
        refused.status.code(),
        Some(1),
        "a file the lexer refuses does not exit 1"
    );
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.starts_with("error[YEV1006]"),
        "the lexer's own refusal is not what `--check` says: {stderr}"
    );
}

/// `yev format <file>`: a file it would change is written, and the file on disk is what is checked.
///
/// The assertion that matters is the one after the write. The test reads the file back and compares
/// it with the formatted text, rather than trusting the command's own exit code: a formatter marking
/// its own homework would pass the second and not the first.
#[test]
fn writing_in_place_leaves_a_file_the_check_calls_tidy() {
    use std::ffi::OsStr;
    use std::os::unix::fs::MetadataExt;

    let directory = common::scratch("format-write");
    let untidy = directory.join("untidy.yev");
    let original = "fn  f( a:Int64 )->Int64{return a;}\n\nprint(  f(2)  );\n";
    let expected = "fn f(a: Int64) -> Int64 {\n    return a;\n}\n\nprint(f(2));\n";
    std::fs::write(&untidy, original).expect("a file");

    let written = yev_format(&[untidy.as_os_str()]);
    assert_eq!(
        written.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    let after = std::fs::read_to_string(&untidy).expect("the file is still there");
    assert_ne!(after, original, "the file was not written");
    assert_eq!(
        after, expected,
        "what is on disk is not the formatted text the command says it wrote"
    );

    // A second run has nothing to write, so the file is not replaced at all: the same bytes, and the
    // same file. The inode is the check that nothing happened, because equal bytes could also be a
    // rewrite of the same content.
    let inode = std::fs::metadata(&untidy).expect("it is there").ino();
    let again = yev_format(&[untidy.as_os_str()]);
    assert_eq!(again.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(&untidy).expect("still there"),
        after,
        "the second run changed the bytes"
    );
    assert_eq!(
        std::fs::metadata(&untidy).expect("still there").ino(),
        inode,
        "a file with nothing to change was replaced anyway"
    );

    // And the check agrees with the file that is on disk, not with what the formatter remembered.
    let checked = yev_format(&[OsStr::new("--check"), untidy.as_os_str()]);
    assert_eq!(
        checked.status.code(),
        Some(0),
        "the file the formatter just wrote is still reported as one it would change"
    );
}

/// A file the formatter refuses is not written: a refusal must not truncate the program it refused.
#[test]
fn a_refused_file_is_not_written() {
    let directory = common::scratch("format-refuse");
    let broken = root().join("tests/conformance/cases/unterminated_string.yev");
    let copy = directory.join("broken.yev");
    std::fs::copy(&broken, &copy).expect("a copy");
    let before = std::fs::read(&copy).expect("the bytes");

    let refused = yev_format(&[copy.as_os_str()]);
    assert_eq!(
        refused.status.code(),
        Some(1),
        "a refused file does not exit 1"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).starts_with("error[YEV1006]"),
        "the lexer's own refusal is not what the command says: {}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert_eq!(
        std::fs::read(&copy).expect("the bytes"),
        before,
        "a file the formatter refused was written anyway"
    );
}

/// `yev format` with the arguments given, and nothing else.
fn yev_format(arguments: &[&std::ffi::OsStr]) -> std::process::Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_yev"));
    command.arg("format");
    for argument in arguments {
        command.arg(argument);
    }
    command.output().expect("yev format runs")
}
