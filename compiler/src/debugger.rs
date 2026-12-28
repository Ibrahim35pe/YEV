//! The debugger: a run that stops where it is told to, and what it shows when it does.
//!
//! It debugs the **interpreter**, and it does not inspect a stopped native program. That is not a
//! stopgap: `tests/round_trip.rs` compares the interpreter's answer against a built binary's for every
//! corpus case, so the engine this stops is the one the native path is held to, over 545 programs. The
//! native debugger is row 14B of `ROADMAP.md`, and it is the reader YDI's native half - `frame`,
//! `places`, `at` - is waiting for; nothing in this module reads those, because the interpreter keeps
//! names in scopes and has no frame bytes at all.
//!
//! What a breakpoint means, which is the contract a user reads: a breakpoint names a **line**; the
//! debugger stops at the first statement on that line that runs; and a breakpoint that does not stop is
//! reported as one of two different things - the line holds no statement at all, or it holds statements
//! none of which ran.
//!
//! A **watchpoint** names a variable, and stops the run at the first statement boundary where the value
//! bound to that name differs from the value it had at the previous boundary. It is a watch on the
//! name the program would read, so a shadowed name is watched where it is in scope, and a name that
//! leaves its scope is reported as out of scope rather than as a change.
//!
//! **Stepping** is `step` statements after a stop: every statement the run reaches is a boundary
//! already, so a step is the same stop with a different reason.
//!
//! Stops go to the debugger's own writer, never to the program's output: a run under a debugger writes
//! byte for byte what the same run writes without one, and the trace is a separate stream.

use std::collections::BTreeSet;
use std::io::Write;

use crate::ast::{ElseBranch, Program, Stmt};
use crate::interp::{Observer, Stop};
use crate::source::Source;

/// Why the debugger stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The breakpoint at this index of the ones the debugger was given.
    Breakpoint(usize),
    /// The watchpoint at this index.
    Watchpoint(usize),
    /// The run was stepping and this is the next statement.
    Step,
}

/// One frame of the stack at a stop: the function, and the names that belong to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameView {
    /// The function's name, or `the program` for the top level.
    pub function: String,
    /// The names bound in this frame's own scopes, sorted by name.
    pub values: Vec<(String, String)>,
}

/// One stop the debugger made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// Why it stopped.
    pub why: Why,
    /// The line the stopped statement starts on.
    pub line: usize,
    /// The column it starts at.
    pub column: usize,
    /// Each name asked for, and what it held where the program stood.
    pub values: Vec<(String, String)>,
    /// The calls in progress, outermost first, each with the names that belong to it.
    pub stack: Vec<FrameView>,
    /// The task tree, when the debugger was asked for it.
    pub tasks: Option<Vec<String>>,
}

/// What one breakpoint answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Breakpoint {
    /// The line holds no statement: nothing can run there, so a stop there is impossible.
    NoStatement,
    /// The line holds statements and none of them ran.
    NeverRan,
    /// It stopped this many times.
    Fired(usize),
}

/// What one watchpoint answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Watchpoint {
    /// The value never changed at a statement boundary.
    NeverChanged,
    /// It stopped this many times.
    Changed(usize),
}

/// A debugger: the lines it stops on, the names it watches and reads, and what it has seen.
pub struct Debugger<'t> {
    breaks: Vec<usize>,
    watches: Vec<String>,
    prints: Vec<String>,
    step: usize,
    tasks: bool,
    fired: Vec<usize>,
    changed: Vec<usize>,
    /// The value each watched name had at the last statement boundary.
    seen: Vec<Option<String>>,
    /// How many more statements stop because the debugger is stepping.
    remaining: usize,
    /// The commands a script has left to give, when the run is driven by one. A command is only
    /// read at a stop, so a scripted run stops at its first statement to read the first one.
    script: Option<std::collections::VecDeque<String>>,
    stops: Vec<Record>,
    trace: &'t mut (dyn Write + Send),
}

impl<'t> Debugger<'t> {
    /// A debugger that stops on `breaks`, on a change to any of `watches`, steps `step` statements
    /// after a stop, reads `prints` at every stop, and shows the task tree when `tasks` is asked for.
    /// Its trace goes to `trace`, which is never the program's own output.
    pub fn new(
        breaks: Vec<usize>,
        watches: Vec<String>,
        prints: Vec<String>,
        step: usize,
        tasks: bool,
        trace: &'t mut (dyn Write + Send),
    ) -> Self {
        let fired = vec![0; breaks.len()];
        let changed = vec![0; watches.len()];
        let seen = vec![None; watches.len()];
        // `--step` with no breakpoint and no watchpoint means "stop on the first statements", which
        // is what a person means by it. With one of those, stepping begins after the stop they make,
        // because a step from the start of the run would be a stop the person did not ask for.
        let remaining = if breaks.is_empty() && watches.is_empty() {
            step
        } else {
            0
        };
        Self {
            breaks,
            watches,
            prints,
            step,
            tasks,
            fired,
            changed,
            seen,
            remaining,
            script: None,
            stops: Vec::new(),
            trace,
        }
    }

    /// A debugger driven by commands read at each stop.
    ///
    /// The commands are the flags spelled out: `break <line>`, `delete <breakpoint>`, `watch <name>`,
    /// `print <name>`, `stack`, `tasks`, `step <count>` and `continue`. The loop is the same debugger
    /// with the same stop, read and step - a command changes the same fields the flags set - so there
    /// is one debugger and not two that can drift. A command can only be given at a stop, so a
    /// scripted run stops at its first statement to read the first one.
    pub fn scripted(commands: &str, trace: &'t mut (dyn Write + Send)) -> Self {
        let mut debugger = Self::new(Vec::new(), Vec::new(), Vec::new(), 0, false, trace);
        debugger.script = Some(commands.lines().map(|line| line.to_string()).collect());
        debugger.remaining = 1;
        debugger
    }

    /// Every stop it made, in order.
    pub fn stops(&self) -> &[Record] {
        &self.stops
    }

    /// What each breakpoint answered, in the order the breakpoints were given.
    ///
    /// A breakpoint that fired is reported as fired whatever the line inventory says, so a gap in the
    /// inventory can never hide a stop that happened; the inventory decides only which of the two kinds
    /// of "did not stop" a breakpoint is.
    pub fn report(&self, program: &Program, source: &Source) -> Vec<Breakpoint> {
        let lines = statement_lines(program, source);
        self.breaks
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let fired = self.fired[index];
                if fired > 0 {
                    Breakpoint::Fired(fired)
                } else if lines.contains(line) {
                    Breakpoint::NeverRan
                } else {
                    Breakpoint::NoStatement
                }
            })
            .collect()
    }

    /// What each watchpoint answered, in the order the watchpoints were given.
    pub fn watched(&self) -> Vec<Watchpoint> {
        self.changed
            .iter()
            .map(|changed| {
                if *changed > 0 {
                    Watchpoint::Changed(*changed)
                } else {
                    Watchpoint::NeverChanged
                }
            })
            .collect()
    }
}

/// The value bound to `name` where the program stands: the innermost scope that binds it.
///
/// The text is the value's own rendering, which for a collection is its contents, so a watch sees a
/// collection change rather than the same words it showed before.
fn read(stop: &Stop<'_>, name: &str) -> Option<String> {
    stop.scopes
        .iter()
        .rev()
        .find_map(|scope| scope.get(name))
        .map(|value| value.to_string())
}

/// The names bound in one slice of scopes, innermost first, each name once, sorted.
fn names(
    scopes: &[std::collections::HashMap<String, crate::value::Value>],
) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for scope in scopes.iter().rev() {
        for (name, value) in scope.iter() {
            if !found.iter().any(|(seen, _)| seen == name) {
                found.push((name.clone(), value.to_string()));
            }
        }
    }
    found.sort_by(|left, right| left.0.cmp(&right.0));
    found
}

/// The calls in progress, outermost first, each with the names that belong to it.
///
/// A frame's own names are the scopes between its `base` and the next frame's: the interpreter keeps
/// one stack of scopes, and the boundary is what says which of them a call owns. The top level is a
/// frame too, with no call written anywhere.
fn stack(stop: &Stop<'_>) -> Vec<FrameView> {
    let mut frames = Vec::new();
    // A task's own frame is not a call, so it is not on `frames`: the tasks a stop is inside come
    // first, outermost task first, and the calls that task has made sit above them.
    let mut calls: Vec<&crate::interp::Call> = Vec::new();
    calls.extend(stop.task_frames.iter());
    calls.extend(stop.frames.iter());
    let top = calls
        .first()
        .map(|call| call.base)
        .unwrap_or(stop.scopes.len());
    frames.push(FrameView {
        function: String::from("the program"),
        values: names(&stop.scopes[..top.min(stop.scopes.len())]),
    });
    for (index, call) in calls.iter().enumerate() {
        let end = calls
            .get(index + 1)
            .map(|next| next.base)
            .unwrap_or(stop.scopes.len())
            .min(stop.scopes.len());
        let base = call.base.min(end);
        frames.push(FrameView {
            function: call.function.clone(),
            values: names(&stop.scopes[base..end]),
        });
    }
    frames
}

impl Observer for Debugger<'_> {
    fn statement(&mut self, stop: &Stop<'_>) {
        let mut why = self
            .breaks
            .iter()
            .position(|line| *line == stop.line)
            .map(|index| {
                self.fired[index] += 1;
                Why::Breakpoint(index)
            });
        // A watchpoint is a change between two statement boundaries, not a difference from the first
        // value ever seen: the first boundary only records what the name holds. A name that leaves
        // scope is not a change, and the value it last held is kept: a name that comes back with a
        // different value - a parameter of the next call - is a change, and one that comes back with
        // the same value is not.
        let mut watched = None;
        for (index, name) in self.watches.iter().enumerate() {
            let Some(value) = read(stop, name) else {
                continue;
            };
            if let Some(previous) = &self.seen[index] {
                if *previous != value {
                    watched = Some(index);
                }
            }
            self.seen[index] = Some(value);
        }
        if why.is_none() {
            if let Some(index) = watched {
                self.changed[index] += 1;
                why = Some(Why::Watchpoint(index));
            }
        }
        if why.is_none() && self.remaining > 0 {
            self.remaining -= 1;
            why = Some(Why::Step);
        }
        let Some(why) = why else {
            return;
        };
        if self.step > 0 && why != Why::Step {
            self.remaining = self.step;
        }
        let values: Vec<(String, String)> = self
            .prints
            .iter()
            .map(|name| match read(stop, name) {
                Some(value) => (name.clone(), value),
                None => (name.clone(), String::from("<not in scope>")),
            })
            .collect();
        let stack = stack(stop);
        let tasks = self.tasks.then(|| render_tasks(stop));
        let _ = writeln!(
            self.trace,
            "stop {}:{} in {} ({})",
            stop.line,
            stop.column,
            stack
                .last()
                .map(|frame| frame.function.as_str())
                .unwrap_or("the program"),
            match why {
                Why::Breakpoint(index) => format!("breakpoint {index}"),
                Why::Watchpoint(index) => format!("watchpoint {index}"),
                Why::Step => String::from("step"),
            }
        );
        for (name, value) in &values {
            let _ = writeln!(self.trace, "  {name} = {value}");
        }
        for frame in &stack {
            let _ = write!(self.trace, "  {}:", frame.function);
            for (name, value) in &frame.values {
                let _ = write!(self.trace, " {name} = {value}");
            }
            let _ = writeln!(self.trace);
        }
        if let Some(tasks) = &tasks {
            for line in tasks {
                let _ = writeln!(self.trace, "  {line}");
            }
        }
        if self.script.is_some() {
            self.read_commands(stop);
        }
        self.stops.push(Record {
            why,
            line: stop.line,
            column: stop.column,
            values,
            stack,
            tasks,
        });
    }
}

impl Debugger<'_> {
    /// Read commands at a stop until one of them resumes the run.
    fn read_commands(&mut self, stop: &Stop<'_>) {
        loop {
            let Some(line) = self.script.as_mut().and_then(|script| script.pop_front()) else {
                // The script ran out: the run goes on to its end, which is what a script that says
                // nothing more means.
                self.remaining = 0;
                return;
            };
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (command, rest) = match line.split_once(char::is_whitespace) {
                Some((command, rest)) => (command, rest.trim()),
                None => (line, ""),
            };
            match command {
                "break" => match rest.parse::<usize>() {
                    Ok(line) => {
                        self.breaks.push(line);
                        self.fired.push(0);
                        let _ = writeln!(
                            self.trace,
                            "breakpoint {} set on line {line}",
                            self.breaks.len() - 1
                        );
                    }
                    Err(_) => {
                        let _ = writeln!(
                            self.trace,
                            "`break` needs a line number, and `{rest}` is not one"
                        );
                    }
                },
                "delete" => match rest.parse::<usize>() {
                    Ok(index) if index < self.breaks.len() => {
                        self.breaks.remove(index);
                        self.fired.remove(index);
                        let _ = writeln!(self.trace, "breakpoint {index} deleted");
                    }
                    _ => {
                        let _ = writeln!(
                            self.trace,
                            "`delete` needs the number of a breakpoint this run has"
                        );
                    }
                },
                "watch" => {
                    if rest.is_empty() {
                        let _ = writeln!(self.trace, "`watch` needs a name");
                    } else {
                        self.watches.push(rest.to_string());
                        self.changed.push(0);
                        self.seen.push(None);
                        let _ = writeln!(
                            self.trace,
                            "watchpoint {} on `{rest}`",
                            self.watches.len() - 1
                        );
                    }
                }
                "print" => {
                    if rest.is_empty() {
                        let _ = writeln!(self.trace, "`print` needs a name");
                    } else {
                        match read(stop, rest) {
                            Some(value) => {
                                let _ = writeln!(self.trace, "  {rest} = {value}");
                            }
                            None => {
                                let _ = writeln!(self.trace, "  {rest} = <not in scope>");
                            }
                        }
                    }
                }
                "stack" => {
                    for frame in stack(stop) {
                        let _ = write!(self.trace, "  {}:", frame.function);
                        for (name, value) in &frame.values {
                            let _ = write!(self.trace, " {name} = {value}");
                        }
                        let _ = writeln!(self.trace);
                    }
                }
                "tasks" => {
                    for line in render_tasks(stop) {
                        let _ = writeln!(self.trace, "  {line}");
                    }
                }
                "step" => match rest.parse::<usize>() {
                    Ok(count) if count > 0 => {
                        self.remaining = count;
                        return;
                    }
                    _ => {
                        let _ =
                            writeln!(self.trace, "`step` needs a count of at least one statement");
                    }
                },
                "continue" => {
                    self.remaining = 0;
                    return;
                }
                "quit" => {
                    // Quitting ends the commands, not the run: the program is a person's, and a
                    // debugger that killed it would be taking a decision that is not its own.
                    self.script = None;
                    self.remaining = 0;
                    let _ = writeln!(self.trace, "the commands are over; the run continues");
                    return;
                }
                other => {
                    let _ = writeln!(self.trace, "unknown command `{other}`");
                }
            }
        }
    }
}

/// The tasks a run knows, as lines: the count, then each task with its parent and its state.
fn render_tasks(stop: &Stop<'_>) -> Vec<String> {
    let mut lines = vec![match stop.tasks.current {
        Some(id) => format!("tasks: {} created, task {id} running", stop.tasks.next),
        None => format!(
            "tasks: {} created, the program itself running",
            stop.tasks.next
        ),
    }];
    for id in 0..stop.tasks.next {
        let parent = match stop.tasks.parents.get(id as usize).copied().flatten() {
            Some(parent) => format!("parent {parent}"),
            None => String::from("root"),
        };
        let state = if Some(id) == stop.tasks.current {
            "running"
        } else if stop.tasks.finished.contains(&id) {
            "finished"
        } else if stop.tasks.cancelled.contains(&id) {
            "cancelled"
        } else {
            "waiting"
        };
        lines.push(format!("  {id}: {parent}, {state}"));
    }
    lines
}

/// The lines that hold a statement, anywhere in the program.
///
/// Used for one thing only: telling "the line holds no statement" from "it holds statements that never
/// ran". It walks the program as written, so it covers the top level, every declared function and every
/// statement nested inside them.
pub fn statement_lines(program: &Program, source: &Source) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    for statement in program.statements() {
        collect(statement, source, &mut lines);
    }
    for function in program.functions() {
        for statement in &function.body {
            collect(statement, source, &mut lines);
        }
    }
    lines
}

/// One statement and every statement inside it.
fn collect(statement: &Stmt, source: &Source, lines: &mut BTreeSet<usize>) {
    lines.insert(source.line_col(statement.span().start).0);
    match statement {
        Stmt::If {
            then_branch,
            else_branch,
            ..
        } => {
            for inner in then_branch {
                collect(inner, source, lines);
            }
            match else_branch {
                Some(ElseBranch::Block(body)) => {
                    for inner in body {
                        collect(inner, source, lines);
                    }
                }
                Some(ElseBranch::If(inner)) => collect(inner, source, lines),
                None => {}
            }
        }
        Stmt::While { body, .. }
        | Stmt::For { body, .. }
        | Stmt::Loop { body, .. }
        | Stmt::Defer { body, .. } => {
            for inner in body {
                collect(inner, source, lines);
            }
        }
        Stmt::Guard { otherwise, .. } => {
            for inner in otherwise {
                collect(inner, source, lines);
            }
        }
        Stmt::Match { arms, .. } => {
            for arm in arms {
                for inner in &arm.body {
                    collect(inner, source, lines);
                }
            }
        }
        Stmt::Block { stmts, .. } => {
            for inner in stmts {
                collect(inner, source, lines);
            }
        }
        _ => {}
    }
}
