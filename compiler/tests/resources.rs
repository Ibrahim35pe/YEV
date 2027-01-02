//! The resource rule of part 11 §11.5: the scope that opens a file releases it, and a
//! resource does not leave that scope.
//!
//! What is checked here is a property of the runtime rather than of one program's
//! output: the count of files a run leaves open. The conformance suite holds the
//! behaviour a program can see, and the refusals that keep a handle in its scope.

mod common;

use yev::Source;

/// Run a program and answer what it printed and how many files it left open.
fn run(text: &str) -> (String, usize) {
    let source = Source::new("test.yev", text);
    let mut out = Vec::new();
    let open = yev::run_counting_handles(&source, &mut out).expect("the program should run");
    (
        String::from_utf8(out).expect("the program's output is UTF-8"),
        open,
    )
}

/// A path under the temporary directory, one per test and one per process.
fn path(name: &str) -> String {
    common::scratch_path(&format!("resources-{name}"))
        .with_extension("txt")
        .display()
        .to_string()
}

#[test]
fn a_scope_that_ends_releases_what_it_opened() {
    let path = path("scope");
    let program = format!(
        r#"
{{
    let first = create("{path}");
    write_text(first, "one");
    {{
        let second = create("{path}.second");
        write_text(second, "two");
    }}
    print("inner scope left");
}}
fn leaves_early(open_here: Int64) -> Int64 {{
    let handle = create("{path}.third");
    write_text(handle, "three");
    if (open_here == 1) {{
        return 7;
    }}
    return 8;
}}
print(leaves_early(1));
var count = 0;
while (count < 3) {{
    let each = open("{path}.third");
    if (count == 1) {{
        break;
    }}
    count = count + 1;
}}
"#
    );
    let (out, open) = run(&program);
    assert_eq!(out, "inner scope left\n7\n");
    assert_eq!(open, 0, "a program left {open} files open");
}

#[test]
fn the_release_flushes_what_the_scope_wrote() {
    let path = path("flush");
    // The text is written through a buffered writer, so it is in the file only if the
    // scope's end flushed it: the second scope reads what the first one wrote.
    let program = format!(
        r#"
{{
    let out = create("{path}");
    write_text(out, "written inside the scope");
}}
let input = open("{path}");
print(read_text(input));
"#
    );
    let (out, open) = run(&program);
    assert_eq!(out, "written inside the scope\n");
    assert_eq!(open, 0);
}

#[test]
fn a_file_opened_at_the_top_level_is_released_when_the_program_ends() {
    let path = path("top");
    let program = format!(
        r#"
let handle = create("{path}");
write_text(handle, "top level");
print("done");
"#
    );
    let (out, open) = run(&program);
    assert_eq!(out, "done\n");
    assert_eq!(open, 0);
    let written = std::fs::read_to_string(&path).expect("the file the program wrote");
    assert_eq!(written, "top level");
}

#[test]
fn a_handle_moved_into_an_inner_scope_is_released_there() {
    let path = path("moved");
    // The handle is opened outside the block and moved into it, so the block that owns
    // it after the move is the one that releases it (part 11 §11.5).
    let program = format!(
        r#"
let out = create("{path}");
{{
    let inner = out;
    write_text(inner, "moved");
}}
let input = open("{path}");
print(read_text(input));
"#
    );
    let (out, open) = run(&program);
    assert_eq!(out, "moved\n");
    assert_eq!(open, 0);
}

#[test]
fn read_bytes_answers_none_for_a_missing_file_and_some_of_nothing_for_an_empty_one() {
    let full = path("read-bytes");
    std::fs::write(&full, [0u8, 65, 255]).expect("the file is written");
    let empty = path("read-bytes-empty");
    std::fs::write(&empty, []).expect("the empty file is written");
    let program = format!(
        r#"
let present: ?List<Int64> = read_bytes("{full}");
let missing: ?List<Int64> = read_bytes("{full}.absent");
let nothing: ?List<Int64> = read_bytes("{empty}");
if (missing == none) {{ print("missing none"); }} else {{ print("missing some"); }}
if (nothing == none) {{ print("empty none"); }} else {{ print("empty some"); }}
let bytes: List<Int64> = present ?? [];
print(len(bytes));
print(bytes[0]);
print(bytes[1]);
print(bytes[2]);
print(len(nothing ?? []));
"#
    );
    let (printed, open) = run(&program);
    assert_eq!(
        printed, "missing none\nempty some\n3\n0\n65\n255\n0\n",
        "a missing file is `none`, an empty one is `some` of nothing, and the bytes are the file's"
    );
    assert_eq!(open, 0, "reading a file leaves no handle open");
}

#[test]
fn read_bytes_of_something_that_is_not_a_path_is_refused_when_the_program_is_checked() {
    let source = Source::new(
        "test.yev",
        "let bytes = read_bytes(1);\nprint(len(bytes ?? []));\n",
    );
    let refused = yev::compile(&source).expect_err("a number is not a path");
    assert_eq!(refused.code, "YEV3136", "{}", refused.message);
}

/// The bytes a program wrote, read back as the numbers they are.
///
/// `write_bytes` is the byte sink beside `write_text`, and the point of it is that a byte above 127
/// survives the trip: a text cannot hold one, so a sink built on text would answer 195 and 169 for
/// `0xc3` and `0xa9` where the program wrote two bytes.
#[test]
fn the_bytes_a_program_writes_are_the_bytes_it_wrote() {
    let path = path("bytes");
    let program = format!(
        r#"
{{
    let file = create("{path}");
    write_bytes(file, [0, 127, 128, 195, 255, 10]);
}}
let read = read_bytes("{path}") ?? [];
var i = 0;
while (i < len(read)) {{
    print(int_text(read[i]));
    i = i + 1;
}}
"#
    );
    let (out, open) = run(&program);
    assert_eq!(out, "0\n127\n128\n195\n255\n10\n");
    assert_eq!(open, 0, "the scope that opened the file released it");
}

/// A value that is not a byte stops the run, and the sentence names the value.
#[test]
fn a_value_that_is_not_a_byte_stops_the_run() {
    let path = path("byte-range");
    let program = format!(
        r#"
{{
    let file = create("{path}");
    write_bytes(file, [1, 256]);
}}
"#
    );
    let source = Source::new("test.yev", program);
    let mut out = Vec::new();
    let failure = yev::run_counting_handles(&source, &mut out).expect_err("the run stops");
    let report = failure.message.clone();
    assert!(
        report.contains("0 to 255") && report.contains("256"),
        "the sentence names the range and the value: {report}"
    );
}
