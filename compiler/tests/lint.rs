//! The linter's acceptance: it reports what a rule is about in an accepted program, and it can be
//! silenced two ways - `--allow` for a run and `// allow(...)` in the source (part 14).

mod common;

use std::path::PathBuf;
use std::process::{Command, Output};

/// A function with a binding nothing reads and a statement after its `return`.
const LOUD: &str = "fn f(n: Int64) -> Int64 {\n    let unused = 3;\n    return n;\n    print(n);\n}\n\nprint(f(2));\n";

/// The same program with nothing for the linter to say.
const CLEAN: &str = "fn f(n: Int64) -> Int64 {\n    return n + 1;\n}\n\nprint(f(2));\n";

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = common::scratch(&format!("lint-tests-{name}"));
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

fn lint(path: &PathBuf, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("lint")
        .arg(path)
        .args(arguments)
        .output()
        .expect("yev lint runs")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Both rules fire, each with its code and the line it is about, and the run answers 0 because a lint
/// is not a refusal.
#[test]
fn a_binding_nothing_reads_and_a_statement_after_return_are_both_reported() {
    let path = write_case("loud", LOUD);
    let run = lint(&path, &[]);
    assert_eq!(
        run.status.code(),
        Some(0),
        "a lint is not a refusal, so the run answers 0: {}",
        stderr(&run)
    );
    let text = stderr(&run);
    assert!(
        text.contains("warning[YEV7001]: `unused` is bound here and never read in its function"),
        "the unused binding is not reported: {text}"
    );
    assert!(
        text.contains(":2:9"),
        "the report does not point at the binding: {text}"
    );
    assert!(
        text.contains(
            "warning[YEV7002]: a statement after `return` in the same block can never run"
        ),
        "the statement after the return is not reported: {text}"
    );
    assert!(
        text.contains(":4:5"),
        "the report does not point at the statement that cannot run: {text}"
    );
}

/// A program with nothing to say about it is silent.
#[test]
fn a_program_with_no_lint_says_nothing() {
    let path = write_case("clean", CLEAN);
    let run = lint(&path, &[]);
    assert_eq!(run.status.code(), Some(0));
    assert!(
        stderr(&run).is_empty(),
        "a clean program was not silent: {}",
        stderr(&run)
    );
}

/// `--allow` silences the code it names and leaves the other one alone.
#[test]
fn allow_silences_one_code_and_not_the_other() {
    let path = write_case("allow", LOUD);
    let run = lint(&path, &["--allow", "YEV7001"]);
    let text = stderr(&run);
    assert_eq!(run.status.code(), Some(0));
    assert!(
        !text.contains("YEV7001"),
        "the allowed code was reported anyway: {text}"
    );
    assert!(
        text.contains("YEV7002"),
        "allowing one code silenced another: {text}"
    );
}

/// `// allow(...)` on the line above a declaration silences what that declaration binds.
#[test]
fn a_comment_silences_the_line_it_covers() {
    let path = write_case(
        "comment",
        "fn f(n: Int64) -> Int64 {\n    // allow(YEV7001)\n    let unused = 3;\n    return n;\n}\n\nprint(f(2));\n",
    );
    let run = lint(&path, &[]);
    assert_eq!(run.status.code(), Some(0));
    assert!(
        stderr(&run).is_empty(),
        "the comment did not silence the lint it covers: {}",
        stderr(&run)
    );
}

/// `--deny` makes a lint an error and the run answers 1.
#[test]
fn deny_makes_a_lint_an_error_and_the_run_answers_one() {
    let path = write_case("deny", LOUD);
    let run = lint(&path, &["--deny", "YEV7002"]);
    let text = stderr(&run);
    assert_eq!(
        run.status.code(),
        Some(1),
        "a denied lint did not make the run fail: {text}"
    );
    assert!(
        text.contains("error[YEV7002]"),
        "the denied lint was not reported as an error: {text}"
    );
    assert!(
        text.contains("warning[YEV7001]"),
        "the lint that was not denied lost its severity: {text}"
    );
}

/// A closure bound to a name and called by that name is read by the call.
///
/// The call's callee is a name rather than an expression, so a walk that visited only the arguments
/// called this binding unused while the program ran and printed `1`. The program is run here as well
/// as linted: a case that did not run would prove nothing about the lint being wrong.
#[test]
fn a_closure_called_by_its_name_is_read() {
    let path = write_case(
        "closure",
        "fn f() -> Int64 {\n    let g = fn (n: Int64) -> Int64 { return n; };\n    return g(1);\n}\n\nprint(f());\n",
    );
    let run = lint(&path, &[]);
    assert_eq!(run.status.code(), Some(0));
    assert!(
        stderr(&run).is_empty(),
        "a binding that a call reads was reported unused: {}",
        stderr(&run)
    );
    let ran = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(&path)
        .output()
        .expect("yev run runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout).trim(),
        "1",
        "the case does not run, so it proves nothing about the lint"
    );
}

/// A string that looks like a silencing comment is a string, on the line above and on the line itself.
#[test]
fn a_string_that_looks_like_a_comment_does_not_silence() {
    for (name, text) in [
        (
            "above",
            "fn f(n: Int64) -> Int64 {\n    let s = \"// allow(YEV7001)\";\n    let unused = 3;\n    return n;\n}\n\nprint(f(2));\n",
        ),
        (
            "same",
            "fn f(n: Int64) -> Int64 {\n    let unused = 3; print(\"// allow(YEV7001)\");\n    return n;\n}\n\nprint(f(2));\n",
        ),
    ] {
        let path = write_case(&format!("string-{name}"), text);
        let run = lint(&path, &[]);
        assert!(
            stderr(&run).contains("YEV7001"),
            "a string silenced a lint on the {name} line: {}",
            stderr(&run)
        );
    }
}

/// A block comment that mentions the form does not silence: only a `//` comment does.
#[test]
fn a_block_comment_that_mentions_the_form_does_not_silence() {
    let path = write_case(
        "block-comment",
        "fn f(n: Int64) -> Int64 {\n    /* allow(YEV7001) is how you silence this */\n    let unused = 3;\n    return n;\n}\n\nprint(f(2));\n",
    );
    let run = lint(&path, &[]);
    assert!(
        stderr(&run).contains("YEV7001"),
        "a block comment silenced a lint it only mentions: {}",
        stderr(&run)
    );
}

/// `yev lint` reads directories through the same walk as `yev doc`: a marked cache is not linted, and a
/// folder named `target` that is not a cache is.
#[test]
fn the_walk_does_not_lint_a_cache_and_does_lint_a_folder_called_target() {
    let directory = common::scratch("lint-cache-tag");
    let source = directory.join("src");
    std::fs::create_dir_all(&source).expect("a directory");
    std::fs::write(
        source.join("a.yev"),
        "fn a(n: Int64) -> Int64 {\n    let unused = 1;\n    return n;\n}\n\nprint(a(1));\n",
    )
    .expect("a file");

    let cache = directory.join("target");
    std::fs::create_dir_all(&cache).expect("a directory");
    std::fs::write(
        cache.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .expect("a tag");
    std::fs::write(
        cache.join("copied.yev"),
        "fn c(n: Int64) -> Int64 {\n    let cache_binding = 1;\n    return n;\n}\n\nprint(c(1));\n",
    )
    .expect("a file");

    let named = directory.join("vendor").join("target");
    std::fs::create_dir_all(&named).expect("a directory");
    std::fs::write(
        named.join("d.yev"),
        "fn d(n: Int64) -> Int64 {\n    let named_binding = 1;\n    return n;\n}\n\nprint(d(1));\n",
    )
    .expect("a file");

    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("lint")
        .arg(&directory)
        .output()
        .expect("yev lint runs");
    let text = stderr(&run);
    assert!(
        text.contains("`unused`"),
        "the source file was not linted: {text}"
    );
    assert!(
        text.contains("`named_binding`"),
        "a folder named `target` that is not a cache was skipped: {text}"
    );
    assert!(
        !text.contains("`cache_binding`"),
        "a file inside a marked cache was linted: {text}"
    );
}

/// A directory symlink that points at its own parent does not make `yev lint` run forever.
///
/// This is the shape that hangs the walk on a real repository: a vendored checkout linked into
/// `src/`, a `latest -> ..` shortcut, anything that names an ancestor. The walk does not descend
/// into a symlinked directory, and it keeps the set of directories it has entered, so the command
/// finishes and answers instead of looping. Without the two guards it does not return at all, which
/// is what the deadline on the command turns into a failed test rather than a run that never comes
/// back.
#[test]
fn a_symlink_to_its_own_parent_does_not_make_the_walk_run_forever() {
    let directory = common::scratch("lint-symlink");
    std::fs::create_dir_all(directory.join("sub")).expect("a directory");
    std::fs::write(directory.join("sub").join("loud.yev"), LOUD).expect("a file");
    std::os::unix::fs::symlink("..", directory.join("sub").join("loop"))
        .expect("a symlink to the parent");
    let run = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("lint")
            .arg(&directory),
    );
    assert_eq!(
        run.status.code(),
        Some(0),
        "the walk did not finish, or the linter refused the program: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    // One file, one report. Following the link reports the same file again under another path, and
    // again, until the path is too long for the filesystem to answer: forty-one times on this box
    // before the walk stops on that error rather than on a rule.
    let reported = String::from_utf8_lossy(&run.stderr)
        .matches("YEV7001")
        .count();
    assert_eq!(
        reported,
        1,
        "the same file was reported {reported} times: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}
