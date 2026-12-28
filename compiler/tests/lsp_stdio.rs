//! The language server on the wire: framing, the JSON it reads and writes, and what it answers when a
//! request cannot be read.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

/// One frame as the protocol writes it.
fn frame(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// Run the server over the given chunks of input, in order, and answer its output and exit code.
fn run(chunks: &[String]) -> (String, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("lsp")
        .arg("--stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the server starts");
    {
        let stdin = child.stdin.as_mut().expect("the server reads stdin");
        for chunk in chunks {
            stdin
                .write_all(chunk.as_bytes())
                .expect("the frame is written");
            stdin.flush().expect("the frame is flushed");
        }
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().expect("the server finishes");
    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        output.status.code().unwrap_or(-1),
    )
}

/// Run the server over a project, with the given chunks of input, in order.
fn run_in(root: &std::path::Path, chunks: &[String]) -> (String, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("lsp")
        .arg("--stdio")
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the server starts");
    {
        let stdin = child.stdin.as_mut().expect("the server reads stdin");
        for chunk in chunks {
            stdin
                .write_all(chunk.as_bytes())
                .expect("the frame is written");
            stdin.flush().expect("the frame is flushed");
        }
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().expect("the server finishes");
    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        output.status.code().unwrap_or(-1),
    )
}

/// The answer carrying an id, wherever it is in the stream: publishing a document's diagnostics is a
/// notification the client also receives, so the index of an answer is not fixed.
fn answer_with_id<'a>(bodies: &'a [String], id: &str) -> &'a String {
    bodies
        .iter()
        .find(|body| body.contains(&format!("\"id\":{id}")))
        .unwrap_or_else(|| panic!("no answer with id {id}: {bodies:?}"))
}

/// The bodies of the frames in some output, in order.
fn bodies(output: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = output;
    while let Some(at) = rest.find("\r\n\r\n") {
        let header = &rest[..at];
        let length: usize = header
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .and_then(|value| value.trim().parse().ok())
            .expect("a frame carries its length");
        let start = at + 4;
        found.push(rest[start..start + length].to_string());
        rest = &rest[start + length..];
    }
    found
}

fn initialize(id: &str) -> String {
    frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"initialize\",\"params\":{{}}}}"
    ))
}

fn shutdown_and_exit() -> Vec<String> {
    vec![
        frame("{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"shutdown\"}"),
        frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"),
    ]
}

/// A `didOpen` body for a path and the text the client holds, with the escapes the protocol needs.
fn did_open(path: &std::path::Path, text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            other => escaped.push(other),
        }
    }
    format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file://{}\",\"languageId\":\"yev\",\"version\":1,\"text\":\"{escaped}\"}}}}}}",
        path.display()
    )
}

#[test]
fn initialize_answers_with_its_capabilities_and_echoes_the_id() {
    let mut chunks = vec![initialize("1")];
    chunks.extend(shutdown_and_exit());
    let (output, code) = run(&chunks);
    assert_eq!(code, 0, "shutdown then exit is exit 0");
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"id\":1"),
        "a number id is echoed as a number: {}",
        bodies[0]
    );
    assert!(
        bodies[0].contains("\"definitionProvider\":true"),
        "the server does not offer definitions: {}",
        bodies[0]
    );
    assert!(
        bodies[0].contains("\"completionProvider\""),
        "the server does not offer completions: {}",
        bodies[0]
    );
}

#[test]
fn a_string_id_is_echoed_as_a_string() {
    let mut chunks = vec![initialize("\"7\"")];
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"id\":\"7\""),
        "a string id was not echoed as a string: {}",
        bodies[0]
    );
}

#[test]
fn two_frames_in_one_write_are_both_answered_in_order() {
    let mut first = initialize("1");
    first.push_str(&frame(
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/definition\",\"params\":{\"textDocument\":{\"uri\":\"file:///no/such/file.yev\"},\"position\":{\"line\":0,\"character\":0}}}",
    ));
    let mut chunks = vec![first];
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"id\":1"),
        "the first answer is not the initialize: {}",
        bodies[0]
    );
    assert!(
        bodies[1].contains("\"id\":2"),
        "the second answer is not the definition: {}",
        bodies[0]
    );
}

#[test]
fn a_header_split_across_writes_is_one_frame() {
    let whole = initialize("1");
    let cut = "Content-Len".len();
    let mut chunks = vec![whole[..cut].to_string(), whole[cut..].to_string()];
    chunks.extend(shutdown_and_exit());
    let (output, code) = run(&chunks);
    assert_eq!(code, 0);
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"capabilities\""),
        "a split header was not read as one frame: {}",
        bodies[0]
    );
}

#[test]
fn a_body_that_is_not_json_is_answered_and_the_next_request_still_is() {
    let mut chunks = vec![frame("this is not json")];
    chunks.push(initialize("2"));
    chunks.extend(shutdown_and_exit());
    let (output, code) = run(&chunks);
    assert_eq!(code, 0);
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"code\":-32700") && bodies[0].contains("\"id\":null"),
        "a body that is not JSON was not answered with a parse error and a null id: {}",
        bodies[0]
    );
    assert!(
        bodies[1].contains("\"capabilities\""),
        "the request after the broken body was not answered: {}",
        bodies[0]
    );
}

#[test]
fn a_frame_with_no_length_is_answered_then_the_stream_ends() {
    let chunks = vec!["Content-Type: application/vscode-jsonrpc\r\n\r\n{}".to_string()];
    let (output, code) = run(&chunks);
    assert_eq!(code, 1, "the stream ended without a shutdown");
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"code\":-32700") && bodies[0].contains("\"id\":null"),
        "a frame with no length was not answered: {}",
        bodies[0]
    );
}

#[test]
fn a_missing_file_is_an_error_and_the_connection_lives() {
    let mut chunks = vec![frame(
        "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"textDocument/definition\",\"params\":{\"textDocument\":{\"uri\":\"file:///no/such/file.yev\"},\"position\":{\"line\":0,\"character\":0}}}",
    )];
    chunks.push(initialize("6"));
    chunks.extend(shutdown_and_exit());
    let (output, code) = run(&chunks);
    assert_eq!(code, 0);
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"code\":-32803") && bodies[0].contains("/no/such/file.yev"),
        "a missing file was not answered with an error naming it: {}",
        bodies[0]
    );
    assert!(
        bodies[1].contains("\"capabilities\""),
        "the connection did not survive the missing file: {}",
        bodies[0]
    );
}

#[test]
fn exit_without_shutdown_is_exit_one() {
    let (_, code) = run(&[frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}")]);
    assert_eq!(code, 1);
}

/// The buffer the client sends is the text the server answers about, escapes and all: a document whose
/// text carries a double quote, a backslash and a character outside the BMP is answered at the position a
/// person would point at, which only holds if the text was decoded byte for byte.
#[test]
fn a_buffer_with_escapes_is_answered_at_the_right_position() {
    let directory = common::scratch("lsp-stdio-buffer");
    let path = directory.join("escaped.yev");
    let text = "let total = 1;\nprint(\"a\\\"b\\\\c\u{1F600}\", total);\n";
    std::fs::write(&path, "let total = 1;\nprint(0);\n").expect("the file on disk differs");
    let mut chunks = vec![frame(&did_open(&path, text))];
    let character = "print(\"a\\\"b\\\\c\u{1F600}\", ".encode_utf16().count();
    chunks.push(frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"textDocument/definition\",\"params\":{{\"textDocument\":{{\"uri\":\"file://{}\"}},\"position\":{{\"line\":1,\"character\":{character}}}}}}}",
        path.display()
    )));
    chunks.extend(shutdown_and_exit());
    let (output, code) = run(&chunks);
    assert_eq!(code, 0);
    let bodies = bodies(&output);
    let answer = answer_with_id(&bodies, "4");
    assert!(
        answer.contains("\"line\":0") && answer.contains("\"character\":4"),
        "the read of `total` did not answer with its declaration, so the buffer is not the text sent: {answer}"
    );
}

/// A buffer open for a module inside a project is what the answer is about, with the rest of the project
/// read from disk: the case an editor hits on the first unsaved keystroke inside a project.
#[test]
fn a_project_answers_from_the_buffer_of_the_module_in_the_editor() {
    let root = common::scratch("lsp-stdio-project");
    std::fs::write(
        root.join("yev.toml"),
        "name = \"app\"\nentry = \"src/main.yev\"\n",
    )
    .expect("the manifest is written");
    std::fs::create_dir_all(root.join("src")).expect("the source directory is made");
    let main = root.join("src/main.yev");
    let util = root.join("src/util.yev");
    std::fs::write(&main, "print(1);\n").expect("the entry on disk is written");
    std::fs::write(
        &util,
        "pub fn greet(name: String) -> String {\n    return name;\n}\n",
    )
    .expect("the module is written");
    let buffer = "import util.{greet};\n\nprint(greet(\"x\"));\n";
    let mut chunks = vec![frame(&did_open(&main, buffer))];
    chunks.push(frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"textDocument/definition\",\"params\":{{\"textDocument\":{{\"uri\":\"file://{}\"}},\"position\":{{\"line\":2,\"character\":6}}}}}}",
        main.display()
    )));
    chunks.extend(shutdown_and_exit());
    let (output, code) = run_in(&root, &chunks);
    assert_eq!(code, 0);
    let bodies = bodies(&output);
    let answer = answer_with_id(&bodies, "4");
    assert!(
        answer.contains(&format!("file://{}", util.display()))
            && answer.contains("\"line\":0")
            && answer.contains("\"character\":7"),
        "the call in the buffer did not answer with the module's declaration, so the answer came from the disk text: {answer}"
    );
}

/// A stated length larger than any number the process can reserve is refused before a byte is read, the
/// client is told why, and the server stays up and answering: a bad byte count from an editor must not be
/// able to take it down.
#[test]
fn a_length_that_would_overflow_the_process_is_refused_and_the_server_lives() {
    let mut chunks = vec!["Content-Length: 18446744073709551615\r\n\r\n".to_string()];
    chunks.push(initialize("8"));
    chunks.extend(shutdown_and_exit());
    let (output, code) = run(&chunks);
    assert_eq!(
        code, 0,
        "the server did not stay up after an impossible length"
    );
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"code\":-32700")
            && bodies[0].contains("18446744073709551615")
            && bodies[0].contains(&yev::lsp_stdio::MAX_FRAME.to_string()),
        "an impossible length was not refused with the length and the maximum named: {}",
        bodies[0]
    );
    assert!(
        bodies[1].contains("\"capabilities\""),
        "the server did not answer the request after an impossible length: {}",
        bodies[1]
    );
}

/// One byte over the maximum is refused the same way.
#[test]
fn a_length_one_over_the_maximum_is_refused() {
    let over = yev::lsp_stdio::MAX_FRAME + 1;
    let mut chunks = vec![format!("Content-Length: {over}\r\n\r\n")];
    chunks.push(initialize("9"));
    chunks.extend(shutdown_and_exit());
    let (output, code) = run(&chunks);
    assert_eq!(code, 0);
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"code\":-32700") && bodies[0].contains(&over.to_string()),
        "one byte over the maximum was not refused: {}",
        bodies[0]
    );
}

/// A length exactly at the maximum is not refused: the frame is read, and what fails is the body that never
/// arrives. This is what stops the limit from being quietly too small for a real file.
#[test]
fn a_length_exactly_at_the_maximum_is_read() {
    let chunks = vec![format!(
        "Content-Length: {}\r\n\r\nshort",
        yev::lsp_stdio::MAX_FRAME
    )];
    let (output, _) = run(&chunks);
    let bodies = bodies(&output);
    assert!(
        bodies[0].contains("\"code\":-32700") && !bodies[0].contains("the most this server reads"),
        "a length at the maximum was refused as too large: {}",
        bodies[0]
    );
    assert!(
        bodies[0].contains("the body was not read"),
        "a body shorter than its length was not reported as one: {}",
        bodies[0]
    );
}

/// Opening a document that does not compile publishes its diagnostics: the code, the severity, the link
/// target and the range, all from the compiler's own report.
#[test]
fn opening_a_document_publishes_its_diagnostics() {
    let directory = common::scratch("lsp-stdio-diagnostics");
    let path = directory.join("broken.yev");
    let mut chunks = vec![frame(&did_open(&path, "let a = 1;\nprint(b);\n"))];
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let bodies = bodies(&output);
    let published = bodies
        .iter()
        .find(|body| body.contains("publishDiagnostics"))
        .unwrap_or_else(|| panic!("nothing was published: {bodies:?}"));
    assert!(
        published.contains("\"code\":\"YEV3005\""),
        "the diagnostic does not carry the compiler's code: {published}"
    );
    assert!(
        published.contains("\"severity\":1"),
        "an error was not published as an error: {published}"
    );
    assert!(
        published.contains("codeDescription") && published.contains("docs/diagnostics.md#yev3005"),
        "the diagnostic does not carry its link target: {published}"
    );
    assert!(
        published.contains("\"line\":1") && published.contains("\"character\":6"),
        "the range is not where the name is written: {published}"
    );
    assert!(
        published.contains("undefined variable `b`"),
        "the message is not the compiler's message: {published}"
    );
}

/// A change that fixes the document publishes an empty list: the squiggle goes when the mistake does.
#[test]
fn a_change_that_fixes_the_document_publishes_nothing_to_report() {
    let directory = common::scratch("lsp-stdio-diagnostics-fixed");
    let path = directory.join("fixed.yev");
    let mut chunks = vec![frame(&did_open(&path, "print(b);\n"))];
    chunks.push(frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didChange\",\"params\":{{\"textDocument\":{{\"uri\":\"file://{}\",\"version\":2}},\"contentChanges\":[{{\"text\":\"print(1);\\n\"}}]}}}}",
        path.display()
    )));
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let all = bodies(&output);
    let published: Vec<&String> = all
        .iter()
        .filter(|body| body.contains("publishDiagnostics"))
        .collect();
    assert_eq!(
        published.len(),
        2,
        "the change published nothing: {published:?}"
    );
    assert!(
        published[0].contains("YEV3005"),
        "the first report does not carry the error: {}",
        published[0]
    );
    assert!(
        published[1].contains("\"diagnostics\":[]"),
        "the fixed document still reports a problem: {}",
        published[1]
    );
}

/// Closing a document publishes an empty list, so a closed tab leaves no squiggles behind.
#[test]
fn closing_a_document_clears_its_diagnostics() {
    let directory = common::scratch("lsp-stdio-diagnostics-closed");
    let path = directory.join("closed.yev");
    let mut chunks = vec![frame(&did_open(&path, "print(b);\n"))];
    chunks.push(frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didClose\",\"params\":{{\"textDocument\":{{\"uri\":\"file://{}\"}}}}}}",
        path.display()
    )));
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let all = bodies(&output);
    let published: Vec<&String> = all
        .iter()
        .filter(|body| body.contains("publishDiagnostics"))
        .collect();
    assert_eq!(
        published.len(),
        2,
        "closing published nothing: {published:?}"
    );
    assert!(
        published[1].contains("\"diagnostics\":[]"),
        "a closed document still reports a problem: {}",
        published[1]
    );
}

/// A document that does not parse publishes the one error the parser stopped at, not an empty list: an empty
/// list would say the file is fine, which is the one thing it is not.
#[test]
fn a_document_that_does_not_parse_publishes_the_parser_error() {
    let directory = common::scratch("lsp-stdio-diagnostics-parse");
    let path = directory.join("unparsed.yev");
    let mut chunks = vec![frame(&did_open(
        &path,
        "fn f( -> Int64 {\n    return 1;\n}\n",
    ))];
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let published = bodies(&output)
        .into_iter()
        .find(|body| body.contains("publishDiagnostics"))
        .unwrap_or_else(|| panic!("nothing was published"));
    assert!(
        published.contains("\"code\":\"YEV2"),
        "a file that does not parse published no parser error: {published}"
    );
    assert!(
        !published.contains("\"diagnostics\":[]"),
        "a file that does not parse published an empty list: {published}"
    );
}

/// The linter's findings are published beside the compiler's: a program the compiler accepts can still have
/// something worth a hint, and the hint carries its own code and link at warning severity.
#[test]
fn a_lint_finding_is_published_as_a_warning() {
    let directory = common::scratch("lsp-stdio-lint");
    let path = directory.join("linted.yev");
    let text = "fn f() -> Int64 {\n    let unused = 1;\n    return 2;\n}\n\nprint(f());\n";
    let mut chunks = vec![frame(&did_open(&path, text))];
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let published = bodies(&output)
        .into_iter()
        .find(|body| body.contains("publishDiagnostics"))
        .unwrap_or_else(|| panic!("nothing was published"));
    assert!(
        published.contains("\"code\":\"YEV7001\""),
        "the lint finding was not published: {published}"
    );
    assert!(
        published.contains("\"severity\":2"),
        "a lint finding was published as an error: {published}"
    );
    assert!(
        published.contains("docs/diagnostics.md#yev7001"),
        "the lint finding does not carry its link: {published}"
    );
}

/// A `textDocument/rename` request, with the new name escaped the way the protocol needs it.
fn rename_request(
    id: &str,
    path: &std::path::Path,
    line: usize,
    character: usize,
    to: &str,
) -> String {
    frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/rename\",\"params\":{{\"textDocument\":{{\"uri\":\"file://{}\"}},\"position\":{{\"line\":{line},\"character\":{character}}},\"newName\":\"{to}\"}}}}",
        path.display()
    ))
}

/// A `textDocument/prepareRename` request.
fn prepare_rename(id: &str, path: &std::path::Path, line: usize, character: usize) -> String {
    frame(&format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"textDocument/prepareRename\",\"params\":{{\"textDocument\":{{\"uri\":\"file://{}\"}},\"position\":{{\"line\":{line},\"character\":{character}}}}}}}",
        path.display()
    ))
}

#[test]
fn a_rename_answers_an_edit_for_every_place_the_name_is_written() {
    let directory = common::scratch("lsp-stdio-rename");
    let path = directory.join("renamed.yev");
    let text = "fn f() -> Int64 {\n    let a = 1;\n    return a;\n}\n\nprint(f());\n";
    let mut chunks = vec![frame(&did_open(&path, text))];
    chunks.push(rename_request("2", &path, 1, 8, "answer"));
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let published = bodies(&output)
        .into_iter()
        .find(|body| body.contains("\"id\":2"))
        .unwrap_or_else(|| panic!("the rename was not answered"));
    assert!(
        published.contains("documentChanges"),
        "the answer is not a workspace edit: {published}"
    );
    assert!(
        published.contains("\"version\":1"),
        "the edit does not carry the version it was computed against: {published}"
    );
    assert_eq!(
        published.matches("\"newText\":\"answer\"").count(),
        2,
        "the declaration and its use are the two places the name is written: {published}"
    );
}

#[test]
fn a_rename_that_would_capture_is_refused_with_its_reason() {
    let directory = common::scratch("lsp-stdio-rename-capture");
    let path = directory.join("capture.yev");
    let text = "fn f() -> Int64 {\n    let a = 1;\n    let b = 2;\n    print(a);\n    return b;\n}\n\nprint(f());\n";
    let mut chunks = vec![frame(&did_open(&path, text))];
    chunks.push(rename_request("2", &path, 1, 8, "b"));
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let answered = bodies(&output)
        .into_iter()
        .find(|body| body.contains("\"id\":2"))
        .unwrap_or_else(|| panic!("the rename was not answered"));
    assert!(
        answered.contains("already names something"),
        "a rename that would change what a line means was not refused: {answered}"
    );
    assert!(
        !answered.contains("documentChanges"),
        "a refused rename still answered an edit: {answered}"
    );
}

#[test]
fn a_rename_on_a_file_with_errors_says_what_to_do() {
    let directory = common::scratch("lsp-stdio-rename-broken");
    let path = directory.join("broken.yev");
    let text = "fn f() -> Int64 {\n    let a = nosuchthing;\n    return a;\n}\n\nprint(f());\n";
    let mut chunks = vec![frame(&did_open(&path, text))];
    chunks.push(rename_request("2", &path, 1, 8, "answer"));
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let answered = bodies(&output)
        .into_iter()
        .find(|body| body.contains("\"id\":2"))
        .unwrap_or_else(|| panic!("the rename was not answered"));
    assert!(
        answered.contains("this file has errors"),
        "the refusal does not say why there is nothing to rename: {answered}"
    );
}

#[test]
fn prepare_rename_answers_the_name_under_the_cursor_and_refuses_a_keyword() {
    let directory = common::scratch("lsp-stdio-prepare-rename");
    let path = directory.join("prepared.yev");
    let text = "fn f() -> Int64 {\n    let a = 1;\n    return a;\n}\n\nprint(f());\n";
    let mut chunks = vec![frame(&did_open(&path, text))];
    chunks.push(prepare_rename("2", &path, 1, 8));
    chunks.push(prepare_rename("3", &path, 0, 0));
    chunks.extend(shutdown_and_exit());
    let (output, _) = run(&chunks);
    let named = bodies(&output)
        .into_iter()
        .find(|body| body.contains("\"id\":2"))
        .unwrap_or_else(|| panic!("the prepare was not answered"));
    assert!(
        named.contains("\"placeholder\":\"a\""),
        "the prepare does not say which name it would rename: {named}"
    );
    assert!(
        named.contains("\"range\""),
        "the prepare has no range: {named}"
    );
    let keyword = bodies(&output)
        .into_iter()
        .find(|body| body.contains("\"id\":3"))
        .unwrap_or_else(|| panic!("the prepare on a keyword was not answered"));
    assert!(
        !keyword.contains("\"range\""),
        "a keyword was offered as a name to rename: {keyword}"
    );
    assert!(
        keyword.contains("no name here"),
        "the refusal on a keyword does not say what is wrong: {keyword}"
    );
}
