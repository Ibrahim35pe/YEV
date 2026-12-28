//! YDI held to the source it describes (`docs/ydi.md`).
//!
//! The file a debug build writes is checked against the program a person wrote and not against the
//! writer's idea of it: the file name, the function names, and the source lines the line table names
//! are read out of the source itself.

use std::path::PathBuf;
use std::process::Command;

/// A directory of this test's own, emptied first.
fn workspace(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("yev-ydi-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    directory
}

/// The lines of a source that have code on them, by line number: what a line table may name.
fn lines_with_code(source: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, text)| {
            let text = text.trim();
            !text.is_empty() && !text.starts_with("//")
        })
        .map(|(index, _)| index + 1)
        .collect()
}

const PROGRAM: &str = "fn add(a: Int64, b: Int64) -> Int64 {\n    return a + b;\n}\n\nlet x: Int64 = add(2, 3);\nprint(x);\n";

#[test]
fn the_debug_build_writes_ydi_and_it_names_the_source_it_describes() {
    let directory = workspace("program");
    let source_path = directory.join("program.yev");
    std::fs::write(&source_path, PROGRAM).expect("the program is written");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source_path)
        .arg("-o")
        .arg(&binary)
        .arg("--profile")
        .arg("debug")
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the program builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ydi_path = binary.with_extension("ydi");
    let text = std::fs::read_to_string(&ydi_path)
        .unwrap_or_else(|error| panic!("the build wrote {}: {error}", ydi_path.display()));
    let ydi = yev::ydi::parse(&text).expect("the file parses");

    // The file the program was written in, as the compiler was given it.
    assert_eq!(
        ydi.file,
        source_path.display().to_string(),
        "the file YDI names is the one the compiler was given"
    );

    // The functions the source declares, in the order it declares them, and the line each is on.
    let source = std::fs::read_to_string(&source_path).expect("the source is readable");
    let code_lines = lines_with_code(&source);
    let declared: Vec<(String, usize)> = source
        .lines()
        .enumerate()
        .filter_map(|(index, text)| {
            let text = text.trim();
            let rest = text.strip_prefix("fn ")?;
            let name = rest.split(['(', ' ']).next()?.to_string();
            Some((name, index + 1))
        })
        .collect();
    assert!(
        !declared.is_empty(),
        "the test reads the functions out of the source"
    );
    for (index, (name, line)) in declared.iter().enumerate() {
        let function = ydi
            .functions
            .iter()
            .find(|function| &function.name == name)
            .unwrap_or_else(|| panic!("YDI names the function {name:?}"));
        assert!(
            function.instructions > 0,
            "{name:?} has instructions in YDI"
        );
        // The body runs from the line the function is declared on to the line before the next
        // function, and every line the table names for it is one of the source's own lines in that
        // range. The prologue's line is 0 and is not a line a person wrote.
        let body_end = declared
            .get(index + 1)
            .map(|(_, next)| *next as u32)
            .unwrap_or(u32::MAX);
        let named: Vec<u32> = function
            .lines
            .iter()
            .map(|(_, source)| *source)
            .filter(|source| *source != 0)
            .collect();
        assert!(!named.is_empty(), "{name:?} names a source line");
        for source_line in &named {
            assert!(
                *source_line >= *line as u32 && *source_line < body_end,
                "{name:?} is declared on line {line} and its body ends before {body_end}, and the \
                 table names line {source_line}"
            );
        }
    }

    // Every line the table names is a line of the source that has code on it, and every entry is in
    // index order inside its function.
    for function in &ydi.functions {
        let mut previous = None;
        for (at, source_line) in &function.lines {
            if let Some(previous) = previous {
                assert!(
                    at > &previous,
                    "{}: the entries are in index order",
                    function.name
                );
            }
            previous = Some(*at);
            if *source_line == 0 {
                continue;
            }
            assert!(
                code_lines.contains(&(*source_line as usize)),
                "{}: line {source_line} has no code in the source: {code_lines:?}",
                function.name
            );
        }
    }
}

/// `yev ydi <program>` prints what the file says, and refuses a file it cannot read.
#[test]
fn the_ydi_command_prints_what_the_file_says() {
    let directory = workspace("command");
    let source_path = directory.join("program.yev");
    std::fs::write(&source_path, PROGRAM).expect("the program is written");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source_path)
        .arg("-o")
        .arg(&binary)
        .arg("--profile")
        .arg("debug")
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the program builds");
    let printed = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("ydi")
        .arg(&binary)
        .output()
        .expect("the reader runs");
    assert!(
        printed.status.success(),
        "the reader accepts the file the build wrote: {}",
        String::from_utf8_lossy(&printed.stderr)
    );
    let text = String::from_utf8_lossy(&printed.stdout).to_string();
    assert!(
        text.contains(&format!("file {}", source_path.display())),
        "the reader names the source: {text:?}"
    );
    for name in ["add", "main"] {
        assert!(
            text.lines()
                .any(|line| line.starts_with(&format!("function {name} "))),
            "the reader names the function {name:?}: {text:?}"
        );
    }

    // A file this reader does not know is refused with the reason, not printed as if it were YDI.
    let broken = directory.join("broken.ydi");
    std::fs::write(&broken, "YDI 9\nfile \"a.yev\"\n").expect("the file is written");
    let refused = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("ydi")
        .arg(&broken)
        .output()
        .expect("the reader runs");
    assert!(
        !refused.status.success(),
        "a version this reader does not write is refused"
    );
    let stderr = String::from_utf8_lossy(&refused.stderr).to_string();
    assert!(
        stderr.contains("this reader knows version"),
        "the refusal names the reason: {stderr:?}"
    );
}

#[test]
fn the_release_build_writes_no_ydi() {
    let directory = workspace("release");
    let source_path = directory.join("program.yev");
    std::fs::write(&source_path, PROGRAM).expect("the program is written");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source_path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the program builds");
    assert!(
        !binary.with_extension("ydi").exists(),
        "the release profile writes no YDI, because it carries no line table"
    );
}

#[test]
fn a_file_this_reader_does_not_know_is_an_error_rather_than_a_guess() {
    for text in [
        "",
        "YDI 2\nfile \"a.yev\"\n",
        "YDI 1\nfile a.yev\n",
        "YDI 1\nfile \"a.yev\"\nscope 0\n",
        "YDI 1\nfile \"a.yev\"\nline 0 1\n",
    ] {
        assert!(
            yev::ydi::parse(text).is_err(),
            "this should not parse: {text:?}"
        );
    }
    let ok = "YDI 1\nfile \"a.yev\"\nfunction \"f\" 2\nline 0 1\nline 1 2\n";
    let parsed = yev::ydi::parse(ok).expect("this parses");
    assert_eq!(parsed.functions.len(), 1);
    assert_eq!(parsed.functions[0].lines, vec![(0, 1), (1, 2)]);
}
