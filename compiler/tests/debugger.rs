//! The debugger's acceptance: a program stopped where it is told to stop, a variable read at the
//! stop, a task tree displayed, and the run continued to completion.
//!
//! Two rules hold the whole file together. A stop's read of a name has to agree with what the program
//! itself prints, so the debugger cannot satisfy the test by agreeing with itself. And the program's
//! output under a debugger is byte for byte what the same program writes without one, so a debugger
//! that swallowed a statement, ran one twice, or wrote its own trace into the program's output is red
//! rather than merely different.

mod common;

use yev::debugger::{Breakpoint, Debugger, Record, Watchpoint, Why};
use yev::source::Source;

/// What a run under a debugger answered: the program's output, the debugger's trace, what each
/// breakpoint and each watchpoint answered, and every stop it made.
struct Run {
    output: String,
    trace: String,
    report: Vec<Breakpoint>,
    watched: Vec<Watchpoint>,
    stops: Vec<Record>,
}

/// What a run under a debugger answered: the program's output, the debugger's trace, and what each
/// breakpoint answered.
fn debug(
    text: &str,
    breaks: Vec<usize>,
    prints: Vec<&str>,
    tasks: bool,
) -> (String, String, Vec<Breakpoint>) {
    let run = debug_with(text, breaks, Vec::new(), prints, 0, tasks);
    (run.output, run.trace, run.report)
}

/// The same, with watchpoints and stepping.
fn debug_with(
    text: &str,
    breaks: Vec<usize>,
    watches: Vec<&str>,
    prints: Vec<&str>,
    step: usize,
    tasks: bool,
) -> Run {
    let source = Source::new("debug.yev", text);
    // Named here rather than by the caller: every test in this binary comes through this helper, and
    // one fixed name would be one directory wiped under whichever test is using it.
    let directory = common::scratch_unnamed();
    let compiled = yev::compile(&source).expect("the program compiles");
    let mut trace = Vec::new();
    let mut output = Vec::new();
    let mut debugger = Debugger::new(
        breaks,
        watches.iter().map(|name| name.to_string()).collect(),
        prints.iter().map(|name| name.to_string()).collect(),
        step,
        tasks,
        &mut trace,
    );
    yev::run_observed(&source, &directory, &mut output, &mut debugger).expect("the program runs");
    let report = debugger.report(compiled.program(), compiled.source());
    let watched = debugger.watched();
    let stops = debugger.stops().to_vec();
    Run {
        output: String::from_utf8(output).expect("the program writes text"),
        trace: String::from_utf8(trace).expect("the trace is text"),
        report,
        watched,
        stops,
    }
}

/// The frame lines a trace prints for its first stop: the ones that name a frame and the names it
/// owns.
fn frames(trace: &str) -> Vec<String> {
    trace
        .lines()
        .skip_while(|line| !line.starts_with("stop "))
        .skip(1)
        .filter(|line| line.starts_with("  "))
        .map(|line| line.trim().to_string())
        .collect()
}

/// The same program with nothing watching it.
fn plain(text: &str) -> String {
    let source = Source::new("debug.yev", text);
    // Named here rather than by the caller: this helper runs for many tests in this binary.
    let directory = common::scratch_unnamed();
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
    let (output, trace, report) = debug(LOOP, vec![2, 3, 6, 4], vec!["i"], false);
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
            // Line 2 is the `while` header: the statement is entered once, and the loop's turns are
            // the body's statements, so a header breakpoint stops once and not once per turn.
            Breakpoint::Fired(1),
            // Line 3 is in the loop's body, which runs three times: every stop has to happen, which
            // is also what a debugger that lost its observer after the first stop would fail.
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

/// A debugger that starts another run from inside its own stop is refused, and says why.
///
/// A stop is where a debugger reads the program, not where it runs one: the refusal is a panic with
/// that sentence, on the thread, and it is held here because the sentence is what a person reads when
/// they hit it.
#[test]
fn a_stop_that_runs_another_program_is_refused() {
    use yev::interp::{Observer, Stop};

    struct Reenter {
        directory: std::path::PathBuf,
    }

    impl Observer for Reenter {
        fn statement(&mut self, _stop: &Stop<'_>) {
            let source = Source::new("inner.yev", "print(1);\n");
            let mut out = Vec::new();
            let mut trace = Vec::new();
            let mut inner = Debugger::new(Vec::new(), Vec::new(), Vec::new(), 0, false, &mut trace);
            let _ = yev::run_observed(&source, &self.directory, &mut out, &mut inner);
        }
    }

    let program = "print(1);\nprint(2);\n";
    let source = Source::new("outer.yev", program);
    let directory = common::scratch("debugger-reenter");
    let mut observer = Reenter {
        directory: directory.clone(),
    };
    let mut out = Vec::new();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = yev::run_observed(&source, &directory, &mut out, &mut observer);
    }));
    let payload = caught.expect_err("a stop that ran another program was allowed");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default();
    assert!(
        message.contains("called back into the interpreter"),
        "the refusal does not say what happened: {message:?}"
    );
}

/// A panic in a stop reaches the caller instead of being swallowed, and the process still works
/// afterwards.
///
/// This is what the test holds, and it is narrower than it once claimed: the panic happens on the
/// run thread, which dies with the panic, so a later run on this thread stops whether or not anything
/// was put back. The unwind half of the guard is not observable while every run has a thread of its
/// own; `docs/debugger.md` says why, and says when that would stop being true.
#[test]
fn a_panic_in_a_stop_reaches_the_caller_and_the_process_still_works() {
    use yev::interp::{Observer, Stop};

    struct Explodes;

    impl Observer for Explodes {
        fn statement(&mut self, _stop: &Stop<'_>) {
            panic!("the debugger itself failed");
        }
    }

    let program = "print(1);\n";
    let source = Source::new("boom.yev", program);
    let directory = common::scratch("debugger-boom");
    let mut observer = Explodes;
    let mut out = Vec::new();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = yev::run_observed(&source, &directory, &mut out, &mut observer);
    }));
    assert!(
        caught.is_err(),
        "the callback's panic did not reach the test"
    );

    // The next run still stops. This is the process working afterwards, not a check on the flag:
    // the flag lived on the run thread, which the panic took with it.
    let (output, trace, report) = debug(SHADOWED, vec![4], vec!["x"], false);
    assert_eq!(output, "2\n1\n");
    assert_eq!(
        report,
        vec![Breakpoint::Fired(1)],
        "the flag was not put back"
    );
    assert!(
        trace.contains("stop 4:5"),
        "the later stop did not happen: {trace:?}"
    );
}

/// `yev debug`: the program's own output is untouched, the trace goes to standard error, and what
/// each breakpoint answered is reported at the end.
#[test]
fn the_command_writes_the_program_to_stdout_and_the_debugger_to_stderr() {
    use std::process::Command;

    let directory = common::scratch("debugger-command");
    let program = directory.join("program.yev");
    std::fs::write(&program, LOOP).expect("a file");
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("debug")
        .arg(&program)
        .arg("--break")
        .arg("3")
        .arg("--break")
        .arg("6")
        .arg("--print")
        .arg("i")
        .arg("--tasks")
        .output()
        .expect("yev debug runs");
    assert_eq!(
        run.status.code(),
        Some(0),
        "the run did not complete: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "3\n",
        "the program's own output is not what the same program writes without a debugger"
    );
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains("stop 3:5"),
        "the stop is not on stderr: {stderr}"
    );
    // The stop is before the statement runs, so the first stop reads `i` as 0 and the statement
    // that follows it is what makes it 1.
    assert!(
        stderr.contains("  i = 0"),
        "the name read is not on stderr: {stderr}"
    );
    assert!(
        stderr.contains("tasks: 0 created, the program itself running"),
        "the task tree is not on stderr: {stderr}"
    );
    assert!(
        stderr.contains("breakpoint 0: stopped 3 times"),
        "the breakpoint report is not on stderr: {stderr}"
    );
    assert!(
        stderr.contains("breakpoint 1: never ran"),
        "the breakpoint that never ran is not reported: {stderr}"
    );
}

/// A program that calls a function from a function, each with a name of its own.
const NESTED: &str = "fn inner(a: Int) -> Int {\n    let b = a + 1;\n    return b;\n}\nfn outer() -> Int {\n    let c = 10;\n    return inner(c);\n}\nprint(outer());\n";

/// The stack at a stop is a list of frames, and each frame shows its own names and no other frame's.
///
/// The oracle is the program's own scoping: `a` belongs to `inner` and `c` belongs to `outer`, so a
/// frame that lists every name in scope, or a stack of one frame holding all of them, is red. This is
/// the test that holds the boundary between frames: without it a frame cannot say which scopes are
/// its own.
#[test]
fn the_stack_is_a_list_of_frames_each_with_its_own_names() {
    let run = debug_with(NESTED, vec![2], Vec::new(), Vec::new(), 0, false);
    assert_eq!(
        run.output, "11\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(run.output, plain(NESTED));
    assert_eq!(run.report, vec![Breakpoint::Fired(1)]);
    assert_eq!(
        run.stops.len(),
        1,
        "one breakpoint stopped more than once: {:?}",
        run.trace
    );
    let stack = &run.stops[0].stack;
    assert_eq!(
        stack
            .iter()
            .map(|frame| frame.function.as_str())
            .collect::<Vec<_>>(),
        vec!["the program", "outer", "inner"],
        "the stack is not the calls in progress, outermost first: {stack:?}"
    );
    assert_eq!(
        stack[1].values,
        vec![(String::from("c"), String::from("10"))],
        "the caller's frame does not show its own name, or shows the callee's"
    );
    assert_eq!(
        stack[2].values,
        vec![(String::from("a"), String::from("10"))],
        "the callee's frame does not show its own name, or shows the caller's"
    );
    assert_eq!(
        frames(&run.trace),
        vec![
            String::from("the program:"),
            String::from("outer: c = 10"),
            String::from("inner: a = 10"),
        ],
        "the trace does not print the stack it recorded: {:?}",
        run.trace
    );
}

/// A program whose watched name is untouched by a loop that runs three times.
const WATCHED: &str =
    "var x = 0;\nvar i = 0;\nwhile (i < 3) {\n    i = i + 1;\n}\nx = 5;\nprint(x);\n";

/// A watchpoint is a change between two statement boundaries, so a loop that runs three times
/// without touching the watched name stops nothing, and the one assignment to it stops once.
#[test]
fn a_watchpoint_stops_when_the_value_changes_and_not_when_the_line_runs() {
    let run = debug_with(WATCHED, Vec::new(), vec!["x"], Vec::new(), 0, false);
    assert_eq!(
        run.output, "5\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(run.output, plain(WATCHED));
    assert!(
        run.report.is_empty(),
        "no breakpoint was given, so none can report"
    );
    assert_eq!(
        run.watched,
        vec![Watchpoint::Changed(1)],
        "the watchpoint did not answer what it should: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops.len(),
        1,
        "a watchpoint on a name the loop never touched stopped for the loop: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops[0].line, 7,
        "the stop is not the boundary after the change: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops[0].why,
        Why::Watchpoint(0),
        "the stop does not say why it happened"
    );
    assert!(
        run.stops[0].stack[0]
            .values
            .contains(&(String::from("x"), String::from("5"))),
        "the stop's frame does not show the new value: {:?}",
        run.stops[0].stack
    );
}

/// A run that steps two statements stops on the two statements that follow the breakpoint.
const STEPPED: &str = "var x = 1;\nvar y = 2;\nprint(x + y);\nprint(x);\n";

/// Stepping stops once per statement, and a step's stop is a different reason from a breakpoint's.
#[test]
fn stepping_stops_on_each_of_the_statements_that_follow() {
    let run = debug_with(STEPPED, vec![1], Vec::new(), Vec::new(), 2, false);
    assert_eq!(
        run.output, "3\n1\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(run.output, plain(STEPPED));
    assert_eq!(run.report, vec![Breakpoint::Fired(1)]);
    assert_eq!(
        run.stops.iter().map(|stop| stop.line).collect::<Vec<_>>(),
        vec![1, 2, 3],
        "stepping did not stop on exactly the statements that follow the stop: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops.iter().map(|stop| stop.why).collect::<Vec<_>>(),
        vec![Why::Breakpoint(0), Why::Step, Why::Step],
        "a step was not told apart from the breakpoint that started it: {:?}",
        run.trace
    );
}

/// `yev debug --watch`: the watchpoint is a command flag, it stops where the value changes, and the
/// run's own output is untouched. A count of zero is refused rather than read as "do not step".
#[test]
fn the_command_watches_a_name_and_refuses_a_step_of_zero() {
    use std::process::Command;

    let directory = common::scratch("debugger-command-watch");
    let program = directory.join("watched.yev");
    std::fs::write(&program, WATCHED).expect("a file");
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("debug")
        .arg(&program)
        .arg("--watch")
        .arg("x")
        .output()
        .expect("yev debug runs");
    assert_eq!(
        run.status.code(),
        Some(0),
        "the run did not complete: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "5\n",
        "the program's own output is not what the same program writes without a debugger"
    );
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains("stop 7:1 in the program (watchpoint 0)"),
        "the watchpoint did not stop where the value changed: {stderr}"
    );
    assert!(
        stderr.contains("watchpoint 0: changed 1 times"),
        "the watchpoint report is not on stderr: {stderr}"
    );

    let refused = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("debug")
        .arg(&program)
        .arg("--step")
        .arg("0")
        .output()
        .expect("yev debug runs");
    assert_eq!(
        refused.status.code(),
        Some(2),
        "a step of zero was not refused: {}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("`--step` needs a count of at least one"),
        "the refusal does not say what is wrong"
    );
}

/// A program that calls a closure from the top level: the closure's parameter belongs to the
/// closure's frame.
const CLOSURE: &str =
    "let f = fn (p: Int64) -> Int64 {\n    print(p);\n    return p;\n};\nprint(f(9));\n";

/// The closure's frame owns its parameter, and the caller's frame does not.
///
/// The oracle is the program's own scoping: `p` is the closure's name and `f` is the top level's,
/// so a stop that shows `p` in the caller's frame, or shows the closure's frame empty, is red. This
/// is the test that holds the closure push site, which the nested-call test could not reach.
#[test]
fn a_closure_frame_owns_its_parameter_and_the_caller_does_not() {
    let run = debug_with(CLOSURE, vec![2], Vec::new(), Vec::new(), 0, false);
    assert_eq!(
        run.output, "9\n9\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(run.output, plain(CLOSURE));
    assert_eq!(run.report, vec![Breakpoint::Fired(1)]);
    assert_eq!(
        run.stops[0]
            .stack
            .iter()
            .map(|frame| frame.function.as_str())
            .collect::<Vec<_>>(),
        vec!["the program", "an anonymous function"],
        "the closure is not a frame of its own: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops[0].stack[0].values,
        vec![(String::from("f"), String::from("<function>"))],
        "the caller's frame does not hold the name it bound, or holds the callee's"
    );
    assert_eq!(
        run.stops[0].stack[1].values,
        vec![(String::from("p"), String::from("9"))],
        "the closure's frame does not own its parameter: {:?}",
        run.trace
    );
}

/// A program whose task binds a name of its own and prints it.
const IN_TASK: &str = "fn worker() -> Unit {\n    let local = 5;\n    print(local);\n}\nlet t = spawn(worker);\njoin(t);\n";

/// A stop inside a spawned task shows the task's own frame, holding the task's own names.
///
/// The oracle is the task tree on the same stop: it says task 0 is running, so the stack has to say
/// whose statements are running. A stack that shows only the top level, with the task's local
/// attributed to it, is red.
#[test]
fn a_stop_inside_a_task_shows_the_task_frame_and_its_own_names() {
    let run = debug_with(IN_TASK, vec![3], Vec::new(), Vec::new(), 0, true);
    assert_eq!(
        run.output, "5\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(run.output, plain(IN_TASK));
    assert_eq!(run.report, vec![Breakpoint::Fired(1)]);
    assert_eq!(
        run.stops[0]
            .stack
            .iter()
            .map(|frame| frame.function.as_str())
            .collect::<Vec<_>>(),
        vec!["the program", "worker"],
        "the task's frame is not on the stack: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops[0].stack[1].values,
        vec![(String::from("local"), String::from("5"))],
        "the task's frame does not own the task's local: {:?}",
        run.trace
    );
    assert!(
        !run.stops[0].stack[0]
            .values
            .iter()
            .any(|(name, _)| name == "local"),
        "the task's local was attributed to the top level: {:?}",
        run.trace
    );
}

/// A name that leaves scope and comes back with another value is a change.
const REENTERED: &str = "fn f(n: Int64) -> Unit {\n    print(n);\n}\nf(1);\nf(2);\n";

/// A watchpoint follows a name across calls: `n` is 1 in the first call and 2 in the second, and a
/// watch that reports `never changed` has missed a change it was asked to report.
#[test]
fn a_watchpoint_sees_a_name_that_leaves_scope_and_returns_with_another_value() {
    let run = debug_with(REENTERED, Vec::new(), vec!["n"], Vec::new(), 0, false);
    assert_eq!(run.output, "1\n2\n", "the program's output changed");
    assert_eq!(
        run.watched,
        vec![Watchpoint::Changed(1)],
        "the watch missed the second call's value: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops.len(),
        1,
        "one change is one stop: {:?}",
        run.trace
    );
    assert_eq!(
        run.stops[0].line, 2,
        "the stop is not the second call's print"
    );
}

/// A watched collection whose value changes is a change. `push` answers a new list and leaves the
/// old one untouched - a list is a value (part 07 §7.2) - so the binding is what changes.
const COLLECTION: &str = "var xs = [1];\nprint(1);\nxs = push(xs, 2);\nprint(2);\n";

/// A watch on a collection sees the collection change, rather than the same text it printed before.
///
/// The second half is the one that keeps the first honest: a bare `push(xs, 2)` changes nothing at
/// all, because `push` answers a new list, so a watch that stayed silent there is right rather than
/// blind. The two together say what a watch on a collection watches: the value bound to the name.
#[test]
fn a_watchpoint_on_a_collection_sees_its_value_change_and_not_a_new_list_it_ignored() {
    let run = debug_with(COLLECTION, Vec::new(), vec!["xs"], Vec::new(), 0, false);
    assert_eq!(run.output, "1\n2\n", "the program's output changed");
    assert_eq!(
        run.watched,
        vec![Watchpoint::Changed(1)],
        "the watch on a collection missed the new list bound to it: {:?}",
        run.trace
    );
    assert_eq!(run.stops[0].line, 4, "the stop is not after the assignment");

    let ignored = "let xs = [1];\nprint(1);\npush(xs, 2);\nprint(2);\n";
    let quiet = debug_with(ignored, Vec::new(), vec!["xs"], Vec::new(), 0, false);
    assert_eq!(quiet.output, "1\n2\n");
    assert_eq!(
        quiet.watched,
        vec![Watchpoint::NeverChanged],
        "a watch stopped for a `push` whose answer the program threw away: {:?}",
        quiet.trace
    );
}

/// `--step` with no other stop stops on the statements from the start of the run.
const SHORT: &str = "print(1);\nprint(2);\n";

/// A step count alone is not inert: it stops on the statements it names, and a count past the end of
/// the run stops at the end and ends the run without a message.
#[test]
fn a_step_count_alone_stops_from_the_start_of_the_run() {
    let run = debug_with(SHORT, Vec::new(), Vec::new(), Vec::new(), 99, false);
    assert_eq!(run.output, "1\n2\n", "the program's output changed");
    assert!(run.report.is_empty(), "no breakpoint was given");
    assert_eq!(
        run.stops.iter().map(|stop| stop.line).collect::<Vec<_>>(),
        vec![1, 2],
        "a step count alone did not stop on the statements: {:?}",
        run.trace
    );
    assert!(
        run.stops.iter().all(|stop| stop.why == Why::Step),
        "a stop from a step count alone does not say it is a step: {:?}",
        run.trace
    );
}

/// A task spawned inside a task: both tasks are running, so both are frames.
const NESTED_TASKS: &str = "fn inner() -> Unit {\n    let deep = 7;\n    print(deep);\n}\nfn outer() -> Unit {\n    let mid = 3;\n    let t = spawn(inner);\n    join(t);\n}\nlet t2 = spawn(outer);\njoin(t2);\n";

/// A stop inside a task spawned by a task shows both task frames, each with its own names.
///
/// The oracle is the program's own scoping: `mid` belongs to `outer` and `deep` to `inner`, and the
/// outer task is still running while the queue drains the inner one, so a stack that carries only the
/// innermost task attributes `mid` to the program. That is the misattribution the single task frame
/// made, one level down, and this test is what holds the stack of them.
#[test]
fn a_task_spawned_inside_a_task_shows_both_task_frames() {
    let run = debug_with(NESTED_TASKS, vec![3], Vec::new(), Vec::new(), 0, true);
    assert_eq!(
        run.output, "7\n",
        "the program's own output changed under the debugger"
    );
    assert_eq!(run.output, plain(NESTED_TASKS));
    assert_eq!(run.report, vec![Breakpoint::Fired(1)]);
    let stack = &run.stops[0].stack;
    assert_eq!(
        stack
            .iter()
            .map(|frame| frame.function.as_str())
            .collect::<Vec<_>>(),
        vec!["the program", "outer", "inner"],
        "the stack is not the two tasks and the top level: {:?}",
        run.trace
    );
    assert!(
        stack[1]
            .values
            .contains(&(String::from("mid"), String::from("3"))),
        "the outer task's frame does not own its own name: {:?}",
        stack
    );
    assert!(
        stack[2]
            .values
            .contains(&(String::from("deep"), String::from("7"))),
        "the inner task's frame does not own its own name: {:?}",
        stack
    );
    assert!(
        !stack[0].values.iter().any(|(name, _)| name == "mid"),
        "the outer task's name was attributed to the program: {:?}",
        stack
    );
}

/// A program whose loop runs three times, for a script to stop inside.
const SCRIPTED: &str = "var i = 0;\nwhile (i < 3) {\n    i = i + 1;\n}\nprint(i);\n";

/// `yev debug --script`: the commands are read at the stops, and each one is a flag spelled out.
///
/// The first stop is the first statement, because a command can only be given at a stop; then the
/// script sets a breakpoint, reads a name, and continues three times. The oracle is the program's own
/// output, which is untouched: `3`, once, with three stops on the line that makes it.
#[test]
fn a_script_sets_a_breakpoint_reads_a_name_and_continues() {
    use std::process::Command;

    let directory = common::scratch("debugger-script");
    let program = directory.join("scripted.yev");
    std::fs::write(&program, SCRIPTED).expect("a file");
    let script = directory.join("commands.txt");
    std::fs::write(&script, "break 3\nprint i\ncontinue\ncontinue\ncontinue\n").expect("a script");

    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("debug")
        .arg(&program)
        .arg("--script")
        .arg(&script)
        .output()
        .expect("yev debug runs");
    assert_eq!(
        run.status.code(),
        Some(0),
        "the run did not complete: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "3\n",
        "the program's own output is not what the same program writes without a debugger"
    );
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains("stop 1:1 in the program (step)"),
        "the scripted run did not stop at its first statement: {stderr}"
    );
    assert!(
        stderr.contains("breakpoint 0 set on line 3"),
        "the script's breakpoint was not set: {stderr}"
    );
    assert_eq!(
        stderr
            .matches("stop 3:5 in the program (breakpoint 0)")
            .count(),
        3,
        "the breakpoint did not stop on every turn: {stderr}"
    );
    assert!(
        stderr.contains("  i = <not in scope>"),
        "the script's read did not answer where the name was not bound: {stderr}"
    );
    assert!(
        stderr.contains("breakpoint 0: stopped 3 times"),
        "the report is not what the run answered: {stderr}"
    );
}

/// A command the loop does not know is reported and does not end the run.
#[test]
fn a_script_with_an_unknown_command_says_so_and_the_run_finishes() {
    use std::process::Command;

    let directory = common::scratch("debugger-script-unknown");
    let program = directory.join("scripted.yev");
    std::fs::write(&program, SCRIPTED).expect("a file");
    let script = directory.join("commands.txt");
    std::fs::write(&script, "bogus\ncontinue\n").expect("a script");

    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("debug")
        .arg(&program)
        .arg("--script")
        .arg(&script)
        .output()
        .expect("yev debug runs");
    assert_eq!(run.status.code(), Some(0), "the run did not finish");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "3\n");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("unknown command `bogus`"),
        "an unknown command was not reported: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

/// `--script -` reads the commands from a pipe, which is how a person uses it.
///
/// The same script and the same oracle as the file test: three stops on the loop's line, the program's
/// own `3` on stdout, exit 0. The commands arrive on standard input, so the run has to read them before
/// it reads the program.
#[test]
fn a_script_read_from_a_pipe_drives_the_same_run() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let directory = common::scratch("debugger-script-stdin");
    let program = directory.join("scripted.yev");
    std::fs::write(&program, SCRIPTED).expect("a file");

    let mut child = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("debug")
        .arg(&program)
        .arg("--script")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("yev debug starts");
    child
        .stdin
        .as_mut()
        .expect("a pipe")
        .write_all(b"break 3\ncontinue\ncontinue\ncontinue\n")
        .expect("the commands are written");
    let run = child.wait_with_output().expect("yev debug finishes");

    assert_eq!(
        run.status.code(),
        Some(0),
        "the piped run did not complete: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "3\n",
        "the program's own output is not what the same program writes without a debugger"
    );
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains("breakpoint 0 set on line 3"),
        "the piped script's breakpoint was not set: {stderr}"
    );
    assert_eq!(
        stderr
            .matches("stop 3:5 in the program (breakpoint 0)")
            .count(),
        3,
        "the piped script did not stop on every turn: {stderr}"
    );
    assert!(
        stderr.contains("breakpoint 0: stopped 3 times"),
        "the report is not what the run answered: {stderr}"
    );
}
