//! The debugger: a run that stops where it is told to, and what it shows when it does.
//!
//! It debugs the **interpreter**, and it does not inspect a stopped native program. That is not a
//! stopgap: `tests/round_trip.rs` compares the interpreter's answer against a built binary's for
//! every corpus case, so the engine this stops is the one the native path is held to, over 545
//! programs. The native debugger is its own row in `ROADMAP.md`, and it is the reader YDI's native
//! half - `frame`, `places`, `at` - is waiting for; nothing in this module reads those, because the
//! interpreter keeps names in scopes and has no frame bytes at all.
//!
//! What a breakpoint means, which is the contract a user reads: a breakpoint names a **line**; the
//! debugger stops at the first statement on that line that runs; and a breakpoint that does not stop
//! is reported as one of two different things - the line holds no statement at all, or it holds
//! statements none of which ran.
//!
//! Stops go to the debugger's own writer, never to the program's output: a run under a debugger
//! writes byte for byte what the same run writes without one, and the trace is a separate stream.

use std::collections::BTreeSet;
use std::io::Write;

use crate::ast::{ElseBranch, Program, Stmt};
use crate::interp::{Observer, Stop};
use crate::source::Source;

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

/// One stop the debugger made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// The line the stopped statement starts on.
    pub line: usize,
    /// The column it starts at.
    pub column: usize,
    /// The function it is in, or `the program` at the top level.
    pub function: String,
    /// Each name asked for, and what it held where the program stood.
    pub values: Vec<(String, String)>,
    /// The task tree, when the debugger was asked for it.
    pub tasks: Option<Vec<String>>,
}

/// A debugger: the lines it stops on, the names it reads, and what it has seen.
pub struct Debugger<'t> {
    breaks: Vec<usize>,
    prints: Vec<String>,
    tasks: bool,
    fired: Vec<usize>,
    stops: Vec<Record>,
    trace: &'t mut (dyn Write + Send),
}

impl<'t> Debugger<'t> {
    /// A debugger that stops on `breaks`, reads `prints` at every stop, and shows the task tree when
    /// `tasks` is asked for. Its trace goes to `trace`, which is never the program's own output.
    pub fn new(
        breaks: Vec<usize>,
        prints: Vec<String>,
        tasks: bool,
        trace: &'t mut (dyn Write + Send),
    ) -> Self {
        let fired = vec![0; breaks.len()];
        Self {
            breaks,
            prints,
            tasks,
            fired,
            stops: Vec::new(),
            trace,
        }
    }

    /// Every stop it made, in order.
    pub fn stops(&self) -> &[Record] {
        &self.stops
    }

    /// What each breakpoint answered, in the order the breakpoints were given.
    ///
    /// A breakpoint that fired is reported as fired whatever the line inventory says, so a gap in the
    /// inventory can never hide a stop that happened; the inventory decides only which of the two
    /// kinds of "did not stop" a breakpoint is.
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
}

impl Observer for Debugger<'_> {
    fn statement(&mut self, stop: &Stop<'_>) {
        let Some(index) = self.breaks.iter().position(|line| *line == stop.line) else {
            return;
        };
        self.fired[index] += 1;
        let function = stop
            .frames
            .last()
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "the program".to_string());
        // The names asked for, read where the program stands: the innermost scope first, because that
        // is the one a program reading the name would get.
        let values: Vec<(String, String)> = self
            .prints
            .iter()
            .map(|name| {
                let value = stop.scopes.iter().rev().find_map(|scope| scope.get(name));
                let text = match value {
                    Some(value) => value.to_string(),
                    None => String::from("<not in scope>"),
                };
                (name.clone(), text)
            })
            .collect();
        let tasks = self.tasks.then(|| render_tasks(stop));
        let _ = writeln!(
            self.trace,
            "stop {}:{} in {}",
            stop.line, stop.column, function
        );
        for (name, value) in &values {
            let _ = writeln!(self.trace, "  {name} = {value}");
        }
        if let Some(tasks) = &tasks {
            for line in tasks {
                let _ = writeln!(self.trace, "  {line}");
            }
        }
        self.stops.push(Record {
            line: stop.line,
            column: stop.column,
            function,
            values,
            tasks,
        });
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
/// ran". It walks the program as written, so it covers the top level, every declared function and
/// every statement nested inside them.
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
