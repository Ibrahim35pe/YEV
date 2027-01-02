//! The interpreter: runs a checked program.
//!
//! Phase 0 executes the syntax tree directly. A tree-walking interpreter is the
//! shortest honest path to a language that really runs programs; bytecode and a
//! native backend are later phases (see `ROADMAP.md`).

use std::collections::{HashMap, VecDeque};
use std::io::{BufReader, BufWriter, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ast::{BinOp, ElseBranch, Expr, FnDecl, Pattern, Program, Stmt, UnOp};
use crate::checker::{
    Checked, ASSERT, AWAIT, CANCEL, CANCEL_GROUP, CHANNEL, CLOSE_CHANNEL, CREATE, ERR, FLOAT_PARSE,
    FLOAT_TEXT, GET, GROUP, GROUP_LIVE, HAS, INT_TEXT, JOIN, JOIN_GROUP, KEYS, LEN, NEXT, OK, OPEN,
    PANIC, PRINT, PUSH, RANGE, READ_BYTES, READ_TEXT, RECEIVE, SEND, SLEEP, SOME, SPAWN, SPAWN_IN,
    STREAM, SUBSEQUENCE, TEXT_BYTE, TEXT_LENGTH, TEXT_SLICE, VALUES, WITH_TIMEOUT, WRITE_BYTES,
    WRITE_TEXT,
};
use crate::diagnostic::{Diagnostic, Phase};
use crate::source::Source;
use crate::span::Span;
use crate::types::Type;
use crate::value::Value;

/// A channel a program made: the values waiting in it, how many it holds, and whether it has
/// been closed (part 13 §13.5.7).
struct ChannelState {
    /// How many values it holds before a `send` has to wait.
    capacity: usize,
    /// The values sent and not yet received, in the order they were sent.
    items: std::collections::VecDeque<Value>,
    /// Whether `close` has been called: no more values will be sent, and a `receive` on an
    /// empty closed channel answers `none`.
    closed: bool,
}

/// A file a program opened, held by the runtime until the scope that opened it ends
/// (part 11 §11.5). The program holds a number; the file itself is here.
struct OpenFile {
    /// The path the program wrote, for the messages that name it.
    path: String,
    /// The reading side, when the file was opened with `open`.
    reader: Option<BufReader<std::fs::File>>,
    /// The writing side, when it was opened with `create`. Buffered, so the flush at
    /// release is what puts the text in the file.
    writer: Option<BufWriter<std::fs::File>>,
    /// Where the program opened it, for a release that fails.
    span: Span,
}

/// How many statements and loop turns a program may run before the interpreter stops it.
/// The number is a ceiling on this interpreter, not a statement about the program: a
/// program that reaches it is a program this bootstrap cannot run, and saying so is
/// better than a run that never ends. It is high enough that a real loop is not
/// mistaken for one that does not end.
pub const MAX_STEPS: u64 = 20_000_000;

/// The budget a run was given on the command line, or 0 when it was given none.
///
/// The number above is the default and stays the default: a program that fits in the default fits
/// exactly as it did before this existed. What changed is that a caller can ask for more room - a
/// language whose compiler cannot compile itself because of a hard-coded number has a defect in its
/// design, not a program that is too big - and that asking is a decision in the command line rather
/// than an edit to the compiler.
static MAX_STEPS_ASKED: AtomicU64 = AtomicU64::new(0);

/// The budget this run uses: what was asked for, or the default.
pub fn max_steps() -> u64 {
    let asked = MAX_STEPS_ASKED.load(Ordering::Relaxed);
    if asked == 0 {
        MAX_STEPS
    } else {
        asked
    }
}

/// Ask for a budget. `None` puts the default back.
pub fn set_max_steps(asked: Option<u64>) {
    MAX_STEPS_ASKED.store(asked.unwrap_or(0), Ordering::Relaxed);
}

/// How deep calls may nest before the interpreter stops with an error, so a
/// runaway recursion reports a YEV error instead of overflowing the host stack.
pub const MAX_CALL_DEPTH: usize = 200;

/// The number a `panic` reports with, and the number an `assert` does: the two are different
/// sentences with different numbers, and every layer that reports them names the same ones
/// (part 12 §12.8).
pub const PANIC_CODE: &str = "YEV4043";
pub const ASSERT_CODE: &str = "YEV4044";

/// The stack every run gets, so the depth the language documents is reached before the host's stack
/// is. What this buys is exactly that and no more: stack use grows with expression nesting as well
/// as with call depth, so the thread raises the ceiling rather than removing the dependence on it.
/// Removing it is a trampoline, which is a real back end's job (part 16 §16.2).
pub const RUN_STACK_BYTES: usize = 32 * 1024 * 1024;

/// Run `work` on a thread with the stack a run gets.
fn on_a_run_stack<T, F>(work: F) -> T
where
    F: FnOnce() -> T + Send,
    T: Send,
{
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("yev-run".to_string())
            .stack_size(RUN_STACK_BYTES)
            .spawn_scoped(scope, work)
            .expect("the run thread starts");
        match handle.join() {
            Ok(answer) => answer,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// Run a checked program, writing everything `print` produces to `out`.
pub fn run(
    program: &Program,
    checked: &Checked,
    source: &Source,
    out: &mut (dyn Write + Send),
) -> Result<(), Diagnostic> {
    on_a_run_stack(|| {
        let mut interpreter = Interpreter::new(program, checked, source, out);
        interpreter.run_program(program)
    })
}

/// Run a program with a directory of its own for the paths it writes relative ones against, so
/// two runs in one process cannot write to the same file (part 11 §11.5).
pub fn run_in(
    program: &Program,
    checked: &Checked,
    source: &Source,
    base: &std::path::Path,
    out: &mut (dyn Write + Send),
) -> Result<(), Diagnostic> {
    on_a_run_stack(|| {
        let mut interpreter = Interpreter::new(program, checked, source, out);
        interpreter.base = base.to_path_buf();
        interpreter.run_program(program)
    })
}

/// What a running program tells a debugger, at the boundary of every statement.
///
/// The callback is called before the statement runs and the program carries on when it returns: a
/// debugger inspects at the stop, it does not suspend the run. A `step()` that answered between
/// statements would need `exec_stmt`'s recursion through blocks and loops to be suspendable, which is
/// a coroutine or the interpreter rewritten as a state machine; the callback gives the same
/// observable behaviour for a debugger whose commands are decided at the stop (`docs/debugger.md`).
pub trait Observer {
    /// Where the program stands, before `stop.statement` runs.
    fn statement(&mut self, stop: &Stop<'_>);
}

/// Where a program stands, as a debugger sees it: read-only views of the interpreter's own state.
pub struct Stop<'a> {
    /// The 1-based line the statement starts on.
    pub line: usize,
    /// The 1-based column it starts at.
    pub column: usize,
    /// The calls in progress, innermost last.
    pub frames: &'a [Call],
    /// The frames of the tasks whose statements are running, outermost first: a task's own frame is
    /// not a call the run made, so it is not on `frames`, and a debugger that shows the stack has to
    /// put each of them where that task's scopes begin. A task spawned inside a task leaves both
    /// frames here, because the outer task is still running while the queue drains the inner one.
    pub task_frames: &'a [Call],
    /// The names in scope, innermost scope last.
    pub scopes: &'a [HashMap<String, Value>],
    /// The tasks the run knows, the running one among them.
    pub tasks: Tasks<'a>,
}

/// One call in progress: the function, where its call is written, and how many scopes were open when
/// it was entered.
///
/// The scope count is what makes one frame's names separable from its caller's. The names above `base`
/// belong to this frame and to the frames inside it, so frame `i` owns
/// `scopes[frames[i].base..frames[i + 1].base]` and the innermost frame owns everything above its own
/// `base`. Without it the interpreter has one flat stack of scopes and a debugger could only show the
/// names of the stop, not of the calls that led to it.
#[derive(Clone, Debug)]
pub struct Call {
    /// The function's name.
    pub function: String,
    /// Where its call is written.
    pub call: Span,
    /// How many scopes were open when it was entered.
    pub base: usize,
}

/// The tasks a run knows: how many it made, which task made each, and which have ended.
pub struct Tasks<'a> {
    /// How many tasks have been created; their ids are `0..next`.
    pub next: u64,
    /// By task id: the task that made it, or `None` for the first.
    pub parents: &'a [Option<u64>],
    /// The tasks that ran to their end.
    pub finished: &'a [u64],
    /// The tasks a program asked to stop.
    pub cancelled: &'a [u64],
    /// The task that is running.
    pub current: Option<u64>,
}

impl Tasks<'_> {
    /// Whether task `id` has ended, by finishing or by being asked to stop.
    pub fn ended(&self, id: u64) -> bool {
        self.finished.contains(&id) || self.cancelled.contains(&id)
    }
}

/// Where the observer is while a stop is being handled.
///
/// The observer cannot stay in the field while its own callback runs - `&mut self.observer` and
/// `&self.scopes` cannot both borrow `self` - so it is taken out and put back by [`Restoring`], which
/// runs when the callback returns and when it unwinds. `Inside` is what the field holds in between,
/// and seeing it again means a debugger called back into the interpreter from its own stop: a stop is
/// where a debugger reads a program, not where it runs one, and a panic says so rather than the next
/// stop being skipped in silence.
enum Slot<'o> {
    /// No debugger: the run is not observed.
    Absent,
    /// The observer, waiting to be called.
    Ready(&'o mut (dyn Observer + Send)),
    /// The observer is inside its own callback.
    Inside,
}

/// Puts the observer back when the stop's callback returns, or when it unwinds.
struct Restoring<'s, 'o> {
    slot: &'s mut Slot<'o>,
    observer: Option<&'o mut (dyn Observer + Send)>,
}

impl Drop for Restoring<'_, '_> {
    fn drop(&mut self) {
        if let Some(observer) = self.observer.take() {
            *self.slot = Slot::Ready(observer);
        }
    }
}

thread_local! {
    /// Whether this thread is inside a debugger's stop right now.
    ///
    /// A stop is where a debugger reads a program, not where it runs one: a debugger that starts
    /// another run from inside its own stop is refused here, on the thread, with a sentence that says
    /// what happened. The guard clears the flag when the callback returns and when it unwinds, so a
    /// stop that panicked does not leave the thread refusing every later stop.
    static STOPPING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Says this thread is inside a stop, and says it is not when it drops.
struct Stopping;

impl Stopping {
    /// Enter a stop, refusing a second one on this thread.
    fn enter() -> Self {
        let inside = STOPPING.with(|stopping| stopping.replace(true));
        assert!(
            !inside,
            "a debugger's stop called back into the interpreter: a stop is where a debugger reads \
             the program, not where it runs it"
        );
        Stopping
    }
}

impl Drop for Stopping {
    fn drop(&mut self) {
        STOPPING.with(|stopping| stopping.set(false));
    }
}

/// Run a checked program with a debugger watching it, in a directory of its own.
///
/// `run_in` is the same run with no observer, and its signature does not change for this: six hundred
/// tests ask for a run, not for a debugger.
pub fn run_observed(
    program: &Program,
    checked: &Checked,
    source: &Source,
    base: &std::path::Path,
    out: &mut (dyn Write + Send),
    observer: &mut (dyn Observer + Send),
) -> Result<(), Diagnostic> {
    // A stop is where a debugger reads a program, not where it runs one. The check is here, on the
    // thread that asks for the run, because the run itself gets a thread of its own: a debugger
    // calling back into the interpreter from its own stop is refused before that thread exists.
    assert!(
        !STOPPING.with(|stopping| stopping.get()),
        "a debugger's stop called back into the interpreter: a stop is where a debugger reads the \
         program, not where it runs it"
    );
    on_a_run_stack(|| {
        let mut interpreter = Interpreter::new(program, checked, source, out);
        interpreter.base = base.to_path_buf();
        interpreter.observer = Slot::Ready(observer);
        interpreter.run_program(program)
    })
}

/// Run a checked program and answer how many files it left open. A scope that ends
/// releases what it opened (part 11 §11.5), so a program that opens a file in a scope
/// answers zero; the count is the runtime's own, and `compiler/tests/resources.rs`
/// holds it to that.
pub fn run_counting_handles(
    program: &Program,
    checked: &Checked,
    source: &Source,
    out: &mut (dyn Write + Send),
) -> Result<usize, Diagnostic> {
    on_a_run_stack(|| {
        let mut interpreter = Interpreter::new(program, checked, source, out);
        interpreter.run_program(program)?;
        Ok(interpreter
            .files
            .iter()
            .filter(|file| file.is_some())
            .count())
    })
}

impl<'p, 'o, 'c, 's> Interpreter<'p, 'o, 'c, 's> {
    fn new(
        program: &'p Program,
        checked: &'c Checked,
        source: &'s Source,
        out: &'o mut (dyn Write + Send),
    ) -> Self {
        Interpreter {
            functions: program.functions().fold(
                HashMap::new(),
                |mut sets: HashMap<&str, Vec<&FnDecl>>, function| {
                    sets.entry(function.name.as_str())
                        .or_default()
                        .push(function);
                    sets
                },
            ),
            mangled: program
                .methods()
                .map(|(type_name, declaration, method)| {
                    // A method is registered under the type its written name stands for,
                    // which is the name a call site records (part 07 §7.4 YEV-TYPE-18).
                    let type_name = checked
                        .canonical_types
                        .get(type_name)
                        .map(String::as_str)
                        .unwrap_or(type_name);
                    let name = match &declaration.trait_name {
                        Some((trait_name, _)) => {
                            format!("{type_name}.{trait_name}.{}", method.name)
                        }
                        None => format!("{type_name}.{}", method.name),
                    };
                    (name, method)
                })
                .collect(),
            scopes: vec![HashMap::new()],
            files: Vec::new(),
            channels: Vec::new(),
            owned: vec![Vec::new()],
            release_error: None,
            steps: 0,
            observer: Slot::Absent,
            source,
            frames: Vec::new(),
            task_frames: Vec::new(),
            early: None,
            out,
            depth: 0,
            structs: program
                .structs()
                .map(|declaration| {
                    (
                        declaration.name.as_str(),
                        declaration
                            .fields
                            .iter()
                            .map(|field| field.name.as_str())
                            .collect(),
                    )
                })
                .collect(),
            cases: program
                .enums()
                .flat_map(|declaration| {
                    declaration.cases.iter().map(move |case| {
                        (
                            case.name.as_str(),
                            (
                                declaration.name.clone(),
                                case.fields
                                    .iter()
                                    .map(|field| field.name.as_str())
                                    .collect(),
                            ),
                        )
                    })
                })
                .collect(),
            checked,
            dicts: Vec::new(),
            tasks: VecDeque::new(),
            next_task: 0,
            groups: Vec::new(),
            finished: Vec::new(),
            parents: Vec::new(),
            live_children: Vec::new(),
            waiting: Vec::new(),
            results: std::collections::HashMap::new(),
            cancelled: Vec::new(),
            current_task: None,
            queue_steps: 0,
            awaiting: None,
            sleeping: None,
            channel_block: None,
            timeouts: Vec::new(),
            timeout_block: false,
            timeout_deadline: None,
            timeout_waiters: Vec::new(),
            task_statement: None,
            executing_statement: None,
            in_deferred_block: false,
            task_scope_base: None,
            base: std::env::current_dir().unwrap_or_default(),
            deferred: vec![Vec::new()],
        }
    }
}

/// What a statement did: carry on, or leave the current function.
enum Flow {
    Normal,
    Return(Value),
    /// `break;` left the innermost loop.
    Break,
    /// `continue;` moved to the next iteration.
    Continue,
}

/// A group of tasks: the members `spawn_in` added, and whether the group has been asked
/// to stop (part 13 §13.4.7).
struct Group {
    /// The tasks `spawn_in` put in it, in the order it put them there.
    members: Vec<u64>,
    /// Whether `cancel_group` has asked its members to stop. A group that has been asked
    /// is not closed, so a member added afterwards stops at once.
    cancelled: bool,
}

/// A task on the queue: the statements of its body that have not run yet, the scope they
/// run in, and where it is. A task that suspends keeps both and comes back to the queue
/// (part 13 §13.4), which is why a body is a statement list rather than a call.
struct PendingTask<'p> {
    /// The number `spawn` answered.
    id: u64,
    /// The task that spawned this one, so a diagnostic can name the tree (part 13 §13.4).
    parent: Option<u64>,
    /// The frames still to run, innermost last: one for the body, and one for each call
    /// that may suspend and has not returned (part 13 §13.5.1).
    frames: Vec<Frame<'p>>,
    /// Whether the task has run a statement.
    started: bool,
    /// The task this one is waiting for, when `await` suspended it there. It stays set
    /// while that task has not finished, and the queue carries on without this one
    /// (part 13 §13.4).
    blocked_on: Option<u64>,
    /// When `sleep` suspended it, the moment it is due back on the queue
    /// (part 13 §13.5.6).
    wake_at: Option<std::time::Instant>,
    /// The channel it is waiting on, and whether it was sending: the statement it stopped at
    /// runs again when the channel can take it (part 13 §13.5.7).
    channel_block: Option<(u64, bool)>,
}

impl<'p> Frame<'p> {
    /// A frame that has not started: the body it runs, and the scope it runs in, which is a
    /// task body's captured names or a call's parameters (part 13 §13.5.1).
    fn starting(
        declaration: Option<&'p FnDecl>,
        statements: Statements<'p>,
        scope: HashMap<String, Value>,
    ) -> Self {
        Frame {
            declaration,
            statements,
            next: 0,
            loops: Vec::new(),
            scopes: Some(vec![scope]),
            owned: Some(vec![Vec::new()]),
            deferred: Some(vec![Vec::new()]),
            base_scopes: 0,
            base_deferred: 0,
            sink: None,
        }
    }
}

/// The statements a frame runs (part 13 §13.5.1).
enum Statements<'p> {
    /// A declared function's body, which the program owns for as long as it runs.
    Declared(&'p [Stmt]),
    /// A closure's body, which the frame keeps alive because the value that carried it was
    /// a copy (part 08 §8.5).
    Closure(std::rc::Rc<crate::ast::Lambda>),
}

impl Statements<'_> {
    /// The statements themselves.
    fn as_slice(&self) -> &[Stmt] {
        match self {
            Statements::Declared(statements) => statements,
            Statements::Closure(lambda) => &lambda.body,
        }
    }
}

/// A call that may suspend, with the frame it pushes ready: a declared function's body, or
/// a closure's, which carries the names it captured (part 13 §13.5.1).
enum Suspending<'p> {
    /// A call to a declared function.
    Declared {
        /// The declaration whose body the frame runs.
        declaration: &'p FnDecl,
        /// The arguments, evaluated where the call is written.
        arguments: Vec<Value>,
        /// The name the value lands in, in the frame below.
        sink: Option<String>,
        /// Where the call is written.
        call_span: Span,
    },
    /// A call through a value that holds an anonymous function.
    Closure {
        /// The body the frame runs.
        body: std::rc::Rc<crate::ast::Lambda>,
        /// The names it captured, with its parameters bound.
        scope: HashMap<String, Value>,
        /// The name the value lands in, in the frame below.
        sink: Option<String>,
        /// Where the call is written.
        call_span: Span,
    },
}

/// One frame of a task's stack: the body of a function a call pushed, or the task's own
/// body, with where it is and what it has bound (part 13 §13.5.1). A frame is kept while
/// the frame above it runs and while the task is off the queue, which is what lets a call
/// suspend rather than run to its end.
struct Frame<'p> {
    /// The function this frame runs, for the `ensures` it carries; `None` when the frame
    /// is a task body written as a closure.
    declaration: Option<&'p FnDecl>,
    /// The statements the frame runs: a declared function's body, which the program owns,
    /// or a closure's, which the frame keeps alive.
    statements: Statements<'p>,
    /// The statement of the frame's own body that runs next.
    next: usize,
    /// The loops the frame is inside, innermost last: what each iteration runs and how far
    /// it has got (part 13 §13.5.3).
    loops: Vec<LoopLevel>,
    /// The scopes the frame has entered and has not left, innermost last, while the frame
    /// is not the one running: its own, and the ones a loop body it is inside entered.
    scopes: Option<Vec<HashMap<String, Value>>>,
    /// The handles those scopes own, in step with `scopes`.
    owned: Option<Vec<Vec<u64>>>,
    /// The blocks those scopes deferred, innermost last, while the frame is not the one
    /// running (part 10 §10.1).
    deferred: Option<Vec<Vec<Vec<Stmt>>>>,
    /// Where the frame's own scope and its own deferred list sit in the interpreter's
    /// stacks, so a suspension keeps the tail of both and a resumption puts it back
    /// (part 13 §13.5.1).
    base_scopes: usize,
    base_deferred: usize,
    /// The name this frame's value lands in, in the frame below, when the call was a
    /// binding; `None` when the call's value is discarded.
    sink: Option<String>,
}

/// One loop a frame is inside, with the position of its iteration: the statement of the
/// loop body that runs next, and what the loop does between iterations (part 13 §13.5.3).
struct LoopLevel {
    /// The statements of the loop body.
    body: std::rc::Rc<Vec<Stmt>>,
    /// The statement of the body that runs next.
    next: usize,
    /// Where the loop statement is written, for a step that has no statement of its own.
    span: Span,
    /// What the loop does between one iteration and the next.
    kind: LoopKind,
}

impl LoopLevel {
    /// Whether the loop has an iteration to run at all: a `for` over nothing does not
    /// (part 13 §13.5.3).
    fn runs(&self) -> bool {
        match &self.kind {
            LoopKind::While { .. } | LoopKind::Forever => true,
            LoopKind::For { walk, .. } => match walk {
                Walk::Range { next, to } => next < to,
                Walk::Values { items, next } => next < &items.len(),
            },
        }
    }
}

/// What a loop does between iterations (part 13 §13.5.3).
enum LoopKind {
    /// `while (cond)`: the condition is read again for each iteration.
    While { cond: Expr, span: Span },
    /// `loop`: repeats until `break`.
    Forever,
    /// `for (item in iterable)`: the values are walked one at a time.
    For { item: String, walk: Walk },
}

/// The values a `for` is walking, and how far it has got (part 13 §13.5.3). Taken once when
/// the loop starts, so an iteration can be left and entered again.
enum Walk {
    /// A `Range`, walked one number at a time so it never becomes a list.
    Range { next: i128, to: i128 },
    /// The values of a collection, or the keys of a map, in the order it walks them.
    Values { items: Vec<Value>, next: usize },
}

/// The refusal of a wait written in a `defer` block: the block runs after the statements of the
/// body, so the wait would happen after the task had finished rather than where it is written
/// (part 13 §13.4, §13.5.2).
fn wait_in_a_defer_block(word: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Runtime,
        "YEV4063",
        format!(
            "`{word}` is written in a `defer` block, which runs after the statements of a task body: a task suspends between those statements, not inside what it defers"
        ),
        span,
    )
}

/// The refusal of a `break` or a `continue` that reached the interpreter outside a loop: the
/// checker refuses them, so this is a program that was not checked (part 10 §10.1).
fn not_in_a_loop(span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Runtime,
        "YEV4019",
        "`break` and `continue` leave a loop, and this is not inside one".to_string(),
        span,
    )
}

/// The statement a frame runs next, if it has one: the innermost loop's, or the frame's own
/// (part 13 §13.5.3).
fn next_statement<'f, 'p>(frame: &'f Frame<'p>) -> Option<&'f Stmt> {
    match frame.loops.last() {
        Some(level) => level.body.get(level.next),
        None => frame.statements.as_slice().get(frame.next),
    }
}

/// Move the frame past the statement it has just run (part 13 §13.5.3).
fn advance(frame: &mut Frame<'_>) {
    match frame.loops.last_mut() {
        Some(level) => level.next += 1,
        None => frame.next += 1,
    }
}

/// Put the frame back on the statement it has just run, so a wait that could not go through
/// runs that statement again when the channel can take it: the position it gives back is the
/// one `advance` moved, which is the innermost loop's while the frame is inside a loop and
/// the frame's own otherwise (part 13 §13.5.3, §13.5.7).
fn rewind(frame: &mut Frame<'_>) {
    match frame.loops.last_mut() {
        Some(level) => level.next = level.next.saturating_sub(1),
        None => frame.next = frame.next.saturating_sub(1),
    }
}

struct Interpreter<'p, 'o, 'c, 's> {
    /// The functions the program declares, by name: an overload set has more than one,
    /// told apart by how many arguments it takes (part 08 §8.4).
    functions: HashMap<&'p str, Vec<&'p FnDecl>>,
    /// The methods each type declares, under the name the parser gives them,
    /// `<Type>.<method>`, which no program can write.
    mangled: HashMap<String, &'p FnDecl>,
    scopes: Vec<HashMap<String, Value>>,
    /// The files a program has opened, by the number its value holds. An entry is
    /// `None` once the scope that opened it has released it.
    files: Vec<Option<OpenFile>>,
    /// The channels a program has made, by the number its value holds (part 13 §13.5.7).
    channels: Vec<ChannelState>,
    /// The handle numbers each scope opened and still owns, innermost last: the end of
    /// the scope releases them (part 11 §11.5).
    owned: Vec<Vec<u64>>,
    /// A release that failed, reported when the program stops: a flush that cannot
    /// write is not something the program's own statements can answer.
    release_error: Option<Diagnostic>,
    /// How many statements and loop turns have run, so a loop that never ends is
    /// stopped rather than left to run (part 17).
    steps: u64,
    /// The source, so a panic can name the line each call in its stack is written on
    /// (part 12 §12.8).
    source: &'s Source,
    /// The calls in progress, innermost last: the function's name and where its call is
    /// written.
    frames: Vec<Call>,
    /// The frames of the tasks whose statements are running, outermost first.
    task_frames: Vec<Call>,
    /// The error a `?` is returning, which leaves the function at the end of the
    /// statement that wrote it (part 12 §12.8).
    early: Option<Value>,
    out: &'o mut dyn Write,
    depth: usize,
    /// The debugger watching this run, if one is.
    observer: Slot<'o>,
    /// The structs and enum cases the program declares, so a construction can build
    /// one without the checker's types.
    structs: HashMap<&'p str, Vec<&'p str>>,
    cases: HashMap<&'p str, (String, Vec<&'p str>)>,
    /// What the checker learned: the type of each arithmetic expression, so a
    /// fixed width is enforced here as well as when the program is compiled.
    checked: &'c Checked,
    /// What each scope has deferred, innermost last: a block runs its own when it exits,
    /// in reverse order (part 10 §10.1).
    deferred: Vec<Vec<Vec<Stmt>>>,
    /// The dictionaries the calls in progress passed: the type each `where`
    /// constrained parameter was bound to, innermost last (part 07 §7.4
    /// YEV-TYPE-18). A method call on a `T` reads its method from here.
    dicts: Vec<HashMap<String, String>>,
    /// The tasks `spawn` put on the queue and no `join` has run yet, in the order they
    /// were spawned (part 13 §13.4). A task runs when the queue reaches it, never before.
    tasks: VecDeque<PendingTask<'p>>,
    /// The number the next task is given.
    next_task: u64,
    /// The groups `group` made, by the number it gave them: their members, in the order
    /// `spawn_in` put them there, and whether the group has been asked to stop
    /// (part 13 §13.4.7).
    groups: Vec<Group>,
    /// The tasks that have run, so `join` can tell a task that finished from one that has
    /// not started.
    finished: Vec<u64>,
    /// The task that spawned each task, by the number `spawn` gave it: the parent a task
    /// tree names (part 13 §13.4.6), and the parent a task waits for its children through
    /// (part 13 §13.4.9).
    parents: Vec<Option<u64>>,
    /// How many tasks each task spawned that have not finished (part 13 §13.4.9).
    live_children: Vec<usize>,
    /// The tasks whose body has ended while a task they spawned has not: they are not on
    /// the queue, because they have nothing left to run, and they finish when the last of
    /// their children does (part 13 §13.4.9).
    waiting: Vec<u64>,
    /// What each finished task answered: the value its body returned, which `join` and
    /// `await` answer (part 13 §13.4.3).
    results: std::collections::HashMap<u64, Value>,
    /// The tasks a program asked to stop (part 13 §13.4). A task that has not started is
    /// skipped when the queue reaches it; one that is already running cannot be stopped,
    /// because a task runs to its end until suspension exists.
    cancelled: Vec<u64>,
    /// The task whose body is running, so `await` can refuse a call that is not in one.
    current_task: Option<u64>,
    /// The statements the queue has run. A pass over the queue that runs none of them
    /// has made no progress, and a pass that makes no progress cannot finish
    /// (part 13 §13.4).
    queue_steps: u64,
    /// The task a running body asked the queue to wait for: the statement that made the
    /// call is the last one that runs before the task goes back on the queue.
    awaiting: Option<u64>,
    /// The moment a running body asked to come back at, when `sleep` suspended it
    /// (part 13 §13.5.6).
    sleeping: Option<std::time::Instant>,
    /// The channel a running body could not use yet, and whether it was sending: the task goes
    /// back on the queue and tries the same statement again when the channel can take it
    /// (part 13 §13.5.7).
    channel_block: Option<(u64, bool)>,
    /// The `with_timeout` calls that are running: the statement each is written on, the task the
    /// operation runs on, and the moment it is due. A statement that waits comes back to itself,
    /// so this is what tells it the task it already started from one it would start again
    /// (part 13 §13.5.10).
    timeouts: Vec<(usize, u64, std::time::Instant)>,
    /// Whether the statement that just ran was a `with_timeout` that could not answer yet.
    timeout_block: bool,
    /// The task the operation runs on and when that wait is due, so the task carries both
    /// (part 13 §13.5.10).
    timeout_deadline: Option<(u64, std::time::Instant)>,
    /// The tasks waiting on a `with_timeout`, with the task the operation runs on and the moment
    /// it is due. A task waiting on a deadline is off the queue, because a queue it sat on could
    /// not empty while the operation it waits for was inside a call of its own (part 13 §13.5.10).
    timeout_waiters: Vec<(PendingTask<'p>, u64, std::time::Instant)>,
    /// The statement of the running task body, so `await` can tell a statement of the body
    /// from a call written inside a bigger one.
    task_statement: Option<Span>,
    /// The innermost statement being executed, which is the frame's own statement only when
    /// it is not inside a block a bigger statement holds (part 13 §13.5.2, §13.5.7).
    executing_statement: Option<Span>,
    /// Whether the running statements are one of the task's deferred blocks, which run
    /// after the body's statements, so `await` can name the block it was written in.
    in_deferred_block: bool,
    /// Where the running task's own scopes begin, so a name a task reads from below them
    /// can be told from one it bound itself (part 13 §13.4.4).
    task_scope_base: Option<usize>,
    /// The directory a relative path is resolved against: the program's working directory
    /// (part 11 §11.5). The suite gives every execution one of its own, so a program that
    /// writes a relative path writes it where nothing else runs.
    base: std::path::PathBuf,
}

impl<'p, 'o, 'c, 's> Interpreter<'p, 'o, 'c, 's> {
    fn run_program(&mut self, program: &'p Program) -> Result<(), Diagnostic> {
        for statement in program.statements() {
            match self.exec_stmt(statement)? {
                Flow::Normal => {}
                Flow::Return(_) => {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4001",
                        "`return` outside of a function",
                        statement.span(),
                    ));
                }
                // The checker refuses these outside a loop, so reaching one here
                // means the interpreter was asked to run an unchecked program.
                Flow::Break | Flow::Continue => {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4019",
                        "`break` and `continue` leave a loop, and this is not inside one"
                            .to_string(),
                        statement.span(),
                    ));
                }
            }
        }
        // A task a program spawned runs before the run ends, in the order it was spawned:
        // the queue is drained here, and `join` drains it early (part 13 §13.4). It is
        // drained before the program's own scope ends, because a task reads the names the
        // program bound at the top of it.
        self.drain(Span::default())?;
        // The blocks the program deferred run when its own scope ends, the last one written first,
        // the way a block's do: the program's statements are a scope, and a `defer` written among
        // them runs before the run ends (part 10 §10.1).
        let deferred = self.deferred.pop().unwrap_or_default();
        for body in deferred.into_iter().rev() {
            match self.exec_block(&body)? {
                Flow::Normal => {}
                // The checker refuses `return`, `break` and `continue` at the top level, so a
                // deferred block there cannot leave on its own; a program that is not checked
                // says the same thing here that it says above.
                Flow::Return(_) => {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4001",
                        "`return` outside of a function",
                        body.first().map(Stmt::span).unwrap_or_default(),
                    ));
                }
                Flow::Break | Flow::Continue => {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4019",
                        "`break` and `continue` leave a loop, and this is not inside one"
                            .to_string(),
                        body.first().map(Stmt::span).unwrap_or_default(),
                    ));
                }
            }
        }
        self.leave_scope();
        if let Some(error) = self.release_error.take() {
            return Err(error);
        }
        self.out.flush().map_err(|error| {
            Diagnostic::new(
                Phase::Runtime,
                "YEV4002",
                format!("could not write program output: {error}"),
                Span::default(),
            )
        })
    }

    /// Put a call on the queue as a task whose parent is the task that is running, and
    /// answer the number the task is known by (part 13 §13.4).
    fn enqueue(&mut self, body: Value, callee: &str, span: Span) -> Result<u64, Diagnostic> {
        let body_type = body.type_name();
        let id = self.next_task;
        match body {
            Value::Closure {
                params,
                body,
                captured,
            } => {
                if !params.is_empty() {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4053",
                        format!(
                            "`{callee}` takes a function that takes nothing, and {body_type} is not one"
                        ),
                        span,
                    ));
                }
                self.next_task += 1;
                self.record_spawn();
                self.tasks.push_back(PendingTask {
                    id,
                    parent: self.current_task,
                    frames: vec![Frame::starting(None, Statements::Closure(body), captured)],
                    started: false,
                    blocked_on: None,
                    wake_at: None,
                    channel_block: None,
                });
                Ok(id)
            }
            Value::Function(name) => {
                let declared: Option<&'p [Stmt]> = self
                    .functions
                    .get(name.as_str())
                    .and_then(|set| set.iter().find(|declaration| declaration.params.is_empty()))
                    .map(|declaration| declaration.body.as_slice());
                let Some(statements) = declared else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4053",
                        format!(
                            "`{callee}` takes a function that takes nothing, and {body_type} is not one"
                        ),
                        span,
                    ));
                };
                self.next_task += 1;
                self.record_spawn();
                let declaration = self
                    .functions
                    .get(name.as_str())
                    .and_then(|set| set.iter().find(|declaration| declaration.params.is_empty()))
                    .copied();
                self.tasks.push_back(PendingTask {
                    id,
                    parent: self.current_task,
                    frames: vec![Frame::starting(
                        declaration,
                        Statements::Declared(statements),
                        HashMap::new(),
                    )],
                    started: false,
                    blocked_on: None,
                    wake_at: None,
                    channel_block: None,
                });
                Ok(id)
            }
            _ => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4053",
                format!(
                    "`{callee}` takes a function that takes nothing, and {body_type} is not one"
                ),
                span,
            )),
        }
    }

    /// Record that a task was put on the queue: the task that is running is its parent, and
    /// that parent has one more child to wait for (part 13 §13.4.9). The two lists are
    /// indexed by the number the task was given, so the entry pushed here is that task's.
    fn record_spawn(&mut self) {
        self.parents.push(self.current_task);
        self.live_children.push(0);
        if let Some(parent) = self.current_task {
            if let Some(count) = self.live_children.get_mut(parent as usize) {
                *count += 1;
            }
            // A task spawned by one that has been asked to stop is asked to stop as well: it is
            // part of the work the stop is meant to end (part 13 §13.5.10).
            if self.cancelled.contains(&parent) {
                let child = (self.parents.len() - 1) as u64;
                self.cancelled.push(child);
            }
        }
    }

    /// Ask a task to stop, and every task it spawned with it: a stopped task takes its own work
    /// with it, so a deadline does not answer while a task it started keeps writing
    /// (part 13 §13.4.5, §13.5.10).
    fn cancel_tree(&mut self, id: u64) {
        if !self.cancelled.contains(&id) {
            self.cancelled.push(id);
        }
        let children: Vec<u64> = self
            .parents
            .iter()
            .enumerate()
            .filter(|(child, parent)| {
                **parent == Some(id) && !self.finished.contains(&(*child as u64))
            })
            .map(|(child, _)| child as u64)
            .collect();
        for child in children {
            self.cancel_tree(child);
        }
    }

    /// Mark a task finished, and finish the parents whose last child this was: a task does
    /// not finish before the tasks it spawned (part 13 §13.4.9).
    fn retire(&mut self, id: u64) {
        self.finished.push(id);
        self.wake_timeout_waiter(id);
        let mut parent = self.parents.get(id as usize).copied().flatten();
        while let Some(waiting_on) = parent {
            let index = waiting_on as usize;
            if let Some(count) = self.live_children.get_mut(index) {
                *count = count.saturating_sub(1);
                if *count > 0 {
                    break;
                }
            }
            if !self.waiting.contains(&waiting_on) {
                break;
            }
            self.waiting.retain(|held| *held != waiting_on);
            self.finished.push(waiting_on);
            self.wake_timeout_waiter(waiting_on);
            parent = self.parents.get(index).copied().flatten();
        }
    }

    /// Put back on the queue the task waiting on a `with_timeout` whose operation has finished, so
    /// its statement runs again and answers the result (part 13 §13.5.10).
    fn wake_timeout_waiter(&mut self, child: u64) {
        let mut woken: Vec<usize> = Vec::new();
        for (index, (_, waited_on, _)) in self.timeout_waiters.iter().enumerate() {
            if *waited_on == child {
                woken.push(index);
            }
        }
        for index in woken.into_iter().rev() {
            let (task, _, _) = self.timeout_waiters.remove(index);
            self.tasks.push_back(task);
        }
    }

    /// Run a task's frames until it finishes or suspends, and record that it finished when
    /// it does. The innermost frame is the one running, and a call that may suspend pushes a
    /// frame rather than running to its end, so a task can suspend inside a call
    /// (part 13 §13.5.1).
    fn run_task(&mut self, mut task: PendingTask<'p>) -> Result<(), Diagnostic> {
        if self.cancelled.contains(&task.id) && !task.started {
            // A task cancelled before the queue reached it never runs (part 13 §13.4).
            self.retire(task.id);
            return Ok(());
        }
        let outer = self.current_task;
        let outer_statement = self.task_statement;
        // A task has its own call stack: the calls that drained the queue to reach it are
        // not calls the task made (part 13 §13.4).
        let outer_frames = std::mem::take(&mut self.frames);
        self.current_task = Some(task.id);
        self.task_scope_base = Some(self.scopes.len());
        let mut result = Ok(());
        let mut stopped = false;
        let mut answer: Option<Value> = None;
        let mut ended = false;
        let mut current = task.frames.pop().expect("a frame");
        self.restore_frame(&mut current);
        // The task's own frame is a frame while its statements run, so a stop inside a task shows
        // the task's frame and the names it owns rather than the names of whatever drained the queue
        // to reach it. It is not a call this run made, so it is kept apart from `frames` - which is
        // the stack of calls, and which a diagnostic reads - and handed to the observer with the
        // frames of the tasks it is inside. A task spawned inside a task drains the queue while the
        // outer task is still running, so the frames nest, and the stack is cut back to its depth on
        // every way out of this loop.
        let task_depth = self.task_frames.len();
        self.task_frames.push(Call {
            function: match current.declaration {
                Some(declaration) => declaration.name.clone(),
                None => crate::diagnostic::ANONYMOUS.to_string(),
            },
            call: current
                .declaration
                .map(|declaration| declaration.name_span)
                .or_else(|| next_statement(&current).map(|statement| statement.span()))
                .unwrap_or_default(),
            // `restore_frame` set this to the length of the stack before the frame's scopes were
            // put back, so the frame owns exactly the scopes it brought.
            base: current.base_scopes,
        });
        loop {
            // A task that suspended on `await` runs its next statement only once the task
            // it waits for has finished; until then it goes back on the queue (part 13 §13.4).
            // This is checked before the frame is asked whether it has statements left, so an
            // `await` written as a frame's last statement still waits: the frame is done and
            // the task is not.
            if let Some(awaited) = task.blocked_on {
                if self.finished.contains(&awaited) {
                    task.blocked_on = None;
                } else {
                    return self.leave_task(
                        task,
                        current,
                        outer,
                        outer_statement,
                        outer_frames,
                        task_depth,
                    );
                }
            }
            // A task asked to stop stops here, between two of its statements: a statement
            // is the checkpoint cancellation reaches (part 13 §13.4.5).
            if self.cancelled.contains(&task.id) {
                stopped = true;
                break;
            }
            if next_statement(&current).is_none() {
                // The iteration of a loop has run to its end: the loop turns again, or the
                // frame carries on at the statement after it (part 13 §13.5.3).
                if !current.loops.is_empty() {
                    let mut deferred_flow = Flow::Normal;
                    if let Err(error) = self.end_iteration(&mut deferred_flow) {
                        result = Err(error);
                        break;
                    }
                    match self.turn_loop(&mut current) {
                        Ok(true) => continue,
                        Ok(false) => {
                            current.loops.pop();
                            continue;
                        }
                        Err(error) => {
                            result = Err(error);
                            break;
                        }
                    }
                }
                // The frame ends: its own defers run, and the value it answered lands in the
                // frame below, which carries on from the statement after the call
                // (part 13 §13.5.1).
                self.keep_frame(&mut current);
                let value = answer.take().unwrap_or(Value::Unit);
                if let Err(error) = self.end_frame(&current, &value) {
                    result = Err(error);
                    break;
                }
                if task.frames.is_empty() {
                    answer = Some(value);
                    ended = true;
                    break;
                }
                let mut caller = task.frames.pop().expect("a frame");
                self.restore_frame(&mut caller);
                if let Some(sink) = &current.sink {
                    self.scopes
                        .last_mut()
                        .expect("the caller's scope")
                        .insert(sink.clone(), value);
                }
                self.frames.pop();
                current = caller;
                continue;
            }
            task.started = true;
            let statement = next_statement(&current).expect("a statement");
            let statement_span = statement.span();
            self.task_statement = Some(statement_span);
            self.queue_steps += 1;
            // A call that may suspend is a statement of its own, and it pushes a frame: the
            // call does not run to its end here, and the task can be kept and resumed with
            // both frames on its stack (part 13 §13.5.1).
            let push = match self.suspending_call(statement) {
                Ok(push) => push,
                Err(error) => {
                    result = Err(error);
                    break;
                }
            };
            if let Some(call) = push {
                advance(&mut current);
                self.keep_frame(&mut current);
                task.frames.push(current);
                let (scope, declaration, statements, name, sink, call_span) = match call {
                    Suspending::Declared {
                        declaration,
                        arguments,
                        sink,
                        call_span,
                    } => {
                        let mut scope = HashMap::new();
                        for (param, value) in declaration.params.iter().zip(arguments) {
                            scope.insert(param.name.clone(), value);
                        }
                        (
                            scope,
                            Some(declaration),
                            Statements::Declared(&declaration.body),
                            declaration.name.clone(),
                            sink,
                            call_span,
                        )
                    }
                    // A closure carries its body and the names it captured, so the frame
                    // runs it exactly as `spawn` runs a task body (part 08 §8.5,
                    // part 13 §13.5.1).
                    Suspending::Closure {
                        body,
                        scope,
                        sink,
                        call_span,
                    } => (
                        scope,
                        None,
                        Statements::Closure(body),
                        crate::diagnostic::ANONYMOUS.to_string(),
                        sink,
                        call_span,
                    ),
                };
                let mut frame = Frame::starting(declaration, statements, scope);
                frame.sink = sink;
                self.restore_frame(&mut frame);
                self.frames.push(Call {
                    function: name,
                    call: call_span,
                    // The callee's own scopes begin where `restore_frame` found the stack.
                    base: frame.base_scopes,
                });
                current = frame;
                // `requires` is checked when the function is called, with its parameters
                // bound and before its body runs (part 12 §12.8).
                if let Some(declaration) = declaration {
                    if let Err(error) = self.check_clauses(
                        &declaration.requires,
                        "YEV4047",
                        "a precondition did not hold",
                    ) {
                        result = Err(error);
                        break;
                    }
                }
                continue;
            }
            // A loop written at the top level of a frame's body keeps its position in the
            // frame, so a wait inside its body suspends and resumes in the same iteration
            // (part 13 §13.5.3).
            let level = match self.loop_level(statement) {
                Ok(level) => level,
                Err(error) => {
                    result = Err(error);
                    break;
                }
            };
            if let Some(level) = level {
                advance(&mut current);
                if level.runs() {
                    current.loops.push(level);
                    if let Err(error) = self.begin_iteration(&mut current) {
                        result = Err(error);
                        break;
                    }
                }
                continue;
            }
            let flow = match self.exec_stmt(statement) {
                Ok(flow) => flow,
                Err(error) => {
                    result = Err(error);
                    break;
                }
            };
            advance(&mut current);
            match flow {
                Flow::Normal => {}
                // `return` ends the frame where it stands, exactly as it does when the same
                // function is called rather than spawned: the iterations it is inside run
                // what they deferred, the statements after it do not run, and the value it
                // answers is the frame's value (part 08 §8.5, part 13 §13.4.3, §13.5.3).
                Flow::Return(value) => {
                    let mut inside = Flow::Normal;
                    while !current.loops.is_empty() {
                        if let Err(error) = self.end_iteration(&mut inside) {
                            result = Err(error);
                            break;
                        }
                        current.loops.pop();
                    }
                    if result.is_err() {
                        break;
                    }
                    answer = Some(value);
                    current.next = current.statements.as_slice().len();
                }
                // `break` ends the loop it is written in, and the frame carries on at the
                // statement after it (part 10 §10.1, part 13 §13.5.3).
                Flow::Break => {
                    if current.loops.is_empty() {
                        result = Err(not_in_a_loop(statement_span));
                        break;
                    }
                    let mut inside = Flow::Normal;
                    if let Err(error) = self.end_iteration(&mut inside) {
                        result = Err(error);
                        break;
                    }
                    current.loops.pop();
                }
                // `continue` ends the iteration: the loop turns at the top of the next pass
                // (part 10 §10.1, part 13 §13.5.3).
                Flow::Continue => match current.loops.last_mut() {
                    Some(level) => level.next = level.body.len(),
                    None => {
                        result = Err(not_in_a_loop(statement_span));
                        break;
                    }
                },
            }
            // A `send` or a `receive` that could not go through puts the task back on the queue
            // at the same statement, which runs again when the channel can take it
            // (part 13 §13.5.7). It is checked before the frame moves on, so the statement is
            // the one that runs next.
            if let Some(block) = self.channel_block.take() {
                rewind(&mut current);
                task.channel_block = Some(block);
                return self.leave_task(
                    task,
                    current,
                    outer,
                    outer_statement,
                    outer_frames,
                    task_depth,
                );
            }
            // A `with_timeout` that could not answer yet comes back to its own statement, the way
            // a channel wait does, so the statement finds the task it started rather than
            // starting another (part 13 §13.5.10).
            if self.timeout_block {
                self.timeout_block = false;
                let (child, deadline) = self.timeout_deadline.take().expect("a timeout");
                rewind(&mut current);
                self.keep_frame(&mut current);
                task.frames.push(current);
                self.current_task = outer;
                self.task_scope_base = None;
                self.task_statement = outer_statement;
                self.frames = outer_frames;
                self.task_frames.truncate(task_depth);
                self.timeout_waiters.push((task, child, deadline));
                return Ok(());
            }
            // `sleep` asked to come back later: the task goes back on the queue with the moment
            // it is due, and the queue carries on (part 13 §13.5.6).
            if let Some(deadline) = self.sleeping.take() {
                task.wake_at = Some(deadline);
                return self.leave_task(
                    task,
                    current,
                    outer,
                    outer_statement,
                    outer_frames,
                    task_depth,
                );
            }
            // `await` asked the queue to carry on while another task has not finished: the
            // frames and the scopes they run in go back on the queue, and this task resumes
            // there (part 13 §13.4).
            if let Some(awaited) = self.awaiting.take() {
                if !self.finished.contains(&awaited) {
                    task.blocked_on = Some(awaited);
                    return self.leave_task(
                        task,
                        current,
                        outer,
                        outer_statement,
                        outer_frames,
                        task_depth,
                    );
                }
            }
        }
        if !ended {
            self.keep_frame(&mut current);
            // The blocks the frame deferred run as the task ends, the last one first, the
            // way a block's own deferred blocks run when it exits (part 10 §10.1).
            if let Err(error) = self.end_frame(&current, &answer.clone().unwrap_or(Value::Unit)) {
                if result.is_ok() {
                    result = Err(error);
                }
            }
        }
        self.current_task = outer;
        self.task_scope_base = None;
        self.task_statement = outer_statement;
        self.frames = outer_frames;
        self.task_frames.truncate(task_depth);
        if let Err(error) = result {
            // The task that failed is the one that names itself first: an error that already
            // carries a task is the inner task's, and the outer ones add nothing.
            if error.noted {
                return Err(error);
            }
            // A failure inside a task names the task and the task that spawned it, which is
            // the task tree a diagnostic reports (part 13 §13.4.6, YEV-CONC-05).
            let parent = match task.parent {
                Some(parent) => format!("spawned by task {}", parent + 1),
                None => "spawned by the program".to_string(),
            };
            return Err(Diagnostic {
                phase: error.phase,
                code: error.code,
                message: format!("{} (in task {}, {parent})", error.message, task.id + 1),
                span: error.span,
                noted: true,
            });
        }
        // A stopped task produced no value, so `join` refuses it rather than answering one
        // (part 13 §13.4.5).
        if !stopped {
            self.results.insert(task.id, answer.unwrap_or(Value::Unit));
        }
        // A task does not finish before the tasks it spawned: its body has ended, and it
        // waits for the last of them off the queue, because it has nothing left to run
        // (part 13 §13.4.9).
        if self
            .live_children
            .get(task.id as usize)
            .is_some_and(|count| *count > 0)
        {
            self.waiting.push(task.id);
            return Ok(());
        }
        self.retire(task.id);
        Ok(())
    }

    /// Keep the scopes a frame has entered and has not left, with the handles they own and
    /// the blocks they deferred, so the task can be put back on the queue and resumed with
    /// them (part 13 §13.5.1).
    fn keep_frame(&mut self, frame: &mut Frame<'p>) {
        frame.scopes = Some(self.scopes.split_off(frame.base_scopes));
        frame.owned = Some(self.owned.split_off(frame.base_scopes));
        frame.deferred = Some(self.deferred.split_off(frame.base_deferred));
    }

    /// Put a frame's scopes back and hand it the interpreter: the scopes, the handles they
    /// own and the blocks they deferred, in the order they were kept (part 13 §13.5.1).
    fn restore_frame(&mut self, frame: &mut Frame<'p>) {
        frame.base_scopes = self.scopes.len();
        frame.base_deferred = self.deferred.len();
        self.scopes.extend(frame.scopes.take().unwrap_or_default());
        self.owned.extend(frame.owned.take().unwrap_or_default());
        self.deferred
            .extend(frame.deferred.take().unwrap_or_default());
    }

    /// Put a task back on the queue with its frames kept, and hand the interpreter back to
    /// whatever was running when the queue reached it (part 13 §13.4.2, §13.5.1).
    fn leave_task(
        &mut self,
        mut task: PendingTask<'p>,
        mut current: Frame<'p>,
        outer: Option<u64>,
        outer_statement: Option<Span>,
        outer_frames: Vec<Call>,
        task_depth: usize,
    ) -> Result<(), Diagnostic> {
        self.keep_frame(&mut current);
        task.frames.push(current);
        self.current_task = outer;
        self.task_scope_base = None;
        self.task_statement = outer_statement;
        self.frames = outer_frames;
        self.task_frames.truncate(task_depth);
        self.tasks.push_back(task);
        Ok(())
    }

    /// End a frame: run the blocks it deferred, check the `ensures` its declaration carries,
    /// release the handles its own scope opened, and answer the value it returned
    /// (part 10 §10.1, part 11 §11.5, part 12 §12.8).
    fn end_frame(&mut self, frame: &Frame<'p>, value: &Value) -> Result<(), Diagnostic> {
        let deferred = frame.deferred.clone().unwrap_or_default();
        for list in deferred {
            for body in list.into_iter().rev() {
                self.in_deferred_block = true;
                let outcome = self.exec_block(&body);
                self.in_deferred_block = false;
                outcome?;
            }
        }
        // `ensures` is checked when the frame returns, with `result` standing for what it
        // returns, exactly as it is for a call that does not suspend (part 12 §12.8).
        if let Some(declaration) = frame.declaration {
            if !declaration.ensures.is_empty() {
                self.enter_scope(
                    [("result".to_string(), value.clone())]
                        .into_iter()
                        .collect(),
                );
                let checked = self.check_clauses(
                    &declaration.ensures,
                    "YEV4048",
                    "a postcondition did not hold",
                );
                self.leave_scope();
                checked?;
            }
        }
        // The handles the frame's own scope opened are released when it ends, the way a
        // block's are when it exits (part 11 §11.5).
        for handle in frame
            .owned
            .clone()
            .unwrap_or_default()
            .into_iter()
            .flatten()
        {
            self.release(handle);
        }
        Ok(())
    }

    /// The loop a statement writes, ready to run as a level of the frame: its body and what
    /// it does between iterations, with a `for`'s values taken now so an iteration can be
    /// left and entered again (part 13 §13.5.3).
    fn loop_level(&mut self, statement: &Stmt) -> Result<Option<LoopLevel>, Diagnostic> {
        let level = match statement {
            Stmt::While { cond, body, span } => LoopLevel {
                body: std::rc::Rc::new(body.clone()),
                next: 0,
                span: *span,
                kind: LoopKind::While {
                    cond: cond.clone(),
                    span: cond.span(),
                },
            },
            Stmt::Loop { body, span } => LoopLevel {
                body: std::rc::Rc::new(body.clone()),
                next: 0,
                span: *span,
                kind: LoopKind::Forever,
            },
            Stmt::For {
                item,
                iterable,
                body,
                span,
                ..
            } => {
                let values = self.eval(iterable)?;
                let walk = self.walk_values(values, iterable.span())?;
                LoopLevel {
                    body: std::rc::Rc::new(body.clone()),
                    next: 0,
                    span: *span,
                    kind: LoopKind::For {
                        item: item.clone(),
                        walk,
                    },
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(level))
    }

    /// The values a `for` walks, taken once when the loop starts (part 10 §10.3,
    /// part 13 §13.5.3).
    fn walk_values(&mut self, iterable: Value, span: Span) -> Result<Walk, Diagnostic> {
        match iterable {
            // A range is walked one number at a time, so it never becomes a
            // list (part 10 YEV-FLOW-05).
            Value::Range { from, to } => Ok(Walk::Range { next: from, to }),
            Value::Set(set) => Ok(Walk::Values {
                items: set.entries().to_vec(),
                next: 0,
            }),
            // A map is walked over its keys, in the order they were written
            // (part 10 §10.3).
            Value::Map(map) => Ok(Walk::Values {
                items: map.entries().iter().map(|(key, _)| key.clone()).collect(),
                next: 0,
            }),
            Value::Array(items) | Value::List(items) => Ok(Walk::Values { items, next: 0 }),
            other => {
                // A type that implements `Iterable<T>` is walked through its
                // own `items` method (part 10 §10.3), the same way a list is.
                let type_name = match &other {
                    Value::Struct { name, .. } => Some(name.clone()),
                    Value::Enum { case, .. } => {
                        self.cases.get(case.as_str()).map(|(name, _)| name.clone())
                    }
                    _ => None,
                };
                if let Some(type_name) = type_name {
                    let items = self.call(
                        &format!("{type_name}.Iterable.items"),
                        vec![other.clone()],
                        span,
                    )?;
                    if let Value::List(items) = items {
                        return Ok(Walk::Values { items, next: 0 });
                    }
                }
                Err(Diagnostic::new(
                    Phase::Runtime,
                    "YEV4022",
                    format!(
                        "`{}` is not something a `for` loop can walk: it walks a `List<T>`, an `Array<T, N>`, a `Set<T>`, a `Map<K, V>` and a `Range`",
                        other.type_name()
                    ),
                    span,
                ))
            }
        }
    }

    /// Enter the scopes of a loop's first iteration: the one the item binds, and the one the
    /// body runs in (part 13 §13.5.3).
    fn begin_iteration(&mut self, frame: &mut Frame<'p>) -> Result<(), Diagnostic> {
        let level = frame.loops.last_mut().expect("a loop");
        let mut bindings = HashMap::new();
        if let LoopKind::For { item, walk } = &level.kind {
            let value = match walk {
                Walk::Range { next, .. } => Value::Int(*next),
                Walk::Values { items, next } => items.get(*next).cloned().unwrap_or(Value::Unit),
            };
            bindings.insert(item.clone(), value);
        }
        self.enter_scope(bindings);
        self.enter_scope(HashMap::new());
        self.deferred.push(Vec::new());
        Ok(())
    }

    /// What a loop does when an iteration ends: a `while` reads its condition again, a `for`
    /// walks the next value, and `loop` goes round until `break`; the scopes of the new
    /// iteration are entered here. Answers whether there is another iteration
    /// (part 13 §13.5.3).
    fn turn_loop(&mut self, frame: &mut Frame<'p>) -> Result<bool, Diagnostic> {
        let span = frame
            .loops
            .last()
            .map(|level| level.span)
            .unwrap_or_default();
        self.tick(span)?;
        let again = {
            let level = frame.loops.last().expect("a loop");
            match &level.kind {
                LoopKind::While { cond, span } => {
                    let value = self.eval(cond)?;
                    expect_bool(value, *span, "a `while` condition")?
                }
                LoopKind::Forever | LoopKind::For { .. } => true,
            }
        };
        if !again {
            return Ok(false);
        }
        let level = frame.loops.last_mut().expect("a loop");
        let mut item = None;
        if let LoopKind::For { item: name, walk } = &mut level.kind {
            // The value after the one the iteration that just ended bound.
            let value = match walk {
                Walk::Range { next, to } => {
                    *next += 1;
                    if *next < *to {
                        Some(Value::Int(*next))
                    } else {
                        None
                    }
                }
                Walk::Values { items, next } => {
                    *next += 1;
                    items.get(*next).cloned()
                }
            };
            let Some(value) = value else {
                return Ok(false);
            };
            item = Some((name.clone(), value));
        }
        level.next = 0;
        let mut bindings = HashMap::new();
        if let Some((name, value)) = item {
            bindings.insert(name, value);
        }
        self.enter_scope(bindings);
        self.enter_scope(HashMap::new());
        self.deferred.push(Vec::new());
        Ok(true)
    }

    /// End one iteration of a loop: the blocks the body deferred run, and the scopes the
    /// iteration entered are left (part 10 §10.1, part 13 §13.5.3).
    fn end_iteration(&mut self, flow: &mut Flow) -> Result<(), Diagnostic> {
        let deferred = self.deferred.pop().unwrap_or_default();
        for body in deferred.into_iter().rev() {
            self.in_deferred_block = true;
            let outcome = self.exec_block(&body);
            self.in_deferred_block = false;
            match outcome {
                Ok(Flow::Normal) => {}
                Ok(other) => *flow = other,
                Err(error) => {
                    self.leave_scope();
                    self.leave_scope();
                    return Err(error);
                }
            }
        }
        self.leave_scope();
        self.leave_scope();
        Ok(())
    }

    /// A statement that is a call that may suspend, with its arguments evaluated: the
    /// frame it pushes runs the body it names, and the name the value lands in is the
    /// binding the call is written on (part 13 §13.5.1).
    fn suspending_call(&mut self, statement: &Stmt) -> Result<Option<Suspending<'p>>, Diagnostic> {
        let (name, arguments, sink) = match statement {
            Stmt::Expr(Expr::Call { callee, args, .. }) => (callee.as_str(), args, None),
            Stmt::Let {
                name,
                value: Expr::Call { callee, args, .. },
                ..
            } => (callee.as_str(), args, Some(name.clone())),
            Stmt::Assign {
                name,
                value: Expr::Call { callee, args, .. },
                ..
            } => (callee.as_str(), args, Some(name.clone())),
            _ => return Ok(None),
        };
        // A call through a value is a call through the function the value holds. The
        // value carries the property: a function value that may suspend says so in its
        // type, and a closure carries the body the checker found a wait in
        // (part 13 §13.5.1).
        let held = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .cloned();
        if let Some(held) = held {
            let target = match held {
                Value::Function(target) => target,
                Value::Closure {
                    params,
                    body,
                    captured,
                } => {
                    if !self.checked.suspending_lambdas.contains(&body.span.start) {
                        return Ok(None);
                    }
                    let mut values = Vec::with_capacity(arguments.len());
                    for argument in arguments {
                        values.push(self.eval(&argument.value)?);
                    }
                    let mut scope = captured;
                    for (parameter, value) in params.iter().zip(values) {
                        scope.insert(parameter.clone(), value);
                    }
                    return Ok(Some(Suspending::Closure {
                        body,
                        scope,
                        sink,
                        call_span: statement.span(),
                    }));
                }
                _ => return Ok(None),
            };
            if !self.checked.may_suspend.contains(&target) {
                return Ok(None);
            }
            let declaration = self.declaration_of(&target, arguments.len());
            let Some(declaration) = declaration else {
                return Ok(None);
            };
            let mut values = Vec::with_capacity(arguments.len());
            for argument in arguments {
                values.push(self.eval(&argument.value)?);
            }
            return Ok(Some(Suspending::Declared {
                declaration,
                arguments: values,
                sink,
                call_span: statement.span(),
            }));
        }
        if !self.checked.may_suspend.contains(name) {
            return Ok(None);
        }
        let declaration = self.declaration_of(name, arguments.len());
        let Some(declaration) = declaration else {
            return Ok(None);
        };
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            values.push(self.eval(&argument.value)?);
        }
        Ok(Some(Suspending::Declared {
            declaration,
            arguments: values,
            sink,
            call_span: statement.span(),
        }))
    }

    /// The declaration a name is called as, chosen from its overload set by how many
    /// arguments the call passes (part 08 §8.4).
    fn declaration_of(&self, name: &str, arity: usize) -> Option<&'p FnDecl> {
        self.functions
            .get(name)
            .and_then(|set| {
                set.iter()
                    .find(|declaration| declaration.params.len() == arity)
            })
            .copied()
    }

    /// Run the queued tasks until none is left, in the order they were spawned, and refuse
    /// a queue where every task waits for another: nothing there can finish, so the run
    /// says so instead of ending as if the tasks had run (part 13 §13.4).
    fn drain(&mut self, span: Span) -> Result<(), Diagnostic> {
        while !self.tasks.is_empty() || !self.timeout_waiters.is_empty() {
            // A `with_timeout` whose moment has come is put back on the queue and the task it
            // started is asked to stop, so a deadline is kept even when the operation is inside a
            // call that cannot be interrupted (part 13 §13.5.10).
            let now = std::time::Instant::now();
            let mut due: Vec<(usize, u64)> = Vec::new();
            for (index, (_, child, deadline)) in self.timeout_waiters.iter().enumerate() {
                if now >= *deadline && !self.finished.contains(child) {
                    due.push((index, *child));
                }
            }
            for (_, child) in &due {
                self.cancel_tree(*child);
            }
            let due: Vec<usize> = due.into_iter().map(|(index, _)| index).collect();
            for index in due.into_iter().rev() {
                let (task, _, _) = self.timeout_waiters.remove(index);
                self.tasks.push_back(task);
            }
            let steps = self.queue_steps;
            let finished = self.finished.len();
            for _ in 0..self.tasks.len() {
                let Some(mut task) = self.tasks.pop_front() else {
                    // A nested drain finished every task the pass had counted: there is nothing
                    // left to run in this pass (part 13 §13.5.10).
                    break;
                };
                // A task that is asleep is not due yet: it goes back on the queue and the pass
                // carries on with the next one (part 13 §13.5.6).
                // A task asked to stop is not held back by what it is waiting for: it wakes at
                // once and runs the statement that stops it (part 13 §13.4.5, §13.5.10).
                let stopping = self.cancelled.contains(&task.id);
                if let Some(deadline) = task.wake_at {
                    if !stopping && std::time::Instant::now() < deadline {
                        self.tasks.push_back(task);
                        continue;
                    }
                    task.wake_at = None;
                }
                // A task waiting on a channel runs its statement again only when the channel
                // can take it or has what it asked for (part 13 §13.5.7).
                if let Some((channel, sending)) = task.channel_block {
                    if !stopping && !self.channel_ready(channel, sending) {
                        self.tasks.push_back(task);
                        continue;
                    }
                    task.channel_block = None;
                }
                self.run_task(task)?;
            }
            if self.tasks.is_empty() {
                break;
            }
            // A pass that ran no statement and finished no task left every task where it
            // was, which is a queue that cannot finish (part 13 §13.4).
            if self.queue_steps == steps && self.finished.len() == finished {
                // A task that is asleep is not a task waiting for another: the queue waits until
                // the earliest deadline and carries on (part 13 §13.5.6).
                let mut soonest: Option<std::time::Instant> =
                    self.tasks.iter().filter_map(|task| task.wake_at).min();
                for (_, _, deadline) in &self.timeouts {
                    soonest = Some(soonest.map_or(*deadline, |held| held.min(*deadline)));
                }
                for (_, _, deadline) in &self.timeout_waiters {
                    soonest = Some(soonest.map_or(*deadline, |held| held.min(*deadline)));
                }
                if let Some(deadline) = soonest {
                    let now = std::time::Instant::now();
                    if deadline > now {
                        std::thread::sleep(deadline - now);
                    }
                    continue;
                }
                let mut names: Vec<String> = self
                    .tasks
                    .iter()
                    .map(|task| match task.parent {
                        Some(parent) => {
                            format!("task {} (spawned by task {})", task.id + 1, parent + 1)
                        }
                        None => format!("task {} (spawned by the program)", task.id + 1),
                    })
                    .collect();
                // A task waiting for its children is not on the queue and has not finished:
                // a queue that cannot finish is one where it is named too (part 13 §13.4.9).
                for id in &self.waiting {
                    let parent = self.parents.get(*id as usize).copied().flatten();
                    let name = match parent {
                        Some(parent) => format!("task {} (spawned by task {})", id + 1, parent + 1),
                        None => format!("task {} (spawned by the program)", id + 1),
                    };
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                return Err(Diagnostic::new(
                    Phase::Runtime,
                    "YEV4060",
                    format!(
                        "no task on the queue can finish: {} {} waiting, and nothing is left to run",
                        names.join(", "),
                        if names.len() == 1 { "is" } else { "are" }
                    ),
                    span,
                ));
            }
        }
        Ok(())
    }

    fn exec_statements(&mut self, statements: &[Stmt]) -> Result<Flow, Diagnostic> {
        for statement in statements {
            match self.exec_stmt(statement)? {
                Flow::Normal => {}
                flow => return Ok(flow),
            }
            // A `?` that found an error returns it here, at the end of the statement
            // that wrote it (part 12 §12.8).
            if let Some(value) = self.early.take() {
                return Ok(Flow::Return(value));
            }
        }
        Ok(Flow::Normal)
    }

    fn exec_block(&mut self, statements: &[Stmt]) -> Result<Flow, Diagnostic> {
        self.enter_scope(HashMap::new());
        let result = self.exec_scoped(statements);
        self.leave_scope();
        result
    }

    /// Enter a scope. Every scope is entered here and left through `leave_scope`, so a
    /// scope's handles and its names are always in step (part 11 §11.5).
    fn enter_scope(&mut self, scope: HashMap<String, Value>) {
        self.scopes.push(scope);
        self.owned.push(Vec::new());
    }

    /// Leave a scope, releasing the files it opened. A release that fails is kept and
    /// reported when the program stops.
    fn leave_scope(&mut self) {
        let handles = self.owned.pop().unwrap_or_default();
        self.scopes.pop();
        for handle in handles {
            self.release(handle);
        }
    }

    /// Release one handle: flush a writer, and drop the file.
    fn release(&mut self, handle: u64) {
        let Some(slot) = self.files.get_mut(handle as usize) else {
            return;
        };
        let Some(mut file) = slot.take() else {
            return;
        };
        if let Some(writer) = file.writer.as_mut() {
            if let Err(error) = writer.flush() {
                if self.release_error.is_none() {
                    self.release_error = Some(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4035",
                        format!("cannot write to `{}`: {error}", file.path),
                        file.span,
                    ));
                }
            }
        }
    }

    /// The report a panic leaves: what stopped the run, where it stopped, and the calls
    /// that led there, innermost first (part 12 §12.8).
    fn panic_report(
        &self,
        code: &'static str,
        what: &str,
        message: &str,
        span: Span,
    ) -> Diagnostic {
        let headline = format!("{what}: {message}");
        // One line, because a diagnostic's message is one line everywhere else and the
        // stack is a fact about the same report (part 12 §12.8).
        // A line number without a file cannot be followed in a project, so the file is
        // named when the program is made of more than one.
        let many_files = self.source.regions().len() > 1;
        let frames: Vec<crate::diagnostic::Frame> = self
            .frames
            .iter()
            .rev()
            .map(|call| {
                let (line, _) = self.source.line_col(call.call.start);
                // A line number without a file cannot be followed in a project, so the file is
                // named when the program is made of more than one.
                crate::diagnostic::Frame {
                    function: crate::link::written_name(&call.function).to_string(),
                    line: Some(line),
                    file: many_files.then(|| self.source.name_at(call.call.start).to_string()),
                }
            })
            .collect();
        let text = crate::diagnostic::render_report(&headline, &frames);
        Diagnostic::new(Phase::Runtime, code, text, span)
    }

    /// Move a handle to the scope that is running: the scope that owns a handle is the
    /// scope that releases it, so the move has to move the release with it
    /// (part 11 §11.5).
    fn move_handle(&mut self, handle: u64) {
        for scope in &mut self.owned {
            if let Some(position) = scope.iter().position(|held| *held == handle) {
                scope.remove(position);
                break;
            }
        }
        if let Some(scope) = self.owned.last_mut() {
            scope.push(handle);
        }
    }

    /// Keep a file the program opened and give the program its number.
    /// The channel a value names, or the refusal that says what was passed instead: a channel the
    /// program did not make is not a channel (part 13 §13.5.7).
    fn channel_number(&self, value: &Value, callee: &str, span: Span) -> Result<u64, Diagnostic> {
        match value {
            Value::Channel(id) if (*id as usize) < self.channels.len() => Ok(*id),
            other => {
                let found = match other {
                    Value::Channel(_) => "a channel the program did not make".to_string(),
                    other => other.type_name().to_string(),
                };
                Err(Diagnostic::new(
                    Phase::Runtime,
                    "YEV4073",
                    format!("`{callee}` works on a `Channel<T>`, and {found} is not one"),
                    span,
                ))
            }
        }
    }

    /// Whether a channel can take what a task was waiting to do with it: a `receive` when there
    /// is a value or the channel is closed, and a `send` when there is room and it is open
    /// (part 13 §13.5.7).
    /// A wait is a statement of the frame it is written in, the way `await` is: a wait inside a
    /// bigger statement has no position in the frame to come back to, so it is refused rather
    /// than run again from the top of the statement around it (part 13 §13.5.2, §13.5.6,
    /// §13.5.7).
    fn wait_is_a_statement(&self, word: &str, span: Span) -> Result<(), Diagnostic> {
        if self.current_task.is_none() || self.task_statement == self.executing_statement {
            return Ok(());
        }
        // A `defer` block is the one place a reader can be told what the block is rather than
        // that it has no position: it runs after the statements of the body, so a wait inside
        // it waits after the task has finished rather than where it is written
        // (part 13 §13.4, §13.5.2).
        if self.in_deferred_block {
            return Err(wait_in_a_defer_block(word, span));
        }
        Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4074",
            format!(
                "`{word}` is a statement of the frame it is written in, and this one is written inside a bigger statement: a task suspends between the statements of a frame, and a block, a branch or a `match` arm has no position in it"
            ),
            span,
        ))
    }

    fn channel_ready(&self, id: u64, sending: bool) -> bool {
        let Some(channel) = self.channels.get(id as usize) else {
            return true;
        };
        if sending {
            !channel.closed && channel.items.len() < channel.capacity
        } else {
            !channel.items.is_empty() || channel.closed
        }
    }

    /// The path a program wrote, resolved against the directory this run was given when it is
    /// not absolute: a relative path is a path in the program's working directory, and the run
    /// decides what that is (part 11 §11.5).
    fn resolve(&self, path: &str) -> std::path::PathBuf {
        let written = std::path::Path::new(path);
        if written.is_absolute() {
            written.to_path_buf()
        } else {
            self.base.join(written)
        }
    }

    fn open_file(&mut self, file: OpenFile) -> u64 {
        let handle = self.files.len() as u64;
        self.files.push(Some(file));
        if let Some(scope) = self.owned.last_mut() {
            scope.push(handle);
        }
        handle
    }

    /// The file a value names, when it names one that is still open.
    fn open_handle(&self, value: &Value, span: Span) -> Result<(u64, &OpenFile), Diagnostic> {
        // A handle or a borrow of one: the builtins read and write through both, and
        // neither takes the ownership (part 11 §11.5).
        let (Value::File(handle) | Value::Ref(handle)) = value else {
            return Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4041",
                format!("expected a `File`, found {}", value.type_name()),
                span,
            ));
        };
        match self.files.get(*handle as usize).and_then(Option::as_ref) {
            Some(file) => Ok((*handle, file)),
            // The checker keeps a resource inside the scope that opened it, so a
            // released handle cannot be reached by a checked program.
            None => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4038",
                "this file has been released: the scope that opened it has ended".to_string(),
                span,
            )),
        }
    }

    /// Run statements in the scope that is already pushed, and run what that scope
    /// deferred as it exits, the last one first, however it was left (part 10 §10.1).
    fn exec_scoped(&mut self, statements: &[Stmt]) -> Result<Flow, Diagnostic> {
        self.deferred.push(Vec::new());
        let result = self.exec_statements(statements);
        // The blocks this scope deferred run as it exits, the last one first, and they
        // run however the scope was left (part 10 §10.1).
        let deferred = self.deferred.pop().unwrap_or_default();
        let mut flow = result;
        for body in deferred.into_iter().rev() {
            // A deferred block that only does its work leaves the scope's own outcome
            // alone; one that leaves on its own replaces it (part 10 §10.1).
            match self.exec_block(&body) {
                Ok(Flow::Normal) => {}
                Ok(other) => flow = Ok(other),
                Err(error) => flow = Err(error),
            }
        }
        flow
    }

    /// Count one step of the program, and stop it when the budget is spent.
    fn tick(&mut self, span: Span) -> Result<(), Diagnostic> {
        self.steps += 1;
        let budget = max_steps();
        if self.steps > budget {
            return Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4042",
                format!(
                    "this program ran {budget} statements, the most this interpreter runs: a program that needs more is one this bootstrap cannot run yet"
                ),
                span,
            ));
        }
        Ok(())
    }

    /// Tell the observer where the program stands, before the statement runs.
    ///
    /// Every statement a program runs passes through `exec_stmt`: the program's body, a block, a
    /// loop body, a deferred block and a drained task all call it, so a stop here cannot be bypassed
    /// by a construct that runs statements its own way.
    fn observe(&mut self, statement: &Stmt) {
        let _stopping = Stopping::enter();
        let ready = match std::mem::replace(&mut self.observer, Slot::Inside) {
            Slot::Absent => {
                self.observer = Slot::Absent;
                return;
            }
            Slot::Inside => unreachable!(
                "the slot is `Inside` only while this thread is inside a stop, and a second stop on \
                 this thread is refused by `Stopping` before it gets here"
            ),
            Slot::Ready(observer) => observer,
        };
        let mut restoring = Restoring {
            slot: &mut self.observer,
            observer: Some(ready),
        };
        let (line, column) = self.source.line_col(statement.span().start);
        let stop = Stop {
            line,
            column,
            frames: &self.frames,
            task_frames: &self.task_frames,
            scopes: &self.scopes,
            tasks: Tasks {
                next: self.next_task,
                parents: &self.parents,
                finished: &self.finished,
                cancelled: &self.cancelled,
                current: self.current_task,
            },
        };
        if let Some(observer) = restoring.observer.as_mut() {
            observer.statement(&stop);
        }
    }

    fn exec_stmt(&mut self, statement: &Stmt) -> Result<Flow, Diagnostic> {
        if !matches!(&self.observer, Slot::Absent) {
            self.observe(statement);
        }
        // Which statement is running, innermost first: a wait is a statement of the frame it
        // is written in, and this is how the interpreter tells that statement from one a
        // bigger statement holds (part 13 §13.5.2, §13.5.7).
        let outer = self.executing_statement;
        self.executing_statement = Some(statement.span());
        let result = self.exec_statement(statement);
        self.executing_statement = outer;
        result
    }

    fn exec_statement(&mut self, statement: &Stmt) -> Result<Flow, Diagnostic> {
        self.tick(statement.span())?;
        match statement {
            Stmt::Let { name, value, .. } => {
                let evaluated = self.eval(value)?;
                // A handle bound from another name is moved, not copied: the scope that
                // owns it after the move is the one the binding is written in, and that
                // is the scope that releases it (part 11 §11.5).
                if let (Expr::Var { .. }, Value::File(handle)) = (value, &evaluated) {
                    self.move_handle(*handle);
                }
                self.scopes
                    .last_mut()
                    .expect("there is always a scope")
                    .insert(name.clone(), evaluated);
                Ok(Flow::Normal)
            }
            Stmt::Assign {
                name, value, span, ..
            } => {
                let value = self.eval(value)?;
                self.assign(name, value, *span)?;
                Ok(Flow::Normal)
            }
            Stmt::Expr(expr) => {
                self.eval(expr)?;
                Ok(Flow::Normal)
            }
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                let cond_span = cond.span();
                let condition = self.eval(cond)?;
                let taken = expect_bool(condition, cond_span, "an `if` condition")?;
                // The checker narrows `x != none` to the value inside in the branch
                // it guards; the branch runs with that binding, so the two agree.
                let narrowed = self.narrowed(cond, taken);
                if let Some((name, value)) = narrowed.clone() {
                    self.enter_scope([(name, value)].into_iter().collect());
                }
                let result = if taken {
                    self.exec_block(then_branch)
                } else {
                    match else_branch {
                        Some(ElseBranch::Block(stmts)) => self.exec_block(stmts),
                        Some(ElseBranch::If(nested)) => self.exec_stmt(nested),
                        None => Ok(Flow::Normal),
                    }
                };
                if narrowed.is_some() {
                    self.leave_scope();
                }
                result
            }
            Stmt::While { cond, body, .. } => {
                let cond_span = cond.span();
                loop {
                    self.tick(cond_span)?;
                    let condition = self.eval(cond)?;
                    if !expect_bool(condition, cond_span, "a `while` condition")? {
                        return Ok(Flow::Normal);
                    }
                    // A `while` is a loop, so `break` ends it and `continue` moves to the
                    // next turn; only `return` leaves the function (part 10 §10.1).
                    match self.exec_block(body)? {
                        Flow::Break => return Ok(Flow::Normal),
                        Flow::Continue | Flow::Normal => {}
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                    }
                }
            }
            Stmt::Return { value, .. } => {
                let value = match value {
                    Some(expr) => self.eval(expr)?,
                    None => Value::Unit,
                };
                Ok(Flow::Return(value))
            }
            Stmt::For {
                item,
                iterable,
                body,
                ..
            } => {
                // A range is walked one number at a time, so it never becomes a
                // list (part 10 YEV-FLOW-05).
                match self.eval(iterable)? {
                    Value::Range { from, to } => {
                        for number in from..to {
                            match self.walk_once(body, item, Value::Int(number))? {
                                Flow::Break => break,
                                Flow::Continue | Flow::Normal => {}
                                Flow::Return(value) => return Ok(Flow::Return(value)),
                            }
                        }
                    }
                    Value::Set(set) => {
                        for value in set.entries().to_vec() {
                            match self.walk_once(body, item, value)? {
                                Flow::Break => break,
                                Flow::Continue | Flow::Normal => {}
                                Flow::Return(value) => return Ok(Flow::Return(value)),
                            }
                        }
                    }
                    // A map is walked over its keys, in the order they were written
                    // (part 10 §10.3).
                    Value::Map(map) => {
                        for (key, _) in map.entries().to_vec() {
                            match self.walk_once(body, item, key)? {
                                Flow::Break => break,
                                Flow::Continue | Flow::Normal => {}
                                Flow::Return(value) => return Ok(Flow::Return(value)),
                            }
                        }
                    }
                    Value::Array(items) | Value::List(items) => {
                        for value in items {
                            match self.walk_once(body, item, value)? {
                                Flow::Break => break,
                                Flow::Continue | Flow::Normal => {}
                                Flow::Return(value) => return Ok(Flow::Return(value)),
                            }
                        }
                    }
                    other => {
                        // A type that implements `Iterable<T>` is walked through its
                        // own `items` method (part 10 §10.3), the same way a list is.
                        let type_name = match &other {
                            Value::Struct { name, .. } => Some(name.clone()),
                            Value::Enum { case, .. } => {
                                self.cases.get(case.as_str()).map(|(name, _)| name.clone())
                            }
                            _ => None,
                        };
                        if let Some(type_name) = type_name {
                            let items = self.call(
                                &format!("{type_name}.Iterable.items"),
                                vec![other.clone()],
                                iterable.span(),
                            )?;
                            if let Value::List(items) = items {
                                for value in items {
                                    match self.walk_once(body, item, value)? {
                                        Flow::Break => break,
                                        Flow::Continue | Flow::Normal => {}
                                        Flow::Return(value) => return Ok(Flow::Return(value)),
                                    }
                                }
                                return Ok(Flow::Normal);
                            }
                        }
                        return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4022",
                            format!(
                                "`{}` is not something a `for` loop can walk: it walks a `List<T>`, an `Array<T, N>`, a `Set<T>`, a `Map<K, V>` and a `Range`",
                                other.type_name()
                            ),
                            iterable.span(),
                        ));
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Guard {
                condition,
                otherwise,
                ..
            } => {
                // A guard that does not hold runs its `else`, which leaves the function.
                let holds = self.eval(condition)?;
                if matches!(holds, Value::Bool(true)) {
                    // What the condition settled holds for the rest of the scope, the way
                    // the checker narrows it: `guard x != none` leaves `x` as the value
                    // inside (part 10 §10.1).
                    if let Some((name, value)) = self.narrowed(condition, true) {
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name, value);
                        }
                    }
                    Ok(Flow::Normal)
                } else {
                    self.exec_block(otherwise)
                }
            }
            Stmt::Defer { body, .. } => {
                // The block runs when the scope it is written in exits (part 10 §10.1).
                if let Some(frame) = self.deferred.last_mut() {
                    frame.push(body.clone());
                }
                Ok(Flow::Normal)
            }
            Stmt::Loop { body, .. } => loop {
                self.tick(body.first().map(Stmt::span).unwrap_or(statement.span()))?;
                match self.exec_block(body)? {
                    Flow::Break => return Ok(Flow::Normal),
                    Flow::Continue | Flow::Normal => {}
                    Flow::Return(value) => return Ok(Flow::Return(value)),
                }
            },
            Stmt::Break(_) => Ok(Flow::Break),
            Stmt::Continue(_) => Ok(Flow::Continue),
            Stmt::Match { value, arms, .. } => {
                let matched = self.eval(value)?;
                for arm in arms {
                    let Some(scope) = bindings(&arm.pattern, &matched, &self.checked.case_patterns)
                    else {
                        continue;
                    };
                    self.enter_scope(scope);
                    let taken = match &arm.guard {
                        Some(guard) => {
                            let guard_span = guard.span();
                            let condition = self.eval(guard)?;
                            let held = expect_bool(condition, guard_span, "a match guard")?;
                            if !held {
                                self.leave_scope();
                                continue;
                            }
                            true
                        }
                        None => true,
                    };
                    if taken {
                        let flow = self.exec_block(&arm.body);
                        self.leave_scope();
                        return flow;
                    }
                }
                Err(Diagnostic::new(
                    Phase::Runtime,
                    "YEV4021",
                    "no arm of this `match` matched the value".to_string(),
                    statement.span(),
                ))
            }
            Stmt::Block { stmts, .. } => self.exec_block(stmts),
        }
    }

    fn eval(&mut self, expr: &Expr) -> Result<Value, Diagnostic> {
        match expr {
            // Expansion replaces both before the program is checked, so neither can be
            // evaluated: reaching here would be a compiler fault, and it says so.
            Expr::MacroParam { name, span } => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4080",
                format!(
                    "`${name}` is a macro parameter, and the macro it belongs to was not expanded"
                ),
                *span,
            )),
            Expr::MacroCall { name, span, .. } => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4081",
                format!("`{name}!` is a macro call, and the macro it names was not expanded"),
                *span,
            )),
            // The checker refuses a literal that does not fit its type, so this
            // value reaches the interpreter unchanged.
            Expr::Int(value, _) => Ok(Value::Int(*value)),
            Expr::IntTyped { value, .. } => Ok(Value::Int(*value)),
            Expr::None(_) => Ok(Value::None),
            Expr::FloatTyped { value, .. } => Ok(Value::Float(*value)),
            Expr::Float(value, _) => Ok(Value::Float(*value)),
            Expr::Str(value, _) => Ok(Value::Str(value.clone())),
            Expr::Bool(value, _) => Ok(Value::Bool(*value)),
            // An anonymous function is a value: it captures a copy of every name it
            // could read now, and answers a closure (part 08 §8.5).
            Expr::Lambda(lambda) => {
                let mut captured = HashMap::new();
                for scope in &self.scopes {
                    for (name, value) in scope {
                        captured.insert(name.clone(), value.clone());
                    }
                }
                Ok(Value::Closure {
                    params: lambda
                        .params
                        .iter()
                        .map(|param| param.name.clone())
                        .collect(),
                    body: std::rc::Rc::new((**lambda).clone()),
                    captured,
                })
            }
            Expr::Var { name, span } => {
                // A case that carries no fields is written without parentheses, and
                // is a value rather than a name.
                if let Some((_, fields)) = self.cases.get(name.as_str()) {
                    if fields.is_empty() && self.scopes.iter().rev().all(|s| !s.contains_key(name))
                    {
                        return Ok(Value::Enum {
                            case: name.clone(),
                            fields: Vec::new(),
                        });
                    }
                }
                // A function named by the program is a value of a function type,
                // unless a variable of that name is in scope.
                if self
                    .scopes
                    .iter()
                    .rev()
                    .all(|scope| !scope.contains_key(name))
                    && self.functions.contains_key(name.as_str())
                {
                    return Ok(Value::Function(name.clone()));
                }
                self.lookup(name, *span)
            }
            Expr::Unary { op, operand, span } => {
                // `-9223372036854775808` is the lowest 64-bit integer and has to be
                // writable, so the minus is applied to the literal before the value
                // is narrowed to 64 bits.
                if *op == UnOp::Neg {
                    let literal = match **operand {
                        Expr::Int(value, _) => Some(value),
                        Expr::IntTyped { value, .. } => Some(value),
                        _ => None,
                    };
                    if let Some(value) = literal {
                        if let Some(negated) = value.checked_neg() {
                            return self.enforce_width(*span, Value::Int(negated));
                        }
                    }
                }
                let operand_span = operand.span();
                let value = self.eval(operand)?;
                let value = apply_unary(*op, value, operand_span, *span)?;
                self.enforce_width(*span, value)
            }
            Expr::Binary {
                op: BinOp::And,
                lhs,
                rhs,
                ..
            } => {
                let lhs_span = lhs.span();
                let left = self.eval(lhs)?;
                if !expect_bool(left, lhs_span, "the left side of `&&`")? {
                    return Ok(Value::Bool(false));
                }
                let rhs_span = rhs.span();
                let right = self.eval(rhs)?;
                Ok(Value::Bool(expect_bool(
                    right,
                    rhs_span,
                    "the right side of `&&`",
                )?))
            }
            Expr::Binary {
                op: BinOp::Or,
                lhs,
                rhs,
                ..
            } => {
                let lhs_span = lhs.span();
                let left = self.eval(lhs)?;
                if expect_bool(left, lhs_span, "the left side of `||`")? {
                    return Ok(Value::Bool(true));
                }
                let rhs_span = rhs.span();
                let right = self.eval(rhs)?;
                Ok(Value::Bool(expect_bool(
                    right,
                    rhs_span,
                    "the right side of `||`",
                )?))
            }
            Expr::Binary { op, lhs, rhs, span } => {
                let left = self.eval(lhs)?;
                let right = self.eval(rhs)?;
                let value = apply_binary(*op, left, right, *span)?;
                self.enforce_width(*span, value)
            }
            Expr::Try { value, span } => {
                match self.eval(value)? {
                    Value::Ok(inside) => Ok(*inside),
                    Value::Err(error) => {
                        // The error the function returns at once; the statement it is
                        // written in ends and the function leaves with it.
                        self.early = Some(Value::Err(error));
                        Ok(Value::Unit)
                    }
                    other => Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4046",
                        format!("`?` needs a `Result`, found {}", other.type_name()),
                        *span,
                    )),
                }
            }
            Expr::Borrow { value, span, .. } => {
                // A borrow lends the handle: the value is the same file, and the scope
                // that owns it still owns it (part 11 §11.5).
                match self.eval(value)? {
                    Value::File(handle) => Ok(Value::Ref(handle)),
                    other => Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4041",
                        format!("expected a `File`, found {}", other.type_name()),
                        *span,
                    )),
                }
            }
            Expr::Cast {
                value,
                fallible,
                target,
                span,
            } => {
                let value = self.eval(value)?;
                let found = crate::types::numeric_from_name(&target.name)
                    .expect("the checker accepts only a numeric type here");
                convert(value, &found, *fallible, *span)
            }
            Expr::Fallback {
                value, fallback, ..
            } => match self.eval(value)? {
                Value::Some(inner) | Value::Ok(inner) => Ok(*inner),
                Value::None | Value::Err(_) => self.eval(fallback),
                other => Ok(other),
            },
            Expr::Map(entries, _) => {
                let mut pairs = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    pairs.push((self.eval(key)?, self.eval(value)?));
                }
                Ok(Value::Map(crate::value::MapValue::from_entries(pairs)))
            }
            Expr::Tuple(items, _) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval(item)?);
                }
                Ok(Value::Tuple(values))
            }
            Expr::Index { value, index, span } => {
                let collection = self.eval(value)?;
                let position = expect_int(self.eval(index)?, index.span())?;
                let (length, what) = match &collection {
                    Value::List(items) => (items.len(), "this list"),
                    Value::Array(items) => (items.len(), "this array"),
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4027",
                            format!("`{}` cannot be read by position", other.type_name()),
                            *span,
                        ))
                    }
                };
                let at = usize::try_from(position).ok().filter(|at| *at < length);
                let Some(at) = at else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4026",
                        format!("{what} has {length} values, and this reads position {position}"),
                        *span,
                    ));
                };
                Ok(match collection {
                    Value::List(items) => items[at].clone(),
                    Value::Array(items) => items[at].clone(),
                    _ => unreachable!("only a list and an array reach here"),
                })
            }
            Expr::Element {
                value,
                index,
                index_span,
                ..
            } => match self.eval(value)? {
                Value::Tuple(items) => items.get(*index).cloned().ok_or_else(|| {
                    Diagnostic::new(
                        Phase::Runtime,
                        "YEV4025",
                        format!(
                            "this tuple has {} values, and this reads position {}",
                            items.len(),
                            index
                        ),
                        *index_span,
                    )
                }),
                other => Err(Diagnostic::new(
                    Phase::Runtime,
                    "YEV4020",
                    format!("`{}` has no field `{}`", other.type_name(), index),
                    *index_span,
                )),
            },
            Expr::List(items, span) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval(item)?);
                }
                // The checker decided what the literal builds: the same `[1, 2]` is a
                // list, an array or a set according to the type its place wants.
                Ok(match self.checked.literal_kinds.get(&span.start) {
                    Some(crate::checker::Literal::Array) => Value::Array(values),
                    Some(crate::checker::Literal::Set) => {
                        Value::Set(crate::value::SetValue::from_values(values))
                    }
                    Some(crate::checker::Literal::Map) => {
                        Value::Map(crate::value::MapValue::from_entries(Vec::new()))
                    }
                    _ => Value::List(values),
                })
            }
            Expr::Field {
                value, name, span, ..
            } => {
                let owner = self.eval(value)?;
                let owner_name = match &owner {
                    Value::Struct { name, .. } => name.clone(),
                    other => other.type_name().to_string(),
                };
                let found = match owner {
                    Value::Struct { fields, .. } => fields
                        .into_iter()
                        .find(|(field, _)| field == name)
                        .map(|(_, value)| value),
                    _ => None,
                };
                found.ok_or_else(|| {
                    Diagnostic::new(
                        Phase::Runtime,
                        "YEV4020",
                        format!("`{owner_name}` has no field `{name}`"),
                        *span,
                    )
                })
            }
            Expr::Call {
                callee, args, span, ..
            } => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(&arg.value)?);
                }
                self.call(callee, values, *span)
            }
            Expr::CallValue { callee, args, span } => {
                // A method call: the checker recorded which method the dot reaches,
                // because a value carries no type at run time.
                if let Some(method) = self
                    .checked
                    .method_calls
                    .get(&span.start)
                    .map(|method| self.resolve_method(method))
                {
                    let Expr::Field { value: base, .. } = &**callee else {
                        unreachable!("the checker records a method call only for a field")
                    };
                    let mut values = vec![self.eval(base)?];
                    for arg in args {
                        values.push(self.eval(&arg.value)?);
                    }
                    return self.call(&method, values, *span);
                }
                let target = self.eval(callee)?;
                // A closure is called with the values it captured beside its parameters
                // (part 08 §8.5).
                if let closure @ Value::Closure { .. } = target {
                    let mut values = Vec::with_capacity(args.len());
                    for arg in args {
                        values.push(self.eval(&arg.value)?);
                    }
                    return self.invoke_closure(closure, values, *span);
                }
                let Value::Function(name) = target else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4030",
                        format!(
                            "this call is on {}, and only a function can be called",
                            target.type_name()
                        ),
                        *span,
                    ));
                };
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(&arg.value)?);
                }
                self.call(&name, values, *span)
            }
        }
    }

    /// The type a `where`-constrained parameter was bound to, resolved through the
    /// dictionaries already in play so a nested generic call passes the type it was
    /// given rather than the parameter's name (YEV-TYPE-18).
    fn resolve_type_key(&self, key: &str) -> String {
        let mut found = key.to_string();
        loop {
            let mut moved = false;
            for frame in self.dicts.iter().rev() {
                if let Some(next) = frame.get(&found) {
                    if next != &found {
                        found = next.clone();
                        moved = true;
                        break;
                    }
                }
            }
            if !moved {
                return found;
            }
        }
    }

    /// The method a recorded call reaches, with a call on a type parameter replaced by
    /// the type the call site passed: `T.Show.show` becomes `Int64.Show.show`.
    fn resolve_method(&self, key: &str) -> String {
        match key.split_once('.') {
            Some((head, rest)) => format!("{}.{}", self.resolve_type_key(head), rest),
            None => key.to_string(),
        }
    }

    /// Run a closure's body with its captured values and its parameters bound
    /// (part 08 §8.5).
    fn invoke_closure(
        &mut self,
        closure: Value,
        args: Vec<Value>,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let Value::Closure {
            params,
            body,
            captured,
        } = closure
        else {
            unreachable!("the caller matched a closure");
        };
        let mut scope = captured;
        for (parameter, value) in params.iter().zip(args) {
            scope.insert(parameter.clone(), value);
        }
        self.enter_scope(scope);
        self.depth += 1;
        if self.depth > MAX_CALL_DEPTH {
            self.depth -= 1;
            self.leave_scope();
            return Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4005",
                format!(
                    "maximum call depth ({MAX_CALL_DEPTH}) reached in `{}`; is a recursive call missing its base case?",
                    crate::diagnostic::ANONYMOUS
                ),
                span,
            ));
        }
        self.frames.push(Call {
            function: crate::diagnostic::ANONYMOUS.to_string(),
            call: span,
            // The parameter scope entered just above is this frame's first, the same rule the
            // ordinary call path states: the frame begins at the scope the call's parameters
            // are bound in, not after it.
            base: self.scopes.len() - 1,
        });
        let outcome = self.exec_block(&body.body);
        self.frames.pop();
        self.depth -= 1;
        self.leave_scope();
        match outcome? {
            Flow::Return(value) => Ok(value),
            Flow::Normal => Ok(Value::Unit),
            Flow::Break | Flow::Continue => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4033",
                "`break` or `continue` left an anonymous function, and a function is left by `return`".to_string(),
                span,
            )),
        }
    }

    fn call(&mut self, name: &str, args: Vec<Value>, span: Span) -> Result<Value, Diagnostic> {
        // A call to a generic function passes the dictionary its call site built
        // (YEV-TYPE-18), and it is in play only while that call runs.
        let frame = self.checked.dictionaries.get(&span.start).map(|entries| {
            entries
                .iter()
                .map(|(parameter, key)| (parameter.clone(), self.resolve_type_key(key)))
                .collect::<HashMap<String, String>>()
        });
        let pushed = frame.is_some();
        if let Some(frame) = frame {
            self.dicts.push(frame);
        }
        let result = self.call_with(name, args, span);
        if pushed {
            self.dicts.pop();
        }
        result
    }

    fn call_with(&mut self, name: &str, args: Vec<Value>, span: Span) -> Result<Value, Diagnostic> {
        let arity = args.len();
        // A call through a variable is a call through the function the variable
        // holds, which the checker has already proved is a function.
        let through = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .cloned();
        if let Some(Value::Function(target)) = through {
            return self.call(&target, args, span);
        }
        if let Some(closure @ Value::Closure { .. }) = through {
            return self.invoke_closure(closure, args, span);
        }
        if let Some(other) = through {
            return Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4029",
                format!(
                    "`{name}` is {}, and only a function can be called",
                    other.type_name()
                ),
                span,
            ));
        }
        // `items` is the `Iterable` protocol's method, and the collection types the
        // language builds implement it themselves (part 10 §10.3): a list answers its
        // elements, a set its entries, a map its keys, a range its numbers, as a `List`
        // of them, which is a copy.
        // `items` is the `Iterable` protocol's method, and the collection types the
        // language builds answer it themselves (part 10 §10.3): a list its elements, a
        // set its entries, a map its keys, a range its numbers, as a `List` of them,
        // which is a copy. A type a program declares answers it with its own method,
        // which the next arm reaches.
        if name.ends_with(".Iterable.items") {
            let builtin = args.first().and_then(|receiver| match receiver {
                Value::List(items) | Value::Array(items) => Some(items.clone()),
                Value::Set(set) => Some(set.entries().to_vec()),
                Value::Map(map) => Some(
                    map.entries()
                        .iter()
                        .map(|(key, _)| key.clone())
                        .collect::<Vec<Value>>(),
                ),
                Value::Range { from, to } => Some((*from..*to).map(Value::Int).collect()),
                _ => None,
            });
            if let Some(elements) = builtin {
                return Ok(Value::List(elements));
            }
        }
        if let Some(fields) = self.structs.get(name).cloned() {
            let mut built = Vec::with_capacity(fields.len());
            for (field, value) in fields.iter().zip(args) {
                built.push((field.to_string(), value));
            }
            return Ok(Value::Struct {
                name: name.to_string(),
                fields: built,
            });
        }
        if self.cases.contains_key(name) {
            return Ok(Value::Enum {
                case: name.to_string(),
                fields: args,
            });
        }
        // Every arm below is a constant from `crate::checker`, and the import at the
        // top of this file must name each one: an arm whose constant is not imported
        // becomes a binding that matches every name and swallows the arms after it.
        match name {
            RANGE => {
                let mut values = args.into_iter();
                let from = expect_int(values.next().expect("two arguments"), span)?;
                let to = expect_int(values.next().expect("two arguments"), span)?;
                return Ok(Value::Range { from, to });
            }
            GET => {
                let mut values = args.into_iter();
                let container = values.next().expect("two arguments");
                let key = values.next().expect("two arguments");
                return match container {
                    Value::Map(map) => Ok(match map.get(&key) {
                        Some(value) => Value::Some(Box::new(value.clone())),
                        None => Value::None,
                    }),
                    other => Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4028",
                        format!(
                            "`{}` needs {}, and `{}` is not one",
                            "get",
                            "a map",
                            other.type_name()
                        ),
                        span,
                    )),
                };
            }
            HAS => {
                let mut values = args.into_iter();
                let container = values.next().expect("two arguments");
                let item = values.next().expect("two arguments");
                return match container {
                    Value::Map(map) => Ok(Value::Bool(map.contains(&item))),
                    Value::Set(set) => Ok(Value::Bool(set.contains(&item))),
                    other => Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4028",
                        format!(
                            "`{}` needs {}, and `{}` is not one",
                            "has",
                            "a map or a set",
                            other.type_name()
                        ),
                        span,
                    )),
                };
            }
            KEYS | VALUES => {
                let wants_keys = name == KEYS;
                let container = args.into_iter().next().expect("one argument");
                let found = container.type_name().to_string();
                let Value::Map(map) = container else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4028",
                        format!(
                            "`{}` needs {}, and `{}` is not one",
                            if wants_keys { "keys" } else { "values" },
                            "a map",
                            found
                        ),
                        span,
                    ));
                };
                let parts: Vec<Value> = if wants_keys {
                    map.entries().iter().map(|(key, _)| key.clone()).collect()
                } else {
                    map.entries()
                        .iter()
                        .map(|(_, value)| value.clone())
                        .collect()
                };
                return Ok(Value::List(parts));
            }
            SUBSEQUENCE => {
                let mut values = args.into_iter();
                let container = values.next().expect("three arguments");
                let from = expect_int(values.next().expect("three arguments"), span)?;
                let to = expect_int(values.next().expect("three arguments"), span)?;
                let items = match container {
                    Value::List(items) | Value::Array(items) => items,
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4031",
                            format!(
                                "`subsequence` copies a range of a `List` or an `Array`, and {} is not one",
                                other.type_name()
                            ),
                            span,
                        ));
                    }
                };
                if from < 0 || to < from || to as usize > items.len() {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4032",
                        format!(
                            "`subsequence` copies a range inside 0 to {}, and this call asked for {} to {}",
                            items.len(),
                            from,
                            to
                        ),
                        span,
                    ));
                }
                return Ok(Value::List(items[from as usize..to as usize].to_vec()));
            }
            PANIC => {
                let message = expect_text(args.into_iter().next().expect("one argument"), span)?;
                return Err(self.panic_report(PANIC_CODE, "panic", &message, span));
            }
            ASSERT => {
                let mut values = args.into_iter();
                let condition = values.next().expect("two arguments");
                let message = expect_text(values.next().expect("two arguments"), span)?;
                match condition {
                    Value::Bool(true) => return Ok(Value::Unit),
                    Value::Bool(false) => {
                        return Err(self.panic_report(
                            ASSERT_CODE,
                            "an assertion failed",
                            &message,
                            span,
                        ))
                    }
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4045",
                            format!("an assertion needs a `Bool`, found {}", other.type_name()),
                            span,
                        ))
                    }
                }
            }
            OPEN => {
                let path = expect_text(args.into_iter().next().expect("one argument"), span)?;
                let resolved = self.resolve(&path);
                let file = std::fs::File::open(&resolved).map_err(|error| {
                    Diagnostic::new(
                        Phase::Runtime,
                        "YEV4034",
                        format!("cannot open `{path}`: {error}"),
                        span,
                    )
                })?;
                let handle = self.open_file(OpenFile {
                    path,
                    reader: Some(BufReader::new(file)),
                    writer: None,
                    span,
                });
                return Ok(Value::File(handle));
            }
            CREATE => {
                let path = expect_text(args.into_iter().next().expect("one argument"), span)?;
                let resolved = self.resolve(&path);
                let file = std::fs::File::create(&resolved).map_err(|error| {
                    Diagnostic::new(
                        Phase::Runtime,
                        "YEV4034",
                        format!("cannot open `{path}`: {error}"),
                        span,
                    )
                })?;
                let handle = self.open_file(OpenFile {
                    path,
                    reader: None,
                    writer: Some(BufWriter::new(file)),
                    span,
                });
                return Ok(Value::File(handle));
            }
            READ_TEXT => {
                let value = args.into_iter().next().expect("one argument");
                let (handle, path) = {
                    let (handle, file) = self.open_handle(&value, span)?;
                    (handle, file.path.clone())
                };
                let Some(file) = self.files.get_mut(handle as usize).and_then(Option::as_mut)
                else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4038",
                        "this file has been released: the scope that opened it has ended"
                            .to_string(),
                        span,
                    ));
                };
                let Some(reader) = file.reader.as_mut() else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4036",
                        format!("`{path}` was opened for writing, and this reads it"),
                        span,
                    ));
                };
                let mut text = String::new();
                reader.read_to_string(&mut text).map_err(|error| {
                    Diagnostic::new(
                        Phase::Runtime,
                        "YEV4037",
                        format!("cannot read `{path}`: {error}"),
                        span,
                    )
                })?;
                return Ok(Value::Str(text));
            }
            WRITE_TEXT => {
                let mut values = args.into_iter();
                let value = values.next().expect("two arguments");
                let text = expect_text(values.next().expect("two arguments"), span)?;
                let (handle, path) = {
                    let (handle, file) = self.open_handle(&value, span)?;
                    (handle, file.path.clone())
                };
                let Some(file) = self.files.get_mut(handle as usize).and_then(Option::as_mut)
                else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4038",
                        "this file has been released: the scope that opened it has ended"
                            .to_string(),
                        span,
                    ));
                };
                let Some(writer) = file.writer.as_mut() else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4039",
                        format!("`{path}` was opened for reading, and this writes to it"),
                        span,
                    ));
                };
                // The write is flushed before the call returns, so a filesystem that refuses it
                // stops the run here and not at the scope's release: a write that failed and a
                // program that carried on would lose the bytes and say nothing (part 11 §11.5).
                writer
                    .write_all(text.as_bytes())
                    .and_then(|()| writer.flush())
                    .map_err(|error| {
                        Diagnostic::new(
                            Phase::Runtime,
                            "YEV4035",
                            format!("cannot write to `{path}`: {error}"),
                            span,
                        )
                    })?;
                return Ok(Value::Unit);
            }
            WRITE_BYTES => {
                let mut values = args.into_iter();
                let value = values.next().expect("two arguments");
                let bytes = values.next().expect("two arguments");
                let Value::List(items) = bytes else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4028",
                        format!(
                            "`{}` needs {}, and `{}` is not one",
                            "write_bytes",
                            "a list of bytes",
                            bytes.type_name()
                        ),
                        span,
                    ));
                };
                let mut written: Vec<u8> = Vec::with_capacity(items.len());
                for item in &items {
                    let Value::Int(number) = item else {
                        return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4028",
                            format!(
                                "`{}` needs {}, and `{}` is not one",
                                "write_bytes",
                                "a list of bytes",
                                item.type_name()
                            ),
                            span,
                        ));
                    };
                    if !(0..=255).contains(number) {
                        return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4079",
                            format!(
                                "`write_bytes` writes bytes, which are 0 to 255, and {number} is not one"
                            ),
                            span,
                        ));
                    }
                    written.push(*number as u8);
                }
                let (handle, path) = {
                    let (handle, file) = self.open_handle(&value, span)?;
                    (handle, file.path.clone())
                };
                let Some(file) = self.files.get_mut(handle as usize).and_then(Option::as_mut)
                else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4038",
                        "this file has been released: the scope that opened it has ended"
                            .to_string(),
                        span,
                    ));
                };
                let Some(writer) = file.writer.as_mut() else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4039",
                        format!("`{path}` was opened for reading, and this writes to it"),
                        span,
                    ));
                };
                // The write is flushed before the call returns, for the reason `write_text`'s is.
                writer
                    .write_all(&written)
                    .and_then(|()| writer.flush())
                    .map_err(|error| {
                        Diagnostic::new(
                            Phase::Runtime,
                            "YEV4035",
                            format!("cannot write to `{path}`: {error}"),
                            span,
                        )
                    })?;
                return Ok(Value::Unit);
            }
            PUSH => {
                // A new list, with the item after the elements of the old one: the old
                // one is untouched, because a list is a value (part 07 §7.2).
                let mut values = args.into_iter();
                let container = values.next().expect("two arguments");
                let item = values.next().expect("two arguments");
                let Value::List(mut items) = container else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4028",
                        format!(
                            "`{}` needs {}, and `{}` is not one",
                            "push",
                            "a list",
                            container.type_name()
                        ),
                        span,
                    ));
                };
                items.push(item);
                return Ok(Value::List(items));
            }
            LEN => {
                return match args.into_iter().next().expect("one argument") {
                    Value::List(items) | Value::Array(items) => {
                        Ok(Value::Int(items.len() as i128))
                    }
                    Value::Map(map) => Ok(Value::Int(map.len() as i128)),
                    Value::Set(set) => Ok(Value::Int(set.len() as i128)),
                    other => Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4023",
                        format!(
                            "`len` counts the values in a `List`, an `Array`, a `Map` or a `Set`, and `{}` is not one",
                            other.type_name()
                        ),
                        span,
                    )),
                };
            }
            SPAWN => {
                let body = args.into_iter().next().expect("one argument");
                let id = self.enqueue(body, SPAWN, span)?;
                return Ok(Value::Task(id));
            }
            SPAWN_IN => {
                let mut values = args.into_iter();
                let group = values.next().expect("two arguments");
                let body = values.next().expect("two arguments");
                let Value::Group(group) = group else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4067",
                        format!(
                            "`{}` takes a `TaskGroup`, and {} is not one",
                            SPAWN_IN,
                            group.type_name()
                        ),
                        span,
                    ));
                };
                let id = self.enqueue(body, SPAWN_IN, span)?;
                if let Some(held) = self.groups.get_mut(group as usize) {
                    held.members.push(id);
                    // A group that was asked to stop is not closed: the member is accepted
                    // and stops at once, because it has not started (part 13 §13.4.7).
                    if held.cancelled && !self.cancelled.contains(&id) {
                        self.cancelled.push(id);
                    }
                }
                return Ok(Value::Task(id));
            }
            GROUP => {
                let id = self.groups.len() as u64;
                self.groups.push(Group {
                    members: Vec::new(),
                    cancelled: false,
                });
                return Ok(Value::Group(id));
            }
            JOIN_GROUP => {
                let group = args.into_iter().next().expect("one argument");
                let Value::Group(_) = group else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4067",
                        format!(
                            "`{}` takes a `TaskGroup`, and {} is not one",
                            JOIN_GROUP,
                            group.type_name()
                        ),
                        span,
                    ));
                };
                // The queue is drained, and a member that is on it is one of the tasks the
                // drain runs: a group cannot answer while a member is still to run
                // (part 13 §13.4.7).
                self.drain(span)?;
                return Ok(Value::Unit);
            }
            CANCEL_GROUP => {
                let group = args.into_iter().next().expect("one argument");
                let Value::Group(group) = group else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4067",
                        format!(
                            "`{}` takes a `TaskGroup`, and {} is not one",
                            CANCEL_GROUP,
                            group.type_name()
                        ),
                        span,
                    ));
                };
                // Every member is asked to stop, and a member stops when the queue next
                // reaches it (part 13 §13.4.5). A member that owns a group of its own keeps
                // that group's members: this asks the members this group owns.
                let members = match self.groups.get_mut(group as usize) {
                    Some(held) => {
                        held.cancelled = true;
                        held.members.clone()
                    }
                    None => Vec::new(),
                };
                for id in members {
                    if !self.finished.contains(&id) && !self.cancelled.contains(&id) {
                        self.cancelled.push(id);
                    }
                }
                return Ok(Value::Unit);
            }
            GROUP_LIVE => {
                let group = args.into_iter().next().expect("one argument");
                let Value::Group(group) = group else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4067",
                        format!(
                            "`{}` takes a `TaskGroup`, and {} is not one",
                            GROUP_LIVE,
                            group.type_name()
                        ),
                        span,
                    ));
                };
                let live = self
                    .groups
                    .get(group as usize)
                    .map(|held| {
                        held.members
                            .iter()
                            .filter(|id| !self.finished.contains(id))
                            .count()
                    })
                    .unwrap_or(0);
                return Ok(Value::Int(live as i128));
            }
            WITH_TIMEOUT => {
                self.wait_is_a_statement(WITH_TIMEOUT, span)?;
                let mut values = args.into_iter();
                let millis = expect_int(values.next().expect("two arguments"), span)?;
                if millis < 0 {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4077",
                        format!(
                            "`{WITH_TIMEOUT}` waits for a number of milliseconds that is not negative, and this one is {millis}"
                        ),
                        span,
                    ));
                }
                let operation = values.next().expect("two arguments");
                // The statement that is running comes back to itself while the operation has not
                // answered, so the task it started is found by the statement it was started on
                // rather than started again (part 13 §13.5.10).
                let key = span.start;
                let running = self
                    .timeouts
                    .iter()
                    .find(|(where_, _, _)| *where_ == key)
                    .map(|(_, child, deadline)| (*child, *deadline));
                let (child, deadline) = match running {
                    Some(running) => running,
                    None => {
                        let child = self.enqueue(operation, WITH_TIMEOUT, span)?;
                        let deadline = std::time::Instant::now()
                            + std::time::Duration::from_millis(millis as u64);
                        self.timeouts.push((key, child, deadline));
                        (child, deadline)
                    }
                };
                if self.finished.contains(&child) {
                    self.timeouts.retain(|(where_, _, _)| *where_ != key);
                    return Ok(match self.results.get(&child).cloned() {
                        Some(value) => Value::Some(Box::new(value)),
                        None => Value::None,
                    });
                }
                if std::time::Instant::now() >= deadline {
                    // The time is out: the task is asked to stop and the answer is nothing. The
                    // answer does not wait for it to stop, because a task that is inside a call
                    // cannot be interrupted and waiting for it is what a deadline is for
                    // (part 13 §13.5.10).
                    self.cancel_tree(child);
                    self.timeouts.retain(|(where_, _, _)| *where_ != key);
                    return Ok(Value::None);
                }
                self.timeout_block = true;
                self.timeout_deadline = Some((child, deadline));
                return Ok(Value::None);
            }
            STREAM => {
                // The receive-only view of a channel: the value holds the same number, and what
                // it cannot do is send or close, which the channel's own builtins refuse
                // (part 13 §13.5.9).
                let queue = args.into_iter().next().expect("one argument");
                let Value::Channel(id) = queue else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4075",
                        format!(
                            "`stream` reads from a `Channel<T>`, and {} is not one",
                            queue.type_name()
                        ),
                        span,
                    ));
                };
                return Ok(Value::Stream(id));
            }
            NEXT => {
                self.wait_is_a_statement(NEXT, span)?;
                let stream = args.into_iter().next().expect("one argument");
                let Value::Stream(id) = stream else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4076",
                        format!(
                            "`next` works on a `Stream<T>`, and {} is not one",
                            stream.type_name()
                        ),
                        span,
                    ));
                };
                let channel = self
                    .channels
                    .get_mut(id as usize)
                    .expect("the channel the number names");
                if let Some(value) = channel.items.pop_front() {
                    return Ok(Value::Some(Box::new(value)));
                }
                if channel.closed {
                    return Ok(Value::None);
                }
                // An empty stream makes `next` a wait, the way `receive` is (part 13 §13.5.9).
                self.channel_block = Some((id, false));
                return Ok(Value::None);
            }
            CHANNEL => {
                let capacity = expect_int(args.into_iter().next().expect("one argument"), span)?;
                if capacity < 1 {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4072",
                        format!(
                            "`channel` takes a capacity of at least one, and this one is {capacity}: this build's channels are buffered, so an unbuffered one is not built"
                        ),
                        span,
                    ));
                }
                self.channels.push(ChannelState {
                    capacity: capacity as usize,
                    items: std::collections::VecDeque::new(),
                    closed: false,
                });
                return Ok(Value::Channel((self.channels.len() - 1) as u64));
            }
            SEND => {
                let mut values = args.into_iter();
                let queue = values.next().expect("two arguments");
                let value = values.next().expect("two arguments");
                self.wait_is_a_statement(SEND, span)?;
                let id = self.channel_number(&queue, SEND, span)?;
                let channel = self
                    .channels
                    .get_mut(id as usize)
                    .expect("the channel the number names");
                if channel.closed {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4071",
                        "`send` puts a value on a channel, and this one is closed: no task will receive it"
                            .to_string(),
                        span,
                    ));
                }
                if channel.items.len() >= channel.capacity {
                    // A full channel makes `send` a wait: the task comes back to this statement
                    // when a receiver has made room (part 13 §13.5.7).
                    self.channel_block = Some((id, true));
                    return Ok(Value::Unit);
                }
                channel.items.push_back(value);
                return Ok(Value::Unit);
            }
            RECEIVE => {
                let queue = args.into_iter().next().expect("one argument");
                self.wait_is_a_statement(RECEIVE, span)?;
                let id = self.channel_number(&queue, RECEIVE, span)?;
                let channel = self
                    .channels
                    .get_mut(id as usize)
                    .expect("the channel the number names");
                if let Some(value) = channel.items.pop_front() {
                    return Ok(Value::Some(Box::new(value)));
                }
                if channel.closed {
                    return Ok(Value::None);
                }
                // An empty channel makes `receive` a wait (part 13 §13.5.7).
                self.channel_block = Some((id, false));
                return Ok(Value::None);
            }
            CLOSE_CHANNEL => {
                let queue = args.into_iter().next().expect("one argument");
                let id = self.channel_number(&queue, CLOSE_CHANNEL, span)?;
                let channel = self
                    .channels
                    .get_mut(id as usize)
                    .expect("the channel the number names");
                channel.closed = true;
                return Ok(Value::Unit);
            }
            SLEEP => {
                // A wait that brings the task back when the time is up: real time, so the queue
                // sleeps until the earliest deadline when nothing else can run
                // (part 13 §13.5.6).
                self.wait_is_a_statement(SLEEP, span)?;
                let millis = expect_int(args.into_iter().next().expect("one argument"), span)?;
                if millis < 0 {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4070",
                        format!(
                            "`sleep` waits for a number of milliseconds that is not negative, and this one is {millis}"
                        ),
                        span,
                    ));
                }
                self.sleeping = Some(
                    std::time::Instant::now() + std::time::Duration::from_millis(millis as u64),
                );
                return Ok(Value::Unit);
            }
            AWAIT => {
                let task = args.into_iter().next().expect("one argument");
                let Value::Task(id) = task else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4059",
                        format!(
                            "`await` waits for a `Task`, and {} is not one",
                            task.type_name()
                        ),
                        span,
                    ));
                };
                // A wait written in a function whose call is not a statement of its own: the
                // call is the thing that cannot wait where it is, and naming the `await`
                // would point at a line that is a statement of its own frame
                // (part 13 §13.5.2).
                let called = self.frames.last().cloned();
                if self.task_statement != Some(span) {
                    if let Some(call) = called.clone() {
                        let (called, call_span) = (call.function, call.call);
                        if self.checked.may_suspend.contains(&called) {
                            return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4069",
                            format!(
                                "`{called}` may suspend, and a call that may suspend is a statement of the frame it is written in: a task suspends between those statements, and a block, a branch or a `defer` has no position in the frame"
                            ),
                            call_span,
                        ));
                        }
                    }
                }
                if self.current_task.is_some() && self.in_deferred_block {
                    return Err(wait_in_a_defer_block(AWAIT, span));
                }
                if self.current_task.is_some() && self.task_statement != Some(span) {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4061",
                        "`await` is a statement of the frame it is written in, and this one is written inside a bigger statement: a task suspends between the statements of a frame, and a block, a branch or a `match` arm has no position in it"
                            .to_string(),
                        span,
                    ));
                }
                if self.current_task.is_none() {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4058",
                        "`await` may be written in a task body and nowhere else: the program itself has no queue to wait for"
                            .to_string(),
                        span,
                    ));
                }
                if !self.finished.contains(&id) {
                    self.awaiting = Some(id);
                }
                return Ok(Value::Unit);
            }
            CANCEL => {
                let task = args.into_iter().next().expect("one argument");
                let Value::Task(id) = task else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4057",
                        format!(
                            "`cancel` asks a `Task` to stop, and {} is not one",
                            task.type_name()
                        ),
                        span,
                    ));
                };
                if !self.cancelled.contains(&id) {
                    self.cancelled.push(id);
                }
                return Ok(Value::Unit);
            }
            JOIN => {
                let task = args.into_iter().next().expect("one argument");
                let Value::Task(id) = task else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4054",
                        format!(
                            "`join` waits for a `Task`, and {} is not one",
                            task.type_name()
                        ),
                        span,
                    ));
                };
                if !self.finished.contains(&id) {
                    self.drain(span)?;
                }
                if !self.finished.contains(&id) {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4055",
                        "`join` waits for a task that is not on the queue: a task cannot wait for itself"
                            .to_string(),
                        span,
                    ));
                }
                // A task that was asked to stop is stopped, not refused: a task whose own
                // child was stopped with it does not end the run with a diagnostic about the
                // child's answer (part 13 §13.4.5, §13.5.10). It stops at its next statement.
                if self.cancelled.contains(&id)
                    && self
                        .current_task
                        .is_some_and(|me| self.cancelled.contains(&me))
                {
                    return Ok(Value::Unit);
                }
                // A cancelled task never ran, so it answers nothing: there is no value for
                // `join` to answer (part 13 §13.4.3).
                let Some(answer) = self.results.get(&id).cloned() else {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4064",
                        "`join` waits for a task that was cancelled, and a task that did not run to its end answers nothing"
                            .to_string(),
                        span,
                    ));
                };
                return Ok(answer);
            }
            READ_BYTES => {
                let value = args.into_iter().next().expect("one argument");
                let path = expect_text(value, span)?;
                // A file that cannot be read is ordinary, so it answers `none` rather than
                // stopping the run (part 20 §20.5).
                return match std::fs::read(&path) {
                    Ok(bytes) => Ok(Value::Some(Box::new(Value::List(
                        bytes.iter().map(|byte| Value::Int(*byte as i128)).collect(),
                    )))),
                    Err(_) => Ok(Value::None),
                };
            }
            TEXT_LENGTH => {
                let text = expect_text(args.into_iter().next().expect("one argument"), span)?;
                return Ok(Value::Int(text.len() as i128));
            }
            FLOAT_TEXT => {
                // The plain range is written and the exponent form is not; a value outside the
                // range stops rather than answering `print`'s form, which is not the form the
                // comparison stands on (part 20 §20.2).
                let number = match args.into_iter().next().expect("one argument") {
                    Value::Float(number) => number,
                    // The checker refuses a `float_text` of anything else before the program runs,
                    // so this is a value whose type the checker has already read.
                    _ => unreachable!("checked: a float_text is given a Float64"),
                };
                return Ok(Value::Str(format!("{number:?}")));
            }
            FLOAT_PARSE => {
                // The nearest float to the decimal the text holds, or `none` when the text names no
                // value this language holds - a text that names none is ordinary input to a lexer,
                // not a fault (part 20 §20.2). The shape is a decimal and nothing else, so `inf`,
                // `infinity` and `nan` are not numbers here, and neither is a decimal whose nearest
                // float leaves the finite range: a `Float64` holds finite values only, and the
                // fault that rule names belongs to a computation, not to a conversion that cannot
                // answer (part 07 YEV-TYPE-20).
                let text = expect_text(args.into_iter().next().expect("one argument"), span)?;
                return Ok(match crate::float_parse::parse(&text) {
                    Some(number) => Value::Some(Box::new(Value::Float(number))),
                    None => Value::None,
                });
            }
            INT_TEXT => {
                // The decimal digits of an `Int64`, and the whole range converts: `i128` holds the
                // magnitude of every `Int64`, the one whose magnitude does not fit a positive
                // `Int64` included (part 20 §20.2).
                let number = expect_int(args.into_iter().next().expect("one argument"), span)?;
                return Ok(Value::Str(number.to_string()));
            }
            TEXT_SLICE => {
                let mut values = args.into_iter();
                let text = expect_text(values.next().expect("three arguments"), span)?;
                let from = expect_int(values.next().expect("three arguments"), span)?;
                let to = expect_int(values.next().expect("three arguments"), span)?;
                let length = text.len() as i128;
                if from < 0 || to < from || to > length {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4050",
                        format!(
                            "`text_slice` takes a range inside the text, which is {length} bytes long, and {from} to {to} is not one"
                        ),
                        span,
                    ));
                }
                let (from, to) = (from as usize, to as usize);
                if !text.is_char_boundary(from) || !text.is_char_boundary(to) {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4051",
                        format!(
                            "`text_slice` cuts at {from} and {to}, and a cut inside a character is not a text"
                        ),
                        span,
                    ));
                }
                return Ok(Value::Str(text[from..to].to_string()));
            }
            TEXT_BYTE => {
                let mut values = args.into_iter();
                let text = expect_text(values.next().expect("two arguments"), span)?;
                let position = expect_int(values.next().expect("two arguments"), span)?;
                let length = text.len() as i128;
                if position < 0 || position >= length {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4052",
                        format!(
                            "`text_byte` reads a byte inside the text, which is {length} bytes long, and position {position} is not inside it"
                        ),
                        span,
                    ));
                }
                return Ok(Value::Int(text.as_bytes()[position as usize] as i128));
            }
            SOME => {
                return Ok(Value::Some(Box::new(
                    args.into_iter().next().expect("one argument"),
                )))
            }
            OK => {
                return Ok(Value::Ok(Box::new(
                    args.into_iter().next().expect("one argument"),
                )))
            }
            ERR => {
                return Ok(Value::Err(Box::new(
                    args.into_iter().next().expect("one argument"),
                )))
            }
            _ => {}
        }
        if name == PRINT {
            let rendered: Vec<String> = args.iter().map(Value::to_display_string).collect();
            let line = format!("{}\n", rendered.join(" "));
            self.out.write_all(line.as_bytes()).map_err(|error| {
                Diagnostic::new(
                    Phase::Runtime,
                    "YEV4003",
                    format!("could not write program output: {error}"),
                    span,
                )
            })?;
            return Ok(Value::Unit);
        }
        // An overload set is chosen by how many arguments the call passes, which is
        // what tells the declarations apart (part 08 §8.4).
        let chosen = self
            .functions
            .get(name)
            .and_then(|set| {
                set.iter()
                    .find(|declaration| declaration.params.len() == arity)
            })
            .copied();
        let declaration: &'p FnDecl = match chosen.or_else(|| self.mangled.get(name).copied()) {
            Some(declaration) => declaration,
            None => {
                return Err(Diagnostic::new(
                    Phase::Runtime,
                    "YEV4004",
                    format!("unknown function `{name}`"),
                    span,
                ));
            }
        };
        if self.depth >= MAX_CALL_DEPTH {
            return Err(Diagnostic::new(Phase::Runtime, "YEV4005",
                format!(
                    "maximum call depth ({MAX_CALL_DEPTH}) reached in `{name}`; is a recursive call missing its base case?"
                ),
                span,
            ));
        }
        self.depth += 1;
        self.enter_scope(
            declaration
                .params
                .iter()
                .map(|param| param.name.clone())
                .zip(args)
                .collect(),
        );
        self.frames.push(Call {
            function: name.to_string(),
            call: span,
            // The parameter scope entered just above is this frame's first.
            base: self.scopes.len() - 1,
        });
        // `requires` is checked when the function is called, with its parameters bound
        // and before its body runs (part 12 §12.8).
        self.check_clauses(
            &declaration.requires,
            "YEV4047",
            "a precondition did not hold",
        )?;
        let outcome = self.exec_scoped(&declaration.body);
        let returned = match outcome? {
            Flow::Normal => Value::Unit,
            Flow::Return(value) => value,
            // The checker refuses a `break` that is not inside a loop, so a
            // function body never hands one back.
            Flow::Break | Flow::Continue => {
                self.frames.pop();
                self.leave_scope();
                self.depth -= 1;
                return Err(Diagnostic::new(
                    Phase::Runtime,
                    "YEV4019",
                    "`break` and `continue` leave a loop, and this is not inside one".to_string(),
                    span,
                ));
            }
        };
        // `ensures` is checked when it returns, with `result` standing for what it
        // returns (part 12 §12.8).
        if !declaration.ensures.is_empty() {
            self.enter_scope(
                [("result".to_string(), returned.clone())]
                    .into_iter()
                    .collect(),
            );
            let checked = self.check_clauses(
                &declaration.ensures,
                "YEV4048",
                "a postcondition did not hold",
            );
            self.leave_scope();
            checked?;
        }
        self.frames.pop();
        self.leave_scope();
        self.depth -= 1;
        Ok(returned)
    }

    /// Check the clauses of a contract, in order, and stop the run at the first that
    /// does not hold. They are checked, never proven (part 12 §12.8, YEV-ERR-06).
    fn check_clauses(
        &mut self,
        clauses: &[Expr],
        code: &'static str,
        what: &str,
    ) -> Result<(), Diagnostic> {
        for clause in clauses {
            let held = self.eval(clause)?;
            match held {
                Value::Bool(true) => {}
                Value::Bool(false) => {
                    return Err(self.panic_report(
                        code,
                        what,
                        "the condition this function declares was not met",
                        clause.span(),
                    ))
                }
                other => {
                    return Err(Diagnostic::new(
                        Phase::Runtime,
                        "YEV4049",
                        format!("a clause needs a `Bool`, found {}", other.type_name()),
                        clause.span(),
                    ))
                }
            }
        }
        Ok(())
    }

    /// Run one turn of a `for` loop's body, with the item bound to one value.
    fn walk_once(&mut self, body: &[Stmt], item: &str, value: Value) -> Result<Flow, Diagnostic> {
        self.enter_scope([(item.to_string(), value)].into_iter().collect());
        let flow = self.exec_block(body);
        self.leave_scope();
        flow
    }

    /// The binding an `if` condition proves in the branch it guards: `x != none`
    /// proves `x` is present where the branch runs, and `x == none` proves it in
    /// the other branch.
    fn narrowed(&self, cond: &Expr, taken: bool) -> Option<(String, Value)> {
        let Expr::Binary { op, lhs, rhs, .. } = cond else {
            return None;
        };
        let (name, narrows_when_taken) = match (op, &**lhs, &**rhs) {
            (BinOp::NotEq, Expr::Var { name, .. }, Expr::None(_)) => (name, true),
            (BinOp::NotEq, Expr::None(_), Expr::Var { name, .. }) => (name, true),
            (BinOp::Eq, Expr::Var { name, .. }, Expr::None(_)) => (name, false),
            (BinOp::Eq, Expr::None(_), Expr::Var { name, .. }) => (name, false),
            _ => return None,
        };
        if narrows_when_taken != taken {
            return None;
        }
        let value = self.scopes.iter().rev().find_map(|scope| scope.get(name))?;
        let inner = match value {
            Value::Some(inner) | Value::Ok(inner) => (**inner).clone(),
            _ => return None,
        };
        Some((name.clone(), inner))
    }

    /// Keep an arithmetic result inside the width its type names.
    ///
    /// The checker records the type of every arithmetic expression; this is what
    /// makes `Int8` mean eight bits when the program runs, and not only when it is
    /// compiled.
    fn enforce_width(&self, span: Span, value: Value) -> Result<Value, Diagnostic> {
        let Some(found) = self.checked.arithmetic.get(&(span.start, span.end)) else {
            return Ok(value);
        };
        match (&value, found) {
            (Value::Int(number), found) if found.is_integer() => {
                let bounds = found.integer_bounds().expect("an integer type has bounds");
                let fits = *number >= bounds.min && (*number < 0 || *number as u128 <= bounds.max);
                if !fits {
                    // `Int64` is the width a lowered module computes in, so the two paths stop with
                    // one code and one sentence there: the reference and the module answer the same
                    // thing. The narrower widths are the interpreter's own, because YIR carries
                    // `Int64` and nothing else.
                    if *found == Type::Int(crate::types::Width::W64) {
                        return Err(Diagnostic::new(
                            Phase::Runtime,
                            "YEV4078",
                            "a run computes an integer outside the range Int64 has",
                            span,
                        ));
                    }
                    let range = format!("{} to {}", bounds.min, bounds.max);
                    return Err(out_of_range(&number.to_string(), found, &range, span));
                }
            }
            (Value::Float(number), found) if found.is_float() => {
                let bound = found.float_bound().expect("a float type has a bound");
                if number.abs() > bound {
                    let range = format!("-{bound:e} to {bound:e}");
                    return Err(out_of_range(&number.to_string(), found, &range, span));
                }
            }
            _ => {}
        }
        Ok(value)
    }

    fn lookup(&self, name: &str, span: Span) -> Result<Value, Diagnostic> {
        for (index, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(value) = scope.get(name) {
                // A `File` the program opened belongs to the scope that opened it, and a
                // task's scope ends with the task: a handle does not cross into one
                // (part 11 §11.5, part 13 §13.4.4).
                if matches!(value, Value::File(_)) {
                    if let Some(base) = self.task_scope_base {
                        if index < base {
                            return Err(Diagnostic::new(
                                Phase::Runtime,
                                "YEV4066",
                                format!(
                                    "a task body reads `{}`, which is a `File` the program opened, and a handle does not cross into a task: it stays in the scope that opened it",
                                    crate::link::written_name(name)
                                ),
                                span,
                            ));
                        }
                    }
                }
                // A group belongs to the scope that made it, for the same reason: a task
                // that held one could cancel the outer group's members (part 13 §13.4.7).
                if matches!(value, Value::Group(_)) {
                    if let Some(base) = self.task_scope_base {
                        if index < base {
                            return Err(Diagnostic::new(
                                Phase::Runtime,
                                "YEV4068",
                                format!(
                                    "a task body reads `{}`, which is a `TaskGroup` the program made, and a group does not cross into a task: it stays in the scope that owns it",
                                    crate::link::written_name(name)
                                ),
                                span,
                            ));
                        }
                    }
                }
                return Ok(value.clone());
            }
        }
        Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4006",
            format!("undefined variable `{}`", crate::link::written_name(name)),
            span,
        ))
    }

    fn assign(&mut self, name: &str, value: Value, span: Span) -> Result<(), Diagnostic> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(slot) = scope.get_mut(name) {
                *slot = value;
                return Ok(());
            }
        }
        Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4007",
            format!("undefined variable `{}`", crate::link::written_name(name)),
            span,
        ))
    }
}

/// The names an arm's pattern binds, and the values they take, or `None` when the
/// pattern does not match.
fn bindings(
    pattern: &Pattern,
    value: &Value,
    case_patterns: &HashMap<usize, String>,
) -> Option<HashMap<String, Value>> {
    let mut scope = HashMap::new();
    match pattern {
        Pattern::Wildcard(_) => {}
        Pattern::Binding { name, span } => {
            // A bare name the checker read as a case is that case; any other bare
            // name binds the whole value (part 10 §10.2).
            if let Some(case) = case_patterns.get(&span.start) {
                let Value::Enum {
                    case: matched,
                    fields,
                } = value
                else {
                    return None;
                };
                if matched != case || !fields.is_empty() {
                    return None;
                }
                return Some(scope);
            }
            scope.insert(name.clone(), value.clone());
        }
        Pattern::Case { name, bindings, .. } => {
            let Value::Enum { case, fields } = value else {
                return None;
            };
            if case != name || fields.len() != bindings.len() {
                return None;
            }
            for (binding, field) in bindings.iter().zip(fields.iter()) {
                if let Some(binding) = binding {
                    scope.insert(binding.clone(), field.clone());
                }
            }
        }
    }
    Some(scope)
}

fn expect_int(value: Value, span: Span) -> Result<i128, Diagnostic> {
    match value {
        Value::Int(number) => Ok(number),
        other => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4024",
            format!("expected a whole number, found {}", other.type_name()),
            span,
        )),
    }
}

fn expect_text(value: Value, span: Span) -> Result<String, Diagnostic> {
    match value {
        Value::Str(text) => Ok(text),
        other => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4040",
            format!("expected a `String`, found {}", other.type_name()),
            span,
        )),
    }
}

fn expect_bool(value: Value, span: Span, what: &str) -> Result<bool, Diagnostic> {
    match value {
        Value::Bool(value) => Ok(value),
        other => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4008",
            format!("{what} must be a bool, found {}", other.type_name()),
            span,
        )),
    }
}

fn apply_unary(
    op: UnOp,
    value: Value,
    operand_span: Span,
    span: Span,
) -> Result<Value, Diagnostic> {
    match (op, value) {
        (UnOp::Neg, Value::Int(value)) => value.checked_neg().map(Value::Int).ok_or_else(|| {
            Diagnostic::new(
                Phase::Runtime,
                "YEV4009",
                "integer overflow in unary `-`",
                span,
            )
        }),
        (UnOp::Neg, Value::Float(value)) => Ok(Value::Float(-value)),
        (UnOp::Not, Value::Bool(value)) => Ok(Value::Bool(!value)),
        (op, value) => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4010",
            format!("cannot apply `{}` to {}", op.symbol(), value.type_name()),
            operand_span,
        )),
    }
}

fn apply_binary(op: BinOp, lhs: Value, rhs: Value, span: Span) -> Result<Value, Diagnostic> {
    match op {
        BinOp::Add => match (lhs, rhs) {
            (Value::Int(left), Value::Int(right)) => left
                .checked_add(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("+", span)),
            (Value::Str(left), Value::Str(right)) => Ok(Value::Str(left + &right)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") + right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("+", &left, &right, span)),
        },
        BinOp::Sub => match (lhs, rhs) {
            (Value::Int(left), Value::Int(right)) => left
                .checked_sub(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("-", span)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") - right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("-", &left, &right, span)),
        },
        BinOp::Mul => match (lhs, rhs) {
            (Value::Int(left), Value::Int(right)) => left
                .checked_mul(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("*", span)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") * right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("*", &left, &right, span)),
        },
        BinOp::Div => match (lhs, rhs) {
            (Value::Int(_), Value::Int(0)) | (Value::Float(_), Value::Int(0)) => {
                Err(division_by_zero(span))
            }
            (Value::Int(left), Value::Int(right)) => left
                .checked_div(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("/", span)),
            (Value::Float(_), Value::Float(0.0)) => Err(division_by_zero(span)),
            (left, right) if left.is_number() && right.is_number() => Ok(Value::Float(
                left.as_float().expect("a number") / right.as_float().expect("a number"),
            )),
            (left, right) => Err(type_error("/", &left, &right, span)),
        },
        BinOp::Rem => match (lhs, rhs) {
            (Value::Int(_), Value::Int(0)) => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4011",
                "remainder by zero",
                span,
            )),
            (Value::Int(left), Value::Int(right)) => left
                .checked_rem(right)
                .map(Value::Int)
                .ok_or_else(|| overflow("%", span)),
            (left, right) if left.is_number() && right.is_number() => Err(Diagnostic::new(
                Phase::Runtime,
                "YEV4012",
                "`%` works on integers only",
                span,
            )),
            (left, right) => Err(type_error("%", &left, &right, span)),
        },
        BinOp::Eq => Ok(Value::Bool(values_equal(&lhs, &rhs))),
        BinOp::NotEq => Ok(Value::Bool(!values_equal(&lhs, &rhs))),
        BinOp::Lt => compare(&lhs, &rhs, span, "<", |a, b| a < b, |a, b| a < b),
        BinOp::Le => compare(&lhs, &rhs, span, "<=", |a, b| a <= b, |a, b| a <= b),
        BinOp::Gt => compare(&lhs, &rhs, span, ">", |a, b| a > b, |a, b| a > b),
        BinOp::Ge => compare(&lhs, &rhs, span, ">=", |a, b| a >= b, |a, b| a >= b),
        BinOp::And | BinOp::Or => Err(Diagnostic::new(
            Phase::Runtime,
            "YEV4013",
            format!("`{}` is handled by short-circuit evaluation", op.symbol()),
            span,
        )),
    }
}

fn compare(
    lhs: &Value,
    rhs: &Value,
    span: Span,
    symbol: &str,
    ints: impl Fn(i128, i128) -> bool,
    floats: impl Fn(f64, f64) -> bool,
) -> Result<Value, Diagnostic> {
    match (lhs, rhs) {
        (Value::Int(left), Value::Int(right)) => Ok(Value::Bool(ints(*left, *right))),
        (left, right) if left.is_number() && right.is_number() => Ok(Value::Bool(floats(
            left.as_float().expect("a number"),
            right.as_float().expect("a number"),
        ))),
        (left, right) => Err(type_error(symbol, left, right, span)),
    }
}

use crate::value::values_equal;

fn type_error(symbol: &str, lhs: &Value, rhs: &Value, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Runtime,
        "YEV4014",
        format!(
            "cannot apply `{symbol}` to {} and {}",
            lhs.type_name(),
            rhs.type_name()
        ),
        span,
    )
}

fn overflow(symbol: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Runtime,
        "YEV4015",
        format!("integer overflow in `{symbol}`"),
        span,
    )
}

fn division_by_zero(span: Span) -> Diagnostic {
    Diagnostic::new(Phase::Runtime, "YEV4016", "division by zero", span)
}

/// A conversion, `value as Type` or `value as? Type`.
///
/// Between whole numbers the conversion never fails: the value is reduced modulo
/// the target's width and read in its sign. Between a number with a fractional
/// part and a type that cannot hold it, `as` refuses the value and `as?` gives
/// `none` (part 07 §7.6).
fn convert(value: Value, target: &Type, fallible: bool, span: Span) -> Result<Value, Diagnostic> {
    if target.is_integer() {
        let bounds = target.integer_bounds().expect("an integer type has bounds");
        let from_a_fraction = matches!(value, Value::Float(_));
        let written = value.to_display_string();
        let integer = match value {
            Value::Int(number) => number,
            Value::Float(number) => {
                if !number.is_finite() {
                    return refuse(&number.to_string(), target, fallible, span);
                }
                let truncated = number.trunc();
                if truncated < i128::MIN as f64 || truncated > i128::MAX as f64 {
                    return refuse(&number.to_string(), target, fallible, span);
                }
                truncated as i128
            }
            other => unreachable!(
                "the checker accepts only a numeric conversion, not {}",
                other.type_name()
            ),
        };
        let fits = integer >= bounds.min && (integer < 0 || integer as u128 <= bounds.max);
        if fallible {
            return Ok(if fits {
                Value::Some(Box::new(Value::Int(integer)))
            } else {
                Value::None
            });
        }
        if fits {
            return Ok(Value::Int(integer));
        }
        // A whole number reduced to a narrower whole type wraps, which is a
        // defined answer. A number with a fractional part that does not fit is
        // refused instead: a wrapped fraction would be a value nobody asked for.
        if from_a_fraction {
            return refuse(&written, target, fallible, span);
        }
        return Ok(Value::Int(wrap(integer, target)));
    }
    let bound = target.float_bound().expect("a float type has a bound");
    let number = match value {
        Value::Int(number) => number as f64,
        Value::Float(number) => number,
        other => unreachable!(
            "the checker accepts only a numeric conversion, not {}",
            other.type_name()
        ),
    };
    let fits = number.is_finite() && number.abs() <= bound;
    if fallible {
        return Ok(if fits {
            Value::Some(Box::new(Value::Float(number)))
        } else {
            Value::None
        });
    }
    if !fits {
        return refuse(&number.to_string(), target, fallible, span);
    }
    Ok(Value::Float(number))
}

/// A value the target cannot hold: `none` for the fallible conversion, and a
/// diagnostic for the plain one.
fn refuse(value: &str, target: &Type, fallible: bool, span: Span) -> Result<Value, Diagnostic> {
    if fallible {
        return Ok(Value::None);
    }
    let bounds = target
        .integer_bounds()
        .map(|bounds| format!("{} to {}", bounds.min, bounds.max))
        .unwrap_or_else(|| {
            let bound = target.float_bound().expect("a float type has a bound");
            format!("-{bound:e} to {bound:e}")
        });
    Err(out_of_range(value, target, &bounds, span))
}

/// A value outside the range of the type it is being put into.
fn out_of_range(value: &str, target: &Type, range: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Runtime,
        "YEV4017",
        format!("the value `{value}` is outside the range of `{target}`, which holds {range}"),
        span,
    )
}

/// A whole number reduced modulo the target's width, read in the target's sign.
fn wrap(integer: i128, target: &Type) -> i128 {
    let width = match target {
        Type::Int(width) | Type::UInt(width) => *width,
        _ => return integer,
    };
    let bits = width.bits();
    if bits >= 128 {
        return integer;
    }
    let mask: u128 = (1u128 << bits) - 1;
    let raw = (integer as u128) & mask;
    if matches!(target, Type::UInt(_)) {
        return raw as i128;
    }
    let sign = 1u128 << (bits - 1);
    if raw & sign != 0 {
        (raw as i128) - (1i128 << bits)
    } else {
        raw as i128
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Source;

    fn run_text(text: &str) -> Result<String, Diagnostic> {
        let source = Source::new("test.yev", text);
        let mut output = Vec::new();
        crate::run(&source, &mut output)?;
        Ok(String::from_utf8(output).expect("program output is UTF-8"))
    }

    fn output(text: &str) -> String {
        run_text(text).unwrap_or_else(|error| panic!("program failed: {}", error.message))
    }

    fn runtime_error(text: &str) -> Diagnostic {
        let error = run_text(text).expect_err("expected a runtime error");
        assert_eq!(error.phase, Phase::Runtime, "wrong phase: {error:?}");
        error
    }

    #[test]
    fn arithmetic_follows_precedence() {
        assert_eq!(output("print(1 + 2 * 3);"), "7\n");
        assert_eq!(output("print((1 + 2) * 3);"), "9\n");
        assert_eq!(output("print(10 - 4 - 3);"), "3\n");
    }

    #[test]
    fn integer_division_truncates_towards_zero() {
        assert_eq!(output("print(7 / 2);"), "3\n");
        assert_eq!(output("print(-7 / 2);"), "-3\n");
    }

    #[test]
    fn float_division_keeps_the_fraction() {
        assert_eq!(output("print(7.0 / 2.0);"), "3.5\n");
        assert_eq!(output("print(1.0 / 4.0);"), "0.25\n");
    }

    #[test]
    fn remainder_works_on_integers() {
        assert_eq!(output("print(17 % 5);"), "2\n");
        assert_eq!(output("print(-17 % 5);"), "-2\n");
    }

    #[test]
    fn strings_concatenate_with_plus() {
        assert_eq!(
            output("print(\"Yev\" + \", \" + \"hello\");"),
            "Yev, hello\n"
        );
    }

    #[test]
    fn comparisons_compare_numbers() {
        assert_eq!(
            output("print(1 < 2, 2 <= 2, 3 > 4, 4 >= 4);"),
            "true true false true\n"
        );
        assert_eq!(output("print(1.0 < 2.5);"), "true\n");
    }

    #[test]
    fn equality_compares_values_of_one_type() {
        assert_eq!(output("print(1 == 1, 1 != 2);"), "true true\n");
        assert_eq!(
            output("print(\"a\" == \"a\", \"a\" == \"b\");"),
            "true false\n"
        );
        assert_eq!(output("print(true == false);"), "false\n");
    }

    #[test]
    fn logical_operators_short_circuit() {
        let program = "\
var hits = 0;
fn bump() -> Bool { hits = hits + 1; return true; }
print(false && bump());
print(hits);
print(true || bump());
print(hits);
";
        assert_eq!(output(program), "false\n0\ntrue\n0\n");
    }

    #[test]
    fn unary_operators() {
        assert_eq!(output("print(-5, !false);"), "-5 true\n");
        assert_eq!(output("print(-(-5));"), "5\n");
    }

    #[test]
    fn if_else_chain_selects_one_branch() {
        let program = "\
fn describe(n: Int64) -> String {
    if (n < 0) { return \"negative\"; }
    else if (n == 0) { return \"zero\"; }
    else { return \"positive\"; }
}
print(describe(-3), describe(0), describe(9));
";
        assert_eq!(output(program), "negative zero positive\n");
    }

    #[test]
    fn while_loop_sums_a_range() {
        let program = "\
var total = 0;
var i = 1;
while (i <= 10) {
    total = total + i;
    i = i + 1;
}
print(total);
";
        assert_eq!(output(program), "55\n");
    }

    #[test]
    fn recursion_returns_the_right_answer() {
        let program = "\
fn fib(n: Int64) -> Int64 {
    if (n < 2) { return n; }
    return fib(n - 1) + fib(n - 2);
}
print(fib(10));
";
        assert_eq!(output(program), "55\n");
    }

    #[test]
    fn a_function_that_returns_nothing_is_called_for_its_effect() {
        let program = "fn noop() { let x = 1; }\nnoop();\nprint(\"done\");\n";
        assert_eq!(output(program), "done\n");
    }

    #[test]
    fn a_bare_return_returns_unit() {
        assert_eq!(output("fn f() { return; }\nf();\nprint(1);"), "1\n");
    }

    #[test]
    fn print_separates_arguments_with_a_space() {
        assert_eq!(output("print(\"count:\", 15);"), "count: 15\n");
        assert_eq!(output("print();"), "\n");
    }

    #[test]
    fn blocks_introduce_a_scope_and_allow_shadowing() {
        let program = "let x = 1;\n{ let x = 2; print(x); }\nprint(x);\n";
        assert_eq!(output(program), "2\n1\n");
    }

    #[test]
    fn a_function_can_update_a_global() {
        let program = "\
var calls = 0;
fn tick() -> Int64 { calls = calls + 1; return calls; }
tick();
tick();
print(calls);
";
        assert_eq!(output(program), "2\n");
    }

    #[test]
    fn nested_calls_evaluate_inside_out() {
        let program = "\
fn double(n: Int64) -> Int64 { return n * 2; }
print(double(double(3)));
";
        assert_eq!(output(program), "12\n");
    }

    #[test]
    fn division_by_zero_is_a_runtime_error() {
        let error = runtime_error("print(1 / 0);");
        assert!(error.message.contains("division by zero"));
    }

    #[test]
    fn float_division_by_zero_is_a_runtime_error() {
        let error = runtime_error("print(1.0 / 0.0);");
        assert!(error.message.contains("division by zero"));
    }

    #[test]
    fn a_value_outside_its_types_width_is_a_runtime_error() {
        let error = runtime_error("let small: Int8 = 127;\nprint(small + 1);\n");
        assert!(
            error.message.contains("outside the range of `Int8`"),
            "unexpected message: {}",
            error.message
        );
    }

    #[test]
    fn an_unsigned_type_does_not_go_below_zero() {
        let error = runtime_error("let count: UInt8 = 0;\nprint(count - 1);\n");
        assert!(
            error.message.contains("outside the range of `UInt8`"),
            "unexpected message: {}",
            error.message
        );
    }

    #[test]
    fn a_128_bit_addition_holds_its_value() {
        assert_eq!(
            output("let big: Int128 = 170141183460469231731687303715884105726;\nprint(big + 1);\n"),
            "170141183460469231731687303715884105727\n"
        );
    }

    #[test]
    fn runaway_recursion_hits_the_depth_limit() {
        let error = runtime_error("fn f(n: Int64) -> Int64 { return f(n + 1); }\nprint(f(0));");
        assert!(
            error.message.contains("maximum call depth"),
            "unexpected message: {}",
            error.message
        );
    }

    #[test]
    fn an_optional_holds_a_value_or_none() {
        let program = "\
let present: ?Int64 = some(7);
let absent: ?Int64 = none;
print(present ?? 0, absent ?? 0);
";
        assert_eq!(output(program), "7 0\n");
    }

    #[test]
    fn a_result_carries_its_failure() {
        let program = "\
let ok_value: Result<Int64, String> = ok(3);
let failed: Result<Int64, String> = err(\"no\");
print(ok_value ?? 0, failed ?? 0);
";
        assert_eq!(output(program), "3 0\n");
    }

    #[test]
    fn a_checked_optional_is_used_as_its_inner_type() {
        let program = "\
let maybe: ?Int64 = some(4);
if (maybe != none) {
    print(maybe + 1);
}
";
        assert_eq!(output(program), "5\n");
    }

    #[test]
    fn a_conversion_between_numbers_is_written_out() {
        assert_eq!(output("print(300 as UInt8);"), "44\n");
        assert_eq!(output("print((200 as UInt8) as? UInt8 ?? 0);"), "200\n");
        assert_eq!(output("print((300 as? UInt8) ?? 9);"), "9\n");
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    /// The default the promise is about: a run that asks for nothing gets 20 million statements.
    ///
    /// This is the assertion that makes a change to the default a visible decision in a diff rather
    /// than something that happens while someone is threading a parameter.
    #[test]
    fn the_default_budget_is_twenty_million() {
        set_max_steps(None);
        assert_eq!(max_steps(), 20_000_000, "the default budget is 20 million");
    }
}
