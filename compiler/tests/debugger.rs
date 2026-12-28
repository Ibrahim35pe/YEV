//! The debugger's acceptance: a program stopped where it is told to stop, a variable read at the
//! stop, a task tree displayed, and the run continued to completion.
//!
//! Two rules hold the whole file together. A stop's read of a name has to agree with what the program
//! itself prints, so the debugger cannot satisfy the test by agreeing with itself. And the program's
//! output under a debugger is byte for byte what the same program writes without one, so a debugger
//! that swallowed a statement, ran one twice, or wrote its own trace into the program's output is red
//! rather than merely different.

mod common;

use yev::debugger::{Breakpoint, Debugger};
use yev::source::Source;

/// What a run under a debugger answered: the program's output, the debugger's trace, and what each
/// breakpoint answered.
fn debug(
    text: &str,
    breaks: Vec<usize>,
    prints: Vec<&str>,
    tasks: bool,
) -> (String, String, Vec<Breakpoint>) {
    let source = Source::new("debug.yev", text);
    let directory = common::scratch("debugger");
    let compiled = yev::compile(&source).expect("the program compiles");
    let mut trace = Vec::new();
    let mut output = Vec::new();
    let mut debugger = Debugger::new(
        breaks,
        prints.iter().map(|name| name.to_string()).collect(),
        tasks,
        &mut trace,
    );
    yev::run_observed(&source, &directory, &mut output, &mut debugger).expect("the program runs");
    let report = debugger.report(compiled.program(), compiled.source());
    (
        String::from_utf8(output).expect("the program writes text"),
        String::from_utf8(trace).expect("the trace is text"),
        report,
    )
}

/// The same program with nothing watching it.
fn plain(text: &str) -> String {
    let source = Source::new("debug.yev", text);
    let directory = common::scratch("debugger-plain");
    let mut output = Vec::new();
    yev::run_in(&source, &directory, &mut output).expect("the program runs");
    String::from_utf8(output).expect("the program writes text")
}

/// A program whose inner block shadows an outer name, and prints the inner one.
const SHADOWED: &str = "var x = 1;\n{\n    var x = 2;\n    print(x);\n}\nprint(x);\n";

/// A program with a loop, a branch that never runs, and a line that holds no statement.
const LOOP: &str =
    "var i = 0;\nwhile (i < 3) {\n    i = i + 1;\n}\nif (false) {\n    print(0);\n}\nprint(i);\n";

/// A stop reads the name the program would read, and the program's own output says so.
///
/// The oracle: the stop is on the `print(x)` line, the program prints `x` there, and the debugger's
/// read has to be the line the program prints. A debugger that walked outward from the innermost
/// scope, or cached a name once, answers 1 where the program says 2.
#[test]
fn a_stop_reads_the_value_the_program_itself_prints() {
    let (output, trace, report) = debug(SHADOWED, vec![4], vec!["x"], false);
    assert_eq!(
        output, "2\n1\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(
        output,
        plain(SHADOWED),
        "a run under a debugger does not write what the same run writes without one"
    );
    assert_eq!(
        report,
        vec![Breakpoint::Fired(1)],
        "the breakpoint did not stop"
    );
    assert!(
        trace.contains("stop 4:5 in the program"),
        "the stop is not where it was set: {trace:?}"
    );
    assert!(
        trace.contains("  x = 2"),
        "the stop read the outer name, or none: {trace:?}"
    );
    // The oracle, stated as one comparison: what the debugger read is what the program printed.
    let printed = output.lines().next().expect("the program printed a line");
    assert!(
        trace.contains(&format!("  x = {printed}")),
        "the debugger's read and the program's own line disagree: {trace:?}"
    );
    // The stopped statement ran exactly once: one `2` in the output, not two.
    assert_eq!(
        output.matches('2').count(),
        1,
        "the statement the debugger stopped on ran more than once"
    );
    assert!(
        !output.contains("stop"),
        "the debugger wrote its trace into the program's output: {output:?}"
    );
}

/// A breakpoint in a loop stops every time the line runs, and the two ways of not stopping are told
/// apart: a line that holds no statement is not the same as a statement that never ran.
#[test]
fn a_loop_stops_every_time_and_the_two_refusals_are_different() {
    let (output, trace, report) = debug(LOOP, vec![3, 6, 4], vec!["i"], false);
    assert_eq!(
        output, "3\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(
        output,
        plain(LOOP),
        "a run under a debugger does not write what the same run writes without one"
    );
    assert_eq!(
        report,
        vec![
            // Line 3 is the loop body, which runs three times: every stop has to happen, which is
            // also what a debugger that lost its observer after the first stop would fail.
            Breakpoint::Fired(3),
            // Line 6 holds a statement inside `if (false)`, and it never runs.
            Breakpoint::NeverRan,
            // Line 4 holds only the closing brace of the loop.
            Breakpoint::NoStatement,
        ],
        "the breakpoints did not answer what they should: {report:?}"
    );
    assert_eq!(
        trace.matches("stop 3:").count(),
        3,
        "the loop line did not stop three times: {trace:?}"
    );
}

/// A stop inside a task shows the task that is running, and the run finishes the task it started.
#[test]
fn a_stop_inside_a_task_names_the_task_that_is_running() {
    let program = "fn worker() -> Unit {\n    print(\"worker\");\n}\nlet t = spawn(worker);\njoin(t);\nprint(\"done\");\n";
    let (output, trace, report) = debug(program, vec![2], Vec::new(), true);
    assert_eq!(
        output, "worker\ndone\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(
        output,
        plain(program),
        "a run under a debugger does not write what the same run writes without one"
    );
    assert_eq!(
        report,
        vec![Breakpoint::Fired(1)],
        "the breakpoint inside the task did not stop"
    );
    assert!(
        trace.contains("tasks: 1 created, task 0 running"),
        "the task tree does not name the running task: {trace:?}"
    );
    assert!(
        trace.contains("  0: root, running"),
        "the task tree does not give the task its parent and state: {trace:?}"
    );
}

/// A task tree is displayed at a stop, and it says what is running when nothing was spawned.
#[test]
fn a_stop_displays_the_task_tree() {
    let program = "var i = 0;\nwhile (i < 1) {\n    i = i + 1;\n}\nprint(i);\n";
    let (output, trace, report) = debug(program, vec![3], Vec::new(), true);
    assert_eq!(
        output, "1\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(report, vec![Breakpoint::Fired(1)]);
    assert!(
        trace.contains("tasks: 0 created, the program itself running"),
        "the task tree does not say what is running: {trace:?}"
    );
}
