//! The native debugger's first mechanism: a cooperative trap on a line.
//!
//! A trap is a `call` inserted into code that did not expect one, so the tests that matter are the
//! ones that compare a trapped build with the same program built without a trap: the same output,
//! the same exit status, and the stop on standard error where the line begins.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = common::scratch(&format!("native-break-{name}"));
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

/// Build a case with the given arguments, answering the build's exit code and its standard error.
fn build(path: &Path, output: &Path, extra: &[&str]) -> (i32, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_yev"));
    command
        .arg("build")
        .arg(path)
        .arg("--profile")
        .arg("debug")
        .arg("-o")
        .arg(output);
    for argument in extra {
        command.arg(argument);
    }
    let finished = command.output().expect("the build runs");
    (
        finished.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&finished.stderr).to_string(),
    )
}

/// Run a built program, answering its output, its standard error and its exit status.
fn run_binary(path: &Path) -> (String, String, i32) {
    // Through the suite's helper: it retries an executable the writer still has open, which a test
    // that started a program one line after building it will otherwise hit.
    let finished = common::output(path, None).expect("the program runs");
    (
        String::from_utf8_lossy(&finished.stdout).to_string(),
        String::from_utf8_lossy(&finished.stderr).to_string(),
        finished.status.code().unwrap_or(-1),
    )
}

const PROGRAM: &str = "fn add(a: Int64, b: Int64) -> Int64 {\n    let total = a + b;\n    return total;\n}\n\nprint(add(2, 3));\n";

#[test]
fn a_breakpoint_stops_at_the_line_and_the_program_answers_the_same() {
    let path = write_case("stops", PROGRAM);
    let plain = path.with_extension("plain");
    let trapped = path.with_extension("trapped");
    let (built, error) = build(&path, &plain, &[]);
    assert_eq!(built, 0, "the plain build failed: {error}");
    let (built, error) = build(&path, &trapped, &["--break", "2"]);
    assert_eq!(built, 0, "the build with a breakpoint failed: {error}");

    let (plain_out, plain_err, plain_code) = run_binary(&plain);
    let (trapped_out, trapped_err, trapped_code) = run_binary(&trapped);
    assert_eq!(
        plain_out, trapped_out,
        "the trap changed what the program prints"
    );
    assert_eq!(
        plain_code, trapped_code,
        "the trap changed the exit status: {plain_code} and {trapped_code}"
    );
    assert_eq!(plain_err, "", "the plain build wrote to standard error");
    assert_eq!(
        trapped_err,
        "stop at line 2 in add\n    a = 2\n    b = 3\n    total = not yet bound at this line\n",
        "the stop is not the one the line asked for"
    );
}

#[test]
fn a_line_that_carries_no_instruction_is_refused_rather_than_silently_ignored() {
    let path = write_case("nothing", PROGRAM);
    let output = path.with_extension("nothing");
    // Line 5 is the blank line before the `print`: no instruction carries it.
    let (code, error) = build(&path, &output, &["--break", "5"]);
    assert_ne!(code, 0, "a breakpoint that would never fire was accepted");
    assert!(
        error.contains("carries no instruction"),
        "the refusal does not say why: {error}"
    );
}

#[test]
fn a_breakpoint_without_the_line_table_is_refused() {
    let path = write_case("release", PROGRAM);
    let output = path.with_extension("release");
    let finished = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&path)
        .arg("--break")
        .arg("2")
        .arg("-o")
        .arg(&output)
        .output()
        .expect("the build runs");
    assert_ne!(finished.status.code().unwrap_or(-1), 0);
    let error = String::from_utf8_lossy(&finished.stderr).to_string();
    assert!(
        error.contains("needs the line table"),
        "the refusal does not say what a breakpoint needs: {error}"
    );
}

#[test]
fn a_build_with_no_breakpoint_writes_the_object_it_wrote_before() {
    let text = PROGRAM;
    let compiled = yev::compile(&yev::source::Source::new("break.yev", text)).expect("it compiles");
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let plain = yev::native::assembly_with_frames(&module, Some("break.yev")).expect("it emits");
    let none = yev::native::assembly_with_breaks(&module, Some("break.yev"), &[])
        .expect("it emits with no breakpoint");
    assert_eq!(
        plain.text, none.text,
        "a build with no breakpoint is not the object it was"
    );
}

/// A task is a frame on the same stack, and a trap is a call: a breakpoint inside a spawned task
/// stops in that task's frame, which is the difference between a debugger for this machine and a
/// debugger for a thread that does not exist.
#[test]
fn a_breakpoint_inside_a_spawned_task_stops() {
    let text = "fn work() -> Unit {\n    let doubled = 21 * 2;\n    print(doubled);\n    return;\n}\n\nfn starter() -> Unit {\n    let t = spawn(work);\n    join(t);\n    return;\n}\n\nstarter();\n";
    let path = write_case("task", text);
    let output = path.with_extension("task");
    let (built, error) = build(&path, &output, &["--break", "2"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, code) = run_binary(&output);
    assert_eq!(out, "42\n", "the task's own output changed: {out}");
    assert!(
        err.starts_with("stop at line 2 in work\n"),
        "the stop is not the one asked for: {err}"
    );
    assert!(
        err.contains("    doubled = not yet bound at this line\n"),
        "the task's own name is not in its stop: {err}"
    );
    assert_eq!(code, 0);
}

/// A stop prints a name with its value when the frame holds one, the type when the value is of a kind
/// the hook cannot render, and the state when there is no value yet. The three are told apart on
/// purpose: a name left out and a name with a wrong value would look the same to a reader.
#[test]
fn a_stop_prints_the_names_in_scope_with_their_values() {
    let text = "struct Point { x: Int64, y: Int64 }\n\nlet at = Point(1, 2);\nlet flag = true;\nlet label = \"here\";\nlet after = at;\nprint(after.x);\n";
    let path = write_case("values", text);
    let output = path.with_extension("values");
    let (built, error) = build(&path, &output, &["--break", "5", "--break", "7"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, code) = run_binary(&output);
    assert_eq!(code, 0);
    assert_eq!(out, "1\n", "the program's own output changed: {out}");
    assert!(
        err.starts_with("stop at line 5 in main\n"),
        "the stop does not name the function: {err}"
    );
    assert!(
        err.contains("    flag = true\n"),
        "a Bool was not printed: {err}"
    );
    assert!(
        err.contains("    label = here\n"),
        "a String was not printed: {err}"
    );
    assert!(
        err.contains("    at = <Point>\n"),
        "a struct was not printed as its type: {err}"
    );
    assert!(
        err.contains("    at = <Point>\n"),
        "a struct was not printed as its type: {err}"
    );
    assert!(
        err.contains("    label = not yet bound at this line\n"),
        "a name bound below the stop was printed as a value: {err}"
    );
    // The second stop is after every binding, so the same program shows a name with a value and a
    // name without one.
    assert!(
        err.contains("stop at line 7 in main\n"),
        "the second stop is missing: {err}"
    );
    assert!(
        err.contains("    label = here\n"),
        "the second stop did not print the String bound above it: {err}"
    );
    assert!(
        err.matches("    label = ").count() == 2,
        "the name is printed once per stop: {err}"
    );
}

/// The allocator keeps a constant in `%r11` from its definition to its one use, so a constant bound on
/// one line and read on the next is in no word of the frame when the trap on that next line fires. This
/// is the branch a stop would otherwise only claim to have: the value is out of the frame, so the stop
/// says so instead of reading a word that belongs to something else.
#[test]
fn a_value_the_allocator_kept_out_of_the_frame_is_printed_as_that() {
    let path = write_case("register", "let a = 1;\nprint(a + 2);\n");
    let output = path.with_extension("register");
    let (built, error) = build(&path, &output, &["--break", "2"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, code) = run_binary(&output);
    assert_eq!(out, "3\n", "the program's own output changed: {out}");
    assert_eq!(code, 0);
    assert!(
        err.contains("    a = kept in a register, not in the frame\n"),
        "a value kept out of the frame was not printed as that: {err}"
    );
}

/// Stepping is the same trap on every line the module carries: a stop is a line reached, so a line
/// inside a function stops when the call reaches it and the program still runs to its end.
#[test]
fn stepping_stops_on_every_line_the_program_reaches() {
    let path = write_case("step", PROGRAM);
    let output = path.with_extension("step");
    let (built, error) = build(&path, &output, &["--step"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, code) = run_binary(&output);
    assert_eq!(
        out, "5\n",
        "stepping changed what the program prints: {out}"
    );
    assert_eq!(code, 0);
    let stops: Vec<&str> = err
        .lines()
        .filter(|line| line.starts_with("stop at line "))
        .collect();
    assert_eq!(
        stops,
        vec![
            "stop at line 6 in main",
            "stop at line 2 in add",
            "stop at line 3 in add"
        ],
        "the stops are not the lines the program reaches, in order: {err}"
    );
}

/// A watchpoint stops when the name's value changes, and the count is the number of changes the program
/// makes: the first store always stops, whatever it writes, and a store of the value the name already
/// holds does not.
#[test]
fn a_watchpoint_stops_on_every_change_and_not_on_a_repeated_value() {
    let changing = "var n = 0;\nwhile (n < 3) {\n    n = n + 1;\n}\nprint(n);\n";
    let path = write_case("watch", changing);
    let output = path.with_extension("watch");
    let (built, error) = build(&path, &output, &["--watch", "n"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, code) = run_binary(&output);
    assert_eq!(out, "3\n", "the program's own output changed: {out}");
    assert_eq!(code, 0);
    assert_eq!(
        err, "watch n = 0\nwatch n = 1\nwatch n = 2\nwatch n = 3\n",
        "the stops are not the changes the loop makes: {err}"
    );
}

#[test]
fn a_loop_that_assigns_the_same_value_stops_once_for_it() {
    let same =
        "var n = 0;\nvar i = 0;\nwhile (i < 3) {\n    n = 5;\n    i = i + 1;\n}\nprint(n);\n";
    let path = write_case("watch-same", same);
    let output = path.with_extension("watch-same");
    let (built, error) = build(&path, &output, &["--watch", "n"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, code) = run_binary(&output);
    assert_eq!(out, "5\n");
    assert_eq!(code, 0);
    assert_eq!(
        err, "watch n = 0\nwatch n = 5\n",
        "a store of the value the name already holds stopped the run: {err}"
    );
}

#[test]
fn a_build_with_no_watch_writes_the_object_it_wrote_before() {
    let compiled =
        yev::compile(&yev::source::Source::new("watch.yev", PROGRAM)).expect("it compiles");
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let plain = yev::native::assembly_with_frames(&module, Some("watch.yev")).expect("it emits");
    let none = yev::native::assembly_with_watches(&module, Some("watch.yev"), &[], &[])
        .expect("it emits with no watch");
    assert_eq!(
        plain.text, none.text,
        "a build with no watch is not the object it was"
    );
}

/// A watchpoint on a name with no slot to check would build and never fire, which is worse than a
/// refusal: the person would wait for a stop that cannot come.
#[test]
fn a_watchpoint_on_a_name_that_never_reaches_the_frame_is_refused() {
    let path = write_case("watch-register", "let a = 1;\nprint(a + 2);\n");
    let output = path.with_extension("watch-register");
    let (code, error) = build(&path, &output, &["--watch", "a"]);
    assert_ne!(code, 0, "a watchpoint that could never fire was accepted");
    assert!(
        error.contains("`a` has no slot to watch"),
        "the refusal does not name the name: {error}"
    );
    assert!(
        error.contains("never reaches the frame"),
        "the refusal does not say why: {error}"
    );
}

/// A name bound by copying a value that already exists is not bound above its own `let`: the record carries
/// the line the binding is written on, and the stop reads that rather than the slot of the value the name was
/// given, which was made on an earlier line.
#[test]
fn a_name_bound_by_a_copy_is_not_yet_bound_above_its_own_let() {
    let text = "struct Point { x: Int64, y: Int64 }\n\nlet at = Point(1, 2);\nlet after = at;\nprint(after.x);\n";
    let path = write_case("copy-binding", text);
    let above = path.with_extension("copy-above");
    let (built, error) = build(&path, &above, &["--break", "3"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (_, err, _) = run_binary(&above);
    assert!(
        err.contains("    after = not yet bound at this line\n"),
        "a name bound on a later line was printed as a value: {err}"
    );
    let below = path.with_extension("copy-below");
    let (built, error) = build(&path, &below, &["--break", "5"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (_, err, _) = run_binary(&below);
    assert!(
        err.contains("    after = <Point>\n"),
        "a name bound above the stop was not printed: {err}"
    );
}

/// A file this case writes, under the temporary directory and named for the case and the process.
///
/// The path used to be fixed in the source text (`/tmp/yev-stop-handle.txt`), which is one file for
/// every run of every copy of this suite on the machine: two runs writing it at once leave each
/// other's bytes, and nothing removed it afterwards. The assertion reads the debugger's standard
/// error today, so the overlap is latent - it stops being latent the day an assertion reads the file
/// or depends on `create` succeeding.
fn case_file(tag: &str) -> PathBuf {
    common::scratch_path(&format!("stop-{tag}")).with_extension("txt")
}

/// A stop prints a handle as the state the machine holds: the descriptor in its slot is ownership,
/// and the -1 the release writes is a name that no longer holds the file. There is no third state to
/// print, because a released handle is never in scope at a stop - its scope has ended.
#[test]
fn a_stop_prints_a_handle_as_owned() {
    let file = case_file("handle-owned");
    let text = format!(
        "let out = create(\"{}\");\nwrite_text(out, \"written\");\nprint(\"after\");\n",
        file.display()
    );
    let path = write_case("handle-owned", &text);
    let binary = path.with_extension("bin");
    let (built, error) = build(&path, &binary, &["--break", "3"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (out, err, status) = run_binary(&binary);
    assert_eq!(status, 0, "the run did not finish: {err}");
    assert!(
        err.contains("    out = File (owned)\n"),
        "a handle a stop can see was not printed as owned: {err}"
    );
    assert!(out.contains("after"), "the program did not finish: {out}");
    let _ = std::fs::remove_file(&file);
}

/// A name that moved its handle no longer holds it, and the stop says so: the name it went to owns
/// the file. Both names are in scope at a stop inside the block, which is the only place the two
/// states are visible together.
#[test]
fn a_stop_prints_a_handle_that_moved_as_moved() {
    let file = case_file("handle-moved");
    let text = format!(
        "let out = create(\"{}\");\n{{\n    let inner = out;\n    print(\"inside\");\n}}\nprint(\"after\");\n",
        file.display()
    );
    let path = write_case("handle-moved", &text);
    let binary = path.with_extension("bin");
    let (built, error) = build(&path, &binary, &["--break", "4"]);
    assert_eq!(built, 0, "the build failed: {error}");
    let (_, err, status) = run_binary(&binary);
    assert_eq!(status, 0, "the run did not finish: {err}");
    assert!(
        err.contains("    out = File (moved)\n"),
        "the name a handle moved out of was not printed as moved: {err}"
    );
    assert!(
        err.contains("    inner = File (owned)\n"),
        "the name a handle moved to was not printed as owned: {err}"
    );
    let _ = std::fs::remove_file(&file);
}
