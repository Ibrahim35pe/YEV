//! The query layer's acceptance: `yev lsp` answers from the resolve pass's record, and a position is
//! 1-based in both parts.

mod common;

use std::path::Path;
use std::process::Command;

fn write_case(name: &str, text: &str) -> common::ScratchFile {
    let directory = common::scratch();
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    // The directory travels with the file: dropping it here would remove the case the caller asks about.
    directory.keep(path)
}

fn ask(path: &Path, at: &str, question: &str) -> String {
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("lsp")
        .arg(path)
        .arg("--at")
        .arg(at)
        .arg(question)
        .output()
        .expect("yev lsp runs");
    assert!(
        run.status.success(),
        "`yev lsp` failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout).expect("the answer is text")
}

fn ask_in_project(root: &Path, file: &str, at: &str, question: &str) -> String {
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("lsp")
        .arg(root)
        .arg("--file")
        .arg(file)
        .arg("--at")
        .arg(at)
        .arg(question)
        .output()
        .expect("yev lsp runs");
    assert!(
        run.status.success(),
        "`yev lsp` failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout).expect("the answer is text")
}

fn ask_with_buffer(path: &Path, buffer: &Path, at: &str, question: &str) -> String {
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("lsp")
        .arg(path)
        .arg("--text")
        .arg(buffer)
        .arg("--at")
        .arg(at)
        .arg(question)
        .output()
        .expect("yev lsp runs");
    assert!(
        run.status.success(),
        "`yev lsp` failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout).expect("the answer is text")
}

/// One place in a file, as the answer prints it.
fn place(path: &Path, line: usize, column: usize) -> String {
    format!(
        "{{\"path\":\"{}\",\"line\":{line},\"column\":{column}}}",
        path.display()
    )
}

/// One answer line, as the command prints it.
fn expected(path: &Path, question: &str, answer: &str) -> String {
    format!(
        "{{\"path\":\"{}\",\"question\":\"{question}\",\"answer\":{answer}}}\n",
        path.display()
    )
}

/// A read of a name answers with the declaration it resolved to, and every read and the declaration
/// are the references.
#[test]
fn a_name_answers_with_its_declaration_and_its_references() {
    let path = write_case(
        "one",
        "fn f(n: Int64) -> Int64 {\n    return n;\n}\n\nprint(f(1));\n",
    );
    assert_eq!(
        ask(&path, "2:12", "--definition"),
        expected(&path, "definition", &place(&path, 1, 6)),
        "the read of `n` does not answer with the parameter"
    );
    assert_eq!(
        ask(&path, "2:12", "--references"),
        expected(
            &path,
            "references",
            &format!("[{},{}]", place(&path, 1, 6), place(&path, 2, 12))
        ),
        "the references are not the declaration and the one read"
    );
}

/// A use BEFORE a later binding of the same name answers with the earlier one: a name bound again
/// later in the same scope does not reach back and capture the reads that came before it.
#[test]
fn a_use_before_a_later_binding_answers_with_the_earlier_one() {
    let path = write_case(
        "shadow",
        "fn f() -> Int64 {\n    let x = 1;\n    print(x);\n    let x = 2;\n    print(x);\n    return x;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        ask(&path, "3:11", "--definition"),
        expected(&path, "definition", &place(&path, 2, 9)),
        "the first read answers with the later binding"
    );
    assert_eq!(
        ask(&path, "5:11", "--definition"),
        expected(&path, "definition", &place(&path, 4, 9)),
        "the second read does not answer with the binding after it"
    );
}

/// A name bound in a block and a function of the same name: the local is what a read answers with.
#[test]
fn a_local_with_a_functions_name_answers_with_the_local() {
    let path = write_case(
        "localshadow",
        "fn f() -> Int64 {\n    return 1;\n}\n\nfn g() -> Int64 {\n    let f = 2;\n    return f;\n}\n",
    );
    assert_eq!(
        ask(&path, "7:12", "--definition"),
        expected(&path, "definition", &place(&path, 6, 9)),
        "the read answers with the function rather than the local that shadows it"
    );
}

/// Completion answers the names in scope at the position and no others.
#[test]
fn completion_answers_the_names_in_scope() {
    let path = write_case(
        "scope",
        "fn f(n: Int64) -> Int64 {\n    let m = 1;\n    return n;\n}\n",
    );
    assert_eq!(
        ask(&path, "3:13", "--completion"),
        expected(&path, "completion", "[\"f\",\"m\",\"n\"]"),
        "completion does not answer the names in scope"
    );
}

/// A call answers with the declaration of the function it names, wherever that is written.
#[test]
fn a_call_answers_with_the_function_declared_below_it() {
    let path = write_case(
        "call",
        "print(f(1));\n\nfn f(n: Int64) -> Int64 {\n    return n;\n}\n",
    );
    assert_eq!(
        ask(&path, "1:7", "--definition"),
        expected(&path, "definition", &place(&path, 3, 4)),
        "a call does not answer with the declaration of the function it names"
    );
    assert_eq!(
        ask(&path, "1:7", "--references"),
        expected(
            &path,
            "references",
            &format!("[{},{}]", place(&path, 1, 7), place(&path, 3, 4))
        ),
        "the references of a function are not its one call and its declaration"
    );
}

/// A builtin has no declaration in the file, and the answer says so rather than pointing at the use.
#[test]
fn a_builtin_has_no_declaration_in_the_file() {
    let path = write_case(
        "builtin",
        "fn f() -> Int64 {\n    return 1;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        ask(&path, "5:1", "--definition"),
        expected(&path, "definition", "null"),
        "a builtin's name answered with a declaration this file does not hold"
    );
}

/// A type is an item too: its name is offered wherever the question is asked, and its declaration
/// answers a question about it.
#[test]
fn a_type_is_offered_and_answers_with_its_declaration() {
    let path = write_case(
        "type",
        "print(\"x\");\n\nstruct Point {\n    x: Int64,\n}\n",
    );
    assert_eq!(
        ask(&path, "1:7", "--completion"),
        expected(&path, "completion", "[\"Point\"]"),
        "completion does not offer a type declared below the position"
    );
    assert_eq!(
        ask(&path, "3:8", "--definition"),
        expected(&path, "definition", &place(&path, 3, 8)),
        "a type's declaration does not answer with itself"
    );
}

/// A name bound later in the same block is not in scope yet, so completion must not offer it:
/// taking the offer would write a program the checker refuses.
#[test]
fn completion_does_not_offer_a_name_bound_later_in_the_block() {
    let path = write_case(
        "later",
        "fn f() -> Int64 {\n    let a = 1;\n    print(a);\n    let b = 2;\n    return b;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        ask(&path, "3:11", "--completion"),
        expected(&path, "completion", "[\"a\",\"f\"]"),
        "completion offers a name bound after the position"
    );
}

/// The same name is offered once the position is past the line that binds it.
#[test]
fn completion_offers_a_name_bound_above_the_position() {
    let path = write_case(
        "above",
        "fn f() -> Int64 {\n    let a = 1;\n    print(a);\n    let b = 2;\n    return b;\n}\n\nprint(f());\n",
    );
    assert_eq!(
        ask(&path, "5:12", "--completion"),
        expected(&path, "completion", "[\"a\",\"b\",\"f\"]"),
        "completion does not offer a name bound above the position"
    );
}

/// A project is answered across its modules: a call in one file answers with the declaration in
/// another, and completion offers the public function of the other module and not the private one.
#[test]
fn a_project_answers_across_its_modules() {
    let root = common::scratch();
    std::fs::write(
        root.join("yev.toml"),
        "name = \"app\"\nentry = \"src/main.yev\"\n",
    )
    .expect("the manifest is written");
    std::fs::create_dir_all(root.join("src")).expect("the source directory is made");
    let main = root.join("src/main.yev");
    let util = root.join("src/util.yev");
    std::fs::write(&main, "import util.{greet};\n\nprint(greet(\"x\"));\n")
        .expect("the entry is written");
    std::fs::write(
        &util,
        "pub fn greet(name: String) -> String {\n    return name;\n}\n\nfn secret() -> Int64 {\n    return 1;\n}\n",
    )
    .expect("the module is written");
    assert_eq!(
        ask_in_project(&root, "src/main.yev", "3:7", "--definition"),
        expected(&main, "definition", &place(&util, 1, 8)),
        "a call to another module's function does not answer with its declaration"
    );
    assert_eq!(
        ask_in_project(&root, "src/main.yev", "3:7", "--completion"),
        expected(&main, "completion", "[\"greet\"]"),
        "completion does not offer the public function of another module under the name its own file writes, and nothing private"
    );
}

/// The question is about the buffer in hand, not the file on disk: an editor asks about what is on the
/// screen, which is not what the file says while it is being typed.
#[test]
fn a_buffer_answers_and_not_the_file_on_disk() {
    let path = write_case(
        "buffer",
        "fn f() -> Int64 {\n    return 1;\n}\n\nprint(1);\n",
    );
    let directory = path
        .parent()
        .expect("the case has a directory")
        .to_path_buf();
    let buffer = directory.join("buffer-text.yev");
    std::fs::write(
        &buffer,
        "fn f() -> Int64 {\n    return 1;\n}\n\nprint(f());\n",
    )
    .expect("the buffer is written");
    assert_eq!(
        ask_with_buffer(&path, &buffer, "5:7", "--definition"),
        expected(&path, "definition", &place(&path, 1, 4)),
        "the answer came from the file on disk rather than the buffer"
    );
}

/// The column counts characters: a line with an emoji before the position lands where a person points.
#[test]
fn a_column_counts_characters_and_not_bytes() {
    let path = write_case("emoji", "let s = 1;\nprint(\"\u{1F600}\", s);\n");
    assert_eq!(
        ask(&path, "2:12", "--definition"),
        expected(&path, "definition", &place(&path, 1, 5)),
        "the column was counted in bytes rather than characters"
    );
}

/// A buffer that does not parse still answers a completion, from a scan of its text, and the answer says
/// it is partial: a file being typed is not a file that compiles.
#[test]
fn a_buffer_that_does_not_parse_answers_a_partial_completion() {
    let path = write_case("broken", "fn f() -> Int64 {\n    return 1;\n}\n");
    let directory = path
        .parent()
        .expect("the case has a directory")
        .to_path_buf();
    let buffer = directory.join("broken-buffer.yev");
    std::fs::write(
        &buffer,
        "fn f() -> Int64 {\n    let alpha = 1;\n    print(\n",
    )
    .expect("the buffer is written");
    assert_eq!(
        ask_with_buffer(&path, &buffer, "3:11", "--completion"),
        format!(
            "{{\"path\":\"{}\",\"question\":\"completion\",\"answer\":[\"Int64\",\"alpha\",\"f\",\"print\"],\"partial\":true}}\n",
            path.display()
        ),
        "a buffer that does not parse did not answer a partial completion"
    );
}

/// A type name written in an annotation is a use: a question on it answers with the declaration, and a
/// question on the declaration finds every place the type is written.
#[test]
fn a_type_name_in_a_type_position_is_a_use() {
    let path = write_case(
        "typeposition",
        "struct Point {\n    x: Int64,\n}\n\nfn f(p: Point) -> Int64 {\n    let q: Point = p;\n    return 0;\n}\n",
    );
    assert_eq!(
        ask(&path, "5:9", "--definition"),
        expected(&path, "definition", &place(&path, 1, 8)),
        "a type name in a parameter does not answer with the declaration"
    );
    assert_eq!(
        ask(&path, "1:8", "--references"),
        expected(
            &path,
            "references",
            &format!(
                "[{},{},{}]",
                place(&path, 1, 8),
                place(&path, 5, 9),
                place(&path, 6, 12)
            )
        ),
        "the references of a type do not include the places it is written"
    );
}

/// A type written in a struct's field or an enum's case is a use too: the declaration's own written types
/// are part of what the file says about a name.
#[test]
fn a_type_written_in_a_declaration_is_a_use() {
    let path = write_case(
        "declarationtypes",
        "struct Point {\n    x: Int64,\n}\n\nenum Shape {\n    Circle(value: Point),\n    Empty,\n}\n\nstruct Segment {\n    head: Point,\n    tail: Point,\n}\n",
    );
    assert_eq!(
        ask(&path, "6:19", "--definition"),
        expected(&path, "definition", &place(&path, 1, 8)),
        "a type written in an enum's case does not answer with the declaration"
    );
    assert_eq!(
        ask(&path, "1:8", "--references"),
        expected(
            &path,
            "references",
            &format!(
                "[{},{},{},{}]",
                place(&path, 1, 8),
                place(&path, 6, 19),
                place(&path, 11, 11),
                place(&path, 12, 11)
            )
        ),
        "the references of a type do not include its fields and cases"
    );
}
