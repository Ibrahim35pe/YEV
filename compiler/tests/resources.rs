//! The resource rule of part 11 §11.5: the scope that opens a file releases it, and a
//! resource does not leave that scope.
//!
//! What is checked here is a property of the runtime rather than of one program's
//! output: the count of files a run leaves open. The conformance suite holds the
//! behaviour a program can see, and the refusals that keep a handle in its scope.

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

/// A path under the temporary directory, one per test.
fn path(name: &str) -> String {
    std::env::temp_dir()
        .join(format!("yev-resources-{name}.txt"))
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
