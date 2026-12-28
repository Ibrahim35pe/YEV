//! The query layer's acceptance: `yev lsp` answers from the resolve pass's record, and a position is
//! 1-based in both parts.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = common::scratch(&format!("lsp-tests-{name}"));
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

fn ask(path: &PathBuf, at: &str, question: &str) -> String {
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
        format!(
            "{{\"path\":\"{}\",\"question\":\"definition\",\"answer\":{{\"line\":1,\"column\":6}}}}\n",
            path.display()
        ),
        "the read of `n` does not answer with the parameter"
    );
    assert_eq!(
        ask(&path, "2:12", "--references"),
        format!(
            "{{\"path\":\"{}\",\"question\":\"references\",\"answer\":[{{\"line\":1,\"column\":6}},{{\"line\":2,\"column\":12}}]}}\n",
            path.display()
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
        format!(
            "{{\"path\":\"{}\",\"question\":\"definition\",\"answer\":{{\"line\":2,\"column\":9}}}}\n",
            path.display()
        ),
        "the first read answered with the later binding"
    );
    assert_eq!(
        ask(&path, "5:11", "--definition"),
        format!(
            "{{\"path\":\"{}\",\"question\":\"definition\",\"answer\":{{\"line\":4,\"column\":9}}}}\n",
            path.display()
        ),
        "the second read did not answer with the binding that reaches it"
    );
}

/// The names in scope at a position are the completion, and a name out of scope is not in it.
#[test]
fn completion_answers_the_names_in_scope() {
    let path = write_case(
        "complete",
        "fn f(n: Int64) -> Int64 {\n    let inner = n;\n    return inner;\n}\n\nprint(f(1));\n",
    );
    let answer = ask(&path, "3:12", "--completion");
    assert!(
        answer.contains("\"n\"") && answer.contains("\"inner\""),
        "the names in scope are missing: {answer}"
    );
    let outside = ask(&path, "6:7", "--completion");
    assert!(
        !outside.contains("\"inner\""),
        "a name inside a function was offered outside it: {outside}"
    );
}

/// A name that is a function is resolved but bound by no scope, and the answer says so rather than
/// pointing at the call.
#[test]
fn a_call_to_a_function_has_no_declaration_in_the_file() {
    let path = write_case(
        "call",
        "fn f(n: Int64) -> Int64 {\n    return n;\n}\n\nprint(f(1));\n",
    );
    assert_eq!(
        ask(&path, "5:7", "--definition"),
        format!(
            "{{\"path\":\"{}\",\"question\":\"definition\",\"answer\":null}}\n",
            path.display()
        ),
        "a function's name answered with a declaration this file does not hold"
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
        format!(
            "{{\"path\":\"{}\",\"question\":\"completion\",\"answer\":[\"a\"]}}\n",
            path.display()
        ),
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
        format!(
            "{{\"path\":\"{}\",\"question\":\"completion\",\"answer\":[\"a\",\"b\"]}}\n",
            path.display()
        ),
        "completion does not offer a name bound above the position"
    );
}
