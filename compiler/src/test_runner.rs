//! The test runner: what `yev test` runs, and what it says about it.
//!
//! A test is a function marked `@test` that takes nothing and answers nothing. Each one is run on its own:
//! the file is compiled again with a call to that test added after the program's own statements, so the
//! program's top-level work happens for every test and no test can see what another one did.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::diagnostic::Diagnostic;
use crate::source::Source;

/// One test: the file it is written in, the name it is called by and the line it starts on.
pub struct Test {
    /// The file.
    pub path: PathBuf,
    /// The name, as its own file writes it.
    pub name: String,
    /// The 1-based line the declaration's name is written on.
    pub line: usize,
}

/// What a run of the suite came to.
pub struct Outcome {
    /// How many tests passed.
    pub passed: usize,
    /// How many failed.
    pub failed: usize,
    /// How many files were read to find them.
    pub files: usize,
}

/// Every `.yev` file under a path, in a stable order, with `target/` left out.
fn source_files(root: &Path, found: &mut Vec<PathBuf>) {
    if root.is_file() {
        found.push(root.to_path_buf());
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if path
                .file_name()
                .map(|name| name == "target")
                .unwrap_or(false)
            {
                continue;
            }
            source_files(&path, found);
        } else if path
            .extension()
            .map(|extension| extension == "yev")
            .unwrap_or(false)
        {
            found.push(path);
        }
    }
}

/// Find every test under the given paths, and how many files were read looking.
pub fn discover(paths: &[&str]) -> Result<(Vec<Test>, usize), Diagnostic> {
    let mut files: Vec<PathBuf> = Vec::new();
    for path in paths {
        source_files(Path::new(path), &mut files);
    }
    let mut tests = Vec::new();
    for file in &files {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) => {
                return Err(Diagnostic::new(
                    crate::diagnostic::Phase::Parse,
                    "YEV1026",
                    format!(
                        "the test file `{}` could not be read: {error}",
                        file.display()
                    ),
                    crate::span::Span::new(0, 0),
                ))
            }
        };
        let source = Source::new(file.display().to_string(), text);
        let compiled = crate::compile(&source)?;
        for function in compiled.program().functions() {
            if !function
                .attributes
                .iter()
                .any(|attribute| attribute.name == "test")
            {
                continue;
            }
            let (line, _) = source.line_col(function.name_span.start);
            tests.push(Test {
                path: file.clone(),
                name: crate::link::written_name(&function.name).to_string(),
                line,
            });
        }
    }
    Ok((tests, files.len()))
}

/// Run one test and answer what went wrong, if anything.
///
/// The file is compiled again with a call to the test appended after the program's own statements: the
/// top-level work runs for every test, so a test starts from the state the program's author wrote and not
/// from what a previous test left behind.
pub fn run_one(test: &Test) -> Result<(), String> {
    let text = match std::fs::read_to_string(&test.path) {
        Ok(text) => text,
        Err(error) => {
            return Err(format!(
                "`{}` could not be read: {error}",
                test.path.display()
            ))
        }
    };
    let source = Source::new(
        test.path.display().to_string(),
        format!("{text}\n{}();\n", test.name),
    );
    let compiled = match crate::compile(&source) {
        Ok(compiled) => compiled,
        Err(diagnostic) => return Err(diagnostic.render(&source)),
    };
    let mut out: Vec<u8> = Vec::new();
    match crate::interp::run(compiled.program(), compiled.checked(), &source, &mut out) {
        Ok(()) => Ok(()),
        Err(diagnostic) => {
            let printed = String::from_utf8_lossy(&out).to_string();
            // The call this runner appends is the last line of the text that ran, so a frame naming a line
            // past the end of the file names that call and not something the author wrote. Saying so is
            // cheaper than a reader deciding the line number is wrong.
            let rendered = format!(
                "note: the runner calls the test from a line it appends after the file's own text, so a frame naming that call is marked `<appended>`\n{}",
                appended_lines_marked(&diagnostic.render(&source), text.lines().count())
            );
            if printed.is_empty() {
                Err(rendered)
            } else {
                Err(format!("{printed}{rendered}"))
            }
        }
    }
}

/// Run the tests, saying what each one did as it goes.
///
/// A test's name is written and flushed before it runs, so that a run the process cannot survive - a stack
/// overflow from recursion is the one this runner cannot report - still leaves the name of the test that
/// did it as the last line on standard error. The abort is not caught: the evidence is enough.
pub fn run(tests: &[Test], files: usize, out: &mut impl Write) -> std::io::Result<Outcome> {
    let mut outcome = Outcome {
        passed: 0,
        failed: 0,
        files,
    };
    for test in tests {
        write!(
            out,
            "{}:{} test {} ... ",
            test.path.display(),
            test.line,
            test.name
        )?;
        out.flush()?;
        match run_one(test) {
            Ok(()) => {
                writeln!(out, "ok")?;
                outcome.passed += 1;
            }
            Err(report) => {
                writeln!(out, "FAILED")?;
                writeln!(out, "{report}")?;
                outcome.failed += 1;
            }
        }
    }
    Ok(outcome)
}

/// Run a file's own statements, with no test appended, and answer what stopped them.
///
/// This is what tells a suite that could not start from a test that failed: a program whose top-level work
/// stops has stopped before the first test, and reporting that as every test's failure would bury the cause.
pub fn run_before_the_tests(path: &Path) -> Result<(), String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => return Err(format!("`{}` could not be read: {error}", path.display())),
    };
    let source = Source::new(path.display().to_string(), text);
    let compiled = match crate::compile(&source) {
        Ok(compiled) => compiled,
        Err(diagnostic) => return Err(diagnostic.render(&source)),
    };
    let mut out: Vec<u8> = Vec::new();
    match crate::interp::run(compiled.program(), compiled.checked(), &source, &mut out) {
        Ok(()) => Ok(()),
        Err(diagnostic) => Err(diagnostic.render(&source)),
    }
}

/// The report with a line past the end of the file named `<appended>` instead of by a number.
///
/// The runner calls a test from a line it appends, so a frame can name a line the file does not have. A
/// reader scanning a list of failures should not have to remember a footnote to know whether a line is real,
/// so the number is replaced where it stands and the note only says why.
pub fn appended_lines_marked(rendered: &str, lines: usize) -> String {
    let mut out = String::with_capacity(rendered.len());
    let mut rest = rendered;
    while let Some(at) = rest.find(", line ") {
        let (before, after) = rest.split_at(at + ", line ".len());
        out.push_str(before);
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        match digits.parse::<usize>() {
            Ok(number) if number > lines => {
                out.push_str("<appended>");
                rest = &after[digits.len()..];
            }
            _ => {
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
